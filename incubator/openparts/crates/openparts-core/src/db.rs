use crate::{Error, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const APP_ID: i32 = 0x4f50_5254;
pub const SCHEMA: i32 = 3;
pub const FILE: &str = "openparts.sqlite";

pub const DDL_V1: &str = r#"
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

pub const MIGRATE_2: &str = r#"
ALTER TABLE articles ADD COLUMN gtin TEXT CHECK (gtin IS NULL OR (length(gtin) IN (8, 13) AND gtin NOT GLOB '*[^0-9]*'));
CREATE UNIQUE INDEX articles_gtin ON articles(gtin) WHERE gtin IS NOT NULL;
ALTER TABLE suppliers ADD COLUMN customer_number TEXT NOT NULL DEFAULT '';
CREATE TABLE supplier_articles (
  id INTEGER PRIMARY KEY,
  article_id INTEGER NOT NULL REFERENCES articles(id),
  supplier_id INTEGER NOT NULL REFERENCES suppliers(id),
  supplier_number TEXT NOT NULL DEFAULT '',
  price INTEGER CHECK (price IS NULL OR price >= 0),
  currency TEXT NOT NULL DEFAULT 'CHF' CHECK (currency IN ('CHF', 'EUR')),
  price_date TEXT CHECK (price_date IS NULL OR price_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
  notes TEXT NOT NULL DEFAULT '',
  UNIQUE (article_id, supplier_id),
  CHECK (price IS NULL OR price_date IS NOT NULL)
);
CREATE INDEX supplier_articles_supplier ON supplier_articles(supplier_id);
INSERT INTO supplier_articles (article_id, supplier_id, supplier_number, currency)
  SELECT id, supplier_id, supplier_number, currency FROM articles WHERE supplier_id IS NOT NULL;
CREATE TABLE purchase_orders (
  id INTEGER PRIMARY KEY,
  number TEXT NOT NULL UNIQUE COLLATE NOCASE,
  supplier_id INTEGER NOT NULL REFERENCES suppliers(id),
  status TEXT NOT NULL CHECK (status IN ('draft', 'ordered', 'partial', 'received', 'cancelled')),
  currency TEXT NOT NULL DEFAULT 'CHF' CHECK (currency IN ('CHF', 'EUR')),
  reference TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  ordered_at INTEGER,
  closed_at INTEGER,
  updated_at INTEGER NOT NULL
);
CREATE TABLE order_lines (
  id INTEGER PRIMARY KEY,
  order_id INTEGER NOT NULL REFERENCES purchase_orders(id),
  article_id INTEGER NOT NULL REFERENCES articles(id),
  qty INTEGER NOT NULL CHECK (qty > 0),
  received INTEGER NOT NULL DEFAULT 0 CHECK (received >= 0),
  unit_price INTEGER CHECK (unit_price IS NULL OR unit_price >= 0),
  supplier_number TEXT NOT NULL DEFAULT ''
);
CREATE INDEX order_lines_order ON order_lines(order_id);
CREATE INDEX order_lines_article ON order_lines(article_id);
CREATE TABLE order_events (
  id INTEGER PRIMARY KEY,
  order_id INTEGER NOT NULL REFERENCES purchase_orders(id),
  at INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('created', 'edited', 'ordered', 'received', 'over_confirmed', 'cancelled')),
  note TEXT NOT NULL DEFAULT ''
);
CREATE TRIGGER order_events_no_update BEFORE UPDATE ON order_events
BEGIN SELECT RAISE(ABORT, 'the order history is append-only'); END;
CREATE TRIGGER order_events_no_delete BEFORE DELETE ON order_events
BEGIN SELECT RAISE(ABORT, 'the order history is append-only'); END;
ALTER TABLE movements ADD COLUMN order_line_id INTEGER REFERENCES order_lines(id);
CREATE INDEX movements_order_line ON movements(order_line_id) WHERE order_line_id IS NOT NULL;
CREATE TABLE attachments (
  id INTEGER PRIMARY KEY,
  article_id INTEGER NOT NULL REFERENCES articles(id),
  kind TEXT NOT NULL CHECK (kind IN ('datasheet', 'image', 'other')),
  name TEXT NOT NULL CHECK (length(trim(name)) > 0),
  stored TEXT NOT NULL UNIQUE,
  size INTEGER NOT NULL CHECK (size >= 0),
  sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
  added_at INTEGER NOT NULL,
  note TEXT NOT NULL DEFAULT ''
);
CREATE INDEX attachments_article ON attachments(article_id);
CREATE TABLE label_templates (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(trim(name)) > 0),
  width REAL NOT NULL CHECK (width BETWEEN 10 AND 200),
  height REAL NOT NULL CHECK (height BETWEEN 10 AND 200),
  code TEXT NOT NULL CHECK (code IN ('qr', 'code128', 'ean', 'none')),
  fields TEXT NOT NULL DEFAULT 'number,name',
  sheet TEXT NOT NULL CHECK (sheet IN ('single', 'a4')),
  cols INTEGER NOT NULL DEFAULT 1 CHECK (cols BETWEEN 1 AND 20),
  rows INTEGER NOT NULL DEFAULT 1 CHECK (rows BETWEEN 1 AND 40),
  margin_top REAL NOT NULL DEFAULT 0 CHECK (margin_top >= 0),
  margin_left REAL NOT NULL DEFAULT 0 CHECK (margin_left >= 0),
  gap_x REAL NOT NULL DEFAULT 0 CHECK (gap_x >= 0),
  gap_y REAL NOT NULL DEFAULT 0 CHECK (gap_y >= 0),
  dpi INTEGER NOT NULL DEFAULT 300 CHECK (dpi IN (203, 300, 600))
);
INSERT INTO label_templates (name, width, height, code, fields, sheet, cols, rows, margin_top, margin_left, gap_x, gap_y, dpi) VALUES
  ('62 x 29 mm, QR code', 62, 29, 'qr', 'number,name,location', 'single', 1, 1, 0, 0, 0, 0, 300),
  ('50 x 25 mm, Code 128', 50, 25, 'code128', 'number,name', 'single', 1, 1, 0, 0, 0, 0, 203),
  ('A4 3 x 8, 70 x 37 mm, EAN', 70, 37, 'ean', 'number,name,gtin', 'a4', 3, 8, 0.5, 0, 0, 0, 300),
  ('A4 4 x 10, 48.5 x 25.4 mm, Code 128', 48.5, 25.4, 'code128', 'number,name', 'a4', 4, 10, 21.5, 8, 0, 0, 300);
