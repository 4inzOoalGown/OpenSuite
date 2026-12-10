use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub const LOG_FILE: &str = "transfers.jsonl";
pub const KEEP: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Failure {
    pub path: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct FolderReport {
    pub folder: String,
    pub state: String,
    pub files_in: u64,
    pub deleted: u64,
    pub conflicts: u64,
    pub meta: u64,
    pub bytes_in: u64,
    pub reused: u64,
    pub resumed: u64,
    pub remote_files: u64,
    pub needed: u64,
    pub skipped_deletes: u64,
    pub failed: Vec<Failure>,
    pub scan_ms: i64,
    pub ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Session {
    pub id: String,
    pub device: String,
    pub device_name: String,
    pub address: String,
    pub outgoing: bool,
    pub start: i64,
    pub end: i64,
    pub ok: bool,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub blocks_out: u64,
    pub files_in: u64,
    pub folders: Vec<FolderReport>,
}

impl Session {
    pub fn duration_ms(&self) -> i64 {
        (self.end - self.start).max(0)
    }
}

pub fn path(data: &Path) -> PathBuf {
    data.join(LOG_FILE)
}

pub fn append(data: &Path, s: &Session) -> Result<()> {
    let p = path(data);
    let _l = crate::config::FileLock::acquire(&data.join("transfers.lock"))?;
    let mut line = serde_json::to_vec(s).map_err(|e| Error::new("io", e.to_string()))?;
    line.push(b'\n');
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
        .map_err(|e| Error::io(&p, &e))?;
    f.write_all(&line).map_err(|e| Error::io(&p, &e))?;
    drop(f);
    if std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0) > 8 << 20 {
        let all = read(data, usize::MAX)?;
        let keep = &all[..all.len().min(KEEP)];
        let mut out = vec![];
        for s in keep.iter().rev() {
            out.extend(serde_json::to_vec(s).map_err(|e| Error::new("io", e.to_string()))?);
            out.push(b'\n');
        }
        crate::write_atomic(&p, &out)?;
    }
    Ok(())
}

pub fn read(data: &Path, limit: usize) -> Result<Vec<Session>> {
    let p = path(data);
    let f = match std::fs::File::open(&p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(Error::io(&p, &e)),
    };
    let mut v: Vec<Session> = std::io::BufReader::new(f)
        .lines()
        .map_while(|l| l.ok())
        .filter_map(|l| serde_json::from_str(&l).ok())
        .collect();
    v.reverse();
    v.truncate(limit);
    Ok(v)
}
