use crate::export::civil;
use crate::linux;
#[cfg(target_os = "linux")]
use crate::linux_roots_from_env;
use crate::model::{Device, Origin, Platform};
use crate::text::{self, Lang};
use crate::windows::cim_date;
use crate::{fixture_text, now, Mode, EXAMPLE_FIXTURE};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const CONNECTION_FAILED: &str = "WMI connection failed";
pub const Q_SYSTEM: &str =
    "SELECT Manufacturer, Model, TotalPhysicalMemory FROM Win32_ComputerSystem";
pub const Q_BOARD: &str = "SELECT Manufacturer, Product, Version FROM Win32_BaseBoard";
pub const Q_BIOS: &str = "SELECT Manufacturer, SMBIOSBIOSVersion, ReleaseDate FROM Win32_BIOS";
pub const Q_OS: &str =
    "SELECT Caption, Version, BuildNumber, OSArchitecture FROM Win32_OperatingSystem";
pub const Q_CPU: &str =
    "SELECT Name, NumberOfCores, NumberOfLogicalProcessors FROM Win32_Processor";
pub const Q_MEMORY: &str = "SELECT Capacity, Speed, ConfiguredClockSpeed, DeviceLocator, BankLabel, SMBIOSMemoryType FROM Win32_PhysicalMemory";
pub const Q_VIDEO: &str = "SELECT Name, DriverVersion, DriverDate FROM Win32_VideoController";
pub const Q_DISK: &str = "SELECT Model, Size, InterfaceType FROM Win32_DiskDrive";
pub const Q_PHYSICAL_DISK: &str =
    "SELECT FriendlyName, Size, MediaType, BusType FROM MSFT_PhysicalDisk";
pub const Q_NETWORK: &str = "SELECT Name, Manufacturer, PhysicalAdapter FROM Win32_NetworkAdapter WHERE PhysicalAdapter = TRUE";
pub const QUERIES: &[&str] = &[
    Q_SYSTEM,
    Q_BOARD,
    Q_BIOS,
    Q_OS,
    Q_CPU,
    Q_MEMORY,
    Q_VIDEO,
    Q_DISK,
    Q_PHYSICAL_DISK,
    Q_NETWORK,
];

