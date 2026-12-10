use crate::gpu::{GpuReading, Gpus, ProviderStatus};
use crate::Avail;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use sysinfo::{Components, CpuRefreshKind, RefreshKind, System};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Sample {
    pub t_ms: f64,
    pub cpu: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cores: Vec<f32>,
    pub ram_used: Option<u64>,
    pub ram_total: Option<u64>,
    pub gpu_util: Option<f32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub cpu_temp: Option<f32>,
    pub gpu_temp: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SystemInfo {
    pub os: String,
    pub kernel: String,
    pub cpu: String,
    pub cores_logical: usize,
    pub cores_physical: Option<usize>,
    pub ram_total: Option<u64>,
    pub gpus: Vec<String>,
    pub driver: Option<String>,
    pub origin: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Reading {
    pub sample: Sample,
    pub unavailable: BTreeMap<String, String>,
    pub gpu_name: Option<String>,
    pub gpu_source: Option<String>,
    pub cpu_temp_sensor: Option<String>,
    pub providers: Vec<ProviderStatus>,
}

pub trait Sampler: Send {
    fn sample(&mut self) -> Reading;
    fn system(&mut self) -> SystemInfo;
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

pub fn cpu_temp(temps: &[(String, f32)]) -> Option<(String, f32)> {
    for want in CPU_SENSORS {
        let best = temps
            .iter()
            .filter(|(l, _)| l.to_lowercase().starts_with(want))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(b) = best {
            return Some(b.clone());
        }
    }
    None
}

pub fn pick_gpu(list: &[GpuReading]) -> Option<&GpuReading> {
    list.iter()
        .max_by_key(|g| {
            (
                g.vram_total.get().copied().unwrap_or(0),
                g.util.get().is_some() as u8,
            )
        })
        .or(list.first())
}

fn reason<T>(a: &Avail<T>) -> String {
    match a {
        Avail::Unavailable { reason, .. } => reason.clone(),
        Avail::Available { .. } => String::new(),
    }
}

pub fn apply_gpu(r: &mut Reading, gpus: Avail<Vec<GpuReading>>) {
    match gpus {
        Avail::Available { value } => {
            let Some(g) = pick_gpu(&value) else { return };
            r.gpu_name = Some(g.name.clone());
            r.gpu_source = Some(g.source.clone());
            for (key, v, why) in [
                ("gpu_util", g.util.get().copied(), reason(&g.util)),
                ("gpu_temp", g.temp_c.get().copied(), reason(&g.temp_c)),
            ] {
                match v {
                    Some(x) if key == "gpu_util" => r.sample.gpu_util = Some(x),
                    Some(x) => r.sample.gpu_temp = Some(x),
                    None => {
                        r.unavailable.insert(key.into(), why);
                    }
                }
            }
            match (g.vram_used.get(), g.vram_total.get()) {
                (Some(u), t) => {
                    r.sample.vram_used = Some(*u);
                    r.sample.vram_total = t.copied();
                }
                _ => {
                    r.unavailable.insert("vram".into(), reason(&g.vram_used));
                }
            }
        }
        Avail::Unavailable { reason, .. } => {
            for k in ["gpu_util", "gpu_temp", "vram"] {
                r.unavailable.insert(k.into(), reason.clone());
            }
        }
    }
}

pub struct SystemSampler {
    sys: System,
    comps: Components,
    gpus: Option<Gpus>,
    with_gpu: bool,
}

impl SystemSampler {
    pub fn new(with_gpu: bool) -> SystemSampler {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing().with_cpu_usage()),
        );
        sys.refresh_memory();
        SystemSampler {
            sys,
            comps: Components::new_with_refreshed_list(),
            gpus: None,
            with_gpu,
        }
    }

    fn gpus(&mut self) -> Option<&mut Gpus> {
        if self.with_gpu && self.gpus.is_none() {
            self.gpus = Some(Gpus::detect());
        }
        self.gpus.as_mut()
    }
}

fn no_temp_reason() -> &'static str {
    if cfg!(windows) {
        "no processor temperature was reported by WMI (the ACPI thermal zone usually needs administrator rights and many PCs do not provide it)"
    } else {
        "no processor temperature sensor (k10temp, coretemp, zenpower, cpu_thermal) is exposed through hwmon"
    }
}

