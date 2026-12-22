use super::{GpuProvider, GpuReading};
use crate::Avail;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Amd,
    Intel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub card: String,
    pub dir: PathBuf,
    pub vendor: u16,
    pub device: u16,
    pub driver: String,
}

pub fn parse_hex_id(s: &str) -> Option<u16> {
    u16::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
}

pub fn parse_uevent_driver(s: &str) -> String {
    s.lines()
        .find_map(|l| l.strip_prefix("DRIVER="))
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub fn parse_dpm_current(s: &str) -> Option<u32> {
    s.lines()
        .find(|l| l.trim_end().ends_with('*'))
        .and_then(|l| {
            let v = l.split(':').nth(1)?.trim().trim_end_matches('*').trim();
            let digits: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
            let n: u32 = digits.parse().ok()?;
            Some(if v.to_lowercase().contains("ghz") {
                n * 1000
            } else {
                n
            })
        })
}

fn is_card(name: &str) -> bool {
    name.strip_prefix("card")
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

pub fn scan(root: &Path) -> Vec<Card> {
    let mut out: Vec<Card> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let card = e.file_name().to_string_lossy().into_owned();
            if !is_card(&card) {
                return None;
            }
            let dir = e.path();
            let dev = dir.join("device");
            Some(Card {
                vendor: parse_hex_id(&std::fs::read_to_string(dev.join("vendor")).ok()?)?,
                device: std::fs::read_to_string(dev.join("device"))
                    .ok()
                    .and_then(|s| parse_hex_id(&s))
                    .unwrap_or(0),
                driver: parse_uevent_driver(
                    &std::fs::read_to_string(dev.join("uevent")).unwrap_or_default(),
                ),
                card,
                dir,
            })
        })
        .collect();
    out.sort_by_key(|c| c.card[4..].parse::<u32>().unwrap_or(0));
    out
}

fn read_str(p: &Path) -> Result<String, Avail<()>> {
    std::fs::read_to_string(p).map_err(|e| match e.kind() {
        ErrorKind::PermissionDenied => {
            Avail::un("gpu.denied", "the driver denies this value to normal users")
        }
        _ => Avail::un("gpu.metric", "not exposed by the driver"),
    })
}

fn read_num<T: std::str::FromStr>(p: &Path) -> Avail<T> {
    match read_str(p) {
        Ok(s) => s
            .trim()
            .parse()
            .map(Avail::ok)
            .unwrap_or_else(|_| Avail::un("gpu.metric", "unreadable value")),
        Err(e) => e.map(|_| unreachable!()),
    }
}

fn first_ok<T>(items: impl IntoIterator<Item = Avail<T>>) -> Avail<T> {
    let mut last = Avail::un("gpu.metric", "not exposed by the driver");
    for a in items {
        if a.get().is_some() {
            return a;
        }
        if matches!(&a, Avail::Unavailable { code, .. } if code == "gpu.denied") {
            last = a;
        }
    }
    last
}

