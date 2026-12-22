use crate::{Error, Result};
use rusqlite::Connection;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DB_FILE: &str = "garage.sqlite3";
pub const ATTACH_DIR: &str = "attachments";

pub const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE vehicles (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('car', 'motorcycle')),
  name TEXT NOT NULL,
  make TEXT NOT NULL DEFAULT '',
  model TEXT NOT NULL DEFAULT '',
  year INTEGER,
  id_kind TEXT NOT NULL DEFAULT 'vin' CHECK (id_kind IN ('vin', 'frame')),
  vin TEXT,
  plate TEXT NOT NULL DEFAULT '',
  fuel TEXT NOT NULL,
  currency TEXT NOT NULL CHECK (currency IN ('CHF', 'EUR')),
  purchase_date TEXT,
  purchase_price INTEGER,
  purchase_km INTEGER CHECK (purchase_km >= 0),
  notes TEXT NOT NULL DEFAULT ''
);
CREATE TABLE odometer (
  id INTEGER PRIMARY KEY,
  vehicle_id INTEGER NOT NULL REFERENCES vehicles(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  km INTEGER NOT NULL CHECK (km >= 0),
  replaced INTEGER NOT NULL DEFAULT 0,
  old_final_km INTEGER,
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE fuel (
  id INTEGER PRIMARY KEY,
  vehicle_id INTEGER NOT NULL REFERENCES vehicles(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  km INTEGER NOT NULL CHECK (km >= 0),
  quantity INTEGER NOT NULL CHECK (quantity > 0),
  unit TEXT NOT NULL CHECK (unit IN ('l', 'kwh')),
  amount INTEGER,
  currency TEXT NOT NULL CHECK (currency IN ('CHF', 'EUR')),
  full INTEGER NOT NULL DEFAULT 1,
  missed INTEGER NOT NULL DEFAULT 0,
  station TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE items (
  id INTEGER PRIMARY KEY,
  vehicle_id INTEGER NOT NULL REFERENCES vehicles(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  interval_km INTEGER CHECK (interval_km > 0),
  interval_months INTEGER CHECK (interval_months > 0),
  base_date TEXT,
  base_km INTEGER,
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE services (
  id INTEGER PRIMARY KEY,
  vehicle_id INTEGER NOT NULL REFERENCES vehicles(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('service', 'repair', 'inspection')),
  date TEXT NOT NULL,
  km INTEGER CHECK (km >= 0),
  title TEXT NOT NULL,
  workshop TEXT NOT NULL DEFAULT '',
  amount INTEGER,
  currency TEXT NOT NULL CHECK (currency IN ('CHF', 'EUR')),
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE service_items (
  service_id INTEGER NOT NULL REFERENCES services(id) ON DELETE CASCADE,
  item_id INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  PRIMARY KEY (service_id, item_id)
);
CREATE TABLE costs (
  id INTEGER PRIMARY KEY,
  vehicle_id INTEGER NOT NULL REFERENCES vehicles(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  category TEXT NOT NULL,
  amount INTEGER NOT NULL,
  currency TEXT NOT NULL CHECK (currency IN ('CHF', 'EUR')),
  period_from TEXT,
  period_to TEXT,
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE parts (
  id INTEGER PRIMARY KEY,
  vehicle_id INTEGER NOT NULL REFERENCES vehicles(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  name TEXT NOT NULL,
  part_number TEXT NOT NULL DEFAULT '',
  brand TEXT NOT NULL DEFAULT '',
  quantity INTEGER NOT NULL DEFAULT 1 CHECK (quantity > 0),
  amount INTEGER,
  currency TEXT NOT NULL CHECK (currency IN ('CHF', 'EUR')),
  km INTEGER CHECK (km >= 0),
  service_id INTEGER REFERENCES services(id) ON DELETE SET NULL,
  note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE documents (
  id INTEGER PRIMARY KEY,
  vehicle_id INTEGER NOT NULL REFERENCES vehicles(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  original_name TEXT NOT NULL,
  stored TEXT NOT NULL,
  size INTEGER NOT NULL,
  sha256 TEXT NOT NULL,
  added TEXT NOT NULL,
  category TEXT NOT NULL DEFAULT 'other',
  service_id INTEGER REFERENCES services(id) ON DELETE SET NULL,
  note TEXT NOT NULL DEFAULT ''
);
"#,
    r#"
ALTER TABLE vehicles ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;
ALTER TABLE parts ADD COLUMN warranty_until TEXT;
CREATE INDEX odometer_vehicle ON odometer(vehicle_id, date);
CREATE INDEX fuel_vehicle ON fuel(vehicle_id, date);
CREATE INDEX services_vehicle ON services(vehicle_id, date);
CREATE INDEX costs_vehicle ON costs(vehicle_id, date);
CREATE INDEX parts_vehicle ON parts(vehicle_id, date);
CREATE INDEX documents_vehicle ON documents(vehicle_id);
CREATE INDEX documents_sha ON documents(stored);
"#,
    r#"
ALTER TABLE items ADD COLUMN lead_days INTEGER CHECK (lead_days IS NULL OR lead_days >= 0);
ALTER TABLE items ADD COLUMN lead_km INTEGER CHECK (lead_km IS NULL OR lead_km >= 0);
ALTER TABLE items ADD COLUMN template TEXT;
ALTER TABLE documents ADD COLUMN expires TEXT;
ALTER TABLE documents ADD COLUMN cost_id INTEGER REFERENCES costs(id) ON DELETE SET NULL;
ALTER TABLE documents ADD COLUMN part_id INTEGER REFERENCES parts(id) ON DELETE SET NULL;
CREATE TABLE item_events (
  id INTEGER PRIMARY KEY,
  item_id INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('done', 'postponed')),
  date TEXT NOT NULL,
  until_date TEXT,
  until_km INTEGER CHECK (until_km IS NULL OR until_km >= 0),
  reason TEXT NOT NULL DEFAULT '',
  service_id INTEGER REFERENCES services(id) ON DELETE SET NULL,
  ended TEXT
);
CREATE INDEX item_events_item ON item_events(item_id, date);
CREATE INDEX documents_expires ON documents(expires);
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
"#,
    r#"
CREATE TABLE diagnostics (
  id INTEGER PRIMARY KEY,
  vehicle_id INTEGER REFERENCES vehicles(id) ON DELETE CASCADE,
  source TEXT NOT NULL UNIQUE,
  session TEXT,
  kind TEXT NOT NULL CHECK (kind IN ('obd', 'bmw', 'coding')),
  date TEXT NOT NULL,
  read_at TEXT NOT NULL,
  vin TEXT,
  name TEXT,
  km INTEGER CHECK (km IS NULL OR km >= 0),
  km_state TEXT NOT NULL DEFAULT 'none' CHECK (km_state IN ('none', 'added', 'known', 'refused')),
  body TEXT NOT NULL
);
CREATE INDEX diagnostics_vehicle ON diagnostics(vehicle_id, date);
CREATE INDEX diagnostics_session ON diagnostics(session);
"#,
];

pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

pub fn db_path(data: &Path) -> PathBuf {
    data.join(DB_FILE)
}

pub fn version(c: &Connection) -> Result<i64> {
    Ok(c.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

pub fn migrate(c: &mut Connection) -> Result<i64> {
    let mut v = version(c)?;
    if v > SCHEMA_VERSION {
        return Err(Error::with(
            "schema_newer",
            format!("the data was written by a newer OpenGarage (schema {v}, this version reads up to {SCHEMA_VERSION})"),
            json!({ "found": v, "supported": SCHEMA_VERSION }),
        ));
    }
    if v < SCHEMA_VERSION {
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        v = version(&tx)?;
        while v < SCHEMA_VERSION {
            tx.execute_batch(MIGRATIONS[v as usize])?;
            v += 1;
            tx.pragma_update(None, "user_version", v)?;
        }
        tx.commit()?;
    }
    Ok(v)
}

pub fn configure(c: &Connection) -> Result<()> {
    c.busy_timeout(Duration::from_secs(10))?;
    c.pragma_update(None, "foreign_keys", "ON")?;
    Ok(())
}

pub fn open(data: &Path) -> Result<Connection> {
    std::fs::create_dir_all(data)
        .map_err(|e| Error::io(format!("cannot create data folder {}: {e}", data.display())))?;
    let mut c = Connection::open(db_path(data))?;
    configure(&c)?;
    let v = version(&c)?;
    if (1..SCHEMA_VERSION).contains(&v) {
        backup_before_upgrade(&c, data, v)?;
    }
    migrate(&mut c)?;
    Ok(c)
}

pub fn backup_before_upgrade(c: &Connection, data: &Path, v: i64) -> Result<PathBuf> {
    let mut p = data.join(format!("{DB_FILE}.v{v}.bak"));
    let mut n = 2;
    while p.exists() {
        p = data.join(format!("{DB_FILE}.v{v}-{n}.bak"));
        n += 1;
    }
    c.execute("VACUUM INTO ?1", [p.to_string_lossy()])
        .map_err(|e| {
            Error::with(
                "upgrade_backup",
                format!("cannot back up the database before the upgrade: {e}"),
                json!({ "path": p }),
            )
        })?;
    Ok(p)
}

pub fn setting(c: &Connection, key: &str) -> Result<Option<String>> {
    use rusqlite::OptionalExtension;
    Ok(
        c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?,
    )
}

pub fn set_setting(c: &Connection, key: &str, value: &str) -> Result<()> {
    c.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

pub fn open_existing_readonly(path: &Path) -> Result<Connection> {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    c.busy_timeout(Duration::from_secs(10))?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_first_open() {
        for _ in 0..20 {
            let d = tempfile::tempdir().unwrap();
            let gate = std::sync::Barrier::new(8);
            std::thread::scope(|s| {
                for _ in 0..8 {
                    s.spawn(|| {
                        gate.wait();
                        assert_eq!(version(&open(d.path()).unwrap()).unwrap(), SCHEMA_VERSION);
                    });
                }
            });
        }
    }

    #[test]
    fn migrates_a_version_1_database() {
        let dir = tempfile::tempdir().unwrap();
        {
            let c = Connection::open(db_path(dir.path())).unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.pragma_update(None, "user_version", 1).unwrap();
            c.execute(
                "INSERT INTO vehicles (kind, name, fuel, currency) VALUES ('car', 'Old', 'petrol', 'CHF')",
                [],
            )
            .unwrap();
        }
        let c = open(dir.path()).unwrap();
        assert_eq!(version(&c).unwrap(), SCHEMA_VERSION);
        let (name, archived): (String, i64) = c
            .query_row("SELECT name, archived FROM vehicles", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((name.as_str(), archived), ("Old", 0));
        drop(c);
        let c = open(dir.path()).unwrap();
        assert_eq!(version(&c).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn upgrades_a_version_2_database_and_keeps_a_copy_first() {
        let dir = tempfile::tempdir().unwrap();
        {
            let c = Connection::open(db_path(dir.path())).unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.execute_batch(MIGRATIONS[1]).unwrap();
            c.pragma_update(None, "user_version", 2).unwrap();
            c.execute_batch(
                "INSERT INTO vehicles (kind, name, fuel, currency) VALUES ('car', 'V2 car', 'petrol', 'CHF');
                 INSERT INTO items (vehicle_id, name, interval_km) VALUES (1, 'Oil', 15000);
                 INSERT INTO documents (vehicle_id, name, original_name, stored, size, sha256, added) VALUES (1, 'Invoice', 'a.pdf', 'attachments/ab/ab.pdf', 3, 'ab', '2024-01-01');",
            )
            .unwrap();
        }
        let c = open(dir.path()).unwrap();
        assert_eq!(version(&c).unwrap(), SCHEMA_VERSION);
        let (lead, expires): (Option<i64>, Option<String>) = c
            .query_row(
                "SELECT i.lead_days, d.expires FROM items i, documents d",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((lead, expires), (None, None));
        let n: i64 = c
            .query_row("SELECT COUNT(*) FROM item_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        let bak = dir.path().join(format!("{DB_FILE}.v2.bak"));
        let b = Connection::open(&bak).unwrap();
        assert_eq!(version(&b).unwrap(), 2);
        let name: String = b
            .query_row("SELECT name FROM vehicles", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "V2 car");
        drop(c);
        let c = open(dir.path()).unwrap();
        assert_eq!(version(&c).unwrap(), SCHEMA_VERSION);
        assert!(!dir.path().join(format!("{DB_FILE}.v2-2.bak")).exists());
        assert!(!dir.path().join(format!("{DB_FILE}.v3.bak")).exists());
    }

    #[test]
    fn upgrade_copy_never_overwrites_an_earlier_one() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(format!("{DB_FILE}.v2.bak")), b"older").unwrap();
        {
            let c = Connection::open(db_path(dir.path())).unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.execute_batch(MIGRATIONS[1]).unwrap();
            c.pragma_update(None, "user_version", 2).unwrap();
        }
        open(dir.path()).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join(format!("{DB_FILE}.v2.bak"))).unwrap(),
            b"older"
        );
        assert!(dir.path().join(format!("{DB_FILE}.v2-2.bak")).exists());
    }

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let c = open(dir.path()).unwrap();
        assert_eq!(setting(&c, "soon_days").unwrap(), None);
        set_setting(&c, "soon_days", "14").unwrap();
        set_setting(&c, "soon_days", "21").unwrap();
        assert_eq!(setting(&c, "soon_days").unwrap().as_deref(), Some("21"));
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = tempfile::tempdir().unwrap();
        {
            let c = Connection::open(db_path(dir.path())).unwrap();
            c.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
        }
        assert_eq!(open(dir.path()).unwrap_err().code, "schema_newer");
    }

    #[test]
    fn failed_migration_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        {
            let c = Connection::open(db_path(dir.path())).unwrap();
            c.execute_batch(MIGRATIONS[0]).unwrap();
            c.execute_batch("CREATE INDEX fuel_vehicle ON fuel(vehicle_id)")
                .unwrap();
            c.pragma_update(None, "user_version", 1).unwrap();
        }
        assert!(open(dir.path()).is_err());
        let c = Connection::open(db_path(dir.path())).unwrap();
        assert_eq!(version(&c).unwrap(), 1);
        let cols: Vec<String> = c
            .prepare("SELECT name FROM pragma_table_info('vehicles')")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert!(!cols.contains(&"archived".to_string()));
    }
}
