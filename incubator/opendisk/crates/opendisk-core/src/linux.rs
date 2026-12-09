use crate::{Avail, Device, Partition, HEALTH_REASON};
use std::fs;
use std::path::{Path, PathBuf};

const VIRTUAL: &[&str] = &["loop", "ram", "zram", "fd", "sr", "nbd"];

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn text(p: &Path, what: &str) -> Avail<String> {
    read(p)
        .map(Avail::ok)
        .unwrap_or_else(|| Avail::no(format!("{what} not reported by the kernel")))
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
        return Avail::no("bus not reported by the kernel");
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
    Avail::no("bus not recognised")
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
    Avail::no("no temperature sensor exposed for this disk")
}

pub fn devices(sys: &Path) -> Vec<Device> {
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
                    partitions.push(Partition {
                        name: e.file_name().to_string_lossy().into_owned(),
                        start: num(&p.join("start")).unwrap_or(0) * 512,
                        size: num(&p.join("size")).unwrap_or(0) * 512,
                    });
                }
            }
        }
        partitions.sort_by_key(|p| p.start);
        let rotational = match num(&dev.join("queue/rotational")) {
            Some(r) => Avail::ok(r == 1),
            None => Avail::no("not reported by the kernel"),
        };
        out.push(Device {
            size: sectors * 512,
            model: text(&d.join("model"), "model"),
            vendor: text(&d.join("vendor"), "vendor"),
            serial: read(&d.join("serial"))
                .or_else(|| read(&d.join("wwid")))
                .map(Avail::ok)
                .unwrap_or_else(|| {
                    Avail::no("serial number not readable without administrator rights")
                }),
            firmware: read(&d.join("firmware_rev"))
                .or_else(|| read(&d.join("rev")))
                .map(Avail::ok)
                .unwrap_or_else(|| Avail::no("firmware not reported by the kernel")),
            transport: transport(&name, &dev),
            rotational,
            removable: num(&dev.join("removable")) == Some(1),
            read_only: num(&dev.join("ro")) == Some(1),
            partitions,
            temperature_c: temperature(&dev),
            health: Avail::no(HEALTH_REASON),
            name,
        });
    }
    out
}
