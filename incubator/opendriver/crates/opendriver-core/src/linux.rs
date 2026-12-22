use crate::model::{fnv, Device, Flag, Module, Status};
use crate::text::{taint_meaning, Lang};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Roots {
    pub sys: PathBuf,
    pub proc_modules: PathBuf,
    pub ids_dirs: Vec<PathBuf>,
}

impl Roots {
    pub fn system() -> Roots {
        Roots {
            sys: PathBuf::from("/sys"),
            proc_modules: PathBuf::from("/proc/modules"),
            ids_dirs: ["/usr/share/hwdata", "/usr/share/misc", "/usr/share"]
                .iter()
                .map(PathBuf::from)
                .collect(),
        }
    }
}

pub const DRIVER_EXPECTED: &[&str] = &[
    "hid", "i2c", "mmc", "pci", "scsi", "sdio", "serio", "spi", "usb", "virtio",
];

pub const SKIP_BUSES: &[&str] = &[
    "clockevents",
    "clocksource",
    "container",
    "cpu",
    "edac",
    "event_source",
    "machinecheck",
    "memory",
    "memory_tiering",
    "node",
    "workqueue",
    "nd",
    "dax",
    "faux",
    "gpio",
    "genpd",
];

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn link_name(p: &Path) -> Option<String> {
    fs::read_link(p)
        .ok()
        .and_then(|t| t.file_name().map(|n| n.to_string_lossy().into_owned()))
}

pub fn parse_uevent(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn hex4(s: &str) -> String {
    s.trim().trim_start_matches("0x").to_ascii_lowercase()
}

pub fn pci_class(code: &str) -> String {
    let c = hex4(code);
    let sub = c.get(..4).unwrap_or("");
    let named = match sub {
        "0100" => Some("SCSI storage controller"),
        "0101" => Some("IDE interface"),
        "0104" => Some("RAID bus controller"),
        "0106" => Some("SATA controller"),
        "0108" => Some("Non-Volatile memory controller"),
        "0200" => Some("Ethernet controller"),
        "0280" => Some("Network controller"),
        "0300" => Some("VGA compatible controller"),
        "0302" => Some("3D controller"),
        "0380" => Some("Display controller"),
        "0401" => Some("Multimedia audio controller"),
        "0403" => Some("Audio device"),
        "0600" => Some("Host bridge"),
        "0601" => Some("ISA bridge"),
        "0604" => Some("PCI bridge"),
        "0780" => Some("Communication controller"),
        "0c03" => Some("USB controller"),
        "0c05" => Some("SMBus"),
        "0d11" => Some("Bluetooth"),
        _ => None,
    };
    if let Some(n) = named {
        return n.to_string();
    }
    match c.get(..2).unwrap_or("") {
        "00" => "Unclassified device",
        "01" => "Mass storage controller",
        "02" => "Network controller",
        "03" => "Display controller",
        "04" => "Multimedia controller",
        "05" => "Memory controller",
        "06" => "Bridge",
        "07" => "Communication controller",
        "08" => "Generic system peripheral",
        "09" => "Input device controller",
        "0a" => "Docking station",
        "0b" => "Processor",
        "0c" => "Serial bus controller",
        "0d" => "Wireless controller",
        "0e" => "Intelligent controller",
        "0f" => "Satellite communications controller",
        "10" => "Encryption controller",
        "11" => "Signal processing controller",
        "12" => "Processing accelerator",
        "13" => "Non-essential instrumentation",
        _ => "Unassigned class",
    }
    .to_string()
}

pub fn usb_class(code: &str) -> Option<String> {
    let n = match hex4(code).as_str() {
        "01" => "Audio",
        "02" => "Communications",
        "03" => "Human interface device",
        "05" => "Physical",
        "06" => "Imaging",
        "07" => "Printer",
        "08" => "Mass storage",
        "09" => "Hub",
        "0a" => "CDC data",
        "0b" => "Smart card",
        "0e" => "Video",
        "e0" => "Wireless controller",
        "ef" => "Miscellaneous",
        "fe" => "Application specific",
        "ff" => "Vendor specific",
        _ => return None,
    };
    Some(n.to_string())
}

pub fn virtio_type(id: &str) -> Option<&'static str> {
    let n = u32::from_str_radix(hex4(id).as_str(), 16).ok()?;
    Some(match n {
        1 => "network card",
        2 => "block device",
        3 => "console",
        4 => "entropy source",
        5 => "memory balloon",
        8 => "SCSI host",
        9 => "9P transport",
        16 => "GPU",
        18 => "input device",
        19 => "socket (vsock)",
        26 => "file system",
        _ => return None,
    })
}

