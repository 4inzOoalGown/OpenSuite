use crate::Sample;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    Cpu,
    Memory,
    Swap,
    Temperature,
    CpuTemperature,
    DiskFree,
    GpuUtil,
    GpuTemperature,
}

impl Metric {
    pub fn below(self) -> bool {
        matches!(self, Metric::DiskFree)
    }

    fn label(self, de: bool) -> &'static str {
        match (self, de) {
            (Metric::Cpu, false) => "Processor load",
            (Metric::Cpu, true) => "Prozessorlast",
            (Metric::Memory, false) => "Memory load",
            (Metric::Memory, true) => "Speicherauslastung",
            (Metric::Swap, false) => "Swap load",
            (Metric::Swap, true) => "Auslagerung",
            (Metric::Temperature, false) => "Temperature",
            (Metric::Temperature, true) => "Temperatur",
            (Metric::CpuTemperature, false) => "Processor temperature",
            (Metric::CpuTemperature, true) => "Prozessortemperatur",
            (Metric::DiskFree, false) => "Free disk space",
            (Metric::DiskFree, true) => "Freier Speicherplatz",
            (Metric::GpuUtil, false) => "Graphics load",
            (Metric::GpuUtil, true) => "Grafiklast",
            (Metric::GpuTemperature, false) => "Graphics temperature",
            (Metric::GpuTemperature, true) => "Grafiktemperatur",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Metric::Temperature | Metric::CpuTemperature | Metric::GpuTemperature => "°C",
            _ => "%",
        }
    }

    pub fn values(self, s: &Sample) -> Vec<(String, f64)> {
        let pct = |a: u64, b: u64| {
            if b == 0 {
                None
            } else {
                Some(a as f64 * 100.0 / b as f64)
            }
        };
        match self {
            Metric::Cpu => vec![(String::new(), s.cpu as f64)],
            Metric::Memory => pct(s.mem_used, s.mem_total)
                .map(|v| (String::new(), v))
                .into_iter()
                .collect(),
            Metric::Swap => pct(s.swap_used, s.swap_total)
                .map(|v| (String::new(), v))
                .into_iter()
                .collect(),
            Metric::Temperature => s
                .temps
                .get()
                .map(|v| {
                    v.iter()
                        .map(|t| (t.label.clone(), t.celsius as f64))
                        .collect()
                })
                .unwrap_or_default(),
            Metric::CpuTemperature => s
                .cpu_temp
                .get()
                .map(|t| vec![(t.label.clone(), t.celsius as f64)])
                .unwrap_or_default(),
            Metric::DiskFree => s
                .disks
                .iter()
                .filter(|d| d.total > 0)
                .map(|d| (d.mount.clone(), d.available as f64 * 100.0 / d.total as f64))
                .collect(),
            Metric::GpuUtil => s
                .gpu
                .get()
                .map(|g| {
                    g.iter()
                        .filter_map(|x| x.util.get().map(|v| (x.name.clone(), *v as f64)))
                        .collect()
                })
                .unwrap_or_default(),
            Metric::GpuTemperature => s
                .gpu
                .get()
                .map(|g| {
                    g.iter()
                        .filter_map(|x| x.temp_c.get().map(|v| (x.name.clone(), *v as f64)))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: u32,
    pub metric: Metric,
    pub threshold: f64,
    pub seconds: u32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub seq: u64,
    pub unix_ms: u64,
    pub at_ms: u64,
    pub rule: u32,
    pub metric: Metric,
    pub subject: String,
    pub value: f64,
    pub threshold: f64,
    pub seconds: u32,
}

const NOTICE_LINES: usize = 4;

pub fn notice_text(lang: &str, events: &[Event]) -> (String, String) {
    let de = lang == "de";
    let line = |e: &Event| {
        let (m, u) = (e.metric, e.metric.unit());
        let subject = match e.subject.as_str() {
            "" => String::new(),
            s => format!(" ({s})"),
        };
        let cond = match (m.below(), de) {
            (true, true) => "unter",
            (true, false) => "below",
            (false, true) => "über",
            (false, false) => "above",
        };
        let n = |v: f64| (v * 10.0).round() / 10.0;
        let (v, t) = (n(e.value), n(e.threshold));
        format!("{}{subject}: {v} {u} ({cond} {t} {u})", m.label(de))
    };
    let mut body: Vec<String> = events.iter().take(NOTICE_LINES).map(line).collect();
    let more = events.len().saturating_sub(NOTICE_LINES);
    if more > 0 {
        body.push(if de {
            format!("und {more} weitere")
        } else {
            format!("and {more} more")
        });
    }
    let title = if de {
        "OpenMonitor: Warnung"
    } else {
        "OpenMonitor: Alert"
    };
    (title.into(), body.join("\n"))
}

pub fn default_rules() -> Vec<Rule> {
    let r = |id, metric, threshold, seconds| Rule {
        id,
        metric,
        threshold,
        seconds,
        enabled: true,
    };
    vec![
        r(1, Metric::Cpu, 90.0, 60),
        r(2, Metric::Memory, 90.0, 30),
        r(3, Metric::Temperature, 85.0, 10),
        r(4, Metric::DiskFree, 10.0, 0),
    ]
}

pub fn validate(rules: &[Rule]) -> Result<(), String> {
    let mut ids = HashSet::new();
    for r in rules {
        if !ids.insert(r.id) {
            return Err(format!("duplicate alert id {}", r.id));
        }
        if !r.threshold.is_finite() {
            return Err(format!("alert {}: threshold must be a number", r.id));
        }
        if r.seconds > 86_400 {
            return Err(format!("alert {}: duration must be at most 86400 s", r.id));
        }
    }
    Ok(())
}

pub fn load(path: &Path) -> Vec<Rule> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Rule>>(&s).ok())
        .filter(|r| validate(r).is_ok())
        .unwrap_or_else(default_rules)
}

pub fn save(path: &Path, rules: &[Rule]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(rules)?)?;
    std::fs::rename(tmp, path)
}