pub fn hwmon_dir(dev: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dev.join("hwmon"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    v.sort();
    v.into_iter().next()
}

fn hwmon_values(r: &mut GpuReading, hw: Option<&Path>) {
    let Some(hw) = hw else {
        return;
    };
    r.temp_c = read_num::<f32>(&hw.join("temp1_input")).map(|m| m / 1000.0);
    r.power_w = first_ok([
        read_num::<f32>(&hw.join("power1_average")),
        read_num::<f32>(&hw.join("power1_input")),
    ])
    .map(|uw| uw / 1e6);
    let rpm = read_num::<f32>(&hw.join("fan1_input"));
    let max = read_num::<f32>(&hw.join("fan1_max"));
    r.fan_pct = match (rpm.get(), max.get()) {
        (Some(v), Some(m)) if *m > 0.0 => Avail::ok((v / m * 100.0).min(100.0)),
        _ => read_num::<f32>(&hw.join("pwm1")).map(|p| (p / 255.0 * 100.0).min(100.0)),
    };
}

pub fn read_amd(c: &Card) -> GpuReading {
    let dev = c.dir.join("device");
    let mut r = GpuReading::new(
        format!("{}:{:04x}:{:04x}", c.card, c.vendor, c.device),
        std::fs::read_to_string(dev.join("product_name"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("AMD GPU {:04x} ({})", c.device, c.card)),
        "AMD",
        "amdgpu sysfs",
    );
    r.util = read_num::<f32>(&dev.join("gpu_busy_percent"));
    r.vram_used = read_num(&dev.join("mem_info_vram_used"));
    r.vram_total = read_num(&dev.join("mem_info_vram_total"));
    let hw = hwmon_dir(&dev);
    hwmon_values(&mut r, hw.as_deref());
    r.clock_mhz = match read_str(&dev.join("pp_dpm_sclk")) {
        Ok(s) => parse_dpm_current(&s)
            .map(Avail::ok)
            .unwrap_or_else(|| Avail::un("gpu.metric", "no current clock level is marked")),
        Err(e) => match &hw {
            Some(h) => read_num::<u64>(&h.join("freq1_input")).map(|hz| (hz / 1_000_000) as u32),
            None => e.map(|_| 0),
        },
    };
    r
}

pub fn read_intel(c: &Card) -> GpuReading {
    let dev = c.dir.join("device");
    let mut r = GpuReading::new(
        format!("{}:{:04x}:{:04x}", c.card, c.vendor, c.device),
        format!("Intel GPU {:04x} ({})", c.device, c.card),
        "Intel",
        if c.driver == "xe" {
            "xe sysfs"
        } else {
            "i915 sysfs"
        },
    );
    r.util = Avail::un(
        "gpu.intel_util",
        "Intel GPU load needs the i915/xe performance counters, which require elevated rights",
    );
    r.vram_used = Avail::un("gpu.shared", "integrated graphics use shared system memory");
    r.vram_total = r.vram_used.clone();
    r.clock_mhz = first_ok([
        read_num::<u32>(&c.dir.join("gt_act_freq_mhz")),
        read_num::<u32>(&c.dir.join("gt_cur_freq_mhz")),
        read_num::<u32>(&dev.join("tile0/gt0/freq0/act_freq")),
        read_num::<u32>(&dev.join("tile0/gt0/freq0/cur_freq")),
    ]);
    let hw = hwmon_dir(&dev);
    hwmon_values(&mut r, hw.as_deref());
    r
}

pub struct SysfsProvider {
    kind: Kind,
    cards: Vec<Card>,
}

impl SysfsProvider {
    pub fn open(root: &Path, kind: Kind) -> Result<SysfsProvider, (&'static str, String)> {
        let cards: Vec<Card> = scan(root)
            .into_iter()
            .filter(|c| match kind {
                Kind::Amd => c.vendor == 0x1002 && c.driver == "amdgpu",
                Kind::Intel => c.vendor == 0x8086 && (c.driver == "i915" || c.driver == "xe"),
            })
            .collect();
        if cards.is_empty() {
            return Err(match kind {
                Kind::Amd => (
                    "gpu.no_amd",
                    "no graphics adapter with the amdgpu driver".into(),
                ),
                Kind::Intel => (
                    "gpu.no_intel",
                    "no graphics adapter with the i915 or xe driver".into(),
                ),
            });
        }
        Ok(SysfsProvider { kind, cards })
    }

    pub fn count(&self) -> usize {
        self.cards.len()
    }
}

impl GpuProvider for SysfsProvider {
    fn name(&self) -> &'static str {
        match self.kind {
            Kind::Amd => "amdgpu sysfs",
            Kind::Intel => "i915/xe sysfs",
        }
    }

    fn read(&mut self) -> Vec<GpuReading> {
        self.cards
            .iter()
            .map(|c| match self.kind {
                Kind::Amd => read_amd(c),
                Kind::Intel => read_intel(c),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str, body: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    fn fixture() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        put(r, "card0/device/vendor", "0x1002\n");
        put(r, "card0/device/device", "0x73bf\n");
        put(
            r,
            "card0/device/uevent",
            "DRIVER=amdgpu\nPCI_SLOT_NAME=0000:03:00.0\n",
        );
        put(r, "card0/device/gpu_busy_percent", "37\n");
        put(r, "card0/device/mem_info_vram_used", "1073741824\n");
        put(r, "card0/device/mem_info_vram_total", "17163091968\n");
        put(
            r,
            "card0/device/pp_dpm_sclk",
            "0: 500Mhz \n1: 1800Mhz \n2: 2321Mhz *\n",
        );
        put(r, "card0/device/hwmon/hwmon4/temp1_input", "54000\n");
        put(r, "card0/device/hwmon/hwmon4/power1_average", "45000000\n");
        put(r, "card0/device/hwmon/hwmon4/fan1_input", "1100\n");
        put(r, "card0/device/hwmon/hwmon4/fan1_max", "3300\n");
        put(r, "card0-DP-1/status", "connected\n");
        put(r, "card1/device/vendor", "0x8086\n");
        put(r, "card1/device/device", "0x46a6\n");
        put(r, "card1/device/uevent", "DRIVER=i915\n");
        put(r, "card1/gt_act_freq_mhz", "0\n");
        put(r, "card1/gt_cur_freq_mhz", "350\n");
        put(r, "card2/device/vendor", "0x8086\n");
        put(r, "card2/device/device", "0xe20b\n");
        put(r, "card2/device/uevent", "DRIVER=xe\n");
        put(r, "card2/device/tile0/gt0/freq0/act_freq", "1200\n");
        put(r, "card2/device/hwmon/hwmon7/temp1_input", "61500\n");
        put(r, "card3/device/vendor", "0x10de\n");
        put(r, "card3/device/uevent", "DRIVER=nvidia\n");
        put(r, "renderD128/device/vendor", "0x1002\n");
        d
    }

    #[test]
    fn parses_sysfs_values() {
        assert_eq!(parse_hex_id("0x1002\n"), Some(0x1002));
        assert_eq!(parse_hex_id("zz"), None);
        assert_eq!(parse_uevent_driver("PCI_ID=1\nDRIVER=amdgpu\n"), "amdgpu");
        assert_eq!(parse_dpm_current("0: 500Mhz \n1: 2321Mhz *\n"), Some(2321));
        assert_eq!(parse_dpm_current("0: 300Mhz *\n1: 900Mhz\n"), Some(300));
        assert_eq!(parse_dpm_current("0: 500Mhz\n1: 1200Mhz\n"), None);
        assert_eq!(parse_dpm_current(""), None);
    }

    #[test]
    fn scans_cards_and_skips_connectors() {
        let d = fixture();
        let cards = scan(d.path());
        let names: Vec<&str> = cards.iter().map(|c| c.card.as_str()).collect();
        assert_eq!(names, ["card0", "card1", "card2", "card3"]);
        assert_eq!(cards[3].driver, "nvidia");
    }

    #[test]
    fn amd_metrics_from_fixture() {
        let d = fixture();
        let mut p = SysfsProvider::open(d.path(), Kind::Amd).unwrap();
        assert_eq!(p.count(), 1);
        let r = &p.read()[0];
        assert_eq!(r.util, Avail::ok(37.0));
        assert_eq!(r.vram_used, Avail::ok(1073741824));
        assert_eq!(r.vram_total, Avail::ok(17163091968));
        assert_eq!(r.clock_mhz, Avail::ok(2321));
        assert_eq!(r.temp_c, Avail::ok(54.0));
        assert_eq!(r.power_w, Avail::ok(45.0));
        assert!((r.fan_pct.get().unwrap() - 33.33).abs() < 0.1);
        assert_eq!(r.name, "AMD GPU 73bf (card0)");
        assert_eq!(p.name(), "amdgpu sysfs");
    }

    #[test]
    fn amd_missing_files_are_unavailable() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        put(r, "card0/device/vendor", "0x1002\n");
        put(r, "card0/device/uevent", "DRIVER=amdgpu\n");
        put(r, "card0/device/product_name", "Radeon RX 6900 XT\n");
        put(r, "card0/device/hwmon/hwmon1/freq1_input", "1500000000\n");
        put(r, "card0/device/hwmon/hwmon1/pwm1", "128\n");
        let mut p = SysfsProvider::open(r, Kind::Amd).unwrap();
        let g = &p.read()[0];
        assert_eq!(g.name, "Radeon RX 6900 XT");
        assert_eq!(g.clock_mhz, Avail::ok(1500));
        assert!(matches!(g.util, Avail::Unavailable { ref code, .. } if code == "gpu.metric"));
        assert!(g.temp_c.get().is_none() && g.power_w.get().is_none());
        assert!((g.fan_pct.get().unwrap() - 50.2).abs() < 0.1);
    }

    #[test]
    fn intel_frequency_with_unavailable_load() {
        let d = fixture();
        let mut p = SysfsProvider::open(d.path(), Kind::Intel).unwrap();
        let rs = p.read();
        assert_eq!(rs.len(), 2);
        assert_eq!(rs[0].clock_mhz, Avail::ok(0));
        assert_eq!(rs[0].source, "i915 sysfs");
        assert_eq!(rs[1].clock_mhz, Avail::ok(1200));
        assert_eq!(rs[1].temp_c, Avail::ok(61.5));
        assert!(
            matches!(rs[0].util, Avail::Unavailable { ref code, .. } if code == "gpu.intel_util")
        );
        assert_eq!(p.name(), "i915/xe sysfs");
    }

    #[test]
    fn no_matching_adapter_is_a_reason() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            SysfsProvider::open(d.path(), Kind::Amd).err().unwrap().0,
            "gpu.no_amd"
        );
        assert_eq!(
            SysfsProvider::open(&d.path().join("missing"), Kind::Intel)
                .err()
                .unwrap()
                .0,
            "gpu.no_intel"
        );
    }
}
