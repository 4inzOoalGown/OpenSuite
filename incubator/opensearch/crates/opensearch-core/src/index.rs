use crate::error::{Error, Result};
use crate::walk::{Kind, PortableWalker, Visit, Walker};
pub use rusqlite::InterruptHandle;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS roots(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, added INTEGER NOT NULL,
  scanned INTEGER, duration_ms INTEGER, errors INTEGER NOT NULL DEFAULT 0, complete INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS excludes(pattern TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS entries(id INTEGER PRIMARY KEY, root INTEGER NOT NULL, path TEXT NOT NULL UNIQUE,
  dir TEXT NOT NULL, name TEXT NOT NULL, lname TEXT NOT NULL, ext TEXT NOT NULL, kind INTEGER NOT NULL,
  size INTEGER NOT NULL, mtime INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS entries_root ON entries(root);
CREATE INDEX IF NOT EXISTS entries_lname ON entries(lname);
CREATE INDEX IF NOT EXISTS entries_ext ON entries(ext);
CREATE INDEX IF NOT EXISTS entries_size ON entries(size);
CREATE INDEX IF NOT EXISTS entries_mtime ON entries(mtime);
CREATE TABLE IF NOT EXISTS saved(name TEXT PRIMARY KEY, query TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS recent(text TEXT PRIMARY KEY, at INTEGER NOT NULL);
";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Root {
    pub id: i64,
    pub path: String,
    pub added: i64,
    pub scanned: Option<i64>,
    pub duration_ms: Option<i64>,
    pub errors: i64,
    pub complete: bool,
    pub files: i64,
    pub dirs: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ScanReport {
    pub root: String,
    pub seen: u64,
    pub added: u64,
    pub updated: u64,
    pub removed: u64,
    pub errors: u64,
    pub error_samples: Vec<String>,
    pub cancelled: bool,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanProgress {
    pub root: String,
    pub seen: u64,
    pub errors: u64,
    pub current: String,
}

pub struct Index {
    pub(crate) conn: Connection,
    dir: PathBuf,
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

fn same_or_inside(a: &str, b: &str) -> bool {
    let (a, b) = if cfg!(windows) {
        (a.to_lowercase(), b.to_lowercase())
    } else {
        (a.to_string(), b.to_string())
    };
    a == b
        || a.starts_with(&format!(
            "{}{}",
            b.trim_end_matches(['/', '\\']),
            std::path::MAIN_SEPARATOR
        ))
}

pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[derive(Debug, Clone)]
pub struct Excludes {
    names: Vec<String>,
    paths: Vec<String>,
}

impl Excludes {
    pub fn new(patterns: &[String]) -> Excludes {
        let (paths, names): (Vec<String>, Vec<String>) = patterns
            .iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .partition(|p| p.contains('/') || p.contains('\\'));
        Excludes {
            names: names
                .into_iter()
                .map(|n: String| n.to_lowercase())
                .collect(),
            paths,
        }
    }
    pub fn matches(&self, path: &str, name: &str) -> bool {
        let lname = name.to_lowercase();
        self.names.iter().any(|n| glob_match(n, &lname))
            || self.paths.iter().any(|p| same_or_inside(path, p))
    }
}

pub struct ScanLock(#[allow(dead_code)] File);

impl Index {
    pub fn open(dir: &Path) -> Result<Index> {
        std::fs::create_dir_all(dir)?;
        let conn = Connection::open(dir.join("index.db"))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        crate::query::register(&conn)?;
        Ok(Index {
            conn,
            dir: dir.to_path_buf(),
        })
    }

    pub fn interrupt_handle(&self) -> rusqlite::InterruptHandle {
        self.conn.get_interrupt_handle()
    }

    pub fn roots(&self) -> Result<Vec<Root>> {
        let mut st = self.conn.prepare(
            "SELECT r.id, r.path, r.added, r.scanned, r.duration_ms, r.errors, r.complete,
               COALESCE(SUM(e.kind = 0), 0), COALESCE(SUM(e.kind = 1), 0), COALESCE(SUM(e.size), 0)
             FROM roots r LEFT JOIN entries e ON e.root = r.id GROUP BY r.id ORDER BY r.path",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Root {
                id: r.get(0)?,
                path: r.get(1)?,
                added: r.get(2)?,
                scanned: r.get(3)?,
                duration_ms: r.get(4)?,
                errors: r.get(5)?,
                complete: r.get(6)?,
                files: r.get(7)?,
                dirs: r.get(8)?,
                bytes: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_root(&self, path: &Path) -> Result<Root> {
        let path = std::path::absolute(path)?;
        if !path.is_dir() {
            return Err(Error::NotADirectory(path));
        }
        let p = path_str(&path);
        for r in self.roots()? {
            if same_or_inside(&p, &r.path) || same_or_inside(&r.path, &p) {
                return Err(Error::Invalid(format!(
                    "{p} overlaps the indexed folder {}",
                    r.path
                )));
            }
        }
        self.conn.execute(
            "INSERT INTO roots(path, added) VALUES (?1, ?2)",
            params![p, now()],
        )?;
        let id = self.conn.last_insert_rowid();
        self.roots()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| Error::NotFound(p))
    }

    pub fn root_by_path(&self, path: &str) -> Result<Root> {
        let abs = std::path::absolute(path)
            .map(|p| path_str(&p))
            .unwrap_or(path.into());
        self.roots()?
            .into_iter()
            .find(|r| r.path == path || r.path == abs)
            .ok_or_else(|| Error::NotFound(format!("indexed folder {path}")))
    }

    pub fn remove_root(&mut self, id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM entries WHERE root = ?1", [id])?;
        if tx.execute("DELETE FROM roots WHERE id = ?1", [id])? == 0 {
            return Err(Error::NotFound(format!("root {id}")));
        }
        tx.commit()?;
        Ok(())
    }

    pub fn excludes(&self) -> Result<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT pattern FROM excludes ORDER BY pattern")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_exclude(&mut self, pattern: &str) -> Result<u64> {
        let pattern = pattern.trim();
        if pattern.is_empty() {
            return Err(Error::Invalid("empty exclusion".into()));
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO excludes(pattern) VALUES (?1)",
            [pattern],
        )?;
        self.purge_excluded()
    }

    pub fn remove_exclude(&self, pattern: &str) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM excludes WHERE pattern = ?1", [pattern])?
            == 0
        {
            return Err(Error::NotFound(format!("exclusion {pattern}")));
        }
        Ok(())
    }

    fn purge_excluded(&mut self) -> Result<u64> {
        let ex = Excludes::new(&self.excludes()?);
        let roots = self.roots()?;
        let tx = self.conn.transaction()?;
        let mut gone: Vec<String> = Vec::new();
        {
            let mut st = tx.prepare("SELECT path, name, root FROM entries")?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                let path: String = r.get(0)?;
                let name: String = r.get(1)?;
                let root: i64 = r.get(2)?;
                let rel_hit = roots.iter().find(|x| x.id == root).is_some_and(|x| {
                    Path::new(&path)
                        .strip_prefix(&x.path)
                        .map(|rel| {
                            rel.ancestors()
                                .filter_map(|a| a.file_name())
                                .any(|n| ex.matches("", &n.to_string_lossy()))
                        })
                        .unwrap_or(false)
                });
                if rel_hit || ex.matches(&path, &name) {
                    gone.push(path);
                }
            }
        }
        {
            let mut del = tx.prepare("DELETE FROM entries WHERE path = ?1")?;
            for p in &gone {
                del.execute([p])?;
            }
        }
        tx.commit()?;
        Ok(gone.len() as u64)
    }

    pub fn lock_scan(&self) -> Result<ScanLock> {
        let f = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join("scan.lock"))?;
        match f.try_lock() {
            Ok(()) => Ok(ScanLock(f)),
            Err(std::fs::TryLockError::WouldBlock) => {
                Err(Error::Busy("another indexing run is active".into()))
            }
            Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }

    pub fn scan(
        &mut self,
        root: &Root,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&ScanProgress),
    ) -> Result<ScanReport> {
        self.scan_with(&PortableWalker, root, cancel, progress)
    }

    pub fn scan_with(
        &mut self,
        walker: &dyn Walker,
        root: &Root,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&ScanProgress),
    ) -> Result<ScanReport> {
        let _lock = self.lock_scan()?;
        let started = Instant::now();
        let root_path = PathBuf::from(&root.path);
        if !root_path.is_dir() {
            return Err(Error::NotADirectory(root_path));
        }
        let ex = Excludes::new(&self.excludes()?);
        let mut known: HashMap<String, (i64, i64, i64)> = HashMap::new();
        {
            let mut st = self
                .conn
                .prepare("SELECT path, kind, size, mtime FROM entries WHERE root = ?1")?;
            let mut rows = st.query([root.id])?;
            while let Some(r) = rows.next()? {
                known.insert(r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?));
            }
        }
        let mut rep = ScanReport {
            root: root.path.clone(),
            ..Default::default()
        };
        let tx = self.conn.transaction()?;
        let mut last = Instant::now();
        let mut fail: Option<Error> = None;
        {
            let skip = |p: &Path, name: &str| ex.matches(&path_str(p), name);
            let mut visit = |v: Visit| -> bool {
                if cancel.load(Ordering::Relaxed) {
                    rep.cancelled = true;
                    return false;
                }
                match v {
                    Visit::Error(p, e) => {
                        rep.errors += 1;
                        if rep.error_samples.len() < 20 {
                            rep.error_samples.push(format!("{}: {e}", p.display()));
                        }
                    }
                    Visit::Entry(e) => {
                        rep.seen += 1;
                        let path = path_str(&e.path);
                        let row = (e.kind.code(), e.size as i64, e.mtime);
                        let res = match known.remove(&path) {
                            Some(old) if old == row => Ok(0),
                            Some(_) => {
                                rep.updated += 1;
                                tx.execute(
                                    "UPDATE entries SET kind = ?2, size = ?3, mtime = ?4 WHERE path = ?1",
                                    params![path, row.0, row.1, row.2],
                                )
                            }
                            None => {
                                rep.added += 1;
                                let name = e
                                    .path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                let dir = e.path.parent().map(path_str).unwrap_or_default();
                                let ext = if e.kind == Kind::File {
                                    ext_of(&name)
                                } else {
                                    String::new()
                                };
                                tx.execute(
                                    "INSERT INTO entries(root, path, dir, name, lname, ext, kind, size, mtime)
                                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                                    params![root.id, path, dir, name, name.to_lowercase(), ext, row.0, row.1, row.2],
                                )
                            }
                        };
                        if let Err(err) = res {
                            fail = Some(err.into());
                            return false;
                        }
                        if last.elapsed().as_millis() >= 200 {
                            last = Instant::now();
                            progress(&ScanProgress {
                                root: root.path.clone(),
                                seen: rep.seen,
                                errors: rep.errors,
                                current: e.path.parent().map(path_str).unwrap_or_default(),
                            });
                        }
                    }
                }
                true
            };
            walker.walk(&root_path, &skip, &mut visit);
        }
        if let Some(e) = fail {
            return Err(e);
        }
        if !rep.cancelled {
            let mut del = tx.prepare("DELETE FROM entries WHERE path = ?1")?;
            for p in known.keys() {
                del.execute([p])?;
                rep.removed += 1;
            }
        }
        rep.duration_ms = started.elapsed().as_millis() as u64;
        tx.execute(
            "UPDATE roots SET scanned = ?2, duration_ms = ?3, errors = ?4, complete = ?5 WHERE id = ?1",
            params![root.id, now(), rep.duration_ms as i64, rep.errors as i64, !rep.cancelled],
        )?;
        tx.commit()?;
        Ok(rep)
    }

    pub fn stats(&self) -> Result<Stats> {
        let (files, dirs, bytes): (i64, i64, i64) = self.conn.query_row(
            "SELECT COALESCE(SUM(kind = 0), 0), COALESCE(SUM(kind = 1), 0), COALESCE(SUM(size), 0) FROM entries",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let db = ["index.db", "index.db-wal"]
            .iter()
            .filter_map(|f| std::fs::metadata(self.dir.join(f)).ok())
            .map(|m| m.len())
            .sum();
        Ok(Stats {
            files,
            dirs,
            bytes,
            index_bytes: db,
        })
    }

    pub fn conn_checkpoint(&self) -> Result<()> {
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    pub fn contains(&self, path: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM entries WHERE path = ?1", [path], |_| Ok(()))
            .optional()?
            .is_some())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Stats {
    pub files: i64,
    pub dirs: i64,
    pub bytes: i64,
    pub index_bytes: u64,
}
