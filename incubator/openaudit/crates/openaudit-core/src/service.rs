use crate::accept;
use crate::audit::{self, Run};
use crate::baseline::{self, Baseline};
use crate::compare;
use crate::deps::{self, advisories};
use crate::obs::CATALOG;
use crate::pages;
use crate::probe::{FixtureProbe, Probe, SystemProbe};
use crate::report::{self, Format, Options};
use crate::store::{Settings, Store};
use crate::{now_ms, Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub probe: Arc<dyn Probe>,
    lock: Arc<Mutex<()>>,
}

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

fn abs_path(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = need(args, key)?;
    let p = p.trim();
    if p.is_empty() {
        return Err(Error::required(key));
    }
    let pb = PathBuf::from(p);
    if !pb.is_absolute() {
        return Err(
            Error::new("not_absolute", format!("not an absolute path: {p}"))
                .with("path", p)
                .with("field", key),
        );
    }
    Ok(pb)
}

fn to_value<T: serde::Serialize>(v: &T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::new("io", e.to_string()))
}

fn slug(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-');
    let s: String = s.chars().take(40).collect();
    if s.is_empty() {
        "baseline".into()
    } else {
        s
    }
}

impl Host {
    pub fn new(data: PathBuf, probe: Arc<dyn Probe>) -> Host {
        Host {
            data,
            probe,
            lock: Arc::new(Mutex::new(())),
        }
    }
    pub fn from_env(data: PathBuf) -> Result<Host> {
        let probe: Arc<dyn Probe> = match std::env::var_os("OPENAUDIT_FIXTURE") {
            Some(f) if !f.is_empty() => Arc::new(FixtureProbe::open(Path::new(&f))?),
            _ => Arc::new(SystemProbe),
        };
        Ok(Host::new(data, probe))
    }
    fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn store(&self) -> Store {
        Store::new(self.data.clone())
    }
    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args, &|_| {}).map_err(|e| e.to_json())
    }
    pub fn dispatch_with(
        &self,
        cmd: &str,
        args: &Value,
        progress: &dyn Fn(&str),
    ) -> std::result::Result<Value, String> {
        self.run(cmd, args, progress).map_err(|e| e.to_json())
    }

    pub fn run(&self, cmd: &str, args: &Value, progress: &dyn Fn(&str)) -> Result<Value> {
        let st = self.store();
        match cmd {
            "info" => Ok(json!({
                "version": crate::VERSION,
                "data": self.data.display().to_string(),
                "os": format!("{:?}", self.probe.os()).to_lowercase(),
                "hostname": self.probe.hostname(),
                "admin": self.probe.is_admin(),
                "fixture": self.probe.fixture().map(|p| p.display().to_string()),
                "can_open_settings": pages::CAN_OPEN,
            })),
            "catalog" => to_value(&CATALOG),
            "settings" => to_value(&st.settings()?),
            "save_settings" => {
                let _g = self.guard();
                let mut s = st.settings()?;
                if let Some(p) = arg::<Vec<String>>(args, "projects")? {
                    let mut v = Vec::new();
                    for x in p {
                        let x = x.trim().to_string();
                        if x.is_empty() {
                            continue;
                        }
                        if !Path::new(&x).is_absolute() {
                            return Err(Error::new(
                                "not_absolute",
                                format!("not an absolute path: {x}"),
                            )
                            .with("path", x)
                            .with("field", "projects"));
                        }
                        if !v.contains(&x) {
                            v.push(x);
                        }
                    }
                    if v.len() > 100 {
                        return Err(Error::new("too_many_projects", "too many project folders")
                            .with("max", 100));
                    }
                    s.projects = v;
                }
                if let Some(b) = arg::<String>(args, "active_baseline")? {
                    st.baseline(&b)?;
                    s.active_baseline = b;
                }
                if let Some(h) = arg::<bool>(args, "hide_host")? {
                    s.hide_host = h;
                }
                if let Some(k) = arg::<usize>(args, "keep_runs")? {
                    if !(1..=1000).contains(&k) {
                        return Err(Error::invalid(
                            "keep_runs",
                            "keep_runs must be between 1 and 1000",
                        ));
                    }
                    s.keep_runs = k;
                }
                st.save_settings(&s)?;
                to_value(&s)
            }
            "run_audit" => {
                let _g = self.guard();
                let s = st.settings()?;
                let bid = arg::<String>(args, "baseline")?.unwrap_or(s.active_baseline.clone());
                let b = st
                    .baseline(&bid)
                    .or_else(|_| st.baseline(baseline::BUILTIN_ID))?;
                let db = st.advisories()?;
                let r = audit::run(self.probe.as_ref(), &b, &s.projects, db.as_ref(), progress);
                st.save_run(&r, s.keep_runs)?;
                if let Ok(mut a) = st.acceptances() {
                    if accept::settle(&mut a.items, &r, now_ms()) {
                        st.save_acceptances(&a)?;
                    }
                }
                to_value(&r)
            }
            "runs" => to_value(&st.runs()?),
            "run" => to_value(&st.run(&need::<String>(args, "id")?)?),
            "recheck" => {
                let r = st.run(&need::<String>(args, "id")?)?;
                let f = audit::recheck(self.probe.as_ref(), &r, &need::<String>(args, "rule")?)?;
                Ok(json!({ "finding": f, "checked_at": now_ms() }))
            }
            "open_settings_page" => {
                pages::open(&need::<String>(args, "page")?)?;
                Ok(Value::Null)
            }
            "acceptances" => {
                let r = st.run(&need::<String>(args, "id")?)?;
                to_value(&accept::view(&st.acceptances()?.items, &r, now_ms()))
            }
            "accept" => {
                let _g = self.guard();
                let r = st.run(&need::<String>(args, "id")?)?;
                let a = accept::create(
                    &r,
                    &need::<String>(args, "rule")?,
                    &need::<String>(args, "reason")?,
                    &need::<String>(args, "until")?,
                    arg(args, "utc_offset_min")?.unwrap_or(0),
                    now_ms(),
                )?;
                let mut f = st.acceptances()?;
                f.items
                    .retain(|x| !(x.host == a.host && x.rule == a.rule && x.check == a.check));
                if f.items.len() >= accept::ITEMS_MAX {
                    return Err(
                        Error::new("too_many_accepted", "too many accepted findings")
                            .with("max", accept::ITEMS_MAX),
                    );
                }
                f.items.push(a);
                st.save_acceptances(&f)?;
                to_value(&accept::view(&f.items, &r, now_ms()))
            }
            "revoke_acceptance" => {
                let _g = self.guard();
                let r = st.run(&need::<String>(args, "id")?)?;
                let rule: String = need(args, "rule")?;
                let check: String = need(args, "check")?;
                let mut f = st.acceptances()?;
                let n = f.items.len();
                f.items
                    .retain(|x| !(x.host == r.host.name && x.rule == rule && x.check == check));
                if f.items.len() == n {
                    return Err(Error::not_found("acceptance", &rule));
                }
                st.save_acceptances(&f)?;
                to_value(&accept::view(&f.items, &r, now_ms()))
            }
            "delete_run" => {
                let _g = self.guard();
                st.delete_run(&need::<String>(args, "id")?)?;
                Ok(Value::Null)
            }
            "evaluate" => {
                let r = st.run(&need::<String>(args, "id")?)?;
                let b = st.baseline(&need::<String>(args, "baseline")?)?;
                let (f, s) = audit::evaluate(&r, &b);
                Ok(
                    json!({ "run": r.id, "baseline": { "id": b.id, "name": b.name }, "findings": f, "summary": s }),
                )
            }
            "compare" => {
                let a = st.run(&need::<String>(args, "a")?)?;
                let b = st.run(&need::<String>(args, "b")?)?;
                to_value(&compare::compare(&a, &b))
            }
            "baselines" => {
                let list: Vec<Value> = st
                    .baselines()?
                    .iter()
                    .map(|b| json!({ "id": b.id, "name": b.name, "builtin": b.builtin, "rules": b.rules.len(), "enabled": b.rules.iter().filter(|r| r.enabled).count(), "updated": b.updated, "description": b.description }))
                    .collect();
                Ok(Value::Array(list))
            }
            "baseline" => to_value(&st.baseline(&need::<String>(args, "id")?)?),
            "save_baseline" => {
                let _g = self.guard();
                let mut b: Baseline = need(args, "baseline")?;
                b.format = baseline::FORMAT.into();
                b.version = 1;
                b.builtin = false;
                if b.id.is_empty() {
                    b.id = format!(
                        "{}-{}",
                        slug(&b.name),
                        crate::stamp(now_ms()).replace('-', "")
                    );
                }
                let warnings = baseline::validate(&b)?;
                b.updated = now_ms();
                st.save_baseline(&b)?;
                Ok(json!({ "baseline": b, "unknown_checks": warnings }))
            }
            "duplicate_baseline" => {
                let _g = self.guard();
                let mut b = st.baseline(&need::<String>(args, "id")?)?;
                let name: String =
                    arg(args, "name")?.unwrap_or_else(|| format!("{} (copy)", b.name));
                b.name = name.trim().to_string();
                b.id = format!(
                    "{}-{}",
                    slug(&b.name),
                    crate::stamp(now_ms()).replace('-', "")
                );
                b.builtin = false;
                b.updated = now_ms();
                baseline::validate(&b)?;
                st.save_baseline(&b)?;
                to_value(&b)
            }
            "delete_baseline" => {
                let _g = self.guard();
                let id: String = need(args, "id")?;
                st.delete_baseline(&id)?;
                let mut s = st.settings()?;
                if s.active_baseline == id {
                    s.active_baseline = baseline::BUILTIN_ID.into();
                    st.save_settings(&s)?;
                }
                Ok(Value::Null)
            }
            "import_baseline" => {
                let _g = self.guard();
                let p = abs_path(args, "path")?;
                let m = std::fs::metadata(&p).map_err(|e| Error::io(&p, &e))?;
                if m.len() > 8 * 1024 * 1024 {
                    return Err(Error::new("too_large", "file too large").with("max", 8));
                }
                let text = std::fs::read_to_string(&p).map_err(|e| Error::io(&p, &e))?;
                let mut b: Baseline = serde_json::from_str(&text)
                    .map_err(|e| Error::new("not_baseline", format!("not a baseline: {e}")))?;
                let warnings = baseline::validate(&b)?;
                b.builtin = false;
                b.id = format!(
                    "{}-{}",
                    slug(&b.name),
                    crate::stamp(now_ms()).replace('-', "")
                );
                b.updated = now_ms();
                st.save_baseline(&b)?;
                Ok(json!({ "baseline": b, "unknown_checks": warnings }))
            }
            "export_baseline" => {
                let b = st.baseline(&need::<String>(args, "id")?)?;
                let p = abs_path(args, "path")?;
                let p = if p.is_dir() {
                    p.join(format!("{}.openaudit-baseline.json", b.id))
                } else {
                    p
                };
                let mut out = b.clone();
                out.builtin = false;
                crate::write_atomic(
                    &p,
                    &serde_json::to_vec_pretty(&out)
                        .map_err(|e| Error::new("io", e.to_string()))?,
                )?;
                Ok(json!({ "path": p.display().to_string() }))
            }
            "advisory_import" => {
                let _g = self.guard();
                let p = abs_path(args, "path")?;
                let idx = advisories::import(&p, now_ms())?;
                st.save_advisories(&idx)?;
                Ok(
                    json!({ "source": idx.source, "advisories": idx.advisories.len(), "files": idx.files_read, "withdrawn": idx.withdrawn, "by_ecosystem": idx.by_ecosystem, "problems": idx.problems, "problem_count": idx.problem_count, "imported_at": idx.imported_at }),
                )
            }
            "advisory_info" => Ok(match st.advisories()? {
                Some(i) => {
                    json!({ "source": i.source, "advisories": i.advisories.len(), "files": i.files_read, "withdrawn": i.withdrawn, "by_ecosystem": i.by_ecosystem, "problems": i.problems, "problem_count": i.problem_count, "imported_at": i.imported_at })
                }
                None => Value::Null,
            }),
            "advisory_clear" => {
                let _g = self.guard();
                st.clear_advisories()?;
                Ok(Value::Null)
            }
            "scan_dependencies" => {
                let s = st.settings()?;
                let db = st.advisories()?;
                to_value(&deps::scan(&s.projects, db.as_ref()))
            }
            "export_report" => {
                let r: Run = st.run(&need::<String>(args, "id")?)?;
                let fmt = Format::parse(&need::<String>(args, "format")?)?;
                let o = Options {
                    hide_host: arg(args, "hide_host")?.unwrap_or(false),
                    lang: arg(args, "lang")?.unwrap_or_else(|| "en".into()),
                    inventory: arg(args, "inventory")?.unwrap_or(false),
                };
                let text = report::render(
                    &r,
                    &accept::view(&st.acceptances()?.items, &r, now_ms()),
                    fmt,
                    &o,
                )?;
                let p = abs_path(args, "path")?;
                let p = if p.is_dir() {
                    let host = if o.hide_host {
                        "host".to_string()
                    } else {
                        slug(&r.host.name)
                    };
                    p.join(format!("openaudit-{host}-{}.{}", r.id, fmt.ext()))
                } else {
                    p
                };
                if let Some(parent) = p.parent() {
                    if !parent.is_dir() {
                        return Err(Error::new(
                            "not_a_folder",
                            format!("folder does not exist: {}", parent.display()),
                        )
                        .with("path", parent.display().to_string()));
                    }
                }
                crate::write_atomic(&p, text.as_bytes())?;
                Ok(json!({ "path": p.display().to_string(), "bytes": text.len() }))
            }
            "render_report" => {
                let r: Run = st.run(&need::<String>(args, "id")?)?;
                let fmt = Format::parse(&need::<String>(args, "format")?)?;
                let o = Options {
                    hide_host: arg(args, "hide_host")?.unwrap_or(false),
                    lang: arg(args, "lang")?.unwrap_or_else(|| "en".into()),
                    inventory: arg(args, "inventory")?.unwrap_or(false),
                };
                Ok(Value::String(report::render(
                    &r,
                    &accept::view(&st.acceptances()?.items, &r, now_ms()),
                    fmt,
                    &o,
                )?))
            }
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd),
            ),
        }
    }
}

pub fn settings_default() -> Settings {
    Settings::default()
}
