use crate::config::{Category, LogMode, Privacy};
use crate::exposure::anonymise;
use crate::{now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Forwarded,
    Cached,
    Blocked,
    Local,
    Refused,
    RateLimited,
    Failed,
    Rejected,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Forwarded => "forwarded",
            Outcome::Cached => "cached",
            Outcome::Blocked => "blocked",
            Outcome::Local => "local",
            Outcome::Refused => "refused",
            Outcome::RateLimited => "rate_limited",
            Outcome::Failed => "failed",
            Outcome::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Event {
    pub ts: i64,
    pub client: IpAddr,
    pub group: String,
    pub qname: String,
    pub qtype: String,
    pub outcome: Outcome,
    pub rcode: String,
    pub upstream: Option<String>,
    pub rule: Option<String>,
    pub list: Option<String>,
    pub category: Option<Category>,
    pub elapsed_us: u64,
    pub proto: &'static str,
}

pub fn db_path(data: &Path) -> PathBuf {
    data.join("opendns.db")
}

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
    let c = Connection::open(db_path(data)).map_err(Error::db)?;
    c.busy_timeout(Duration::from_secs(5)).map_err(Error::db)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS querylog(
           id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, client TEXT, grp TEXT NOT NULL, qname TEXT NOT NULL,
           qtype TEXT NOT NULL, outcome TEXT NOT NULL, rcode TEXT NOT NULL, upstream TEXT, rule TEXT, list TEXT,
           category TEXT, elapsed_us INTEGER NOT NULL, proto TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS querylog_ts ON querylog(ts);
         CREATE TABLE IF NOT EXISTS stats(hour INTEGER NOT NULL, dim TEXT NOT NULL, key TEXT NOT NULL, n INTEGER NOT NULL,
           PRIMARY KEY(hour, dim, key));
         CREATE TABLE IF NOT EXISTS list_state(id TEXT PRIMARY KEY, etag TEXT, last_modified TEXT, updated_at INTEGER,
           checked_at INTEGER, entries INTEGER, exceptions INTEGER, invalid INTEGER, unsupported INTEGER, bytes INTEGER,
           error TEXT, error_code TEXT);",
    )
    .map_err(Error::db)?;
    Ok(c)
}

pub struct Logger {
    tx: SyncSender<Event>,
    pub dropped: AtomicU64,
    pub written: Arc<AtomicU64>,
}

impl Logger {
    pub fn start(data: &Path, privacy: Arc<RwLock<Privacy>>) -> Result<Arc<Logger>> {
        let conn = open(data)?;
        let (tx, rx) = sync_channel::<Event>(50_000);
        let written = Arc::new(AtomicU64::new(0));
        let w = written.clone();
        std::thread::Builder::new()
            .name("opendns-log".into())
            .spawn(move || writer(conn, rx, privacy, w))
            .map_err(|e| Error::new("io", e.to_string()))?;
        Ok(Arc::new(Logger {
            tx,
            dropped: AtomicU64::new(0),
            written,
        }))
    }