impl Sampler for SystemSampler {
    fn sample(&mut self) -> Reading {
        self.sys
            .refresh_cpu_specifics(CpuRefreshKind::nothing().with_cpu_usage());
        self.sys.refresh_memory();
        self.comps.refresh(true);
        let temps: Vec<(String, f32)> = self
            .comps
            .list()
            .iter()
            .filter_map(|c| {
                c.temperature()
                    .filter(|t| t.is_finite() && *t > -50.0)
                    .map(|t| (c.label().to_string(), t))
            })
            .collect();
        let mut r = Reading {
            sample: Sample {
                t_ms: crate::now_ms() as f64,
                cpu: Some(self.sys.global_cpu_usage()),
                cores: self.sys.cpus().iter().map(|c| c.cpu_usage()).collect(),
                ram_used: Some(self.sys.used_memory()),
                ram_total: Some(self.sys.total_memory()),
                ..Sample::default()
            },
            ..Reading::default()
        };
        match cpu_temp(&temps) {
            Some((label, c)) => {
                r.sample.cpu_temp = Some(c);
                r.cpu_temp_sensor = Some(label);
            }
            None => {
                r.unavailable
                    .insert("cpu_temp".into(), no_temp_reason().into());
            }
        }
        let with_gpu = self.with_gpu;
        match self.gpus() {
            Some(g) => {
                let read = g.read();
                r.providers = g.status();
                apply_gpu(&mut r, read);
            }
            None if !with_gpu => apply_gpu(
                &mut r,
                Avail::un("gpu.off", "graphics adapter reading is switched off"),
            ),
            None => {}
        }
        r
    }

    fn system(&mut self) -> SystemInfo {
        let gpus = match self.gpus() {
            Some(g) => g
                .read()
                .get()
                .map(|v| v.iter().map(|x| x.name.clone()).collect())
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let first = self.sys.cpus().first();
        SystemInfo {
            os: System::long_os_version().unwrap_or_else(System::distribution_id),
            kernel: System::kernel_version().unwrap_or_default(),
            cpu: first
                .map(|c| c.brand().trim().to_string())
                .unwrap_or_default(),
            cores_logical: self.sys.cpus().len(),
            cores_physical: System::physical_core_count(),
            ram_total: Some(self.sys.total_memory()),
            gpus,
            driver: None,
            origin: "system".into(),
            extra: BTreeMap::new(),
        }
    }
}

pub struct FakeSampler {
    pub n: u64,
}

impl Sampler for FakeSampler {
    fn sample(&mut self) -> Reading {
        self.n += 1;
        let k = (self.n % 10) as f32;
        let mut r = Reading {
            sample: Sample {
                t_ms: crate::now_ms() as f64,
                cpu: Some(40.0 + k),
                cores: vec![30.0 + k, 50.0 + k, 40.0, 40.0],
                ram_used: Some(6 << 30),
                ram_total: Some(16 << 30),
                gpu_util: Some(90.0 + k / 2.0),
                vram_used: None,
                vram_total: None,
                cpu_temp: Some(60.0 + k),
                gpu_temp: None,
            },
            gpu_name: Some("Synthetic GPU".into()),
            gpu_source: Some("synthetic".into()),
            cpu_temp_sensor: Some("synthetic".into()),
            ..Reading::default()
        };
        r.unavailable.insert(
            "vram".into(),
            "not reported by the synthetic sampler".into(),
        );
        r.unavailable.insert(
            "gpu_temp".into(),
            "not reported by the synthetic sampler".into(),
        );
        r
    }

    fn system(&mut self) -> SystemInfo {
        SystemInfo {
            os: "Synthetic OS".into(),
            kernel: "0.0".into(),
            cpu: "Synthetic CPU".into(),
            cores_logical: 4,
            cores_physical: Some(4),
            ram_total: Some(16 << 30),
            gpus: vec!["Synthetic GPU".into()],
            driver: None,
            origin: "synthetic".into(),
            extra: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_cpu_sensor_by_priority() {
        let t = vec![
            ("acpitz temp1".to_string(), 30.0),
            ("coretemp Core 0".to_string(), 50.0),
            ("coretemp Package id 0".to_string(), 55.0),
        ];
        assert_eq!(cpu_temp(&t).unwrap().1, 55.0);
        assert!(cpu_temp(&t[..1]).is_none());
    }

    #[test]
    fn gpu_unavailable_reasons_are_kept() {
        let mut r = Reading::default();
        apply_gpu(
            &mut r,
            Avail::un("gpu.none", "no supported graphics adapter found"),
        );
        assert_eq!(r.unavailable["vram"], "no supported graphics adapter found");
        assert!(r.sample.gpu_util.is_none());
        let mut g = GpuReading::new("x".into(), "Test GPU".into(), "AMD", "amdgpu sysfs");
        g.util = Avail::ok(55.0);
        g.vram_used = Avail::ok(1 << 30);
        g.vram_total = Avail::ok(8 << 30);
        let mut r = Reading::default();
        apply_gpu(&mut r, Avail::ok(vec![g]));
        assert_eq!(r.sample.gpu_util, Some(55.0));
        assert_eq!(r.sample.vram_total, Some(8 << 30));
        assert_eq!(r.unavailable["gpu_temp"], "not reported by this source");
    }

    #[test]
    fn system_sampler_never_invents_values() {
        let mut s = SystemSampler::new(false);
        let r = s.sample();
        assert!(r.sample.ram_total.unwrap() > 0);
        assert!(r.sample.gpu_util.is_none());
        assert!(r.unavailable.contains_key("gpu_util"));
        assert!(r.sample.cpu_temp.is_some() != r.unavailable.contains_key("cpu_temp"));
    }
}
