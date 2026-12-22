use crate::fuel::{Fuel, Params};
use crate::{now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

const SCHEMA: i64 = 2;

fn db_err(e: rusqlite::Error) -> Error {
    Error::new("db", format!("database error: {e}")).with("detail", e.to_string())
}

pub struct Store {
    pub conn: Connection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub allow_clear_dtc: bool,
    pub poll_interval_ms: u64,
    pub log_interval_ms: u64,
    pub timeout_ms: u64,
    pub max_log_rows: u64,
    #[serde(default = "yes")]
    pub garage: bool,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            allow_clear_dtc: false,
            poll_interval_ms: 500,
            log_interval_ms: 1000,
            timeout_ms: 2000,
            max_log_rows: 500_000,
            garage: true,
        }
    }
}

pub const MIN_POLL_MS: u64 = 100;
pub const MAX_POLL_MS: u64 = 10_000;
pub const MIN_LOG_MS: u64 = 100;
pub const MAX_LOG_MS: u64 = 60_000;
pub const MAX_LIVE_PIDS: usize = 16;

impl Settings {
    pub fn validate(&self) -> Result<()> {
        if !(MIN_POLL_MS..=MAX_POLL_MS).contains(&self.poll_interval_ms) {
            return Err(
                Error::invalid("poll_interval_ms", "poll interval out of range")
                    .with("min", MIN_POLL_MS)
                    .with("max", MAX_POLL_MS),
            );
        }
        if !(MIN_LOG_MS..=MAX_LOG_MS).contains(&self.log_interval_ms) {
            return Err(
                Error::invalid("log_interval_ms", "log interval out of range")
                    .with("min", MIN_LOG_MS)
                    .with("max", MAX_LOG_MS),
            );
        }
        if !(200..=30_000).contains(&self.timeout_ms) {
            return Err(Error::invalid("timeout_ms", "timeout out of range")
                .with("min", 200)
                .with("max", 30_000));
        }
        if !(1_000..=10_000_000).contains(&self.max_log_rows) {
            return Err(Error::invalid("max_log_rows", "row limit out of range")
                .with("min", 1_000)
                .with("max", 10_000_000));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub vin: String,
    pub name: String,
    pub notes: String,
    pub fuel: Fuel,
    pub displacement_l: Option<f64>,
    pub volumetric_efficiency: f64,
    pub created: i64,
    pub updated: i64,
    pub last_seen: Option<i64>,
}

impl Profile {
    pub fn params(&self) -> Params {
        Params {
            fuel: self.fuel,
            displacement_l: self.displacement_l,
            volumetric_efficiency: self.volumetric_efficiency,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LogInfo {
    pub id: i64,
    pub vin: Option<String>,
    pub name: String,
    pub started: i64,
    pub ended: Option<i64>,
    pub interval_ms: u64,
    pub channels: Vec<String>,
    pub rows: u64,
    pub source: String,
    pub simulated: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReportInfo {
    pub id: i64,
    pub vin: Option<String>,
    pub created: i64,
    pub source: String,
    pub simulated: bool,
    pub dtcs: u64,
    pub mil: bool,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        static SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _setup = SETUP.lock().unwrap_or_else(|e| e.into_inner());
        let mut tries = 0;
        loop {
            match Self::open_unlocked(path) {
                Err(e) if tries < 50 && format!("{e:?}").contains("database is locked") => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                r => return r,
            }
        }
    }

    fn open_unlocked(path: &Path) -> Result<Store> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
        }
        let conn = Connection::open(path).map_err(db_err)?;
        let s = Store { conn };
        s.migrate()?;
        Ok(s)
    }

    fn migrate(&self) -> Result<()> {
        let v: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db_err)?;
        if v > SCHEMA {
            return Err(
                Error::new("db_newer", "the database was written by a newer OpenOBD")
                    .with("version", v),
            );
        }
        self.conn
            .execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
            .map_err(db_err)?;
        if v < 1 {
            self.conn
                .execute_batch(
                    "BEGIN;
                CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE profiles(vin TEXT PRIMARY KEY, name TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '', fuel TEXT NOT NULL DEFAULT 'petrol',
                    displacement_l REAL, ve REAL NOT NULL DEFAULT 0.85, created INTEGER NOT NULL, updated INTEGER NOT NULL, last_seen INTEGER);
                CREATE TABLE logs(id INTEGER PRIMARY KEY, vin TEXT, name TEXT NOT NULL, started INTEGER NOT NULL, ended INTEGER, interval_ms INTEGER NOT NULL,
                    channels TEXT NOT NULL, rows INTEGER NOT NULL DEFAULT 0, source TEXT NOT NULL, simulated INTEGER NOT NULL, truncated INTEGER NOT NULL DEFAULT 0);
                CREATE TABLE samples(log_id INTEGER NOT NULL REFERENCES logs(id) ON DELETE CASCADE, seq INTEGER NOT NULL, t INTEGER NOT NULL,
                    channel TEXT NOT NULL, value REAL NOT NULL, PRIMARY KEY(log_id, seq, channel)) WITHOUT ROWID;
                CREATE TABLE reports(id INTEGER PRIMARY KEY, vin TEXT, created INTEGER NOT NULL, source TEXT NOT NULL, simulated INTEGER NOT NULL,
                    dtcs INTEGER NOT NULL, mil INTEGER NOT NULL, body TEXT NOT NULL);
                CREATE TABLE events(id INTEGER PRIMARY KEY, at INTEGER NOT NULL, vin TEXT, kind TEXT NOT NULL, detail TEXT NOT NULL);
                PRAGMA user_version = 1;
                COMMIT;",
                )
                .map_err(db_err)?;
        }
        if v < 2 {
            self.conn
                .execute_batch(
                    "BEGIN;
                CREATE TABLE codings(id INTEGER PRIMARY KEY, vin TEXT, created INTEGER NOT NULL, body TEXT NOT NULL);
                PRAGMA user_version = 2;
                COMMIT;",
                )
                .map_err(db_err)?;
        }
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings> {
        let v: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'settings'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        Ok(v.and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        s.validate()?;
        self.conn
            .execute("INSERT INTO settings(key, value) VALUES('settings', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value", [serde_json::to_string(s).unwrap_or_default()])
            .map_err(db_err)?;
        Ok(())
    }

    fn profile_row(r: &rusqlite::Row) -> rusqlite::Result<Profile> {
        let fuel: String = r.get(3)?;
        Ok(Profile {
            vin: r.get(0)?,
            name: r.get(1)?,
            notes: r.get(2)?,
            fuel: Fuel::parse(&fuel).unwrap_or_default(),
            displacement_l: r.get(4)?,
            volumetric_efficiency: r.get(5)?,
            created: r.get(6)?,
            updated: r.get(7)?,
            last_seen: r.get(8)?,
        })
    }

    pub fn profiles(&self) -> Result<Vec<Profile>> {
        let mut st = self.conn.prepare("SELECT vin, name, notes, fuel, displacement_l, ve, created, updated, last_seen FROM profiles ORDER BY name COLLATE NOCASE, vin").map_err(db_err)?;
        let rows = st.query_map([], Self::profile_row).map_err(db_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)
    }

    pub fn profile(&self, vin: &str) -> Result<Option<Profile>> {
        self.conn
            .query_row("SELECT vin, name, notes, fuel, displacement_l, ve, created, updated, last_seen FROM profiles WHERE vin = ?1", [vin], Self::profile_row)
            .optional()
            .map_err(db_err)
    }

    pub fn save_profile(&self, p: &Profile) -> Result<Profile> {
        let now = now_ms();
        let fuel = serde_json::to_value(p.fuel)
            .ok()
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_else(|| "petrol".into());
        self.conn
            .execute(
                "INSERT INTO profiles(vin, name, notes, fuel, displacement_l, ve, created, updated, last_seen) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)
             ON CONFLICT(vin) DO UPDATE SET name = excluded.name, notes = excluded.notes, fuel = excluded.fuel, displacement_l = excluded.displacement_l, ve = excluded.ve, updated = excluded.updated",
                params![p.vin, p.name, p.notes, fuel, p.displacement_l, p.volumetric_efficiency, now, p.last_seen],
            )
            .map_err(db_err)?;
        self.profile(&p.vin)?
            .ok_or_else(|| Error::not_found("profile", &p.vin))
    }

    pub fn seen(&self, vin: &str) -> Result<()> {
        self.conn
            .execute(
                "UPDATE profiles SET last_seen = ?2 WHERE vin = ?1",
                params![vin, now_ms()],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn delete_profile(&self, vin: &str) -> Result<()> {
        let n = self
            .conn
            .execute("DELETE FROM profiles WHERE vin = ?1", [vin])
            .map_err(db_err)?;
        if n == 0 {
            return Err(Error::not_found("profile", vin));
        }
        Ok(())
    }

    pub fn create_log(
        &self,
        vin: Option<&str>,
        name: &str,
        interval_ms: u64,
        channels: &[String],
        source: &str,
        simulated: bool,
    ) -> Result<i64> {
        self.conn
            .execute(
                "INSERT INTO logs(vin, name, started, interval_ms, channels, source, simulated) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![vin, name, now_ms(), interval_ms as i64, serde_json::to_string(channels).unwrap_or_default(), source, simulated],
            )
            .map_err(db_err)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn append_samples(
        &mut self,
        log: i64,
        seq: u64,
        t: i64,
        values: &[(String, f64)],
    ) -> Result<u64> {
        let tx = self.conn.transaction().map_err(db_err)?;
        let mut n = 0;
        {
            let mut st = tx.prepare_cached("INSERT OR REPLACE INTO samples(log_id, seq, t, channel, value) VALUES(?1, ?2, ?3, ?4, ?5)").map_err(db_err)?;
            for (c, v) in values {
                if v.is_finite() {
                    st.execute(params![log, seq as i64, t, c, v])
                        .map_err(db_err)?;
                    n += 1;
                }
            }
        }
        tx.execute("UPDATE logs SET rows = rows + 1 WHERE id = ?1", [log])
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(n)
    }

    pub fn end_log(&self, log: i64, truncated: bool) -> Result<()> {
        self.conn
            .execute(
                "UPDATE logs SET ended = ?2, truncated = ?3 WHERE id = ?1",
                params![log, now_ms(), truncated],
            )
            .map_err(db_err)?;
        Ok(())
    }

    fn log_row(r: &rusqlite::Row) -> rusqlite::Result<LogInfo> {
        let ch: String = r.get(6)?;
        Ok(LogInfo {
            id: r.get(0)?,
            vin: r.get(1)?,
            name: r.get(2)?,
            started: r.get(3)?,
            ended: r.get(4)?,
            interval_ms: r.get::<_, i64>(5)? as u64,
            channels: serde_json::from_str(&ch).unwrap_or_default(),
            rows: r.get::<_, i64>(7)? as u64,
            source: r.get(8)?,
            simulated: r.get(9)?,
            truncated: r.get(10)?,
        })
    }

    pub fn logs(&self) -> Result<Vec<LogInfo>> {
        let mut st = self.conn.prepare("SELECT id, vin, name, started, ended, interval_ms, channels, rows, source, simulated, truncated FROM logs ORDER BY started DESC, id DESC").map_err(db_err)?;
        let rows = st.query_map([], Self::log_row).map_err(db_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)
    }

    pub fn log(&self, id: i64) -> Result<LogInfo> {
        self.conn
            .query_row("SELECT id, vin, name, started, ended, interval_ms, channels, rows, source, simulated, truncated FROM logs WHERE id = ?1", [id], Self::log_row)
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| Error::not_found("log", id))
    }

    pub fn log_samples(&self, id: i64) -> Result<Vec<(u64, i64, String, f64)>> {
        let mut st = self.conn.prepare("SELECT seq, t, channel, value FROM samples WHERE log_id = ?1 ORDER BY seq, channel").map_err(db_err)?;
        let rows = st
            .query_map([id], |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .map_err(db_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)
    }

    pub fn delete_log(&self, id: i64) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM logs WHERE id = ?1", [id])
            .map_err(db_err)?
            == 0
        {
            return Err(Error::not_found("log", id));
        }
        Ok(())
    }

    pub fn add_report(
        &self,
        vin: Option<&str>,
        source: &str,
        simulated: bool,
        dtcs: usize,
        mil: bool,
        body: &Value,
    ) -> Result<i64> {
        self.conn
            .execute(
                "INSERT INTO reports(vin, created, source, simulated, dtcs, mil, body) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![vin, body["created"].as_i64().unwrap_or_else(now_ms), source, simulated, dtcs as i64, mil, body.to_string()],
            )
            .map_err(db_err)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn reports(&self) -> Result<Vec<ReportInfo>> {
        let mut st = self.conn.prepare("SELECT id, vin, created, source, simulated, dtcs, mil FROM reports ORDER BY created DESC, id DESC").map_err(db_err)?;
        let rows = st
            .query_map([], |r| {
                Ok(ReportInfo {
                    id: r.get(0)?,
                    vin: r.get(1)?,
                    created: r.get(2)?,
                    source: r.get(3)?,
                    simulated: r.get(4)?,
                    dtcs: r.get::<_, i64>(5)? as u64,
                    mil: r.get(6)?,
                })
            })
            .map_err(db_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)
    }

    pub fn report(&self, id: i64) -> Result<Value> {
        let body: String = self
            .conn
            .query_row("SELECT body FROM reports WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| Error::not_found("report", id))?;
        let mut v: Value =
            serde_json::from_str(&body).map_err(|e| Error::new("db", e.to_string()))?;
        v["id"] = id.into();
        Ok(v)
    }

    pub fn delete_report(&self, id: i64) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM reports WHERE id = ?1", [id])
            .map_err(db_err)?
            == 0
        {
            return Err(Error::not_found("report", id));
        }
        Ok(())
    }

    pub fn add_coding(&self, body: &Value) -> Result<i64> {
        self.conn
            .execute(
                "INSERT INTO codings(vin, created, body) VALUES(?1, ?2, ?3)",
                params![
                    body["vin"].as_str(),
                    body["created"].as_i64().unwrap_or_else(now_ms),
                    body.to_string()
                ],
            )
            .map_err(db_err)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn codings(&self) -> Result<Vec<Value>> {
        let mut st = self
            .conn
            .prepare("SELECT id FROM codings ORDER BY created DESC, id DESC")
            .map_err(db_err)?;
        let ids = st
            .query_map([], |r| r.get::<_, i64>(0))
            .map_err(db_err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db_err)?;
        ids.into_iter()
            .map(|id| {
                let b = self.coding(id)?;
                let units = b["units"].as_array().cloned().unwrap_or_default();
                let values: usize = units
                    .iter()
                    .map(|u| u["coding"].as_array().map_or(0, |c| c.len()))
                    .sum();
                Ok(serde_json::json!({
                    "id": id, "vin": b["vin"], "created": b["created"], "profile": b["profile"],
                    "complete": b["complete"], "simulated": b["simulated"], "units": units.len(), "values": values,
                }))
            })
            .collect()
    }

    pub fn coding(&self, id: i64) -> Result<Value> {
        let body: String = self
            .conn
            .query_row("SELECT body FROM codings WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| Error::not_found("coding", id))?;
        let mut v: Value =
            serde_json::from_str(&body).map_err(|e| Error::new("db", e.to_string()))?;
        v["id"] = id.into();
        Ok(v)
    }

    pub fn delete_coding(&self, id: i64) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM codings WHERE id = ?1", [id])
            .map_err(db_err)?
            == 0
        {
            return Err(Error::not_found("coding", id));
        }
        Ok(())
    }

    pub fn event(&self, vin: Option<&str>, kind: &str, detail: &Value) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO events(at, vin, kind, detail) VALUES(?1, ?2, ?3, ?4)",
                params![now_ms(), vin, kind, detail.to_string()],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn events(&self) -> Result<Vec<Value>> {
        let mut st = self
            .conn
            .prepare("SELECT at, vin, kind, detail FROM events ORDER BY id DESC LIMIT 200")
            .map_err(db_err)?;
        let rows = st
            .query_map([], |r| {
                let d: String = r.get(3)?;
                Ok(serde_json::json!({ "at": r.get::<_, i64>(0)?, "vin": r.get::<_, Option<String>>(1)?, "kind": r.get::<_, String>(2)?, "detail": serde_json::from_str::<Value>(&d).unwrap_or(Value::Null) }))
            })
            .map_err(db_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)
    }
}
