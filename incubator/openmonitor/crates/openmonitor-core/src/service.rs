use crate::alerts::{self, Engine, Event, Rule};
use crate::cpu::CpuInfo;
use crate::gpu::ProviderStatus;
use crate::procctl::{self, EndResult, EndState, ProcDetails};
use crate::procs::{sort_rows, ProcMonitor, ProcRow, ProcSort};
use crate::record::{RecordStatus, Recorder, DEFAULT_MAX_BYTES};
use crate::stats::{history_stats, Stat};
use crate::throttle::{
    processes_active, sample_interval, Hidden, ThrottleStatus, Visibility, Wake,
};
use crate::{to_csv_full, unix_ms, Avail, History, Monitor, MonitorOptions, Sample};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const HISTORY: usize = 3600;
pub const HISTORY_MIN: usize = 60;
pub const HISTORY_MAX: usize = 36_000;

pub type Notifier = Arc<dyn Fn(&str, &str) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotifyStatus {
    pub enabled: bool,
    pub lang: String,
}

struct Notify {
    status: NotifyStatus,
    notifier: Option<Notifier>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryInfo {
    pub cap: usize,
    pub len: usize,
    pub approx_bytes: usize,
    pub bytes_per_sample: usize,
}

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
    #[serde(default)]
    pub unchanged: bool,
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
    notify: Mutex<Notify>,
    asked: Mutex<Option<(u32, String)>>,
    history_cap: AtomicUsize,
    base_ms: AtomicU64,
    recording: AtomicBool,
    vis: Visibility,
    wake: Wake,
}

impl Shared {
    fn sample_ms(&self) -> u64 {
        sample_interval(
            self.base_ms.load(Ordering::SeqCst),
            self.vis.background(),
            self.recording.load(Ordering::SeqCst),
        )
    }

    fn notify(&self, fired: &[Event]) {
        if fired.is_empty() {
            return;
        }
        let n = self.notify.lock().unwrap();
        let Some(show) = n.notifier.clone().filter(|_| n.status.enabled) else {
            return;
        };
        let (title, body) = alerts::notice_text(&n.status.lang, fired);
        drop(n);
        let _ = std::thread::Builder::new().spawn(move || show(&title, &body));
    }
}