"#;

pub const MIGRATE_3: &str = r#"
CREATE TABLE pick_lists (
  id INTEGER PRIMARY KEY,
  number TEXT NOT NULL UNIQUE COLLATE NOCASE,
  name TEXT NOT NULL CHECK (length(trim(name)) > 0),
  reference TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL CHECK (status IN ('open', 'partial', 'done', 'closed')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  closed_at INTEGER
);
CREATE TABLE pick_lines (
  id INTEGER PRIMARY KEY,
  list_id INTEGER NOT NULL REFERENCES pick_lists(id),
  article_id INTEGER NOT NULL REFERENCES articles(id),
  qty INTEGER NOT NULL CHECK (qty > 0),
  taken INTEGER NOT NULL DEFAULT 0 CHECK (taken >= 0),
  returned INTEGER NOT NULL DEFAULT 0 CHECK (returned >= 0),
  UNIQUE (list_id, article_id),
  CHECK (taken <= qty),
  CHECK (returned <= taken)
);
CREATE INDEX pick_lines_article ON pick_lines(article_id);
CREATE TABLE stocktakes (
  id INTEGER PRIMARY KEY,
  number TEXT NOT NULL UNIQUE COLLATE NOCASE,
  name TEXT NOT NULL DEFAULT '',
  location_id INTEGER REFERENCES locations(id),
  category TEXT,
  blind INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL CHECK (status IN ('counting', 'booked')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  booked_at INTEGER,
  CHECK (location_id IS NOT NULL OR category IS NOT NULL)
);
CREATE TABLE stocktake_lines (
  id INTEGER PRIMARY KEY,
  stocktake_id INTEGER NOT NULL REFERENCES stocktakes(id),
  article_id INTEGER NOT NULL REFERENCES articles(id),
  location_id INTEGER NOT NULL REFERENCES locations(id),
  expected INTEGER NOT NULL CHECK (expected >= 0),
  counted INTEGER CHECK (counted IS NULL OR counted >= 0),
  counted_at INTEGER,
  last_movement INTEGER NOT NULL DEFAULT 0,
  recount INTEGER NOT NULL DEFAULT 0,
  confirmed INTEGER NOT NULL DEFAULT 0,
  price INTEGER,
  currency TEXT,
  UNIQUE (stocktake_id, article_id, location_id)
);
CREATE INDEX stocktake_lines_article ON stocktake_lines(article_id);
CREATE INDEX stocktake_lines_location ON stocktake_lines(location_id);
ALTER TABLE movements ADD COLUMN pick_line_id INTEGER REFERENCES pick_lines(id);
ALTER TABLE movements ADD COLUMN stocktake_line_id INTEGER REFERENCES stocktake_lines(id);
CREATE INDEX movements_pick_line ON movements(pick_line_id) WHERE pick_line_id IS NOT NULL;
CREATE INDEX movements_stocktake_line ON movements(stocktake_line_id) WHERE stocktake_line_id IS NOT NULL;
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
    } else if ver < SCHEMA {
        migrate(&c, file, ver)?;
    }
    Ok(c)
}

