pub mod alerts;
pub mod cpu;
pub mod csv;
pub mod gpu;
pub mod procctl;
pub mod procs;
pub mod record;
pub mod selfstat;
pub mod service;
pub mod stats;
pub mod throttle;

pub use csv::{csv_row, to_csv, to_csv_full, CsvLayout, CSV_HEADER};
pub use gpu::GpuReading;

use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{
    Components, CpuRefreshKind, Disks, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Avail<T> {
    Available {
        value: T,
    },
    Unavailable {
        #[serde(default)]
        code: String,
        reason: String,
    },
}

impl<T> Avail<T> {
    pub fn un(code: &str, reason: impl Into<String>) -> Avail<T> {
        Avail::Unavailable {
            code: code.into(),
            reason: reason.into(),
        }
    }

    pub fn ok(value: T) -> Avail<T> {
        Avail::Available { value }
    }

    pub fn get(&self) -> Option<&T> {
        match self {
            Avail::Available { value } => Some(value),
            Avail::Unavailable { .. } => None,
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Avail<U> {
        match self {
            Avail::Available { value } => Avail::Available { value: f(value) },
            Avail::Unavailable { code, reason } => Avail::Unavailable { code, reason },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Temp {
    pub label: String,
    pub celsius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskSample {
    pub name: String,
    pub mount: String,
    pub fs: String,
    pub total: u64,
    pub available: u64,
    pub read_bps: f64,
    pub write_bps: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetSample {
    pub name: String,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub rx_total: u64,
    pub tx_total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub at_ms: u64,
    pub unix_ms: u64,
    pub cpu: f32,
    pub cores: Vec<f32>,
    pub core_mhz: Vec<u64>,
    pub cpu_mhz: Avail<f64>,
    pub cpu_temp: Avail<Temp>,
    pub cpu_power_w: Avail<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub mem_available: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub disks: Vec<DiskSample>,
    pub nets: Vec<NetSample>,
    pub temps: Avail<Vec<Temp>>,
    pub gpu: Avail<Vec<GpuReading>>,
    pub self_cpu: f32,
    pub self_rss: u64,
    pub sample_ms: f64,
}

pub(crate) fn avail_heap<T>(a: &Avail<T>, inner: impl Fn(&T) -> usize) -> usize {
    match a {
        Avail::Available { value } => inner(value),
        Avail::Unavailable { code, reason } => code.capacity() + reason.capacity(),
    }
}

fn temps_heap(v: &[Temp], cap: usize) -> usize {
    cap * std::mem::size_of::<Temp>() + v.iter().map(|t| t.label.capacity()).sum::<usize>()
}

impl Sample {
    pub fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        self.cores.capacity() * size_of::<f32>()
            + self.core_mhz.capacity() * size_of::<u64>()
            + avail_heap(&self.cpu_mhz, |_| 0)
            + avail_heap(&self.cpu_temp, |t| t.label.capacity())
            + avail_heap(&self.cpu_power_w, |_| 0)
            + self.disks.capacity() * size_of::<DiskSample>()
            + self
                .disks
                .iter()
                .map(|d| d.name.capacity() + d.mount.capacity() + d.fs.capacity())
                .sum::<usize>()
            + self.nets.capacity() * size_of::<NetSample>()
            + self.nets.iter().map(|n| n.name.capacity()).sum::<usize>()
            + avail_heap(&self.temps, |v| temps_heap(v, v.capacity()))
            + avail_heap(&self.gpu, |v| {
                v.capacity() * size_of::<GpuReading>()
                    + v.iter().map(GpuReading::heap_bytes).sum::<usize>()
            })
    }
}

pub fn rate(bytes: u64, secs: f64) -> f64 {
    if secs <= 0.0 {
        0.0
    } else {
        bytes as f64 / secs
    }
}

pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn is_loopback(name: &str) -> bool {
    name == "lo" || name.starts_with("Loopback") || name.starts_with("lo0")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorOptions {
    pub gpu: bool,
}

impl Default for MonitorOptions {
    fn default() -> Self {
        MonitorOptions { gpu: true }
    }
}

pub struct Monitor {
    sys: System,
    disks: Disks,
    nets: Networks,
    comps: Components,
    rapl: cpu::Power,
    gpus: Option<gpu::Gpus>,
    pid: Option<Pid>,
    last: Instant,
    start: Instant,
}

impl Default for Monitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor {
    pub fn new() -> Monitor {
        Self::with_options(MonitorOptions::default())
    }

    pub fn with_options(o: MonitorOptions) -> Monitor {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing().with_cpu(CpuRefreshKind::everything()),
        );
        sys.refresh_memory();
        let pid = sysinfo::get_current_pid().ok();
        let mut m = Monitor {
            sys,
            disks: Disks::new_with_refreshed_list(),
            nets: Networks::new_with_refreshed_list(),
            comps: Components::new_with_refreshed_list(),
            rapl: cpu::Power::open(),
            gpus: o.gpu.then(gpu::Gpus::detect),
            pid,
            last: Instant::now(),
            start: Instant::now(),
        };
        m.refresh_self();
        m
    }

    pub fn cpu_info(&self) -> cpu::CpuInfo {
        cpu::CpuInfo::read(&self.sys)
    }

    pub fn gpu_providers(&self) -> Vec<gpu::ProviderStatus> {
        match &self.gpus {
            Some(g) => g.status(),
            None => vec![],
        }
    }

    fn refresh_self(&mut self) {
        if let Some(pid) = self.pid {
            self.sys.refresh_processes_specifics(
                ProcessesToUpdate::Some(&[pid]),
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
        }
    }

    pub fn sample(&mut self) -> Sample {
        let t0 = Instant::now();
        let secs = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        self.sys.refresh_cpu_specifics(CpuRefreshKind::everything());
        self.sys.refresh_memory();
        self.disks.refresh(true);
        self.nets.refresh(true);
        self.comps.refresh(true);
        self.refresh_self();

        let mut seen = HashSet::new();
        let mut disks = Vec::new();
        for d in self.disks.list() {
            if seen.insert(d.name().to_os_string()) {
                let u = d.usage();
                disks.push(DiskSample {
                    name: d.name().to_string_lossy().into_owned(),
                    mount: d.mount_point().to_string_lossy().into_owned(),
                    fs: d.file_system().to_string_lossy().into_owned(),
                    total: d.total_space(),
                    available: d.available_space(),
                    read_bps: rate(u.read_bytes, secs),
                    write_bps: rate(u.written_bytes, secs),
                });
            }
        }
        let mut nets: Vec<NetSample> = self
            .nets
            .list()
            .iter()
            .filter(|(name, _)| !is_loopback(name))
            .map(|(name, n)| NetSample {
                name: name.clone(),
                rx_bps: rate(n.received(), secs),
                tx_bps: rate(n.transmitted(), secs),
                rx_total: n.total_received(),
                tx_total: n.total_transmitted(),
            })
            .collect();
        nets.sort_by(|a, b| a.name.cmp(&b.name));
        let temps: Vec<Temp> = self
            .comps
            .list()
            .iter()
            .filter_map(|c| {
                c.temperature()
                    .filter(|t| t.is_finite() && *t > -50.0)
                    .map(|t| Temp {
                        label: c.label().to_string(),
                        celsius: t,
                    })
            })
            .collect();
        let core_mhz: Vec<u64> = self.sys.cpus().iter().map(|c| c.frequency()).collect();
        let me = self.pid.and_then(|p| self.sys.process(p));
        let (self_cpu, self_rss) = me.map(|p| (p.cpu_usage(), p.memory())).unwrap_or((0.0, 0));
        Sample {
            at_ms: self.start.elapsed().as_millis() as u64,
            unix_ms: unix_ms(),
            cpu: self.sys.global_cpu_usage(),
            cores: self.sys.cpus().iter().map(|c| c.cpu_usage()).collect(),
            cpu_mhz: cpu::average_mhz(&core_mhz),
            core_mhz,
            cpu_temp: cpu::cpu_temp(&temps),
            cpu_power_w: self.rapl.read(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            mem_available: self.sys.available_memory(),
            swap_used: self.sys.used_swap(),
            swap_total: self.sys.total_swap(),
            disk_read_bps: disks.iter().map(|d| d.read_bps).sum(),
            disk_write_bps: disks.iter().map(|d| d.write_bps).sum(),
            net_rx_bps: nets.iter().map(|n| n.rx_bps).sum(),
            net_tx_bps: nets.iter().map(|n| n.tx_bps).sum(),
            disks,
            nets,
            temps: if temps.is_empty() {
                Avail::un(
                    "temps.none",
                    "no temperature sensors are exposed to this user",
                )
            } else {
                Avail::ok(temps)
            },
            gpu: match self.gpus.as_mut() {
                Some(g) => g.read(),
                None => Avail::un("gpu.off", "GPU monitoring is switched off"),
            },
            self_cpu,
            self_rss,
            sample_ms: t0.elapsed().as_secs_f64() * 1000.0,
        }
    }
}

pub struct History {
    pub cap: usize,
    pub samples: VecDeque<Sample>,
}

impl History {
    pub fn new(cap: usize) -> History {
        History {
            cap: cap.max(1),
            samples: VecDeque::new(),
        }
    }

    pub fn push(&mut self, s: Sample) {
        while self.samples.len() >= self.cap {
            self.samples.pop_front();
        }
        self.samples.push_back(s);
    }

    pub fn set_cap(&mut self, cap: usize) {
        self.cap = cap.max(1);
        let extra = self.samples.len().saturating_sub(self.cap);
        self.samples.drain(..extra);
        self.samples.shrink_to(self.cap);
    }

    pub fn approx_bytes(&self) -> usize {
        self.samples.capacity() * std::mem::size_of::<Sample>()
            + self.samples.iter().map(Sample::heap_bytes).sum::<usize>()
    }

    pub fn since(&self, at_ms: u64) -> Vec<Sample> {
        self.samples
            .iter()
            .filter(|s| s.at_ms > at_ms)
            .cloned()
            .collect()
    }
}
