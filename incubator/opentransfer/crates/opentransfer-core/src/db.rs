use crate::{now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub const DB_FILE: &str = "opentransfer.db";
pub const DEFAULT_PORT: u16 = 47231;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS peers (
  fingerprint TEXT PRIMARY KEY, name TEXT NOT NULL, address TEXT NOT NULL,
  paired_at INTEGER NOT NULL, last_seen INTEGER);
CREATE TABLE IF NOT EXISTS transfers (
  id TEXT PRIMARY KEY, direction TEXT NOT NULL, peer_fp TEXT NOT NULL, peer_name TEXT NOT NULL,
  status TEXT NOT NULL, files TEXT NOT NULL, file_count INTEGER NOT NULL, total_bytes INTEGER NOT NULL,
  done_bytes INTEGER NOT NULL, dest TEXT, started INTEGER NOT NULL, finished INTEGER, error TEXT);
CREATE INDEX IF NOT EXISTS transfers_started ON transfers(started);
CREATE TABLE IF NOT EXISTS resume (
  key TEXT PRIMARY KEY, peer_fp TEXT NOT NULL, rel TEXT NOT NULL, size INTEGER NOT NULL, hash TEXT NOT NULL,
  part_path TEXT NOT NULL, final_path TEXT NOT NULL, top_dest TEXT NOT NULL, done INTEGER NOT NULL, updated INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, kind TEXT NOT NULL, peer TEXT, detail TEXT NOT NULL);
";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub device_name: String,
    pub download_dir: String,
    pub listen_addr: String,
    pub port: u16,
    pub discovery: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Peer {
    pub fingerprint: String,
    pub name: String,
    pub address: String,
    pub paired_at: i64,
    pub last_seen: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileRec {
    pub path: String,
    pub size: u64,
    pub hash: String,
    pub status: String,
    #[serde(default)]
    pub dest: Option<String>,
    #[serde(default)]
    pub offset: u64,
    #[serde(default)]
    pub received_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransferRec {
    pub id: String,
    pub kind: String,
    pub direction: String,
    pub peer_fp: String,
    pub peer_name: String,
    pub status: String,
    pub files: Vec<FileRec>,
    pub file_count: u64,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub dest: Option<String>,
    pub started: i64,
    pub finished: Option<i64>,
    pub error: Option<Value>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Event {
    pub id: i64,
    pub ts: i64,
    pub kind: String,
    pub peer: Option<String>,
    pub detail: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resume {
    pub key: String,
    pub part_path: PathBuf,
    pub final_path: PathBuf,
    pub top_dest: PathBuf,
    pub done: bool,
}

pub struct Db {
    conn: Mutex<Connection>,
    pub path: PathBuf,
}

pub fn default_download_dir() -> String {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Downloads")
        .join("OpenTransfer")
        .display()
        .to_string()
}

fn default_name() -> String {
    let n = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_default();
    if n.is_empty() {
        "OpenTransfer device".into()
    } else {
        n
    }
}

fn migrate(conn: &Connection) -> Result<()> {
    let has_kind = |c: &Connection| {
        c.prepare("SELECT 1 FROM pragma_table_info('transfers') WHERE name = 'kind'")?
            .exists([])
    };
    if has_kind(conn)? {
        return Ok(());
    }
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let r = has_kind(conn).and_then(|done| {
        if done {
            return Ok(());
        }
        conn.execute_batch("ALTER TABLE transfers ADD COLUMN kind TEXT NOT NULL DEFAULT 'files'")
    });
    conn.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
    Ok(r?)
}

impl Db {
    pub fn open(dir: &Path) -> Result<Db> {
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

    fn open_unlocked(dir: &Path) -> Result<Db> {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, &e))?;
        let path = dir.join(DB_FILE);
        let conn = Connection::open(&path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        conn.execute(
            "UPDATE transfers SET status = 'interrupted', finished = ?1 WHERE status IN ('waiting', 'hashing', 'connecting', 'running', 'pending')",
            params![now_ms()],
        )?;
        Ok(Db {
            conn: Mutex::new(conn),
            path,
        })
    }

    fn c(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .c()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.c().execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings> {
        Ok(Settings {
            device_name: self.get("device_name")?.unwrap_or_else(default_name),
            download_dir: self
                .get("download_dir")?
                .unwrap_or_else(default_download_dir),
            listen_addr: self.get("listen_addr")?.unwrap_or_else(|| "0.0.0.0".into()),
            port: self
                .get("port")?
                .and_then(|p| p.parse().ok())
                .unwrap_or(DEFAULT_PORT),
            discovery: self.get("discovery")?.as_deref() == Some("1"),
        })
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.set("device_name", &s.device_name)?;
        self.set("download_dir", &s.download_dir)?;
        self.set("listen_addr", &s.listen_addr)?;
        self.set("port", &s.port.to_string())?;
        self.set("discovery", if s.discovery { "1" } else { "0" })
    }

    pub fn peers(&self) -> Result<Vec<Peer>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT fingerprint, name, address, paired_at, last_seen FROM peers ORDER BY name COLLATE NOCASE",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Peer {
                fingerprint: r.get(0)?,
                name: r.get(1)?,
                address: r.get(2)?,
                paired_at: r.get(3)?,
                last_seen: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn peer(&self, fp: &str) -> Result<Option<Peer>> {
        Ok(self.peers()?.into_iter().find(|p| p.fingerprint == fp))
    }

    pub fn add_peer(&self, p: &Peer) -> Result<()> {
        self.c().execute(
            "INSERT INTO peers(fingerprint, name, address, paired_at, last_seen) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(fingerprint) DO UPDATE SET name = excluded.name, address = excluded.address, paired_at = excluded.paired_at",
            params![p.fingerprint, p.name, p.address, p.paired_at, p.last_seen],
        )?;
        Ok(())
    }

    pub fn update_peer(&self, fp: &str, name: Option<&str>, address: Option<&str>) -> Result<bool> {
        let c = self.c();
        let mut n = 0;
        if let Some(v) = name {
            n = c.execute(
                "UPDATE peers SET name = ?2 WHERE fingerprint = ?1",
                params![fp, v],
            )?;
        }
        if let Some(v) = address {
            n = c.execute(
                "UPDATE peers SET address = ?2 WHERE fingerprint = ?1",
                params![fp, v],
            )?;
        }
        Ok(n > 0)
    }

    pub fn touch_peer(&self, fp: &str) -> Result<()> {
        self.c().execute(
            "UPDATE peers SET last_seen = ?2 WHERE fingerprint = ?1",
            params![fp, now_ms()],
        )?;
        Ok(())
    }

    pub fn remove_peer(&self, fp: &str) -> Result<bool> {
        let c = self.c();
        c.execute("DELETE FROM resume WHERE peer_fp = ?1 AND done = 1", [fp])?;
        Ok(c.execute("DELETE FROM peers WHERE fingerprint = ?1", [fp])? > 0)
    }

    pub fn save_transfer(&self, t: &TransferRec) -> Result<()> {
        self.c().execute(
            "INSERT INTO transfers(id, direction, peer_fp, peer_name, status, files, file_count, total_bytes, done_bytes, dest, started, finished, error, kind)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(id) DO UPDATE SET status = excluded.status, files = excluded.files, done_bytes = excluded.done_bytes,
               dest = excluded.dest, finished = excluded.finished, error = excluded.error",
            params![
                t.id,
                t.direction,
                t.peer_fp,
                t.peer_name,
                t.status,
                serde_json::to_string(&t.files).unwrap_or_default(),
                t.file_count as i64,
                t.total_bytes as i64,
                t.done_bytes as i64,
                t.dest,
                t.started,
                t.finished,
                t.error.as_ref().map(|e| e.to_string()),
                t.kind,
            ],
        )?;
        Ok(())
    }

    pub fn transfers(&self, limit: usize) -> Result<Vec<TransferRec>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT id, direction, peer_fp, peer_name, status, files, file_count, total_bytes, done_bytes, dest, started, finished, error, kind
             FROM transfers ORDER BY started DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| {
            let files: String = r.get(5)?;
            let err: Option<String> = r.get(12)?;
            Ok(TransferRec {
                id: r.get(0)?,
                kind: r.get(13)?,
                direction: r.get(1)?,
                peer_fp: r.get(2)?,
                peer_name: r.get(3)?,
                status: r.get(4)?,
                files: serde_json::from_str(&files).unwrap_or_default(),
                file_count: r.get::<_, i64>(6)? as u64,
                total_bytes: r.get::<_, i64>(7)? as u64,
                done_bytes: r.get::<_, i64>(8)? as u64,
                dest: r.get(9)?,
                started: r.get(10)?,
                finished: r.get(11)?,
                error: err.and_then(|e| serde_json::from_str(&e).ok()),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn set_dest(&self, id: &str, dest: &str) -> Result<()> {
        self.c().execute(
            "UPDATE transfers SET dest = ?2 WHERE id = ?1",
            params![id, dest],
        )?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<usize> {
        Ok(self.c().execute(
            "DELETE FROM transfers WHERE status NOT IN ('waiting', 'hashing', 'connecting', 'running', 'pending')",
            [],
        )?)
    }

    pub fn log(&self, kind: &str, peer: Option<&str>, detail: Value) {
        let _ = self.c().execute(
            "INSERT INTO events(ts, kind, peer, detail) VALUES (?1, ?2, ?3, ?4)",
            params![now_ms(), kind, peer, detail.to_string()],
        );
    }

    pub fn events(&self, limit: usize) -> Result<Vec<Event>> {
        let c = self.c();
        let mut st =
            c.prepare("SELECT id, ts, kind, peer, detail FROM events ORDER BY id DESC LIMIT ?1")?;
        let rows = st.query_map([limit as i64], |r| {
            let d: String = r.get(4)?;
            Ok(Event {
                id: r.get(0)?,
                ts: r.get(1)?,
                kind: r.get(2)?,
                peer: r.get(3)?,
                detail: serde_json::from_str(&d).unwrap_or(Value::Null),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn resume(&self, key: &str) -> Result<Option<Resume>> {
        Ok(self
            .c()
            .query_row(
                "SELECT key, part_path, final_path, top_dest, done FROM resume WHERE key = ?1",
                [key],
                |r| {
                    Ok(Resume {
                        key: r.get(0)?,
                        part_path: PathBuf::from(r.get::<_, String>(1)?),
                        final_path: PathBuf::from(r.get::<_, String>(2)?),
                        top_dest: PathBuf::from(r.get::<_, String>(3)?),
                        done: r.get::<_, i64>(4)? != 0,
                    })
                },
            )
            .optional()?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn put_resume(
        &self,
        key: &str,
        peer: &str,
        rel: &str,
        size: u64,
        hash: &str,
        part: &Path,
        fin: &Path,
        top: &Path,
        done: bool,
    ) -> Result<()> {
        self.c().execute(
            "INSERT INTO resume(key, peer_fp, rel, size, hash, part_path, final_path, top_dest, done, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(key) DO UPDATE SET part_path = excluded.part_path, final_path = excluded.final_path,
               top_dest = excluded.top_dest, done = excluded.done, updated = excluded.updated",
            params![
                key,
                peer,
                rel,
                size as i64,
                hash,
                part.display().to_string(),
                fin.display().to_string(),
                top.display().to_string(),
                done as i64,
                now_ms()
            ],
        )?;
        Ok(())
    }

    pub fn stale_resume(&self, peer: &str, rel: &str, keep: &str) -> Result<Vec<String>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT key FROM resume WHERE peer_fp = ?1 AND rel = ?2 AND key <> ?3 AND done = 0",
        )?;
        let rows = st.query_map(params![peer, rel, keep], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn drop_resume(&self, key: &str) -> Result<()> {
        self.c()
            .execute("DELETE FROM resume WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn reserved_paths(&self) -> Result<Vec<PathBuf>> {
        let c = self.c();
        let mut st = c.prepare("SELECT final_path, top_dest FROM resume WHERE done = 0")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for r in rows {
            let (a, b) = r?;
            out.push(PathBuf::from(a));
            out.push(PathBuf::from(b));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_peers_history() {
        let d = tempfile::tempdir().unwrap();
        let db = Db::open(d.path()).unwrap();
        let mut s = db.settings().unwrap();
        assert!(!s.discovery);
        assert_eq!(s.port, DEFAULT_PORT);
        s.device_name = "Desk".into();
        s.port = 47150;
        db.save_settings(&s).unwrap();
        assert_eq!(db.settings().unwrap(), s);
        let p = Peer {
            fingerprint: "f".repeat(64),
            name: "Laptop".into(),
            address: "127.0.0.1:47150".into(),
            paired_at: 1,
            last_seen: None,
        };
        db.add_peer(&p).unwrap();
        assert_eq!(db.peers().unwrap(), vec![p.clone()]);
        assert!(db.remove_peer(&p.fingerprint).unwrap());
        assert!(db.peers().unwrap().is_empty());
        let t = TransferRec {
            id: "t1".into(),
            kind: "files".into(),
            direction: "in".into(),
            peer_fp: p.fingerprint.clone(),
            peer_name: "Laptop".into(),
            status: "running".into(),
            files: vec![],
            file_count: 0,
            total_bytes: 5,
            done_bytes: 0,
            dest: None,
            started: 5,
            finished: None,
            error: None,
        };
        db.save_transfer(&t).unwrap();
        drop(db);
        let db = Db::open(d.path()).unwrap();
        assert_eq!(db.transfers(10).unwrap()[0].status, "interrupted");
        db.log(
            "pair_refused",
            None,
            serde_json::json!({"reason": "wrong_code"}),
        );
        assert_eq!(db.events(5).unwrap()[0].kind, "pair_refused");
    }

    #[test]
    fn databases_of_the_first_version_keep_their_history() {
        let d = tempfile::tempdir().unwrap();
        let old = Connection::open(d.path().join(DB_FILE)).unwrap();
        old.execute_batch(SCHEMA).unwrap();
        let insert = "INSERT INTO transfers(id, direction, peer_fp, peer_name, status, files, file_count, total_bytes, done_bytes, dest, started, finished, error)
             VALUES (?1, 'out', 'f', 'Laptop', ?2, '[]', 0, 7, 7, NULL, 1, 2, NULL)";
        old.execute(insert, ["a", "completed"]).unwrap();
        old.execute(insert, ["b", "connecting"]).unwrap();
        let db = Db::open(d.path()).unwrap();
        let t = db.transfers(10).unwrap();
        let find = |id: &str| t.iter().find(|x| x.id == id).unwrap().clone();
        assert_eq!((t.len(), find("a").total_bytes), (2, 7));
        assert_eq!(find("a").kind, "files");
        assert_eq!(find("a").status, "completed");
        assert_eq!(find("b").status, "interrupted");
        let mut text = find("a");
        text.id = "c".into();
        text.kind = "text".into();
        db.save_transfer(&text).unwrap();
        old.execute(insert, ["d", "completed"]).unwrap();
        drop(db);
        let t = Db::open(d.path()).unwrap().transfers(10).unwrap();
        let kind = |id: &str| t.iter().find(|x| x.id == id).unwrap().kind.clone();
        assert_eq!((kind("c"), kind("d")), ("text".into(), "files".into()));
    }
}
