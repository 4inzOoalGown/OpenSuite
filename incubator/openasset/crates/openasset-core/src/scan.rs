use crate::db::{self, Settings};
use crate::meta::{self, Extracted};
use crate::similar;
use crate::{hash_bytes, hash_file, mtime_ms, now_ms, Error, Result};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Default)]
pub struct Progress {
    pub running: bool,
    pub state: String,
    pub scan_id: Option<i64>,
    pub library_id: Option<i64>,
    pub library: String,
    pub libraries_total: usize,
    pub libraries_done: usize,
    pub files_total: u64,
    pub files_done: u64,
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub current: String,
    pub new: u64,
    pub changed: u64,
    pub unchanged: u64,
    pub missing: u64,
    pub moved: u64,
    pub errors: u64,
    pub started: i64,
    pub finished: Option<i64>,
    pub message: Option<String>,
}

impl Progress {
    pub(crate) fn add(&mut self, o: &Progress) {
        self.files_total += o.files_total;
        self.files_done += o.files_done;
        self.bytes_total += o.bytes_total;
        self.bytes_done += o.bytes_done;
        self.new += o.new;
        self.changed += o.changed;
        self.unchanged += o.unchanged;
        self.missing += o.missing;
        self.errors += o.errors;
    }

    pub(crate) fn take_totals(&mut self, sum: &Progress) {
        self.files_total = sum.files_total;
        self.files_done = sum.files_done;
        self.bytes_total = sum.bytes_total;
        self.bytes_done = sum.bytes_done;
        self.new = sum.new;
        self.changed = sum.changed;
        self.unchanged = sum.unchanged;
        self.missing = sum.missing;
        self.moved = sum.moved;
        self.errors = sum.errors;
    }
}

#[derive(Default)]
pub struct Ctl {
    pub cancel: AtomicBool,
    pub progress: Mutex<Progress>,
}

