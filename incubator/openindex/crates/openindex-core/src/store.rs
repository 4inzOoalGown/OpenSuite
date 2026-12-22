use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const FILE: &str = "index.sqlite";
pub const SCHEMA: i64 = 2;

const DDL: &str = "
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS folders(
  id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, include TEXT NOT NULL, exclude TEXT NOT NULL,
  max_mb INTEGER NOT NULL, hidden INTEGER NOT NULL, added_at INTEGER NOT NULL, indexed_at INTEGER,
  watch INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS docs(
  id INTEGER PRIMARY KEY, folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  path TEXT NOT NULL UNIQUE, rel TEXT NOT NULL, format TEXT NOT NULL, grp TEXT NOT NULL,
  size INTEGER NOT NULL, mtime INTEGER NOT NULL, hash TEXT, status TEXT NOT NULL, detail TEXT,
  title TEXT, lang TEXT, pages INTEGER NOT NULL DEFAULT 0, empty_pages INTEGER NOT NULL DEFAULT 0,
  chars INTEGER NOT NULL DEFAULT 0, indexed_at INTEGER NOT NULL, extractor INTEGER NOT NULL DEFAULT 1);
CREATE INDEX IF NOT EXISTS docs_folder ON docs(folder_id);
CREATE INDEX IF NOT EXISTS docs_hash ON docs(hash);
CREATE TABLE IF NOT EXISTS segments(
  doc_id INTEGER NOT NULL REFERENCES docs(id) ON DELETE CASCADE, n INTEGER NOT NULL,
  kind TEXT NOT NULL, label TEXT NOT NULL, unit TEXT, base INTEGER NOT NULL, text TEXT NOT NULL,
  PRIMARY KEY(doc_id, n)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS chunks(
  id INTEGER PRIMARY KEY, doc_id INTEGER NOT NULL REFERENCES docs(id) ON DELETE CASCADE,
  seg INTEGER NOT NULL, start INTEGER NOT NULL, end INTEGER NOT NULL, vec BLOB NOT NULL, vnorm REAL NOT NULL);
CREATE INDEX IF NOT EXISTS chunks_doc ON chunks(doc_id);
CREATE VIRTUAL TABLE IF NOT EXISTS chunks_fts USING fts5(
  terms, name, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2');
CREATE VIRTUAL TABLE IF NOT EXISTS chunks_vocab USING fts5vocab(chunks_fts, 'row');
CREATE TABLE IF NOT EXISTS runs(
  id INTEGER PRIMARY KEY, started INTEGER NOT NULL, finished INTEGER, state TEXT NOT NULL,
  total INTEGER NOT NULL DEFAULT 0, done INTEGER NOT NULL DEFAULT 0, added INTEGER NOT NULL DEFAULT 0,
  updated INTEGER NOT NULL DEFAULT 0, renamed INTEGER NOT NULL DEFAULT 0, removed INTEGER NOT NULL DEFAULT 0,
  unchanged INTEGER NOT NULL DEFAULT 0, failed INTEGER NOT NULL DEFAULT 0, current TEXT, error TEXT);
";

pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

static SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn locked(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if matches!(f.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked))
}

pub fn open(data: &Path) -> Result<Connection> {
    let _setup = SETUP.lock().unwrap_or_else(|e| e.into_inner());
    let mut tries = 0;
    loop {
        match open_once(data) {
            Err(OpenError::Sql(e)) if locked(&e) && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(OpenError::Sql(e)) => return Err(e.into()),
            Err(OpenError::Other(e)) => return Err(e),
            Ok(c) => return Ok(c),
        }
    }
}

enum OpenError {
    Sql(rusqlite::Error),
    Other(Error),
}

impl From<rusqlite::Error> for OpenError {
    fn from(e: rusqlite::Error) -> Self {
        OpenError::Sql(e)
    }
}

const ADDED: &[(&str, &str)] = &[
    ("folders", "watch INTEGER NOT NULL DEFAULT 0"),
    ("docs", "extractor INTEGER NOT NULL DEFAULT 1"),
];

fn migrate(c: &mut Connection) -> rusqlite::Result<()> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    for (table, column) in ADDED {
        let name = column.split(' ').next().unwrap_or_default();
        let n: i64 = tx.query_row(
            "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name=?2",
            [table, name],
            |r| r.get(0),
        )?;
        if n == 0 {
            tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column}"))?;
        }
    }
    tx.execute(
        "INSERT INTO meta(key, value) VALUES ('schema', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [SCHEMA.to_string()],
    )?;
    tx.commit()
}

