use crate::{Avail, Sample};
use std::fmt::Write;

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

pub fn field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn opt<T: std::fmt::Display>(a: Option<T>) -> String {
    a.map(|v| v.to_string()).unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CsvLayout {
    pub cores: usize,
    pub disks: Vec<String>,
    pub nets: Vec<String>,
    pub gpus: Vec<(String, String)>,
}

impl CsvLayout {
    pub fn from_samples<'a>(samples: impl IntoIterator<Item = &'a Sample>) -> CsvLayout {
        let mut l = CsvLayout::default();
        for s in samples {
            l.cores = l.cores.max(s.cores.len());
            for d in &s.disks {
                if !l.disks.contains(&d.name) {
                    l.disks.push(d.name.clone());
                }
            }
            for n in &s.nets {
                if !l.nets.contains(&n.name) {
                    l.nets.push(n.name.clone());
                }
            }
            if let Some(g) = s.gpu.get() {
                for x in g {
                    if !l.gpus.iter().any(|(id, _)| id == &x.id) {
                        l.gpus.push((x.id.clone(), x.name.clone()));
                    }
                }
            }
        }
        l
    }

    pub fn header(&self) -> String {
        let mut h = String::from(CSV_HEADER);
        h.push_str(
            ",unix_time_ms,cpu_mhz_avg,cpu_temp_c,cpu_power_w,mem_available_bytes,swap_total_bytes",
        );
        for i in 0..self.cores {
            let _ = write!(h, ",core{i}_percent");
        }
        for i in 0..self.cores {
            let _ = write!(h, ",core{i}_mhz");
        }
        for d in &self.disks {
            for c in ["read_bytes_per_s", "write_bytes_per_s", "free_bytes"] {
                let _ = write!(h, ",{}", field(&format!("disk[{d}]_{c}")));
            }
        }
        for n in &self.nets {
            for c in ["rx_bytes_per_s", "tx_bytes_per_s"] {
                let _ = write!(h, ",{}", field(&format!("net[{n}]_{c}")));
            }
        }
        for (i, (_, name)) in self.gpus.iter().enumerate() {
            for c in [
                "util_percent",
                "temp_c",
                "vram_used_bytes",
                "vram_total_bytes",
                "clock_mhz",
                "power_w",
                "fan_percent",
            ] {
                let _ = write!(h, ",{}", field(&format!("gpu{i}[{name}]_{c}")));
            }
        }
        h
    }

    pub fn row(&self, s: &Sample) -> String {
        let mut r = csv_row(s);
        let _ = write!(
            r,
            ",{},{},{},{},{},{}",
            s.unix_ms,
            opt(s.cpu_mhz.get().map(|v| format!("{v:.0}"))),
            opt(s.cpu_temp.get().map(|t| t.celsius)),
            opt(s.cpu_power_w.get().map(|w| format!("{w:.2}"))),
            s.mem_available,
            s.swap_total
        );
        for i in 0..self.cores {
            let _ = write!(r, ",{}", opt(s.cores.get(i).map(|v| format!("{v:.1}"))));
        }
        for i in 0..self.cores {
            let _ = write!(r, ",{}", opt(s.core_mhz.get(i).filter(|m| **m > 0)));
        }
        for name in &self.disks {
            match s.disks.iter().find(|d| &d.name == name) {
                Some(d) => {
                    let _ = write!(r, ",{:.0},{:.0},{}", d.read_bps, d.write_bps, d.available);
                }
                None => r.push_str(",,,"),
            }
        }
        for name in &self.nets {
            match s.nets.iter().find(|n| &n.name == name) {
                Some(n) => {
                    let _ = write!(r, ",{:.0},{:.0}", n.rx_bps, n.tx_bps);
                }
                None => r.push_str(",,"),
            }
        }
        let gpus = s.gpu.get();
        for (id, _) in &self.gpus {
            match gpus.and_then(|g| g.iter().find(|x| &x.id == id)) {
                Some(g) => {
                    let _ = write!(
                        r,
                        ",{},{},{},{},{},{},{}",
                        opt(g.util.get().map(|v| format!("{v:.1}"))),
                        opt(g.temp_c.get()),
                        opt(g.vram_used.get()),
                        opt(g.vram_total.get()),
                        opt(g.clock_mhz.get()),
                        opt(g.power_w.get().map(|v| format!("{v:.2}"))),
                        opt(g.fan_pct.get().map(|v| format!("{v:.0}")))
                    );
                }
                None => r.push_str(",,,,,,,"),
            }
        }
        r
    }
}

pub fn to_csv_full<'a, I>(samples: I) -> String
where
    I: IntoIterator<Item = &'a Sample> + Clone,
{
    let l = CsvLayout::from_samples(samples.clone());
    let mut out = l.header();
    out.push('\n');
    for s in samples {
        out.push_str(&l.row(s));
        out.push('\n');
    }
    out
}
