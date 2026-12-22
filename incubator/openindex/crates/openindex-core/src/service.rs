use crate::answer::{self, Sentence};
use crate::index::{self, Control, Indexer, Progress};
use crate::llm::{self, Endpoint, Http, Outgoing, Transport};
use crate::scan::Rules;
use crate::search::{self, DocInfo, Filters, Mode, Passage, Searcher, VecCache};
use crate::settings::{self, Settings};
use crate::store::{self, Counts, Folder};
use crate::text::Lex;
use crate::watch::{Want, Watches};
use crate::{embed, extract, now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Background,
    Foreground,
}

#[derive(Default)]
struct Job {
    control: Arc<Control>,
    progress: Arc<Mutex<Progress>>,
    handle: Option<JoinHandle<()>>,
}

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub wait: Wait,
    transport: Arc<dyn Transport>,
    lex: Arc<Lex>,
    job: Arc<Mutex<Job>>,
    cache: Arc<Mutex<Option<VecCache>>>,
    lock: Arc<Mutex<()>>,
    watches: Arc<Watches>,
    watching: Arc<AtomicBool>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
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

fn to_json<T: Serialize>(v: T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::new("internal", e.to_string()))
}

pub const MAX_PATTERNS: usize = 50;
pub const MAX_MB: u64 = 2048;
pub const DEFAULT_MB: u64 = 100;
const CHECK: Duration = Duration::from_secs(30);
const BUSY: Duration = Duration::from_secs(1);

fn patterns(args: &Value, key: &str) -> Result<Vec<String>> {
    let v: Vec<String> = arg(args, key)?.unwrap_or_default();
    let v: Vec<String> = v
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if v.len() > MAX_PATTERNS {
        return Err(Error::new(
            "too_many_patterns",
            format!("at most {MAX_PATTERNS} patterns"),
        )
        .with("field", key)
        .with("max", MAX_PATTERNS as u64));
    }
    if let Some(p) = v
        .iter()
        .find(|p| p.len() > 200 || p.chars().any(char::is_control))
    {
        return Err(Error::invalid(key, format!("pattern not valid: {p}")));
    }
    crate::scan::globs(&v, key)?;
    Ok(v)
}