#[derive(Default)]
pub struct IdsDb {
    names: HashMap<String, String>,
}

impl IdsDb {
    pub fn load(file: &Path, wanted: &[(String, String)]) -> IdsDb {
        let mut db = IdsDb::default();
        let Ok(text) = fs::read(file) else {
            return db;
        };
        let text = String::from_utf8_lossy(&text);
        let mut vendor: Option<String> = None;
        for line in text.lines() {
            if line.starts_with('#') || line.is_empty() || line.starts_with("\t\t") {
                continue;
            }
            if line.starts_with('C') && line.as_bytes().get(1) == Some(&b' ') {
                break;
            }
            if let Some(rest) = line.strip_prefix('\t') {
                let Some(v) = &vendor else { continue };
                let (id, name) = rest.split_at(rest.len().min(4));
                let id = id.to_ascii_lowercase();
                if wanted.iter().any(|(wv, wd)| wv == v && *wd == id) {
                    db.names
                        .insert(format!("{v}:{id}"), name.trim().to_string());
                }
            } else {
                let (id, name) = line.split_at(line.len().min(4));
                let id = id.to_ascii_lowercase();
                if wanted.iter().any(|(wv, _)| *wv == id) {
                    db.names.insert(id.clone(), name.trim().to_string());
                    vendor = Some(id);
                } else {
                    vendor = None;
                }
            }
        }
        db
    }

    pub fn name(&self, vendor: &str, device: &str) -> Option<String> {
        let v = self.names.get(vendor)?;
        Some(match self.names.get(&format!("{vendor}:{device}")) {
            Some(d) => format!("{v} {d}"),
            None => format!("{v} device {device}"),
        })
    }
}

fn find_ids(r: &Roots, file: &str) -> Option<PathBuf> {
    r.ids_dirs
        .iter()
        .map(|d| d.join(file))
        .find(|p| p.is_file())
}

pub fn parse_proc_modules(text: &str, lang: Lang) -> Vec<Module> {
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 5 {
            continue;
        }
        let taint = line
            .rfind('(')
            .and_then(|i| line[i + 1..].split(')').next())
            .map(str::to_string)
            .filter(|t| !t.is_empty());
        out.push(Module {
            name: f[0].to_string(),
            size: f[1].parse().ok(),
            refcount: f[2].parse().ok(),
            used_by: f[3]
                .split(',')
                .filter(|s| !s.is_empty() && *s != "-")
                .map(str::to_string)
                .collect(),
            state: Some(f[4].to_string()),
            taint_meaning: taint
                .as_deref()
                .map(|t| t.chars().map(|c| taint_meaning(c, lang)).collect())
                .unwrap_or_default(),
            taint,
            ..Module::default()
        });
    }
    out
}

pub struct Scan {
    pub devices: Vec<Device>,
    pub modules: Vec<Module>,
    pub errors: Vec<String>,
}

