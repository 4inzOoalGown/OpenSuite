use crate::alerts::{self, Engine, Event, Rule};
use crate::cpu::CpuInfo;
use crate::gpu::ProviderStatus;
use crate::procs::{sort_rows, ProcMonitor, ProcRow, ProcSort};
use crate::record::{RecordStatus, Recorder, DEFAULT_MAX_BYTES};
use crate::stats::{history_stats, Stat};
use crate::{to_csv_full, unix_ms, History, Monitor, MonitorOptions, Sample};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const HISTORY: usize = 3600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub cpu: CpuInfo,
    pub gpu_providers: Vec<ProviderStatus>,
    pub data_dir: Option<String>,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcSnapshot {
    pub enabled: bool,
    pub interval_ms: u64,
    pub unix_ms: u64,
    pub refresh_ms: f64,
    pub count: usize,
    pub rows: Vec<ProcRow>,
}

struct ProcState {
    enabled: bool,
    interval_ms: u64,
    unix_ms: u64,
    refresh_ms: f64,
    rows: Vec<ProcRow>,
}

struct RecState {
    rec: Option<Recorder>,
    last: Option<RecordStatus>,
}

struct Shared {
    history: Mutex<History>,
    alerts: Mutex<Engine>,
    record: Mutex<RecState>,
    procs: Mutex<ProcState>,
    info: Mutex<Option<Info>>,
}

struct Worker {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

impl Worker {
    fn halt(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.handle.join();
    }
}

fn wait(stop: &AtomicBool, ms: u64) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(
            Duration::from_millis(25).min(end.saturating_duration_since(Instant::now())),
        );
    }
    !stop.load(Ordering::Relaxed)
}

pub struct Service {
    shared: Arc<Shared>,
    data: Option<PathBuf>,
    sampler: Mutex<Option<Worker>>,
    procs: Mutex<Option<Worker>>,
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
        self.set_processes(false, None);
    }
}

pub fn days_to_civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

pub fn file_stamp(unix_ms: u64) -> String {
    let secs = (unix_ms / 1000) as i64;
    let (y, m, d) = days_to_civil(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| format!("argument {key}: {e}")),
    }
}

impl Service {
    pub fn new(data: Option<PathBuf>) -> Service {
        let rules = data
            .as_ref()
            .map(|d| alerts::load(&d.join("alerts.json")))
            .unwrap_or_else(alerts::default_rules);
        Service {
            shared: Arc::new(Shared {
                history: Mutex::new(History::new(HISTORY)),
                alerts: Mutex::new(Engine::new(rules)),
                record: Mutex::new(RecState {
                    rec: None,
                    last: None,
                }),
                procs: Mutex::new(ProcState {
                    enabled: false,
                    interval_ms: 2000,
                    unix_ms: 0,
                    refresh_ms: 0.0,
                    rows: vec![],
                }),
                info: Mutex::new(None),
            }),
            data,
            sampler: Mutex::new(None),
            procs: Mutex::new(None),
        }
    }

    pub fn data_dir(&self) -> Option<&Path> {
        self.data.as_deref()
    }

    pub fn start(&self, interval_ms: u64, gpu: bool) -> u64 {
        self.stop();
        let interval = interval_ms.clamp(250, 60_000);
        *self.shared.history.lock().unwrap() = History::new(HISTORY);
        let stop = Arc::new(AtomicBool::new(false));
        let (flag, shared, data) = (stop.clone(), self.shared.clone(), self.data.clone());
        let handle = std::thread::spawn(move || {
            let mut m = Monitor::with_options(MonitorOptions { gpu });
            *shared.info.lock().unwrap() = Some(Info {
                cpu: m.cpu_info(),
                gpu_providers: m.gpu_providers(),
                data_dir: data.map(|d| d.display().to_string()),
                version: env!("CARGO_PKG_VERSION").into(),
            });
            while wait(&flag, interval) {
                let s = m.sample();
                shared.alerts.lock().unwrap().evaluate(&s);
                {
                    let mut r = shared.record.lock().unwrap();
                    if let Some(rec) = r.rec.as_mut() {
                        if let Err(e) = rec.write(&s) {
                            let mut st = rec.status();
                            st.active = false;
                            st.error = Some(e.to_string());
                            r.last = Some(st);
                            r.rec = None;
                        }
                    }
                }
                shared.history.lock().unwrap().push(s);
            }
        });
        *self.sampler.lock().unwrap() = Some(Worker { stop, handle });
        interval
    }