#[derive(Debug, Clone, Serialize)]
pub struct FolderView {
    #[serde(flatten)]
    pub folder: Folder,
    pub counts: Counts,
    pub available: bool,
    pub watch_state: Option<&'static str>,
    pub watch_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Numbered {
    pub n: usize,
    pub doc: DocInfo,
    pub passage: Passage,
}

#[derive(Debug, Clone, Serialize)]
pub struct Generated {
    pub text: String,
    pub model: String,
    pub endpoint: String,
    pub loopback: bool,
    pub sent: Vec<Outgoing>,
    pub sent_chars: usize,
    pub took_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    pub question: String,
    pub passages: Vec<Numbered>,
    pub extract: Vec<Sentence>,
    pub generated: Option<Generated>,
    pub took_ms: u64,
}

impl Host {
    pub fn new(data: PathBuf, wait: Wait, transport: Arc<dyn Transport>) -> Host {
        Host {
            watches: Arc::new(Watches::new(data.clone())),
            watching: Arc::new(AtomicBool::new(false)),
            data,
            wait,
            transport,
            lex: Arc::new(Lex::new()),
            job: Arc::new(Mutex::new(Job::default())),
            cache: Arc::new(Mutex::new(None)),
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn system(data: PathBuf, wait: Wait) -> Host {
        Host::new(data, wait, Arc::new(Http))
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    fn db(&self) -> Result<Connection> {
        store::open(&self.data)
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        match cmd {
            "info" => self.info(),
            "folders" => to_json(self.folders()?),
            "add_folder" => self.add_folder(args),
            "update_folder" => self.update_folder(args),
            "remove_folder" => self.remove_folder(need(args, "id")?),
            "index_start" => self.index_start(arg(args, "folder")?),
            "index_status" => to_json(self.status()?),
            "index_pause" => self.set_pause(true),
            "index_resume" => self.set_pause(false),
            "index_cancel" => self.cancel(false),
            "search" => self.search(args),
            "preview" => {
                let c = self.db()?;
                to_json(search::preview(
                    &c,
                    need(args, "doc")?,
                    arg(args, "seg")?,
                    arg(args, "chunk")?,
                )?)
            }
            "documents" => self.documents(args),
            "ask" => to_json(self.ask(args)?),
            "settings" => to_json(settings::load(&self.data)?),
            "save_settings" => {
                let s: Settings = need(args, "settings")?;
                let _g = lock(&self.lock);
                settings::save(&self.data, &s)?;
                self.watches.poke();
                to_json(s)
            }
            "check_endpoint" => self.check_endpoint(),
            "compact" => {
                let _g = lock(&self.lock);
                self.ensure_idle()?;
                index::compact(&self.data)?;
                Ok(json!({ "bytes": store::index_bytes(&self.data) }))
            }
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd),
            ),
        }
    }

    fn info(&self) -> Result<Value> {
        let c = self.db()?;
        let s = settings::load(&self.data)?;
        let counts = store::counts(&c, None)?;
        let ep = Endpoint::parse(&s.generation.endpoint).ok();
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "data": self.data.display().to_string(),
            "index_file": store::path(&self.data).display().to_string(),
            "index_bytes": store::index_bytes(&self.data),
            "counts": counts,
            "folders": store::folders(&c)?.len(),
            "embedding": { "method": embed::METHOD, "dims": embed::DIMS, "neural": false },
            "generation": {
                "enabled": s.generation.enabled,
                "endpoint": s.generation.endpoint,
                "model": s.generation.model,
                "loopback": ep.as_ref().map(|e| e.loopback),
            },
            "formats": extract::GROUPS,
        }))
    }

    pub fn folders(&self) -> Result<Vec<FolderView>> {
        let c = self.db()?;
        store::folders(&c)?
            .into_iter()
            .map(|f| {
                let (watch_state, watch_error) = match self.watches.state(f.id) {
                    Some(_) if !f.watch => (None, None),
                    None => (None, None),
                    Some(Ok(())) => (Some("active"), None),
                    Some(Err(e)) => (Some(e.code), Some(e.message)),
                };
                Ok(FolderView {
                    watch_state,
                    watch_error,
                    counts: store::counts(&c, Some(f.id))?,
                    available: Path::new(&f.path).is_dir(),
                    folder: f,
                })
            })
            .collect()
    }

    fn add_folder(&self, args: &Value) -> Result<Value> {
        let raw: String = need(args, "path")?;
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(Error::required("path"));
        }
        let p = PathBuf::from(raw);
        let p: PathBuf = p.components().collect();
        if !p.is_absolute() {
            return Err(Error::new(
                "not_absolute",
                format!("not an absolute path: {}", p.display()),
            )
            .with("path", p.display().to_string()));
        }
        let m = std::fs::metadata(&p).map_err(|e| Error::io(&p, &e))?;
        if !m.is_dir() {
            return Err(
                Error::new("not_a_folder", format!("not a folder: {}", p.display()))
                    .with("path", p.display().to_string()),
            );
        }
        std::fs::read_dir(&p).map_err(|e| Error::io(&p, &e))?;
        let include = patterns(args, "include")?;
        let exclude = patterns(args, "exclude")?;
        let max_mb = arg::<u64>(args, "max_mb")?.unwrap_or(DEFAULT_MB);
        check_mb(max_mb)?;
        let hidden = arg::<bool>(args, "hidden")?.unwrap_or(false);
        let watch = arg::<bool>(args, "watch")?.unwrap_or(false);
        let _g = lock(&self.lock);
        let c = self.db()?;
        for f in store::folders(&c)? {
            let other = Path::new(&f.path);
            if p.starts_with(other) || other.starts_with(&p) {
                return Err(Error::new(
                    "folder_overlap",
                    format!(
                        "{} overlaps with the indexed folder {}",
                        p.display(),
                        f.path
                    ),
                )
                .with("path", p.display().to_string())
                .with("other", f.path));
            }
        }
        let id: i64 = c.query_row(
            "INSERT INTO folders(path, include, exclude, max_mb, hidden, added_at, watch) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
            params![
                p.to_string_lossy(),
                serde_json::to_string(&include).unwrap_or_default(),
                serde_json::to_string(&exclude).unwrap_or_default(),
                max_mb as i64,
                hidden,
                now_ms(),
                watch
            ],
            |r| r.get(0),
        )?;
        self.watches.poke();
        to_json(store::folder(&c, id)?)
    }

    fn update_folder(&self, args: &Value) -> Result<Value> {
        let id: i64 = need(args, "id")?;
        let include = patterns(args, "include")?;
        let exclude = patterns(args, "exclude")?;
        let max_mb = arg::<u64>(args, "max_mb")?.unwrap_or(DEFAULT_MB);
        check_mb(max_mb)?;
        let hidden = arg::<bool>(args, "hidden")?.unwrap_or(false);
        let watch: Option<bool> = arg(args, "watch")?;
        let _g = lock(&self.lock);
        let c = self.db()?;
        let old = store::folder(&c, id)?;
        c.execute(
            "UPDATE folders SET include=?2, exclude=?3, max_mb=?4, hidden=?5, watch=?6 WHERE id=?1",
            params![
                id,
                serde_json::to_string(&include).unwrap_or_default(),
                serde_json::to_string(&exclude).unwrap_or_default(),
                max_mb as i64,
                hidden,
                watch.unwrap_or(old.watch)
            ],
        )?;
        self.watches.poke();
        to_json(store::folder(&c, id)?)
    }

    fn remove_folder(&self, id: i64) -> Result<Value> {
        let _g = lock(&self.lock);
        self.cancel(true)?;
        let n = index::remove_folder(&self.data, id)?;
        self.watches.poke();
        *lock(&self.cache) = None;
        Ok(json!({ "id": id, "documents": n }))
    }

    fn running(&self) -> bool {
        lock(&self.job)
            .handle
            .as_ref()
            .is_some_and(|h| !h.is_finished())
    }

    fn ensure_idle(&self) -> Result<()> {
        if self.running() {
            return Err(Error::new("index_busy", "indexing is running"));
        }
        Ok(())
    }

    pub fn start_watching(&self) {
        if !self.watching.swap(true, Ordering::SeqCst) {
            let h = self.clone();
            std::thread::spawn(move || h.watch_loop());
        }
    }

    pub fn stop_watching(&self) {
        self.watching.store(false, Ordering::SeqCst);
        self.watches.poke();
    }

    fn wanted(&self) -> Result<Vec<Want>> {
        let global = settings::load(&self.data)?.exclude;
        let mut out = Vec::new();
        for f in store::folders(&self.db()?)? {
            let root = PathBuf::from(&f.path);
            if !f.watch || !root.is_dir() {
                continue;
            }
            let mut exclude = f.exclude.clone();
            exclude.extend(global.iter().cloned());
            out.push(Want {
                id: f.id,
                root,
                rules: Rules::new(&f.include, &exclude, f.max_mb, f.hidden)?,
                key: format!("{:?}", (&f.include, &exclude, f.max_mb, f.hidden)),
            });
        }
        Ok(out)
    }

    fn watch_loop(&self) {
        while self.watching.load(Ordering::SeqCst) {
            if let Ok(want) = self.wanted() {
                self.watches.reconcile(want);
            }
            while let Some(id) = self.watches.take_due() {
                if !self.watching.load(Ordering::SeqCst) {
                    break;
                }
                self.follow(id);
            }
            self.watches.wait(CHECK);
        }
        self.watches.reconcile(vec![]);
    }

    fn follow(&self, id: i64) {
        let t0 = Instant::now();
        let started = {
            let _g = lock(&self.lock);
            let on = self
                .db()
                .and_then(|c| store::folder(&c, id))
                .is_ok_and(|f| f.watch);
            if !on {
                return;
            }
            !self.running()
                && index::lock(&self.data).is_ok()
                && self.start_run(Some(id), true).is_ok()
        };
        if !started {
            self.watches.rest(id, BUSY);
            self.watches.touch(id);
            return;
        }
        while self.running() {
            std::thread::sleep(Duration::from_millis(50));
        }
        self.watches.rest(id, t0.elapsed());
    }

    fn index_start(&self, folder: Option<i64>) -> Result<Value> {
        self.start_run(folder, false)
    }

    fn start_run(&self, folder: Option<i64>, auto: bool) -> Result<Value> {
        let mut job = lock(&self.job);
        if job.handle.as_ref().is_some_and(|h| !h.is_finished()) {
            return Err(Error::new("index_busy", "indexing is already running"));
        }
        if let Some(h) = job.handle.take() {
            let _ = h.join();
        }
        let control = Arc::new(Control::default());
        let progress = Arc::new(Mutex::new(Progress {
            running: true,
            auto,
            state: "starting".into(),
            started: Some(now_ms()),
            ..Progress::default()
        }));
        job.control = control.clone();
        job.progress = progress.clone();
        let data = self.data.clone();
        let work = move || {
            let pr = progress.clone();
            let report = move |p: &Progress| *lock(&pr) = p.clone();
            let res = Indexer::new(&data, &control, &report)
                .automatic(auto)
                .run(folder);
            if let Err(e) = res {
                let mut p = lock(&progress);
                p.running = false;
                p.state = if e.code == "index_busy" {
                    "busy".into()
                } else {
                    "failed".into()
                };
                p.error = Some(e.message);
                p.finished = Some(now_ms());
            }
        };
        match self.wait {
            Wait::Foreground => {
                drop(job);
                work();
                to_json(self.status()?)
            }
            Wait::Background => {
                job.handle = Some(std::thread::spawn(work));
                drop(job);
                to_json(self.status()?)
            }
        }
    }

    pub fn status(&self) -> Result<Progress> {
        let job = lock(&self.job);
        let p = lock(&job.progress).clone();
        drop(job);
        if p.started.is_some() {
            return Ok(p);
        }
        let c = self.db()?;
        let last = c
            .query_row(
                "SELECT id, started, finished, state, total, done, added, updated, renamed, removed, unchanged, failed, current, error FROM runs ORDER BY id DESC LIMIT 1",
                [],
                |r| {
                    Ok(Progress {
                        running: false,
                        run: r.get(0)?,
                        started: r.get(1)?,
                        finished: r.get(2)?,
                        state: r.get(3)?,
                        total: r.get::<_, i64>(4)? as u64,
                        done: r.get::<_, i64>(5)? as u64,
                        added: r.get::<_, i64>(6)? as u64,
                        updated: r.get::<_, i64>(7)? as u64,
                        renamed: r.get::<_, i64>(8)? as u64,
                        removed: r.get::<_, i64>(9)? as u64,
                        unchanged: r.get::<_, i64>(10)? as u64,
                        failed: r.get::<_, i64>(11)? as u64,
                        current: r.get(12)?,
                        error: r.get(13)?,
                        ..Progress::default()
                    })
                },
            )
            .optional()?;
        Ok(match last {
            Some(mut p) => {
                if p.state == "running" {
                    match index::lock(&self.data) {
                        Ok(_) => p.state = "interrupted".into(),
                        Err(e) if e.code == "index_busy" => {
                            p.state = "elsewhere".into();
                            p.running = true;
                        }
                        Err(e) => return Err(e),
                    }
                }
                p
            }
            None => Progress {
                state: "never".into(),
                ..Progress::default()
            },
        })
    }

    fn set_pause(&self, on: bool) -> Result<Value> {
        let job = lock(&self.job);
        job.control.pause.store(on, Ordering::SeqCst);
        drop(job);
        to_json(self.status()?)
    }

    fn cancel(&self, wait: bool) -> Result<Value> {
        let mut job = lock(&self.job);
        job.control.cancel.store(true, Ordering::SeqCst);
        job.control.pause.store(false, Ordering::SeqCst);
        if wait {
            if let Some(h) = job.handle.take() {
                let _ = h.join();
            }
        }
        drop(job);
        to_json(self.status()?)
    }

    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        while self.running() {
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    fn search(&self, args: &Value) -> Result<Value> {
        let q: String = need(args, "q")?;
        if q.len() > 1000 {
            return Err(Error::invalid("q", "the query is too long"));
        }
        let mode: Mode = arg(args, "mode")?.unwrap_or_default();
        let f: Filters = arg(args, "filters")?.unwrap_or_default();
        let limit = arg::<usize>(args, "limit")?.unwrap_or(50).clamp(1, 500);
        let c = self.db()?;
        let mut cache = lock(&self.cache);
        let mut s = Searcher {
            c: &c,
            lex: &self.lex,
            cache: &mut cache,
        };
        to_json(s.search(&q, mode, &f, limit, 3)?)
    }

    fn documents(&self, args: &Value) -> Result<Value> {
        let folder: Option<i64> = arg(args, "folder")?;
        let problems = arg::<bool>(args, "problems")?.unwrap_or(false);
        let limit = arg::<i64>(args, "limit")?.unwrap_or(500).clamp(1, 5000);
        let c = self.db()?;
        let mut w = vec!["1=1".to_string()];
        let mut p: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(f) = folder {
            p.push(rusqlite::types::Value::Integer(f));
            w.push(format!("folder_id=?{}", p.len()));
        }
        if problems {
            w.push("status<>'ok'".into());
        }
        let wh = w.join(" AND ");
        let total: i64 = c.query_row(
            &format!("SELECT COUNT(*) FROM docs WHERE {wh}"),
            rusqlite::params_from_iter(p.iter()),
            |r| r.get(0),
        )?;
        p.push(rusqlite::types::Value::Integer(limit));
        let mut st = c.prepare(&format!(
            "SELECT {} FROM docs WHERE {wh} ORDER BY path LIMIT ?{}",
            search::DOC_COLS,
            p.len()
        ))?;
        let docs = st
            .query_map(rusqlite::params_from_iter(p.iter()), search::doc_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(json!({ "total": total, "documents": docs }))
    }

    pub fn ask(&self, args: &Value) -> Result<Answer> {
        let t0 = Instant::now();
        let question: String = need(args, "question")?;
        let question = question.trim().to_string();
        if question.is_empty() {
            return Err(Error::required("question"));
        }
        if question.len() > 1000 {
            return Err(Error::invalid("question", "the question is too long"));
        }
        let f: Filters = arg(args, "filters")?.unwrap_or_default();
        let generate = arg::<bool>(args, "generate")?.unwrap_or(false);
        let confirm: Option<String> = arg(args, "confirm")?;
        let s = settings::load(&self.data)?;
        let c = self.db()?;
        let max = s.generation.max_passages.clamp(1, llm::MAX_PASSAGES);
        let mut passages: Vec<Numbered> = Vec::new();
        {
            let mut cache = lock(&self.cache);
            let mut sr = Searcher {
                c: &c,
                lex: &self.lex,
                cache: &mut cache,
            };
            let ranked = sr.rank(&question, Mode::Hybrid, &f, true)?;
            let mut per_doc: std::collections::HashMap<i64, usize> = Default::default();
            for h in ranked.hits {
                let n = per_doc.entry(h.doc).or_default();
                if *n >= 2 {
                    continue;
                }
                *n += 1;
                let p = sr.passage(h.chunk, &ranked.query, h.score, h.kw, h.sem)?;
                passages.push(Numbered {
                    n: passages.len() + 1,
                    doc: search::doc(&c, h.doc)?,
                    passage: p,
                });
                if passages.len() >= max {
                    break;
                }
            }
        }
        let plain: Vec<Passage> = passages.iter().map(|p| p.passage.clone()).collect();
        let extract = answer::extract(&self.lex, &question, &plain);
        let mut out = Answer {
            question: question.clone(),
            passages,
            extract,
            generated: None,
            took_ms: 0,
        };
        if generate {
            out.generated =
                Some(self.generate(&s, &question, &out.passages, confirm.as_deref())?);
        }
        out.took_ms = t0.elapsed().as_millis() as u64;
        Ok(out)
    }

    fn generate(
        &self,
        s: &Settings,
        question: &str,
        passages: &[Numbered],
        confirm: Option<&str>,
    ) -> Result<Generated> {
        let g = &s.generation;
        if !g.enabled || g.endpoint.trim().is_empty() {
            return Err(Error::new(
                "generation_disabled",
                "generated answers are off; configure a local endpoint in the settings",
            ));
        }
        if passages.is_empty() {
            return Err(Error::new(
                "no_passages",
                "no passages found to answer from",
            ));
        }
        let ep = Endpoint::parse(&g.endpoint)?;
        let mut budget = llm::MAX_SEND_CHARS;
        let mut sent = Vec::new();
        for p in passages {
            if budget == 0 {
                break;
            }
            let text: String = p.passage.text.chars().take(budget).collect();
            budget = budget.saturating_sub(text.chars().count());
            sent.push(Outgoing {
                n: p.n,
                doc: p.doc.id,
                path: p.doc.path.clone(),
                cite: p.passage.cite_text.clone(),
                chars: text.chars().count(),
                text,
            });
        }
        let fp = llm::fingerprint(&ep, &g.model, question, &sent);
        if !ep.loopback && confirm != Some(fp.as_str()) {
            let list: Vec<Value> = sent
                .iter()
                .map(|o| json!({ "n": o.n, "path": o.path, "cite": o.cite, "chars": o.chars }))
                .collect();
            return Err(Error::new(
                "confirm_required",
                format!(
                    "sending {} passages to {} needs your confirmation",
                    sent.len(),
                    ep.host
                ),
            )
            .with("endpoint", ep.url.clone())
            .with("host", ep.host.clone())
            .with("fingerprint", fp)
            .with("chars", sent.iter().map(|o| o.chars).sum::<usize>() as u64)
            .with("passages", Value::Array(list)));
        }
        let t0 = Instant::now();
        let body = llm::request(&g.model, question, &sent);
        let reply =
            self.transport
                .post(&ep.chat_url(), &body, Duration::from_secs(g.timeout_secs))?;
        let text = llm::answer_text(&reply)?;
        Ok(Generated {
            text,
            model: g.model.clone(),
            endpoint: ep.url.clone(),
            loopback: ep.loopback,
            sent_chars: sent.iter().map(|o| o.chars).sum(),
            sent,
            took_ms: t0.elapsed().as_millis() as u64,
        })
    }

    fn check_endpoint(&self) -> Result<Value> {
        let s = settings::load(&self.data)?;
        if s.generation.endpoint.trim().is_empty() {
            return Err(Error::required("endpoint"));
        }
        let ep = Endpoint::parse(&s.generation.endpoint)?;
        let v = self
            .transport
            .get(&ep.models_url(), Duration::from_secs(10))?;
        let models: Vec<String> = v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str().map(String::from))
            .take(50)
            .collect();
        Ok(json!({ "endpoint": ep.url, "loopback": ep.loopback, "models": models }))
    }
}

fn check_mb(mb: u64) -> Result<()> {
    if mb == 0 || mb > MAX_MB {
        return Err(Error::invalid(
            "max_mb",
            format!("the size limit must be 1 to {MAX_MB} MiB"),
        )
        .with("max", MAX_MB));
    }
    Ok(())
}
