use crate::telemetry::{Sample, SystemInfo};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Capture {
    pub source: String,
    pub source_detail: String,
    pub app: String,
    pub frametimes: Vec<f32>,
    pub dropped: u64,
    pub sampled: bool,
    pub samples: Vec<Sample>,
    pub unavailable: BTreeMap<String, String>,
    pub telemetry_source: String,
    pub system: Option<SystemInfo>,
    pub warnings: Vec<String>,
    pub started_ms: i64,
    pub synthetic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    PresentMon,
    MangoHud,
    MangoHudSummary,
    Unknown,
}

pub fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            '\r' | '\n' if !quoted => {}
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|s| s.trim().to_string()).collect()
}

pub fn detect(text: &str) -> Format {
    for line in text.lines().take(12) {
        let l = line
            .trim_start_matches('\u{feff}')
            .trim()
            .to_ascii_lowercase();
        if l.starts_with("0.1% min fps") {
            return Format::MangoHudSummary;
        }
        if l.starts_with("fps,frametime") || l.starts_with("os,cpu,gpu") {
            return Format::MangoHud;
        }
        let cols = split_csv(&l);
        if cols.iter().any(|c| c == "application")
            && cols
                .iter()
                .any(|c| c == "msbetweenpresents" || c == "msbetweenappstart")
        {
            return Format::PresentMon;
        }
    }
    Format::Unknown
}

pub const MAX_IMPORT_BYTES: u64 = 512 * 1024 * 1024;

pub fn read_text(path: &Path) -> Result<String> {
    let meta = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
    if !meta.is_file() {
        return Err(
            Error::new("not_file", format!("{} is not a file", path.display()))
                .with("path", path.display().to_string()),
        );
    }
    if meta.len() > MAX_IMPORT_BYTES {
        return Err(Error::new("too_large", "the file is larger than 512 MiB")
            .with("path", path.display().to_string()));
    }
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, &e))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
