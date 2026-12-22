use crate::{
    build_health, fail, parse, smartctl, Avail, Device, Fail, Health, HealthInput, Partition,
    SourceRead, TempSensor,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const VIRTUAL: &[&str] = &["loop", "ram", "zram", "fd", "sr", "nbd"];

pub const NVME_ROOT_REASON: &str =
    "the NVMe SMART/Health log is not exposed in sysfs; reading it needs root rights";
pub const SMART_ROOT_REASON: &str =
    "ATA SMART attributes are not exposed in sysfs; reading them needs root rights";

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn text(p: &Path, what: &str) -> Avail<String> {
    read(p).map(Avail::ok).unwrap_or_else(|| {
        Avail::coded("not_reported", format!("{what} not reported by the kernel"))
    })
}

fn num(p: &Path) -> Option<u64> {
    read(p)?.parse().ok()
}

fn transport(name: &str, dev: &Path) -> Avail<String> {
    if name.starts_with("nvme") {
        return Avail::ok("nvme".into());
    }
    if name.starts_with("mmcblk") {
        return Avail::ok("mmc".into());
    }
    let Ok(target) = fs::read_link(dev.join("device")).or_else(|_| fs::read_link(dev)) else {
        return Avail::coded("not_reported", "bus not reported by the kernel");
    };
    let t = target.to_string_lossy().to_lowercase();
    for (needle, bus) in [
        ("/usb", "usb"),
        ("virtio", "virtio"),
        ("/ata", "sata"),
        ("/host", "scsi"),
    ] {
        if t.contains(needle) {
            return Avail::ok(bus.into());
        }
    }
    Avail::coded("not_reported", "bus not recognised")
}

pub struct Thermal {
    pub current: Avail<f64>,
    pub warning: Avail<f64>,
    pub critical: Avail<f64>,
    pub highest: Avail<f64>,
    pub sensors: Vec<TempSensor>,
    pub dirs: Vec<PathBuf>,
}

fn is_hwmon(n: &str) -> bool {
    n.len() > 5 && n.starts_with("hwmon") && n[5..].chars().all(|c| c.is_ascii_digit())
}

fn hwmon_dirs(candidates: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<(PathBuf, PathBuf)> = vec![];
    for d in candidates {
        let Ok(rd) = fs::read_dir(d) else {
            continue;
        };
        let mut found: Vec<PathBuf> = vec![];
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n == "hwmon" {
                if let Ok(inner) = fs::read_dir(e.path()) {
                    found.extend(
                        inner
                            .flatten()
                            .filter(|x| is_hwmon(&x.file_name().to_string_lossy()))
                            .map(|x| x.path()),
                    );
                }
            } else if is_hwmon(&n) {
                found.push(e.path());
            }
        }
        found.sort();
        for f in found {
            let c = fs::canonicalize(&f).unwrap_or_else(|_| f.clone());
            if !out.iter().any(|(x, _)| x == &c) {
                out.push((c, f));
            }
        }
    }
    out.into_iter().map(|(_, f)| f).collect()
}

fn milli(p: &Path) -> Option<f64> {
    read(p)?.parse::<f64>().ok().map(|m| m / 1000.0)
}

pub fn thermal(candidates: &[PathBuf]) -> Thermal {
    let dirs = hwmon_dirs(candidates);
    let none = || Avail::coded("no_sensor", "no temperature sensor exposed for this disk");
    let mut t = Thermal {
        current: none(),
        warning: none(),
        critical: none(),
        highest: none(),
        sensors: vec![],
        dirs: dirs.clone(),
    };
    let mut primary = true;
    for h in &dirs {
        let name = read(&h.join("name")).unwrap_or_else(|| "hwmon".into());
        for i in 1..=16 {
            let Some(c) = milli(&h.join(format!("temp{i}_input"))) else {
                continue;
            };
            let label =
                read(&h.join(format!("temp{i}_label"))).unwrap_or_else(|| format!("temp{i}"));
            t.sensors.push(TempSensor {
                label: format!("{name} {label}"),
                current_c: c,
                origin: HWMON.into(),
                location: h.join(format!("temp{i}_input")).display().to_string(),
            });
            if primary {
                primary = false;
                let lim = |f: &str| match milli(&h.join(format!("temp{i}_{f}"))) {
                    Some(v) => Avail::ok(v),
                    None => {
                        Avail::coded("not_reported", format!("not exposed by the {name} sensor"))
                    }
                };
                t.current = Avail::ok(c);
                t.warning = lim("max");
                t.critical = lim("crit");
                t.highest = lim("highest");
            }
        }
    }
    t
}

