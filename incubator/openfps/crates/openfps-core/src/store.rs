use crate::analysis::{self, Bottleneck, Run};
use crate::capture::Capture;
use crate::stats::{self, Stats, Stutter};
use crate::telemetry::{Sample, SystemInfo};
use crate::{now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DB_FILE: &str = "openfps.sqlite";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub id: i64,
    pub name: String,
    pub app: String,
    pub source: String,
    pub source_detail: String,
    pub started_ms: i64,
    pub created_ms: i64,
    pub frames: u64,
    pub duration_ms: f64,
    pub avg_fps: f64,
    pub low1_fps: f64,
    pub low01_fps: f64,
    pub stutters: u64,
    pub dropped: u64,
    pub sampled: bool,
    pub synthetic: bool,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    #[serde(flatten)]
    pub summary: Summary,
    pub stats: Stats,
    pub system: Option<SystemInfo>,
    pub unavailable: BTreeMap<String, String>,
    pub telemetry_source: String,
    pub warnings: Vec<String>,
    pub frametimes: Vec<f32>,
    pub samples: Vec<Sample>,
    pub stutters_unavailable: Option<String>,
    pub stutter_list: Vec<Stutter>,
    pub bottleneck: Bottleneck,
}

pub struct Store {
    conn: Connection,
    pub path: PathBuf,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sessions (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  app TEXT NOT NULL,
  source TEXT NOT NULL,
  source_detail TEXT NOT NULL,
  started_ms INTEGER NOT NULL,
  created_ms INTEGER NOT NULL,
  frames INTEGER NOT NULL,
  duration_ms REAL NOT NULL,
  avg_fps REAL NOT NULL,
  low1_fps REAL NOT NULL,
  low01_fps REAL NOT NULL,
  stutters INTEGER NOT NULL,
  dropped INTEGER NOT NULL,
  sampled INTEGER NOT NULL,
  synthetic INTEGER NOT NULL,
  stats TEXT NOT NULL,
  system TEXT,
  unavailable TEXT NOT NULL,
  telemetry_source TEXT NOT NULL,
  warnings TEXT NOT NULL,
  notes TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS session_data (
  session_id INTEGER PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
  frametimes BLOB NOT NULL,
  samples TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS games (key TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

const SCHEMA_VERSION: i64 = 1;

fn migrate(conn: &mut Connection) -> Result<()> {
    let version = |c: &Connection| c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
    if version(conn)? >= SCHEMA_VERSION {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if version(&tx)? < SCHEMA_VERSION {
        let ids: Vec<i64> = tx
            .prepare("SELECT session_id FROM session_data")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in ids {
            let blob: Vec<u8> = tx.query_row(
                "SELECT frametimes FROM session_data WHERE session_id = ?1",
                [id],
                |r| r.get(0),
            )?;
            let ft = decode_frames(&blob);
            if ft.is_empty() {
                continue;
            }
            let s = stats::compute(&ft);
            tx.execute(
                "UPDATE sessions SET stats = ?1, stutters = ?2 WHERE id = ?3",
                params![json(&s), s.stutters as i64, id],
            )?;
        }
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()?;
    Ok(())
}

pub fn encode_frames(ft: &[f32]) -> Vec<u8> {
    ft.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn decode_frames(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

fn summary_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Summary> {
    Ok(Summary {
        id: r.get(0)?,
        name: r.get(1)?,
        app: r.get(2)?,
        source: r.get(3)?,
        source_detail: r.get(4)?,
        started_ms: r.get(5)?,
        created_ms: r.get(6)?,
        frames: r.get::<_, i64>(7)? as u64,
        duration_ms: r.get(8)?,
        avg_fps: r.get(9)?,
        low1_fps: r.get(10)?,
        low01_fps: r.get(11)?,
        stutters: r.get::<_, i64>(12)? as u64,
        dropped: r.get::<_, i64>(13)? as u64,
        sampled: r.get(14)?,
        synthetic: r.get(15)?,
        notes: r.get(16)?,
    })
}

const SUMMARY_COLS: &str = "id, name, app, source, source_detail, started_ms, created_ms, frames, duration_ms, avg_fps, low1_fps, low01_fps, stutters, dropped, sampled, synthetic, notes";

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store> {
        static SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _setup = SETUP.lock().unwrap_or_else(|e| e.into_inner());
        let mut tries = 0;
        loop {
            match Self::open_unlocked(dir) {
                Err(e) if tries < 50 && format!("{e:?}").contains("database is locked") => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                r => return r,
            }
        }
    }

    fn open_unlocked(dir: &Path) -> Result<Store> {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, &e))?;
        let path = dir.join(DB_FILE);
        let mut conn = Connection::open(&path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&mut conn)?;
        Ok(Store { conn, path })
    }

    pub fn insert(&mut self, name: &str, c: &Capture) -> Result<i64> {
        if c.frametimes.is_empty() {
            return Err(Error::new("empty", "no frames were captured"));
        }
        let s = stats::compute(&c.frametimes);
        let name = if name.trim().is_empty() {
            if c.app.is_empty() {
                "Capture".to_string()
            } else {
                c.app.clone()
            }
        } else {
            name.trim().to_string()
        };
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO sessions (name, app, source, source_detail, started_ms, created_ms, frames, duration_ms, avg_fps, low1_fps, low01_fps, stutters, dropped, sampled, synthetic, stats, system, unavailable, telemetry_source, warnings) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![
                name,
                c.app,
                c.source,
                c.source_detail,
                if c.started_ms > 0 { c.started_ms } else { now_ms() },
                now_ms(),
                s.frames as i64,
                s.duration_ms,
                s.avg_fps,
                s.low1_fps,
                s.low01_fps,
                s.stutters as i64,
                c.dropped as i64,
                c.sampled,
                c.synthetic,
                json(&s),
                c.system.as_ref().map(json),
                json(&c.unavailable),
                c.telemetry_source,
                json(&c.warnings),
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO session_data (session_id, frametimes, samples) VALUES (?1, ?2, ?3)",
            params![id, encode_frames(&c.frametimes), json(&c.samples)],
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn list(&self) -> Result<Vec<Summary>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {SUMMARY_COLS} FROM sessions ORDER BY started_ms DESC, id DESC"
        ))?;
        let rows = st.query_map([], summary_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn runs(&self) -> Result<Vec<Run>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {SUMMARY_COLS}, system FROM sessions ORDER BY started_ms, id"
        ))?;
        let rows = st.query_map([], |r| {
            Ok(Run {
                summary: summary_row(r)?,
                system: r
                    .get::<_, Option<String>>(17)?
                    .and_then(|s| serde_json::from_str(&s).ok()),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn game_names(&self) -> Result<BTreeMap<String, String>> {
        let mut st = self.conn.prepare("SELECT key, name FROM games")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_game_name(&self, key: &str, name: &str) -> Result<()> {
        let name = name.trim();
        if name.chars().count() > 200 {
            return Err(Error::invalid(
                "name",
                "the name is longer than 200 characters",
            ));
        }
        let known = self
            .runs()?
            .iter()
            .any(|r| analysis::game_key(&r.summary.app) == key);
        if !known {
            return Err(Error::not_found("game", key));
        }
        if name.is_empty() {
            self.conn
                .execute("DELETE FROM games WHERE key = ?1", [key])?;
        } else {
            self.conn.execute(
                "INSERT INTO games (key, name) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET name = excluded.name",
                params![key, name],
            )?;
        }
        Ok(())
    }

    pub fn count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))?)
    }

    pub fn get(&self, id: i64) -> Result<Session> {
        let row = self
            .conn
            .query_row(
                &format!("SELECT {SUMMARY_COLS}, stats, system, unavailable, telemetry_source, warnings FROM sessions WHERE id = ?1"),
                [id],
                |r| {
                    Ok((
                        summary_row(r)?,
                        r.get::<_, String>(17)?,
                        r.get::<_, Option<String>>(18)?,
                        r.get::<_, String>(19)?,
                        r.get::<_, String>(20)?,
                        r.get::<_, String>(21)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| Error::not_found("session", id))?;
        let (blob, samples): (Vec<u8>, String) = self.conn.query_row(
            "SELECT frametimes, samples FROM session_data WHERE session_id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let frametimes = decode_frames(&blob);
        let samples: Vec<Sample> = serde_json::from_str(&samples).unwrap_or_default();
        let stutters_unavailable = analysis::stutters_unavailable(&row.0.source);
        Ok(Session {
            stutter_list: if stutters_unavailable.is_none() {
                stats::stutter_list(&frametimes)
            } else {
                Vec::new()
            },
            stutters_unavailable,
            bottleneck: analysis::bottleneck(&row.0.source, &frametimes, &samples),
            summary: row.0,
            stats: serde_json::from_str(&row.1).unwrap_or_else(|_| stats::compute(&frametimes)),
            system: row.2.and_then(|s| serde_json::from_str(&s).ok()),
            unavailable: serde_json::from_str(&row.3).unwrap_or_default(),
            telemetry_source: row.4,
            warnings: serde_json::from_str(&row.5).unwrap_or_default(),
            samples,
            frametimes,
        })
    }

    pub fn update(&self, id: i64, name: Option<&str>, notes: Option<&str>) -> Result<Summary> {
        if let Some(n) = name {
            let n = n.trim();
            if n.is_empty() {
                return Err(Error::required("name"));
            }
            if n.chars().count() > 200 {
                return Err(Error::invalid(
                    "name",
                    "the name is longer than 200 characters",
                ));
            }
            self.conn.execute(
                "UPDATE sessions SET name = ?1 WHERE id = ?2",
                params![n, id],
            )?;
        }
        if let Some(n) = notes {
            if n.chars().count() > 10_000 {
                return Err(Error::invalid(
                    "notes",
                    "the notes are longer than 10000 characters",
                ));
            }
            self.conn.execute(
                "UPDATE sessions SET notes = ?1 WHERE id = ?2",
                params![n, id],
            )?;
        }
        self.summary(id)
    }

    pub fn summary(&self, id: i64) -> Result<Summary> {
        self.conn
            .query_row(
                &format!("SELECT {SUMMARY_COLS} FROM sessions WHERE id = ?1"),
                [id],
                summary_row,
            )
            .optional()?
            .ok_or_else(|| Error::not_found("session", id))
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let n = self
            .conn
            .execute("DELETE FROM sessions WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(Error::not_found("session", id));
        }
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<Value>> {
        let v: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(v.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn set_setting(&self, key: &str, v: &Value) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, v.to_string()],
        )?;
        Ok(())
    }
}
