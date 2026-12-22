use crate::netlog::Sample;
use crate::probe::Probe;
use crate::{now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const RETENTION_DAYS: i64 = 90;
const SCHEMA: i64 = 2;

const V1: &str = "
    CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS targets (id INTEGER PRIMARY KEY, name TEXT NOT NULL, address TEXT NOT NULL, ports TEXT NOT NULL, monitor INTEGER NOT NULL, interval_s INTEGER NOT NULL, notes TEXT NOT NULL, created INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS checks (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, target_id INTEGER, address TEXT NOT NULL, ip TEXT, up INTEGER NOT NULL, rtt_ms REAL, method TEXT, error TEXT);
    CREATE INDEX IF NOT EXISTS checks_t ON checks(target_id, at);
    CREATE TABLE IF NOT EXISTS probes (id INTEGER PRIMARY KEY, check_id INTEGER NOT NULL, at INTEGER NOT NULL, ip TEXT NOT NULL, method TEXT NOT NULL, port INTEGER, state TEXT NOT NULL, ok INTEGER NOT NULL, rtt_ms REAL, detail TEXT);
    CREATE INDEX IF NOT EXISTS probes_c ON probes(check_id);
    CREATE TABLE IF NOT EXISTS log (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, kind TEXT NOT NULL, target TEXT NOT NULL, summary TEXT NOT NULL, data TEXT NOT NULL);
    CREATE INDEX IF NOT EXISTS log_k ON log(kind, at);
    CREATE TABLE IF NOT EXISTS devices (ip TEXT PRIMARY KEY, mac TEXT, interface TEXT, name TEXT NOT NULL DEFAULT '', source TEXT NOT NULL, first_seen INTEGER NOT NULL, last_seen INTEGER NOT NULL, check_at INTEGER, check_up INTEGER, check_rtt REAL, check_method TEXT);
    PRAGMA user_version = 1;";

const V2: &str = "
    ALTER TABLE checks ADD COLUMN interval_s INTEGER;
    CREATE TABLE targets_new (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, address TEXT NOT NULL, ports TEXT NOT NULL, monitor INTEGER NOT NULL, interval_s INTEGER NOT NULL, notes TEXT NOT NULL, created INTEGER NOT NULL);
    INSERT INTO targets_new(id, name, address, ports, monitor, interval_s, notes, created) SELECT id, name, address, ports, monitor, interval_s, notes, created FROM targets;
    DROP TABLE targets;
    ALTER TABLE targets_new RENAME TO targets;
    DELETE FROM sqlite_sequence WHERE name = 'targets';
    INSERT INTO sqlite_sequence(name, seq) SELECT 'targets', MAX(COALESCE((SELECT MAX(id) FROM targets), 0), COALESCE((SELECT MAX(target_id) FROM checks), 0));
    DELETE FROM probes WHERE check_id IN (SELECT id FROM checks WHERE target_id IS NOT NULL AND target_id NOT IN (SELECT id FROM targets));
    DELETE FROM checks WHERE target_id IS NOT NULL AND target_id NOT IN (SELECT id FROM targets);
    PRAGMA user_version = 2;";

fn db(e: rusqlite::Error) -> Error {
    Error::new("db", e.to_string()).with("detail", e.to_string())
}

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
    }
    let c = Connection::open(path).map_err(db)?;
    c.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(db)?;
    let _ = c.pragma_update(None, "journal_mode", "WAL");
    let v: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(db)?;
    if v > SCHEMA {
        return Err(
            Error::new("db_newer", "the database was written by a newer OpenNet")
                .with("path", path.display().to_string()),
        );
    }
    if v < SCHEMA {
        migrate(&c)?;
    }
    Ok(c)
}

fn migrate(c: &Connection) -> Result<()> {
    c.execute_batch("BEGIN IMMEDIATE").map_err(db)?;
    let r = c
        .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
        .and_then(|v| {
            if v < 1 {
                c.execute_batch(V1)?;
            }
            if v < 2 {
                c.execute_batch(V2)?;
            }
            c.execute_batch("COMMIT")
        });
    if r.is_err() {
        let _ = c.execute_batch("ROLLBACK");
    }
    r.map_err(db)
}