pub const HWMON: &str = "hwmon";
pub const SYSFS: &str = "sysfs";

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1] == b'x' {
            if let Ok(v) = u8::from_str_radix(&s[i + 2..i + 4], 16) {
                out.push(v);
                i += 4;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

type Udev = HashMap<String, String>;

fn udev(dir: Option<&Path>, node: &Path) -> Option<Udev> {
    let devno = read(&node.join("dev"))?;
    let raw = fs::read_to_string(dir?.join(format!("b{devno}"))).ok()?;
    Some(
        raw.lines()
            .filter_map(|l| l.strip_prefix("E:"))
            .filter_map(|l| l.split_once('='))
            .map(|(k, v)| (k.to_string(), unescape(v)))
            .collect(),
    )
}

const NO_UDEV: &str = "the udev database is not available";

fn from_udev(u: &Option<Udev>, key: &str, what: &str) -> Avail<String> {
    match u {
        None => Avail::coded("not_reported", format!("{what}: {NO_UDEV}")),
        Some(m) => m
            .get(key)
            .filter(|v| !v.is_empty())
            .map(|v| Avail::ok(v.clone()))
            .unwrap_or_else(|| Avail::coded("not_reported", format!("{what} not reported"))),
    }
}

fn partition(name: String, p: &Path, udev_dir: Option<&Path>) -> Partition {
    let mut part = Partition::new(
        name,
        num(&p.join("start")).unwrap_or(0) * 512,
        num(&p.join("size")).unwrap_or(0) * 512,
    );
    if let Some(n) = num(&p.join("partition")).and_then(|n| u32::try_from(n).ok()) {
        part.number = Avail::ok(n);
    }
    let u = udev(udev_dir, p);
    part.type_id = from_udev(&u, "ID_PART_ENTRY_TYPE", "partition type");
    part.kind = match &part.type_id {
        Avail::Available { value } => match parse::partition_kind(value) {
            Some(k) => Avail::ok(k.into()),
            None => Avail::coded("not_reported", "partition type not recognised"),
        },
        other => other.clone(),
    };
    part.label = from_udev(&u, "ID_PART_ENTRY_NAME", "partition name");
    part.file_system = from_udev(&u, "ID_FS_TYPE", "file system");
    part
}

fn raw(dir: Option<&Path>, file: &str) -> Option<Vec<u8>> {
    fs::read(dir?.join(file)).ok()
}

fn nvme_health(name: &str, raw_dir: Option<&Path>) -> Result<parse::NvmeLog, Fail> {
    if !name.starts_with("nvme") {
        return Err(fail("not_nvme", "not an NVMe device"));
    }
    match raw(raw_dir, "nvme-smart-log.bin") {
        Some(b) => parse::nvme_health_log(&b).map_err(|e| fail("invalid_data", e.to_string())),
        None => Err(fail("needs_root", NVME_ROOT_REASON)),
    }
}

fn smart(name: &str, raw_dir: Option<&Path>) -> Result<Vec<crate::SmartAttribute>, Fail> {
    if name.starts_with("nvme") {
        return Err(fail(
            "not_ata",
            "NVMe devices have no ATA SMART attribute table; see the NVMe health log",
        ));
    }
    match raw(raw_dir, "ata-smart-data.bin") {
        Some(d) => parse::ata_smart(&d, raw(raw_dir, "ata-smart-thresholds.bin").as_deref())
            .map_err(|e| fail("invalid_data", e.to_string())),
        None => Err(fail("needs_root", SMART_ROOT_REASON)),
    }
}

pub enum Mode<'a> {
    System { smartctl: Option<PathBuf> },
    Fixture { raw: &'a Path },
}

pub fn devices(sys: &Path) -> Vec<Device> {
    if sys == Path::new("/sys") {
        let mode = Mode::System {
            smartctl: smartctl::locate(),
        };
        read_devices(sys, Path::new("/run/udev/data"), &mode)
    } else {
        let raw = sys.join("raw");
        read_devices(sys, &sys.join("udev"), &Mode::Fixture { raw: &raw })
    }
}

fn controller(name: &str) -> Option<String> {
    let rest = name.strip_prefix("nvme")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then(|| format!("nvme{digits}"))
}

fn hex_or_dec(s: &str) -> Option<u64> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

fn smartctl_source(name: &str, mode: &Mode, h: &mut Health) -> SourceRead {
    let (location, r) = match mode {
        Mode::Fixture { raw } => {
            let p = raw.join(name).join("smartctl.json");
            let r = match fs::read(&p) {
                Ok(b) => smartctl::parse(&b),
                Err(_) => Err(fail("not_reported", "no smartctl output in the fixture")),
            };
            (format!("fixture file {}", p.display()), r)
        }
        Mode::System { smartctl: prog } => {
            let dev = format!("/dev/{name}");
            let loc = match prog {
                Some(p) => format!("{} ({})", smartctl::command_line(&dev), p.display()),
                None => "smartctl: not found in PATH, /usr/sbin, /usr/local/sbin or /sbin".into(),
            };
            (loc, smartctl::read(prog.as_deref(), &dev))
        }
    };
    match &r {
        Ok(rep) => {
            smartctl::apply(h, rep);
            h.retag(
                "needs_root",
                "not_reported",
                "not reported by smartctl for this device",
            );
        }
        Err(f) if f.0 == "needs_admin" => h.retag("needs_root", "needs_admin", &f.1),
        Err(_) => {}
    }
    SourceRead::new(smartctl::ORIGIN, location, &r, |rep| rep.summary())
}

fn read_devices(sys: &Path, udev_dir: &Path, mode: &Mode) -> Vec<Device> {
    let mut out = vec![];
    let Ok(rd) = fs::read_dir(sys.join("block")) else {
        return out;
    };
    let mut names: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in names {
        if VIRTUAL.iter().any(|v| name.starts_with(v))
            || name.starts_with("dm-")
            || name.starts_with("md")
        {
            continue;
        }
        let dev = sys.join("block").join(&name);
        let sectors = num(&dev.join("size")).unwrap_or(0);
        if sectors == 0 {
            continue;
        }
        let d = dev.join("device");
        let ctrl = controller(&name).map(|c| sys.join("class/nvme").join(c));
        let ctrl = ctrl.filter(|c| c.is_dir());
        let mut partitions = vec![];
        if let Ok(rd) = fs::read_dir(&dev) {
            for e in rd.flatten() {
                let p = e.path();
                if p.join("partition").exists() {
                    partitions.push(partition(
                        e.file_name().to_string_lossy().into_owned(),
                        &p,
                        Some(udev_dir),
                    ));
                }
            }
        }
        partitions.sort_by_key(|p| p.start);
        let rotational = match num(&dev.join("queue/rotational")) {
            Some(r) => Avail::ok(r == 1),
            None => Avail::coded("not_reported", "not reported by the kernel"),
        };
        let u = udev(Some(udev_dir), &dev);
        let partition_style = match from_udev(&u, "ID_PART_TABLE_TYPE", "partition table") {
            Avail::Available { value } if value == "dos" => Avail::ok("mbr".to_string()),
            Avail::Unavailable { .. } if partitions.is_empty() => Avail::ok("none".to_string()),
            other => other,
        };
        let raw_dir = match mode {
            Mode::Fixture { raw } => Some(raw.join(&name)),
            Mode::System { .. } => None,
        };
        let mut candidates = vec![d.clone()];
        if let Ok(rd) = fs::read_dir(&d) {
            let mut extra: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("nvme"))
                })
                .collect();
            extra.sort();
            candidates.extend(extra);
        }
        candidates.extend(ctrl.clone());
        let th = thermal(&candidates);
        let nvme = nvme_health(&name, raw_dir.as_deref());
        let ata = smart(&name, raw_dir.as_deref());
        let mut sources = vec![SourceRead {
            id: SYSFS.into(),
            location: dev.display().to_string(),
            result: Avail::ok("read".into()),
        }];
        if name.starts_with("nvme") {
            sources.push(match &ctrl {
                Some(c) => SourceRead {
                    id: "nvme_class".into(),
                    location: c.display().to_string(),
                    result: Avail::ok(
                        ["state", "transport"]
                            .iter()
                            .filter_map(|k| read(&c.join(k)).map(|v| format!("{k} {v}")))
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                },
                None => SourceRead {
                    id: "nvme_class".into(),
                    location: sys.join("class/nvme").display().to_string(),
                    result: Avail::coded("not_reported", "no controller directory for this disk"),
                },
            });
        }
        sources.push(SourceRead {
            id: HWMON.into(),
            location: if th.dirs.is_empty() {
                d.display().to_string()
            } else {
                th.dirs
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            result: if th.sensors.is_empty() {
                Avail::coded("no_sensor", "no temperature sensor exposed for this disk")
            } else {
                Avail::ok(format!("{} sensors", th.sensors.len()))
            },
        });
        sources.push(SourceRead {
            id: "udev".into(),
            location: match read(&dev.join("dev")) {
                Some(n) => udev_dir.join(format!("b{n}")).display().to_string(),
                None => udev_dir.display().to_string(),
            },
            result: match &u {
                Some(_) => Avail::ok("read".into()),
                None => Avail::coded("not_reported", NO_UDEV),
            },
        });
        let raw_loc = |f: &str| match &raw_dir {
            Some(r) => format!("fixture file {}", r.join(f).display()),
            None => format!("/dev/{name}: ioctl (not issued by OpenDisk without root rights)"),
        };
        if name.starts_with("nvme") {
            sources.push(SourceRead::new(
                crate::NVME_LOG,
                raw_loc("nvme-smart-log.bin"),
                &nvme,
                |_| "read".into(),
            ));
        } else {
            sources.push(SourceRead::new(
                crate::ATA_SMART,
                raw_loc("ata-smart-data.bin"),
                &ata,
                |a| format!("{} attributes", a.len()),
            ));
        }
        let mut health = build_health(HealthInput {
            sensor: th.current,
            warning: th.warning,
            critical: th.critical,
            sensor_origin: HWMON,
            nvme,
            smart: ata,
        });
        health.sensors.splice(0..0, th.sensors);
        health.set(
            "max_temperature_c",
            HWMON,
            |h| &mut h.max_temperature_c,
            th.highest.value().copied(),
        );
        if let Some(n) = read(&d.join("ioerr_cnt")).and_then(|s| hex_or_dec(&s)) {
            health.set(
                "errors.kernel_io_errors",
                SYSFS,
                |h| &mut h.errors.kernel_io_errors,
                Some(n),
            );
        }
        sources.push(smartctl_source(&name, mode, &mut health));
        let state = ctrl
            .as_ref()
            .and_then(|c| read(&c.join("state")))
            .or_else(|| read(&d.join("state")))
            .map(Avail::ok)
            .unwrap_or_else(|| Avail::coded("not_reported", "not reported by the kernel"));
        let from_ctrl = |f: &str| ctrl.as_ref().and_then(|c| read(&c.join(f)));
        out.push(Device {
            size: sectors * 512,
            model: read(&d.join("model"))
                .or_else(|| from_ctrl("model"))
                .map(Avail::ok)
                .unwrap_or_else(|| text(&d.join("model"), "model")),
            vendor: text(&d.join("vendor"), "vendor"),
            serial: read(&d.join("serial"))
                .or_else(|| from_ctrl("serial"))
                .or_else(|| read(&d.join("wwid")))
                .or_else(|| read(&dev.join("serial")))
                .map(Avail::ok)
                .unwrap_or_else(|| {
                    Avail::coded(
                        "needs_root",
                        "serial number not readable without administrator rights",
                    )
                }),
            firmware: read(&d.join("firmware_rev"))
                .or_else(|| from_ctrl("firmware_rev"))
                .or_else(|| read(&d.join("rev")))
                .map(Avail::ok)
                .unwrap_or_else(|| {
                    Avail::coded("not_reported", "firmware not reported by the kernel")
                }),
            transport: transport(&name, &dev),
            rotational,
            removable: num(&dev.join("removable")) == Some(1),
            read_only: num(&dev.join("ro")) == Some(1),
            sector_size: match num(&dev.join("queue/logical_block_size"))
                .and_then(|n| u32::try_from(n).ok())
            {
                Some(n) => Avail::ok(n),
                None => Avail::coded("not_reported", "sector size not reported by the kernel"),
            },
            partition_style,
            partitions,
            mounts: vec![],
            state,
            health,
            sources,
            assessment: None,
            name,
        });
    }
    out
}