const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_TEXT: usize = 200;
const MAX_ROWS: usize = 256;

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_ComputerSystem", rename_all = "PascalCase")]
pub struct SystemRow {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub total_physical_memory: Option<u64>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_BaseBoard", rename_all = "PascalCase")]
pub struct BoardRow {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_BIOS", rename_all = "PascalCase")]
pub struct BiosRow {
    pub manufacturer: Option<String>,
    #[serde(rename = "SMBIOSBIOSVersion")]
    pub version: Option<String>,
    pub release_date: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_OperatingSystem", rename_all = "PascalCase")]
pub struct OsRow {
    pub caption: Option<String>,
    pub version: Option<String>,
    pub build_number: Option<String>,
    #[serde(rename = "OSArchitecture")]
    pub architecture: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_Processor", rename_all = "PascalCase")]
pub struct CpuRow {
    pub name: Option<String>,
    pub number_of_cores: Option<u32>,
    pub number_of_logical_processors: Option<u32>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_PhysicalMemory", rename_all = "PascalCase")]
pub struct MemoryRow {
    pub capacity: Option<u64>,
    pub speed: Option<u32>,
    pub configured_clock_speed: Option<u32>,
    pub device_locator: Option<String>,
    pub bank_label: Option<String>,
    #[serde(rename = "SMBIOSMemoryType")]
    pub memory_type: Option<u32>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_VideoController", rename_all = "PascalCase")]
pub struct VideoRow {
    pub name: Option<String>,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_DiskDrive", rename_all = "PascalCase")]
pub struct DiskRow {
    pub model: Option<String>,
    pub size: Option<u64>,
    pub interface_type: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "MSFT_PhysicalDisk", rename_all = "PascalCase")]
pub struct PhysicalDiskRow {
    pub friendly_name: Option<String>,
    pub size: Option<u64>,
    pub media_type: Option<u32>,
    pub bus_type: Option<u32>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_NetworkAdapter", rename_all = "PascalCase")]
pub struct NetworkRow {
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub physical_adapter: Option<bool>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(default)]
pub struct WmiComputer {
    pub system: Vec<SystemRow>,
    pub board: Vec<BoardRow>,
    pub bios: Vec<BiosRow>,
    pub os: Vec<OsRow>,
    pub cpu: Vec<CpuRow>,
    pub memory: Vec<MemoryRow>,
    pub video: Vec<VideoRow>,
    pub physical_disks: Vec<PhysicalDiskRow>,
    pub disks: Vec<DiskRow>,
    pub network: Vec<NetworkRow>,
    pub errors: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    NotReported,
    NeedsRoot,
    Failed,
}

pub type Got<T> = Result<T, Missing>;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Cpu {
    pub name: Option<String>,
    pub sockets: u32,
    pub cores: Option<u32>,
    pub threads: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MemoryModule {
    pub slot: Option<String>,
    pub size: Option<u64>,
    pub speed: Option<u32>,
    pub kind: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Graphics {
    pub name: String,
    pub driver: Option<String>,
    pub version: Option<String>,
    pub date: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    pub model: Option<String>,
    pub size: Option<u64>,
    pub kind: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Network {
    pub name: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub platform: Platform,
    pub manufacturer: Got<String>,
    pub model: Got<String>,
    pub board: Got<String>,
    pub firmware: Got<String>,
    pub firmware_date: Got<String>,
    pub firmware_kind: Option<&'static str>,
    pub os: Got<String>,
    pub os_version: Got<String>,
    pub build: Got<String>,
    pub architecture: Got<String>,
    pub cpus: Got<Vec<Cpu>>,
    pub usable_memory: Got<u64>,
    pub memory: Got<Vec<MemoryModule>>,
    pub graphics: Got<Vec<Graphics>>,
    pub disks: Got<Vec<Disk>>,
    pub network: Got<Vec<Network>>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub value: Option<String>,
    pub missing: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Section {
    pub id: &'static str,
    pub title: String,
    pub rows: Vec<Row>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Computer {
    pub platform: Option<Platform>,
    pub origin: Origin,
    pub fixture: Option<String>,
    pub notice: Option<String>,
    pub errors: Vec<String>,
    pub source: String,
    pub collected_at: i64,
    pub left_out: String,
    pub sections: Vec<Section>,
    pub text: String,
}

const PLACEHOLDERS: &[&str] = &[
    "to be filled by o.e.m.",
    "default string",
    "system manufacturer",
    "system product name",
    "system version",
    "not applicable",
    "not specified",
    "not available",
    "undefined",
    "unknown",
    "none",
    "n/a",
    "o.e.m.",
    "oem",
];

fn clean(s: &str) -> Option<String> {
    let s: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.chars().take(MAX_TEXT).collect();
    (!s.is_empty() && !PLACEHOLDERS.contains(&s.to_lowercase().as_str())).then_some(s)
}

fn opt(s: &Option<String>) -> Option<String> {
    s.as_deref().and_then(clean)
}

fn joined(parts: &[Option<String>]) -> Option<String> {
    let v: Vec<&str> = parts.iter().flatten().map(String::as_str).collect();
    (!v.is_empty()).then(|| v.join(" "))
}

fn memory_kind(code: u32) -> Option<&'static str> {
    Some(match code {
        20 => "DDR",
        21 => "DDR2",
        24 => "DDR3",
        26 => "DDR4",
        27 => "LPDDR",
        28 => "LPDDR2",
        29 => "LPDDR3",
        30 => "LPDDR4",
        34 => "DDR5",
        35 => "LPDDR5",
        _ => return None,
    })
}

fn disk_kind(media: Option<u32>, bus: Option<u32>) -> Option<String> {
    let media = match media {
        Some(3) => Some("HDD"),
        Some(4) => Some("SSD"),
        _ => None,
    };
    let bus = match bus {
        Some(1) => Some("SCSI"),
        Some(3) => Some("ATA"),
        Some(7) => Some("USB"),
        Some(8) => Some("RAID"),
        Some(9) => Some("iSCSI"),
        Some(10) => Some("SAS"),
        Some(11) => Some("SATA"),
        Some(12) => Some("SD"),
        Some(13) => Some("MMC"),
        Some(14 | 15) => Some("virtual"),
        Some(17) => Some("NVMe"),
        _ => None,
    };
    kind_text(media, bus)
}

fn kind_text(media: Option<&str>, bus: Option<&str>) -> Option<String> {
    match (media, bus) {
        (Some(m), Some(b)) => Some(format!("{m} ({b})")),
        (m, b) => m.or(b).map(str::to_string),
    }
}

pub fn windows_facts(c: &WmiComputer) -> Facts {
    let miss = |class: &str| {
        let failed = c.errors.iter().any(|e| {
            e.starts_with(CONNECTION_FAILED)
                || e.strip_prefix(class).is_some_and(|r| r.starts_with(':'))
        });
        if failed {
            Missing::Failed
        } else {
            Missing::NotReported
        }
    };
    fn many<T>(v: Vec<T>, m: Missing) -> Got<Vec<T>> {
        if v.is_empty() {
            Err(m)
        } else {
            Ok(v)
        }
    }
    let sys = c.system.first();
    let no_sys = miss("Win32_ComputerSystem");
    let bios = c.bios.first();
    let no_bios = miss("Win32_BIOS");
    let os = c.os.first();
    let no_os = miss("Win32_OperatingSystem");
    let cpus = c
        .cpu
        .iter()
        .take(MAX_ROWS)
        .map(|r| Cpu {
            name: opt(&r.name),
            sockets: 1,
            cores: r.number_of_cores.filter(|n| *n > 0),
            threads: r.number_of_logical_processors.filter(|n| *n > 0),
        })
        .collect();
    let memory = c
        .memory
        .iter()
        .take(MAX_ROWS)
        .map(|r| {
            let slot = opt(&r.device_locator);
            let bank = opt(&r.bank_label).filter(|b| Some(b) != slot.as_ref());
            MemoryModule {
                slot: match (slot, bank) {
                    (Some(s), Some(b)) => Some(format!("{s} ({b})")),
                    (s, b) => s.or(b),
                },
                size: r.capacity.filter(|n| *n > 0),
                speed: r
                    .configured_clock_speed
                    .filter(|n| *n > 0)
                    .or(r.speed.filter(|n| *n > 0)),
                kind: r.memory_type.and_then(memory_kind).map(str::to_string),
            }
        })
        .collect();
    let graphics = c
        .video
        .iter()
        .take(MAX_ROWS)
        .filter_map(|r| {
            Some(Graphics {
                name: opt(&r.name)?,
                driver: None,
                version: opt(&r.driver_version),
                date: r.driver_date.as_deref().and_then(cim_date),
            })
        })
        .collect();
    let disks: Vec<Disk> = if c.physical_disks.is_empty() {
        c.disks
            .iter()
            .take(MAX_ROWS)
            .map(|r| Disk {
                model: opt(&r.model),
                size: r.size.filter(|n| *n > 0),
                kind: opt(&r.interface_type),
            })
            .collect()
    } else {
        c.physical_disks
            .iter()
            .take(MAX_ROWS)
            .map(|r| Disk {
                model: opt(&r.friendly_name),
                size: r.size.filter(|n| *n > 0),
                kind: disk_kind(r.media_type, r.bus_type),
            })
            .collect()
    };
    let network = c
        .network
        .iter()
        .filter(|r| r.physical_adapter == Some(true))
        .take(MAX_ROWS)
        .filter_map(|r| {
            Some(Network {
                name: opt(&r.name)?,
                detail: opt(&r.manufacturer),
            })
        })
        .collect();
    Facts {
        platform: Platform::Windows,
        manufacturer: sys.and_then(|r| opt(&r.manufacturer)).ok_or(no_sys),
        model: sys.and_then(|r| opt(&r.model)).ok_or(no_sys),
        board: c
            .board
            .first()
            .and_then(|r| joined(&[opt(&r.manufacturer), opt(&r.product), opt(&r.version)]))
            .ok_or(miss("Win32_BaseBoard")),
        firmware: bios
            .and_then(|r| Some((opt(&r.version)?, opt(&r.manufacturer))))
            .and_then(|(v, m)| joined(&[m, Some(v)]))
            .ok_or(no_bios),
        firmware_date: bios
            .and_then(|r| r.release_date.as_deref().and_then(cim_date))
            .ok_or(no_bios),
        firmware_kind: None,
        os: os.and_then(|r| opt(&r.caption)).ok_or(no_os),
        os_version: os.and_then(|r| opt(&r.version)).ok_or(no_os),
        build: os.and_then(|r| opt(&r.build_number)).ok_or(no_os),
        architecture: os.and_then(|r| opt(&r.architecture)).ok_or(no_os),
        cpus: many(cpus, miss("Win32_Processor")),
        usable_memory: sys
            .and_then(|r| r.total_physical_memory)
            .filter(|n| *n > 0)
            .ok_or(no_sys),
        memory: many(memory, miss("Win32_PhysicalMemory")),
        graphics: many(graphics, miss("Win32_VideoController")),
        disks: many(disks, miss("Win32_DiskDrive")),
        network: many(network, miss("Win32_NetworkAdapter")),
    }
}

#[derive(Clone, Debug)]
pub struct LinuxRoots {
    pub scan: linux::Roots,
    pub root: PathBuf,
}

fn read_file(p: &Path) -> Got<String> {
    let mut b = Vec::new();
    std::fs::File::open(p)
        .and_then(|f| f.take(MAX_FILE).read_to_end(&mut b))
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => Missing::NeedsRoot,
            std::io::ErrorKind::NotFound => Missing::NotReported,
            _ => Missing::Failed,
        })?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

fn read_line(p: &Path) -> Got<String> {
    read_file(p).and_then(|s| clean(&s.replace('\0', " ")).ok_or(Missing::NotReported))
}

fn os_release(text: &str) -> Option<String> {
    let get = |key: &str| {
        text.lines()
            .filter_map(|l| l.trim().split_once('='))
            .find(|(k, _)| *k == key)
            .and_then(|(_, v)| clean(v.trim().trim_matches(['"', '\''])))
    };
    get("PRETTY_NAME").or_else(|| joined(&[get("NAME"), get("VERSION_ID")]))
}

fn dmi_date(s: &str) -> Option<String> {
    let mut p = s.trim().split('/');
    let (m, d, y) = (p.next()?, p.next()?, p.next()?);
    if p.next().is_some() || m.len() != 2 || d.len() != 2 || y.len() != 4 {
        return None;
    }
    cim_date(&format!("{y}{m}{d}"))
}

fn cpu_info(text: &str) -> Option<Cpu> {
    let mut names = BTreeSet::new();
    let (mut sockets, mut cores) = (HashSet::new(), HashSet::new());
    let (mut threads, mut socket) = (0u32, None);
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k.trim() {
            "processor" if v.parse::<u32>().is_ok() => {
                threads += 1;
                socket = None;
            }
            "model name" => names.extend(clean(v)),
            "physical id" => {
                socket = v.parse::<u32>().ok();
                sockets.extend(socket);
            }
            "core id" => {
                if let (Some(s), Ok(c)) = (socket, v.parse::<u32>()) {
                    cores.insert((s, c));
                }
            }
            _ => {}
        }
    }
    let count = |n: usize| u32::try_from(n).ok().filter(|n| *n > 0);
    (threads > 0 || !names.is_empty()).then(|| Cpu {
        name: (!names.is_empty())
            .then(|| names.into_iter().take(4).collect::<Vec<_>>().join(" / ")),
        sockets: count(sockets.len()).unwrap_or(1),
        cores: count(cores.len()),
        threads: Some(threads).filter(|n| *n > 0),
    })
}

fn mem_total(text: &str) -> Option<u64> {
    let l = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
    let kib: u64 = l.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kib.checked_mul(1024)
}

fn entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn linux_disks(sys: &Path) -> Vec<Disk> {
    let mut out = Vec::new();
    for (name, p) in entries(&sys.join("block")) {
        let get = |f: &str| read_line(&p.join(f)).ok();
        let part = name.contains("boot") || name.contains("rpmb");
        if !p.join("device").exists() || name.starts_with("sr") || part {
            continue;
        }
        if get("hidden").as_deref() == Some("1") {
            continue;
        }
        let Some(size) = get("size")
            .and_then(|s| s.parse::<u64>().ok())
            .and_then(|n| n.checked_mul(512))
            .filter(|n| *n > 0)
        else {
            continue;
        };
        let real = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        let usb = real
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with("usb"));
        let bus = if name.starts_with("nvme") {
            Some("NVMe")
        } else if name.starts_with("vd") || name.starts_with("xvd") {
            Some("virtual")
        } else if name.starts_with("mmcblk") {
            Some("MMC")
        } else if usb {
            Some("USB")
        } else {
            None
        };
        let media = match get("queue/rotational").as_deref() {
            Some("0") if !matches!(bus, Some("virtual" | "MMC" | "USB")) => Some("SSD"),
            Some("1") if !matches!(bus, Some("virtual" | "USB")) => Some("HDD"),
            _ => None,
        };
        let vendor = get("device/vendor").filter(|v| v != "ATA" && !v.starts_with("0x"));
        out.push(Disk {
            model: joined(&[vendor, get("device/model").or_else(|| get("device/name"))]),
            size: Some(size),
            kind: kind_text(media, bus),
        });
        if out.len() >= MAX_ROWS {
            break;
        }
    }
    out
}

fn linux_network(sys: &Path, devices: &[Device]) -> Vec<Network> {
    let mut paths: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (_, p) in entries(&sys.join("class/net")) {
        let Ok(real) = std::fs::canonicalize(p.join("device")) else {
            continue;
        };
        let real = real.display().to_string();
        if paths.contains(&real) {
            continue;
        }
        let dev = devices.iter().find(|d| d.path.as_deref() == Some(&real));
        paths.push(real);
        let wifi = p.join("wireless").exists() || p.join("phy80211").exists();
        let driver = dev.and_then(|d| d.driver.as_deref()).and_then(clean);
        out.push(Network {
            name: dev
                .and_then(|d| clean(&d.name))
                .unwrap_or_else(|| "Network adapter".into()),
            detail: joined(&[
                Some(if wifi { "Wi-Fi" } else { "Ethernet" }.into()),
                driver.map(|d| format!("({d})")),
            ]),
        });
    }
    for d in devices {
        let class = d.class.as_deref().unwrap_or("");
        let path = d.path.as_deref().unwrap_or("");
        let listed = paths
            .iter()
            .any(|p| Path::new(p).starts_with(Path::new(path)));
        if d.bus.as_deref() == Some("pci")
            && matches!(class, "Ethernet controller" | "Network controller")
            && !listed
        {
            out.push(Network {
                name: clean(&d.name).unwrap_or_else(|| class.into()),
                detail: d
                    .driver
                    .as_deref()
                    .and_then(clean)
                    .map(|d| format!("({d})")),
            });
        }
    }
    out.truncate(MAX_ROWS);
    out
}

pub fn linux_facts(r: &LinuxRoots, lang: Lang, fixture: bool) -> Facts {
    let sys = &r.scan.sys;
    let dmi = |f: &str| read_line(&sys.join("class/dmi/id").join(f));
    let proc = r.root.join("proc");
    let kernel = read_line(&proc.join("sys/kernel/osrelease"));
    let devices = linux::scan(&r.scan, lang).devices;
    fn some<T>(v: Vec<T>) -> Got<Vec<T>> {
        if v.is_empty() {
            Err(Missing::NotReported)
        } else {
            Ok(v)
        }
    }
    let graphics = devices
        .iter()
        .filter(|d| {
            d.bus.as_deref() == Some("pci")
                && matches!(
                    d.class.as_deref(),
                    Some("VGA compatible controller" | "3D controller" | "Display controller")
                )
        })
        .take(MAX_ROWS)
        .map(|d| Graphics {
            name: clean(&d.name).unwrap_or_else(|| d.id.clone()),
            driver: d.driver.as_deref().and_then(clean),
            version: opt(&d.version).or_else(|| {
                let k = kernel.as_ref().ok().filter(|_| d.driver.is_some())?;
                Some(format!("kernel {k}"))
            }),
            date: None,
        })
        .collect();
    let board = joined(&[
        dmi("board_vendor").ok(),
        dmi("board_name").ok(),
        dmi("board_version").ok(),
    ]);
    let model = dmi("product_name").map(|n| match dmi("product_version") {
        Ok(v) if !n.contains(&v) => format!("{n} ({v})"),
        _ => n,
    });
    let tables = sys.join("firmware/dmi/tables").exists();
    Facts {
        platform: Platform::Linux,
        manufacturer: dmi("sys_vendor"),
        model: model
            .or_else(|e| read_line(&sys.join("firmware/devicetree/base/model")).map_err(|_| e)),
        board: board.ok_or(dmi("board_name").err().unwrap_or(Missing::NotReported)),
        firmware: dmi("bios_version")
            .map(|v| joined(&[dmi("bios_vendor").ok(), Some(v.clone())]).unwrap_or(v)),
        firmware_date: dmi("bios_date").and_then(|d| dmi_date(&d).ok_or(Missing::NotReported)),
        firmware_kind: if sys.join("firmware/efi").exists() {
            Some("UEFI")
        } else {
            sys.join("class/dmi/id").exists().then_some("BIOS")
        },
        os: read_file(&r.root.join("etc/os-release"))
            .or_else(|_| read_file(&r.root.join("usr/lib/os-release")))
            .and_then(|t| os_release(&t).ok_or(Missing::NotReported)),
        os_version: Err(Missing::NotReported),
        build: kernel.clone(),
        architecture: read_line(&proc.join("sys/kernel/arch")).or_else(|e| {
            if fixture {
                Err(e)
            } else {
                Ok(std::env::consts::ARCH.into())
            }
        }),
        cpus: read_file(&proc.join("cpuinfo"))
            .and_then(|t| cpu_info(&t).ok_or(Missing::NotReported))
            .map(|c| vec![c]),
        usable_memory: read_file(&proc.join("meminfo"))
            .and_then(|t| mem_total(&t).ok_or(Missing::NotReported)),
        memory: Err(if tables {
            Missing::NeedsRoot
        } else {
            Missing::NotReported
        }),
        graphics: some(graphics),
        disks: some(linux_disks(sys)),
        network: some(linux_network(sys, &devices)),
    }
}

fn one_decimal(v: f64, unit: &str) -> String {
    let s = format!("{v:.1}");
    format!("{} {unit}", s.strip_suffix(".0").unwrap_or(&s))
}

pub fn binary_size(n: u64) -> String {
    let gib = n as f64 / (1u64 << 30) as f64;
    if gib >= 1.0 {
        one_decimal(gib, "GiB")
    } else {
        one_decimal(n as f64 / (1u64 << 20) as f64, "MiB")
    }
}

pub fn disk_size(n: u64) -> String {
    let v = n as f64;
    if v >= 999.95e9 {
        let s = format!("{:.2}", v / 1e12);
        format!("{} TB", s.trim_end_matches('0').trim_end_matches('.'))
    } else if v >= 1e9 {
        one_decimal(v / 1e9, "GB")
    } else {
        one_decimal(v / 1e6, "MB")
    }
}

fn date(iso: &str, lang: Lang) -> String {
    match iso.split('-').collect::<Vec<_>>()[..] {
        [y, m, d] if lang == Lang::De => format!("{d}.{m}.{y}"),
        [y, m, d] => format!("{d}/{m}/{y}"),
        _ => iso.to_string(),
    }
}

fn dots(parts: Vec<Option<String>>) -> Option<String> {
    let v: Vec<String> = parts.into_iter().flatten().collect();
    (!v.is_empty()).then(|| v.join(" · "))
}

pub fn sections(f: &Facts, lang: Lang) -> Vec<Section> {
    let t = |en: &str, de: &str| lang.pick(en, de);
    let missing = |m: &Missing| text::missing(lang, *m);
    let row = |label: String, v: &Got<String>| Row {
        label,
        value: v.as_ref().ok().cloned(),
        missing: v.as_ref().err().map(missing),
    };
    let numbered = |name: String, i: usize, n: usize| {
        if n > 1 {
            format!("{name} {}", i + 1)
        } else {
            name
        }
    };
    let section = |id, title, rows| Section { id, title, rows };
    let linux = f.platform == Platform::Linux;

    let mut firmware = vec![
        row(t("BIOS/UEFI version", "BIOS/UEFI-Version"), &f.firmware),
        row(
            t("BIOS/UEFI date", "BIOS/UEFI-Datum"),
            &f.firmware_date.clone().map(|d| date(&d, lang)),
        ),
    ];
    if let Some(k) = f.firmware_kind {
        firmware.push(row(t("Started with", "Gestartet mit"), &Ok(k.into())));
    }

    let mut os = vec![row(
        if linux {
            t("Distribution", "Distribution")
        } else {
            t("Edition", "Edition")
        },
        &f.os,
    )];
    if linux {
        os.push(row(t("Kernel", "Kernel"), &f.build));
    } else {
        os.push(row(t("Version", "Version"), &f.os_version));
        os.push(row(t("Build", "Build"), &f.build));
    }
    os.push(row(t("Architecture", "Architektur"), &f.architecture));

    let cpu_label = t("Processor", "Prozessor");
    let cpus = match &f.cpus {
        Err(m) => vec![row(cpu_label.clone(), &Err(*m))],
        Ok(v) => v
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let name = c.name.as_ref().map(|n| match c.sockets {
                    0 | 1 => n.clone(),
                    s => format!("{s} × {n}"),
                });
                let value = dots(vec![
                    name,
                    c.cores.map(|n| match n {
                        1 => t("1 core", "1 Kern"),
                        n => t(&format!("{n} cores"), &format!("{n} Kerne")),
                    }),
                    c.threads.map(|n| match n {
                        1 => t("1 thread", "1 Thread"),
                        n => t(&format!("{n} threads"), &format!("{n} Threads")),
                    }),
                ]);
                row(
                    numbered(cpu_label.clone(), i, v.len()),
                    &value.ok_or(Missing::NotReported),
                )
            })
            .collect(),
    };

