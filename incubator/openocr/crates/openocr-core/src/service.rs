use crate::clipboard::{self, LocalTime};
use crate::docx;
use crate::engine::{self, EngineInfo};
use crate::export::{self, ExportPage};
use crate::jobs::{self, JobCtx, Progress, Runner};
use crate::pages;
use crate::pdf::{self, PdfPage};
use crate::prep;
use crate::store::{DocOptions, NewPage, Settings, Store};
use crate::{Error, Result};
use base64::Engine as _;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Inline,
    Background,
}

struct Inner {
    data: PathBuf,
    tmp: PathBuf,
    store: Store,
    runner: Arc<Runner>,
    engine: Mutex<Option<EngineInfo>>,
    env_tesseract: Option<PathBuf>,
    mode: Mode,
}

#[derive(Clone)]
pub struct Host {
    inner: Arc<Inner>,
}

pub type ProgressFn<'a> = Option<&'a dyn Fn(&Value)>;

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

fn abs_path(p: &str, field: &str) -> Result<PathBuf> {
    let t = p.trim();
    if t.is_empty() {
        return Err(Error::required(field));
    }
    let pb = PathBuf::from(t);
    if !pb.is_absolute() {
        return Err(
            Error::new("not_absolute", format!("not an absolute path: {t}"))
                .with("path", t)
                .with("field", field),
        );
    }
    Ok(pb)
}

pub const EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "tif", "tiff", "pdf"];

fn os() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