pub fn prune(c: &Connection, now: i64) -> Result<usize> {
    let cut = now - RETENTION_DAYS * 86_400_000;
    let mut n = c
        .execute("DELETE FROM probes WHERE at < ?1", [cut])
        .map_err(db)?;
    n += c
        .execute("DELETE FROM checks WHERE at < ?1", [cut])
        .map_err(db)?;
    n += c
        .execute("DELETE FROM log WHERE at < ?1", [cut])
        .map_err(db)?;
    Ok(n)
}

pub fn get_setting<T: DeserializeOwned>(c: &Connection, key: &str) -> Result<Option<T>> {
    let v: Option<String> = c
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()
        .map_err(db)?;
    match v {
        None => Ok(None),
        Some(s) => serde_json::from_str(&s)
            .map(Some)
            .map_err(|e| Error::new("db_corrupt", format!("setting {key}: {e}")).with("key", key)),
    }
}

pub fn set_setting<T: Serialize>(c: &Connection, key: &str, v: &T) -> Result<()> {
    let s = serde_json::to_string(v).map_err(|e| Error::new("db", e.to_string()))?;
    c.execute("INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, s])
        .map_err(db)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Target {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    pub address: String,
    #[serde(default)]
    pub ports: Vec<u16>,
    #[serde(default)]
    pub monitor: bool,
    #[serde(default = "default_interval")]
    pub interval_s: u64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub created: i64,
}

fn default_interval() -> u64 {
    60
}

fn row_target(r: &rusqlite::Row) -> rusqlite::Result<Target> {
    let ports: String = r.get(3)?;
    Ok(Target {
        id: r.get(0)?,
        name: r.get(1)?,
        address: r.get(2)?,
        ports: serde_json::from_str(&ports).unwrap_or_default(),
        monitor: r.get::<_, i64>(4)? != 0,
        interval_s: r.get::<_, i64>(5)? as u64,
        notes: r.get(6)?,
        created: r.get(7)?,
    })
}

pub fn targets(c: &Connection) -> Result<Vec<Target>> {
    let mut st = c
        .prepare("SELECT id, name, address, ports, monitor, interval_s, notes, created FROM targets ORDER BY name COLLATE NOCASE, id")
        .map_err(db)?;
    let it = st.query_map([], row_target).map_err(db)?;
    it.collect::<rusqlite::Result<Vec<_>>>().map_err(db)
}

pub fn target(c: &Connection, id: i64) -> Result<Target> {
    c.query_row("SELECT id, name, address, ports, monitor, interval_s, notes, created FROM targets WHERE id = ?1", [id], row_target)
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::not_found("target", id))
}

pub fn save_target(c: &Connection, t: &Target) -> Result<i64> {
    let ports = serde_json::to_string(&t.ports).unwrap_or_else(|_| "[]".into());
    if t.id > 0 {
        let n = c
            .execute(
                "UPDATE targets SET name = ?2, address = ?3, ports = ?4, monitor = ?5, interval_s = ?6, notes = ?7 WHERE id = ?1",
                params![t.id, t.name, t.address, ports, t.monitor as i64, t.interval_s as i64, t.notes],
            )
            .map_err(db)?;
        if n == 0 {
            return Err(Error::not_found("target", t.id));
        }
        Ok(t.id)
    } else {
        c.execute(
            "INSERT INTO targets(name, address, ports, monitor, interval_s, notes, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![t.name, t.address, ports, t.monitor as i64, t.interval_s as i64, t.notes, now_ms()],
        )
        .map_err(db)?;
        Ok(c.last_insert_rowid())
    }
}

pub fn delete_target(c: &Connection, id: i64) -> Result<()> {
    let tx = c.unchecked_transaction().map_err(db)?;
    let n = tx
        .execute("DELETE FROM targets WHERE id = ?1", [id])
        .map_err(db)?;
    if n == 0 {
        return Err(Error::not_found("target", id));
    }
    tx.execute(
        "DELETE FROM probes WHERE check_id IN (SELECT id FROM checks WHERE target_id = ?1)",
        [id],
    )
    .map_err(db)?;
    tx.execute("DELETE FROM checks WHERE target_id = ?1", [id])
        .map_err(db)?;
    tx.commit().map_err(db)
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: i64,
    pub at: i64,
    pub target_id: Option<i64>,
    pub address: String,
    pub ip: Option<String>,
    pub up: bool,
    pub rtt_ms: Option<f64>,
    pub method: Option<String>,
    pub error: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub fn insert_check(
    c: &Connection,
    at: i64,
    target_id: Option<i64>,
    address: &str,
    ip: Option<&str>,
    up: bool,
    rtt: Option<f64>,
    method: Option<&str>,
    error: Option<&str>,
    probes: &[Probe],
) -> Result<i64> {
    c.execute(
        "INSERT INTO checks(at, target_id, address, ip, up, rtt_ms, method, error, interval_s) VALUES (?1, (SELECT id FROM targets WHERE id = ?2), ?3, ?4, ?5, ?6, ?7, ?8, (SELECT interval_s FROM targets WHERE id = ?2))",
        params![at, target_id, address, ip, up as i64, rtt, method, error],
    )
    .map_err(db)?;
    let id = c.last_insert_rowid();
    for p in probes {
        c.execute(
            "INSERT INTO probes(check_id, at, ip, method, port, state, ok, rtt_ms, detail) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![id, p.at, p.ip, p.method, p.port, p.state, p.ok as i64, p.rtt_ms, p.detail],
        )
        .map_err(db)?;
    }
    Ok(id)
}

pub fn checks(c: &Connection, target_id: i64, since: i64, limit: usize) -> Result<Vec<Check>> {
    let mut st = c
        .prepare("SELECT id, at, target_id, address, ip, up, rtt_ms, method, error FROM checks WHERE target_id = ?1 AND at >= ?2 ORDER BY at DESC LIMIT ?3")
        .map_err(db)?;
    let it = st
        .query_map(params![target_id, since, limit as i64], |r| {
            Ok(Check {
                id: r.get(0)?,
                at: r.get(1)?,
                target_id: r.get(2)?,
                address: r.get(3)?,
                ip: r.get(4)?,
                up: r.get::<_, i64>(5)? != 0,
                rtt_ms: r.get(6)?,
                method: r.get(7)?,
                error: r.get(8)?,
            })
        })
        .map_err(db)?;
    let mut v = it.collect::<rusqlite::Result<Vec<_>>>().map_err(db)?;
    v.reverse();
    Ok(v)
}

pub fn samples(c: &Connection, t: &Target, limit: usize) -> Result<Vec<Sample>> {
    let mut st = c
        .prepare(
            "SELECT at, up = 1 OR EXISTS (SELECT 1 FROM probes p WHERE p.check_id = checks.id AND p.state = 'closed'), rtt_ms, COALESCE(interval_s, ?3)
             FROM checks WHERE target_id = ?1 AND address = ?2 ORDER BY at DESC, id DESC LIMIT ?4",
        )
        .map_err(db)?;
    let it = st
        .query_map(
            params![t.id, t.address, t.interval_s as i64, limit as i64],
            |r| {
                Ok(Sample {
                    at: r.get(0)?,
                    up: r.get::<_, i64>(1)? != 0,
                    rtt_ms: r.get(2)?,
                    interval_s: r.get(3)?,
                })
            },
        )
        .map_err(db)?;
    let mut v = it.collect::<rusqlite::Result<Vec<_>>>().map_err(db)?;
    v.reverse();
    Ok(v)
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Availability {
    pub checks: u64,
    pub up: u64,
    pub pct: Option<f64>,
    pub avg_rtt_ms: Option<f64>,
    pub last_at: Option<i64>,
    pub last_up: Option<bool>,
    pub last_rtt_ms: Option<f64>,
}

pub fn availability(c: &Connection, target_id: i64, since: i64) -> Result<Availability> {
    let (n, up, avg): (i64, i64, Option<f64>) = c
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(up), 0), AVG(CASE WHEN up = 1 THEN rtt_ms END) FROM checks WHERE target_id = ?1 AND at >= ?2",
            params![target_id, since],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(db)?;
    let last: Option<(i64, i64, Option<f64>)> = c
        .query_row(
            "SELECT at, up, rtt_ms FROM checks WHERE target_id = ?1 ORDER BY at DESC, id DESC LIMIT 1",
            [target_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(db)?;
    Ok(Availability {
        checks: n as u64,
        up: up as u64,
        pct: (n > 0).then(|| ((up as f64 * 100.0 / n as f64) * 100.0).round() / 100.0),
        avg_rtt_ms: avg.map(|a| (a * 1000.0).round() / 1000.0),
        last_at: last.map(|l| l.0),
        last_up: last.map(|l| l.1 != 0),
        last_rtt_ms: last.and_then(|l| l.2),
    })
}

pub fn last_check_at(c: &Connection, target_id: i64) -> Result<Option<i64>> {
    c.query_row(
        "SELECT MAX(at) FROM checks WHERE target_id = ?1",
        [target_id],
        |r| r.get(0),
    )
    .map_err(db)
}

pub fn probes_of(c: &Connection, check_id: i64) -> Result<Vec<Value>> {
    let mut st = c
        .prepare("SELECT at, ip, method, port, state, ok, rtt_ms, detail FROM probes WHERE check_id = ?1 ORDER BY id")
        .map_err(db)?;
    let it = st
        .query_map([check_id], |r| {
            Ok(serde_json::json!({
                "at": r.get::<_, i64>(0)?, "ip": r.get::<_, String>(1)?, "method": r.get::<_, String>(2)?,
                "port": r.get::<_, Option<i64>>(3)?, "state": r.get::<_, String>(4)?, "ok": r.get::<_, i64>(5)? != 0,
                "rtt_ms": r.get::<_, Option<f64>>(6)?, "detail": r.get::<_, Option<String>>(7)?,
            }))
        })
        .map_err(db)?;
    it.collect::<rusqlite::Result<Vec<_>>>().map_err(db)
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub id: i64,
    pub at: i64,
    pub kind: String,
    pub target: String,
    pub summary: String,
    pub data: Value,
}

pub fn log(
    c: &Connection,
    kind: &str,
    target: &str,
    summary: &str,
    data: &impl Serialize,
) -> Result<i64> {
    let d = serde_json::to_string(data).unwrap_or_else(|_| "null".into());
    c.execute(
        "INSERT INTO log(at, kind, target, summary, data) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![now_ms(), kind, target, summary, d],
    )
    .map_err(db)?;
    Ok(c.last_insert_rowid())
}

pub fn logs(c: &Connection, kind: Option<&str>, limit: usize) -> Result<Vec<LogEntry>> {
    let mut st = c
        .prepare("SELECT id, at, kind, target, summary, data FROM log WHERE (?1 IS NULL OR kind = ?1) ORDER BY at DESC, id DESC LIMIT ?2")
        .map_err(db)?;
    let it = st
        .query_map(params![kind, limit as i64], |r| {
            let d: String = r.get(5)?;
            Ok(LogEntry {
                id: r.get(0)?,
                at: r.get(1)?,
                kind: r.get(2)?,
                target: r.get(3)?,
                summary: r.get(4)?,
                data: serde_json::from_str(&d).unwrap_or(Value::Null),
            })
        })
        .map_err(db)?;
    it.collect::<rusqlite::Result<Vec<_>>>().map_err(db)
}

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub ip: String,
    pub mac: Option<String>,
    pub interface: Option<String>,
    pub name: String,
    pub source: String,
    pub first_seen: i64,
    pub last_seen: i64,
    pub check_at: Option<i64>,
    pub check_up: Option<bool>,
    pub check_rtt: Option<f64>,
    pub check_method: Option<String>,
}

pub fn upsert_device(
    c: &Connection,
    ip: &str,
    mac: Option<&str>,
    iface: Option<&str>,
    source: &str,
    at: i64,
) -> Result<()> {
    c.execute(
        "INSERT INTO devices(ip, mac, interface, source, first_seen, last_seen) VALUES (?1, ?2, ?3, ?4, ?5, ?5)
         ON CONFLICT(ip) DO UPDATE SET mac = COALESCE(excluded.mac, devices.mac), interface = COALESCE(excluded.interface, devices.interface), last_seen = excluded.last_seen,
         source = CASE WHEN instr(devices.source, excluded.source) > 0 THEN devices.source ELSE devices.source || ',' || excluded.source END",
        params![ip, mac, iface, source, at],
    )
    .map_err(db)?;
    Ok(())
}

pub fn set_device_name(c: &Connection, ip: &str, name: &str) -> Result<()> {
    let n = c
        .execute(
            "UPDATE devices SET name = ?2 WHERE ip = ?1",
            params![ip, name],
        )
        .map_err(db)?;
    if n == 0 {
        return Err(Error::not_found("device", ip));
    }
    Ok(())
}

pub fn set_device_check(
    c: &Connection,
    ip: &str,
    at: i64,
    up: bool,
    rtt: Option<f64>,
    method: &str,
) -> Result<()> {
    c.execute(
        "UPDATE devices SET check_at = ?2, check_up = ?3, check_rtt = ?4, check_method = ?5 WHERE ip = ?1",
        params![ip, at, up as i64, rtt, method],
    )
    .map_err(db)?;
    Ok(())
}

pub fn delete_device(c: &Connection, ip: &str) -> Result<()> {
    c.execute("DELETE FROM devices WHERE ip = ?1", [ip])
        .map_err(db)?;
    Ok(())
}

pub fn devices(c: &Connection) -> Result<Vec<Device>> {
    let mut st = c
        .prepare("SELECT ip, mac, interface, name, source, first_seen, last_seen, check_at, check_up, check_rtt, check_method FROM devices")
        .map_err(db)?;
    let it = st
        .query_map([], |r| {
            Ok(Device {
                ip: r.get(0)?,
                mac: r.get(1)?,
                interface: r.get(2)?,
                name: r.get(3)?,
                source: r.get(4)?,
                first_seen: r.get(5)?,
                last_seen: r.get(6)?,
                check_at: r.get(7)?,
                check_up: r.get::<_, Option<i64>>(8)?.map(|x| x != 0),
                check_rtt: r.get(9)?,
                check_method: r.get(10)?,
            })
        })
        .map_err(db)?;
    let mut v = it.collect::<rusqlite::Result<Vec<_>>>().map_err(db)?;
    v.sort_by_key(|d| {
        d.ip.parse::<std::net::IpAddr>()
            .map(|ip| match ip {
                std::net::IpAddr::V4(a) => (0u8, u128::from(u32::from(a))),
                std::net::IpAddr::V6(a) => (1u8, u128::from(a)),
            })
            .unwrap_or((2, 0))
    });
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_1_database_is_upgraded_and_keeps_its_data() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("old.sqlite");
        {
            let c = Connection::open(&p).unwrap();
            c.execute_batch(V1).unwrap();
            c.execute_batch(
                "INSERT INTO settings VALUES ('monitor_on', 'true');
                 INSERT INTO targets VALUES (3, 'Router', '127.0.0.1', '[80]', 1, 60, 'n', 5);
                 INSERT INTO checks(id, at, target_id, address, up, rtt_ms) VALUES (1, 1000, 3, '127.0.0.1', 1, 2.5), (2, 1000, 9, '127.0.0.9', 1, 2.5), (3, 1000, NULL, '127.0.0.8', 1, 2.5);
                 INSERT INTO probes(check_id, at, ip, method, state, ok) VALUES (1, 1000, 'x', 'tcp', 'open', 1), (2, 1000, 'x', 'tcp', 'open', 1);",
            )
            .unwrap();
        }
        let hs: Vec<_> = (0..4)
            .map(|_| {
                let p = p.clone();
                std::thread::spawn(move || open(&p).map(|_| ()))
            })
            .collect();
        for h in hs {
            h.join().unwrap().unwrap();
        }
        let c = open(&p).unwrap();
        let mut t = target(&c, 3).unwrap();
        assert_eq!(
            (t.name.as_str(), t.interval_s, t.created),
            ("Router", 60, 5)
        );
        assert_eq!(get_setting::<bool>(&c, "monitor_on").unwrap(), Some(true));
        let s = samples(&c, &t, 10).unwrap();
        assert_eq!((s.len(), s[0].at, s[0].interval_s), (1, 1000, 60));
        let count = |q: &str| c.query_row(q, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count("SELECT COUNT(*) FROM checks"), 2);
        assert_eq!(count("SELECT COUNT(*) FROM probes"), 1);
        t.id = 0;
        assert_eq!(save_target(&c, &t).unwrap(), 10);
    }

    #[test]
    fn deleted_target_takes_its_checks_and_id_along() {
        let d = tempfile::tempdir().unwrap();
        let c = open(&d.path().join("x.sqlite")).unwrap();
        let t = Target {
            id: 0,
            name: "A".into(),
            address: "127.0.0.1".into(),
            ports: vec![],
            monitor: false,
            interval_s: 60,
            notes: String::new(),
            created: 0,
        };
        let keep = save_target(&c, &t).unwrap();
        let gone = save_target(&c, &t).unwrap();
        let p = Probe {
            at: 1,
            ip: "127.0.0.1".into(),
            method: "tcp",
            port: Some(1),
            state: "open",
            ok: true,
            reachable: true,
            rtt_ms: Some(1.0),
            detail: None,
        };
        let add = |id| {
            insert_check(
                &c,
                1,
                Some(id),
                "127.0.0.1",
                None,
                true,
                Some(1.0),
                Some("tcp"),
                None,
                std::slice::from_ref(&p),
            )
            .unwrap()
        };
        let kept = add(keep);
        let lost = add(gone);
        delete_target(&c, gone).unwrap();
        assert!(checks(&c, gone, 0, 10).unwrap().is_empty());
        assert!(probes_of(&c, lost).unwrap().is_empty());
        assert_eq!(checks(&c, keep, 0, 10).unwrap().len(), 1);
        assert_eq!(probes_of(&c, kept).unwrap().len(), 1);
        add(gone);
        assert!(checks(&c, gone, 0, 10).unwrap().is_empty());
        let new = save_target(&c, &t).unwrap();
        assert!(new > gone);
        assert!(checks(&c, new, 0, 10).unwrap().is_empty());
    }

    #[test]
    fn schema_targets_checks() {
        let d = tempfile::tempdir().unwrap();
        let c = open(&d.path().join("x.sqlite")).unwrap();
        let mut t = Target {
            id: 0,
            name: "Router".into(),
            address: "127.0.0.1".into(),
            ports: vec![47300],
            monitor: true,
            interval_s: 60,
            notes: String::new(),
            created: 0,
        };
        let id = save_target(&c, &t).unwrap();
        t.id = id;
        t.name = "Gateway".into();
        save_target(&c, &t).unwrap();
        assert_eq!(targets(&c).unwrap()[0].name, "Gateway");
        let now = now_ms();
        insert_check(
            &c,
            now - 2000,
            Some(id),
            "127.0.0.1",
            Some("127.0.0.1"),
            true,
            Some(1.0),
            Some("tcp"),
            None,
            &[],
        )
        .unwrap();
        insert_check(
            &c,
            now - 1000,
            Some(id),
            "127.0.0.1",
            Some("127.0.0.1"),
            false,
            None,
            Some("tcp"),
            Some("timeout"),
            &[],
        )
        .unwrap();
        let a = availability(&c, id, 0).unwrap();
        assert_eq!((a.checks, a.up, a.pct), (2, 1, Some(50.0)));
        assert_eq!(a.last_up, Some(false));
        assert_eq!(checks(&c, id, 0, 10).unwrap().len(), 2);
        insert_check(
            &c,
            now - 100 * 86_400_000,
            Some(id),
            "x",
            None,
            true,
            None,
            None,
            None,
            &[],
        )
        .unwrap();
        assert_eq!(prune(&c, now).unwrap(), 1);
        delete_target(&c, id).unwrap();
        assert_eq!(delete_target(&c, id).unwrap_err().code, "not_found");
        upsert_device(
            &c,
            "192.168.1.10",
            Some("aa:bb:cc:dd:ee:ff"),
            Some("eth0"),
            "neighbour",
            1,
        )
        .unwrap();
        upsert_device(&c, "192.168.1.2", None, None, "target", 2).unwrap();
        upsert_device(&c, "192.168.1.10", None, None, "target", 3).unwrap();
        let ds = devices(&c).unwrap();
        assert_eq!(ds[0].ip, "192.168.1.2");
        assert_eq!(ds[1].mac.as_deref(), Some("aa:bb:cc:dd:ee:ff"));
        assert_eq!(ds[1].source, "neighbour,target");
        assert_eq!(ds[1].last_seen, 3);
    }
}