pub fn scan(r: &Roots, lang: Lang) -> Scan {
    let mut errors = Vec::new();
    let mut modules = match fs::read_to_string(&r.proc_modules) {
        Ok(t) => parse_proc_modules(&t, lang),
        Err(e) => {
            errors.push(format!("{}: {e}", r.proc_modules.display()));
            Vec::new()
        }
    };
    for m in &mut modules {
        let dir = r.sys.join("module").join(&m.name);
        m.version = read(&dir.join("version"));
        m.srcversion = read(&dir.join("srcversion"));
        if m.taint.is_none() {
            m.taint = read(&dir.join("taint"));
            if let Some(t) = &m.taint {
                m.taint_meaning = t.chars().map(|c| taint_meaning(c, lang)).collect();
            }
        }
    }

    let bus_root = r.sys.join("bus");
    let mut buses: Vec<String> = match fs::read_dir(&bus_root) {
        Ok(rd) => rd
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|b| !SKIP_BUSES.contains(&b.as_str()))
            .collect(),
        Err(e) => {
            errors.push(format!("{}: {e}", bus_root.display()));
            Vec::new()
        }
    };
    buses.sort();

    let mut raw: Vec<(String, String, PathBuf)> = Vec::new();
    for bus in &buses {
        let Ok(rd) = fs::read_dir(bus_root.join(bus).join("devices")) else {
            continue;
        };
        let mut names: Vec<(String, PathBuf)> = rd
            .filter_map(Result::ok)
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .collect();
        names.sort();
        for (n, p) in names {
            raw.push((bus.clone(), n, p));
        }
    }

    let mut pci_wanted = Vec::new();
    let mut usb_wanted = Vec::new();
    for (bus, _, p) in &raw {
        let pair = |a: &str, b: &str| Some((hex4(&read(&p.join(a))?), hex4(&read(&p.join(b))?)));
        match bus.as_str() {
            "pci" => pci_wanted.extend(pair("vendor", "device")),
            "usb" => usb_wanted.extend(pair("idVendor", "idProduct")),
            _ => {}
        }
    }
    let pci_db = find_ids(r, "pci.ids")
        .map(|f| IdsDb::load(&f, &pci_wanted))
        .unwrap_or_default();
    let usb_db = find_ids(r, "usb.ids")
        .map(|f| IdsDb::load(&f, &usb_wanted))
        .unwrap_or_default();

    let mut devices = Vec::new();
    for (bus, name, p) in &raw {
        let uevent = read(&p.join("uevent"))
            .map(|t| parse_uevent(&t))
            .unwrap_or_default();
        let driver = link_name(&p.join("driver"));
        let modalias = read(&p.join("modalias")).or_else(|| uevent.get("MODALIAS").cloned());
        let module = driver.as_ref().and_then(|_| {
            link_name(&p.join("driver/module")).or_else(|| {
                let d = driver.as_ref()?;
                link_name(&bus_root.join(bus).join("drivers").join(d).join("module"))
            })
        });
        let mut d = Device {
            id: format!("{bus}/{name}"),
            bus: Some(bus.clone()),
            driver: driver.clone(),
            modalias: modalias.clone(),
            builtin: driver.as_ref().map(|_| module.is_none()),
            module: module.clone(),
            path: fs::canonicalize(p)
                .ok()
                .map(|c| c.display().to_string())
                .or_else(|| Some(p.display().to_string())),
            ..Device::default()
        };
        let (dname, class) = describe(bus, name, p, &uevent, &pci_db, &usb_db);
        d.name = dname;
        d.class = Some(class);
        if let Some(v) = read(&p.join("vendor")).filter(|_| bus == "pci") {
            d.hardware_ids.push(format!(
                "PCI {}:{}",
                hex4(&v),
                read(&p.join("device"))
                    .map(|x| hex4(&x))
                    .unwrap_or_default()
            ));
        }
        if let Some(m) = module
            .as_ref()
            .and_then(|m| modules.iter_mut().find(|x| x.name == *m))
        {
            m.devices += 1;
            d.version = m.version.clone();
            d.taint = m.taint.clone();
        } else if let Some(m) = &module {
            d.version = read(&r.sys.join("module").join(m).join("version"));
        }
        if driver.is_some() {
            d.status = Some(Status::Ok);
        } else if modalias.is_some() {
            d.status = Some(Status::NoDriver);
            if DRIVER_EXPECTED.contains(&bus.as_str()) {
                d.flags.push(Flag::NoDriver);
            }
        } else {
            d.status = Some(Status::Unknown);
        }
        if let Some(t) = &d.taint {
            if t.contains('E') {
                d.flags.push(Flag::Unsigned);
                d.signed = Some(false);
            }
            if t.chars().any(|c| c != 'E') {
                d.flags.push(Flag::Tainted);
            }
        }
        devices.push(d);
    }
    crate::model::unify_classes(&mut devices);
    Scan {
        devices,
        modules,
        errors,
    }
}

fn usb_serial(s: &str) -> Option<&str> {
    let s = s.trim();
    let first = s.chars().next()?;
    let filler = s.chars().all(|c| c == first)
        || "0123456789abcdef".contains(&s.to_lowercase())
        || s == "1234567890";
    (s.len() >= 4 && !filler).then_some(s)
}