impl Host {
    pub fn open(data: PathBuf, mode: Mode, env_tesseract: Option<PathBuf>) -> Result<Host> {
        std::fs::create_dir_all(&data).map_err(|e| Error::io(&data, &e))?;
        let tmp = data.join("tmp");
        std::fs::create_dir_all(&tmp).map_err(|e| Error::io(&tmp, &e))?;
        if mode == Mode::Background {
            if let Ok(rd) = std::fs::read_dir(&tmp) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().starts_with("openocr-") && e.path().is_dir()
                    {
                        let _ = std::fs::remove_dir_all(e.path());
                    }
                }
            }
        }
        let store = Store::open(&data.join("openocr.sqlite3"))?;
        let host = Host {
            inner: Arc::new(Inner {
                data,
                tmp,
                store,
                runner: Arc::new(Runner::default()),
                engine: Mutex::new(None),
                env_tesseract,
                mode,
            }),
        };
        if mode == Mode::Background && !host.inner.store.queued()?.is_empty() {
            host.kick();
        }
        Ok(host)
    }

    pub fn system(data: PathBuf, mode: Mode) -> Result<Host> {
        let env = std::env::var_os("OPENOCR_TESSERACT")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        Host::open(data, mode, env)
    }

    pub fn data(&self) -> &Path {
        &self.inner.data
    }

    pub fn tmp(&self) -> &Path {
        &self.inner.tmp
    }

    pub fn engine(&self, refresh: bool) -> Result<EngineInfo> {
        let mut g = self.inner.engine.lock().unwrap_or_else(|e| e.into_inner());
        if refresh || g.is_none() {
            let s = self.inner.store.settings()?;
            let configured = self.inner.env_tesseract.clone().or(s
                .tesseract_path
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .map(PathBuf::from));
            *g = Some(engine::detect(configured.as_deref()));
        }
        Ok(g.clone().unwrap_or_else(|| engine::detect(None)))
    }

    fn kick(&self) {
        let h = self.clone();
        let h2 = self.clone();
        jobs::spawn_worker(
            self.inner.runner.clone(),
            move || {
                let _ = h.drain(None);
            },
            move || {
                h2.inner
                    .store
                    .queued()
                    .map(|q| !q.is_empty())
                    .unwrap_or(false)
            },
        );
    }

    fn drain(&self, progress: ProgressFn) -> Result<Vec<(i64, String)>> {
        let engine = self.engine(false)?;
        let settings = self.inner.store.settings()?;
        let ctx = JobCtx {
            store: &self.inner.store,
            runner: &self.inner.runner,
            engine: &engine,
            settings: &settings,
            tmp: &self.inner.tmp,
        };
        let cb = |p: &Progress| {
            if let Some(f) = progress {
                f(&serde_json::to_value(p).unwrap_or(Value::Null));
            }
        };
        jobs::drain(&ctx, &cb)
    }

    pub fn dispatch(
        &self,
        cmd: &str,
        args: &Value,
        progress: ProgressFn,
    ) -> std::result::Result<Value, String> {
        self.run(cmd, args, progress).map_err(|e| e.to_json())
    }

    fn default_options(&self, settings: &Settings) -> Result<DocOptions> {
        let eng = self.engine(false)?;
        let mut langs: Vec<String> = settings
            .langs
            .iter()
            .filter(|l| !eng.found || eng.langs.contains(l))
            .cloned()
            .collect();
        if langs.is_empty() {
            langs = if eng.langs.iter().any(|l| l == "eng") {
                vec!["eng".into()]
            } else {
                eng.langs.iter().take(1).cloned().collect()
            };
        }
        if langs.is_empty() {
            langs = vec!["eng".into()];
        }
        Ok(DocOptions {
            langs,
            psm: settings.psm,
            dpi: None,
            prep: settings.prep.clone(),
        })
    }

    fn merged_options(&self, base: DocOptions, args: &Value) -> Result<DocOptions> {
        let Some(o) = args.get("options").filter(|v| v.is_object()) else {
            return Ok(base);
        };
        let mut v = serde_json::to_value(&base).unwrap_or(Value::Null);
        if let (Some(m), Some(n)) = (v.as_object_mut(), o.as_object()) {
            for (k, x) in n {
                if k == "prep" {
                    if let (Some(pm), Some(px)) = (
                        m.get_mut("prep").and_then(Value::as_object_mut),
                        x.as_object(),
                    ) {
                        for (a, b) in px {
                            pm.insert(a.clone(), b.clone());
                        }
                    }
                } else {
                    m.insert(k.clone(), x.clone());
                }
            }
        }
        let opts: DocOptions =
            serde_json::from_value(v).map_err(|e| Error::invalid("options", e.to_string()))?;
        let eng = self.engine(false)?;
        jobs::validate_options(&opts, &eng)?;
        Ok(opts)
    }

    fn import_one(
        &self,
        path: &Path,
        opts: &DocOptions,
        settings: &Settings,
        clipboard: bool,
    ) -> Result<(i64, bool)> {
        let meta = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
        let mtime = clipboard::mtime_ms(&meta);
        let ps = path.display().to_string();
        if let Some(id) = self.inner.store.find_same(&ps, meta.len() as i64, mtime)? {
            return Ok((id, true));
        }
        let (kind, bytes) = pages::read_source(path)?;
        let info = pages::probe(kind, &bytes)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ps.clone());
        let np: Vec<NewPage> = info
            .pages
            .into_iter()
            .map(|p| NewPage {
                width: p.width,
                height: p.height,
                dpi: p.dpi,
                unsupported: p.unsupported,
                notes: p.notes,
            })
            .collect();
        let id = self.inner.store.add_document(
            &name,
            &ps,
            kind.as_str(),
            meta.len() as i64,
            mtime,
            opts,
            &np,
            settings.default_dpi,
            clipboard,
        )?;
        Ok((id, false))
    }

    fn import_clipboard(
        &self,
        image: &str,
        base: &str,
        opts: &DocOptions,
        settings: &Settings,
    ) -> Result<(i64, bool)> {
        let (kind, bytes) = clipboard::decode(image)?;
        let size = bytes.len() as u64;
        for (id, path) in self.inner.store.clipboard_documents(size as i64)? {
            if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() == size)
                && std::fs::read(&path).is_ok_and(|b| b == bytes)
            {
                return Ok((id, true));
            }
        }
        let path = clipboard::store(&self.inner.data, base, kind, &bytes)?;
        self.import_one(&path, opts, settings, true)
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&path);
            })
    }

    fn after_enqueue(&self, progress: ProgressFn) -> Result<Value> {
        match self.inner.mode {
            Mode::Background => {
                self.kick();
                Ok(json!({ "background": true }))
            }
            Mode::Inline => {
                let done = self.drain(progress)?;
                Ok(
                    json!({ "background": false, "finished": done.iter().map(|(id, s)| json!({ "id": id, "status": s })).collect::<Vec<_>>() }),
                )
            }
        }
    }

    fn export_pages(&self, id: i64) -> Result<Vec<ExportPage>> {
        let rows = self.inner.store.pages(id)?;
        let mut out = Vec::new();
        for r in rows {
            let ocr = self.inner.store.ocr(id, r.idx)?;
            out.push(ExportPage { row: r, ocr });
        }
        Ok(out)
    }

    fn page_view(&self, id: i64, idx: i64) -> Result<Value> {
        let rows = self.inner.store.pages(id)?;
        let row = rows
            .into_iter()
            .find(|r| r.idx == idx)
            .ok_or_else(|| Error::not_found("page", idx + 1))?;
        let ocr = self.inner.store.ocr(id, idx)?;
        let settings = self.inner.store.settings()?;
        let to = row.prep.as_ref().and_then(|p| p.to_original);
        let mut words = Vec::new();
        let mut lines = Vec::new();
        if let Some(o) = &ocr {
            let mut i = 0usize;
            for (ln, l) in o.lines.iter().enumerate() {
                let mut ids = Vec::new();
                for w in &l.words {
                    let edited = row.edits.get(&i);
                    words.push(json!({
                        "id": i,
                        "line": ln,
                        "text": edited.cloned().unwrap_or_else(|| w.text.clone()),
                        "ocr_text": w.text,
                        "edited": edited.is_some(),
                        "conf": (w.conf * 10.0).round() / 10.0,
                        "low": w.conf < settings.low_conf,
                        "bbox": [w.bbox.x0, w.bbox.y0, w.bbox.x1, w.bbox.y1],
                        "quad": export::quad(to, &w.bbox),
                    }));
                    ids.push(i);
                    i += 1;
                }
                lines.push(json!({ "block": l.block, "par": l.par, "words": ids }));
            }
        }
        let text = ocr
            .as_ref()
            .map(|o| o.text_with(&row.edits))
            .unwrap_or_default();
        let ocr_text = ocr.as_ref().map(|o| o.text()).unwrap_or_default();
        Ok(
            json!({ "page": row, "words": words, "lines": lines, "text": text, "ocr_text": ocr_text, "low_conf": settings.low_conf }),
        )
    }

    fn page_image(&self, id: i64, idx: i64, view: &str, max: u32) -> Result<Value> {
        let doc = self.inner.store.document(id)?;
        let rows = self.inner.store.pages(id)?;
        let row = rows
            .into_iter()
            .find(|r| r.idx == idx)
            .ok_or_else(|| Error::not_found("page", idx + 1))?;
        if let Some(u) = &row.unsupported {
            return Err(
                Error::new("unsupported_page", format!("page {}: {u}", idx + 1))
                    .with("detail", u.clone())
                    .with("page", idx + 1),
            );
        }
        let (kind, bytes) = pages::read_source(Path::new(&doc.path))?;
        let page = pages::load(kind, &bytes, idx as usize)?;
        drop(bytes);
        let img = match (view, row.prep.as_ref()) {
            ("original", _) | (_, None) => page.image,
            (v, Some(p)) => {
                let (aligned, _) = prep::geometry(page.image, p.rotation, p.skew);
                if v == "ocr" {
                    let mut rep = p.clone();
                    image::DynamicImage::ImageLuma8(prep::tonal(
                        &aligned,
                        &doc.options.prep,
                        row.dpi.unwrap_or(300.0) as f32,
                        &mut rep,
                    ))
                } else {
                    aligned
                }
            }
        };
        let (w, h) = (img.width(), img.height());
        let max = max.clamp(200, 4000);
        let small = if w.max(h) > max {
            img.resize(max, max, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        let mut buf = Vec::new();
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 82);
        let r = if small.color().has_color() {
            small.to_rgb8().write_with_encoder(enc)
        } else {
            small.to_luma8().write_with_encoder(enc)
        };
        r.map_err(|e| Error::new("decode_failed", e.to_string()).with("detail", e.to_string()))?;
        let shown = if row.prep.is_some() || view == "original" {
            view
        } else {
            "original"
        };
        Ok(json!({
            "data": format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&buf)),
            "width": w,
            "height": h,
            "view": shown,
        }))
    }

    fn run(&self, cmd: &str, args: &Value, progress: ProgressFn) -> Result<Value> {
        let st = &self.inner.store;
        match cmd {
            "info" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "data": self.inner.data.display().to_string(),
                "db": self.inner.data.join("openocr.sqlite3").display().to_string(),
                "os": os(),
                "background": self.inner.mode == Mode::Background,
                "extensions": EXTENSIONS,
                "env_tesseract": self.inner.env_tesseract.as_ref().map(|p| p.display().to_string()),
            })),
            "engine" => Ok(serde_json::to_value(
                self.engine(arg::<bool>(args, "refresh")?.unwrap_or(false))?,
            )
            .unwrap_or(Value::Null)),
            "settings" => Ok(serde_json::to_value(st.settings()?).unwrap_or(Value::Null)),
            "save_settings" => {
                let old = st.settings()?;
                let mut v = serde_json::to_value(&old).unwrap_or(Value::Null);
                if let (Some(m), Some(n)) = (
                    v.as_object_mut(),
                    args.get("settings").and_then(Value::as_object),
                ) {
                    for (k, x) in n {
                        m.insert(k.clone(), x.clone());
                    }
                }
                let mut s: Settings = serde_json::from_value(v)
                    .map_err(|e| Error::invalid("settings", e.to_string()))?;
                if let Some(p) = &s.tesseract_path {
                    if p.trim().is_empty() {
                        s.tesseract_path = None;
                    } else {
                        abs_path(p, "tesseract_path")?;
                    }
                }
                if s.langs.is_empty() || !s.langs.iter().all(|l| engine::valid_lang(l)) {
                    return Err(Error::invalid("langs", "choose at least one language"));
                }
                if !(50..=2400).contains(&s.default_dpi) {
                    return Err(Error::invalid(
                        "default_dpi",
                        "DPI must be between 50 and 2400",
                    ));
                }
                if !(0.0..=100.0).contains(&s.low_conf) {
                    return Err(Error::invalid(
                        "low_conf",
                        "confidence threshold is 0 to 100",
                    ));
                }
                if !(5..=7200).contains(&s.page_timeout_s) {
                    return Err(Error::invalid(
                        "page_timeout_s",
                        "timeout is 5 to 7200 seconds",
                    ));
                }
                if !(30..=100).contains(&s.jpeg_quality) {
                    return Err(Error::invalid("jpeg_quality", "JPEG quality is 30 to 100"));
                }
                if !matches!(s.psm, 1 | 3 | 4 | 5 | 6 | 7 | 11 | 12 | 13) || s.prep.rotate > 3 {
                    return Err(Error::invalid("psm", "unsupported page segmentation mode"));
                }
                st.save_settings(&s)?;
                if s.tesseract_path != old.tesseract_path {
                    self.engine(true)?;
                }
                if s.low_conf != old.low_conf {
                    st.recount_low(s.low_conf)?;
                }
                Ok(serde_json::to_value(s).unwrap_or(Value::Null))
            }
            "probe" => {
                let p = abs_path(&need::<String>(args, "path")?, "path")?;
                let (kind, bytes) = pages::read_source(&p)?;
                Ok(serde_json::to_value(pages::probe(kind, &bytes)?).unwrap_or(Value::Null))
            }
            "import" => {
                let settings = st.settings()?;
                let opts = self.merged_options(self.default_options(&settings)?, args)?;
                let mut files: Vec<PathBuf> = Vec::new();
                for p in arg::<Vec<String>>(args, "paths")?.unwrap_or_default() {
                    files.push(abs_path(&p, "paths")?);
                }
                if let Some(f) = arg::<String>(args, "folder")? {
                    let dir = abs_path(&f, "folder")?;
                    let rd = std::fs::read_dir(&dir).map_err(|e| Error::io(&dir, &e))?;
                    let mut found: Vec<PathBuf> = rd
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.is_file())
                        .filter(|p| {
                            p.extension()
                                .map(|e| {
                                    EXTENSIONS
                                        .contains(&e.to_string_lossy().to_lowercase().as_str())
                                })
                                .unwrap_or(false)
                        })
                        .collect();
                    found.sort();
                    if found.is_empty() {
                        return Err(Error::new(
                            "folder_empty",
                            format!("no PNG, JPEG, TIFF or PDF files in {}", dir.display()),
                        )
                        .with("path", dir.display().to_string()));
                    }
                    files.extend(found);
                }
                if files.is_empty() {
                    return Err(Error::required("paths"));
                }
                if files.len() > 10_000 {
                    return Err(
                        Error::new("too_many_files", "at most 10000 files per import")
                            .with("max", 10_000),
                    );
                }
                let queue = arg::<bool>(args, "queue")?.unwrap_or(false);
                let (mut added, mut existing, mut rejected) = (Vec::new(), Vec::new(), Vec::new());
                for f in &files {
                    match self.import_one(f, &opts, &settings, false) {
                        Ok((id, old)) => {
                            if old {
                                existing.push(id);
                            } else {
                                added.push(id);
                            }
                            if queue {
                                if old {
                                    st.set_options(id, &opts)?;
                                }
                                st.enqueue(id)?;
                            }
                        }
                        Err(e) => rejected.push(json!({ "path": f.display().to_string(), "error": serde_json::from_str::<Value>(&e.to_json()).unwrap_or(Value::Null) })),
                    }
                }
                let run = if queue && (!added.is_empty() || !existing.is_empty()) {
                    Some(self.after_enqueue(progress)?)
                } else {
                    None
                };
                Ok(
                    json!({ "added": added, "existing": existing, "rejected": rejected, "run": run }),
                )
            }
            "import_image" => {
                let settings = st.settings()?;
                let opts = self.merged_options(self.default_options(&settings)?, args)?;
                let time = need::<LocalTime>(args, "time")?;
                let lang = arg::<String>(args, "lang")?.unwrap_or_default();
                let base = clipboard::base_name(&lang, time)?;
                let image = args
                    .get("image")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Error::required("image"))?;
                let (id, old) = self.import_clipboard(image, &base, &opts, &settings)?;
                let run = if !old && arg::<bool>(args, "queue")?.unwrap_or(false) {
                    st.enqueue(id)?;
                    Some(self.after_enqueue(progress)?)
                } else {
                    None
                };
                Ok(json!({ "id": id, "existing": old, "run": run }))
            }
            "documents" => {
                let q = arg::<String>(args, "q")?.unwrap_or_default();
                let s = arg::<String>(args, "status")?.unwrap_or_default();
                Ok(serde_json::to_value(st.documents(q.trim(), &s)?).unwrap_or(Value::Null))
            }
            "document" => {
                let id = need::<i64>(args, "id")?;
                Ok(json!({ "doc": st.document(id)?, "pages": st.pages(id)? }))
            }
            "page" => self.page_view(need(args, "id")?, need::<i64>(args, "page")?),
            "page_image" => {
                let view = arg::<String>(args, "view")?.unwrap_or_else(|| "aligned".into());
                if !matches!(view.as_str(), "original" | "aligned" | "ocr") {
                    return Err(Error::invalid("view", "view is original, aligned or ocr"));
                }
                self.page_image(
                    need(args, "id")?,
                    need(args, "page")?,
                    &view,
                    arg::<u32>(args, "max")?.unwrap_or(1800),
                )
            }
            "recognize" => {
                let id = need::<i64>(args, "id")?;
                let doc = st.document(id)?;
                if doc.status == "running" || doc.status == "queued" {
                    return Err(Error::new(
                        "busy",
                        "the document is already queued or being recognised",
                    )
                    .with("id", id));
                }
                let eng = self.engine(false)?;
                if !eng.found {
                    return Err(Error::new("engine_missing", "Tesseract was not found")
                        .with("problem", eng.problem.unwrap_or_default()));
                }
                let opts = self.merged_options(doc.options.clone(), args)?;
                jobs::validate_options(&opts, &eng)?;
                st.set_options(id, &opts)?;
                st.enqueue(id)?;
                let r = self.after_enqueue(progress)?;
                Ok(json!({ "id": id, "run": r, "doc": st.document(id)? }))
            }
            "cancel" => {
                let id = need::<i64>(args, "id")?;
                Ok(json!({ "result": jobs::cancel(&self.inner.runner, st, id)? }))
            }
            "jobs" => {
                let cur = self
                    .inner
                    .runner
                    .current
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                Ok(json!({ "current": cur, "queued": st.queued()? }))
            }
            "save_word" => {
                let id = need::<i64>(args, "id")?;
                let idx = need::<i64>(args, "page")?;
                let word = need::<usize>(args, "word")?;
                let text = arg::<String>(args, "text")?;
                let ocr = st.ocr(id, idx)?.ok_or_else(|| {
                    Error::new("not_recognised", "the page has no OCR result").with("page", idx + 1)
                })?;
                let w = ocr
                    .words()
                    .nth(word)
                    .ok_or_else(|| Error::not_found("word", word))?;
                let mut edits = st
                    .pages(id)?
                    .into_iter()
                    .find(|p| p.idx == idx)
                    .map(|p| p.edits)
                    .unwrap_or_default();
                match text {
                    Some(t) if t.chars().count() > 500 => {
                        return Err(Error::new("too_long", "at most 500 characters")
                            .with("field", "text")
                            .with("max", 500))
                    }
                    Some(t) if t.chars().any(|c| c.is_control()) => {
                        return Err(
                            Error::new("control_chars", "text contains control characters")
                                .with("field", "text"),
                        )
                    }
                    Some(t) if t.trim() != w.text => {
                        edits.insert(word, t.trim().to_string());
                    }
                    _ => {
                        edits.remove(&word);
                    }
                }
                st.set_edits(id, idx, &edits, &ocr.text_with(&edits))?;
                self.page_view(id, idx)
            }
            "revert_page" => {
                let id = need::<i64>(args, "id")?;
                let idx = need::<i64>(args, "page")?;
                let text = st.ocr(id, idx)?.map(|o| o.text()).unwrap_or_default();
                st.set_edits(id, idx, &Default::default(), &text)?;
                self.page_view(id, idx)
            }
            "text" => {
                let id = need::<i64>(args, "id")?;
                st.document(id)?;
                let mut pages = self.export_pages(id)?;
                let total = pages.len();
                pages.retain(|p| p.ocr.is_some());
                if pages.is_empty() {
                    return Err(Error::new(
                        "nothing_to_export",
                        "the document has no recognised page",
                    )
                    .with("id", id));
                }
                let texts: Vec<String> = pages
                    .iter()
                    .map(export::page_text)
                    .filter(|t| !t.is_empty())
                    .collect();
                Ok(json!({ "text": texts.join("\n\n"), "pages": total, "recognised": pages.len() }))
            }
            "export" => {
                let id = need::<i64>(args, "id")?;
                let format = need::<String>(args, "format")?;
                let dir = abs_path(&need::<String>(args, "dir")?, "dir")?;
                let doc = st.document(id)?;
                let pages = self.export_pages(id)?;
                let done = pages.iter().filter(|p| p.ocr.is_some()).count();
                if done == 0 {
                    return Err(Error::new(
                        "nothing_to_export",
                        "the document has no recognised page",
                    )
                    .with("id", id));
                }
                let base = format!("{}-ocr", export::stem(&doc.name));
                let (bytes, ext) = match format.as_str() {
                    "txt" => (export::txt(&pages).into_bytes(), "txt"),
                    "json" => (
                        serde_json::to_vec_pretty(&export::json(&doc, &pages)).unwrap_or_default(),
                        "json",
                    ),
                    "pdf" => (self.build_pdf(&doc, &pages)?, "pdf"),
                    "docx" => (docx::write(&doc, &pages)?, "docx"),
                    _ => return Err(Error::invalid("format", "format is txt, json, pdf or docx")),
                };
                let path = export::write_new(&dir, &base, ext, &bytes)?;
                Ok(
                    json!({ "path": path.display().to_string(), "bytes": bytes.len(), "pages": pages.len(), "recognised": done }),
                )
            }
            "delete" => {
                let id = need::<i64>(args, "id")?;
                let doc = st.document(id)?;
                st.delete(id)?;
                let stored_copy = doc.clipboard.then(|| {
                    let shared = st.path_in_use(&doc.path).unwrap_or(true);
                    clipboard::remove(&self.inner.data, &doc, shared)
                });
                Ok(json!({ "stored_copy": stored_copy, "path": doc.path }))
            }
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd),
            ),
        }
    }

    fn build_pdf(&self, doc: &crate::store::DocRow, pages: &[ExportPage]) -> Result<Vec<u8>> {
        let settings = self.inner.store.settings()?;
        let (kind, bytes) = pages::read_source(Path::new(&doc.path))?;
        let mut imgs = Vec::new();
        for p in pages {
            if p.row.unsupported.is_some() {
                continue;
            }
            let pg = pages::load(kind, &bytes, p.row.idx as usize)?;
            let img = match &p.row.prep {
                Some(pr) => prep::geometry(pg.image, pr.rotation, pr.skew).0,
                None => pg.image,
            };
            imgs.push((img, p));
        }
        let empty = crate::ocr::OcrPage::default();
        let list: Vec<PdfPage> = imgs
            .iter()
            .map(|(img, p)| PdfPage {
                image: img,
                dpi: p.row.dpi.unwrap_or(settings.default_dpi as f64) as f32,
                ocr: p.ocr.as_ref().unwrap_or(&empty),
                edits: &p.row.edits,
            })
            .collect();
        pdf::write_searchable(&list, &doc.name, settings.jpeg_quality)
    }
}
