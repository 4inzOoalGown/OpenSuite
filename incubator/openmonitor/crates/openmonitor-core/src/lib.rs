use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::time::Instant;
use sysinfo::{Components, Disks, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Avail<T> {
    Available { value: T },
    Unavailable { reason: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Temp {
    pub label: String,
    pub celsius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub at_ms: u64,
    pub cpu: f32,
    pub cores: Vec<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub temps: Avail<Vec<Temp>>,
    pub gpu: Avail<f32>,
    pub self_cpu: f32,
    pub self_rss: u64,
    pub sample_ms: f64,
}

pub const GPU_REASON: &str =
    "GPU load is not read in this version (it needs vendor libraries such as NVML or D3DKMT)";

pub fn rate(bytes: u64, secs: f64) -> f64 {
    if secs <= 0.0 {
        0.0
    } else {
        bytes as f64 / secs
    }
}

pub struct Monitor {
    sys: System,
    disks: Disks,
    nets: Networks,
    comps: Components,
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
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let pid = sysinfo::get_current_pid().ok();
        let mut m = Monitor {
            sys,
            disks: Disks::new_with_refreshed_list(),
            nets: Networks::new_with_refreshed_list(),
            comps: Components::new_with_refreshed_list(),
            pid,
            last: Instant::now(),
            start: Instant::now(),
        };
        m.refresh_self();
        m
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
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.disks.refresh(true);
        self.nets.refresh(true);
        self.comps.refresh(true);
        self.refresh_self();

        let mut seen = HashSet::new();
        let (mut rd, mut wr) = (0u64, 0u64);
        for d in self.disks.list() {
            if seen.insert(d.name().to_os_string()) {
                let u = d.usage();
                rd += u.read_bytes;
                wr += u.written_bytes;
            }
        }
        let (mut rx, mut tx) = (0u64, 0u64);
        for (name, n) in self.nets.list() {
            if name == "lo" || name.starts_with("Loopback") {
                continue;
            }
            rx += n.received();
            tx += n.transmitted();
        }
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
        let me = self.pid.and_then(|p| self.sys.process(p));
        Sample {
            at_ms: self.start.elapsed().as_millis() as u64,
            cpu: self.sys.global_cpu_usage(),
            cores: self.sys.cpus().iter().map(|c| c.cpu_usage()).collect(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            swap_used: self.sys.used_swap(),
            swap_total: self.sys.total_swap(),
            disk_read_bps: rate(rd, secs),
            disk_write_bps: rate(wr, secs),
            net_rx_bps: rate(rx, secs),
            net_tx_bps: rate(tx, secs),
            temps: if temps.is_empty() {
                Avail::Unavailable {
                    reason: "no temperature sensors are exposed to this user".into(),
                }
            } else {
                Avail::Available { value: temps }
            },
            gpu: Avail::Unavailable {
                reason: GPU_REASON.into(),
            },
            self_cpu: me.map(|p| p.cpu_usage()).unwrap_or(0.0),
            self_rss: me.map(|p| p.memory()).unwrap_or(0),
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
        if self.samples.len() == self.cap {
            self.samples.pop_front();
        }
        self.samples.push_back(s);
    }

    pub fn since(&self, at_ms: u64) -> Vec<Sample> {
        self.samples
            .iter()
            .filter(|s| s.at_ms > at_ms)
            .cloned()
            .collect()
    }
}

pub const CSV_HEADER: &str = "time_ms,cpu_percent,mem_used_bytes,mem_total_bytes,swap_used_bytes,disk_read_bytes_per_s,disk_write_bytes_per_s,net_rx_bytes_per_s,net_tx_bytes_per_s,temp_max_c,openmonitor_cpu_percent";

pub fn csv_row(s: &Sample) -> String {
    let tmax = match &s.temps {
        Avail::Available { value } => value
            .iter()
            .map(|t| t.celsius)
            .fold(f32::MIN, f32::max)
            .to_string(),
        Avail::Unavailable { .. } => String::new(),
    };
    format!(
        "{},{:.1},{},{},{},{:.0},{:.0},{:.0},{:.0},{},{:.2}",
        s.at_ms,
        s.cpu,
        s.mem_used,
        s.mem_total,
        s.swap_used,
        s.disk_read_bps,
        s.disk_write_bps,
        s.net_rx_bps,
        s.net_tx_bps,
        tmax,
        s.self_cpu
    )
}

pub fn to_csv<'a>(samples: impl IntoIterator<Item = &'a Sample>) -> String {
    let mut out = String::from(CSV_HEADER);
    out.push('\n');
    for s in samples {
        out.push_str(&csv_row(s));
        out.push('\n');
    }
    out
}
