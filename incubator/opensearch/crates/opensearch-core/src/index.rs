use crate::content::ContentReport;
use crate::error::{Error, Result};
use crate::walk::{Kind, PortableWalker, Visit, Walker};
pub use rusqlite::InterruptHandle;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SCHEMA_VERSION: i64 = 3;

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

const SCHEMA_V2: &str = "
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS names_fts USING fts5(lname, content='entries', content_rowid='id', tokenize='trigram');
CREATE VIRTUAL TABLE IF NOT EXISTS content_fts USING fts5(body, tokenize='unicode61 remove_diacritics 2');
CREATE TABLE IF NOT EXISTS content_state(id INTEGER PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, indexed INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS fts_paused(root INTEGER PRIMARY KEY);
CREATE TRIGGER IF NOT EXISTS entries_ai AFTER INSERT ON entries
  WHEN NOT EXISTS (SELECT 1 FROM fts_paused WHERE root = new.root) BEGIN
  INSERT INTO names_fts(rowid, lname) VALUES (new.id, new.lname);
END;
CREATE TRIGGER IF NOT EXISTS entries_ad AFTER DELETE ON entries BEGIN
  INSERT INTO names_fts(names_fts, rowid, lname) SELECT 'delete', old.id, old.lname
    WHERE NOT EXISTS (SELECT 1 FROM fts_paused WHERE root = old.root);
  DELETE FROM content_fts WHERE rowid = old.id;
  DELETE FROM content_state WHERE id = old.id;
END;
CREATE TRIGGER IF NOT EXISTS entries_au AFTER UPDATE OF lname ON entries
  WHEN NOT EXISTS (SELECT 1 FROM fts_paused WHERE root = old.root) BEGIN
  INSERT INTO names_fts(names_fts, rowid, lname) VALUES ('delete', old.id, old.lname);
  INSERT INTO names_fts(rowid, lname) VALUES (new.id, new.lname);
END;
";

const UPSERT: &str = "INSERT INTO entries(root, path, dir, name, lname, ext, kind, size, mtime)
  VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
  ON CONFLICT(path) DO UPDATE SET kind = excluded.kind, size = excluded.size, mtime = excluded.mtime";

const COMMIT_ROWS: u64 = 20_000;
const COMMIT_MS: u128 = 250;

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
    pub content: bool,
    pub content_max: i64,
    pub content_files: i64,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct Settings {
    pub watch: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { watch: true }
    }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentReport>,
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
    pub(crate) trigram: bool,
    pub(crate) trigram_cutoff: Option<u64>,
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

pub(crate) fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

pub(crate) fn same_or_inside(a: &str, b: &str) -> bool {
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

pub(crate) struct Fields {
    pub dir: String,
    pub name: String,
    pub lname: String,
    pub ext: String,
}

impl Fields {
    pub(crate) fn of(path: &Path, kind: Kind) -> Fields {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ext = if kind == Kind::File {
            ext_of(&name)
        } else {
            String::new()
        };
        Fields {
            dir: path.parent().map(path_str).unwrap_or_default(),
            lname: name.to_lowercase(),
            name,
            ext,
        }
    }
}

pub(crate) struct Batch<'a> {
    conn: &'a Connection,
    rows: u64,
    since: Instant,
    open: bool,
}

impl<'a> Batch<'a> {
    pub(crate) fn begin(conn: &'a Connection) -> Result<Batch<'a>> {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        Ok(Batch {
            conn,
            rows: 0,
            since: Instant::now(),
            open: true,
        })
    }

    pub(crate) fn wrote(&mut self, n: u64) -> Result<()> {
        self.rows += n;
        if self.rows >= COMMIT_ROWS || self.since.elapsed().as_millis() >= COMMIT_MS {
            self.conn.execute_batch("COMMIT; BEGIN IMMEDIATE")?;
            self.rows = 0;
            self.since = Instant::now();
        }
        Ok(())
    }

    pub(crate) fn commit(mut self) -> Result<()> {
        self.open = false;
        self.conn.execute_batch("COMMIT")?;
        Ok(())
    }

    pub(crate) fn rollback(mut self) {
        self.open = false;
        let _ = self.conn.execute_batch("ROLLBACK");
    }
}

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        if self.open {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
    }
}

fn resume_fts(conn: &Connection, root: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO names_fts(rowid, lname) SELECT id, lname FROM entries WHERE root = ?1",
        [root],
    )?;
    conn.execute("DELETE FROM fts_paused WHERE root = ?1", [root])?;
    Ok(())
}