    pub fn log(&self, e: Event) {
        match self.tx.try_send(e) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

fn writer(
    mut conn: Connection,
    rx: Receiver<Event>,
    privacy: Arc<RwLock<Privacy>>,
    written: Arc<AtomicU64>,
) {
    let mut batch: Vec<Event> = Vec::new();
    let mut last_flush = Instant::now();
    let mut last_prune = Instant::now() - Duration::from_secs(3600);
    loop {
        let r = rx.recv_timeout(Duration::from_millis(250));
        let closed = matches!(r, Err(RecvTimeoutError::Disconnected));
        if let Ok(e) = r {
            batch.push(e);
            while batch.len() < 2000 {
                match rx.try_recv() {
                    Ok(e) => batch.push(e),
                    Err(_) => break,
                }
            }
        }
        let p = privacy.read().unwrap_or_else(|e| e.into_inner()).clone();
        if !batch.is_empty()
            && (closed || batch.len() >= 500 || last_flush.elapsed() >= Duration::from_millis(250))
        {
            let n = batch.len() as u64;
            if write_batch(&mut conn, &batch, &p).is_ok() {
                written.fetch_add(n, Ordering::Relaxed);
            }
            batch.clear();
            last_flush = Instant::now();
        }
        if last_prune.elapsed() >= Duration::from_secs(600) {
            let _ = prune(&conn, &p, now_ms());
            last_prune = Instant::now();
        }
        if closed {
            return;
        }
    }
}

pub fn client_label(ip: IpAddr, p: &Privacy) -> Option<String> {
    match p.log_mode {
        LogMode::Off => None,
        LogMode::Anonymised => Some(anonymise(ip, p.ipv4_prefix, p.ipv6_prefix)),
        LogMode::Full => Some(crate::exposure::canonical(ip).to_string()),
    }
}

pub fn write_batch(conn: &mut Connection, batch: &[Event], p: &Privacy) -> Result<()> {
    let tx = conn.transaction().map_err(Error::db)?;
    if p.log_mode != LogMode::Off {
        let mut st = tx
            .prepare_cached(
                "INSERT INTO querylog(ts, client, grp, qname, qtype, outcome, rcode, upstream, rule, list, category, elapsed_us, proto)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )
            .map_err(Error::db)?;
        for e in batch {
            st.execute(params![
                e.ts,
                client_label(e.client, p),
                e.group,
                e.qname,
                e.qtype,
                e.outcome.as_str(),
                e.rcode,
                e.upstream,
                e.rule,
                e.list,
                e.category.map(|c| c.as_str()),
                e.elapsed_us as i64,
                e.proto
            ])
            .map_err(Error::db)?;
        }
    }
    if p.stats {
        let mut agg: HashMap<(i64, &'static str, String), i64> = HashMap::new();
        for e in batch {
            let h = e.ts.div_euclid(3_600_000);
            let mut add =
                |dim: &'static str, key: String| *agg.entry((h, dim, key)).or_insert(0) += 1;
            add("outcome", e.outcome.as_str().into());
            add("group", e.group.clone());
            if !e.qname.is_empty()
                && e.outcome != Outcome::Refused
                && e.outcome != Outcome::RateLimited
            {
                add("domain", e.qname.clone());
            }
            if e.outcome == Outcome::Blocked {
                add("blocked", e.qname.clone());
                add(
                    "category",
                    e.category.map(|c| c.as_str()).unwrap_or("custom").into(),
                );
            }
            if let Some(c) = client_label(e.client, p) {
                add("client", c);
            }
            if let Some(u) = &e.upstream {
                add("upstream", u.clone());
            }
        }
        let mut st = tx
            .prepare_cached(
                "INSERT INTO stats(hour, dim, key, n) VALUES(?1, ?2, ?3, ?4)
                 ON CONFLICT(hour, dim, key) DO UPDATE SET n = n + excluded.n",
            )
            .map_err(Error::db)?;
        for ((h, d, k), n) in agg {
            st.execute(params![h, d, k, n]).map_err(Error::db)?;
        }
    }
    tx.commit().map_err(Error::db)
}

pub fn prune(conn: &Connection, p: &Privacy, now: i64) -> Result<usize> {
    let cutoff = now - i64::from(p.log_retention_days) * 86_400_000;
    let mut n = conn
        .execute("DELETE FROM querylog WHERE ts < ?1", params![cutoff])
        .map_err(Error::db)?;
    n += conn
        .execute(
            "DELETE FROM querylog WHERE id <= (SELECT id FROM querylog ORDER BY id DESC LIMIT 1 OFFSET ?1)",
            params![p.max_log_rows as i64],
        )
        .map_err(Error::db)?;
    let hcut = (now - i64::from(p.stats_retention_days) * 86_400_000).div_euclid(3_600_000);
    n += conn
        .execute("DELETE FROM stats WHERE hour < ?1", params![hcut])
        .map_err(Error::db)?;
    Ok(n)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LogFilter {
    pub q: String,
    pub outcome: String,
    pub client: String,
    pub group: String,
    pub before_id: Option<i64>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogRow {
    pub id: i64,
    pub ts: i64,
    pub client: Option<String>,
    pub group: String,
    pub qname: String,
    pub qtype: String,
    pub outcome: String,
    pub rcode: String,
    pub upstream: Option<String>,
    pub rule: Option<String>,
    pub list: Option<String>,
    pub category: Option<String>,
    pub elapsed_ms: f64,
    pub proto: String,
}

pub fn query_log(conn: &Connection, f: &LogFilter) -> Result<Vec<LogRow>> {
    let limit = f.limit.unwrap_or(500).min(5000) as i64;
    let like = |s: &str| {
        format!(
            "%{}%",
            s.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        )
    };
    let mut st = conn
        .prepare_cached(
            "SELECT id, ts, client, grp, qname, qtype, outcome, rcode, upstream, rule, list, category, elapsed_us, proto
             FROM querylog
             WHERE (?1 = '' OR qname LIKE ?2 ESCAPE '\\' OR rule LIKE ?2 ESCAPE '\\')
               AND (?3 = '' OR outcome = ?3)
               AND (?4 = '' OR client = ?4)
               AND (?5 = '' OR grp = ?5)
               AND (?6 IS NULL OR id < ?6)
             ORDER BY id DESC LIMIT ?7",
        )
        .map_err(Error::db)?;
    let rows = st
        .query_map(
            params![
                f.q.trim(),
                like(f.q.trim()),
                f.outcome,
                f.client,
                f.group,
                f.before_id,
                limit
            ],
            |r| {
                Ok(LogRow {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    client: r.get(2)?,
                    group: r.get(3)?,
                    qname: r.get(4)?,
                    qtype: r.get(5)?,
                    outcome: r.get(6)?,
                    rcode: r.get(7)?,
                    upstream: r.get(8)?,
                    rule: r.get(9)?,
                    list: r.get(10)?,
                    category: r.get(11)?,
                    elapsed_ms: r.get::<_, i64>(12)? as f64 / 1000.0,
                    proto: r.get(13)?,
                })
            },
        )
        .map_err(Error::db)?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(Error::db)
}

#[derive(Debug, Clone, Serialize)]
pub struct BlockedRow {
    pub qname: String,
    pub group: String,
    pub ts: i64,
    pub rule: Option<String>,
    pub list: Option<String>,
    pub n: i64,
}

pub fn recent_blocked(conn: &Connection, limit: usize) -> Result<Vec<BlockedRow>> {
    let mut st = conn
        .prepare_cached(
            "SELECT qname, grp, ts, rule, list, COUNT(*), MAX(id) AS last
             FROM (SELECT * FROM querylog WHERE outcome = 'blocked' ORDER BY id DESC LIMIT 2000)
             GROUP BY qname, grp ORDER BY last DESC LIMIT ?1",
        )
        .map_err(Error::db)?;
    let rows = st
        .query_map(params![limit.min(100) as i64], |r| {
            Ok(BlockedRow {
                qname: r.get(0)?,
                group: r.get(1)?,
                ts: r.get(2)?,
                rule: r.get(3)?,
                list: r.get(4)?,
                n: r.get(5)?,
            })
        })
        .map_err(Error::db)?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(Error::db)
}

pub fn log_count(conn: &Connection) -> Result<i64> {
    conn.query_row("SELECT COUNT(*) FROM querylog", [], |r| r.get(0))
        .map_err(Error::db)
}

#[derive(Debug, Clone, Serialize)]
pub struct Count {
    pub key: String,
    pub n: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HourPoint {
    pub hour: i64,
    pub total: i64,
    pub blocked: i64,
    pub cached: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatsView {
    pub from_hour: i64,
    pub to_hour: i64,
    pub hours: Vec<HourPoint>,
    pub outcomes: Vec<Count>,
    pub groups: Vec<Count>,
    pub categories: Vec<Count>,
    pub domains: Vec<Count>,
    pub blocked: Vec<Count>,
    pub clients: Vec<Count>,
    pub upstreams: Vec<Count>,
}

pub fn stats(conn: &Connection, hours: i64, now: i64, top: usize) -> Result<StatsView> {
    let to = now.div_euclid(3_600_000);
    let from = to - hours.clamp(1, 24 * 400) + 1;
    let dim = |d: &str, lim: usize| -> Result<Vec<Count>> {
        let mut st = conn
            .prepare_cached(
                "SELECT key, SUM(n) AS s FROM stats WHERE dim = ?1 AND hour >= ?2 AND hour <= ?3
                 GROUP BY key ORDER BY s DESC, key LIMIT ?4",
            )
            .map_err(Error::db)?;
        let r = st
            .query_map(params![d, from, to, lim as i64], |r| {
                Ok(Count {
                    key: r.get(0)?,
                    n: r.get(1)?,
                })
            })
            .map_err(Error::db)?;
        r.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::db)
    };
    let mut per: HashMap<i64, HourPoint> = HashMap::new();
    {
        let mut st = conn
            .prepare_cached("SELECT hour, key, n FROM stats WHERE dim = 'outcome' AND hour >= ?1 AND hour <= ?2")
            .map_err(Error::db)?;
        let mut rows = st.query(params![from, to]).map_err(Error::db)?;
        while let Some(r) = rows.next().map_err(Error::db)? {
            let h: i64 = r.get(0).map_err(Error::db)?;
            let k: String = r.get(1).map_err(Error::db)?;
            let n: i64 = r.get(2).map_err(Error::db)?;
            let p = per.entry(h).or_insert(HourPoint {
                hour: h,
                total: 0,
                blocked: 0,
                cached: 0,
            });
            p.total += n;
            if k == "blocked" {
                p.blocked += n;
            }
            if k == "cached" {
                p.cached += n;
            }
        }
    }
    let hours_v = (from..=to)
        .map(|h| {
            per.remove(&h).unwrap_or(HourPoint {
                hour: h,
                total: 0,
                blocked: 0,
                cached: 0,
            })
        })
        .collect();
    Ok(StatsView {
        from_hour: from,
        to_hour: to,
        hours: hours_v,
        outcomes: dim("outcome", 20)?,
        groups: dim("group", 100)?,
        categories: dim("category", 20)?,
        domains: dim("domain", top)?,
        blocked: dim("blocked", top)?,
        clients: dim("client", top)?,
        upstreams: dim("upstream", 40)?,
    })
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ListState {
    pub id: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub updated_at: Option<i64>,
    pub checked_at: Option<i64>,
    pub entries: Option<i64>,
    pub exceptions: Option<i64>,
    pub invalid: Option<i64>,
    pub unsupported: Option<i64>,
    pub bytes: Option<i64>,
    pub error: Option<String>,
    pub error_code: Option<String>,
}

pub fn list_state(conn: &Connection, id: &str) -> Result<ListState> {
    conn.query_row(
        "SELECT id, etag, last_modified, updated_at, checked_at, entries, exceptions, invalid, unsupported, bytes, error, error_code
         FROM list_state WHERE id = ?1",
        params![id],
        |r| {
            Ok(ListState {
                id: r.get(0)?,
                etag: r.get(1)?,
                last_modified: r.get(2)?,
                updated_at: r.get(3)?,
                checked_at: r.get(4)?,
                entries: r.get(5)?,
                exceptions: r.get(6)?,
                invalid: r.get(7)?,
                unsupported: r.get(8)?,
                bytes: r.get(9)?,
                error: r.get(10)?,
                error_code: r.get(11)?,
            })
        },
    )
    .optional()
    .map_err(Error::db)
    .map(|o| o.unwrap_or_else(|| ListState { id: id.into(), ..ListState::default() }))
}

pub fn put_list_state(conn: &Connection, s: &ListState) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO list_state(id, etag, last_modified, updated_at, checked_at, entries, exceptions, invalid, unsupported, bytes, error, error_code)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            s.id,
            s.etag,
            s.last_modified,
            s.updated_at,
            s.checked_at,
            s.entries,
            s.exceptions,
            s.invalid,
            s.unsupported,
            s.bytes,
            s.error,
            s.error_code
        ],
    )
    .map_err(Error::db)?;
    Ok(())
}

pub fn delete_list_state(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM list_state WHERE id = ?1", params![id])
        .map_err(Error::db)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(ts: i64, client: &str, name: &str, o: Outcome) -> Event {
        Event {
            ts,
            client: client.parse().unwrap(),
            group: "default".into(),
            qname: name.into(),
            qtype: "A".into(),
            outcome: o,
            rcode: "NOERROR".into(),
            upstream: None,
            rule: None,
            list: None,
            category: if o == Outcome::Blocked {
                Some(Category::Ads)
            } else {
                None
            },
            elapsed_us: 1500,
            proto: "udp",
        }
    }

    #[test]
    fn anonymised_log_and_stats() {
        let d = tempfile::tempdir().unwrap();
        let mut c = open(d.path()).unwrap();
        let p = Privacy::default();
        let t = 1_800_000_000_000;
        write_batch(
            &mut c,
            &[
                ev(t, "192.168.1.77", "a.test", Outcome::Forwarded),
                ev(t + 1, "192.168.1.78", "ads.test", Outcome::Blocked),
                ev(t + 2, "192.168.1.78", "a.test", Outcome::Cached),
            ],
            &p,
        )
        .unwrap();
        let rows = query_log(&c, &LogFilter::default()).unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows
            .iter()
            .all(|r| r.client.as_deref() == Some("192.168.1.0/24")));
        let s = stats(&c, 24, t, 10).unwrap();
        assert_eq!(s.hours.last().unwrap().total, 3);
        assert_eq!(s.hours.last().unwrap().blocked, 1);
        assert_eq!(s.domains[0].key, "a.test");
        assert_eq!(s.domains[0].n, 2);
        assert_eq!(s.categories[0].key, "ads");
        let f = LogFilter {
            outcome: "blocked".into(),
            ..LogFilter::default()
        };
        assert_eq!(query_log(&c, &f).unwrap().len(), 1);
        let f = LogFilter {
            q: "a.t".into(),
            ..LogFilter::default()
        };
        assert_eq!(query_log(&c, &f).unwrap().len(), 2);
    }

    #[test]
    fn off_mode_writes_no_rows_and_full_keeps_ip() {
        let d = tempfile::tempdir().unwrap();
        let mut c = open(d.path()).unwrap();
        let off = Privacy {
            log_mode: LogMode::Off,
            ..Privacy::default()
        };
        write_batch(
            &mut c,
            &[ev(1, "10.0.0.5", "a.test", Outcome::Forwarded)],
            &off,
        )
        .unwrap();
        assert_eq!(log_count(&c).unwrap(), 0);
        let s = stats(&c, 24, 1, 10).unwrap();
        assert!(s.clients.is_empty());
        assert_eq!(s.outcomes[0].n, 1);
        let full = Privacy {
            log_mode: LogMode::Full,
            ..Privacy::default()
        };
        write_batch(
            &mut c,
            &[ev(2, "10.0.0.5", "a.test", Outcome::Forwarded)],
            &full,
        )
        .unwrap();
        assert_eq!(
            query_log(&c, &LogFilter::default()).unwrap()[0]
                .client
                .as_deref(),
            Some("10.0.0.5")
        );
    }

    #[test]
    fn retention_removes_old_rows() {
        let d = tempfile::tempdir().unwrap();
        let mut c = open(d.path()).unwrap();
        let p = Privacy {
            log_retention_days: 1,
            max_log_rows: 2,
            stats_retention_days: 1,
            ..Privacy::default()
        };
        let now = 1_800_000_000_000;
        let old = now - 2 * 86_400_000;
        write_batch(
            &mut c,
            &[
                ev(old, "10.0.0.1", "old.test", Outcome::Forwarded),
                ev(now - 3, "10.0.0.1", "a.test", Outcome::Forwarded),
                ev(now - 2, "10.0.0.1", "b.test", Outcome::Forwarded),
                ev(now - 1, "10.0.0.1", "c.test", Outcome::Forwarded),
            ],
            &p,
        )
        .unwrap();
        prune(&c, &p, now).unwrap();
        let names: Vec<String> = query_log(&c, &LogFilter::default())
            .unwrap()
            .into_iter()
            .map(|r| r.qname)
            .collect();
        assert_eq!(names, vec!["c.test", "b.test"]);
        let s = stats(&c, 24 * 3, now, 10).unwrap();
        assert!(s.domains.iter().all(|d| d.key != "old.test"));
    }
}
