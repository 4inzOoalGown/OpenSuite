use crate::extract::{self, Extracted, Format, Problem};
use crate::scan::{self, Found, Rules, Skipped};
use crate::store::{self, Folder};
use crate::text::{Lang, Lex};
use crate::{chunk, embed, now_ms, settings, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Control {
    pub pause: AtomicBool,
    pub cancel: AtomicBool,
}

impl Control {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct Progress {
    pub running: bool,
    pub auto: bool,
    pub state: String,
    pub run: Option<i64>,
    pub folder: Option<String>,
    pub total: u64,
    pub done: u64,
    pub added: u64,
    pub updated: u64,
    pub renamed: u64,
    pub removed: u64,
    pub unchanged: u64,
    pub failed: u64,
    pub excluded: u64,
    pub current: Option<String>,
    pub started: Option<i64>,
    pub finished: Option<i64>,
    pub error: Option<String>,
    pub folder_errors: Vec<FolderError>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FolderError {
    pub path: String,
    pub detail: String,
}

pub const LOCK: &str = "index.lock";
const BATCH_FILES: usize = 32;
const BATCH_TIME: Duration = Duration::from_millis(1500);

pub struct Lock(#[allow(dead_code)] File);

pub fn lock(data: &Path) -> Result<Lock> {
    std::fs::create_dir_all(data).map_err(|e| Error::io(data, &e))?;
    let p = data.join(LOCK);
    let f = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&p)
        .map_err(|e| Error::io(&p, &e))?;
    match f.try_lock() {
        Ok(()) => Ok(Lock(f)),
        Err(std::fs::TryLockError::WouldBlock) => Err(Error::new(
            "index_busy",
            "another OpenIndex process is indexing this index",
        )),
        Err(std::fs::TryLockError::Error(e)) => Err(Error::io(&p, &e)),
    }
}

struct Old {
    id: i64,
    size: i64,
    mtime: i64,
    hash: Option<String>,
    status: String,
    format: String,
    extractor: i64,
}

enum Done {
    Added,
    Updated,
    Unchanged,
    Failed,
}

pub struct Indexer<'a> {
    data: PathBuf,
    lex: Lex,
    control: &'a Control,
    report: &'a dyn Fn(&Progress),
    p: Progress,
    auto: bool,
}

fn file_name_words(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    match name.rsplit_once('.') {
        Some((stem, _)) => stem.to_string(),
        None => name.to_string(),
    }
}

fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn interrupted_runs(c: &Connection) -> Result<()> {
    c.execute(
        "UPDATE runs SET state='interrupted' WHERE finished IS NULL AND state='running'",
        [],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn upsert(
    tx: &Transaction,
    folder: i64,
    path: &Path,
    rel: &str,
    format: Option<Format>,
    size: u64,
    mtime: i64,
    hash: Option<&str>,
    status: &str,
    detail: Option<&str>,
    ex: Option<(&Extracted, Lang)>,
) -> Result<i64> {
    let (fmt, grp) = format.map_or(("folder", "other"), |f| (f.name(), f.group()));
    let (title, lang, pages, empty, chars) = match ex {
        Some((e, l)) => (
            e.title.clone(),
            Some(l.code()),
            e.pages as i64,
            e.empty_pages as i64,
            e.chars() as i64,
        ),
        None => (None, None, 0, 0, 0),
    };
    Ok(tx.query_row(
        "INSERT INTO docs(folder_id, path, rel, format, grp, size, mtime, hash, status, detail, title, lang, pages, empty_pages, chars, indexed_at, extractor)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
         ON CONFLICT(path) DO UPDATE SET folder_id=excluded.folder_id, rel=excluded.rel, format=excluded.format, grp=excluded.grp,
           size=excluded.size, mtime=excluded.mtime, hash=excluded.hash, status=excluded.status, detail=excluded.detail,
           title=excluded.title, lang=excluded.lang, pages=excluded.pages, empty_pages=excluded.empty_pages,
           chars=excluded.chars, indexed_at=excluded.indexed_at, extractor=excluded.extractor
         RETURNING id",
        params![
            folder,
            path.to_string_lossy(),
            rel,
            fmt,
            grp,
            size as i64,
            mtime,
            hash,
            status,
            detail,
            title,
            lang,
            pages,
            empty,
            chars,
            now_ms(),
            format.map_or(1, Format::version)
        ],
        |r| r.get(0),
    )?)
}

pub fn write_chunks(tx: &Transaction, lex: &Lex, doc: i64, rel: &str) -> Result<usize> {
    let (title, lang): (Option<String>, Option<String>) =
        tx.query_row("SELECT title, lang FROM docs WHERE id=?1", [doc], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    let lang = Lang::parse(lang.as_deref().unwrap_or("en"));
    let name_terms = lex.terms(
        lang,
        &format!("{} {}", title.unwrap_or_default(), file_name_words(rel)),
    );
    let mut segs: Vec<extract::Segment> = Vec::new();
    {
        let mut st =
            tx.prepare_cached("SELECT n, text FROM segments WHERE doc_id=?1 ORDER BY n")?;
        let rows = st.query_map([doc], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (n, text) = row?;
            segs.push(extract::Segment {
                kind: extract::SegKind::Page,
                n,
                label: String::new(),
                text,
                unit: None,
                base: 1,
            });
        }
    }
    let chunks = chunk::split(&segs, chunk::SIZE, chunk::OVERLAP);
    let mut ins = tx.prepare_cached(
        "INSERT INTO chunks(doc_id, seg, start, end, vec, vnorm) VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING id",
    )?;
    let mut fts =
        tx.prepare_cached("INSERT INTO chunks_fts(rowid, terms, name) VALUES (?1, ?2, ?3)")?;
    let by_n: HashMap<u32, &str> = segs.iter().map(|s| (s.n, s.text.as_str())).collect();
    for ch in &chunks {
        let text = &by_n[&ch.seg][ch.start..ch.end];
        let (v, norm) = embed::doc_vector(lex, text);
        let id: i64 = ins.query_row(
            params![doc, ch.seg, ch.start as i64, ch.end as i64, v, norm as f64],
            |r| r.get(0),
        )?;
        fts.execute(params![id, lex.terms(lang, text), name_terms])?;
    }
    Ok(chunks.len())
}

fn rewrite_name_terms(tx: &Transaction, lex: &Lex, doc: i64, rel: &str) -> Result<()> {
    tx.execute(
        "DELETE FROM chunks_fts WHERE rowid IN (SELECT id FROM chunks WHERE doc_id=?1)",
        [doc],
    )?;
    tx.execute("DELETE FROM chunks WHERE doc_id=?1", [doc])?;
    write_chunks(tx, lex, doc, rel)?;
    Ok(())
}

impl<'a> Indexer<'a> {
    pub fn new(data: &Path, control: &'a Control, report: &'a dyn Fn(&Progress)) -> Indexer<'a> {
        Indexer {
            data: data.to_path_buf(),
            lex: Lex::new(),
            control,
            report,
            p: Progress::default(),
            auto: false,
        }
    }

    pub fn automatic(mut self, auto: bool) -> Indexer<'a> {
        self.auto = auto;
        self
    }

    fn emit(&self) {
        (self.report)(&self.p);
    }

    fn save_run(&self, c: &Connection) -> Result<()> {
        if let Some(id) = self.p.run {
            c.execute(
                "UPDATE runs SET state=?2, total=?3, done=?4, added=?5, updated=?6, renamed=?7, removed=?8, unchanged=?9, failed=?10, current=?11, finished=?12, error=?13 WHERE id=?1",
                params![
                    id,
                    if self.p.running { "running" } else { self.p.state.as_str() },
                    self.p.total as i64,
                    self.p.done as i64,
                    self.p.added as i64,
                    self.p.updated as i64,
                    self.p.renamed as i64,
                    self.p.removed as i64,
                    self.p.unchanged as i64,
                    self.p.failed as i64,
                    self.p.current,
                    self.p.finished,
                    self.p.error
                ],
            )?;
        }
        Ok(())
    }

    pub fn run(mut self, only: Option<i64>) -> Result<Progress> {
        let _lock = lock(&self.data)?;
        let mut c = store::open(&self.data)?;
        c.execute_batch("PRAGMA secure_delete=ON;")?;
        interrupted_runs(&c)?;
        let s = settings::load(&self.data)?;
        let folders: Vec<Folder> = store::folders(&c)?
            .into_iter()
            .filter(|f| only.is_none_or(|o| o == f.id))
            .collect();
        if let Some(o) = only {
            if folders.is_empty() {
                return Err(Error::not_found("folder", o));
            }
        }
        let started = now_ms();
        let run: i64 = c.query_row(
            "INSERT INTO runs(started, state) VALUES (?1, 'running') RETURNING id",
            [started],
            |r| r.get(0),
        )?;
        c.execute("DELETE FROM runs WHERE id <= ?1 - 1000", [run])?;
        self.p = Progress {
            running: true,
            auto: self.auto,
            state: "scanning".into(),
            run: Some(run),
            started: Some(started),
            ..Progress::default()
        };
        self.emit();
        let res = (|| -> Result<()> {
            for f in &folders {
                if self.control.cancelled() {
                    break;
                }
                self.folder(&mut c, f, &s.exclude)?;
            }
            Ok(())
        })();
        self.p.running = false;
        self.p.current = None;
        self.p.finished = Some(now_ms());
        self.p.state = match &res {
            Err(e) => {
                self.p.error = Some(e.message.clone());
                "failed".into()
            }
            Ok(()) if self.control.cancelled() => "cancelled".into(),
            Ok(()) => "finished".into(),
        };
        self.save_run(&c)?;
        store::bump(&c)?;
        self.emit();
        res.map(|_| self.p)
    }

    fn wait_if_paused(&mut self, c: &Connection) -> Result<()> {
        if !self.control.pause.load(Ordering::SeqCst) {
            return Ok(());
        }
        let prev = std::mem::replace(&mut self.p.state, "paused".into());
        self.save_run(c)?;
        self.emit();
        while self.control.pause.load(Ordering::SeqCst) && !self.control.cancelled() {
            std::thread::sleep(Duration::from_millis(100));
        }
        self.p.state = prev;
        self.emit();
        Ok(())
    }

    fn folder(&mut self, c: &mut Connection, f: &Folder, global: &[String]) -> Result<()> {
        let root = PathBuf::from(&f.path);
        self.p.folder = Some(f.path.clone());
        self.p.state = "scanning".into();
        self.emit();
        match std::fs::read_dir(&root) {
            Ok(mut d) => {
                if self.auto && d.next().is_none() && store::counts(c, Some(f.id))?.docs > 0 {
                    self.p.folder_errors.push(FolderError {
                        path: f.path.clone(),
                        detail: "the folder is empty; the index was kept".into(),
                    });
                    self.emit();
                    return Ok(());
                }
            }
            Err(e) => {
                self.p.folder_errors.push(FolderError {
                    path: f.path.clone(),
                    detail: e.to_string(),
                });
                self.emit();
                return Ok(());
            }
        }
        let mut exclude = f.exclude.clone();
        exclude.extend(global.iter().cloned());
        let rules = Rules::new(&f.include, &exclude, f.max_mb, f.hidden)?;
        let ctl = self.control;
        let scan = scan::scan(&root, &rules, &|| ctl.cancelled());
        if scan.cancelled {
            return Ok(());
        }
        self.p.excluded += scan.excluded as u64;
        let mut old: HashMap<String, Old> = HashMap::new();
        {
            let mut st = c.prepare(
                "SELECT id, path, size, mtime, hash, status, format, extractor FROM docs WHERE folder_id=?1",
            )?;
            let rows = st.query_map([f.id], |r| {
                Ok((
                    r.get::<_, String>(1)?,
                    Old {
                        id: r.get(0)?,
                        size: r.get(2)?,
                        mtime: r.get(3)?,
                        hash: r.get(4)?,
                        status: r.get(5)?,
                        format: r.get(6)?,
                        extractor: r.get(7)?,
                    },
                ))
            })?;
            for row in rows {
                let (p, o) = row?;
                old.insert(p, o);
            }
        }
        let seen: HashSet<String> = scan
            .found
            .iter()
            .map(|x| x.path.to_string_lossy().into_owned())
            .chain(
                scan.skipped
                    .iter()
                    .map(|x| x.path.to_string_lossy().into_owned()),
            )
            .collect();
        let mut missing: Vec<(String, Old)> = Vec::new();
        let all: Vec<(String, Old)> = old.drain().collect();
        for (p, o) in all {
            if !seen.contains(&p) {
                missing.push((p, o));
            } else {
                old.insert(p, o);
            }
        }
        let mut work: Vec<(Found, Option<i64>)> = Vec::new();
        let mut fresh: Vec<Found> = Vec::new();
        for x in scan.found {
            let key = x.path.to_string_lossy().into_owned();
            match old.get(&key) {
                Some(o)
                    if o.extractor >= x.format.version()
                        && o.size == x.size as i64
                        && o.mtime == x.mtime
                        && o.status != "unreadable"
                        && o.status != "too_large" =>
                {
                    self.p.unchanged += 1
                }
                Some(o) => work.push((x, Some(o.id))),
                None => fresh.push(x),
            }
        }
        self.p.state = "indexing".into();
        self.p.total += (work.len() + fresh.len()) as u64;
        self.emit();
        let mut by_size: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, (_, o)) in missing.iter().enumerate() {
            if o.status == "ok" && o.hash.is_some() {
                by_size.entry(o.size).or_default().push(i);
            }
        }
        let mut renamed: HashSet<usize> = HashSet::new();
        let tx = c.transaction()?;
        for x in fresh {
            let cands = by_size.get(&(x.size as i64));
            let mut moved = false;
            if let Some(cands) = cands {
                if let Ok(bytes) = std::fs::read(&x.path) {
                    let h = hash(&bytes);
                    if let Some(&i) = cands.iter().find(|&&i| {
                        let o = &missing[i].1;
                        !renamed.contains(&i)
                            && o.hash.as_deref() == Some(&h)
                            && o.format == x.format.name()
                            && o.extractor >= x.format.version()
                    }) {
                        let id = missing[i].1.id;
                        tx.execute(
                            "UPDATE docs SET path=?2, rel=?3, mtime=?4, indexed_at=?5 WHERE id=?1",
                            params![id, x.path.to_string_lossy(), x.rel, x.mtime, now_ms()],
                        )?;
                        rewrite_name_terms(&tx, &self.lex, id, &x.rel)?;
                        renamed.insert(i);
                        self.p.renamed += 1;
                        self.p.done += 1;
                        moved = true;
                    }
                }
            }
            if !moved {
                work.push((x, None));
            }
        }
        for (i, (_, o)) in missing.iter().enumerate() {
            if !renamed.contains(&i) {
                store::delete_doc(&tx, o.id)?;
                self.p.removed += 1;
            }
        }
        for s in &scan.skipped {
            self.problem(&tx, f.id, s)?;
        }
        tx.commit()?;
        store::bump(c)?;
        self.save_run(c)?;
        self.emit();

        let mut i = 0;
        while i < work.len() {
            self.wait_if_paused(c)?;
            if self.control.cancelled() {
                return Ok(());
            }
            let t0 = Instant::now();
            let tx = c.transaction()?;
            let mut n = 0;
            while i < work.len() && n < BATCH_FILES && t0.elapsed() < BATCH_TIME {
                if self.control.cancelled() || self.control.pause.load(Ordering::SeqCst) {
                    break;
                }
                let (x, prev) = &work[i];
                self.p.current = Some(x.rel.clone());
                self.emit();
                match self.file(&tx, f.id, x, *prev)? {
                    Done::Added => self.p.added += 1,
                    Done::Updated => self.p.updated += 1,
                    Done::Unchanged => self.p.unchanged += 1,
                    Done::Failed => self.p.failed += 1,
                }
                self.p.done += 1;
                i += 1;
                n += 1;
            }
            tx.commit()?;
            store::bump(c)?;
            self.save_run(c)?;
            self.emit();
        }
        if !self.control.cancelled() {
            c.execute(
                "UPDATE folders SET indexed_at=?2 WHERE id=?1",
                params![f.id, now_ms()],
            )?;
        }
        Ok(())
    }

    fn problem(&self, tx: &Transaction, folder: i64, s: &Skipped) -> Result<()> {
        if let Some(id) = tx
            .query_row(
                "SELECT id FROM docs WHERE path=?1",
                [s.path.to_string_lossy()],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
        {
            store::delete_doc_content(tx, id)?;
        }
        upsert(
            tx,
            folder,
            &s.path,
            &s.rel,
            s.format,
            s.size,
            s.mtime,
            None,
            s.status,
            Some(&s.detail),
            None,
        )?;
        Ok(())
    }

    fn file(&self, tx: &Transaction, folder: i64, x: &Found, prev: Option<i64>) -> Result<Done> {
        let bytes = match std::fs::read(&x.path) {
            Ok(b) => b,
            Err(e) => {
                if let Some(id) = prev {
                    store::delete_doc_content(tx, id)?;
                }
                upsert(
                    tx,
                    folder,
                    &x.path,
                    &x.rel,
                    Some(x.format),
                    x.size,
                    x.mtime,
                    None,
                    "unreadable",
                    Some(&e.to_string()),
                    None,
                )?;
                return Ok(Done::Failed);
            }
        };
        let h = hash(&bytes);
        if let Some(id) = prev {
            let same: Option<(Option<String>, String, i64)> = tx
                .query_row(
                    "SELECT hash, status, extractor FROM docs WHERE id=?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            if let Some((Some(oh), st, ver)) = same {
                if oh == h && st == "ok" && ver >= x.format.version() {
                    tx.execute(
                        "UPDATE docs SET size=?2, mtime=?3 WHERE id=?1",
                        params![id, x.size as i64, x.mtime],
                    )?;
                    return Ok(Done::Unchanged);
                }
            }
            store::delete_doc_content(tx, id)?;
        }
        let name = x.rel.rsplit('/').next().unwrap_or(&x.rel);
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            extract::extract(x.format, name, &bytes)
        }))
        .unwrap_or_else(|_| Err(Problem::new("error", "the extractor failed on this file")));
        match out {
            Ok(ex) => {
                let sample: String = ex
                    .segments
                    .iter()
                    .flat_map(|s| s.text.chars())
                    .take(20000)
                    .collect();
                let lang = self.lex.detect(&sample);
                let empty = (ex.empty_pages > 0)
                    .then(|| format!("{} of {} pages without text", ex.empty_pages, ex.pages));
                let detail: Vec<String> = empty.into_iter().chain(ex.note.clone()).collect();
                let id = upsert(
                    tx,
                    folder,
                    &x.path,
                    &x.rel,
                    Some(x.format),
                    x.size,
                    x.mtime,
                    Some(&h),
                    "ok",
                    (!detail.is_empty()).then(|| detail.join("; ")).as_deref(),
                    Some((&ex, lang)),
                )?;
                {
                    let mut st = tx.prepare_cached(
                        "INSERT INTO segments(doc_id, n, kind, label, unit, base, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    )?;
                    for s in &ex.segments {
                        st.execute(params![
                            id,
                            s.n,
                            serde_json::to_value(s.kind)
                                .ok()
                                .and_then(|v| v.as_str().map(String::from)),
                            s.label,
                            s.unit
                                .and_then(|u| serde_json::to_value(u).ok())
                                .and_then(|v| v.as_str().map(String::from)),
                            s.base,
                            s.text
                        ])?;
                    }
                }
                write_chunks(tx, &self.lex, id, &x.rel)?;
                Ok(if prev.is_some() {
                    Done::Updated
                } else {
                    Done::Added
                })
            }
            Err(pr) => {
                upsert(
                    tx,
                    folder,
                    &x.path,
                    &x.rel,
                    Some(x.format),
                    x.size,
                    x.mtime,
                    Some(&h),
                    pr.status,
                    Some(&pr.detail),
                    None,
                )?;
                Ok(Done::Failed)
            }
        }
    }
}

pub fn compact(data: &Path) -> Result<()> {
    let _lock = lock(data)?;
    let c = store::open(data)?;
    c.execute_batch(
        "PRAGMA secure_delete=ON;
         INSERT INTO chunks_fts(chunks_fts) VALUES('optimize');
         VACUUM;
         PRAGMA wal_checkpoint(TRUNCATE);",
    )?;
    Ok(())
}

pub fn remove_folder(data: &Path, id: i64) -> Result<i64> {
    let _lock = lock(data)?;
    let mut c = store::open(data)?;
    c.execute_batch("PRAGMA secure_delete=ON;")?;
    store::folder(&c, id)?;
    let tx = c.transaction()?;
    tx.execute(
        "DELETE FROM chunks_fts WHERE rowid IN (SELECT chunks.id FROM chunks JOIN docs ON docs.id=chunks.doc_id WHERE docs.folder_id=?1)",
        [id],
    )?;
    let n = tx.execute("DELETE FROM docs WHERE folder_id=?1", [id])? as i64;
    tx.execute("DELETE FROM folders WHERE id=?1", [id])?;
    tx.commit()?;
    store::bump(&c)?;
    c.execute_batch(
        "INSERT INTO chunks_fts(chunks_fts) VALUES('optimize');
         PRAGMA wal_checkpoint(TRUNCATE);",
    )?;
    Ok(n)
}
