use crate::Sample;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stat {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub last: f64,
    pub count: usize,
}

#[derive(Default)]
struct Acc {
    min: f64,
    max: f64,
    sum: f64,
    last: f64,
    n: usize,
}

impl Acc {
    fn add(&mut self, v: f64) {
        if !v.is_finite() {
            return;
        }
        if self.n == 0 {
            self.min = v;
            self.max = v;
        } else {
            self.min = self.min.min(v);
            self.max = self.max.max(v);
        }
        self.sum += v;
        self.last = v;
        self.n += 1;
    }
}

pub fn summarize(values: impl IntoIterator<Item = f64>) -> Option<(f64, f64, f64)> {
    let mut a = Acc::default();
    values.into_iter().for_each(|v| a.add(v));
    (a.n > 0).then(|| (a.min, a.max, a.sum / a.n as f64))
}

struct Table {
    order: Vec<(String, String, String)>,
    acc: std::collections::HashMap<String, Acc>,
}

impl Table {
    fn add(&mut self, key: String, label: &str, unit: &str, v: f64) {
        if !self.acc.contains_key(&key) {
            self.order
                .push((key.clone(), label.to_string(), unit.to_string()));
        }
        self.acc.entry(key).or_default().add(v);
    }
}

pub fn history_stats<'a>(samples: impl IntoIterator<Item = &'a Sample>) -> Vec<Stat> {
    let mut t = Table {
        order: vec![],
        acc: Default::default(),
    };
    for s in samples {
        t.add("cpu".into(), "", "%", s.cpu as f64);
        if let Some(m) = s.cpu_mhz.get() {
            t.add("cpu_mhz".into(), "", "MHz", *m);
        }
        if let Some(c) = s.cpu_temp.get() {
            t.add("cpu_temp".into(), &c.label, "°C", c.celsius as f64);
        }
        if let Some(w) = s.cpu_power_w.get() {
            t.add("cpu_power".into(), "", "W", *w as f64);
        }
        t.add("mem_used".into(), "", "B", s.mem_used as f64);
        if s.mem_total > 0 {
            t.add(
                "mem_pct".into(),
                "",
                "%",
                s.mem_used as f64 * 100.0 / s.mem_total as f64,
            );
        }
        if s.swap_total > 0 {
            t.add("swap_used".into(), "", "B", s.swap_used as f64);
        }
        t.add("disk_read".into(), "", "B/s", s.disk_read_bps);
        t.add("disk_write".into(), "", "B/s", s.disk_write_bps);
        t.add("net_rx".into(), "", "B/s", s.net_rx_bps);
        t.add("net_tx".into(), "", "B/s", s.net_tx_bps);
        if let Some(temps) = s.temps.get() {
            for x in temps {
                t.add(
                    format!("temp:{}", x.label),
                    &x.label,
                    "°C",
                    x.celsius as f64,
                );
            }
        }
        if let Some(gpus) = s.gpu.get() {
            for g in gpus {
                if let Some(v) = g.util.get() {
                    t.add(format!("gpu_util:{}", g.id), &g.name, "%", *v as f64);
                }
                if let Some(v) = g.temp_c.get() {
                    t.add(format!("gpu_temp:{}", g.id), &g.name, "°C", *v as f64);
                }
                if let Some(v) = g.vram_used.get() {
                    t.add(format!("gpu_vram:{}", g.id), &g.name, "B", *v as f64);
                }
                if let Some(v) = g.clock_mhz.get() {
                    t.add(format!("gpu_clock:{}", g.id), &g.name, "MHz", *v as f64);
                }
                if let Some(v) = g.power_w.get() {
                    t.add(format!("gpu_power:{}", g.id), &g.name, "W", *v as f64);
                }
            }
        }
    }
    t.order
        .into_iter()
        .map(|(key, label, unit)| {
            let a = &t.acc[&key];
            Stat {
                min: a.min,
                max: a.max,
                avg: a.sum / a.n as f64,
                last: a.last,
                count: a.n,
                key,
                label,
                unit,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_skips_non_finite_values() {
        assert_eq!(summarize([1.0, 5.0, 3.0]), Some((1.0, 5.0, 3.0)));
        assert_eq!(summarize([f64::NAN, 2.0]), Some((2.0, 2.0, 2.0)));
        assert_eq!(summarize(std::iter::empty()), None);
    }
}
