use crate::assess::{raw, OFFLINE_UNCORRECTABLE, PENDING, REALLOCATED};
use crate::{Avail, Device, Health, Inventory};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const FILE: &str = "history.jsonl";
pub const FULL_DAYS: u64 = 7;
pub const KEEP_DAYS: u64 = 730;
pub const MAX_LINE: usize = 1024 * 1024;
pub const MAX_READ: u64 = 64 * 1024 * 1024;
const DAY: u64 = 86_400;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    pub key: String,
    pub name: String,
    pub temperature_c: Option<f64>,
    pub power_on_hours: Option<u64>,
    pub power_cycles: Option<u64>,
    pub percentage_used: Option<u8>,
    pub available_spare: Option<u8>,
    pub media_errors: Option<u64>,
    pub data_written_bytes: Option<u64>,
    pub data_read_bytes: Option<u64>,
    #[serde(default)]
    pub reallocated_sectors: Option<u64>,
    #[serde(default)]
    pub pending_sectors: Option<u64>,
    #[serde(default)]
    pub offline_uncorrectable: Option<u64>,
    #[serde(default)]
    pub uncorrected_errors: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub at: u64,
    pub source: String,
    pub devices: Vec<DeviceSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Loaded {
    pub snapshots: Vec<Snapshot>,
    pub skipped: usize,
    pub truncated: bool,
}

pub fn device_key(d: &Device) -> String {
    match d.serial.value() {
        Some(s) => format!("{}#{}", d.name, s),
        None => d.name.clone(),
    }
}

fn v<T: Copy>(a: &Avail<T>) -> Option<T> {
    a.value().copied()
}

pub fn uncorrected_errors(h: &Health) -> Option<u64> {
    match (
        v(&h.errors.read_uncorrected),
        v(&h.errors.write_uncorrected),
    ) {
        (None, None) => None,
        (r, w) => Some(r.unwrap_or(0).saturating_add(w.unwrap_or(0))),
    }
}

pub fn snapshot(inv: &Inventory) -> Snapshot {
    let devices = inv
        .devices
        .value()
        .map(|list| {
            list.iter()
                .map(|d| DeviceSnapshot {
                    key: device_key(d),
                    name: d.name.clone(),
                    temperature_c: v(&d.health.temperature_c),
                    power_on_hours: v(&d.health.power_on_hours),
                    power_cycles: v(&d.health.power_cycles),
                    percentage_used: v(&d.health.wear_percent),
                    available_spare: v(&d.health.nvme.available_spare),
                    media_errors: v(&d.health.nvme.media_errors),
                    data_written_bytes: v(&d.health.nvme.data_written_bytes),
                    data_read_bytes: v(&d.health.nvme.data_read_bytes),
                    reallocated_sectors: raw(&d.health, REALLOCATED),
                    pending_sectors: raw(&d.health, PENDING),
                    offline_uncorrectable: raw(&d.health, OFFLINE_UNCORRECTABLE),
                    uncorrected_errors: uncorrected_errors(&d.health),
                })
                .collect()
        })
        .unwrap_or_default();
    Snapshot {
        at: inv.collected,
        source: inv.source.clone(),
        devices,
    }
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

enum Line {
    Blank,
    Good(Snapshot),
    Damaged,
}

fn next_line(r: &mut impl BufRead, buf: &mut Vec<u8>) -> io::Result<Option<(u64, Line)>> {
    buf.clear();
    let mut len = 0u64;
    let mut too_long = false;
    loop {
        let part = r.fill_buf()?;
        if part.is_empty() {
            break;
        }
        let end = part.iter().position(|b| *b == b'\n');
        let take = end.map_or(part.len(), |i| i + 1);
        if buf.len() + take > MAX_LINE {
            too_long = true;
        } else if !too_long {
            buf.extend_from_slice(&part[..take]);
        }
        r.consume(take);
        len += take as u64;
        if end.is_some() {
            break;
        }
    }
    if len == 0 {
        return Ok(None);
    }
    let line = if too_long {
        Line::Damaged
    } else if buf.trim_ascii().is_empty() {
        Line::Blank
    } else {
        serde_json::from_slice(buf).map_or(Line::Damaged, Line::Good)
    };
    Ok(Some((len, line)))
}

pub fn load(dir: &Path) -> Result<Loaded, String> {
    let err = |e: io::Error| format!("cannot read history: {e}");
    let mut f = match File::open(path(dir)) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Loaded::default()),
        Err(e) => return Err(err(e)),
    };
    let size = f.metadata().map_err(err)?.len();
    let mut out = Loaded {
        truncated: size > MAX_READ,
        ..Loaded::default()
    };
    if out.truncated {
        f.seek(SeekFrom::Start(size - MAX_READ)).map_err(err)?;
    }
    let mut r = BufReader::new(f.take(MAX_READ));
    let mut buf = vec![];
    if out.truncated {
        next_line(&mut r, &mut buf).map_err(err)?;
    }
    while let Some((_, line)) = next_line(&mut r, &mut buf).map_err(err)? {
        match line {
            Line::Blank => {}
            Line::Good(s) => out.snapshots.push(s),
            Line::Damaged => out.skipped += 1,
        }
    }
    Ok(out)
}

