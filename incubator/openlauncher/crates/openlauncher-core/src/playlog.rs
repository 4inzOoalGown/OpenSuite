use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const FILE: &str = "plays.jsonl";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Record {
    Start {
        session: String,
        key: String,
        at: i64,
        tracked: bool,
        command: String,
    },
    End {
        session: String,
        at: i64,
        exit: Option<i32>,
    },
}

impl Record {
    pub fn session(&self) -> &str {
        match self {
            Record::Start { session, .. } | Record::End { session, .. } => session,
        }
    }
    pub fn ident(&self) -> (String, &'static str) {
        match self {
            Record::Start { session, .. } => (session.clone(), "start"),
            Record::End { session, .. } => (session.clone(), "end"),
        }
    }
}

pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

static SEQ: AtomicU64 = AtomicU64::new(0);

pub fn new_session(now: i64) -> String {
    format!(
        "s{now:x}-{:x}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn append(data: &Path, records: &[Record]) -> Result<()> {
    std::fs::create_dir_all(data).map_err(|e| Error::io(data, &e))?;
    let p = path(data);
    let mut buf = Vec::new();
    for r in records {
        serde_json::to_writer(&mut buf, r).map_err(|e| Error::new("io", e.to_string()))?;
        buf.push(b'\n');
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
        .map_err(|e| Error::io(&p, &e))?;
    f.write_all(&buf).map_err(|e| Error::io(&p, &e))?;
    f.sync_data().map_err(|e| Error::io(&p, &e))
}

#[derive(Debug, Default)]
pub struct Log {
    pub records: Vec<Record>,
    pub bad_lines: usize,
}

pub fn read(data: &Path) -> Result<Log> {
    let p = path(data);
    let text = match std::fs::read(&p) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Log::default()),
        Err(e) => return Err(Error::io(&p, &e)),
    };
    let mut log = Log::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<Record>(line) {
            Ok(r) => log.records.push(r),
            Err(_) => log.bad_lines += 1,
        }
    }
    Ok(log)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Session {
    pub session: String,
    pub key: String,
    pub start: i64,
    pub end: Option<i64>,
    pub duration_ms: Option<i64>,
    pub tracked: bool,
    pub exit: Option<i32>,
    pub command: String,
}

pub fn sessions(log: &Log) -> Vec<Session> {
    let mut ends: HashMap<&str, (i64, Option<i32>)> = HashMap::new();
    for r in &log.records {
        if let Record::End { session, at, exit } = r {
            ends.insert(session, (*at, *exit));
        }
    }
    let mut out: Vec<Session> = log
        .records
        .iter()
        .filter_map(|r| match r {
            Record::Start {
                session,
                key,
                at,
                tracked,
                command,
            } => {
                let end = ends.get(session.as_str()).copied();
                Some(Session {
                    session: session.clone(),
                    key: key.clone(),
                    start: *at,
                    end: end.map(|e| e.0),
                    duration_ms: end.filter(|_| *tracked).map(|e| (e.0 - at).max(0)),
                    tracked: *tracked,
                    exit: end.and_then(|e| e.1),
                    command: command.clone(),
                })
            }
            Record::End { .. } => None,
        })
        .collect();
    out.sort_by(|a, b| b.start.cmp(&a.start).then(b.session.cmp(&a.session)));
    out
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Stats {
    pub last_played: Option<i64>,
    pub play_ms: i64,
    pub sessions: u32,
    pub tracked_sessions: u32,
}

pub fn stats(list: &[Session]) -> HashMap<String, Stats> {
    let mut out: HashMap<String, Stats> = HashMap::new();
    for s in list {
        let e = out.entry(s.key.clone()).or_default();
        e.sessions += 1;
        e.last_played = Some(e.last_played.map_or(s.start, |l| l.max(s.start)));
        if let Some(d) = s.duration_ms {
            e.play_ms += d;
            e.tracked_sessions += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_and_stats() {
        let d = tempfile::tempdir().unwrap();
        let start = |s: &str, k: &str, at, tracked| Record::Start {
            session: s.into(),
            key: k.into(),
            at,
            tracked,
            command: "x".into(),
        };
        append(
            d.path(),
            &[
                start("a", "manual:m1", 1_000, true),
                Record::End {
                    session: "a".into(),
                    at: 61_000,
                    exit: Some(0),
                },
                start("b", "steam:70", 2_000, false),
                start("c", "manual:m1", 100_000, true),
            ],
        )
        .unwrap();
        std::fs::OpenOptions::new()
            .append(true)
            .open(path(d.path()))
            .unwrap()
            .write_all(b"{broken\n")
            .unwrap();
        let log = read(d.path()).unwrap();
        assert_eq!(log.bad_lines, 1);
        let s = sessions(&log);
        assert_eq!(
            s.iter().map(|x| x.session.as_str()).collect::<Vec<_>>(),
            ["c", "b", "a"]
        );
        assert_eq!(s[2].duration_ms, Some(60_000));
        assert_eq!(s[0].duration_ms, None);
        let st = stats(&s);
        assert_eq!(st["manual:m1"].play_ms, 60_000);
        assert_eq!(st["manual:m1"].sessions, 2);
        assert_eq!(st["manual:m1"].last_played, Some(100_000));
        assert_eq!(st["steam:70"].play_ms, 0);
        assert_eq!(st["steam:70"].tracked_sessions, 0);
    }
}
