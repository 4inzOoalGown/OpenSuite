use crate::content::{self, ContentReport, Job};
use crate::error::{Error, Result};
use crate::index::{now, path_str, Batch, Excludes, Fields, Index, Root, ScanReport};
use crate::walk::{Kind, PortableWalker, Visit, Walker};
use notify_debouncer_full::notify::event::{ModifyKind, RenameMode};
use notify_debouncer_full::notify::{self, EventKind, RecursiveMode};
use notify_debouncer_full::{new_debouncer_opt, Config, DebounceEventResult, DebouncedEvent};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    #[default]
    Native,
    Poll,
    Manual,
}

#[derive(Debug, Clone)]
pub struct WatchOptions {
    pub debounce: Duration,
    pub backend: Backend,
    pub poll_interval: Duration,
    pub retry: Duration,
}

impl Default for WatchOptions {
    fn default() -> WatchOptions {
        WatchOptions {
            debounce: Duration::from_millis(400),
            backend: Backend::Native,
            poll_interval: Duration::from_secs(30),
            retry: Duration::from_secs(2),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct BatchReport {
    pub at: i64,
    pub events: u64,
    pub added: u64,
    pub updated: u64,
    pub removed: u64,
    pub renamed: u64,
    pub content: u64,
    pub skipped: u64,
    pub errors: u64,
    pub rescans: u64,
    pub ms: u64,
}

impl BatchReport {
    fn changed(&self) -> bool {
        self.added + self.updated + self.removed + self.renamed + self.content > 0
    }

    fn add(&mut self, o: &BatchReport) {
        self.events += o.events;
        self.added += o.added;
        self.updated += o.updated;
        self.removed += o.removed;
        self.renamed += o.renamed;
        self.content += o.content;
        self.skipped += o.skipped;
        self.errors += o.errors;
        self.rescans += o.rescans;
        self.ms += o.ms;
        self.at = self.at.max(o.at);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RootState {
    #[default]
    Watching,
    Reconciling,
    Waiting,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WatchedRoot {
    pub id: i64,
    pub path: String,
    pub state: RootState,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct WatchStatus {
    pub running: bool,
    pub backend: Option<Backend>,
    pub debounce_ms: u64,
    pub roots: Vec<WatchedRoot>,
    pub pending: u64,
    pub busy: bool,
    pub last_update: Option<i64>,
    pub last_batch: Option<BatchReport>,
    pub totals: BatchReport,
    pub batches: u64,
    pub errors: u64,
    pub error_samples: Vec<String>,
    pub generation: u64,
}

enum Msg {
    Notify(DebounceEventResult),
    Refresh,
    Rescan(Option<i64>),
    Stop,
}

struct Shared {
    status: Mutex<WatchStatus>,
    pending: AtomicU64,
    stop: AtomicBool,
}

type OnBatch = Box<dyn Fn(&BatchReport) + Send>;

pub struct Watcher {
    tx: Sender<Msg>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    pub fn start(data: &Path, opts: WatchOptions, on_batch: Option<OnBatch>) -> Result<Watcher> {
        Index::open(data)?;
        let (tx, rx) = channel();
        let shared = Arc::new(Shared {
            status: Mutex::new(WatchStatus {
                running: true,
                backend: Some(opts.backend),
                debounce_ms: opts.debounce.as_millis() as u64,
                busy: true,
                ..Default::default()
            }),
            pending: AtomicU64::new(0),
            stop: AtomicBool::new(false),
        });
        let data = data.to_path_buf();
        let (s, t) = (shared.clone(), tx.clone());
        let thread = std::thread::Builder::new()
            .name("opensearch-watch".into())
            .spawn(move || Writer::run(data, opts, rx, t, s, on_batch))?;
        Ok(Watcher {
            tx,
            shared,
            thread: Some(thread),
        })
    }

    pub fn status(&self) -> WatchStatus {
        let mut s = self.shared.status.lock().unwrap().clone();
        s.pending = self.shared.pending.load(Ordering::Relaxed);
        s
    }

    pub fn refresh(&self) {
        let _ = self.tx.send(Msg::Refresh);
    }

    pub fn rescan(&self, root: Option<i64>) {
        let _ = self.tx.send(Msg::Rescan(root));
    }

    pub fn feed(&self, result: DebounceEventResult) {
        if let Ok(ev) = &result {
            self.shared
                .pending
                .fetch_add(ev.len() as u64, Ordering::Relaxed);
        }
        let _ = self.tx.send(Msg::Notify(result));
    }

    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let t = Instant::now();
        while t.elapsed() < timeout {
            let s = self.status();
            if !s.busy && s.pending == 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    pub fn stop(mut self) -> WatchStatus {
        self.halt();
        let mut s = self.status();
        s.running = false;
        s
    }

    fn halt(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        let _ = self.tx.send(Msg::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.shared.status.lock().unwrap().running = false;
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.halt();
    }
}

trait Source {
    fn watch(&mut self, p: &Path) -> notify::Result<()>;
    fn unwatch(&mut self, p: &Path) -> notify::Result<()>;
}

impl<T: notify::Watcher, C: notify_debouncer_full::FileIdCache> Source
    for notify_debouncer_full::Debouncer<T, C>
{
    fn watch(&mut self, p: &Path) -> notify::Result<()> {
        notify_debouncer_full::Debouncer::watch(self, p, RecursiveMode::Recursive)
    }
    fn unwatch(&mut self, p: &Path) -> notify::Result<()> {
        notify_debouncer_full::Debouncer::unwatch(self, p)
    }
}

struct Manual;

impl Source for Manual {
    fn watch(&mut self, _: &Path) -> notify::Result<()> {
        Ok(())
    }
    fn unwatch(&mut self, _: &Path) -> notify::Result<()> {
        Ok(())
    }
}

fn source(opts: &WatchOptions, tx: Sender<Msg>, shared: Arc<Shared>) -> Result<Box<dyn Source>> {
    let handler = move |r: DebounceEventResult| {
        if let Ok(ev) = &r {
            shared.pending.fetch_add(ev.len() as u64, Ordering::Relaxed);
        }
        let _ = tx.send(Msg::Notify(r));
    };
    let fail = |e: notify::Error| Error::Invalid(format!("file system watcher: {e}"));
    let cfg = Config::default().with_timeout(opts.debounce);
    Ok(match opts.backend {
        Backend::Native => Box::new(
            new_debouncer_opt::<_, notify::RecommendedWatcher, _>(
                cfg,
                handler,
                notify_debouncer_full::RecommendedCache::new(),
            )
            .map_err(fail)?,
        ),
        Backend::Poll => Box::new(
            new_debouncer_opt::<_, notify::PollWatcher, _>(
                cfg.with_notify_config(
                    notify::Config::default().with_poll_interval(opts.poll_interval),
                ),
                handler,
                notify_debouncer_full::NoCache::new(),
            )
            .map_err(fail)?,
        ),
        Backend::Manual => Box::new(Manual),
    })
}

enum Change {
    Path(PathBuf),
    Rename(PathBuf, PathBuf),
}

fn changes(ev: &DebouncedEvent, out: &mut Vec<Change>) {
    match ev.kind {
        EventKind::Access(_) | EventKind::Other => {}
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) if ev.paths.len() == 2 => {
            out.push(Change::Rename(ev.paths[0].clone(), ev.paths[1].clone()))
        }
        _ => out.extend(ev.paths.iter().cloned().map(Change::Path)),
    }
}

struct Writer {
    ix: Index,
    shared: Arc<Shared>,
    src: Box<dyn Source>,
    roots: Vec<Root>,
    ex: Excludes,
    watched: HashMap<i64, PathBuf>,
    need: BTreeSet<i64>,
    retry_at: Option<Instant>,
    retry: Duration,
    on_batch: Option<OnBatch>,
}

impl Writer {
    fn run(
        data: PathBuf,
        opts: WatchOptions,
        rx: Receiver<Msg>,
        tx: Sender<Msg>,
        shared: Arc<Shared>,
        on_batch: Option<OnBatch>,
    ) {
        let opened = Index::open(&data).and_then(|ix| Ok((ix, source(&opts, tx, shared.clone())?)));
        let (ix, src) = match opened {
            Ok(x) => x,
            Err(e) => {
                let mut s = shared.status.lock().unwrap();
                s.running = false;
                s.busy = false;
                s.errors += 1;
                s.error_samples.push(e.to_string());
                return;
            }
        };
        let mut w = Writer {
            ix,
            shared,
            src,
            roots: Vec::new(),
            ex: Excludes::new(&[]),
            watched: HashMap::new(),
            need: BTreeSet::new(),
            retry_at: None,
            retry: opts.retry,
            on_batch,
        };
        w.refresh(true);
        loop {
            w.tick();
            w.publish();
            let wait = match (w.retry_at, w.need.is_empty()) {
                (Some(t), _) => t.saturating_duration_since(Instant::now()),
                (None, false) => Duration::ZERO,
                (None, true) => Duration::from_secs(3600),
            };
            let first = match rx.recv_timeout(wait) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let mut msgs = vec![first];
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
            if w.handle(msgs) {
                break;
            }
        }
        w.publish();
    }

    fn stopping(&self) -> bool {
        self.shared.stop.load(Ordering::Relaxed)
    }

    fn error(&self, msg: String) {
        let mut s = self.shared.status.lock().unwrap();
        s.errors += 1;
        s.error_samples.push(msg);
        let n = s.error_samples.len();
        if n > 20 {
            s.error_samples.drain(..n - 20);
        }
    }

    fn set_root(&self, id: i64, state: RootState, error: Option<String>) {
        let mut s = self.shared.status.lock().unwrap();
        if let Some(r) = s.roots.iter_mut().find(|r| r.id == id) {
            r.state = state;
            r.error = error;
        }
    }

    fn publish(&self) {
        let mut s = self.shared.status.lock().unwrap();
        s.busy = !self.need.is_empty();
    }

    fn refresh(&mut self, initial: bool) {
        let (roots, ex) = match self.ix.roots().and_then(|r| Ok((r, self.ix.excludes()?))) {
            Ok(x) => x,
            Err(e) => {
                self.error(format!("reading folders: {e}"));
                return;
            }
        };
        self.ex = Excludes::new(&ex);
        for (id, p) in self.watched.clone() {
            if !roots.iter().any(|r| r.id == id && Path::new(&r.path) == p) {
                let _ = self.src.unwatch(&p);
                self.watched.remove(&id);
                self.need.remove(&id);
            }
        }
        let mut list = Vec::new();
        for r in &roots {
            let prev = self
                .shared
                .status
                .lock()
                .unwrap()
                .roots
                .iter()
                .find(|x| x.id == r.id)
                .cloned();
            let mut state = prev.as_ref().map(|p| p.state).unwrap_or_default();
            let mut error = prev.and_then(|p| p.error);
            if !self.watched.contains_key(&r.id) {
                match self.src.watch(Path::new(&r.path)) {
                    Ok(()) => {
                        self.watched.insert(r.id, PathBuf::from(&r.path));
                        state = RootState::Watching;
                        error = None;
                        if initial || r.scanned.is_some() {
                            self.need.insert(r.id);
                        }
                    }
                    Err(e) => {
                        state = RootState::Unavailable;
                        error = Some(e.to_string());
                        self.error(format!("{}: {e}", r.path));
                        if self.retry_at.is_none() {
                            self.retry_at = Some(Instant::now() + self.retry * 15);
                        }
                    }
                }
            }
            list.push(WatchedRoot {
                id: r.id,
                path: r.path.clone(),
                state,
                error,
            });
        }
        self.roots = roots;
        self.shared.status.lock().unwrap().roots = list;
    }

    fn handle(&mut self, msgs: Vec<Msg>) -> bool {
        let started = Instant::now();
        let mut list = Vec::new();
        let mut events = 0u64;
        let mut stop = false;
        let mut refresh = false;
        for m in msgs {
            match m {
                Msg::Stop => stop = true,
                Msg::Refresh => refresh = true,
                Msg::Rescan(None) => self.need.extend(self.roots.iter().map(|r| r.id)),
                Msg::Rescan(Some(id)) => {
                    self.need.insert(id);
                }
                Msg::Notify(Ok(evs)) => {
                    events += evs.len() as u64;
                    for ev in &evs {
                        if ev.need_rescan() {
                            self.rescan_for(ev.paths.first());
                        } else {
                            changes(ev, &mut list);
                        }
                    }
                }
                Msg::Notify(Err(errs)) => {
                    for e in errs {
                        self.error(format!("watcher: {e}"));
                        if e.paths.is_empty() {
                            self.rescan_for(None);
                        }
                        for p in &e.paths {
                            self.rescan_for(Some(p));
                        }
                    }
                }
            }
        }
        if stop {
            self.shared.pending.fetch_sub(
                events.min(self.shared.pending.load(Ordering::Relaxed)),
                Ordering::Relaxed,
            );
            return true;
        }
        if refresh {
            self.refresh(false);
        }
        if !list.is_empty() {
            let mut rep = BatchReport {
                at: now(),
                events,
                ..Default::default()
            };
            if let Err(e) = self.apply(&list, &mut rep) {
                rep.errors += 1;
                self.error(format!("applying changes: {e}"));
                self.rescan_for(None);
            }
            rep.ms = started.elapsed().as_millis() as u64;
            self.finish(rep);
        }
        self.shared.pending.fetch_sub(
            events.min(self.shared.pending.load(Ordering::Relaxed)),
            Ordering::Relaxed,
        );
        false
    }

    fn finish(&self, rep: BatchReport) {
        {
            let mut s = self.shared.status.lock().unwrap();
            s.batches += 1;
            s.totals.add(&rep);
            if rep.changed() {
                s.generation += 1;
                s.last_update = Some(rep.at);
            }
            s.last_batch = Some(rep.clone());
        }
        if let Some(f) = &self.on_batch {
            f(&rep);
        }
    }

    fn rescan_for(&mut self, path: Option<&PathBuf>) {
        match path.and_then(|p| self.root_of(p)) {
            Some(r) => {
                self.need.insert(r.id);
            }
            None => self.need.extend(self.roots.iter().map(|r| r.id)),
        }
    }

    fn root_of(&self, p: &Path) -> Option<&Root> {
        self.roots.iter().find(|r| p.starts_with(&r.path))
    }

    fn tick(&mut self) {
        if self.stopping() {
            return;
        }
        if let Some(t) = self.retry_at {
            if Instant::now() < t {
                return;
            }
            self.retry_at = None;
            if self.roots.iter().any(|r| !self.watched.contains_key(&r.id)) {
                self.refresh(false);
            }
        }
        self.reconcile();
    }

    fn reconcile(&mut self) {
        if self.need.is_empty() {
            return;
        }
        let lock = match self.ix.lock_scan() {
            Ok(l) => l,
            Err(Error::Busy(_)) => {
                for id in &self.need {
                    self.set_root(*id, RootState::Waiting, None);
                }
                self.retry_at = Some(Instant::now() + self.retry);
                return;
            }
            Err(e) => {
                self.error(format!("reconcile: {e}"));
                self.retry_at = Some(Instant::now() + self.retry);
                return;
            }
        };
        let ids: Vec<i64> = std::mem::take(&mut self.need).into_iter().collect();
        for id in ids {
            if self.stopping() {
                self.need.insert(id);
                break;
            }
            let Ok(root) = self.ix.root(id) else {
                continue;
            };
            if !self.watched.contains_key(&id) {
                continue;
            }
            self.set_root(id, RootState::Reconciling, None);
            {
                self.shared.status.lock().unwrap().busy = true;
            }
            let started = Instant::now();
            let stop = &self.shared.stop;
            let res = self
                .ix
                .scan_locked(&PortableWalker, &root, stop, &mut |_| {})
                .and_then(|scan| {
                    let c = if scan.cancelled {
                        ContentReport::default()
                    } else {
                        self.ix.index_content(&root, stop)?
                    };
                    Ok((scan, c))
                });
            match res {
                Ok((scan, c)) => {
                    self.set_root(id, RootState::Watching, None);
                    self.finish(reconcile_report(&scan, &c, started));
                }
                Err(Error::NotADirectory(p)) => {
                    let msg = format!("{} is not available", p.display());
                    self.set_root(id, RootState::Unavailable, Some(msg.clone()));
                    self.error(msg);
                }
                Err(e) => {
                    self.set_root(id, RootState::Watching, Some(e.to_string()));
                    self.error(format!("reconcile {}: {e}", root.path));
                }
            }
        }
        drop(lock);
    }

    fn apply(&mut self, list: &[Change], rep: &mut BatchReport) -> Result<()> {
        let mut jobs: Vec<(i64, i64, Job)> = Vec::new();
        {
            let mut ap = Apply {
                conn: &self.ix.conn,
                roots: &self.roots,
                ex: &self.ex,
                rep,
                jobs: &mut jobs,
                samples: Vec::new(),
                batch: Batch::begin(&self.ix.conn)?,
                unavailable: Vec::new(),
            };
            let mut seen = BTreeSet::new();
            for c in list {
                match c {
                    Change::Path(p) => {
                        if seen.insert(p.clone()) {
                            ap.path(p)?;
                        }
                    }
                    Change::Rename(a, b) => {
                        seen.remove(a);
                        seen.remove(b);
                        ap.rename(a, b)?;
                    }
                }
            }
            let Apply {
                batch,
                samples,
                unavailable,
                ..
            } = ap;
            batch.commit()?;
            for s in samples {
                self.error(s);
            }
            for (id, msg) in unavailable {
                self.set_root(id, RootState::Unavailable, Some(msg));
            }
        }
        let mut c = ContentReport::default();
        let mut by_max: HashMap<i64, Vec<Job>> = HashMap::new();
        for (_, max, job) in jobs {
            by_max.entry(max).or_default().push(job);
        }
        for (max, list) in by_max {
            for chunk in list.chunks(256) {
                self.ix.store_content(chunk, max, &mut c)?;
            }
        }
        rep.content += c.indexed;
        rep.errors += c.errors;
        for s in c.error_samples {
            self.error(s);
        }
        Ok(())
    }
}

fn reconcile_report(scan: &ScanReport, c: &ContentReport, started: Instant) -> BatchReport {
    BatchReport {
        at: now(),
        events: 0,
        added: scan.added,
        updated: scan.updated,
        removed: scan.removed,
        renamed: 0,
        content: c.indexed,
        skipped: scan.errors,
        errors: c.errors,
        rescans: 1,
        ms: started.elapsed().as_millis() as u64,
    }
}

fn mtime(m: &fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn kind_of(m: &fs::Metadata) -> Kind {
    let ft = m.file_type();
    if ft.is_symlink() {
        Kind::Link
    } else if ft.is_dir() {
        Kind::Dir
    } else {
        Kind::File
    }
}

fn subtree_bounds(p: &str) -> (String, String) {
    let sep = std::path::MAIN_SEPARATOR;
    let next = char::from_u32(sep as u32 + 1).unwrap_or(sep);
    let base = p.trim_end_matches(['/', '\\']);
    (format!("{base}{sep}"), format!("{base}{next}"))
}

struct Apply<'a> {
    conn: &'a rusqlite::Connection,
    roots: &'a [Root],
    ex: &'a Excludes,
    rep: &'a mut BatchReport,
    jobs: &'a mut Vec<(i64, i64, Job)>,
    samples: Vec<String>,
    batch: Batch<'a>,
    unavailable: Vec<(i64, String)>,
}

impl Apply<'_> {
    fn root_of(&self, p: &Path) -> Option<&'_ Root> {
        self.roots.iter().find(|r| p.starts_with(&r.path))
    }

    fn excluded(&self, root: &Root, p: &Path) -> bool {
        let Ok(rel) = p.strip_prefix(&root.path) else {
            return true;
        };
        rel.components()
            .any(|c| self.ex.matches("", &c.as_os_str().to_string_lossy()))
            || self.ex.matches(&path_str(p), "")
    }

    fn sample(&mut self, s: String) {
        if self.samples.len() < 20 {
            self.samples.push(s);
        }
    }

    fn delete_tree(&mut self, p: &Path) -> Result<()> {
        let path = path_str(p);
        let (lo, hi) = subtree_bounds(&path);
        let n = self.conn.execute(
            "DELETE FROM entries WHERE path = ?1 OR (path >= ?2 AND path < ?3)",
            params![path, lo, hi],
        )? as u64;
        self.rep.removed += n;
        self.batch.wrote(n)
    }

    fn row(&self, path: &str) -> Result<Option<(i64, i64, i64, i64)>> {
        Ok(self
            .conn
            .prepare_cached("SELECT id, kind, size, mtime FROM entries WHERE path = ?1")?
            .query_row([path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?)
    }

    fn content_job(&mut self, root: &Root, id: i64, p: &Path, kind: Kind, size: i64, mtime: i64) {
        if !root.content || kind != Kind::File {
            return;
        }
        let f = Fields::of(p, kind);
        if !content::eligible_ext(&f.ext) || size > root.content_max {
            let _ = self
                .conn
                .execute("DELETE FROM content_fts WHERE rowid = ?1", [id]);
            let _ = self
                .conn
                .execute("DELETE FROM content_state WHERE id = ?1", [id]);
            return;
        }
        self.jobs.push((
            root.id,
            root.content_max,
            Job {
                id,
                path: path_str(p),
                size,
                mtime,
            },
        ));
    }

    fn path(&mut self, p: &Path) -> Result<()> {
        let Some(root) = self.root_of(p).cloned() else {
            return Ok(());
        };
        if p == Path::new(&root.path) {
            if !p.is_dir() {
                self.unavailable
                    .push((root.id, format!("{} is not available", root.path)));
            }
            return Ok(());
        }
        if self.excluded(&root, p) {
            return self.delete_tree(p);
        }
        let m = match fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return self.delete_tree(p),
            Err(e) => {
                self.rep.skipped += 1;
                self.sample(format!("{}: {e}", p.display()));
                return Ok(());
            }
        };
        if let Some(parent) = p.parent() {
            if parent != Path::new(&root.path)
                && parent.starts_with(&root.path)
                && self.row(&path_str(parent))?.is_none()
            {
                return self.path(parent);
            }
        }
        let kind = kind_of(&m);
        let size = if kind == Kind::File {
            m.len() as i64
        } else {
            0
        };
        let mt = mtime(&m);
        let path = path_str(p);
        match self.row(&path)? {
            Some((id, k, s, t)) if k == kind.code() => {
                if (s, t) != (size, mt) {
                    self.conn.execute(
                        "UPDATE entries SET size = ?2, mtime = ?3 WHERE id = ?1",
                        params![id, size, mt],
                    )?;
                    self.rep.updated += 1;
                    self.batch.wrote(1)?;
                    self.content_job(&root, id, p, kind, size, mt);
                }
            }
            old => {
                if old.is_some() {
                    self.delete_tree(p)?;
                }
                let id = self.insert(&root, p, kind, size, mt)?;
                self.content_job(&root, id, p, kind, size, mt);
                if kind == Kind::Dir {
                    self.walk_into(&root, p)?;
                }
            }
        }
        Ok(())
    }

    fn insert(&mut self, root: &Root, p: &Path, kind: Kind, size: i64, mt: i64) -> Result<i64> {
        let f = Fields::of(p, kind);
        let id: i64 = self
            .conn
            .prepare_cached(
                "INSERT INTO entries(root, path, dir, name, lname, ext, kind, size, mtime)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(path) DO UPDATE SET kind = excluded.kind, size = excluded.size, mtime = excluded.mtime
                 RETURNING id",
            )?
            .query_row(
                params![root.id, path_str(p), f.dir, f.name, f.lname, f.ext, kind.code(), size, mt],
                |r| r.get(0),
            )?;
        self.rep.added += 1;
        self.batch.wrote(1)?;
        Ok(id)
    }

    fn walk_into(&mut self, root: &Root, dir: &Path) -> Result<()> {
        let ex = self.ex;
        let skip = |p: &Path, name: &str| ex.matches(&path_str(p), name);
        let mut fail = None;
        let mut visit = |v: Visit| -> bool {
            match v {
                Visit::Error(p, e) => {
                    self.rep.skipped += 1;
                    self.sample(format!("{}: {e}", p.display()));
                }
                Visit::Entry(e) => {
                    let size = e.size as i64;
                    match self.insert(root, &e.path, e.kind, size, e.mtime) {
                        Ok(id) => self.content_job(root, id, &e.path, e.kind, size, e.mtime),
                        Err(err) => {
                            fail = Some(err);
                            return false;
                        }
                    }
                }
            }
            true
        };
        PortableWalker.walk(dir, &skip, &mut visit);
        fail.map_or(Ok(()), Err)
    }

    fn rename(&mut self, a: &Path, b: &Path) -> Result<()> {
        let (ra, rb) = (self.root_of(a).cloned(), self.root_of(b).cloned());
        let same = matches!((&ra, &rb), (Some(x), Some(y)) if x.id == y.id);
        let from = path_str(a);
        let old = self.row(&from)?;
        let movable = same
            && old.is_some()
            && b != Path::new(&rb.as_ref().unwrap().path)
            && !self.excluded(rb.as_ref().unwrap(), b)
            && fs::symlink_metadata(b).is_ok();
        if !movable {
            self.path(a)?;
            return self.path(b);
        }
        let root = rb.unwrap();
        if let Some(parent) = b.parent() {
            if parent != Path::new(&root.path) && self.row(&path_str(parent))?.is_none() {
                self.path(a)?;
                return self.path(parent);
            }
        }
        let (id, kind, _, _) = old.unwrap();
        let to = path_str(b);
        self.delete_tree(b)?;
        let f = Fields::of(b, Kind::from_code(kind));
        self.conn.execute(
            "UPDATE entries SET path = ?2, dir = ?3, name = ?4, lname = ?5, ext = ?6 WHERE id = ?1",
            params![id, to, f.dir, f.name, f.lname, f.ext],
        )?;
        let (lo, hi) = subtree_bounds(&from);
        let cut = from.trim_end_matches(['/', '\\']).chars().count() as i64 + 1;
        let moved = self.conn.execute(
            "UPDATE entries SET path = ?1 || substr(path, ?2), dir = ?1 || substr(dir, ?2)
             WHERE path >= ?3 AND path < ?4",
            params![to.trim_end_matches(['/', '\\']), cut, lo, hi],
        )? as u64;
        self.rep.renamed += 1;
        self.batch.wrote(1 + moved)?;
        self.path(b)
    }
}
