use super::pdh_parse::{adapter_memory, engine_utilisation, luid_key};
use super::{GpuProvider, GpuReading};
use crate::Avail;
use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
};

struct Adapter {
    luid: String,
    name: String,
    vendor_id: u32,
    device_id: u32,
    dedicated: u64,
}

pub struct PdhProvider {
    query: PDH_HQUERY,
    engine: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    adapters: Vec<Adapter>,
}

unsafe impl Send for PdhProvider {}

fn vendor(id: u32) -> &'static str {
    match id {
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x10de => "NVIDIA",
        0x5143 => "Qualcomm",
        _ => "",
    }
}

fn adapters(skip_nvidia: bool) -> Vec<Adapter> {
    let mut out = Vec::new();
    let Ok(f) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return out;
    };
    let mut i = 0;
    while let Ok(a) = unsafe { f.EnumAdapters1(i) } {
        i += 1;
        let Ok(d) = (unsafe { a.GetDesc1() }) else {
            continue;
        };
        if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || d.VendorId == 0x1414 {
            continue;
        }
        if skip_nvidia && d.VendorId == 0x10de {
            continue;
        }
        let luid = luid_key(d.AdapterLuid.HighPart, d.AdapterLuid.LowPart);
        if out.iter().any(|x: &Adapter| x.luid == luid) {
            continue;
        }
        let len = d.Description.iter().position(|c| *c == 0).unwrap_or(128);
        out.push(Adapter {
            luid,
            name: String::from_utf16_lossy(&d.Description[..len])
                .trim()
                .to_string(),
            vendor_id: d.VendorId,
            device_id: d.DeviceId,
            dedicated: d.DedicatedVideoMemory as u64,
        });
    }
    out
}

fn array(counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
    let mut size = 0u32;
    let mut count = 0u32;
    let r = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None)
    };
    if r != PDH_MORE_DATA || size == 0 {
        return if r == 0 { Some(vec![]) } else { None };
    }
    let n = (size as usize).div_ceil(std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
    let mut buf: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = vec![Default::default(); n + 1];
    let r = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut size,
            &mut count,
            Some(buf.as_mut_ptr()),
        )
    };
    if r != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(count as usize);
    for item in &buf[..count as usize] {
        let st = item.FmtValue.CStatus;
        if st != PDH_CSTATUS_VALID_DATA && st != PDH_CSTATUS_NEW_DATA {
            continue;
        }
        let name = unsafe { item.szName.to_string() }.unwrap_or_default();
        out.push((name, unsafe { item.FmtValue.Anonymous.doubleValue }));
    }
    Some(out)
}

impl PdhProvider {
    pub fn open(nvml_active: bool) -> Result<PdhProvider, (&'static str, String)> {
        let list = adapters(nvml_active);
        if list.is_empty() {
            return Err(if nvml_active {
                (
                    "gpu.pdh_none",
                    "no other graphics adapter than the NVIDIA ones read through NVML".into(),
                )
            } else {
                (
                    "gpu.pdh_none",
                    "DXGI lists no hardware graphics adapter".into(),
                )
            });
        }
        let mut query = PDH_HQUERY::default();
        let r = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if r != 0 {
            return Err(("gpu.pdh", format!("PdhOpenQuery failed (0x{r:08x})")));
        }
        let mut engine = PDH_HCOUNTER::default();
        let mut memory = PDH_HCOUNTER::default();
        let r1 = unsafe {
            PdhAddEnglishCounterW(
                query,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut engine,
            )
        };
        let r2 = unsafe {
            PdhAddEnglishCounterW(
                query,
                w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
                0,
                &mut memory,
            )
        };
        if r1 != 0 {
            unsafe { PdhCloseQuery(query) };
            return Err((
                "gpu.pdh_counters",
                "the GPU Engine performance counters are not available (Windows 10 1709 or later with a WDDM 2.x driver is needed)".into(),
            ));
        }
        if r2 != 0 {
            memory = PDH_HCOUNTER::default();
        }
        unsafe { PdhCollectQueryData(query) };
        Ok(PdhProvider {
            query,
            engine,
            memory,
            adapters: list,
        })
    }

    pub fn count(&self) -> usize {
        self.adapters.len()
    }
}

impl Drop for PdhProvider {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

impl GpuProvider for PdhProvider {
    fn name(&self) -> &'static str {
        "PDH GPU Engine"
    }

    fn read(&mut self) -> Vec<GpuReading> {
        let ok = unsafe { PdhCollectQueryData(self.query) } == 0;
        let eng = if ok { array(self.engine) } else { None };
        let mem = if ok && !self.memory.is_invalid() {
            array(self.memory)
        } else {
            None
        };
        let util = eng
            .as_ref()
            .map(|v| engine_utilisation(v.iter().map(|(n, x)| (n.as_str(), *x))));
        let used = mem
            .as_ref()
            .map(|v| adapter_memory(v.iter().map(|(n, x)| (n.as_str(), *x))));
        fn drv<T>() -> Avail<T> {
            Avail::un("gpu.windows_driver", "needs the vendor's driver interface")
        }
        self.adapters
            .iter()
            .map(|a| {
                let mut r = GpuReading::new(
                    format!("luid:{}", a.luid),
                    if a.name.is_empty() {
                        format!("GPU {:04x}:{:04x}", a.vendor_id, a.device_id)
                    } else {
                        a.name.clone()
                    },
                    vendor(a.vendor_id),
                    "PDH GPU Engine",
                );
                r.util = match &util {
                    Some(u) => Avail::ok(u.get(&a.luid).copied().unwrap_or(0.0) as f32),
                    None => Avail::un("gpu.pending", "waiting for a second reading"),
                };
                r.vram_used = match &used {
                    Some(u) => match u.get(&a.luid) {
                        Some(b) => Avail::ok(*b),
                        None => Avail::un("gpu.metric", "not reported by this source"),
                    },
                    None => Avail::un("gpu.metric", "not reported by this source"),
                };
                r.vram_total = if a.dedicated > 0 {
                    Avail::ok(a.dedicated)
                } else {
                    Avail::un("gpu.shared", "integrated graphics use shared system memory")
                };
                r.temp_c = drv();
                r.clock_mhz = drv();
                r.power_w = drv();
                r.fan_pct = drv();
                r
            })
            .collect()
    }
}