struct Worker {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

impl Worker {
    fn halt(self, wake: &Wake) {
        self.stop.store(true, Ordering::SeqCst);
        wake.notify();
        let _ = self.handle.join();
    }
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
                notify: Mutex::new(Notify {
                    status: NotifyStatus {
                        enabled: true,
                        lang: "en".into(),
                    },
                    notifier: None,
                }),
                asked: Mutex::new(None),
                history_cap: AtomicUsize::new(HISTORY),
                base_ms: AtomicU64::new(1000),
                recording: AtomicBool::new(false),
                vis: Visibility::default(),
                wake: Wake::default(),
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
        self.shared.base_ms.store(interval, Ordering::SeqCst);
        *self.shared.history.lock().unwrap() =
            History::new(self.shared.history_cap.load(Ordering::SeqCst));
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
            let mut last = Instant::now();
            while shared
                .wake
                .wait_until(&flag, || last + Duration::from_millis(shared.sample_ms()))
            {
                last = Instant::now();
                let s = m.sample();
                let fired = shared.alerts.lock().unwrap().evaluate(&s);
                shared.notify(&fired);
                {
                    let mut r = shared.record.lock().unwrap();
                    if let Some(rec) = r.rec.as_mut() {
                        if let Err(e) = rec.write(&s) {
                            let mut st = rec.status();
                            st.active = false;
                            st.error = Some(e.to_string());
                            r.last = Some(st);
                            r.rec = None;
                            shared.recording.store(false, Ordering::SeqCst);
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
            w.halt(&self.shared.wake);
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
            w.halt(&self.shared.wake);
        }
        if enabled {
            let stop = Arc::new(AtomicBool::new(false));
            let (flag, shared) = (stop.clone(), self.shared.clone());
            let handle = std::thread::spawn(move || {
                let mut pm = ProcMonitor::new();
                let first = Instant::now() + Duration::from_millis(interval.min(500));
                let mut last: Option<Instant> = None;
                while shared.wake.wait_until(&flag, || {
                    if !processes_active(true, shared.vis.background()) {
                        Instant::now() + Duration::from_secs(3600)
                    } else {
                        last.map_or(first, |l| l + Duration::from_millis(interval))
                    }
                }) {
                    let t0 = Instant::now();
                    last = Some(t0);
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
        self.processes_since(sort, desc, limit, None)
    }

    pub fn processes_since(
        &self,
        sort: ProcSort,
        desc: bool,
        limit: Option<usize>,
        since: Option<u64>,
    ) -> ProcSnapshot {
        let p = self.shared.procs.lock().unwrap();
        if since.is_some_and(|s| s != 0 && s == p.unix_ms) {
            return ProcSnapshot {
                enabled: p.enabled,
                interval_ms: p.interval_ms,
                unix_ms: p.unix_ms,
                refresh_ms: p.refresh_ms,
                count: p.rows.len(),
                rows: Vec::new(),
                unchanged: true,
            };
        }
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
            unchanged: false,
        }
    }

    pub fn process_details(
        &self,
        pid: u32,
        key: Option<&str>,
    ) -> Result<Option<ProcDetails>, String> {
        let Some(mut d) = procctl::details(pid, key)? else {
            return Ok(None);
        };
        let start = d.start_ms.get().map_or(0, |ms| ms / 1000);
        let p = self.shared.procs.lock().unwrap();
        if let Some(r) = p
            .rows
            .iter()
            .find(|r| r.pid == pid && r.start.abs_diff(start) <= 2)
        {
            d.cpu = Avail::ok(r.cpu);
        }
        Ok(Some(d))
    }

    pub fn end_process(&self, pid: u32, key: &str, force: bool) -> EndResult {
        let mut asked = self.shared.asked.lock().unwrap();
        let target = Some((pid, key.to_string()));
        if force && procctl::POLITE && *asked != target {
            return EndResult::ask_first();
        }
        let r = procctl::end(pid, key, force);
        *asked = target.filter(|_| r.state == EndState::Running);
        r
    }

    pub fn set_hidden(&self, who: Hidden, hidden: bool) -> ThrottleStatus {
        self.shared.vis.set(who, hidden);
        self.shared.wake.notify();
        self.throttle()
    }

    pub fn throttle(&self) -> ThrottleStatus {
        let background = self.shared.vis.background();
        let enabled = self.shared.procs.lock().unwrap().enabled;
        ThrottleStatus {
            background,
            hidden: self.shared.vis.hidden(),
            base_ms: self.shared.base_ms.load(Ordering::SeqCst),
            sample_ms: self.shared.sample_ms(),
            recording: self.shared.recording.load(Ordering::SeqCst),
            processes_enabled: enabled,
            processes_active: processes_active(enabled, background),
        }
    }

    pub fn set_history(&self, samples: usize) -> HistoryInfo {
        let cap = samples.clamp(HISTORY_MIN, HISTORY_MAX);
        self.shared.history_cap.store(cap, Ordering::SeqCst);
        self.shared.history.lock().unwrap().set_cap(cap);
        self.history_info()
    }

    pub fn history_info(&self) -> HistoryInfo {
        let h = self.shared.history.lock().unwrap();
        let approx_bytes = h.approx_bytes();
        HistoryInfo {
            cap: h.cap,
            len: h.samples.len(),
            approx_bytes,
            bytes_per_sample: if h.samples.is_empty() {
                0
            } else {
                approx_bytes / h.samples.len()
            },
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

    pub fn set_notifier(&self, notifier: Notifier) {
        self.shared.notify.lock().unwrap().notifier = Some(notifier);
    }

    pub fn set_notify(&self, enabled: bool, lang: Option<String>) -> NotifyStatus {
        let mut n = self.shared.notify.lock().unwrap();
        n.status.enabled = enabled;
        if let Some(l) = lang {
            n.status.lang = l;
        }
        n.status.clone()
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
        drop(r);
        self.shared.recording.store(true, Ordering::SeqCst);
        self.shared.wake.notify();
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
        self.shared.recording.store(false, Ordering::SeqCst);
        self.shared.wake.notify();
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
            "processes" => json!(self.processes_since(
                arg(args, "sort")?.unwrap_or_default(),
                arg(args, "desc")?.unwrap_or(true),
                arg(args, "limit")?,
                arg(args, "since")?
            )),
            "set_processes" => json!(self.set_processes(
                arg(args, "enabled")?.unwrap_or(false),
                arg(args, "interval_ms")?
            )),
            "process_details" => json!(self.process_details(
                arg(args, "pid")?.ok_or("argument pid is missing")?,
                arg::<String>(args, "key")?.as_deref()
            )?),
            "end_process" => json!(self.end_process(
                arg(args, "pid")?.ok_or("argument pid is missing")?,
                &arg::<String>(args, "key")?.ok_or("argument key is missing")?,
                arg(args, "force")?.unwrap_or(false)
            )),
            "stats" => json!(self.stats(arg(args, "window_ms")?)),
            "set_hidden" => json!(self.set_hidden(
                arg(args, "source")?.unwrap_or(Hidden::Page),
                arg(args, "hidden")?.unwrap_or(false)
            )),
            "throttle" => json!(self.throttle()),
            "set_history" => json!(self.set_history(arg(args, "samples")?.unwrap_or(HISTORY))),
            "history_info" => json!(self.history_info()),
            "alerts_get" => json!(self.alert_rules()),
            "alerts_set" => json!(self.set_alert_rules(arg(args, "rules")?.unwrap_or_default())?),
            "alert_events" => json!(self.alert_events(arg(args, "since")?.unwrap_or(0))),
            "alerts_clear" => {
                self.clear_alerts();
                Value::Null
            }
            "set_notify" => {
                json!(self.set_notify(arg(args, "enabled")?.unwrap_or(true), arg(args, "lang")?))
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

    fn wait_for(ms: u64, f: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        f()
    }

    #[test]
    fn hidden_window_samples_slower_and_stops_the_process_list() {
        let dir = tempfile::tempdir().unwrap();
        let svc = Service::new(Some(dir.path().to_path_buf()));
        svc.start(250, false);
        assert!(wait_for(5000, || svc.samples(-1).len() >= 2));
        let t = svc.set_hidden(Hidden::Page, true);
        assert!(t.background);
        assert_eq!(t.sample_ms, crate::throttle::BACKGROUND_MS);
        std::thread::sleep(Duration::from_millis(300));
        let n = svc.samples(-1).len();
        std::thread::sleep(Duration::from_millis(1500));
        assert!(svc.samples(-1).len() <= n + 1, "sampling did not slow down");

        svc.set_processes(true, Some(500));
        std::thread::sleep(Duration::from_millis(1200));
        let p = svc.processes(ProcSort::Cpu, true, Some(1));
        assert_eq!(p.unix_ms, 0, "process list refreshed while hidden");
        assert!(!svc.throttle().processes_active);

        svc.record_start(None, None).unwrap();
        assert_eq!(svc.throttle().sample_ms, 250);
        let n = svc.samples(-1).len();
        assert!(wait_for(3000, || svc.samples(-1).len() >= n + 3));
        svc.record_stop();
        assert_eq!(svc.throttle().sample_ms, crate::throttle::BACKGROUND_MS);

        let t = svc.set_hidden(Hidden::Page, false);
        assert!(!t.background && t.processes_active);
        assert_eq!(t.sample_ms, 250);
        let n = svc.samples(-1).len();
        assert!(wait_for(2000, || svc.samples(-1).len() >= n + 2));
        assert!(wait_for(3000, || svc
            .processes(ProcSort::Cpu, true, Some(1))
            .unix_ms
            > 0));
        svc.stop();
        svc.set_processes(false, None);
    }

    #[test]
    fn unchanged_process_list_is_not_sent_again() {
        let svc = Service::new(None);
        svc.set_processes(true, Some(500));
        assert!(wait_for(5000, || svc
            .processes(ProcSort::Cpu, true, None)
            .unix_ms
            > 0));
        let full = svc
            .dispatch("processes", &json!({"sort": "cpu", "desc": true}))
            .unwrap();
        let at = full["unix_ms"].as_u64().unwrap();
        let rows = full["rows"].as_array().unwrap().len();
        assert!(rows > 0 && full["unchanged"] == false);
        let same = svc
            .dispatch(
                "processes",
                &json!({"sort": "cpu", "desc": true, "since": at}),
            )
            .unwrap();
        if same["unix_ms"].as_u64() == Some(at) {
            assert_eq!(same["unchanged"], true);
            assert!(same["rows"].as_array().unwrap().is_empty());
            assert_eq!(same["count"].as_u64(), Some(rows as u64));
            let bytes = serde_json::to_string(&same).unwrap().len();
            assert!(bytes < 160, "unchanged reply is {bytes} bytes");
        }
        for since in [json!(0), json!(1), Value::Null] {
            let r = svc.dispatch("processes", &json!({"since": since})).unwrap();
            assert_eq!(r["unchanged"], false);
            assert!(!r["rows"].as_array().unwrap().is_empty());
        }
        assert!(wait_for(3000, || svc
            .processes_since(ProcSort::Cpu, true, None, Some(at))
            .unix_ms
            != at));
        let next = svc.processes_since(ProcSort::Cpu, true, None, Some(at));
        assert!(!next.unchanged && !next.rows.is_empty());
        svc.set_processes(false, None);
    }

    #[test]
    fn history_size_is_clamped_and_trims_old_samples() {
        let svc = Service::new(None);
        assert_eq!(svc.history_info().cap, HISTORY);
        assert_eq!(svc.set_history(1).cap, HISTORY_MIN);
        assert_eq!(svc.set_history(usize::MAX).cap, HISTORY_MAX);
        assert_eq!(
            svc.dispatch("set_history", &json!({"samples": 600}))
                .unwrap()["cap"],
            600
        );
        svc.start(250, false);
        assert!(wait_for(5000, || svc.samples(-1).len() >= 2));
        let i = svc.history_info();
        assert_eq!(i.cap, 600);
        assert!(i.len >= 2 && i.bytes_per_sample > std::mem::size_of::<Sample>());
        svc.stop();
    }
}
