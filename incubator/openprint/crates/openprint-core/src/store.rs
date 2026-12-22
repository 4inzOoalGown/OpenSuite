use crate::cost::Cost;
use crate::gcode::Meta;
use crate::preview::{Thumb, ThumbView};
use crate::printer::{FirmwareLimits, Status};
use crate::{now_ms, Error, Result};
use base64::Engine;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DB_FILE: &str = "openprint.sqlite";
const VERSION: i64 = 2;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS kv (k TEXT PRIMARY KEY, v TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS profiles (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, nozzle_max REAL NOT NULL, bed_max REAL NOT NULL, chamber_max REAL,
  nozzle_confirm REAL NOT NULL, bed_confirm REAL NOT NULL, nozzle_diameter REAL NOT NULL, notes TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS printers (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, url TEXT NOT NULL, profile_id INTEGER NOT NULL,
  auth TEXT NOT NULL, user TEXT, secret_in TEXT, auto_start INTEGER NOT NULL DEFAULT 0, spool_id INTEGER,
  print_s REAL NOT NULL DEFAULT 0, filament_mm REAL NOT NULL DEFAULT 0, created INTEGER NOT NULL, notes TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS spools (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, material TEXT NOT NULL, colour TEXT NOT NULL, vendor TEXT NOT NULL,
  diameter REAL NOT NULL, density REAL NOT NULL, total_g REAL NOT NULL, remaining_g REAL NOT NULL,
  created INTEGER NOT NULL, notes TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS jobs (
  id INTEGER PRIMARY KEY, path TEXT NOT NULL, name TEXT NOT NULL, sha256 TEXT NOT NULL, bytes INTEGER NOT NULL,
  printer_id INTEGER, state TEXT NOT NULL, position INTEGER NOT NULL, override_sha TEXT, override_findings INTEGER NOT NULL DEFAULT 0,
  meta TEXT NOT NULL, created INTEGER NOT NULL, started INTEGER, history_id INTEGER, error TEXT);
CREATE TABLE IF NOT EXISTS history (
  id INTEGER PRIMARY KEY, printer_id INTEGER NOT NULL, printer_name TEXT NOT NULL, file TEXT NOT NULL, job_id INTEGER,
  source TEXT NOT NULL, started INTEGER NOT NULL, ended INTEGER, state TEXT NOT NULL, duration_s REAL, filament_g REAL,
  filament_source TEXT, spool_id INTEGER, overridden INTEGER NOT NULL DEFAULT 0, message TEXT);
CREATE TABLE IF NOT EXISTS tasks (
  id INTEGER PRIMARY KEY, printer_id INTEGER NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL, interval_h REAL, interval_m REAL,
  done_print_s REAL NOT NULL DEFAULT 0, done_filament_mm REAL NOT NULL DEFAULT 0, done_at INTEGER NOT NULL, notes TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS task_log (
  id INTEGER PRIMARY KEY, task_id INTEGER NOT NULL, printer_id INTEGER NOT NULL, at INTEGER NOT NULL, print_s REAL NOT NULL,
  filament_mm REAL NOT NULL, note TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, printer_id INTEGER NOT NULL, printer_name TEXT NOT NULL, kind TEXT NOT NULL,
  file TEXT, history_id INTEGER, read INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS temps (printer_id INTEGER NOT NULL, at INTEGER NOT NULL, data TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS temps_p ON temps(printer_id, at);
CREATE TABLE IF NOT EXISTS pstate (
  printer_id INTEGER PRIMARY KEY, state TEXT NOT NULL, file TEXT, progress REAL, history_id INTEGER, dismissed_job INTEGER,
  fw_limits TEXT, status TEXT, updated INTEGER NOT NULL);
"#;

const TO_V2: &str = r#"
ALTER TABLE spools ADD COLUMN price REAL;
ALTER TABLE printers ADD COLUMN avg_w REAL;
ALTER TABLE printers ADD COLUMN wear_h REAL;
ALTER TABLE history ADD COLUMN sha256 TEXT;
ALTER TABLE history ADD COLUMN meta TEXT;
ALTER TABLE history ADD COLUMN material TEXT;
ALTER TABLE history ADD COLUMN cost TEXT;
CREATE TABLE previews (sha256 TEXT PRIMARY KEY, mime TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, data BLOB NOT NULL);
UPDATE history SET (sha256, meta) = (SELECT j.sha256, j.meta FROM jobs j WHERE j.history_id = history.id);
UPDATE history SET material = COALESCE(
  (SELECT s.material FROM spools s WHERE s.id = history.spool_id AND s.created <= COALESCE(history.ended, history.started)),
  CASE WHEN json_valid(meta) THEN substr(json_extract(meta, '$.material'), 1, 40) END)
  WHERE state != 'printing';
"#;

pub fn open(data: &Path) -> Result<Connection> {
    static SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _setup = SETUP.lock().unwrap_or_else(|e| e.into_inner());
    let mut tries = 0;
    loop {
        match open_unlocked(data) {
            Err(e) if tries < 50 && format!("{e:?}").contains("database is locked") => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            r => return r,
        }
    }
}

fn open_unlocked(data: &Path) -> Result<Connection> {
    std::fs::create_dir_all(data).map_err(|e| Error::io(data, &e))?;
    let p = data.join(DB_FILE);
    let c = Connection::open(&p)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    let v: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if v > VERSION {
        return Err(
            Error::new("db_newer", "the database was written by a newer OpenPrint")
                .with("path", p.display().to_string()),
        );
    }
    if v < VERSION {
        migrate(&c)?;
    }
    Ok(c)
}

fn migrate(c: &Connection) -> Result<()> {
    let tx = rusqlite::Transaction::new_unchecked(c, rusqlite::TransactionBehavior::Immediate)?;
    let v: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if v < VERSION {
        tx.execute_batch(SCHEMA)?;
        if v < 1 {
            seed(&tx)?;
        }
        tx.execute_batch(TO_V2)?;
        tx.pragma_update(None, "user_version", VERSION)?;
    }
    tx.commit()?;
    Ok(())
}

fn seed(c: &Connection) -> Result<()> {
    let n: i64 = c.query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))?;
    if n == 0 {
        c.execute(
            "INSERT INTO profiles (name, nozzle_max, bed_max, chamber_max, nozzle_confirm, bed_confirm, nozzle_diameter, notes)
             VALUES ('Generic FDM', 260, 100, NULL, 240, 90, 0.4, '')",
            [],
        )?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Settings {
    pub poll_s: u32,
    pub notify_finished: bool,
    pub notify_failed: bool,
    pub notify_paused: bool,
    pub discovery: bool,
    pub temp_minutes: u32,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub kwh_price: Option<f64>,
}

fn default_currency() -> String {
    "CHF".into()
}

impl Settings {
    pub fn defaults() -> Settings {
        Settings {
            poll_s: 3,
            notify_finished: true,
            notify_failed: true,
            notify_paused: true,
            discovery: false,
            temp_minutes: 30,
            currency: default_currency(),
            kwh_price: None,
        }
    }
}

pub fn settings(c: &Connection) -> Result<Settings> {
    let v: Option<String> = c
        .query_row("SELECT v FROM kv WHERE k = 'settings'", [], |r| r.get(0))
        .optional()?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(Settings::defaults))
}

pub fn save_settings(c: &Connection, s: &Settings) -> Result<()> {
    c.execute(
        "INSERT INTO kv (k, v) VALUES ('settings', ?1) ON CONFLICT(k) DO UPDATE SET v = excluded.v",
        [serde_json::to_string(s).unwrap_or_default()],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    pub nozzle_max: f64,
    pub bed_max: f64,
    pub chamber_max: Option<f64>,
    pub nozzle_confirm: f64,
    pub bed_confirm: f64,
    pub nozzle_diameter: f64,
    #[serde(default)]
    pub notes: String,
}

fn profile_row(r: &Row) -> rusqlite::Result<Profile> {
    Ok(Profile {
        id: r.get(0)?,
        name: r.get(1)?,
        nozzle_max: r.get(2)?,
        bed_max: r.get(3)?,
        chamber_max: r.get(4)?,
        nozzle_confirm: r.get(5)?,
        bed_confirm: r.get(6)?,
        nozzle_diameter: r.get(7)?,
        notes: r.get(8)?,
    })
}

const PROFILE_COLS: &str =
    "id, name, nozzle_max, bed_max, chamber_max, nozzle_confirm, bed_confirm, nozzle_diameter, notes";

pub fn profiles(c: &Connection) -> Result<Vec<Profile>> {
    let mut s = c.prepare(&format!(
        "SELECT {PROFILE_COLS} FROM profiles ORDER BY name, id"
    ))?;
    let v = s
        .query_map([], profile_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

pub fn profile(c: &Connection, id: i64) -> Result<Profile> {
    c.query_row(
        &format!("SELECT {PROFILE_COLS} FROM profiles WHERE id = ?1"),
        [id],
        profile_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("profile", id))
}

pub fn save_profile(c: &Connection, p: &Profile) -> Result<i64> {
    if p.id > 0 {
        let n = c.execute(
            "UPDATE profiles SET name=?2, nozzle_max=?3, bed_max=?4, chamber_max=?5, nozzle_confirm=?6, bed_confirm=?7, nozzle_diameter=?8, notes=?9 WHERE id=?1",
            params![p.id, p.name, p.nozzle_max, p.bed_max, p.chamber_max, p.nozzle_confirm, p.bed_confirm, p.nozzle_diameter, p.notes],
        )?;
        if n == 0 {
            return Err(Error::not_found("profile", p.id));
        }
        Ok(p.id)
    } else {
        c.execute(
            "INSERT INTO profiles (name, nozzle_max, bed_max, chamber_max, nozzle_confirm, bed_confirm, nozzle_diameter, notes) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![p.name, p.nozzle_max, p.bed_max, p.chamber_max, p.nozzle_confirm, p.bed_confirm, p.nozzle_diameter, p.notes],
        )?;
        Ok(c.last_insert_rowid())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Printer {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub url: String,
    pub profile_id: i64,
    pub auth: String,
    pub user: Option<String>,
    pub secret_in: Option<String>,
    pub auto_start: bool,
    pub spool_id: Option<i64>,
    pub print_s: f64,
    pub filament_mm: f64,
    pub created: i64,
    pub notes: String,
    pub avg_w: Option<f64>,
    pub wear_h: Option<f64>,
}

const PRINTER_COLS: &str = "id, name, kind, url, profile_id, auth, user, secret_in, auto_start, spool_id, print_s, filament_mm, created, notes, avg_w, wear_h";

fn printer_row(r: &Row) -> rusqlite::Result<Printer> {
    Ok(Printer {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        url: r.get(3)?,
        profile_id: r.get(4)?,
        auth: r.get(5)?,
        user: r.get(6)?,
        secret_in: r.get(7)?,
        auto_start: r.get(8)?,
        spool_id: r.get(9)?,
        print_s: r.get(10)?,
        filament_mm: r.get(11)?,
        created: r.get(12)?,
        notes: r.get(13)?,
        avg_w: r.get(14)?,
        wear_h: r.get(15)?,
    })
}

pub fn printers(c: &Connection) -> Result<Vec<Printer>> {
    let mut s = c.prepare(&format!(
        "SELECT {PRINTER_COLS} FROM printers ORDER BY name COLLATE NOCASE, id"
    ))?;
    let v = s
        .query_map([], printer_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

pub fn printer(c: &Connection, id: i64) -> Result<Printer> {
    c.query_row(
        &format!("SELECT {PRINTER_COLS} FROM printers WHERE id = ?1"),
        [id],
        printer_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("printer", id))
}

pub fn insert_printer(c: &Connection, p: &Printer) -> Result<i64> {
    c.execute(
        "INSERT INTO printers (name, kind, url, profile_id, auth, user, secret_in, auto_start, spool_id, print_s, filament_mm, created, notes, avg_w, wear_h)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,0,0,?10,?11,?12,?13)",
        params![p.name, p.kind, p.url, p.profile_id, p.auth, p.user, p.secret_in, p.auto_start, p.spool_id, now_ms(), p.notes, p.avg_w, p.wear_h],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn update_printer(c: &Connection, p: &Printer) -> Result<()> {
    c.execute(
        "UPDATE printers SET name=?2, kind=?3, url=?4, profile_id=?5, auth=?6, user=?7, secret_in=?8, auto_start=?9, spool_id=?10, notes=?11, avg_w=?12, wear_h=?13 WHERE id=?1",
        params![p.id, p.name, p.kind, p.url, p.profile_id, p.auth, p.user, p.secret_in, p.auto_start, p.spool_id, p.notes, p.avg_w, p.wear_h],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Spool {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    pub material: String,
    pub colour: String,
    #[serde(default)]
    pub vendor: String,
    pub diameter: f64,
    pub density: f64,
    pub total_g: f64,
    pub remaining_g: f64,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub price: Option<f64>,
}

impl Spool {
    pub fn price_g(&self) -> Option<f64> {
        self.price
            .filter(|_| self.total_g > 0.0)
            .map(|p| p / self.total_g)
    }
}

const SPOOL_COLS: &str =
    "id, name, material, colour, vendor, diameter, density, total_g, remaining_g, created, notes, price";

fn spool_row(r: &Row) -> rusqlite::Result<Spool> {
    Ok(Spool {
        id: r.get(0)?,
        name: r.get(1)?,
        material: r.get(2)?,
        colour: r.get(3)?,
        vendor: r.get(4)?,
        diameter: r.get(5)?,
        density: r.get(6)?,
        total_g: r.get(7)?,
        remaining_g: r.get(8)?,
        created: r.get(9)?,
        notes: r.get(10)?,
        price: r.get(11)?,
    })
}

pub fn spools(c: &Connection) -> Result<Vec<Spool>> {
    let mut s = c.prepare(&format!(
        "SELECT {SPOOL_COLS} FROM spools ORDER BY material, name, id"
    ))?;
    let v = s
        .query_map([], spool_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

pub fn spool(c: &Connection, id: i64) -> Result<Spool> {
    c.query_row(
        &format!("SELECT {SPOOL_COLS} FROM spools WHERE id = ?1"),
        [id],
        spool_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("spool", id))
}

pub fn save_spool(c: &Connection, s: &Spool) -> Result<i64> {
    if s.id > 0 {
        let n = c.execute(
            "UPDATE spools SET name=?2, material=?3, colour=?4, vendor=?5, diameter=?6, density=?7, total_g=?8, remaining_g=?9, notes=?10, price=?11 WHERE id=?1",
            params![s.id, s.name, s.material, s.colour, s.vendor, s.diameter, s.density, s.total_g, s.remaining_g, s.notes, s.price],
        )?;
        if n == 0 {
            return Err(Error::not_found("spool", s.id));
        }
        Ok(s.id)
    } else {
        c.execute(
            "INSERT INTO spools (name, material, colour, vendor, diameter, density, total_g, remaining_g, created, notes, price) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![s.name, s.material, s.colour, s.vendor, s.diameter, s.density, s.total_g, s.remaining_g, now_ms(), s.notes, s.price],
        )?;
        Ok(c.last_insert_rowid())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub sha256: String,
    pub bytes: i64,
    pub printer_id: Option<i64>,
    pub state: String,
    pub position: i64,
    pub override_sha: Option<String>,
    pub override_findings: i64,
    pub meta: Meta,
    pub created: i64,
    pub started: Option<i64>,
    pub history_id: Option<i64>,
    pub error: Option<String>,
}

const JOB_COLS: &str = "id, path, name, sha256, bytes, printer_id, state, position, override_sha, override_findings, meta, created, started, history_id, error";

fn job_row(r: &Row) -> rusqlite::Result<Job> {
    let meta: String = r.get(10)?;
    Ok(Job {
        id: r.get(0)?,
        path: r.get(1)?,
        name: r.get(2)?,
        sha256: r.get(3)?,
        bytes: r.get(4)?,
        printer_id: r.get(5)?,
        state: r.get(6)?,
        position: r.get(7)?,
        override_sha: r.get(8)?,
        override_findings: r.get(9)?,
        meta: serde_json::from_str(&meta).unwrap_or_default(),
        created: r.get(11)?,
        started: r.get(12)?,
        history_id: r.get(13)?,
        error: r.get(14)?,
    })
}

pub fn jobs(c: &Connection) -> Result<Vec<Job>> {
    let mut s = c.prepare(&format!(
        "SELECT {JOB_COLS} FROM jobs ORDER BY CASE state WHEN 'printing' THEN 0 WHEN 'queued' THEN 1 ELSE 2 END, position, id"
    ))?;
    let v = s.query_map([], job_row)?.collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

pub fn job(c: &Connection, id: i64) -> Result<Job> {
    c.query_row(
        &format!("SELECT {JOB_COLS} FROM jobs WHERE id = ?1"),
        [id],
        job_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("job", id))
}

pub fn insert_job(c: &Connection, j: &Job) -> Result<i64> {
    let pos: i64 = c.query_row("SELECT COALESCE(MAX(position), 0) + 1 FROM jobs", [], |r| {
        r.get(0)
    })?;
    c.execute(
        "INSERT INTO jobs (path, name, sha256, bytes, printer_id, state, position, override_sha, override_findings, meta, created)
         VALUES (?1,?2,?3,?4,?5,'queued',?6,?7,?8,?9,?10)",
        params![j.path, j.name, j.sha256, j.bytes, j.printer_id, pos, j.override_sha, j.override_findings,
            serde_json::to_string(&j.meta).unwrap_or_default(), now_ms()],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn save_preview(c: &Connection, sha: &str, t: &Thumb) -> Result<()> {
    c.execute(
        "INSERT OR IGNORE INTO previews (sha256, mime, width, height, data) VALUES (?1,?2,?3,?4,?5)",
        params![sha, t.mime, t.width, t.height, t.data],
    )?;
    Ok(())
}

pub fn preview(c: &Connection, sha: &str) -> Result<Option<ThumbView>> {
    Ok(c.query_row(
        "SELECT mime, width, height, data FROM previews WHERE sha256 = ?1",
        [sha],
        |r| {
            let data: Vec<u8> = r.get(3)?;
            Ok(ThumbView {
                mime: r.get(0)?,
                width: r.get(1)?,
                height: r.get(2)?,
                data: base64::engine::general_purpose::STANDARD.encode(data),
            })
        },
    )
    .optional()?)
}

pub fn drop_unused_previews(c: &Connection) -> Result<()> {
    c.execute(
        "DELETE FROM previews WHERE NOT EXISTS (SELECT 1 FROM jobs j WHERE j.sha256 = previews.sha256)
           AND NOT EXISTS (SELECT 1 FROM history h WHERE h.sha256 = previews.sha256)",
        [],
    )?;
    Ok(())
}

pub fn next_job(c: &Connection, printer_id: i64) -> Result<Option<Job>> {
    Ok(c.query_row(
        &format!("SELECT {JOB_COLS} FROM jobs WHERE state = 'queued' AND (printer_id = ?1 OR printer_id IS NULL) ORDER BY position, id LIMIT 1"),
        [printer_id],
        job_row,
    )
    .optional()?)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct History {
    pub id: i64,
    pub printer_id: i64,
    pub printer_name: String,
    pub file: String,
    pub job_id: Option<i64>,
    pub source: String,
    pub started: i64,
    pub ended: Option<i64>,
    pub state: String,
    pub duration_s: Option<f64>,
    pub filament_g: Option<f64>,
    pub filament_source: Option<String>,
    pub spool_id: Option<i64>,
    pub overridden: bool,
    pub message: Option<String>,
    pub sha256: Option<String>,
    pub meta: Option<Meta>,
    pub material: Option<String>,
    pub cost: Option<Cost>,
}

const HISTORY_COLS: &str = "id, printer_id, printer_name, file, job_id, source, started, ended, state, duration_s, filament_g, filament_source, spool_id, overridden, message, sha256, meta, material, cost";

fn history_row(r: &Row) -> rusqlite::Result<History> {
    let meta: Option<String> = r.get(16)?;
    let cost: Option<String> = r.get(18)?;
    Ok(History {
        id: r.get(0)?,
        printer_id: r.get(1)?,
        printer_name: r.get(2)?,
        file: r.get(3)?,
        job_id: r.get(4)?,
        source: r.get(5)?,
        started: r.get(6)?,
        ended: r.get(7)?,
        state: r.get(8)?,
        duration_s: r.get(9)?,
        filament_g: r.get(10)?,
        filament_source: r.get(11)?,
        spool_id: r.get(12)?,
        overridden: r.get(13)?,
        message: r.get(14)?,
        sha256: r.get(15)?,
        meta: meta.and_then(|s| serde_json::from_str(&s).ok()),
        material: r.get(17)?,
        cost: cost.and_then(|s| serde_json::from_str(&s).ok()),
    })
}

pub fn history(c: &Connection, printer_id: Option<i64>, limit: i64) -> Result<Vec<History>> {
    let mut s = c.prepare(&format!(
        "SELECT {HISTORY_COLS} FROM history WHERE (?1 IS NULL OR printer_id = ?1) ORDER BY started DESC, id DESC LIMIT ?2"
    ))?;
    let v = s
        .query_map(params![printer_id, limit], history_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

pub fn history_item(c: &Connection, id: i64) -> Result<History> {
    c.query_row(
        &format!("SELECT {HISTORY_COLS} FROM history WHERE id = ?1"),
        [id],
        history_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("history", id))
}

pub fn insert_history(c: &Connection, h: &History) -> Result<i64> {
    c.execute(
        "INSERT INTO history (printer_id, printer_name, file, job_id, source, started, state, spool_id, overridden, sha256, meta)
         VALUES (?1,?2,?3,?4,?5,?6,'printing',?7,?8,?9,?10)",
        params![h.printer_id, h.printer_name, h.file, h.job_id, h.source, h.started, h.spool_id, h.overridden, h.sha256,
            h.meta.as_ref().and_then(|m| serde_json::to_string(m).ok())],
    )?;
    Ok(c.last_insert_rowid())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    #[serde(default)]
    pub id: i64,
    pub printer_id: i64,
    pub name: String,
    pub kind: String,
    pub interval_h: Option<f64>,
    pub interval_m: Option<f64>,
    #[serde(default)]
    pub done_print_s: f64,
    #[serde(default)]
    pub done_filament_mm: f64,
    #[serde(default)]
    pub done_at: i64,
    #[serde(default)]
    pub notes: String,
}

const TASK_COLS: &str =
    "id, printer_id, name, kind, interval_h, interval_m, done_print_s, done_filament_mm, done_at, notes";

fn task_row(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        printer_id: r.get(1)?,
        name: r.get(2)?,
        kind: r.get(3)?,
        interval_h: r.get(4)?,
        interval_m: r.get(5)?,
        done_print_s: r.get(6)?,
        done_filament_mm: r.get(7)?,
        done_at: r.get(8)?,
        notes: r.get(9)?,
    })
}

pub fn tasks(c: &Connection) -> Result<Vec<Task>> {
    let mut s = c.prepare(&format!(
        "SELECT {TASK_COLS} FROM tasks ORDER BY printer_id, id"
    ))?;
    let v = s
        .query_map([], task_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

pub fn task(c: &Connection, id: i64) -> Result<Task> {
    c.query_row(
        &format!("SELECT {TASK_COLS} FROM tasks WHERE id = ?1"),
        [id],
        task_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("task", id))
}

pub fn save_task(c: &Connection, t: &Task) -> Result<i64> {
    if t.id > 0 {
        let n = c.execute(
            "UPDATE tasks SET name=?2, kind=?3, interval_h=?4, interval_m=?5, notes=?6 WHERE id=?1",
            params![t.id, t.name, t.kind, t.interval_h, t.interval_m, t.notes],
        )?;
        if n == 0 {
            return Err(Error::not_found("task", t.id));
        }
        Ok(t.id)
    } else {
        c.execute(
            "INSERT INTO tasks (printer_id, name, kind, interval_h, interval_m, done_print_s, done_filament_mm, done_at, notes) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![t.printer_id, t.name, t.kind, t.interval_h, t.interval_m, t.done_print_s, t.done_filament_mm, now_ms(), t.notes],
        )?;
        Ok(c.last_insert_rowid())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Event {
    pub id: i64,
    pub at: i64,
    pub printer_id: i64,
    pub printer_name: String,
    pub kind: String,
    pub file: Option<String>,
    pub history_id: Option<i64>,
    pub read: bool,
}

pub fn add_event(
    c: &Connection,
    p: &Printer,
    kind: &str,
    file: Option<&str>,
    history_id: Option<i64>,
) -> Result<Event> {
    let at = now_ms();
    c.execute(
        "INSERT INTO events (at, printer_id, printer_name, kind, file, history_id) VALUES (?1,?2,?3,?4,?5,?6)",
        params![at, p.id, p.name, kind, file, history_id],
    )?;
    Ok(Event {
        id: c.last_insert_rowid(),
        at,
        printer_id: p.id,
        printer_name: p.name.clone(),
        kind: kind.into(),
        file: file.map(str::to_string),
        history_id,
        read: false,
    })
}

pub fn events(c: &Connection, limit: i64) -> Result<Vec<Event>> {
    let mut s = c.prepare(
        "SELECT id, at, printer_id, printer_name, kind, file, history_id, read FROM events ORDER BY id DESC LIMIT ?1",
    )?;
    let v = s
        .query_map([limit], |r| {
            Ok(Event {
                id: r.get(0)?,
                at: r.get(1)?,
                printer_id: r.get(2)?,
                printer_name: r.get(3)?,
                kind: r.get(4)?,
                file: r.get(5)?,
                history_id: r.get(6)?,
                read: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

#[derive(Debug, Clone, Default)]
pub struct PState {
    pub state: String,
    pub file: Option<String>,
    pub progress: Option<f64>,
    pub history_id: Option<i64>,
    pub dismissed_job: Option<i64>,
    pub fw_limits: Option<FirmwareLimits>,
    pub status: Option<Status>,
    pub updated: i64,
}

pub fn pstate(c: &Connection, printer_id: i64) -> Result<Option<PState>> {
    Ok(c.query_row(
        "SELECT state, file, progress, history_id, dismissed_job, fw_limits, status, updated FROM pstate WHERE printer_id = ?1",
        [printer_id],
        |r| {
            let fw: Option<String> = r.get(5)?;
            let st: Option<String> = r.get(6)?;
            Ok(PState {
                state: r.get(0)?,
                file: r.get(1)?,
                progress: r.get(2)?,
                history_id: r.get(3)?,
                dismissed_job: r.get(4)?,
                fw_limits: fw.and_then(|s| serde_json::from_str(&s).ok()),
                status: st.and_then(|s| serde_json::from_str(&s).ok()),
                updated: r.get(7)?,
            })
        },
    )
    .optional()?)
}

pub fn save_pstate(c: &Connection, printer_id: i64, s: &PState) -> Result<()> {
    c.execute(
        "INSERT INTO pstate (printer_id, state, file, progress, history_id, dismissed_job, fw_limits, status, updated)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(printer_id) DO UPDATE SET state=excluded.state, file=excluded.file, progress=excluded.progress,
           history_id=excluded.history_id, dismissed_job=excluded.dismissed_job, fw_limits=excluded.fw_limits,
           status=excluded.status, updated=excluded.updated",
        params![
            printer_id, s.state, s.file, s.progress, s.history_id, s.dismissed_job,
            s.fw_limits.as_ref().and_then(|f| serde_json::to_string(f).ok()),
            s.status.as_ref().and_then(|f| serde_json::to_string(f).ok()),
            s.updated
        ],
    )?;
    Ok(())
}
