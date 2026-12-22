use crate::{Avail, Temp};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;
use sysinfo::System;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CpuInfo {
    pub brand: String,
    pub vendor: String,
    pub arch: String,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    pub os: String,
    pub host: String,
}

impl CpuInfo {
    pub fn read(sys: &System) -> CpuInfo {
        let first = sys.cpus().first();
        CpuInfo {
            brand: first
                .map(|c| c.brand().trim().to_string())
                .unwrap_or_default(),
            vendor: first
                .map(|c| vendor_name(c.vendor_id()))
                .unwrap_or_default(),
            arch: System::cpu_arch(),
            physical_cores: System::physical_core_count(),
            logical_cores: sys.cpus().len(),
            os: System::long_os_version().unwrap_or_default(),
            host: System::host_name().unwrap_or_default(),
        }
    }
}

pub fn vendor_name(id: &str) -> String {
    match id.trim() {
        "GenuineIntel" => "Intel".into(),
        "AuthenticAMD" => "AMD".into(),
        "" => String::new(),
        other => other.to_string(),
    }
}

pub fn average_mhz(cores: &[u64]) -> Avail<f64> {
    let known: Vec<u64> = cores.iter().copied().filter(|m| *m > 0).collect();
    if known.is_empty() {
        Avail::un(
            "freq.none",
            "the operating system does not report the processor clock",
        )
    } else {
        Avail::ok(known.iter().sum::<u64>() as f64 / known.len() as f64)
    }
}

const CPU_SENSORS: [&str; 12] = [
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
];

pub fn cpu_temp(temps: &[Temp]) -> Avail<Temp> {
    for want in CPU_SENSORS {
        let mut hits = temps
            .iter()
            .filter(|t| t.label.to_lowercase().starts_with(want))
            .peekable();
        if hits.peek().is_some() {
            let best = hits
                .max_by(|a, b| a.celsius.total_cmp(&b.celsius))
                .cloned()
                .unwrap();
            return Avail::ok(best);
        }
    }
    Avail::un(
        "cputemp.none",
        "no processor temperature sensor (k10temp, coretemp, zenpower, cpu_thermal) is exposed",
    )
}

pub fn energy_delta(prev: u64, cur: u64, max_range: u64) -> u64 {
    if cur >= prev {
        cur - prev
    } else if max_range > prev {
        max_range - prev + cur
    } else {
        cur
    }
}

#[derive(Debug, Clone)]
struct Zone {
    energy: PathBuf,
    max_range: u64,
}

pub struct Power {
    zones: Vec<Zone>,
    last: Option<(Vec<u64>, Instant)>,
    failed: Option<(&'static str, String)>,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn read_u64(p: &Path) -> std::io::Result<u64> {
    std::fs::read_to_string(p)?
        .trim()
        .parse()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

impl Power {
    pub fn open() -> Power {
        #[cfg(target_os = "linux")]
        {
            Power::open_at(Path::new("/sys/class/powercap"))
        }
        #[cfg(windows)]
        {
            Power {
                zones: vec![],
                last: None,
                failed: Some((
                    "power.windows",
                    "processor power on Windows needs a kernel driver, which OpenMonitor does not install"
                        .into(),
                )),
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            Power {
                zones: vec![],
                last: None,
                failed: Some((
                    "power.unsupported",
                    "processor power is not read on this operating system".into(),
                )),
            }
        }
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn open_at(root: &Path) -> Power {
        let mut zones = Vec::new();
        let mut denied = false;
        if let Ok(rd) = std::fs::read_dir(root) {
            let mut dirs: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                        n.starts_with("intel-rapl:") && n.matches(':').count() == 1
                    })
                })
                .collect();
            dirs.sort();
            for d in dirs {
                let name = std::fs::read_to_string(d.join("name")).unwrap_or_default();
                if !name.is_empty() && !name.trim().starts_with("package") {
                    continue;
                }
                let energy = d.join("energy_uj");
                match read_u64(&energy) {
                    Ok(_) => zones.push(Zone {
                        max_range: read_u64(&d.join("max_energy_range_uj")).unwrap_or(0),
                        energy,
                    }),
                    Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => denied = true,
                    Err(_) => {}
                }
            }
        }
        let failed = if !zones.is_empty() {
            None
        } else if denied {
            Some((
                "power.denied",
                "the RAPL energy counters are readable only with administrator rights on this system"
                    .to_string(),
            ))
        } else {
            Some((
                "power.missing",
                "this system exposes no RAPL energy counters".to_string(),
            ))
        };
        Power {
            zones,
            last: None,
            failed,
        }
    }