impl Ctl {
    pub fn progress(&self) -> Progress {
        self.progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn update(&self, f: impl FnOnce(&mut Progress)) {
        f(&mut self.progress.lock().unwrap_or_else(|e| e.into_inner()));
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

#[derive(Clone)]
struct Candidate {
    path: PathBuf,
    rel: String,
    kind: &'static str,
    format: &'static str,
}

#[derive(Clone)]
struct Job {
    c: Candidate,
    size: u64,
    mtime: i64,
    old_hash: Option<String>,
    old_ok: bool,
}

enum Work {
    Touch,
    Full(String, std::result::Result<Extracted, String>),
    Unreadable(String),
}

struct Outcome {
    job: Job,
    res: Work,
    print: Option<(String, similar::Outcome)>,
}

fn rel_of(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn walk(
    root: &Path,
    exclude: &[PathBuf],
    issues: &mut Vec<(String, &'static str, String)>,
    ctl: &Ctl,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if ctl.cancelled() {
            break;
        }
        let rd = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            Err(e) => {
                issues.push((dir.display().to_string(), "unreadable_dir", e.to_string()));
                continue;
            }
        };
        for ent in rd {
            let ent = match ent {
                Ok(e) => e,
                Err(e) => {
                    issues.push((dir.display().to_string(), "unreadable_dir", e.to_string()));
                    continue;
                }
            };
            let p = ent.path();
            let ft = match ent.file_type() {
                Ok(t) => t,
                Err(e) => {
                    issues.push((p.display().to_string(), "unreadable", e.to_string()));
                    continue;
                }
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !exclude.iter().any(|x| x == &p) {
                    stack.push(p);
                }
            } else if ft.is_file() {
                if let Some((kind, format)) = meta::format_of(&p) {
                    out.push(Candidate {
                        rel: rel_of(root, &p),
                        path: p,
                        kind,
                        format,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

fn process(job: Job, printed: &HashSet<String>) -> Outcome {
    let (res, print) = work(&job, printed);
    Outcome { job, res, print }
}

fn work(job: &Job, printed: &HashSet<String>) -> (Work, Option<(String, similar::Outcome)>) {
    let unreadable = |e: std::io::Error| (Work::Unreadable(e.to_string()), None);
    let src = match meta::read_src(&job.c.path, job.size) {
        Ok(s) => s,
        Err(e) => return unreadable(e),
    };
    let hash = match &src {
        meta::Src::Mem(b) => hash_bytes(b),
        meta::Src::File(p) => match hash_file(p) {
            Ok(h) => h,
            Err(e) => return unreadable(e),
        },
    };
    let print = || {
        let p = match &src {
            meta::Src::Mem(b) => similar::from_bytes(b),
            meta::Src::File(_) => Err(format!(
                "image file is larger than {} MiB",
                meta::IN_MEMORY_LIMIT >> 20
            )),
        };
        (hash.clone(), p)
    };
    let image = job.c.kind == "image" && !printed.contains(&hash);
    if job.old_ok && job.old_hash.as_deref() == Some(hash.as_str()) {
        return (Work::Touch, image.then(print));
    }
    let x = meta::extract(&job.c.path, job.c.format, &src);
    let print = (image && x.is_ok()).then(print);
    (Work::Full(hash, x), print)
}

pub struct Summary {
    pub scan_id: i64,
    pub state: String,
}

pub fn scan_library(
    db_path: &Path,
    library_id: i64,
    run: i64,
    ctl: &Ctl,
    exclude: &[PathBuf],
    threads: usize,
) -> Result<Summary> {
    let mut c = db::open(db_path)?;
    let settings: Settings = db::settings(&c)?;
    let root: String = c
        .query_row(
            "SELECT path FROM libraries WHERE id=?1",
            [library_id],
            |r| r.get(0),
        )
        .map_err(|_| Error::not_found("library", library_id))?;
    let root = PathBuf::from(root);
    let started = now_ms();
    c.execute(
        "INSERT INTO scans(library_id, started, state) VALUES(?1, ?2, 'running')",
        params![library_id, started],
    )?;
    let scan_id = c.last_insert_rowid();
    ctl.update(|p| {
        p.scan_id = Some(scan_id);
        p.library_id = Some(library_id);
        p.library = root.display().to_string();
        p.state = "listing".into();
        p.files_total = 0;
        p.files_done = 0;
        p.bytes_total = 0;
        p.bytes_done = 0;
        p.current = String::new();
        p.new = 0;
        p.changed = 0;
        p.unchanged = 0;
        p.missing = 0;
        p.errors = 0;
    });
    let finish = |c: &Connection, state: &str, p: &Progress, hashed: u64| -> Result<()> {
        c.execute(
            "UPDATE scans SET finished=?2, state=?3, files=?4, new=?5, changed=?6, unchanged=?7, missing=?8, errors=?9, hashed_bytes=?10 WHERE id=?1",
            params![scan_id, now_ms(), state, p.files_total as i64, p.new as i64, p.changed as i64, p.unchanged as i64, p.missing as i64, p.errors as i64, hashed as i64],
        )?;
        Ok(())
    };
    if !root.is_dir() {
        c.execute("DELETE FROM issues WHERE library_id=?1", [library_id])?;
        c.execute(
            "INSERT INTO issues(library_id, path, code, message, at) VALUES(?1, ?2, 'library_unavailable', 'library folder is not available; nothing was marked missing', ?3)",
            params![library_id, root.display().to_string(), now_ms()],
        )?;
        ctl.update(|p| p.errors += 1);
        finish(&c, "failed", &ctl.progress(), 0)?;
        return Ok(Summary {
            scan_id,
            state: "failed".into(),
        });
    }
    let mut issues = Vec::new();
    let cands = walk(&root, exclude, &mut issues, ctl);
    let mut existing: HashMap<String, (i64, i64, i64, Option<String>, String)> = HashMap::new();
    {
        let mut st = c.prepare(
            "SELECT path, id, size, mtime, hash, status FROM assets WHERE library_id=?1",
        )?;
        for r in st.query_map([library_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?),
            ))
        })? {
            let (k, v) = r?;
            existing.insert(k, v);
        }
    }
    let printed = similar::known(&c)?;
    let mut jobs = Vec::new();
    let mut unchanged = Vec::new();
    for cand in cands {
        let md = match std::fs::metadata(&cand.path) {
            Ok(m) => m,
            Err(e) => {
                issues.push((cand.path.display().to_string(), "unreadable", e.to_string()));
                continue;
            }
        };
        let size = md.len();
        let mtime = mtime_ms(&md);
        let key = cand.path.display().to_string();
        match existing.get(&key) {
            Some((id, s, m, h, st))
                if *s == size as i64
                    && *m == mtime
                    && (st == "error"
                        || st == "ok"
                            && (cand.kind != "image"
                                || h.as_ref().is_some_and(|h| printed.contains(h)))) =>
            {
                unchanged.push(*id);
            }
            Some((_, _, _, h, st)) => jobs.push(Job {
                old_hash: h.clone(),
                old_ok: st == "ok",
                c: cand,
                size,
                mtime,
            }),
            None => jobs.push(Job {
                old_hash: None,
                old_ok: false,
                c: cand,
                size,
                mtime,
            }),
        }
    }
    let total = (jobs.len() + unchanged.len()) as u64;
    let bytes_total: u64 = jobs.iter().map(|j| j.size).sum();
    ctl.update(|p| {
        p.state = "indexing".into();
        p.files_total = total;
        p.bytes_total = bytes_total;
        p.unchanged = unchanged.len() as u64;
        p.files_done = unchanged.len() as u64;
    });
    {
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM issues WHERE library_id=?1", [library_id])?;
        let mut kept = 0;
        for chunk in unchanged.chunks(500) {
            let ids = chunk
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(",");
            tx.execute(
                &format!("UPDATE assets SET seen_scan=?1, seen_run=?2 WHERE id IN ({ids})"),
                [scan_id, run],
            )?;
            kept += tx.execute(
                &format!(
                    "INSERT INTO issues(library_id, path, code, message, at) SELECT library_id, path, 'parse_error', COALESCE(error, ''), ?1 FROM assets WHERE id IN ({ids}) AND status = 'error'"
                ),
                [now_ms()],
            )?;
        }
        tx.commit()?;
        ctl.update(|p| p.errors += kept as u64);
    }
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::sync_channel::<Outcome>(64);
    let jobs_ref = &jobs;
    let mut hashed = 0u64;
    let mut write_err: Option<Error> = None;
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            let tx = tx.clone();
            let next = &next;
            let printed = &printed;
            s.spawn(move || loop {
                if ctl.cancelled() {
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs_ref.get(i) else { break };
                if tx.send(process(job.clone(), printed)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        let mut batch: Vec<Outcome> = Vec::new();
        let mut last = Instant::now();
        let flush = |c: &mut Connection, batch: &mut Vec<Outcome>| -> Result<()> {
            if batch.is_empty() {
                return Ok(());
            }
            let t = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            for o in batch.drain(..) {
                let (kind_new, err) = write_outcome(&t, library_id, scan_id, run, &settings, &o)?;
                if let Some((hash, p)) = &o.print {
                    similar::store(&t, hash, p)?;
                }
                if let Some(e) = err {
                    t.execute(
                        "INSERT INTO issues(library_id, path, code, message, at) VALUES(?1, ?2, ?3, ?4, ?5)",
                        params![library_id, o.job.c.path.display().to_string(), e.0, e.1, now_ms()],
                    )?;
                }
                ctl.update(|p| {
                    p.files_done += 1;
                    p.bytes_done += o.job.size;
                    p.current = o.job.c.rel.clone();
                    match kind_new {
                        Change::New => p.new += 1,
                        Change::Changed => p.changed += 1,
                        Change::Same => p.unchanged += 1,
                    }
                    if matches!(o.res, Work::Unreadable(_) | Work::Full(_, Err(_))) {
                        p.errors += 1;
                    }
                });
            }
            t.commit()?;
            Ok(())
        };
        for o in rx.iter() {
            if !matches!(o.res, Work::Unreadable(_)) {
                hashed += o.job.size;
            }
            batch.push(o);
            if batch.len() >= 200 || last.elapsed() > Duration::from_millis(250) {
                if let Err(e) = flush(&mut c, &mut batch) {
                    write_err = Some(e);
                    ctl.cancel.store(true, Ordering::Relaxed);
                    break;
                }
                last = Instant::now();
            }
        }
        if write_err.is_none() {
            if let Err(e) = flush(&mut c, &mut batch) {
                write_err = Some(e);
            }
        }
        for _ in rx.iter() {}
    });
    if let Some(e) = write_err {
        finish(&c, "failed", &ctl.progress(), hashed)?;
        return Err(e);
    }
    {
        let t = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for (path, code, msg) in &issues {
            t.execute(
                "INSERT INTO issues(library_id, path, code, message, at) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![library_id, path, code, msg, now_ms()],
            )?;
        }
        t.commit()?;
    }
    ctl.update(|p| p.errors += issues.len() as u64);
    let state = if ctl.cancelled() {
        "cancelled"
    } else {
        let n = c.execute(
            "UPDATE assets SET status='missing' WHERE library_id=?1 AND seen_scan != ?2 AND status != 'missing'",
            params![library_id, scan_id],
        )?;
        ctl.update(|p| p.missing = n as u64);
        c.execute(
            "UPDATE libraries SET last_scan=?2 WHERE id=?1",
            params![library_id, now_ms()],
        )?;
        "done"
    };
    finish(&c, state, &ctl.progress(), hashed)?;
    Ok(Summary {
        scan_id,
        state: state.into(),
    })
}

enum Change {
    New,
    Changed,
    Same,
}

type IssueOut = Option<(&'static str, String)>;

fn write_outcome(
    t: &Connection,
    library_id: i64,
    scan_id: i64,
    run: i64,
    settings: &Settings,
    o: &Outcome,
) -> Result<(Change, IssueOut)> {
    let j = &o.job;
    let path = j.c.path.display().to_string();
    let name =
        j.c.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
    let ext =
        j.c.path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
    let existed = j.old_hash.is_some()
        || t.query_row("SELECT 1 FROM assets WHERE path=?1", [&path], |_| Ok(()))
            .is_ok();
    let auto_tex = j.c.kind == "image"
        && meta::texture_rule(
            &j.c.rel,
            &settings.texture_folders,
            &settings.texture_suffixes,
        );
    let now = now_ms();
    match &o.res {
        Work::Touch => {
            t.execute(
                "UPDATE assets SET size=?2, mtime=?3, status='ok', seen_scan=?4, indexed_at=?5, seen_run=?6 WHERE path=?1",
                params![path, j.size as i64, j.mtime, scan_id, now, run],
            )?;
            Ok((Change::Same, None))
        }
        Work::Unreadable(e) => {
            let id: i64 = t.query_row(
                "INSERT INTO assets(library_id, path, rel, name, ext, kind, format, size, mtime, hash, status, error, auto_texture, indexed_at, seen_scan, first_run, seen_run)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, 'unreadable', ?10, ?11, ?12, ?13, ?14, ?14)
                 ON CONFLICT(path) DO UPDATE SET size=excluded.size, mtime=excluded.mtime, status='unreadable', error=excluded.error, seen_scan=excluded.seen_scan, seen_run=excluded.seen_run, indexed_at=excluded.indexed_at
                 RETURNING id",
                params![library_id, path, j.c.rel, name, ext, j.c.kind, j.c.format, j.size as i64, j.mtime, e, auto_tex, now, scan_id, run],
                |r| r.get(0),
            )?;
            db::fts_update(t, id)?;
            Ok((
                if existed {
                    Change::Changed
                } else {
                    Change::New
                },
                Some(("unreadable", e.clone())),
            ))
        }
        Work::Full(hash, x) => {
            let (status, error, x) = match x {
                Ok(x) => ("ok", None, x.clone()),
                Err(e) => ("error", Some(e.clone()), Extracted::default()),
            };
            let meta_json = serde_json::Value::Object(x.meta.clone()).to_string();
            let mut fields = vec![j.c.format.to_string(), j.c.kind.to_string()];
            fields.extend(x.fields.iter().cloned());
            let id: i64 = t.query_row(
                "INSERT INTO assets(library_id, path, rel, name, ext, kind, format, size, mtime, hash, status, error,
                   width, height, duration_ms, sample_rate, channels, vertices, triangles, meta, fields, auto_texture, indexed_at, seen_scan, first_run, seen_run)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?25)
                 ON CONFLICT(path) DO UPDATE SET size=excluded.size, mtime=excluded.mtime, hash=excluded.hash, status=excluded.status,
                   error=excluded.error, width=excluded.width, height=excluded.height, duration_ms=excluded.duration_ms,
                   sample_rate=excluded.sample_rate, channels=excluded.channels, vertices=excluded.vertices, triangles=excluded.triangles,
                   meta=excluded.meta, fields=excluded.fields, auto_texture=excluded.auto_texture, indexed_at=excluded.indexed_at, seen_scan=excluded.seen_scan, seen_run=excluded.seen_run
                 RETURNING id",
                params![
                    library_id, path, j.c.rel, name, ext, j.c.kind, j.c.format, j.size as i64, j.mtime, hash, status, error,
                    x.width, x.height, x.duration_ms, x.sample_rate, x.channels,
                    x.vertices.map(|v| v as i64), x.triangles.map(|v| v as i64),
                    meta_json, fields.join(" "), auto_tex, now, scan_id, run
                ],
                |r| r.get(0),
            )?;
            db::fts_update(t, id)?;
            Ok((
                if existed {
                    Change::Changed
                } else {
                    Change::New
                },
                error.map(|e| ("parse_error", e)),
            ))
        }
    }
}
