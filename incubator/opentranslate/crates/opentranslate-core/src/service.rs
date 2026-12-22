use crate::engines::command::{self, Local};
use crate::engines::net::{self, DeepL, Endpoint, Google, Libre};
use crate::engines::{self, Builtin, Engine, EngineSettings, Request, Status, Suggestion};
use crate::formats::{self, Format, State, Target};
use crate::quality;
use crate::secrets::{Secrets, Where};
use crate::store::{self, Seg, Term};
use crate::text::{self, has_words};
use crate::{lang, now_ms, read_limited, terms as gloss, tmx, write_new, Error, Result};
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SETTINGS_FILE: &str = "settings.json";
const MAX_TEXT: usize = 200_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub src: String,
    pub tgt: String,
    pub engine: String,
    pub fuzzy_min: u8,
    pub tm_first: bool,
    pub quality_off: Vec<String>,
    pub engines: EngineSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            src: "en".into(),
            tgt: "de".into(),
            engine: "builtin".into(),
            fuzzy_min: 75,
            tm_first: true,
            quality_off: Vec::new(),
            engines: EngineSettings::default(),
        }
    }
}

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub secrets: Arc<Secrets>,
    pub cloud_base: Option<String>,
}

pub type Progress<'a> = &'a dyn Fn(Value);

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn path_arg(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = need(args, key)?;
    let p = p.trim();
    if p.is_empty() {
        return Err(Error::required(key));
    }
    let pb = PathBuf::from(p);
    if !pb.is_absolute() {
        return Err(Error::new("not_absolute", "the path must be absolute")
            .with("path", p)
            .with("field", key));
    }
    Ok(pb)
}

fn flag(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn status_of(origin: &str) -> &'static str {
    match origin {
        "tm" | "dictionary" | "glossary" | "copy" => "translated",
        "none" => "new",
        _ => "draft",
    }
}

fn check_len(field: &str, s: &str, max: usize) -> Result<()> {
    if s.chars().count() > max {
        return Err(
            Error::new("too_long", format!("{field}: at most {max} characters"))
                .with("field", field)
                .with("max", max as u64),
        );
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct SegView {
    #[serde(flatten)]
    pub seg: Seg,
    pub issues: Vec<&'static str>,
    pub missing: Vec<String>,
    pub terms: usize,
}

fn view(seg: Seg, terms: &[Term]) -> SegView {
    let mut issues = Vec::new();
    let mut missing = Vec::new();
    let hits = gloss::hits(&seg.source, &seg.target, terms).len();
    if !seg.target.is_empty() {
        if text::placeholders(&seg.source) != text::placeholders(&seg.target) {
            issues.push("tags");
        }
        missing = gloss::missing(&seg.source, &seg.target, terms)
            .into_iter()
            .map(|h| h.source)
            .collect();
        if !missing.is_empty() {
            issues.push("terms");
        }
    }
    SegView {
        seg,
        issues,
        missing,
        terms: hits,
    }
}

fn fingerprint(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0]);
    }
    h.finalize()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn segments_of(doc: &formats::Doc, src: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    for (ui, u) in doc.units.iter().enumerate() {
        let parts = if u.existing.is_some() || !u.split {
            vec![text::Seg::whole(&u.text)]
        } else {
            text::segment(&u.text, src)
        };
        for p in parts {
            let (target, status, engine) = match (&u.existing, u.existing_state.as_deref()) {
                (Some(x), st) => (
                    x.trim().to_string(),
                    match st {
                        Some("approved") => "approved",
                        Some("draft") => "draft",
                        _ => "translated",
                    },
                    "file",
                ),
                (None, _) if !has_words(&p.text) => (p.text.clone(), "translated", "copy"),
                _ => (String::new(), "new", ""),
            };
            out.push(Seg {
                n: out.len() as i64 + 1,
                unit: ui as i64,
                lead: p.lead,
                source: p.text,
                trail: p.trail,
                target,
                status: status.into(),
                engine: engine.into(),
                score: None,
                context: u.context.clone(),
                note: u.note.clone(),
            });
        }
    }
    out
}

fn unit_targets(n_units: usize, segs: &[Seg]) -> Vec<Option<Target>> {
    let mut out: Vec<Option<Target>> = vec![None; n_units];
    let mut i = 0;
    while i < segs.len() {
        let u = segs[i].unit as usize;
        let mut j = i;
        while j < segs.len() && segs[j].unit as usize == u {
            j += 1;
        }
        let group = &segs[i..j];
        if group
            .iter()
            .any(|s| s.status != "new" && !s.target.is_empty())
            && u < n_units
        {
            let mut text = String::new();
            for s in group {
                text.push_str(&s.lead);
                text.push_str(if s.target.is_empty() {
                    &s.source
                } else {
                    &s.target
                });
                text.push_str(&s.trail);
            }
            let state = if group.iter().all(|s| s.status == "approved") {
                State::Approved
            } else if group
                .iter()
                .any(|s| s.status == "draft" || s.status == "new" || s.target.is_empty())
            {
                State::Draft
            } else {
                State::Translated
            };
            out[u] = Some(Target { text, state });
        }
        i = j;
    }
    out
}

fn quality_counts(h: &[quality::Hint]) -> Value {
    let count = |f: &dyn Fn(&quality::Hint) -> bool| h.iter().filter(|x| f(x)).count();
    json!({
        "errors": count(&|x| x.error && !x.ignored),
        "hints": count(&|x| !x.error && !x.ignored),
        "ignored": count(&|x| x.ignored),
    })
}

fn cut(s: &str, at: usize) -> Option<usize> {
    let mut pos = 0;
    for p in text::parts(s) {
        let len = match p {
            text::Part::Text(t) => t.len(),
            text::Part::Ph(n) => {
                let len = text::ph(n).len();
                let inner = pos + 1..pos + len;
                if let Some((b, _)) = s.char_indices().nth(at) {
                    if inner.contains(&b) {
                        return None;
                    }
                }
                len
            }
        };
        pos += len;
    }
    match s.char_indices().nth(at) {
        Some((b, _)) => Some(b),
        None => (at == s.chars().count()).then_some(s.len()),
    }
}

pub fn default_output(path: &Path, tgt: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let name = match path.extension().and_then(|e| e.to_str()) {
        Some(e) => format!("{stem}.{tgt}.{e}"),
        None => format!("{stem}.{tgt}"),
    };
    path.with_file_name(name)
}

impl Host {
    pub fn new(data: PathBuf, secrets: Secrets, cloud_base: Option<String>) -> Host {
        Host {
            data,
            secrets: Arc::new(secrets),
            cloud_base: net::test_base(cloud_base),
        }
    }

    pub fn system(data: PathBuf) -> Host {
        let secrets = Secrets::system(&data);
        Host::new(
            data,
            secrets,
            std::env::var("OPENTRANSLATE_TEST_CLOUD_BASE").ok(),
        )
    }