    pub fn stop(&self) {
        if let Some(w) = self.sampler.lock().unwrap().take() {
            w.halt();
        }
    }

    pub fn running(&self) -> bool {
        self.sampler.lock().unwrap().is_some()
    }

    pub fn samples(&self, since: i64) -> Vec<Sample> {
        let h = self.shared.history.lock().unwrap();
        if since < 0 {
            h.samples.iter().cloned().collect()
        } else {
            h.since(since as u64)
        }
    }

    pub fn info(&self) -> Info {
        if let Some(i) = self.shared.info.lock().unwrap().clone() {
            return i;
        }
        let sys = sysinfo::System::new_with_specifics(
            sysinfo::RefreshKind::nothing().with_cpu(sysinfo::CpuRefreshKind::nothing()),
        );
        let i = Info {
            cpu: CpuInfo::read(&sys),
            gpu_providers: crate::gpu::Gpus::detect().status(),
            data_dir: self.data.as_ref().map(|d| d.display().to_string()),
            version: env!("CARGO_PKG_VERSION").into(),
        };
        *self.shared.info.lock().unwrap() = Some(i.clone());
        i
    }

    pub fn set_processes(&self, enabled: bool, interval_ms: Option<u64>) -> ProcSnapshot {
        let interval = {
            let mut p = self.shared.procs.lock().unwrap();
            if let Some(i) = interval_ms {
                p.interval_ms = i.clamp(500, 60_000);
            }
            p.enabled = enabled;
            if !enabled {
                p.rows.clear();
                p.unix_ms = 0;
            }
            p.interval_ms
        };
        let mut slot = self.procs.lock().unwrap();
        if let Some(w) = slot.take() {
            w.halt();
        }
        if enabled {
            let stop = Arc::new(AtomicBool::new(false));
            let (flag, shared) = (stop.clone(), self.shared.clone());
            let handle = std::thread::spawn(move || {
                let mut pm = ProcMonitor::new();
                let mut pause = interval.min(500);
                while wait(&flag, pause) {
                    pause = interval;
                    let t0 = Instant::now();
                    let mut rows = pm.refresh();
                    sort_rows(&mut rows, ProcSort::Cpu, true);
                    let mut p = shared.procs.lock().unwrap();
                    p.rows = rows;
                    p.unix_ms = unix_ms();
                    p.refresh_ms = t0.elapsed().as_secs_f64() * 1000.0;
                }
            });
            *slot = Some(Worker { stop, handle });
        }
        drop(slot);
        self.processes(ProcSort::Cpu, true, Some(0))
    }

    pub fn processes(&self, sort: ProcSort, desc: bool, limit: Option<usize>) -> ProcSnapshot {
        let p = self.shared.procs.lock().unwrap();
        let mut rows = p.rows.clone();
        let count = rows.len();
        drop(p);
        sort_rows(&mut rows, sort, desc);
        if let Some(n) = limit {
            rows.truncate(n);
        }
        let p = self.shared.procs.lock().unwrap();
        ProcSnapshot {
            enabled: p.enabled,
            interval_ms: p.interval_ms,
            unix_ms: p.unix_ms,
            refresh_ms: p.refresh_ms,
            count,
            rows,
        }
    }

    pub fn stats(&self, window_ms: Option<u64>) -> Vec<Stat> {
        let h = self.shared.history.lock().unwrap();
        let from = match (window_ms, h.samples.back()) {
            (Some(w), Some(last)) => last.at_ms.saturating_sub(w),
            _ => 0,
        };
        history_stats(h.samples.iter().filter(|s| s.at_ms >= from))
    }

    pub fn alert_rules(&self) -> Vec<Rule> {
        self.shared.alerts.lock().unwrap().rules().to_vec()
    }

    pub fn set_alert_rules(&self, rules: Vec<Rule>) -> Result<Vec<Rule>, String> {
        alerts::validate(&rules)?;
        if let Some(d) = &self.data {
            alerts::save(&d.join("alerts.json"), &rules).map_err(|e| e.to_string())?;
        }
        self.shared.alerts.lock().unwrap().set_rules(rules.clone());
        Ok(rules)
    }

