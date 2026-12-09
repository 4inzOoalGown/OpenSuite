use crate::{Avail, Device, Inventory};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub const KEEP: usize = 500;
pub const FILE: &str = "history.jsonl";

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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub at: u64,
    pub source: String,
    pub devices: Vec<DeviceSnapshot>,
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
                    percentage_used: v(&d.health.nvme.percentage_used),
                    available_spare: v(&d.health.nvme.available_spare),
                    media_errors: v(&d.health.nvme.media_errors),
                    data_written_bytes: v(&d.health.nvme.data_written_bytes),
                    data_read_bytes: v(&d.health.nvme.data_read_bytes),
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

pub fn read(dir: &Path) -> Result<Vec<Snapshot>, String> {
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

pub fn append(dir: &Path, s: &Snapshot, keep: usize) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let line = serde_json::to_string(s).map_err(|e| e.to_string())?;
    {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path(dir))
            .map_err(|e| format!("cannot write history: {e}"))?;
        writeln!(f, "{line}").map_err(|e| format!("cannot write history: {e}"))?;
    }
    let all = read(dir)?;
    if all.len() > keep {
        let tmp = dir.join(format!("{FILE}.tmp"));
        let mut out = String::new();
        for s in &all[all.len() - keep..] {
            out.push_str(&serde_json::to_string(s).map_err(|e| e.to_string())?);
            out.push('\n');
        }
        fs::write(&tmp, out).map_err(|e| format!("cannot write history: {e}"))?;
        fs::rename(&tmp, path(dir)).map_err(|e| format!("cannot write history: {e}"))?;
    }
    Ok(())
}