pub struct Engine {
    rules: Vec<Rule>,
    since: HashMap<(u32, String), u64>,
    fired: HashSet<(u32, String)>,
    events: VecDeque<Event>,
    cap: usize,
    seq: u64,
}

impl Engine {
    pub fn new(rules: Vec<Rule>) -> Engine {
        Engine {
            rules,
            since: HashMap::new(),
            fired: HashSet::new(),
            events: VecDeque::new(),
            cap: 500,
            seq: 0,
        }
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn set_rules(&mut self, rules: Vec<Rule>) {
        self.rules = rules;
        self.since.clear();
        self.fired.clear();
    }

    pub fn events_since(&self, seq: u64) -> Vec<Event> {
        self.events
            .iter()
            .filter(|e| e.seq > seq)
            .cloned()
            .collect()
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }

    pub fn evaluate(&mut self, s: &Sample) -> Vec<Event> {
        let mut out = Vec::new();
        let mut live = HashSet::new();
        for r in self.rules.iter().filter(|r| r.enabled) {
            for (subject, v) in r.metric.values(s) {
                let key = (r.id, subject.clone());
                let breach = if r.metric.below() {
                    v < r.threshold
                } else {
                    v > r.threshold
                };
                if !breach {
                    continue;
                }
                live.insert(key.clone());
                let start = *self.since.entry(key.clone()).or_insert(s.at_ms);
                if s.at_ms.saturating_sub(start) >= r.seconds as u64 * 1000
                    && self.fired.insert(key)
                {
                    self.seq += 1;
                    out.push(Event {
                        seq: self.seq,
                        unix_ms: s.unix_ms,
                        at_ms: s.at_ms,
                        rule: r.id,
                        metric: r.metric,
                        subject,
                        value: v,
                        threshold: r.threshold,
                        seconds: r.seconds,
                    });
                }
            }
        }
        self.since.retain(|k, _| live.contains(k));
        self.fired.retain(|k| live.contains(k));
        for e in &out {
            if self.events.len() == self.cap {
                self.events.pop_front();
            }
            self.events.push_back(e.clone());
        }
        out
    }
}