    pub fn alert_events(&self, since: u64) -> Vec<Event> {
        self.shared.alerts.lock().unwrap().events_since(since)
    }

    pub fn clear_alerts(&self) {
        self.shared.alerts.lock().unwrap().clear();
    }

    pub fn record_start(
        &self,
        path: Option<PathBuf>,
        max_bytes: Option<u64>,
    ) -> Result<RecordStatus, String> {
        let path = match path {
            Some(p) => p,
            None => self
                .data
                .as_ref()
                .ok_or("no data folder is configured; choose a file")?
                .join("recordings")
                .join(format!("openmonitor-{}.csv", file_stamp(unix_ms()))),
        };
        let rec = Recorder::create(&path, max_bytes.unwrap_or(DEFAULT_MAX_BYTES))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let st = rec.status();
        let mut r = self.shared.record.lock().unwrap();
        r.rec = Some(rec);
        r.last = None;
        Ok(st)
    }

    pub fn record_stop(&self) -> RecordStatus {
        let mut r = self.shared.record.lock().unwrap();
        if let Some(rec) = r.rec.take() {
            let mut st = rec.status();
            st.active = false;
            r.last = Some(st);
        }
        drop(r);
        self.record_status()
    }

    pub fn record_status(&self) -> RecordStatus {
        let r = self.shared.record.lock().unwrap();
        match (&r.rec, &r.last) {
            (Some(rec), _) => rec.status(),
            (None, Some(last)) => last.clone(),
            (None, None) => RecordStatus {
                active: false,
                path: String::new(),
                file: String::new(),
                part: 0,
                rows: 0,
                bytes: 0,
                total_bytes: 0,
                max_bytes: DEFAULT_MAX_BYTES,
                error: None,
            },
        }
    }

    pub fn export_csv(&self) -> String {
        let h = self.shared.history.lock().unwrap();
        to_csv_full(&h.samples)
    }

    pub fn save_csv(&self, path: &Path) -> Result<String, String> {
        std::fs::write(path, self.export_csv()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path.display().to_string())
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> Result<Value, String> {
        Ok(match cmd {
            "start" => json!(self.start(
                arg(args, "interval_ms")?.unwrap_or(1000),
                arg(args, "gpu")?.unwrap_or(true)
            )),
            "stop" => {
                self.stop();
                Value::Null
            }
            "samples" => json!(self.samples(arg(args, "since")?.unwrap_or(-1))),
            "info" => json!(self.info()),
            "processes" => json!(self.processes(
                arg(args, "sort")?.unwrap_or_default(),
                arg(args, "desc")?.unwrap_or(true),
                arg(args, "limit")?
            )),
            "set_processes" => json!(self.set_processes(
                arg(args, "enabled")?.unwrap_or(false),
                arg(args, "interval_ms")?
            )),
            "stats" => json!(self.stats(arg(args, "window_ms")?)),
            "alerts_get" => json!(self.alert_rules()),
            "alerts_set" => json!(self.set_alert_rules(arg(args, "rules")?.unwrap_or_default())?),
            "alert_events" => json!(self.alert_events(arg(args, "since")?.unwrap_or(0))),
            "alerts_clear" => {
                self.clear_alerts();
                Value::Null
            }
            "record_start" => json!(self.record_start(
                arg::<String>(args, "path")?
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from),
                arg::<u64>(args, "max_mb")?.map(|m| m.clamp(1, 100_000) * 1024 * 1024)
            )?),
            "record_stop" => json!(self.record_stop()),
            "record_status" => json!(self.record_status()),
            "export_csv" => json!(self.export_csv()),
            "save_csv" => {
                let p: String = arg(args, "path")?.ok_or("argument path is missing")?;
                json!(self.save_csv(Path::new(&p))?)
            }
            other => return Err(format!("unknown command {other}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(days_to_civil(0), (1970, 1, 1));
        assert_eq!(days_to_civil(20_796), (2026, 12, 9));
        assert_eq!(file_stamp(1_796_826_645_000), "20261209-143045Z");
        assert_eq!(days_to_civil(-1), (1969, 12, 31));
    }
}