fn open_once(data: &Path) -> std::result::Result<Connection, OpenError> {
    std::fs::create_dir_all(data).map_err(|e| OpenError::Other(Error::io(data, &e)))?;
    let p = path(data);
    let mut c = Connection::open(&p).map_err(|e| {
        OpenError::Other(
            Error::new("db", format!("{}: {e}", p.display())).with("path", p.display().to_string()),
        )
    })?;
    c.busy_timeout(Duration::from_secs(30))?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
    let v: Option<String> = c
        .query_row("SELECT value FROM meta WHERE key='schema'", [], |r| {
            r.get(0)
        })
        .optional()
        .or_else(|e| match e {
            rusqlite::Error::SqliteFailure(_, Some(ref m)) if m.contains("no such table") => {
                Ok(None)
            }
            e => Err(e),
        })?;
    if let Some(v) = &v {
        if v.parse::<i64>().unwrap_or(i64::MAX) > SCHEMA {
            return Err(OpenError::Other(
                Error::new("index_newer", "the index was written by a newer OpenIndex")
                    .with("path", p.display().to_string()),
            ));
        }
    }
    c.execute_batch(DDL)?;
    if v.as_deref() != Some(SCHEMA.to_string().as_str()) {
        migrate(&mut c)?;
    }
    c.execute(
        "INSERT OR IGNORE INTO meta(key, value) VALUES ('generation', '0'), ('embedding', ?1)",
        [crate::embed::METHOD],
    )?;
    Ok(c)
}

pub fn meta(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(
        c.query_row("SELECT value FROM meta WHERE key=?1", [key], |r| r.get(0))
            .optional()?,
    )
}

pub fn generation(c: &Connection) -> Result<i64> {
    Ok(meta(c, "generation")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0))
}

pub fn bump(c: &Connection) -> Result<()> {
    c.execute(
        "UPDATE meta SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT) WHERE key='generation'",
        [],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Folder {
    pub id: i64,
    pub path: String,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub max_mb: u64,
    pub hidden: bool,
    pub added_at: i64,
    pub indexed_at: Option<i64>,
    pub watch: bool,
}

pub fn folders(c: &Connection) -> Result<Vec<Folder>> {
    let mut st = c.prepare(
        "SELECT id, path, include, exclude, max_mb, hidden, added_at, indexed_at, watch FROM folders ORDER BY path",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Folder {
            id: r.get(0)?,
            path: r.get(1)?,
            include: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(),
            exclude: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
            max_mb: r.get::<_, i64>(4)? as u64,
            hidden: r.get(5)?,
            added_at: r.get(6)?,
            indexed_at: r.get(7)?,
            watch: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

pub fn folder(c: &Connection, id: i64) -> Result<Folder> {
    folders(c)?
        .into_iter()
        .find(|f| f.id == id)
        .ok_or_else(|| Error::not_found("folder", id))
}

pub fn delete_doc_content(c: &Connection, doc: i64) -> Result<()> {
    c.execute(
        "DELETE FROM chunks_fts WHERE rowid IN (SELECT id FROM chunks WHERE doc_id=?1)",
        [doc],
    )?;
    c.execute("DELETE FROM chunks WHERE doc_id=?1", [doc])?;
    c.execute("DELETE FROM segments WHERE doc_id=?1", [doc])?;
    Ok(())
}

pub fn delete_doc(c: &Connection, doc: i64) -> Result<()> {
    delete_doc_content(c, doc)?;
    c.execute("DELETE FROM docs WHERE id=?1", [doc])?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Counts {
    pub docs: i64,
    pub indexed: i64,
    pub problems: i64,
    pub chunks: i64,
    pub chars: i64,
    pub bytes: i64,
}

pub fn counts(c: &Connection, folder: Option<i64>) -> Result<Counts> {
    let (w, p): (&str, Vec<i64>) = match folder {
        Some(f) => ("WHERE folder_id=?1", vec![f]),
        None => ("", vec![]),
    };
    let sql = format!(
        "SELECT COUNT(*), COALESCE(SUM(status='ok'),0), COALESCE(SUM(status<>'ok'),0), COALESCE(SUM(chars),0), COALESCE(SUM(size),0) FROM docs {w}"
    );
    let mut k = c.query_row(&sql, rusqlite::params_from_iter(p.iter()), |r| {
        Ok(Counts {
            docs: r.get(0)?,
            indexed: r.get(1)?,
            problems: r.get(2)?,
            chunks: 0,
            chars: r.get(3)?,
            bytes: r.get(4)?,
        })
    })?;
    k.chunks = match folder {
        Some(f) => c.query_row(
            "SELECT COUNT(*) FROM chunks JOIN docs ON docs.id=chunks.doc_id WHERE docs.folder_id=?1",
            [f],
            |r| r.get(0),
        )?,
        None => c.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))?,
    };
    Ok(k)
}

pub fn index_bytes(data: &Path) -> u64 {
    ["", "-wal", "-shm"]
        .iter()
        .filter_map(|s| std::fs::metadata(data.join(format!("{FILE}{s}"))).ok())
        .map(|m| m.len())
        .sum()
}