    pub fn dispatch(
        &self,
        cmd: &str,
        args: &Value,
        progress: Progress,
    ) -> std::result::Result<Value, String> {
        self.run(cmd, args, progress).map_err(|e| e.to_json())
    }

    fn db(&self) -> Result<Connection> {
        store::open(&self.data)
    }

    pub fn settings(&self) -> Result<Settings> {
        let p = self.data.join(SETTINGS_FILE);
        match std::fs::read(&p) {
            Ok(b) => serde_json::from_slice(&b).map_err(|_| {
                Error::new("settings_corrupt", "the settings file cannot be read")
                    .with("path", p.display().to_string())
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(Error::io(&p, &e)),
        }
    }

    fn save_settings(&self, s: &Settings) -> Result<()> {
        lang::pair(&s.src, &s.tgt)?;
        if !engines::IDS.contains(&s.engine.as_str()) {
            return Err(Error::invalid("engine", "unknown engine"));
        }
        if !(50..=99).contains(&s.fuzzy_min) {
            return Err(Error::invalid(
                "fuzzy_min",
                "the fuzzy threshold must be between 50 and 99",
            ));
        }
        if s.quality_off.len() > quality::RULES.len()
            || !s.quality_off.iter().all(|r| quality::known_rule(r))
        {
            return Err(Error::invalid("quality_off", "unknown quality rule"));
        }
        if !s.engines.libre_url.trim().is_empty() {
            Endpoint::loopback_only(&s.engines.libre_url)?;
        }
        if !s.engines.command.program.trim().is_empty()
            && !Path::new(s.engines.command.program.trim()).is_absolute()
        {
            return Err(
                Error::new("not_absolute", "the program path must be absolute")
                    .with("field", "program")
                    .with("path", s.engines.command.program.clone()),
            );
        }
        if !(1..=600).contains(&s.engines.command.timeout_s) {
            return Err(Error::invalid(
                "timeout_s",
                "the timeout must be between 1 and 600 seconds",
            ));
        }
        let body = serde_json::to_vec_pretty(s).unwrap_or_default();
        crate::write_atomic(&self.data.join(SETTINGS_FILE), &body)
    }

    fn key(&self, engine: &str) -> Option<(String, Where)> {
        self.secrets.get(engine).ok().flatten()
    }

    pub fn statuses(&self, st: &Settings) -> Vec<Status> {
        engines::IDS.iter().map(|id| self.status(st, id)).collect()
    }

    fn status(&self, st: &Settings, id: &'static str) -> Status {
        let mut s = Status {
            id,
            kind: engines::kind(id),
            available: false,
            reason: None,
            detail: String::new(),
            host: None,
            leaves_computer: engines::is_cloud(id),
            key: None,
        };
        let key = if matches!(id, "libre" | "deepl" | "google") {
            self.key(id)
        } else {
            None
        };
        s.key = key.as_ref().map(|(_, w)| w.as_str());
        match id {
            "builtin" => s.available = true,
            "libre" => {
                let url = st.engines.libre_url.trim();
                if url.is_empty() {
                    s.reason = Some("not_configured");
                } else {
                    match Endpoint::loopback_only(url) {
                        Ok(e) => {
                            s.available = true;
                            s.host = Some(e.host);
                            s.detail = e.base;
                        }
                        Err(e) => {
                            s.reason = Some(e.code);
                            s.detail = url.into();
                        }
                    }
                }
            }
            "command" => match command::check(&st.engines.command) {
                Ok(()) => {
                    s.available = true;
                    s.detail = st.engines.command.program.clone();
                }
                Err(e) => {
                    s.reason = Some(e.code);
                    s.detail = st.engines.command.program.clone();
                }
            },
            _ => {
                let enabled = if id == "deepl" {
                    st.engines.deepl_enabled
                } else {
                    st.engines.google_enabled
                };
                s.host = Some(self.cloud_host(id, key.as_ref().map(|k| k.0.as_str())));
                if !enabled {
                    s.reason = Some("disabled");
                } else if key.is_none() {
                    s.reason = Some("no_key");
                } else {
                    s.available = true;
                }
            }
        }
        s
    }

    fn cloud_base(&self, id: &str, key: Option<&str>) -> String {
        if let Some(b) = &self.cloud_base {
            return b.clone();
        }
        if id == "deepl" {
            DeepL::base_for(key.unwrap_or("")).into()
        } else {
            net::GOOGLE_BASE.into()
        }
    }

    fn cloud_host(&self, id: &str, key: Option<&str>) -> String {
        Endpoint::parse(&self.cloud_base(id, key))
            .map(|e| e.host)
            .unwrap_or_default()
    }

    fn engine<'a>(
        &self,
        c: &'a Connection,
        st: &Settings,
        id: &str,
        terms: &'a [Term],
    ) -> Result<Box<dyn Engine + 'a>> {
        let status = self.status(
            st,
            match id {
                "builtin" => "builtin",
                "libre" => "libre",
                "command" => "command",
                "deepl" => "deepl",
                "google" => "google",
                _ => return Err(Error::invalid("engine", "unknown engine").with("engine", id)),
            },
        );
        if !status.available {
            return Err(Error::new(
                "engine_unavailable",
                format!("{id} is not available: {}", status.reason.unwrap_or("")),
            )
            .with("engine", id)
            .with("reason", status.reason.unwrap_or("")));
        }
        let timeout = Duration::from_secs(120);
        Ok(match id {
            "builtin" => Box::new(Builtin {
                conn: c,
                fuzzy_min: st.fuzzy_min,
                terms,
            }),
            "libre" => Box::new(Libre {
                ep: Endpoint::loopback_only(&st.engines.libre_url)?,
                key: self.key("libre").map(|k| k.0),
                timeout,
            }),
            "command" => Box::new(Local {
                cfg: st.engines.command.clone(),
            }),
            _ => {
                let key = self.key(id).map(|k| k.0).unwrap_or_default();
                let ep = Endpoint::parse(&self.cloud_base(id, Some(&key)))?;
                if !ep.https && !ep.loopback {
                    return Err(Error::new(
                        "insecure_endpoint",
                        "cloud engines require https",
                    ));
                }
                if id == "deepl" {
                    Box::new(DeepL { ep, key, timeout })
                } else {
                    Box::new(Google { ep, key, timeout })
                }
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn translate_texts(
        &self,
        c: &Connection,
        st: &Settings,
        id: &str,
        src: &str,
        tgt: &str,
        texts: &[String],
        terms: &[Term],
    ) -> Result<Vec<Suggestion>> {
        let mut out: Vec<Option<Suggestion>> = vec![None; texts.len()];
        let mut todo = Vec::new();
        for (i, t) in texts.iter().enumerate() {
            if !has_words(t) {
                out[i] = Some(Suggestion {
                    target: Some(t.clone()),
                    origin: "copy".into(),
                    score: None,
                });
            } else if id != "builtin" && st.tm_first {
                match store::tm_lookup(c, src, tgt, t, 100, 1)?.into_iter().next() {
                    Some(m) if m.score >= 99 => {
                        out[i] = Some(Suggestion {
                            target: Some(m.entry.target),
                            origin: "tm".into(),
                            score: Some(m.score),
                        })
                    }
                    _ => todo.push(i),
                }
            } else {
                todo.push(i);
            }
        }
        if !todo.is_empty() {
            let eng = self.engine(c, st, id, terms)?;
            let batch: Vec<String> = todo.iter().map(|i| texts[*i].clone()).collect();
            let res = eng.translate(&Request {
                src,
                tgt,
                texts: &batch,
            })?;
            for (k, s) in todo.into_iter().zip(res) {
                out[k] = Some(s);
            }
        }
        Ok(out
            .into_iter()
            .map(|s| s.unwrap_or_else(Suggestion::none))
            .collect())
    }

    fn cloud_guard(&self, id: &str, allow: bool) -> Result<()> {
        if engines::is_cloud(id) && !allow {
            return Err(Error::new(
                "cloud_confirm_required",
                "this engine sends the text to an online service; confirm first",
            )
            .with("engine", id));
        }
        Ok(())
    }

    pub fn run(&self, cmd: &str, args: &Value, progress: Progress) -> Result<Value> {
        match cmd {
            "info" => {
                let c = self.db()?;
                Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "data": self.data.display().to_string(),
                    "db": self.data.join(store::DB_FILE).display().to_string(),
                    "counts": store::counts(&c)?,
                    "test_cloud_base": self.cloud_base.is_some(),
                    "plaintext_keys": self.secrets.file.exists(),
                    "formats": formats::table(),
                    "langs": lang::LANGS,
                }))
            }
            "settings" => Ok(json!(self.settings()?)),
            "save_settings" => {
                let s: Settings = need(args, "settings")?;
                self.save_settings(&s)?;
                Ok(json!(s))
            }
            "engines" => Ok(json!(self.statuses(&self.settings()?))),
            "engine_test" => self.engine_test(args),
            "set_key" => {
                let engine: String = need(args, "engine")?;
                if !matches!(engine.as_str(), "libre" | "deepl" | "google") {
                    return Err(Error::invalid("engine", "this engine has no key"));
                }
                let key: String = need(args, "key")?;
                let key = key.trim();
                if key.is_empty()
                    || key.len() > 512
                    || key.chars().any(|c| c.is_control() || c.is_whitespace())
                {
                    return Err(Error::invalid("key", "the key is empty or contains spaces"));
                }
                let w = self
                    .secrets
                    .store(&engine, key, flag(args, "allow_plaintext"))?;
                Ok(json!({ "stored": w.as_str() }))
            }
            "delete_key" => {
                let engine: String = need(args, "engine")?;
                self.secrets.remove(&engine)?;
                Ok(Value::Null)
            }
            "translate_text" => self.translate_text(args),
            "update_history" => self.update_history(args),
            "segment_info" => self.segment_info(args),
            "history" => {
                let c = self.db()?;
                let q: String = arg(args, "q")?.unwrap_or_default();
                let limit: i64 = arg(args, "limit")?.unwrap_or(500);
                let (items, total) = store::history_list(&c, q.trim(), limit.clamp(1, 5000))?;
                Ok(json!({ "items": items, "total": total }))
            }
            "history_item" => {
                let c = self.db()?;
                let (h, segs) = store::history_get(&c, need(args, "id")?)?;
                let terms = store::terms(&c, &h.src, &h.tgt, "")?;
                let segs: Vec<Seg> = serde_json::from_str(&segs).unwrap_or_default();
                Ok(
                    json!({ "item": h, "segments": segs.into_iter().map(|s| view(s, &terms)).collect::<Vec<_>>() }),
                )
            }
            "delete_history" => {
                let c = self.db()?;
                let id: Option<i64> = arg(args, "id")?;
                if id.is_none() && !flag(args, "all") {
                    return Err(Error::required("id"));
                }
                Ok(json!({ "deleted": store::history_delete(&c, id)? }))
            }
            "tm" => {
                let c = self.db()?;
                let src: String = arg(args, "src")?.unwrap_or_default();
                let tgt: String = arg(args, "tgt")?.unwrap_or_default();
                let q: String = arg(args, "q")?.unwrap_or_default();
                let (items, total) = store::tm_list(
                    &c,
                    &src,
                    &tgt,
                    q.trim(),
                    arg::<i64>(args, "limit")?.unwrap_or(500).clamp(1, 5000),
                )?;
                Ok(json!({ "items": items, "total": total }))
            }
            "tm_add" => {
                let c = self.db()?;
                let (src, tgt) =
                    lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?;
                let source: String = need(args, "source")?;
                let target: String = need(args, "target")?;
                check_len("source", &source, 5000)?;
                check_len("target", &target, 5000)?;
                if source.trim().is_empty() || target.trim().is_empty() {
                    return Err(Error::required(if source.trim().is_empty() {
                        "source"
                    } else {
                        "target"
                    }));
                }
                store::tm_add(&c, &src, &tgt, &source, &target, "manual")?;
                Ok(Value::Null)
            }
            "tm_delete" => {
                store::tm_delete(&self.db()?, need(args, "id")?)?;
                Ok(Value::Null)
            }
            "tm_import" => {
                let c = self.db()?;
                let (src, tgt) =
                    lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?;
                let p = path_arg(args, "path")?;
                let text = String::from_utf8(read_limited(&p)?)
                    .map_err(|_| Error::bad_file("tmx", "the file is not valid UTF-8"))?;
                let parsed = tmx::parse(&text, &src, &tgt)?;
                let mut added = 0;
                c.execute_batch("BEGIN")?;
                for (s, t) in &parsed.pairs {
                    if store::tm_add(&c, &src, &tgt, s, t, "tmx")? {
                        added += 1;
                    }
                }
                c.execute_batch("COMMIT")?;
                Ok(json!({ "units": parsed.units, "added": added, "skipped": parsed.skipped }))
            }
            "tm_export" => {
                let c = self.db()?;
                let (src, tgt) =
                    lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?;
                let p = path_arg(args, "path")?;
                let all = store::tm_all(&c, &src, &tgt)?;
                write_new(
                    &p,
                    tmx::write(&all, &src, &tgt).as_bytes(),
                    flag(args, "overwrite"),
                )?;
                Ok(json!({ "path": p.display().to_string(), "entries": all.len() }))
            }
            "terms" => {
                let c = self.db()?;
                let src: String = arg(args, "src")?.unwrap_or_default();
                let tgt: String = arg(args, "tgt")?.unwrap_or_default();
                let q: String = arg(args, "q")?.unwrap_or_default();
                Ok(json!(store::terms(&c, &src, &tgt, q.trim())?))
            }
            "term_save" => {
                let c = self.db()?;
                let mut t: Term = need(args, "term")?;
                let (s, g) = lang::pair(&t.src, &t.tgt)?;
                t.src = s;
                t.tgt = g;
                if t.source.trim().is_empty() {
                    return Err(Error::required("source"));
                }
                if t.target.trim().is_empty() {
                    return Err(Error::required("target"));
                }
                check_len("source", &t.source, 300)?;
                check_len("target", &t.target, 300)?;
                check_len("note", &t.note, 2000)?;
                let (id, created) = store::term_save(&c, &t)?;
                Ok(json!({ "id": id, "created": created }))
            }
            "term_delete" => {
                store::term_delete(&self.db()?, need(args, "id")?)?;
                Ok(Value::Null)
            }
            "terms_import" => {
                let c = self.db()?;
                let (src, tgt) =
                    lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?;
                let p = path_arg(args, "path")?;
                let text = String::from_utf8(read_limited(&p)?)
                    .map_err(|_| Error::bad_file("csv", "the file is not valid UTF-8"))?;
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let parsed = match ext.as_str() {
                    "csv" | "tsv" | "txt" => gloss::glossary_csv(&text, &src, &tgt),
                    "tbx" | "xml" => gloss::glossary_tbx(&text, &src, &tgt)?,
                    _ => {
                        return Err(Error::new(
                            "unsupported_format",
                            "use a .csv, .tsv or .tbx file",
                        )
                        .with("ext", ext))
                    }
                };
                let (mut added, mut updated) = (0, 0);
                for t in &parsed.terms {
                    if t.source.chars().count() > 300 || t.target.chars().count() > 300 {
                        continue;
                    }
                    if store::term_save(&c, t)?.1 {
                        added += 1;
                    } else {
                        updated += 1;
                    }
                }
                Ok(json!({ "added": added, "updated": updated, "skipped": parsed.skipped.len() }))
            }
            "terms_export" => {
                let c = self.db()?;
                let src: String = arg(args, "src")?.unwrap_or_default();
                let tgt: String = arg(args, "tgt")?.unwrap_or_default();
                let p = path_arg(args, "path")?;
                let fmt: String = arg(args, "format")?.unwrap_or_else(|| "csv".into());
                let all = store::terms(&c, &src, &tgt, "")?;
                let body = match fmt.as_str() {
                    "csv" => gloss::to_csv(&all),
                    "tbx" => {
                        let (s, g) = lang::pair(&src, &tgt)?;
                        let only: Vec<Term> = all
                            .into_iter()
                            .filter(|t| t.src == s && t.tgt == g)
                            .collect();
                        let x = gloss::to_tbx(&only, &s);
                        write_new(&p, x.as_bytes(), flag(args, "overwrite"))?;
                        return Ok(json!({ "path": p.display().to_string(), "terms": only.len() }));
                    }
                    _ => return Err(Error::invalid("format", "csv or tbx")),
                };
                write_new(&p, body.as_bytes(), flag(args, "overwrite"))?;
                Ok(json!({ "path": p.display().to_string(), "terms": all.len() }))
            }
            "dicts" => Ok(json!(store::dicts(&self.db()?)?)),
            "dict_save" => {
                let c = self.db()?;
                let id: Option<i64> = arg(args, "id")?;
                let name: String = need(args, "name")?;
                if name.trim().is_empty() {
                    return Err(Error::required("name"));
                }
                check_len("name", &name, 100)?;
                let enabled = args.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                let (src, tgt) = match id {
                    Some(i) => {
                        let d = store::dict_get(&c, i)?;
                        (d.src, d.tgt)
                    }
                    None => {
                        lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?
                    }
                };
                Ok(json!({ "id": store::dict_save(&c, id, name.trim(), &src, &tgt, enabled)? }))
            }
            "dict_delete" => {
                store::dict_delete(&self.db()?, need(args, "id")?)?;
                Ok(Value::Null)
            }
            "dict_entries" => {
                let c = self.db()?;
                let q: String = arg(args, "q")?.unwrap_or_default();
                let (items, total) = store::dict_entries(
                    &c,
                    need(args, "dict")?,
                    q.trim(),
                    arg::<i64>(args, "limit")?.unwrap_or(1000).clamp(1, 10000),
                )?;
                Ok(json!({ "items": items, "total": total }))
            }
            "dict_entry_save" => {
                let c = self.db()?;
                let dict: i64 = need(args, "dict")?;
                store::dict_get(&c, dict)?;
                let source: String = need(args, "source")?;
                let target: String = need(args, "target")?;
                if source.trim().is_empty() || target.trim().is_empty() {
                    return Err(Error::required(if source.trim().is_empty() {
                        "source"
                    } else {
                        "target"
                    }));
                }
                check_len("source", &source, 500)?;
                check_len("target", &target, 500)?;
                Ok(json!({ "added": store::dict_entry_add(&c, dict, &source, &target)? }))
            }
            "dict_entry_delete" => {
                store::dict_entry_delete(&self.db()?, need(args, "id")?)?;
                Ok(Value::Null)
            }
            "dict_import" => {
                let c = self.db()?;
                let dict: i64 = need(args, "dict")?;
                store::dict_get(&c, dict)?;
                let p = path_arg(args, "path")?;
                let text = String::from_utf8(read_limited(&p)?)
                    .map_err(|_| Error::bad_file("csv", "the file is not valid UTF-8"))?;
                let (rows, skipped) = gloss::dictionary_csv(&text);
                let mut added = 0;
                c.execute_batch("BEGIN")?;
                for (s, t) in &rows {
                    if store::dict_entry_add(&c, dict, s, t)? {
                        added += 1;
                    }
                }
                c.execute_batch("COMMIT")?;
                Ok(json!({ "added": added, "skipped": skipped, "duplicates": rows.len() - added }))
            }
            "open_document" => self.open_document(args).map(|d| json!(d)),
            "documents" => Ok(json!(store::docs(&self.db()?)?)),
            "document" => {
                let c = self.db()?;
                let id: i64 = need(args, "id")?;
                let d = store::doc(&c, id)?;
                let terms = store::terms(&c, &d.src, &d.tgt, "")?;
                let segs: Vec<SegView> = store::segs(&c, id)?
                    .into_iter()
                    .map(|s| view(s, &terms))
                    .collect();
                let out = d
                    .exported
                    .clone()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| default_output(Path::new(&d.path), &d.tgt));
                Ok(
                    json!({ "doc": d, "segments": segs, "suggested": out.display().to_string(), "suggested_exists": out.exists(), "undo": store::undo_last(&c, id)? }),
                )
            }
            "delete_document" => {
                store::doc_delete(&self.db()?, need(args, "id")?)?;
                Ok(Value::Null)
            }
            "update_segment" => self.update_segment(args),
            "split_segment" => self.split_segment(args),
            "join_segments" => self.join_segments(args),
            "undo_segments" => {
                let c = self.db()?;
                let doc: i64 = need(args, "doc")?;
                let u = store::segs_undo(&c, doc, flag(args, "force"))?;
                store::doc_touch(&c, doc, None)?;
                Ok(json!(u))
            }
            "quality" => {
                let c = self.db()?;
                let st = self.settings()?;
                let hints = self.quality(&c, &st, need(args, "doc")?)?;
                let rules: Vec<Value> = quality::RULES
                    .iter()
                    .map(|(id, error)| json!({ "id": id, "error": error, "on": !st.quality_off.iter().any(|x| x == id) }))
                    .collect();
                Ok(json!({ "counts": quality_counts(&hints), "hints": hints, "rules": rules }))
            }
            "quality_ignore" => {
                let c = self.db()?;
                let doc: i64 = need(args, "doc")?;
                let key: String = need(args, "key")?;
                if key.len() != 24 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(Error::invalid("key", "unknown hint"));
                }
                store::doc(&c, doc)?;
                store::quality_ignore(&c, doc, &key, flag(args, "ignored"))?;
                Ok(Value::Null)
            }
            "pretranslate" => self.pretranslate(args, progress),
            "export_document" => self.export_document(args),
            "batch" => self.batch(args, progress),
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd),
            ),
        }
    }

    fn engine_test(&self, args: &Value) -> Result<Value> {
        let st = self.settings()?;
        let id: String = need(args, "engine")?;
        let t0 = Instant::now();
        match id.as_str() {
            "libre" => {
                let e = Libre {
                    ep: Endpoint::loopback_only(&st.engines.libre_url).map_err(|e| {
                        if st.engines.libre_url.trim().is_empty() {
                            Error::new("not_configured", "no address is configured")
                        } else {
                            e
                        }
                    })?,
                    key: self.key("libre").map(|k| k.0),
                    timeout: Duration::from_secs(10),
                };
                let langs = e.languages()?;
                Ok(json!({ "ok": true, "languages": langs, "ms": t0.elapsed().as_millis() as u64 }))
            }
            "command" => {
                command::check(&st.engines.command)?;
                let e = Local {
                    cfg: st.engines.command.clone(),
                };
                let texts = vec!["Hello.".to_string()];
                let r = e.translate(&Request {
                    src: &st.src,
                    tgt: &st.tgt,
                    texts: &texts,
                })?;
                Ok(
                    json!({ "ok": true, "sample": r[0].target, "ms": t0.elapsed().as_millis() as u64 }),
                )
            }
            "deepl" | "google" => {
                self.cloud_guard(&id, flag(args, "allow_cloud"))?;
                let c = self.db()?;
                let texts = vec!["Hello.".to_string()];
                let r = self.engine(&c, &st, &id, &[])?.translate(&Request {
                    src: &st.src,
                    tgt: &st.tgt,
                    texts: &texts,
                })?;
                Ok(
                    json!({ "ok": true, "sample": r[0].target, "ms": t0.elapsed().as_millis() as u64 }),
                )
            }
            "builtin" => Ok(json!({ "ok": true, "ms": 0 })),
            _ => Err(Error::invalid("engine", "unknown engine")),
        }
    }

    fn translate_text(&self, args: &Value) -> Result<Value> {
        let st = self.settings()?;
        let text: String = need(args, "text")?;
        if text.trim().is_empty() {
            return Err(Error::required("text"));
        }
        if text.len() > MAX_TEXT {
            return Err(Error::new("too_long", "the text is too long")
                .with("field", "text")
                .with("max", MAX_TEXT as u64));
        }
        let (src, tgt) = lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?;
        let engine: String = arg(args, "engine")?.unwrap_or_else(|| st.engine.clone());
        self.cloud_guard(&engine, flag(args, "allow_cloud"))?;
        let c = self.db()?;
        let terms = store::terms(&c, &src, &tgt, "")?;
        let b = formats::plain(&text.replace("\r\n", "\n"));
        let doc = b.finish(Format::Text, false, false);
        let mut segs = segments_of(&doc, &src);
        let t0 = Instant::now();
        let texts: Vec<String> = segs.iter().map(|s| s.source.clone()).collect();
        let sugg = self.translate_texts(&c, &st, &engine, &src, &tgt, &texts, &terms)?;
        for (s, g) in segs.iter_mut().zip(sugg) {
            s.target = g.target.unwrap_or_default();
            s.status = status_of(&g.origin).into();
            s.engine = if g.origin == "none" {
                String::new()
            } else {
                g.origin
            };
            s.score = g.score.map(i64::from);
        }
        let ms = t0.elapsed().as_millis() as u64;
        let joined = self.join_text(&doc, &segs);
        let translated = segs.iter().filter(|s| s.status != "new").count() as i64;
        let mut hid = None;
        if args.get("history").and_then(Value::as_bool).unwrap_or(true) {
            let h = store::History {
                id: 0,
                at: now_ms(),
                src: src.clone(),
                tgt: tgt.clone(),
                engine: engine.clone(),
                source: text.clone(),
                target: joined.clone(),
                segments: segs.len() as i64,
                translated,
            };
            hid = Some(store::history_add(
                &c,
                &h,
                &serde_json::to_string(&segs).unwrap_or_default(),
            )?);
        }
        let views: Vec<SegView> = segs.into_iter().map(|s| view(s, &terms)).collect();
        Ok(
            json!({ "segments": views, "target": joined, "engine": engine, "history_id": hid, "translated": translated, "ms": ms }),
        )
    }

    fn join_text(&self, doc: &formats::Doc, segs: &[Seg]) -> String {
        let t = unit_targets(doc.units.len(), segs);
        formats::render_pieces(&doc.units, &doc.skeleton, &t, 0)
    }

    fn update_history(&self, args: &Value) -> Result<Value> {
        let c = self.db()?;
        let id: i64 = need(args, "id")?;
        let (h, old) = store::history_get(&c, id)?;
        let mut segs: Vec<Seg> = serde_json::from_str(&old).unwrap_or_default();
        let edits: Vec<Value> = need(args, "segments")?;
        for e in edits {
            let n: i64 = need(&e, "n")?;
            let target: String = need(&e, "target")?;
            check_len("target", &target, 20_000)?;
            let status: String = need(&e, "status")?;
            if !matches!(status.as_str(), "new" | "draft" | "translated" | "approved") {
                return Err(Error::invalid("status", "unknown status"));
            }
            let s = segs
                .iter_mut()
                .find(|s| s.n == n)
                .ok_or_else(|| Error::not_found("segment", n))?;
            if s.target != target {
                s.engine = "manual".into();
                s.score = None;
            }
            s.target = target;
            s.status = if s.target.trim().is_empty() {
                "new".into()
            } else {
                status
            };
            if s.status == "approved" {
                store::tm_add(&c, &h.src, &h.tgt, &s.source, &s.target, "history")?;
            }
        }
        let b = formats::plain(&h.source.replace("\r\n", "\n"));
        let doc = b.finish(Format::Text, false, false);
        let joined = self.join_text(&doc, &segs);
        let translated = segs.iter().filter(|s| s.status != "new").count() as i64;
        store::history_update(
            &c,
            id,
            &joined,
            translated,
            &serde_json::to_string(&segs).unwrap_or_default(),
        )?;
        let terms = store::terms(&c, &h.src, &h.tgt, "")?;
        Ok(
            json!({ "target": joined, "translated": translated, "segments": segs.into_iter().map(|s| view(s, &terms)).collect::<Vec<_>>() }),
        )
    }

    fn segment_info(&self, args: &Value) -> Result<Value> {
        let st = self.settings()?;
        let c = self.db()?;
        let (src, tgt) = lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?;
        let source: String = need(args, "source")?;
        let target: String = arg(args, "target")?.unwrap_or_default();
        let terms = store::terms(&c, &src, &tgt, "")?;
        let tm = store::tm_lookup(&c, &src, &tgt, &source, st.fuzzy_min, 5)?;
        let hits = gloss::hits(&source, &target, &terms);
        let missing: Vec<String> = gloss::missing(&source, &target, &terms)
            .into_iter()
            .map(|h| h.source)
            .collect();
        let mut dict = Vec::new();
        for e in store::dict_pair_entries(&c, &src, &tgt)? {
            if !text::find_term(&source, &e.source, false).is_empty() {
                dict.push(e);
                if dict.len() >= 30 {
                    break;
                }
            }
        }
        Ok(json!({ "tm": tm, "terms": hits, "missing": missing, "dict": dict }))
    }

    fn open_document(&self, args: &Value) -> Result<store::DocRow> {
        let p = path_arg(args, "path")?;
        let (src, tgt) = lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?;
        let bytes = read_limited(&p)?;
        let format = formats::detect(&p, &bytes)?;
        let doc = formats::extract(format, &bytes)?;
        let segs = segments_of(&doc, &src);
        if segs.is_empty() {
            return Err(
                Error::new("nothing_to_translate", "the file has no translatable text")
                    .with("path", p.display().to_string()),
            );
        }
        let mut c = self.db()?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("document")
            .to_string();
        let id = store::doc_insert(
            &mut c,
            &name,
            &p.display().to_string(),
            doc.format.as_str(),
            &src,
            &tgt,
            &bytes,
            &segs,
        )?;
        store::doc(&c, id)
    }

    fn update_segment(&self, args: &Value) -> Result<Value> {
        let c = self.db()?;
        let doc: i64 = need(args, "doc")?;
        let n: i64 = need(args, "n")?;
        let d = store::doc(&c, doc)?;
        let segs = store::segs(&c, doc)?;
        let cur = segs
            .iter()
            .find(|s| s.n == n)
            .ok_or_else(|| Error::not_found("segment", n))?
            .clone();
        let target: String = arg(args, "target")?.unwrap_or_else(|| cur.target.clone());
        check_len("target", &target, 20_000)?;
        let mut status: String = arg(args, "status")?.unwrap_or_else(|| {
            if target == cur.target {
                cur.status.clone()
            } else {
                "translated".into()
            }
        });
        if !matches!(status.as_str(), "new" | "draft" | "translated" | "approved") {
            return Err(Error::invalid("status", "unknown status"));
        }
        if target.trim().is_empty() {
            status = "new".into();
        }
        let terms = store::terms(&c, &d.src, &d.tgt, "")?;
        if status == "approved" && !flag(args, "force") {
            if text::placeholders(&cur.source) != text::placeholders(&target) {
                return Err(Error::new(
                    "tags_mismatch",
                    "the target must contain the same tags ⟦n⟧ as the source",
                )
                .with("segments", vec![n]));
            }
            let missing: Vec<String> = gloss::missing(&cur.source, &target, &terms)
                .into_iter()
                .map(|h| h.source)
                .collect();
            if !missing.is_empty() {
                return Err(Error::new(
                    "term_missing",
                    "required glossary terms are missing in the target",
                )
                .with("terms", missing.join(", ")));
            }
        }
        let (engine, score) = if target != cur.target {
            ("manual".to_string(), None)
        } else {
            (cur.engine.clone(), cur.score)
        };
        store::seg_update(&c, doc, n, &target, &status, &engine, score)?;
        if status == "approved" {
            store::tm_add(&c, &d.src, &d.tgt, &cur.source, &target, "approved")?;
        }
        store::doc_touch(&c, doc, None)?;
        let seg = Seg {
            target,
            status,
            engine,
            score,
            ..cur
        };
        Ok(json!(view(seg, &terms)))
    }

    fn split_segment(&self, args: &Value) -> Result<Value> {
        let c = self.db()?;
        let doc: i64 = need(args, "doc")?;
        let n: i64 = need(args, "n")?;
        store::doc(&c, doc)?;
        let cur = store::segs(&c, doc)?
            .into_iter()
            .find(|s| s.n == n)
            .ok_or_else(|| Error::not_found("segment", n))?;
        let bad = || Error::new("split_position", "a segment cannot be split here");
        let at = cut(&cur.source, need(args, "at")?).ok_or_else(bad)?;
        let (left, right) = cur.source.split_at(at);
        let (sl, sr) = (left.trim_end(), right.trim_start());
        if sl.trim_start().is_empty() || sr.trim_end().is_empty() {
            return Err(bad());
        }
        let gap = &cur.source[sl.len()..cur.source.len() - sr.len()];
        let (tl, tr) = match arg::<usize>(args, "target_at")? {
            Some(p) => {
                let (l, r) = cur.target.split_at(cut(&cur.target, p).ok_or_else(bad)?);
                if gap.is_empty() {
                    (l, r)
                } else {
                    (l.trim_end(), r.trim_start())
                }
            }
            None => (cur.target.as_str(), ""),
        };
        let part = |k: i64, source: &str, target: &str| {
            let mut s = Seg {
                n: n + k,
                source: source.into(),
                target: target.into(),
                score: None,
                ..cur.clone()
            };
            if s.target.trim().is_empty() {
                let copy = !has_words(source);
                s.target = if copy { source.into() } else { String::new() };
                s.status = if copy { "translated" } else { "new" }.into();
                s.engine = if copy { "copy" } else { "" }.into();
            } else if s.status == "approved" {
                s.status = "translated".into();
            }
            s
        };
        let mut a = part(0, sl, tl);
        let mut b = part(1, sr, tr);
        a.trail = gap.into();
        b.lead = String::new();
        store::segs_change(&c, doc, "split", &[cur], &[a, b])?;
        store::doc_touch(&c, doc, None)?;
        Ok(json!({ "n": n }))
    }

    fn join_segments(&self, args: &Value) -> Result<Value> {
        let c = self.db()?;
        let doc: i64 = need(args, "doc")?;
        let n: i64 = need(args, "n")?;
        store::doc(&c, doc)?;
        let mut it = store::segs(&c, doc)?.into_iter().skip_while(|s| s.n != n);
        let a = it.next().ok_or_else(|| Error::not_found("segment", n))?;
        let Some(b) = it.next().filter(|b| b.unit == a.unit) else {
            return Err(Error::new(
                "join_paragraph",
                "only segments of the same paragraph can be joined",
            ));
        };
        let gap = format!("{}{}", a.trail, b.lead);
        let empty = |s: &Seg| s.target.trim().is_empty();
        let kept = |s: &Seg| {
            if empty(s) {
                s.source.clone()
            } else {
                s.target.clone()
            }
        };
        let (target, status, engine) = match (empty(&a), empty(&b)) {
            (true, true) => (String::new(), "new", String::new()),
            (x, y) => (
                format!("{}{gap}{}", kept(&a), kept(&b)),
                if x || y || a.status == "draft" || b.status == "draft" {
                    "draft"
                } else {
                    "translated"
                },
                if a.engine == b.engine {
                    a.engine.clone()
                } else {
                    "manual".into()
                },
            ),
        };
        let joined = Seg {
            n,
            unit: a.unit,
            lead: a.lead.clone(),
            source: format!("{}{gap}{}", a.source, b.source),
            trail: b.trail.clone(),
            target,
            status: status.into(),
            engine,
            score: None,
            context: a.context.clone(),
            note: a.note.clone(),
        };
        store::segs_change(&c, doc, "join", &[a, b], &[joined])?;
        store::doc_touch(&c, doc, None)?;
        Ok(json!({ "n": n }))
    }

    fn quality(&self, c: &Connection, st: &Settings, doc: i64) -> Result<Vec<quality::Hint>> {
        let d = store::doc(c, doc)?;
        let segs = store::segs(c, doc)?;
        let mut bad_order = Vec::new();
        if d.format == Format::Odt.as_str() {
            let x = formats::extract(Format::Odt, &store::doc_original(c, doc)?)?;
            bad_order = formats::check_order(&x.units, &unit_targets(x.units.len(), &segs));
        }
        Ok(quality::check(&quality::Input {
            segs: &segs,
            terms: &store::terms(c, &d.src, &d.tgt, "")?,
            src: &d.src,
            tgt: &d.tgt,
            off: &st.quality_off,
            ignored: &store::quality_ignored(c, doc)?,
            bad_order: &bad_order,
        }))
    }

    fn pretranslate(&self, args: &Value, progress: Progress) -> Result<Value> {
        let st = self.settings()?;
        let c = self.db()?;
        let doc: i64 = need(args, "doc")?;
        let engine: String = arg(args, "engine")?.unwrap_or_else(|| st.engine.clone());
        let d = store::doc(&c, doc)?;
        let include_draft = flag(args, "redo_drafts");
        let segs: Vec<Seg> = store::segs(&c, doc)?
            .into_iter()
            .filter(|s| s.status == "new" || (include_draft && s.status == "draft"))
            .collect();
        if engines::is_cloud(&engine) {
            let st0 = self.status(&st, if engine == "deepl" { "deepl" } else { "google" });
            if !st0.available {
                return Err(
                    Error::new("engine_unavailable", format!("{engine} is not available"))
                        .with("engine", engine.clone())
                        .with("reason", st0.reason.unwrap_or("")),
                );
            }
            let mut parts: Vec<&str> = vec![&engine, &d.path];
            for s in &segs {
                parts.push(&s.source);
            }
            let id = doc.to_string();
            parts.push(&id);
            let fp = fingerprint(&parts);
            let given: Option<String> = arg(args, "confirm")?;
            if given.as_deref() != Some(fp.as_str()) {
                let chars: usize = segs.iter().map(|s| s.source.chars().count()).sum();
                return Err(Error::new(
                    "confirm_required",
                    "confirm sending this document to the online service",
                )
                .with("fingerprint", fp)
                .with("engine", engine.clone())
                .with("host", st0.host.unwrap_or_default())
                .with("segments", segs.len() as u64)
                .with("chars", chars as u64)
                .with("name", d.name.clone()));
            }
            store::doc_cloud_ok(&c, doc, Some(&fp))?;
        }
        let terms = store::terms(&c, &d.src, &d.tgt, "")?;
        let t0 = Instant::now();
        let total = segs.len();
        let mut done = 0usize;
        let mut translated = 0usize;
        for chunk in segs.chunks(50) {
            let texts: Vec<String> = chunk.iter().map(|s| s.source.clone()).collect();
            let sugg = self.translate_texts(&c, &st, &engine, &d.src, &d.tgt, &texts, &terms)?;
            c.execute_batch("BEGIN")?;
            for (s, g) in chunk.iter().zip(sugg) {
                if let Some(t) = g.target {
                    store::seg_update(
                        &c,
                        doc,
                        s.n,
                        &t,
                        status_of(&g.origin),
                        &g.origin,
                        g.score.map(i64::from),
                    )?;
                    translated += 1;
                }
            }
            c.execute_batch("COMMIT")?;
            done += chunk.len();
            progress(json!({ "kind": "pretranslate", "doc": doc, "done": done, "total": total }));
        }
        store::doc_touch(&c, doc, None)?;
        Ok(
            json!({ "segments": total, "translated": translated, "untranslated": total - translated, "engine": engine, "ms": t0.elapsed().as_millis() as u64 }),
        )
    }

    fn export_document(&self, args: &Value) -> Result<Value> {
        let c = self.db()?;
        let doc: i64 = need(args, "doc")?;
        let p = path_arg(args, "path")?;
        let d = store::doc(&c, doc)?;
        if Path::new(&d.path) == p {
            return Err(
                Error::new("same_as_source", "choose a different file than the source")
                    .with("path", p.display().to_string()),
            );
        }
        let bytes = self.render(&c, doc)?;
        write_new(&p, &bytes.0, flag(args, "overwrite"))?;
        store::doc_touch(&c, doc, Some(&p.display().to_string()))?;
        let quality = match self.settings().and_then(|st| self.quality(&c, &st, doc)) {
            Ok(h) => quality_counts(&h),
            Err(_) => Value::Null,
        };
        Ok(
            json!({ "path": p.display().to_string(), "bytes": bytes.0.len(), "untranslated": bytes.1, "quality": quality }),
        )
    }

    fn render(&self, c: &Connection, doc: i64) -> Result<(Vec<u8>, usize)> {
        let d = store::doc(c, doc)?;
        let original = store::doc_original(c, doc)?;
        let format =
            Format::parse(&d.format).ok_or_else(|| Error::invalid("format", "unknown format"))?;
        let x = formats::extract(format, &original)?;
        let segs = store::segs(c, doc)?;
        let targets = unit_targets(x.units.len(), &segs);
        let bad = formats::check_tags(&x.units, &targets);
        if !bad.is_empty() {
            let ns: Vec<i64> = segs
                .iter()
                .filter(|s| {
                    bad.contains(&(s.unit as usize))
                        && text::placeholders(&s.source)
                            != text::placeholders(if s.target.is_empty() {
                                &s.source
                            } else {
                                &s.target
                            })
                })
                .map(|s| s.n)
                .collect();
            return Err(Error::new(
                "tags_mismatch",
                "some segments do not keep the tags ⟦n⟧ of their source",
            )
            .with("segments", ns));
        }
        let bad = formats::check_order(&x.units, &targets);
        if !bad.is_empty() {
            let ns: Vec<i64> = segs
                .iter()
                .filter(|s| {
                    bad.contains(&(s.unit as usize)) && !text::placeholders(&s.target).is_empty()
                })
                .map(|s| s.n)
                .collect();
            return Err(
                Error::new("tags_order", "the tags ⟦n⟧ are in the wrong order")
                    .with("segments", ns),
            );
        }
        let untranslated = segs.iter().filter(|s| s.status == "new").count();
        Ok((
            formats::rebuild(format, &original, &targets, &d.tgt)?,
            untranslated,
        ))
    }

    fn batch(&self, args: &Value, progress: Progress) -> Result<Value> {
        let st = self.settings()?;
        let paths: Vec<String> = need(args, "paths")?;
        if paths.is_empty() {
            return Err(Error::required("paths"));
        }
        if paths.len() > 500 {
            return Err(Error::invalid("paths", "at most 500 files"));
        }
        let (src, tgt) = lang::pair(&need::<String>(args, "src")?, &need::<String>(args, "tgt")?)?;
        let engine: String = arg(args, "engine")?.unwrap_or_else(|| st.engine.clone());
        let out_dir = path_arg(args, "out_dir")?;
        if !out_dir.is_dir() {
            return Err(
                Error::new("not_a_folder", "the output folder does not exist")
                    .with("path", out_dir.display().to_string()),
            );
        }
        let overwrite = flag(args, "overwrite");
        let mut prepared = Vec::new();
        for p in &paths {
            let pb = PathBuf::from(p.trim());
            let r = (|| -> Result<(Format, Vec<u8>, formats::Doc)> {
                if !pb.is_absolute() {
                    return Err(Error::new("not_absolute", "the path must be absolute")
                        .with("path", p.clone()));
                }
                let bytes = read_limited(&pb)?;
                let f = formats::detect(&pb, &bytes)?;
                let d = formats::extract(f, &bytes)?;
                Ok((f, bytes, d))
            })();
            prepared.push((pb, r));
        }
        if engines::is_cloud(&engine) {
            let mut parts: Vec<String> = vec![engine.clone(), src.clone(), tgt.clone()];
            let mut chars = 0usize;
            for (pb, r) in &prepared {
                if let Ok((_, b, d)) = r {
                    parts.push(pb.display().to_string());
                    parts.push(format!("{}", b.len()));
                    chars += d
                        .units
                        .iter()
                        .map(|u| u.text.chars().count())
                        .sum::<usize>();
                }
            }
            let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
            let fp = fingerprint(&refs);
            if arg::<String>(args, "confirm")?.as_deref() != Some(fp.as_str()) {
                let st0 = self.status(&st, if engine == "deepl" { "deepl" } else { "google" });
                return Err(Error::new(
                    "confirm_required",
                    "confirm sending these documents to the online service",
                )
                .with("fingerprint", fp)
                .with("engine", engine.clone())
                .with("host", st0.host.unwrap_or_default())
                .with(
                    "files",
                    prepared.iter().filter(|x| x.1.is_ok()).count() as u64,
                )
                .with("chars", chars as u64));
            }
        }
        let mut results = Vec::new();
        let total = prepared.len();
        for (i, (pb, r)) in prepared.into_iter().enumerate() {
            let out_path = out_dir.join(default_output(&pb, &tgt).file_name().unwrap_or_default());
            let res = (|| -> Result<Value> {
                let (format, bytes, doc) = r?;
                if out_path.exists() && !overwrite {
                    return Err(Error::new("exists", "the output file exists")
                        .with("path", out_path.display().to_string()));
                }
                let segs = segments_of(&doc, &src);
                if segs.is_empty() {
                    return Err(Error::new(
                        "nothing_to_translate",
                        "the file has no translatable text",
                    ));
                }
                let mut c = self.db()?;
                let name = pb
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("document")
                    .to_string();
                let id = store::doc_insert(
                    &mut c,
                    &name,
                    &pb.display().to_string(),
                    format.as_str(),
                    &src,
                    &tgt,
                    &bytes,
                    &segs,
                )?;
                let fp_ok = if engines::is_cloud(&engine) {
                    let parts: Vec<String> = std::iter::once(engine.clone())
                        .chain(std::iter::once(pb.display().to_string()))
                        .chain(
                            segs.iter()
                                .filter(|s| s.status == "new")
                                .map(|s| s.source.clone()),
                        )
                        .chain(std::iter::once(id.to_string()))
                        .collect();
                    Some(fingerprint(
                        &parts.iter().map(String::as_str).collect::<Vec<_>>(),
                    ))
                } else {
                    None
                };
                let pr = self.pretranslate(
                    &json!({ "doc": id, "engine": engine, "confirm": fp_ok }),
                    &|_| {},
                )?;
                let (out, untranslated) = self.render(&c, id)?;
                write_new(&out_path, &out, overwrite)?;
                store::doc_touch(&c, id, Some(&out_path.display().to_string()))?;
                Ok(
                    json!({ "doc": id, "format": format.as_str(), "segments": pr["segments"].as_u64().unwrap_or(0) + segs.iter().filter(|s| s.status != "new").count() as u64, "translated": pr["translated"], "untranslated": untranslated, "output": out_path.display().to_string() }),
                )
            })();
            let row = match res {
                Ok(mut v) => {
                    v["path"] = json!(pb.display().to_string());
                    v["ok"] = json!(true);
                    v
                }
                Err(e) => {
                    json!({ "path": pb.display().to_string(), "ok": false, "error": serde_json::from_str::<Value>(&e.to_json()).unwrap_or(Value::Null) })
                }
            };
            results.push(row);
            progress(json!({ "kind": "batch", "done": i + 1, "total": total }));
        }
        Ok(json!({ "results": results }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_names() {
        assert_eq!(
            default_output(Path::new("/a/b/guide.md"), "de"),
            PathBuf::from("/a/b/guide.de.md")
        );
        assert_eq!(
            default_output(Path::new("/a/README"), "fr"),
            PathBuf::from("/a/README.fr")
        );
    }

    #[test]
    fn unit_target_states() {
        let s = |n, unit, t: &str, st: &str| Seg {
            n,
            unit,
            lead: String::new(),
            source: "S.".into(),
            trail: " ".into(),
            target: t.into(),
            status: st.into(),
            engine: String::new(),
            score: None,
            context: String::new(),
            note: String::new(),
        };
        let segs = vec![
            s(1, 0, "A.", "approved"),
            s(2, 0, "B.", "approved"),
            s(3, 1, "", "new"),
            s(4, 2, "C.", "translated"),
            s(5, 2, "", "new"),
        ];
        let t = unit_targets(3, &segs);
        assert_eq!(t[0].as_ref().unwrap().text, "A. B. ");
        assert_eq!(t[0].as_ref().unwrap().state, State::Approved);
        assert!(t[1].is_none());
        assert_eq!(t[2].as_ref().unwrap().text, "C. S. ");
        assert_eq!(t[2].as_ref().unwrap().state, State::Draft);
    }
}
