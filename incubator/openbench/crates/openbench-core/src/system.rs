use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use sysinfo::{Components, CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub cpu_model: String,
    pub cpu_vendor: String,
    pub physical_cores: Option<usize>,
    pub logical_threads: usize,
    pub cpu_mhz: Option<u64>,
    pub ram_total: u64,
    pub ram_available: u64,
    pub os_name: String,
    pub os_version: String,
    pub kernel: String,
    pub arch: String,
    pub virtualized: Option<bool>,
    pub cpu_temp_c: Option<f32>,
    pub cpu_temp_sensor: Option<String>,
    pub cpu_temp_note: Option<String>,
    pub storage: Option<StorageInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StorageInfo {
    pub folder: String,
    pub mount_point: Option<String>,
    pub device: Option<String>,
    pub file_system: Option<String>,
    pub kind: String,
    pub total: Option<u64>,
    pub available: Option<u64>,
    pub removable: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub celsius: Option<f32>,
    pub sensor: Option<String>,
    pub note: Option<String>,
}

pub type TempSource = Arc<dyn Fn() -> Reading + Send + Sync>;

const CPU_SENSORS: &[&str] = &[
    "k10temp tctl",
    "k10temp tdie",
    "zenpower tdie",
    "zenpower tctl",
    "coretemp package id 0",
    "x86_pkg_temp",
    "cpu_thermal",
    "cpu-thermal",
    "cpu thermal",
    "soc_thermal",
    "k10temp",
    "coretemp",
    "cpu",
];

pub fn pick_cpu_sensor(temps: &[(String, f32)]) -> Option<(String, f32)> {
    for want in CPU_SENSORS {
        let best = temps
            .iter()
            .filter(|(l, c)| {
                l.to_lowercase().starts_with(want) && c.is_finite() && *c > -50.0 && *c < 150.0
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(b) = best {
            return Some(b.clone());
        }
    }
    None
}

pub fn read_cpu_temp() -> Reading {
    let comps = Components::new_with_refreshed_list();
    let temps: Vec<(String, f32)> = comps
        .list()
        .iter()
        .filter_map(|c| c.temperature().map(|t| (c.label().to_string(), t)))
        .collect();
    match pick_cpu_sensor(&temps) {
        Some((l, c)) => Reading {
            celsius: Some(c),
            sensor: Some(l),
            note: None,
        },
        None => Reading {
            celsius: None,
            sensor: None,
            note: Some(if temps.is_empty() {
                "no temperature sensors are exposed to this user".into()
            } else {
                format!("no processor sensor among {} exposed sensors", temps.len())
            }),
        },
    }
}

pub fn system_temp() -> TempSource {
    Arc::new(read_cpu_temp)
}

pub fn fixed_temp(c: f32) -> TempSource {
    Arc::new(move || Reading {
        celsius: Some(c),
        sensor: Some("simulated".into()),
        note: Some("simulated temperature (test option)".into()),
    })
}

fn virtualized() -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        let flags = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        Some(
            flags
                .lines()
                .any(|l| l.starts_with("flags") && l.split_whitespace().any(|f| f == "hypervisor")),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

pub fn storage_info(folder: &Path) -> StorageInfo {
    let disks = Disks::new_with_refreshed_list();
    let canon = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let best = disks
        .list()
        .iter()
        .filter(|d| canon.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len());
    match best {
        Some(d) => StorageInfo {
            folder: folder.display().to_string(),
            mount_point: Some(d.mount_point().display().to_string()),
            device: Some(d.name().to_string_lossy().to_string()),
            file_system: Some(d.file_system().to_string_lossy().to_string()),
            kind: match d.kind() {
                sysinfo::DiskKind::SSD => "ssd".into(),
                sysinfo::DiskKind::HDD => "hdd".into(),
                _ => "unknown".into(),
            },
            total: Some(d.total_space()),
            available: Some(d.available_space()),
            removable: Some(d.is_removable()),
        },
        None => StorageInfo {
            folder: folder.display().to_string(),
            mount_point: None,
            device: None,
            file_system: None,
            kind: "unknown".into(),
            total: None,
            available: crate::storage::free_space(folder).ok(),
            removable: None,
        },
    }
}

pub fn inventory(folder: Option<&Path>, temp: &TempSource) -> Inventory {
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_frequency())
            .with_memory(MemoryRefreshKind::everything()),
    );
    sys.refresh_memory();
    let cpus = sys.cpus();
    let model = cpus
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into());
    let mhz = cpus.iter().map(|c| c.frequency()).max().filter(|m| *m > 0);
    let r = temp();
    Inventory {
        cpu_model: model,
        cpu_vendor: cpus
            .first()
            .map(|c| c.vendor_id().to_string())
            .unwrap_or_default(),
        physical_cores: System::physical_core_count(),
        logical_threads: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(cpus.len().max(1)),
        cpu_mhz: mhz,
        ram_total: sys.total_memory(),
        ram_available: sys.available_memory(),
        os_name: System::name().unwrap_or_else(|| std::env::consts::OS.into()),
        os_version: System::os_version().unwrap_or_default(),
        kernel: System::kernel_version().unwrap_or_default(),
        arch: std::env::consts::ARCH.into(),
        virtualized: virtualized(),
        cpu_temp_c: r.celsius,
        cpu_temp_sensor: r.sensor,
        cpu_temp_note: r.note,
        storage: folder.map(storage_info),
    }
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn picks_the_package_sensor() {
        let t = vec![
            ("nvme Composite".to_string(), 41.0),
            ("coretemp Core 0".to_string(), 55.0),
            ("coretemp Package id 0".to_string(), 58.0),
        ];
        assert_eq!(pick_cpu_sensor(&t).unwrap().1, 58.0);
        assert!(pick_cpu_sensor(&[("nvme".into(), 40.0)]).is_none());
        assert!(pick_cpu_sensor(&[("coretemp".into(), f32::NAN)]).is_none());
    }

    #[test]
    fn inventory_has_the_basics() {
        let i = inventory(Some(Path::new(".")), &fixed_temp(42.0));
        assert!(i.logical_threads >= 1);
        assert!(i.ram_total > 0);
        assert!(!i.cpu_model.is_empty());
        assert_eq!(i.cpu_temp_c, Some(42.0));
        assert!(i.storage.is_some());
    }
}
