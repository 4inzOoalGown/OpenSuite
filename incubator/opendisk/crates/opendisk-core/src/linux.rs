use crate::{build_health, fail, parse, Avail, Device, Fail, HealthInput, Partition};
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

fn temperature(dev: &Path) -> Avail<f64> {
    let mut dirs: Vec<PathBuf> = vec![dev.join("device")];
    if let Ok(rd) = fs::read_dir(dev.join("device")) {
        dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("nvme"))
        }));
    }
    for d in dirs {
        let Ok(rd) = fs::read_dir(d.join("hwmon")) else {
            continue;
        };
        for h in rd.flatten() {
            if let Some(milli) =
                read(&h.path().join("temp1_input")).and_then(|s| s.parse::<f64>().ok())
            {
                return Avail::ok(milli / 1000.0);
            }
        }
    }
    Avail::coded("no_sensor", "no temperature sensor exposed for this disk")
}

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

pub fn devices(sys: &Path) -> Vec<Device> {
    if sys == Path::new("/sys") {
        read_devices(sys, Some(Path::new("/run/udev/data")), None)
    } else {
        read_devices(sys, Some(&sys.join("udev")), Some(&sys.join("raw")))
    }
}

fn read_devices(sys: &Path, udev_dir: Option<&Path>, raw_root: Option<&Path>) -> Vec<Device> {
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
        let mut partitions = vec![];
        if let Ok(rd) = fs::read_dir(&dev) {
            for e in rd.flatten() {
                let p = e.path();
                if p.join("partition").exists() {
                    partitions.push(partition(
                        e.file_name().to_string_lossy().into_owned(),
                        &p,
                        udev_dir,
                    ));
                }
            }
        }
        partitions.sort_by_key(|p| p.start);
        let rotational = match num(&dev.join("queue/rotational")) {
            Some(r) => Avail::ok(r == 1),
            None => Avail::coded("not_reported", "not reported by the kernel"),
        };
        let u = udev(udev_dir, &dev);
        let partition_style = match from_udev(&u, "ID_PART_TABLE_TYPE", "partition table") {
            Avail::Available { value } if value == "dos" => Avail::ok("mbr".to_string()),
            Avail::Unavailable { .. } if partitions.is_empty() => Avail::ok("none".to_string()),
            other => other,
        };
        let raw_dir = raw_root.map(|r| r.join(&name));
        let health = build_health(HealthInput {
            sensor: temperature(&dev),
            warning: Avail::coded("not_reported", "not exposed in sysfs"),
            critical: Avail::coded("not_reported", "not exposed in sysfs"),
            nvme: nvme_health(&name, raw_dir.as_deref()),
            smart: smart(&name, raw_dir.as_deref()),
        });
        out.push(Device {
            size: sectors * 512,
            model: text(&d.join("model"), "model"),
            vendor: text(&d.join("vendor"), "vendor"),
            serial: read(&d.join("serial"))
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
            health,
            name,
        });
    }
    out
}
