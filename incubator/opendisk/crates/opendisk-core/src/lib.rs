pub mod linux;

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Avail<T> {
    Available { value: T },
    Unavailable { reason: String },
}

impl<T> Avail<T> {
    pub fn ok(value: T) -> Self {
        Avail::Available { value }
    }
    pub fn no(reason: impl Into<String>) -> Self {
        Avail::Unavailable {
            reason: reason.into(),
        }
    }
    pub fn value(&self) -> Option<&T> {
        match self {
            Avail::Available { value } => Some(value),
            Avail::Unavailable { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    pub mount: String,
    pub name: String,
    pub file_system: String,
    pub total: u64,
    pub available: u64,
    pub used: u64,
    pub kind: String,
    pub removable: bool,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Partition {
    pub name: String,
    pub start: u64,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    pub size: u64,
    pub model: Avail<String>,
    pub vendor: Avail<String>,
    pub serial: Avail<String>,
    pub firmware: Avail<String>,
    pub transport: Avail<String>,
    pub rotational: Avail<bool>,
    pub removable: bool,
    pub read_only: bool,
    pub partitions: Vec<Partition>,
    pub temperature_c: Avail<f64>,
    pub health: Avail<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub collected: u64,
    pub platform: String,
    pub source: String,
    pub volumes: Vec<Volume>,
    pub devices: Avail<Vec<Device>>,
}

pub const HEALTH_REASON: &str =
    "SMART and NVMe health logs need administrator rights and a vendor-neutral reader; this version does not read them";

pub fn volumes() -> Vec<Volume> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut out: Vec<Volume> = disks
        .list()
        .iter()
        .map(|d| Volume {
            mount: d.mount_point().to_string_lossy().into_owned(),
            name: d.name().to_string_lossy().into_owned(),
            file_system: d.file_system().to_string_lossy().into_owned(),
            total: d.total_space(),
            available: d.available_space(),
            used: d.total_space().saturating_sub(d.available_space()),
            kind: match d.kind() {
                sysinfo::DiskKind::SSD => "ssd".into(),
                sysinfo::DiskKind::HDD => "hdd".into(),
                _ => "unknown".into(),
            },
            removable: d.is_removable(),
            read_only: d.is_read_only(),
        })
        .collect();
    out.sort_by(|a, b| a.mount.cmp(&b.mount));
    out
}

pub fn inventory(sysfs: Option<&Path>) -> Inventory {
    let collected = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (devices, source) = match sysfs {
        Some(root) => (Avail::ok(linux::devices(root)), format!("fixture {}", root.display())),
        None if cfg!(target_os = "linux") => (Avail::ok(linux::devices(Path::new("/sys"))), "this computer".into()),
        None => (
            Avail::no("physical disk details are only read on Linux in this version; volumes are listed on every platform"),
            "this computer".into(),
        ),
    };
    Inventory {
        collected,
        platform: std::env::consts::OS.into(),
        source,
        volumes: if sysfs.is_some() { vec![] } else { volumes() },
        devices,
    }
}
