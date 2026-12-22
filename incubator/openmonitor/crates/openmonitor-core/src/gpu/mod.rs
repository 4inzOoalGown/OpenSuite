#[cfg(any(target_os = "linux", windows))]
mod nvml;
#[cfg(windows)]
mod pdh;
#[cfg(any(windows, test))]
pub mod pdh_parse;
#[cfg(any(target_os = "linux", test))]
pub mod sysfs;

use crate::Avail;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuReading {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub source: String,
    pub util: Avail<f32>,
    pub temp_c: Avail<f32>,
    pub vram_used: Avail<u64>,
    pub vram_total: Avail<u64>,
    pub clock_mhz: Avail<u32>,
    pub power_w: Avail<f32>,
    pub fan_pct: Avail<f32>,
}

impl GpuReading {
    pub fn new(id: String, name: String, vendor: &str, source: &str) -> GpuReading {
        fn un<T>() -> Avail<T> {
            Avail::un("gpu.metric", "not reported by this source")
        }
        GpuReading {
            id,
            name,
            vendor: vendor.into(),
            source: source.into(),
            util: un(),
            temp_c: un(),
            vram_used: un(),
            vram_total: un(),
            clock_mhz: un(),
            power_w: un(),
            fan_pct: un(),
        }
    }

    pub fn heap_bytes(&self) -> usize {
        use crate::avail_heap as h;
        self.id.capacity()
            + self.name.capacity()
            + self.vendor.capacity()
            + self.source.capacity()
            + h(&self.util, |_| 0)
            + h(&self.temp_c, |_| 0)
            + h(&self.vram_used, |_| 0)
            + h(&self.vram_total, |_| 0)
            + h(&self.clock_mhz, |_| 0)
            + h(&self.power_w, |_| 0)
            + h(&self.fan_pct, |_| 0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub provider: String,
    pub adapters: Avail<usize>,
}

pub trait GpuProvider: Send {
    fn name(&self) -> &'static str;
    fn read(&mut self) -> Vec<GpuReading>;
}

pub struct Gpus {
    providers: Vec<Box<dyn GpuProvider>>,
    status: Vec<ProviderStatus>,
}

impl Gpus {
    pub fn from_parts(providers: Vec<Box<dyn GpuProvider>>, status: Vec<ProviderStatus>) -> Gpus {
        Gpus { providers, status }
    }

    pub fn detect() -> Gpus {
        #[allow(unused_mut)]
        let mut providers: Vec<Box<dyn GpuProvider>> = Vec::new();
        #[allow(unused_mut)]
        let mut status = Vec::new();
        #[cfg(any(target_os = "linux", windows))]
        let nvidia = match nvml::NvmlProvider::open() {
            Ok(p) => {
                status.push(ProviderStatus {
                    provider: "NVML".into(),
                    adapters: Avail::ok(p.count()),
                });
                providers.push(Box::new(p) as Box<dyn GpuProvider>);
                true
            }
            Err((code, reason)) => {
                status.push(ProviderStatus {
                    provider: "NVML".into(),
                    adapters: Avail::un(code, reason),
                });
                false
            }
        };
        #[cfg(target_os = "linux")]
        {
            let _ = nvidia;
            let root = std::path::Path::new("/sys/class/drm");
            for (name, opened) in [
                (
                    "amdgpu sysfs",
                    sysfs::SysfsProvider::open(root, sysfs::Kind::Amd),
                ),
                (
                    "i915/xe sysfs",
                    sysfs::SysfsProvider::open(root, sysfs::Kind::Intel),
                ),
            ] {
                match opened {
                    Ok(p) => {
                        status.push(ProviderStatus {
                            provider: name.into(),
                            adapters: Avail::ok(p.count()),
                        });
                        providers.push(Box::new(p));
                    }
                    Err((code, reason)) => status.push(ProviderStatus {
                        provider: name.into(),
                        adapters: Avail::un(code, reason),
                    }),
                }
            }
        }
        #[cfg(windows)]
        match pdh::PdhProvider::open(nvidia) {
            Ok(p) => {
                status.push(ProviderStatus {
                    provider: "PDH GPU Engine".into(),
                    adapters: Avail::ok(p.count()),
                });
                providers.push(Box::new(p));
            }
            Err((code, reason)) => status.push(ProviderStatus {
                provider: "PDH GPU Engine".into(),
                adapters: Avail::un(code, reason),
            }),
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        status.push(ProviderStatus {
            provider: "-".into(),
            adapters: Avail::un(
                "gpu.unsupported",
                "graphics adapters are not read on this operating system",
            ),
        });
        Gpus { providers, status }
    }

    pub fn status(&self) -> Vec<ProviderStatus> {
        self.status.clone()
    }

    pub fn read(&mut self) -> Avail<Vec<GpuReading>> {
        let all: Vec<GpuReading> = self.providers.iter_mut().flat_map(|p| p.read()).collect();
        if !all.is_empty() {
            return Avail::ok(all);
        }
        let reasons: Vec<String> = self
            .status
            .iter()
            .filter_map(|s| match &s.adapters {
                Avail::Unavailable { reason, .. } => Some(format!("{}: {}", s.provider, reason)),
                Avail::Available { .. } => None,
            })
            .collect();
        let nvml_missing = self.status.iter().any(|s| {
            matches!(&s.adapters, Avail::Unavailable { code, .. } if code == "gpu.nvml_missing")
        });
        Avail::un(
            if nvml_missing && self.providers.is_empty() {
                "gpu.none_nvml"
            } else {
                "gpu.none"
            },
            if reasons.is_empty() {
                "no supported graphics adapter found".to_string()
            } else {
                reasons.join("; ")
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(usize);
    impl GpuProvider for Fake {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn read(&mut self) -> Vec<GpuReading> {
            (0..self.0)
                .map(|i| GpuReading::new(format!("f{i}"), "Fake".into(), "Test", self.name()))
                .collect()
        }
    }

    #[test]
    fn readings_or_reasons() {
        let st = vec![ProviderStatus {
            provider: "NVML".into(),
            adapters: Avail::un("gpu.nvml_missing", "NVIDIA driver library not found"),
        }];
        let mut none = Gpus::from_parts(vec![], st.clone());
        match none.read() {
            Avail::Unavailable { code, reason } => {
                assert_eq!(code, "gpu.none_nvml");
                assert_eq!(reason, "NVML: NVIDIA driver library not found");
            }
            other => panic!("{other:?}"),
        }
        let mut two = Gpus::from_parts(vec![Box::new(Fake(2))], st);
        assert_eq!(two.read().get().unwrap().len(), 2);
    }

    #[test]
    fn detect_never_panics_and_states_every_provider() {
        let mut g = Gpus::detect();
        assert!(!g.status().is_empty());
        let _ = g.read();
    }
}
