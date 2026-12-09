use crate::{Error, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const APP_ID: i32 = 0x4f50_5254;
pub const SCHEMA: i32 = 1;
pub const FILE: &str = "openparts.sqlite";

const DDL: &str = r#"
CREATE TABLE locations (
  id INTEGER PRIMARY KEY,
  code TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(trim(code)) > 0),
  name TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT ''
);
CREATE TABLE suppliers (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(trim(name)) > 0),
  contact TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  website TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT ''
);
CREATE TABLE articles (
  id INTEGER PRIMARY KEY,
  number TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(trim(number)) > 0),
  name TEXT NOT NULL CHECK (length(trim(name)) > 0),
  category TEXT NOT NULL DEFAULT '',
  manufacturer TEXT NOT NULL DEFAULT '',
  manufacturer_number TEXT NOT NULL DEFAULT '',
  supplier_id INTEGER REFERENCES suppliers(id),
  supplier_number TEXT NOT NULL DEFAULT '',
  unit TEXT NOT NULL DEFAULT 'pcs',
  location_id INTEGER REFERENCES locations(id),
  bin TEXT NOT NULL DEFAULT '',
  min_stock INTEGER NOT NULL DEFAULT 0 CHECK (min_stock >= 0),
  price INTEGER CHECK (price IS NULL OR price >= 0),
  currency TEXT NOT NULL DEFAULT 'CHF' CHECK (currency IN ('CHF', 'EUR')),
  barcode TEXT UNIQUE,
  notes TEXT NOT NULL DEFAULT '',
  archived INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE movements (
  id INTEGER PRIMARY KEY,
  at INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('receipt', 'issue', 'adjustment', 'transfer')),
  article_id INTEGER NOT NULL REFERENCES articles(id),
  from_location_id INTEGER REFERENCES locations(id),
  to_location_id INTEGER REFERENCES locations(id),
  qty INTEGER NOT NULL CHECK (qty > 0),
  reason TEXT NOT NULL DEFAULT '',
  reference TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  unit_price INTEGER,
  currency TEXT,
  CHECK (from_location_id IS NOT NULL OR to_location_id IS NOT NULL),
  CHECK (from_location_id IS NULL OR to_location_id IS NULL OR from_location_id <> to_location_id),
  CHECK (kind <> 'receipt' OR (to_location_id IS NOT NULL AND from_location_id IS NULL)),
  CHECK (kind <> 'issue' OR (from_location_id IS NOT NULL AND to_location_id IS NULL)),
  CHECK (kind <> 'transfer' OR (from_location_id IS NOT NULL AND to_location_id IS NOT NULL)),
  CHECK (kind <> 'adjustment' OR (length(trim(reason)) > 0 AND (from_location_id IS NULL OR to_location_id IS NULL)))
);
CREATE INDEX movements_article ON movements(article_id, id);
CREATE TABLE stock (
  article_id INTEGER NOT NULL REFERENCES articles(id),
  location_id INTEGER NOT NULL REFERENCES locations(id),
  qty INTEGER NOT NULL CHECK (qty >= 0),
  PRIMARY KEY (article_id, location_id)
) WITHOUT ROWID;
CREATE INDEX stock_location ON stock(location_id);
CREATE TRIGGER movements_no_update BEFORE UPDATE ON movements
BEGIN SELECT RAISE(ABORT, 'the movement journal is append-only'); END;
CREATE TRIGGER movements_no_delete BEFORE DELETE ON movements
BEGIN SELECT RAISE(ABORT, 'the movement journal is append-only'); END;
"#;

pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

fn configure(c: &Connection) -> Result<()> {
    c.busy_timeout(Duration::from_secs(10))?;
    c.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

pub fn open_file(file: &Path) -> Result<Connection> {
    let c = Connection::open(file)?;
    configure(&c)?;
    let (app, ver, tables) = header(&c)?;
    if ver > SCHEMA {
        return Err(Error::new(
            "newer_schema",
            format!(
                "{} was written by a newer OpenParts (schema {ver}, this version knows {SCHEMA})",
                file.display()
            ),
        ));
    }
    if ver == 0 {
        if tables > 0 || app != 0 {
            return Err(not_openparts(file));
        }
        wal(&c)?;
        c.execute_batch("BEGIN IMMEDIATE")?;
        let created = create_schema(&c, file);
        let end = if created.is_ok() {
            "COMMIT"
        } else {
            "ROLLBACK"
        };
        c.execute_batch(end)?;
        created?;
    } else if app != APP_ID {
        return Err(not_openparts(file));
    }
    Ok(c)
}

fn wal(c: &Connection) -> Result<()> {
    let start = std::time::Instant::now();
    loop {
        match c.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0)) {
            Ok(_) => return Ok(()),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::DatabaseBusy
                    && start.elapsed() < Duration::from_secs(10) =>
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn header(c: &Connection) -> Result<(i32, i32, i64)> {
    c.execute_batch("BEGIN DEFERRED")?;
    let read = header_in_tx(c);
    c.execute_batch("COMMIT")?;
    read
}

fn create_schema(c: &Connection, file: &Path) -> Result<()> {
    let (app, ver, tables) = header_in_tx(c)?;
    if ver == SCHEMA && app == APP_ID {
        return Ok(());
    }
    if ver != 0 || app != 0 || tables > 0 {
        return Err(not_openparts(file));
    }
    c.execute_batch(&format!(
        "{DDL} PRAGMA application_id = {APP_ID}; PRAGMA user_version = {SCHEMA};"
    ))?;
    Ok(())
}

fn header_in_tx(c: &Connection) -> Result<(i32, i32, i64)> {
    let app: i32 = c.pragma_query_value(None, "application_id", |r| r.get(0))?;
    let ver: i32 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let tables: i64 = c.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
    Ok((app, ver, tables))
}

pub fn open(data: &Path) -> Result<Connection> {
    std::fs::create_dir_all(data)?;
    open_file(&path(data))
}

pub fn open_readonly(file: &Path) -> Result<Connection> {
    let c = Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    configure(&c)?;
    Ok(c)
}

pub fn not_openparts(file: &Path) -> Error {
    Error::new(
        "not_openparts",
        format!("{} is not an OpenParts database", file.display()),
    )
    .with("path", file.display().to_string())
}

pub fn integrity(c: &Connection) -> Result<Vec<String>> {
    let mut st = c.prepare("PRAGMA integrity_check")?;
    let rows: Vec<String> = st
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut problems: Vec<String> = rows.into_iter().filter(|r| r != "ok").collect();
    let mut fk = c.prepare("PRAGMA foreign_key_check")?;
    let n = fk.query_map([], |r| r.get::<_, String>(0))?.count();
    if n > 0 {
        problems.push(format!("{n} rows reference missing records"));
    }
    Ok(problems)
}