    let mut memory = Vec::new();
    if let Ok(v) = &f.memory {
        let total: u64 = v.iter().filter_map(|m| m.size).fold(0, u64::saturating_add);
        if total > 0 {
            memory.push(row(t("Installed", "Eingebaut"), &Ok(binary_size(total))));
        }
    }
    memory.push(row(
        t("Usable by the system", "Für das System nutzbar"),
        &f.usable_memory.map(binary_size),
    ));
    match &f.memory {
        Err(m) => memory.push(row(t("Memory modules", "Speichermodule"), &Err(*m))),
        Ok(v) => memory.extend(v.iter().enumerate().map(|(i, m)| {
            let value = dots(vec![
                m.size.map(binary_size),
                m.kind.clone(),
                m.speed.map(|s| format!("{s} MT/s")),
            ]);
            let slot = m
                .slot
                .clone()
                .unwrap_or_else(|| t(&format!("Module {}", i + 1), &format!("Modul {}", i + 1)));
            row(slot, &value.ok_or(Missing::NotReported))
        })),
    }

    let card = t("Graphics card", "Grafikkarte");
    let graphics = match &f.graphics {
        Err(m) => vec![row(card, &Err(*m))],
        Ok(v) => v
            .iter()
            .map(|g| {
                let driver = joined(&[g.driver.clone(), g.version.clone()]);
                let value = dots(vec![
                    Some(match driver {
                        Some(d) => t(&format!("Driver {d}"), &format!("Treiber {d}")),
                        None => t("no driver reported", "kein Treiber gemeldet"),
                    }),
                    Some(match &g.date {
                        Some(d) => date(d, lang),
                        None => t("date not reported", "Datum nicht gemeldet"),
                    }),
                ]);
                row(g.name.clone(), &value.ok_or(Missing::NotReported))
            })
            .collect(),
    };