pub fn read(dir: &Path) -> Result<Vec<Snapshot>, String> {
    load(dir).map(|l| l.snapshots)
}

struct Span {
    len: u64,
    keep: bool,
}

fn plan(f: &File, now: u64) -> io::Result<Vec<Span>> {
    let mut r = BufReader::new(f);
    let mut buf = vec![];
    let mut spans: Vec<Span> = vec![];
    let mut newest: HashMap<(u64, String, Vec<String>), (u64, usize)> = HashMap::new();
    while let Some((len, line)) = next_line(&mut r, &mut buf)? {
        let i = spans.len();
        let keep = match line {
            Line::Blank | Line::Damaged => true,
            Line::Good(s) => {
                let age = now.saturating_sub(s.at);
                if age > KEEP_DAYS * DAY {
                    false
                } else if age <= FULL_DAYS * DAY {
                    true
                } else {
                    let mut drives: Vec<String> = s.devices.into_iter().map(|d| d.key).collect();
                    drives.sort();
                    let slot = newest
                        .entry((s.at / DAY, s.source, drives))
                        .or_insert((s.at, i));
                    if slot.1 != i && s.at >= slot.0 {
                        spans[slot.1].keep = false;
                        *slot = (s.at, i);
                    }
                    slot.1 == i
                }
            }
        };
        spans.push(Span { len, keep });
    }
    Ok(spans)
}

fn thin(dir: &Path, now: u64) -> io::Result<()> {
    let file = path(dir);
    let mut src = File::open(&file)?;
    let spans = plan(&src, now)?;
    if spans.iter().all(|s| s.keep) {
        return Ok(());
    }
    let total: u64 = spans.iter().map(|s| s.len).sum();
    let tmp = dir.join(format!("{FILE}.tmp"));
    {
        src.seek(SeekFrom::Start(0))?;
        let mut r = BufReader::new(&src);
        let mut out = BufWriter::new(File::create(&tmp)?);
        for s in &spans {
            let mut part = (&mut r).take(s.len);
            let n = if s.keep {
                io::copy(&mut part, &mut out)?
            } else {
                io::copy(&mut part, &mut io::sink())?
            };
            if n != s.len {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    }
    drop(src);
    if fs::metadata(&file)?.len() != total {
        return fs::remove_file(&tmp);
    }
    fs::rename(&tmp, &file)
}

fn ends_open(file: &Path) -> io::Result<bool> {
    let mut f = File::open(file)?;
    if f.metadata()?.len() == 0 {
        return Ok(false);
    }
    f.seek(SeekFrom::End(-1))?;
    let mut last = [0u8; 1];
    f.read_exact(&mut last)?;
    Ok(last[0] != b'\n')
}

pub fn append(dir: &Path, s: &Snapshot) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let mut line = serde_json::to_string(s).map_err(|e| e.to_string())?;
    line.push('\n');
    let err = |e: io::Error| format!("cannot write history: {e}");
    let file = path(dir);
    if file.exists() && ends_open(&file).map_err(err)? {
        line.insert(0, '\n');
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut f| f.write_all(line.as_bytes()))
        .map_err(err)?;
    thin(dir, s.at).map_err(err)
}