pub fn pre_upgrade_copy(c: &Connection, file: &Path, ver: i32) -> Result<PathBuf> {
    let dir = file
        .parent()
        .map(|p| p.join("backups"))
        .unwrap_or_else(|| PathBuf::from("backups"));
    std::fs::create_dir_all(&dir)?;
    let (copy, f) = crate::csvio::new_file(
        &dir,
        &format!(
            "openparts-schema{ver}-before-upgrade-{}",
            crate::stamp(crate::now_ms())
        ),
        "sqlite",
    )?;
    drop(f);
    let done = c
        .execute("VACUUM INTO ?1", [copy.display().to_string()])
        .map_err(Error::from)
        .and_then(|_| {
            let k = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let v: i32 = k.pragma_query_value(None, "user_version", |r| r.get(0))?;
            let problems = integrity(&k)?;
            if v != ver || !problems.is_empty() {
                return Err(Error::new(
                    "upgrade_copy",
                    format!(
                        "the copy made before the upgrade ({}) failed its check",
                        copy.display()
                    ),
                )
                .with("path", copy.display().to_string()));
            }
            Ok(())
        });
    if let Err(e) = done {
        let _ = std::fs::remove_file(&copy);
        return Err(e);
    }
    Ok(copy)
}

fn migrate(c: &Connection, file: &Path, ver: i32) -> Result<()> {
    pre_upgrade_copy(c, file, ver)?;
    c.execute_batch("BEGIN IMMEDIATE")?;
    let r = (|| -> Result<()> {
        let (_, now, _) = header_in_tx(c)?;
        if now < 2 {
            c.execute_batch(MIGRATE_2)?;
        }
        if now < 3 {
            c.execute_batch(MIGRATE_3)?;
        }
        if now < SCHEMA {
            c.pragma_update(None, "user_version", SCHEMA)?;
        }
        Ok(())
    })();
    c.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
    r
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
        "{DDL_V1} {MIGRATE_2} {MIGRATE_3} PRAGMA application_id = {APP_ID}; PRAGMA user_version = {SCHEMA};"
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

pub fn has_table(c: &Connection, name: &str) -> Result<bool> {
    Ok(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)",
        [name],
        |r| r.get(0),
    )?)
}