    pub fn read(&mut self) -> Avail<f32> {
        if let Some((code, reason)) = &self.failed {
            return Avail::un(code, reason.clone());
        }
        {
            let now = Instant::now();
            let cur: Option<Vec<u64>> = self
                .zones
                .iter()
                .map(|z| read_u64(&z.energy).ok())
                .collect();
            let Some(cur) = cur else {
                return Avail::un("power.read", "the RAPL energy counter could not be read");
            };
            let out = match &self.last {
                Some((prev, at)) => {
                    let secs = now.duration_since(*at).as_secs_f64();
                    let uj: u64 = self
                        .zones
                        .iter()
                        .zip(prev.iter().zip(&cur))
                        .map(|(z, (p, c))| energy_delta(*p, *c, z.max_range))
                        .sum();
                    if secs > 0.0 {
                        Avail::ok((uj as f64 / 1e6 / secs) as f32)
                    } else {
                        Avail::un("power.pending", "waiting for a second reading")
                    }
                }
                None => Avail::un("power.pending", "waiting for a second reading"),
            };
            self.last = Some((cur, now));
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(label: &str, c: f32) -> Temp {
        Temp {
            label: label.into(),
            celsius: c,
        }
    }

    #[test]
    fn picks_the_processor_sensor_by_driver() {
        let amd = [
            t("nvme Composite", 40.0),
            t("k10temp Tccd1", 61.0),
            t("k10temp Tctl", 65.5),
        ];
        assert_eq!(cpu_temp(&amd).get().unwrap().celsius, 65.5);
        let intel = [
            t("coretemp Core 0", 50.0),
            t("coretemp Package id 0", 55.0),
            t("acpitz temp1", 27.8),
        ];
        assert_eq!(
            cpu_temp(&intel).get().unwrap().label,
            "coretemp Package id 0"
        );
        let pi = [t("cpu_thermal temp1", 48.3)];
        assert_eq!(cpu_temp(&pi).get().unwrap().celsius, 48.3);
        let cores = [t("coretemp Core 0", 50.0), t("coretemp Core 1", 58.0)];
        assert_eq!(cpu_temp(&cores).get().unwrap().celsius, 58.0);
        assert!(matches!(
            cpu_temp(&[t("acpitz temp1", 27.8)]),
            Avail::Unavailable { ref code, .. } if code == "cputemp.none"
        ));
    }

    #[test]
    fn average_ignores_unknown_cores() {
        assert_eq!(average_mhz(&[2000, 0, 3000]), Avail::ok(2500.0));
        assert!(average_mhz(&[0, 0]).get().is_none());
    }

    #[test]
    fn energy_counter_wraps() {
        assert_eq!(energy_delta(100, 300, 1000), 200);
        assert_eq!(energy_delta(900, 100, 1000), 200);
        assert_eq!(energy_delta(900, 100, 0), 100);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rapl_from_fixture_directory() {
        let d = tempfile::tempdir().unwrap();
        let pkg = d.path().join("intel-rapl:0");
        let sub = d.path().join("intel-rapl:0:0");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(pkg.join("name"), "package-0\n").unwrap();
        std::fs::write(pkg.join("energy_uj"), "1000000\n").unwrap();
        std::fs::write(pkg.join("max_energy_range_uj"), "262143328850\n").unwrap();
        std::fs::write(sub.join("name"), "core\n").unwrap();
        std::fs::write(sub.join("energy_uj"), "5\n").unwrap();
        let mut p = Power::open_at(d.path());
        assert_eq!(p.zones.len(), 1);
        assert!(matches!(p.read(), Avail::Unavailable { ref code, .. } if code == "power.pending"));
        std::thread::sleep(std::time::Duration::from_millis(100));
        std::fs::write(pkg.join("energy_uj"), "3000000\n").unwrap();
        let w = *p.read().get().unwrap();
        assert!(w > 2.0 && w < 25.0, "{w}");

        let empty = tempfile::tempdir().unwrap();
        assert!(matches!(
            Power::open_at(empty.path()).read(),
            Avail::Unavailable { ref code, .. } if code == "power.missing"
        ));
    }
}