    let disk_label = t("Disk", "Laufwerk");
    let disks = match &f.disks {
        Err(m) => vec![row(disk_label.clone(), &Err(*m))],
        Ok(v) => v
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let kind = d
                    .kind
                    .as_ref()
                    .map(|k| k.replace("virtual", &t("virtual", "virtuell")));
                let value = dots(vec![d.size.map(disk_size), kind]);
                let label = d
                    .model
                    .clone()
                    .unwrap_or_else(|| format!("{disk_label} {}", i + 1));
                row(label, &value.ok_or(Missing::NotReported))
            })
            .collect(),
    };

    let network = match &f.network {
        Err(m) => vec![row(t("Network adapter", "Netzwerkadapter"), &Err(*m))],
        Ok(v) => v
            .iter()
            .map(|n| Row {
                label: n.name.clone(),
                value: n.detail.clone(),
                missing: None,
            })
            .collect(),
    };

    vec![
        section(
            "system",
            t("System", "System"),
            vec![
                row(t("Manufacturer", "Hersteller"), &f.manufacturer),
                row(t("Model", "Modell"), &f.model),
                row(t("Mainboard", "Hauptplatine"), &f.board),
            ],
        ),
        section("firmware", t("Firmware", "Firmware"), firmware),
        section("os", t("Operating system", "Betriebssystem"), os),
        section("cpu", t("Processor", "Prozessor"), cpus),
        section("memory", t("Memory", "Arbeitsspeicher"), memory),
        section("graphics", t("Graphics", "Grafik"), graphics),
        section("disks", t("Disks", "Laufwerke"), disks),
        section("network", t("Network adapters", "Netzwerkadapter"), network),
    ]
}

fn plain(c: &Computer, lang: Lang) -> String {
    let (y, m, d, h, mi, _) = civil(c.collected_at);
    let day = date(&format!("{y:04}-{m:02}-{d:02}"), lang);
    let mut out = format!(
        "{} – OpenDriver {}, {day} {h:02}:{mi:02} UTC\n",
        lang.pick("This computer", "Dieser Computer"),
        env!("CARGO_PKG_VERSION"),
    );
    if let Some(f) = &c.fixture {
        out.push_str(&format!("FIXTURE: {f}\n"));
    }
    for s in &c.sections {
        out.push_str(&format!("\n{}\n", s.title));
        for r in &s.rows {
            match r.value.as_ref().or(r.missing.as_ref()) {
                Some(v) => out.push_str(&format!("  {}: {v}\n", r.label)),
                None => out.push_str(&format!("  {}\n", r.label)),
            }
        }
    }
    out.push_str(&format!("\n{}\n", c.left_out));
    out
}

struct Reading {
    facts: Option<Facts>,
    origin: Origin,
    fixture: Option<String>,
    source: String,
    notice: Option<String>,
    errors: Vec<String>,
}

const WMI_SOURCE: &str = "WMI: Win32_ComputerSystem, Win32_BaseBoard, Win32_BIOS, Win32_OperatingSystem, Win32_Processor, Win32_PhysicalMemory, Win32_VideoController, MSFT_PhysicalDisk / Win32_DiskDrive, Win32_NetworkAdapter";

fn from_wmi(c: &WmiComputer, origin: Origin) -> Reading {
    Reading {
        facts: Some(windows_facts(c)),
        origin,
        fixture: None,
        source: WMI_SOURCE.into(),
        notice: None,
        errors: c.errors.clone(),
    }
}

fn from_fixture(json: &str, lang: Lang) -> Result<Reading, String> {
    #[derive(Deserialize)]
    struct File {
        description: Option<String>,
        computer: Option<WmiComputer>,
    }
    let f: File = serde_json::from_str(json).map_err(|e| format!("invalid fixture: {e}"))?;
    let mut r = from_wmi(&f.computer.clone().unwrap_or_default(), Origin::Fixture);
    r.fixture = Some(f.description.unwrap_or_else(|| "fixture".into()));
    if f.computer.is_none() {
        r.notice = Some(text::computer_no_rows(lang));
    }
    Ok(r)
}

pub fn from_linux(r: &LinuxRoots, lang: Lang, fixture: Option<String>) -> Computer {
    finish(read_linux(r, lang, fixture), lang)
}

fn read_linux(r: &LinuxRoots, lang: Lang, fixture: Option<String>) -> Reading {
    Reading {
        facts: Some(linux_facts(r, lang, fixture.is_some())),
        origin: if fixture.is_some() {
            Origin::Fixture
        } else {
            Origin::Live
        },
        source: "/sys, /proc, /etc/os-release".into(),
        fixture,
        notice: None,
        errors: Vec::new(),
    }
}

#[cfg(windows)]
fn live(_lang: Lang) -> Reading {
    from_wmi(&crate::live::computer(), Origin::Live)
}

#[cfg(target_os = "linux")]
fn live(lang: Lang) -> Reading {
    let (scan, fixture) = linux_roots_from_env(lang);
    let root = match &fixture {
        Some(_) => scan.sys.parent().map(PathBuf::from).unwrap_or_default(),
        None => PathBuf::from("/"),
    };
    read_linux(&LinuxRoots { scan, root }, lang, fixture)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn live(lang: Lang) -> Reading {
    Reading {
        facts: None,
        origin: Origin::Live,
        fixture: None,
        source: String::new(),
        notice: Some(text::notice_other(lang)),
        errors: Vec::new(),
    }
}

fn finish(r: Reading, lang: Lang) -> Computer {
    let mut c = Computer {
        platform: r.facts.as_ref().map(|f| f.platform),
        origin: r.origin,
        fixture: r.fixture,
        notice: r.notice,
        errors: r.errors,
        source: r.source,
        collected_at: now(),
        left_out: text::left_out(lang),
        sections: r
            .facts
            .as_ref()
            .map(|f| sections(f, lang))
            .unwrap_or_default(),
        text: String::new(),
    };
    c.text = plain(&c, lang);
    c
}

pub fn collect(mode: &Mode, lang: Lang) -> Result<Computer, String> {
    let r = match mode {
        Mode::Live => live(lang),
        Mode::Example => {
            let mut r = from_fixture(EXAMPLE_FIXTURE, lang)?;
            r.fixture = Some(text::example_label(lang));
            r
        }
        Mode::Fixture(p) => from_fixture(&fixture_text(p)?, lang)?,
    };
    Ok(finish(r, lang))
}
