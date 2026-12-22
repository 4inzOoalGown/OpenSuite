use super::{GpuProvider, GpuReading};
use crate::Avail;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::error::NvmlError;
use nvml_wrapper::Nvml;

pub struct NvmlProvider {
    nvml: Nvml,
    count: u32,
}

fn un<T>(e: NvmlError) -> Avail<T> {
    match e {
        NvmlError::NotSupported => {
            Avail::un("gpu.not_supported", "not supported by this GPU or driver")
        }
        NvmlError::NoPermission => Avail::un("gpu.denied", "the driver denied access"),
        other => Avail::un("gpu.error", other.to_string()),
    }
}

impl NvmlProvider {
    pub fn open() -> Result<NvmlProvider, (&'static str, String)> {
        let nvml = Nvml::init().map_err(|e| match e {
            NvmlError::LibloadingError(_) | NvmlError::LibraryNotFound => (
                "gpu.nvml_missing",
                "NVIDIA driver library not found".to_string(),
            ),
            NvmlError::DriverNotLoaded => (
                "gpu.nvml_driver",
                "the NVIDIA driver is not running".to_string(),
            ),
            other => ("gpu.error", other.to_string()),
        })?;
        let count = nvml
            .device_count()
            .map_err(|e| ("gpu.error", e.to_string()))?;
        if count == 0 {
            return Err(("gpu.nvml_none", "NVML reports no NVIDIA GPU".to_string()));
        }
        Ok(NvmlProvider { nvml, count })
    }

    pub fn count(&self) -> usize {
        self.count as usize
    }
}

impl GpuProvider for NvmlProvider {
    fn name(&self) -> &'static str {
        "NVML"
    }

    fn read(&mut self) -> Vec<GpuReading> {
        let mut out = Vec::new();
        for i in 0..self.count {
            let Ok(d) = self.nvml.device_by_index(i) else {
                continue;
            };
            let mut r = GpuReading::new(
                d.uuid().unwrap_or_else(|_| format!("nvml{i}")),
                d.name().unwrap_or_else(|_| format!("NVIDIA GPU {i}")),
                "NVIDIA",
                "NVML",
            );
            r.util = d
                .utilization_rates()
                .map(|u| Avail::ok(u.gpu as f32))
                .unwrap_or_else(un);
            r.temp_c = d
                .temperature(TemperatureSensor::Gpu)
                .map(|t| Avail::ok(t as f32))
                .unwrap_or_else(un);
            match d.memory_info() {
                Ok(m) => {
                    r.vram_used = Avail::ok(m.used);
                    r.vram_total = Avail::ok(m.total);
                }
                Err(e) => {
                    r.vram_used = un(e);
                    r.vram_total = Avail::un("gpu.error", "memory information unavailable");
                }
            }
            r.clock_mhz = d
                .clock_info(Clock::Graphics)
                .map(Avail::ok)
                .unwrap_or_else(un);
            r.power_w = d
                .power_usage()
                .map(|mw| Avail::ok(mw as f32 / 1000.0))
                .unwrap_or_else(un);
            r.fan_pct = d
                .fan_speed(0)
                .map(|f| Avail::ok(f as f32))
                .unwrap_or_else(un);
            out.push(r);
        }
        out
    }
}