pub fn identify(r: &Roots, devices: &mut [Device]) {
    for d in devices {
        let Some((bus, name)) = d.id.split_once('/') else {
            continue;
        };
        let p = r.sys.join("bus").join(bus).join("devices").join(name);
        let pair = |dir: &Path, a: &str, b: &str| {
            Some((hex4(&read(&dir.join(a))?), hex4(&read(&dir.join(b))?)))
        };
        match bus {
            "pci" => {
                d.track.hw = pair(&p, "vendor", "device").map(|(v, x)| format!("pci {v}:{x}"));
            }
            "usb" => {
                let (dir, part) = match name.split_once(':') {
                    Some((_, i)) => (p.join(".."), format!(" {i}")),
                    None => (p, String::new()),
                };
                let Some((v, x)) = pair(&dir, "idVendor", "idProduct") else {
                    continue;
                };
                d.track.serial = read(&dir.join("serial"))
                    .as_deref()
                    .and_then(usb_serial)
                    .map(|s| format!("{:016x}", fnv(&format!("{v}:{x}:{s}"))));
                d.track.hw = Some(format!("usb {v}:{x}{part}"));
            }
            "scsi" => d.track.hw = Some(format!("scsi {}", d.name)),
            _ => {}
        }
    }
}

fn describe(
    bus: &str,
    name: &str,
    p: &Path,
    ue: &BTreeMap<String, String>,
    pci: &IdsDb,
    usb: &IdsDb,
) -> (String, String) {
    let f = |k: &str| read(&p.join(k));
    match bus {
        "pci" => {
            let class = f("class")
                .map(|c| pci_class(&c))
                .unwrap_or_else(|| "PCI".into());
            let (v, d) = (f("vendor").map(|x| hex4(&x)), f("device").map(|x| hex4(&x)));
            let n = match (&v, &d) {
                (Some(v), Some(d)) => pci
                    .name(v, d)
                    .unwrap_or_else(|| format!("{class} [{v}:{d}]")),
                _ => format!("{class} {name}"),
            };
            (n, class)
        }
        "usb" => {
            if name.contains(':') {
                let class = f("bInterfaceClass")
                    .and_then(|c| usb_class(&c))
                    .unwrap_or_else(|| "USB interface".into());
                let parent = p.join("..");
                let prod = read(&parent.join("product")).unwrap_or_else(|| "USB device".into());
                let iface = name.rsplit(':').next().unwrap_or(name);
                (format!("{prod} (interface {iface})"), class)
            } else {
                let class = f("bDeviceClass")
                    .and_then(|c| usb_class(&c))
                    .unwrap_or_else(|| "USB device".into());
                let ids = (
                    f("idVendor").map(|x| hex4(&x)),
                    f("idProduct").map(|x| hex4(&x)),
                );
                let n = match (f("manufacturer"), f("product")) {
                    (Some(m), Some(pr)) => format!("{m} {pr}"),
                    (None, Some(pr)) => pr,
                    _ => match &ids {
                        (Some(v), Some(d)) => usb
                            .name(v, d)
                            .unwrap_or_else(|| format!("USB device [{v}:{d}]")),
                        _ => format!("USB device {name}"),
                    },
                };
                (n, class)
            }
        }
        "virtio" => {
            let t = f("device").and_then(|d| virtio_type(&d));
            (
                t.map(|t| format!("Virtio {t}"))
                    .unwrap_or_else(|| format!("Virtio device {name}")),
                "Virtio".into(),
            )
        }
        "scsi" => match (f("vendor"), f("model")) {
            (Some(v), Some(m)) => (format!("{v} {m}"), "SCSI".into()),
            _ => (format!("SCSI {name}"), "SCSI".into()),
        },
        "hid" => (
            ue.get("HID_NAME")
                .cloned()
                .unwrap_or_else(|| name.to_string()),
            "HID".into(),
        ),
        "acpi" => (
            f("path")
                .map(|x| format!("{name} ({x})"))
                .unwrap_or_else(|| name.to_string()),
            "ACPI".into(),
        ),
        _ => (
            f("name")
                .or_else(|| ue.get("OF_NAME").cloned())
                .unwrap_or_else(|| name.to_string()),
            bus.to_string(),
        ),
    }
}
