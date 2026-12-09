pub mod history;
pub mod linux;
pub mod parse;
pub mod report;
pub mod service;
#[cfg(windows)]
pub mod windows;

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Avail<T> {
    Available {
        value: T,
    },
    Unavailable {
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
}

impl<T> Avail<T> {
    pub fn ok(value: T) -> Self {
        Avail::Available { value }
    }
    pub fn no(reason: impl Into<String>) -> Self {
        Avail::Unavailable {
            reason: reason.into(),
            code: None,
        }
    }
    pub fn coded(code: &str, reason: impl Into<String>) -> Self {
        Avail::Unavailable {
            reason: reason.into(),
            code: Some(code.into()),
        }
    }
    pub fn value(&self) -> Option<&T> {
        match self {
            Avail::Available { value } => Some(value),
            Avail::Unavailable { .. } => None,
        }
    }
    pub fn reason(&self) -> Option<&str> {
        match self {
            Avail::Available { .. } => None,
            Avail::Unavailable { reason, .. } => Some(reason),
        }
    }
    pub fn is_available(&self) -> bool {
        matches!(self, Avail::Available { .. })
    }
    pub fn same_reason<U>(&self) -> Avail<U> {
        match self {
            Avail::Available { .. } => Avail::no("not available"),
            Avail::Unavailable { reason, code } => Avail::Unavailable {
                reason: reason.clone(),
                code: code.clone(),
            },
        }
    }
    pub fn or_else(self, f: impl FnOnce() -> Avail<T>) -> Avail<T> {
        match self {
            Avail::Available { .. } => self,
            _ => f(),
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
    pub number: Avail<u32>,
    pub start: u64,
    pub size: u64,
    pub type_id: Avail<String>,
    pub kind: Avail<String>,
    pub label: Avail<String>,
    pub file_system: Avail<String>,
    pub mount: Avail<String>,
    pub used: Avail<u64>,
    pub free: Avail<u64>,
}

impl Partition {
    pub fn new(name: String, start: u64, size: u64) -> Partition {
        Partition {
            name,
            number: Avail::coded("not_reported", "partition number not reported"),
            start,
            size,
            type_id: Avail::coded("not_reported", "partition type not reported"),
            kind: Avail::coded("not_reported", "partition type not reported"),
            label: Avail::coded("not_reported", "partition name not reported"),
            file_system: Avail::coded("not_reported", "file system not reported"),
            mount: Avail::coded("not_mounted", "not mounted"),
            used: Avail::coded("not_mounted", "not mounted"),
            free: Avail::coded("not_mounted", "not mounted"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartAttribute {
    pub id: u8,
    pub name: String,
    pub flags: u16,
    pub prefailure: bool,
    pub current: u8,
    pub worst: u8,
    pub threshold: Avail<u8>,
    pub raw: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NvmeHealth {
    pub critical_warning: Avail<u8>,
    pub available_spare: Avail<u8>,
    pub available_spare_threshold: Avail<u8>,
    pub percentage_used: Avail<u8>,
    pub media_errors: Avail<u64>,
    pub data_read_bytes: Avail<u64>,
    pub data_written_bytes: Avail<u64>,
    pub unsafe_shutdowns: Avail<u64>,
    pub error_log_entries: Avail<u64>,
}

impl NvmeHealth {
    pub fn unavailable(code: &str, reason: &str) -> NvmeHealth {
        NvmeHealth {
            critical_warning: Avail::coded(code, reason),
            available_spare: Avail::coded(code, reason),
            available_spare_threshold: Avail::coded(code, reason),
            percentage_used: Avail::coded(code, reason),
            media_errors: Avail::coded(code, reason),
            data_read_bytes: Avail::coded(code, reason),
            data_written_bytes: Avail::coded(code, reason),
            unsafe_shutdowns: Avail::coded(code, reason),
            error_log_entries: Avail::coded(code, reason),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Health {
    pub temperature_c: Avail<f64>,
    pub warning_temperature_c: Avail<f64>,
    pub critical_temperature_c: Avail<f64>,
    pub power_on_hours: Avail<u64>,
    pub power_cycles: Avail<u64>,
    pub nvme: NvmeHealth,
    pub smart: Avail<Vec<SmartAttribute>>,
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
    pub sector_size: Avail<u32>,
    pub partition_style: Avail<String>,
    pub partitions: Vec<Partition>,
    pub mounts: Vec<String>,
    pub health: Health,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub collected: u64,
    pub platform: String,
    pub source: String,
    pub fixture: bool,
    pub volumes: Vec<Volume>,
    pub devices: Avail<Vec<Device>>,
}

pub const THIS_COMPUTER: &str = "this computer";

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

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

fn attach(p: &mut Partition, v: &Volume) {
    p.mount = Avail::ok(v.mount.clone());
    if !p.file_system.is_available() && !v.file_system.is_empty() {
        p.file_system = Avail::ok(v.file_system.clone());
    }
    p.used = Avail::ok(v.used);
    p.free = Avail::ok(v.available);
}

pub fn link_by_name(devices: &mut [Device], volumes: &[Volume]) {
    for v in volumes {
        let Some(dev) = v.name.strip_prefix("/dev/") else {
            continue;
        };
        for d in devices.iter_mut() {
            if d.name == dev {
                d.mounts.push(v.mount.clone());
            }
            for p in d.partitions.iter_mut().filter(|p| p.name == dev) {
                attach(p, v);
            }
        }
    }
}

pub fn link_by_extent(devices: &mut [Device], volume: &Volume, disk: &str, start: u64) {
    for d in devices.iter_mut().filter(|d| d.name == disk) {
        for p in d.partitions.iter_mut().filter(|p| p.start == start) {
            attach(p, volume);
        }
    }
}

pub fn fixture_volumes(root: &Path) -> Vec<Volume> {
    std::fs::read(root.join("volumes.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn inventory(fixture: Option<&Path>) -> Inventory {
    let collected = now();
    if let Some(root) = fixture {
        let volumes = fixture_volumes(root);
        let mut devices = linux::devices(root);
        link_by_name(&mut devices, &volumes);
        return Inventory {
            collected,
            platform: std::env::consts::OS.into(),
            source: format!("fixture: {}", root.display()),
            fixture: true,
            volumes,
            devices: Avail::ok(devices),
        };
    }
    let volumes = volumes();
    let devices = platform_devices(&volumes);
    Inventory {
        collected,
        platform: std::env::consts::OS.into(),
        source: THIS_COMPUTER.into(),
        fixture: false,
        volumes,
        devices,
    }
}

#[cfg(target_os = "linux")]
fn platform_devices(volumes: &[Volume]) -> Avail<Vec<Device>> {
    let mut d = linux::devices(Path::new("/sys"));
    link_by_name(&mut d, volumes);
    Avail::ok(d)
}

#[cfg(windows)]
fn platform_devices(volumes: &[Volume]) -> Avail<Vec<Device>> {
    let mut d = windows::devices();
    for v in volumes {
        if let Some((disk, start)) = windows::volume_extent(&v.mount) {
            link_by_extent(&mut d, v, &disk, start);
        }
    }
    Avail::ok(d)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn platform_devices(_: &[Volume]) -> Avail<Vec<Device>> {
    Avail::coded(
        "platform",
        "physical disk details are read on Linux and Windows only; volumes are listed on every platform",
    )
}

pub type Fail = (String, String);

pub fn fail(code: &str, reason: impl Into<String>) -> Fail {
    (code.into(), reason.into())
}

pub struct HealthInput {
    pub sensor: Avail<f64>,
    pub warning: Avail<f64>,
    pub critical: Avail<f64>,
    pub nvme: Result<parse::NvmeLog, Fail>,
    pub smart: Result<Vec<SmartAttribute>, Fail>,
}

fn from_fail<T>(f: &Fail) -> Avail<T> {
    Avail::coded(&f.0, f.1.clone())
}

pub fn build_health(i: HealthInput) -> Health {
    let primary: Fail = match (&i.nvme, &i.smart) {
        (Err(n), Err(s)) if n.0 == "not_nvme" => s.clone(),
        (Err(n), _) => n.clone(),
        (Ok(_), _) => fail("not_reported", "not reported"),
    };
    let attrs = i.smart.as_ref().ok();
    let pick = |nv: Option<u64>, ata: Option<u64>| match nv.or(ata) {
        Some(v) => Avail::ok(v),
        None => from_fail(&primary),
    };
    let log = i.nvme.as_ref().ok();
    let temperature_c = i.sensor.clone().or_else(|| {
        match log
            .and_then(|l| l.temperature_c)
            .or_else(|| attrs.and_then(|a| parse::ata_temperature(a)))
        {
            Some(t) => Avail::ok(t),
            None => i.sensor.clone(),
        }
    });
    let nvme = match &i.nvme {
        Ok(l) => {
            let pct = |v: Option<u8>| {
                v.map(Avail::ok)
                    .unwrap_or_else(|| Avail::coded("invalid_data", "value outside 0 to 100 %"))
            };
            NvmeHealth {
                critical_warning: Avail::ok(l.critical_warning),
                available_spare: pct(l.available_spare),
                available_spare_threshold: pct(l.available_spare_threshold),
                percentage_used: Avail::ok(l.percentage_used),
                media_errors: Avail::ok(l.media_errors),
                data_read_bytes: Avail::ok(l.data_read_bytes),
                data_written_bytes: Avail::ok(l.data_written_bytes),
                unsafe_shutdowns: Avail::ok(l.unsafe_shutdowns),
                error_log_entries: Avail::ok(l.error_log_entries),
            }
        }
        Err(f) => NvmeHealth::unavailable(&f.0, &f.1),
    };
    Health {
        temperature_c,
        warning_temperature_c: i.warning,
        critical_temperature_c: i.critical,
        power_on_hours: pick(
            log.map(|l| l.power_on_hours),
            attrs.and_then(|a| parse::ata_power_on_hours(a)),
        ),
        power_cycles: pick(
            log.map(|l| l.power_cycles),
            attrs.and_then(|a| parse::ata_power_cycles(a)),
        ),
        nvme,
        smart: match i.smart {
            Ok(a) => Avail::ok(a),
            Err(f) => from_fail(&f),
        },
    }
}
