use crate::carve::{Outcome, Report, Status};
use crate::fs::FsReport;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub const KEEP: usize = 200;
pub const FILE: &str = "history.jsonl";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    #[serde(default = "carve_mode")]
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition: Option<u32>,
    pub at: u64,
    pub source: String,
    pub source_size: u64,
    pub output: String,
    pub scanned: u64,
    pub found: usize,
    pub complete: usize,
    pub truncated: usize,
    pub outcome: Outcome,
    pub error: Option<String>,
    pub duration_ms: u64,
}

fn carve_mode() -> String {
    "carve".into()
}

pub fn fs_entry(r: &FsReport) -> Entry {
    let written = r.written();
    Entry {
        id: r.id.clone(),
        mode: r.mode.clone(),
        partition: Some(r.partition),
        at: r.started,
        source: r.source.clone(),
        source_size: r.source_size,
        output: r.output.clone(),
        scanned: 0,
        found: r.files.len(),
        complete: written,
        truncated: r.files.len() - written,
        outcome: r.outcome,
        error: r.error.clone(),
        duration_ms: r.duration_ms,
    }
}

pub fn entry(r: &Report) -> Entry {
    let complete = r.complete();
    Entry {
        id: r.id.clone(),
        mode: carve_mode(),
        partition: None,
        at: r.started,
        source: r.source.clone(),
        source_size: r.source_size,
        output: r.output.clone(),
        scanned: r.scanned,
        found: r.files.len(),
        complete,
        truncated: r
            .files
            .iter()
            .filter(|f| f.status == Status::Truncated)
            .count(),
        outcome: r.outcome,
        error: r.error.clone(),
        duration_ms: r.duration_ms,
    }
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

pub fn read(dir: &Path) -> Result<Vec<Entry>, String> {
    let f = match fs::File::open(path(dir)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("cannot read history: {e}")),
    };
    Ok(BufReader::new(f)
        .lines()
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str(&l).ok())
        .collect())
}

pub fn append(dir: &Path, e: &Entry, keep: usize) -> Result<(), String> {
    let err = |x: std::io::Error| format!("cannot write history: {x}");
    fs::create_dir_all(dir).map_err(|x| format!("cannot create {}: {x}", dir.display()))?;
    let line = serde_json::to_string(e).map_err(|x| x.to_string())?;
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path(dir))
        .and_then(|mut f| writeln!(f, "{line}"))
        .map_err(err)?;
    let all = read(dir)?;
    if all.len() > keep {
        let tmp = dir.join(format!("{FILE}.tmp"));
        let mut out = String::new();
        for x in &all[all.len() - keep..] {
            out.push_str(&serde_json::to_string(x).map_err(|x| x.to_string())?);
            out.push('\n');
        }
        fs::write(&tmp, out).map_err(err)?;
        fs::rename(&tmp, path(dir)).map_err(err)?;
    }
    Ok(())
}