fn busy(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

fn wal(conn: &Connection) -> Result<()> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let r = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .and_then(|m| {
                if m.eq_ignore_ascii_case("wal") {
                    Ok(m)
                } else {
                    conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
                }
            });
        match r {
            Ok(_) => return Ok(()),
            Err(e) if busy(&e) && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn migrate(conn: &Connection) -> Result<()> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v >= SCHEMA_VERSION {
        return Ok(());
    }
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let run = || -> Result<()> {
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v >= SCHEMA_VERSION {
            return Ok(());
        }
        if v == 2 {
            conn.execute("DELETE FROM content_state WHERE indexed = 0", [])?;
            conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            return Ok(());
        }
        conn.execute_batch(SCHEMA)?;
        let cols: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info('roots')")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if !cols.iter().any(|c| c == "content") {
            conn.execute_batch(
                "ALTER TABLE roots ADD COLUMN content INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE roots ADD COLUMN content_max INTEGER NOT NULL DEFAULT 1048576;",
            )?;
        }
        conn.execute_batch(SCHEMA_V2)?;
        conn.execute_batch("INSERT INTO names_fts(names_fts) VALUES ('rebuild')")?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(())
    };
    match run() {
        Ok(()) => {
            conn.execute_batch("COMMIT")?;
            Ok(())
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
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
        conn.busy_timeout(Duration::from_secs(5))?;
        wal(&conn)?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(&conn)?;
        crate::query::register(&conn)?;
        Ok(Index {
            conn,
            dir: dir.to_path_buf(),
            trigram: true,
            trigram_cutoff: Some(20),
        })
    }

    pub fn set_trigram(&mut self, on: bool) {
        self.trigram = on;
    }

    pub fn set_trigram_cutoff(&mut self, cutoff: Option<u64>) {
        self.trigram_cutoff = cutoff;
    }

    pub fn data_dir(&self) -> &Path {
        &self.dir
    }

    pub fn interrupt_handle(&self) -> rusqlite::InterruptHandle {
        self.conn.get_interrupt_handle()
    }

    pub fn roots(&self) -> Result<Vec<Root>> {
        let mut st = self.conn.prepare(
            "SELECT r.id, r.path, r.added, r.scanned, r.duration_ms, r.errors, r.complete,
               COALESCE(SUM(e.kind = 0), 0), COALESCE(SUM(e.kind = 1), 0), COALESCE(SUM(e.size), 0),
               r.content, r.content_max,
               (SELECT COUNT(*) FROM content_state s JOIN entries x ON x.id = s.id WHERE x.root = r.id AND s.indexed = 1)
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
                content: r.get(10)?,
                content_max: r.get(11)?,
                content_files: r.get(12)?,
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

    pub fn root(&self, id: i64) -> Result<Root> {
        self.roots()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| Error::NotFound(format!("root {id}")))
    }

    pub fn set_root_options(
        &self,
        id: i64,
        content: bool,
        content_max: Option<i64>,
    ) -> Result<Root> {
        let max = content_max
            .unwrap_or(crate::content::DEFAULT_MAX)
            .clamp(crate::content::MIN_MAX, crate::content::MAX_MAX);
        if self.conn.execute(
            "UPDATE roots SET content = ?2, content_max = ?3 WHERE id = ?1",
            params![id, content, max],
        )? == 0
        {
            return Err(Error::NotFound(format!("root {id}")));
        }
        if !content {
            self.clear_content(id)?;
        }
        self.root(id)
    }

    pub fn settings(&self) -> Result<Settings> {
        let watch: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = 'watch'", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(Settings {
            watch: watch.is_none_or(|v| v != "0"),
        })
    }

    pub fn set_settings(&self, s: &Settings) -> Result<Settings> {
        self.conn.execute(
            "INSERT INTO settings(key, value) VALUES ('watch', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [if s.watch { "1" } else { "0" }],
        )?;
        self.settings()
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
        let mut gone: Vec<i64> = Vec::new();
        {
            let mut st = tx.prepare("SELECT path, name, root, id FROM entries")?;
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
                    gone.push(r.get(3)?);
                }
            }
        }
        {
            let mut del = tx.prepare("DELETE FROM entries WHERE id = ?1")?;
            for id in &gone {
                del.execute([id])?;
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

    pub fn lock_scan_wait(&self, cancel: &AtomicBool) -> Result<Option<ScanLock>> {
        loop {
            match self.lock_scan() {
                Ok(l) => return Ok(Some(l)),
                Err(Error::Busy(_)) => {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(None);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(e),
            }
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
        self.scan_locked(walker, root, cancel, progress)
    }

    pub(crate) fn scan_locked(
        &mut self,
        walker: &dyn Walker,
        root: &Root,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(&ScanProgress),
    ) -> Result<ScanReport> {
        let started = Instant::now();
        let root_path = PathBuf::from(&root.path);
        if !root_path.is_dir() {
            return Err(Error::NotADirectory(root_path));
        }
        let ex = Excludes::new(&self.excludes()?);
        let mut rep = ScanReport {
            root: root.path.clone(),
            ..Default::default()
        };
        let conn = &self.conn;
        let stale: i64 = conn.query_row("SELECT COUNT(*) FROM fts_paused", [], |r| r.get(0))?;
        if stale > 0 {
            conn.execute_batch(
                "BEGIN IMMEDIATE; DELETE FROM fts_paused;
                 INSERT INTO names_fts(names_fts) VALUES ('rebuild'); COMMIT",
            )?;
        }
        let mut batch = Batch::begin(conn)?;
        let mut known: HashMap<String, (i64, i64, i64, i64)> = HashMap::new();
        {
            let mut st =
                conn.prepare("SELECT path, kind, size, mtime, id FROM entries WHERE root = ?1")?;
            let mut rows = st.query([root.id])?;
            while let Some(r) = rows.next()? {
                known.insert(r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?));
            }
        }
        let bulk = known.is_empty();
        if bulk {
            conn.execute(
                "INSERT OR IGNORE INTO fts_paused(root) VALUES (?1)",
                [root.id],
            )?;
        }
        let mut last = Instant::now();
        let mut fail: Option<Error> = None;
        {
            let mut upd =
                conn.prepare("UPDATE entries SET kind = ?2, size = ?3, mtime = ?4 WHERE id = ?1")?;
            let mut ins = conn.prepare(UPSERT)?;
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
                            Some(old) if (old.0, old.1, old.2) == row => Ok(0),
                            Some(old) => {
                                rep.updated += 1;
                                upd.execute(params![old.3, row.0, row.1, row.2])
                            }
                            None => {
                                rep.added += 1;
                                let f = Fields::of(&e.path, e.kind);
                                ins.execute(params![
                                    root.id, path, f.dir, f.name, f.lname, f.ext, row.0, row.1,
                                    row.2
                                ])
                            }
                        };
                        let res = match res {
                            Ok(n) => batch.wrote(n as u64),
                            Err(e) => Err(e.into()),
                        };
                        if let Err(err) = res {
                            fail = Some(err);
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
            batch.rollback();
            if bulk {
                let _ = conn.execute_batch("BEGIN IMMEDIATE");
                let _ = resume_fts(conn, root.id);
                let _ = conn.execute_batch("COMMIT");
            }
            return Err(e);
        }
        if !rep.cancelled {
            let mut del = conn.prepare("DELETE FROM entries WHERE id = ?1")?;
            for (_, _, _, id) in known.values() {
                let n = del.execute([id])? as u64;
                rep.removed += n;
                batch.wrote(n)?;
            }
        }
        if bulk {
            resume_fts(conn, root.id)?;
        }
        rep.duration_ms = started.elapsed().as_millis() as u64;
        conn.execute(
            "UPDATE roots SET scanned = ?2, duration_ms = ?3, errors = ?4, complete = ?5 WHERE id = ?1",
            params![root.id, now(), rep.duration_ms as i64, rep.errors as i64, !rep.cancelled],
        )?;
        batch.commit()?;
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

    pub fn size_breakdown(&self) -> Result<Vec<(String, u64)>> {
        let mut st = self.conn.prepare(
            "SELECT CASE
                WHEN name LIKE 'names_fts%' THEN 'name trigram index'
                WHEN name LIKE 'content_fts%' OR name = 'content_state' THEN 'content index'
                WHEN name = 'entries' OR name LIKE 'entries_%' OR name LIKE 'sqlite_autoindex_entries%' THEN 'entries and b-tree indexes'
                ELSE 'other' END AS part, SUM(pgsize)
             FROM dbstat GROUP BY part ORDER BY 2 DESC",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn sqlite_version(&self) -> Result<String> {
        Ok(self
            .conn
            .query_row("SELECT sqlite_version()", [], |r| r.get(0))?)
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
