use crate::facts::{self, Facts};
use crate::memory::{self, MemKind};
use crate::stats::{self, Latency, Stats};
use crate::storage::{self, IoInfo, Session, StorageConfig};
use crate::system::{self, Inventory, StorageInfo, TempSource};
use crate::tests::{Category, TestId};
use crate::{cpu, now_ms, Error, Stop};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    Quick,
    Standard,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub profile: Profile,
    pub tests: Vec<TestId>,
    pub repetitions: u32,
    pub warmup: bool,
    pub threads: usize,
    pub memory_mib: u64,
    pub storage: Option<StorageConfig>,
    pub temp_limit_c: f32,
    #[serde(default = "one")]
    pub work_divisor: u32,
}

fn one() -> u32 {
    1
}

pub const MAX_REPETITIONS: u32 = 20;

impl Config {
    pub fn quick() -> Config {
        Config {
            profile: Profile::Quick,
            tests: TestId::ALL.into_iter().filter(|t| t.in_quick()).collect(),
            repetitions: 3,
            warmup: true,
            threads: 0,
            memory_mib: 256,
            storage: None,
            temp_limit_c: 90.0,
            work_divisor: 1,
        }
    }

    pub fn standard() -> Config {
        Config {
            profile: Profile::Standard,
            tests: TestId::ALL.to_vec(),
            repetitions: 5,
            ..Config::quick()
        }
    }

    pub fn storage_defaults(p: Profile) -> (u64, f64) {
        match p {
            Profile::Quick => (256, 3.0),
            _ => (1024, 10.0),
        }
    }

    pub fn validate(&self) -> Result<Config, String> {
        let mut c = self.clone();
        let mut seen = std::collections::BTreeSet::new();
        c.tests.retain(|t| seen.insert(*t));
        c.tests.sort();
        if c.tests.is_empty() {
            return Err("choose at least one test".into());
        }
        if !(1..=MAX_REPETITIONS).contains(&c.repetitions) {
            return Err(format!(
                "repetitions must be between 1 and {MAX_REPETITIONS}"
            ));
        }
        if c.threads > 1024 {
            return Err("threads must be between 0 (all) and 1024".into());
        }
        c.work_divisor = c.work_divisor.max(1);
        let min_mem = if c.work_divisor > 1 { 1 } else { 16 };
        if !(min_mem..=4096).contains(&c.memory_mib) {
            return Err(format!(
                "memory buffer must be between {min_mem} and 4096 MiB"
            ));
        }
        if !(40.0..=110.0).contains(&c.temp_limit_c) {
            return Err("temperature limit must be between 40 and 110 °C".into());
        }
        let needs_storage = c.tests.iter().any(|t| t.category() == Category::Storage);
        match (&mut c.storage, needs_storage) {
            (None, true) => return Err("choose a folder for the storage tests".into()),
            (Some(s), true) => {
                if !(storage::MIN_FILE_MIB..=storage::MAX_FILE_MIB).contains(&s.file_mib) {
                    return Err(format!(
                        "test file size must be between {} and {} MiB",
                        storage::MIN_FILE_MIB,
                        storage::MAX_FILE_MIB
                    ));
                }
                if !(0.1..=60.0).contains(&s.random_seconds) {
                    return Err("random I/O duration must be between 0.1 and 60 s".into());
                }
                s.folder = storage::check_folder(&s.folder)?;
            }
            (_, false) => c.storage = None,
        }
        Ok(c)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Completed,
    Cancelled,
    ThermalStop,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestStatus {
    Completed,
    Cancelled,
    Stopped,
    Failed,
    NotRun,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub value: f64,
    pub seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mb_s: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestResult {
    pub id: TestId,
    pub category: Category,
    pub unit: String,
    pub higher_is_better: bool,
    pub threads: usize,
    pub work: String,
    #[serde(default)]
    pub spec: serde_json::Value,
    pub status: TestStatus,
    pub error: Option<String>,
    pub warmup: bool,
    pub samples: Vec<Sample>,
    pub stats: Option<Stats>,
    pub io: Option<IoInfo>,
    pub latency: Option<Latency>,
    pub checksum: Option<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thermal {
    pub available: bool,
    pub note: Option<String>,
    pub sensor: Option<String>,
    pub limit_c: f32,
    pub start_c: Option<f32>,
    pub max_c: Option<f32>,
    pub end_c: Option<f32>,
    pub tripped: bool,
    pub samples: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StorageRun {
    pub folder: String,
    pub file: String,
    pub file_mib: u64,
    pub random_seconds: f64,
    pub io: Option<IoInfo>,
    pub removed: bool,
    pub remove_error: Option<String>,
    pub target: Option<StorageInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunResult {
    pub id: String,
    #[serde(default)]
    pub label: Option<String>,
    pub started: u64,
    pub finished: u64,
    pub duration_ms: u64,
    pub outcome: Outcome,
    pub error: Option<String>,
    pub methodology_version: String,
    pub app_version: String,
    pub build: String,
    pub target: String,
    pub system: Inventory,
    pub config: Config,
    pub threads: usize,
    pub tests: Vec<TestResult>,
    pub thermal: Thermal,
    pub storage: Option<StorageRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facts: Option<Facts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Prepare,
    Warmup,
    Measure,
    Cleanup,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finished {
    pub id: TestId,
    pub status: TestStatus,
    pub mean: Option<f64>,
    pub cv_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub run: String,
    pub test: Option<TestId>,
    pub index: usize,
    pub count: usize,
    pub rep: u32,
    pub reps: u32,
    pub phase: Phase,
    pub fraction: f64,
    pub elapsed_ms: u64,
    pub temp_c: Option<f32>,
    pub finished: Vec<Finished>,
    pub done: bool,
}

pub fn new_id() -> String {
    let ms = now_ms();
    let secs = ms / 1000;
    let (y, mo, d) = crate::civil(secs / 86400);
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    format!(
        "{y:04}{mo:02}{d:02}-{:02}{:02}{:02}-{:04x}",
        (secs / 3600) % 24,
        (secs / 60) % 60,
        secs % 60,
        (n ^ std::process::id().wrapping_mul(2654435761)) & 0xffff
    )
}

pub fn resolve_threads(c: &Config) -> usize {
    if c.threads == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    } else {
        c.threads
    }
}

struct Ctx<'a, 'b> {
    stop: &'a Stop<'b>,
    started: Instant,
    run: String,
    count: usize,
    reps: u32,
    finished: Vec<Finished>,
    temp: &'a Mutex<Option<f32>>,
    tick: &'a mut dyn FnMut(&Progress),
    last: Instant,
}

impl Ctx<'_, '_> {
    fn emit(
        &mut self,
        test: Option<TestId>,
        index: usize,
        rep: u32,
        phase: Phase,
        sub: f64,
        force: bool,
    ) {
        if !force && self.last.elapsed() < Duration::from_millis(100) {
            return;
        }
        self.last = Instant::now();
        let per = 1.0 / self.count.max(1) as f64;
        let within = match phase {
            Phase::Measure => (rep as f64 + sub.clamp(0.0, 1.0)) / self.reps.max(1) as f64,
            Phase::Cleanup | Phase::Done => 1.0,
            _ => 0.0,
        };
        let p = Progress {
            run: self.run.clone(),
            test,
            index,
            count: self.count,
            rep,
            reps: self.reps,
            phase,
            fraction: ((index as f64 + within) * per).min(1.0),
            elapsed_ms: self.started.elapsed().as_millis() as u64,
            temp_c: self.temp.lock().ok().and_then(|g| *g),
            finished: self.finished.clone(),
            done: phase == Phase::Done,
        };
        (self.tick)(&p);
    }
}

fn blank(id: TestId, threads: usize, c: &Config) -> TestResult {
    TestResult {
        work: work_text(id, c),
        spec: work_spec(id, c),
        id,
        category: id.category(),
        unit: id.unit().into(),
        higher_is_better: id.higher_is_better(),
        threads,
        status: TestStatus::NotRun,
        error: None,
        warmup: false,
        samples: vec![],
        stats: None,
        io: None,
        latency: None,
        checksum: None,
        duration_ms: 0,
    }
}

fn status_of(e: &Error) -> TestStatus {
    match e {
        Error::Cancelled => TestStatus::Cancelled,
        Error::Thermal(_) => TestStatus::Stopped,
        Error::Failed(_) => TestStatus::Failed,
    }
}

pub fn work_text(id: TestId, c: &Config) -> String {
    if let Some((k, _)) = id.cpu() {
        return cpu::describe(k, &cpu::spec(k, c.work_divisor));
    }
    if let Some(k) = mem_kind(id) {
        return memory::describe(k, &memory::plan(k, c.memory_mib, c.work_divisor));
    }
    if let Some(k) = mem_mt_kind(id) {
        return memory::describe_mt(k, &memory::plan_mt(k, c.memory_mib, c.work_divisor));
    }
    let s = c.storage.as_ref();
    storage::describe(
        id,
        s.map(|s| s.file_mib).unwrap_or(0),
        s.map(|s| s.random_seconds).unwrap_or(0.0),
    )
}

pub fn work_spec(id: TestId, c: &Config) -> serde_json::Value {
    if let Some((k, _)) = id.cpu() {
        let s = cpu::spec(k, c.work_divisor);
        return serde_json::json!({ "size": s.size, "rounds": s.rounds });
    }
    if let Some(k) = mem_kind(id) {
        let p = memory::plan(k, c.memory_mib, c.work_divisor);
        return serde_json::json!({ "mib": p.bytes as u64 / memory::MIB, "passes": p.passes, "steps": p.steps, "lines": p.bytes / memory::LINE });
    }
    if let Some(k) = mem_mt_kind(id) {
        let p = memory::plan_mt(k, c.memory_mib, c.work_divisor);
        return serde_json::json!({ "mib": p.bytes as u64 / memory::MIB, "passes": p.passes });
    }
    let s = c.storage.as_ref();
    serde_json::json!({ "file_mib": s.map(|s| s.file_mib).unwrap_or(0), "seconds": s.map(|s| s.random_seconds).unwrap_or(0.0) })
}

fn mem_kind(id: TestId) -> Option<MemKind> {
    Some(match id {
        TestId::MemRead => MemKind::Read,
        TestId::MemWrite => MemKind::Write,
        TestId::MemCopy => MemKind::Copy,
        TestId::MemLatency => MemKind::Latency,
        _ => return None,
    })
}

fn mem_mt_kind(id: TestId) -> Option<MemKind> {
    Some(match id {
        TestId::MemReadMt => MemKind::Read,
        TestId::MemWriteMt => MemKind::Write,
        TestId::MemCopyMt => MemKind::Copy,
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
fn run_test(
    id: TestId,
    index: usize,
    c: &Config,
    threads: usize,
    data: Option<&Path>,
    session: &mut Option<std::result::Result<Session, String>>,
    store: &mut Option<StorageRun>,
    ctx: &mut Ctx,
    r: &mut TestResult,
) -> crate::Result<()> {
    let reps = c.repetitions;
    let mut values = vec![];
    if let Some((k, _)) = id.cpu() {
        ctx.emit(Some(id), index, 0, Phase::Prepare, 0.0, true);
        let input = cpu::prepare(k, c.work_divisor);
        let units = cpu::units(k, &input.spec) * threads as f64;
        let mut sum = None;
        if c.warmup {
            ctx.emit(Some(id), index, 0, Phase::Warmup, 0.0, true);
            sum = Some(cpu::measure(&input, threads, ctx.stop)?.checksum);
            r.warmup = true;
        }
        for rep in 0..reps {
            ctx.emit(Some(id), index, rep, Phase::Measure, 0.0, true);
            let m = cpu::measure(&input, threads, ctx.stop)?;
            if *sum.get_or_insert(m.checksum) != m.checksum {
                return Err(Error::Failed(
                    "the workload result changed between repetitions".into(),
                ));
            }
            r.samples.push(Sample {
                value: units / m.seconds,
                seconds: m.seconds,
                mb_s: None,
            });
            values.push(units / m.seconds);
        }
        r.checksum = sum.map(|s| format!("{s:016x}"));
    } else if let Some(k) = mem_kind(id) {
        ctx.emit(Some(id), index, 0, Phase::Prepare, 0.0, true);
        let mut buf = memory::prepare(k, c.memory_mib, c.work_divisor);
        let work = buf.work();
        if c.warmup {
            ctx.emit(Some(id), index, 0, Phase::Warmup, 0.0, true);
            buf.measure(ctx.stop)?;
            r.warmup = true;
        }
        for rep in 0..reps {
            ctx.emit(Some(id), index, rep, Phase::Measure, 0.0, true);
            let s = buf.measure(ctx.stop)?;
            let v = if k == MemKind::Latency {
                s * 1e9 / work
            } else {
                work / s / 1e6
            };
            r.samples.push(Sample {
                value: v,
                seconds: s,
                mb_s: None,
            });
            values.push(v);
        }
    } else if let Some(k) = mem_mt_kind(id) {
        ctx.emit(Some(id), index, 0, Phase::Prepare, 0.0, true);
        let mut buf = memory::prepare_mt(k, c.memory_mib, c.work_divisor, threads);
        if c.warmup {
            ctx.emit(Some(id), index, 0, Phase::Warmup, 0.0, true);
            buf.measure(ctx.stop)?;
            r.warmup = true;
        }
        for rep in 0..reps {
            ctx.emit(Some(id), index, rep, Phase::Measure, 0.0, true);
            let s = buf.measure(ctx.stop)?;
            let v = buf.work() / s / 1e6;
            r.samples.push(Sample {
                value: v,
                seconds: s,
                mb_s: None,
            });
        }
    } else {
        let sc = c
            .storage
            .as_ref()
            .ok_or_else(|| Error::Failed("no storage folder".into()))?;
        if session.is_none() {
            ctx.emit(Some(id), index, 0, Phase::Prepare, 0.0, true);
            let s = Session::open_in(sc, &sc.folder, data);
            *store = Some(StorageRun {
                folder: sc.folder.display().to_string(),
                file: s
                    .as_ref()
                    .map(|s| s.tmp.path().display().to_string())
                    .unwrap_or_default(),
                file_mib: sc.file_mib,
                random_seconds: sc.random_seconds,
                io: s.as_ref().ok().map(|s| s.tmp.io.clone()),
                removed: false,
                remove_error: None,
                target: Some(system::storage_info(&sc.folder)),
            });
            let mut s = s;
            let stop = ctx.stop;
            let mut f = |x: f64| ctx.emit(Some(id), index, 0, Phase::Prepare, x, false);
            let filled = match s.as_mut() {
                Ok(sess) => sess.fill(stop, &mut f),
                Err(_) => Ok(()),
            };
            *session = Some(s);
            filled?;
        }
        let sess = match session.as_mut().unwrap() {
            Ok(s) => s,
            Err(e) => return Err(Error::Failed(e.clone())),
        };
        r.io = Some(sess.tmp.io.clone());
        let mut lat = vec![];
        for rep in 0..reps {
            ctx.emit(Some(id), index, rep, Phase::Measure, 0.0, true);
            let stop = ctx.stop;
            let mut f = |x: f64| ctx.emit(Some(id), index, rep, Phase::Measure, x, false);
            let o = sess.measure(id, rep as u64, sc.random_seconds, stop, &mut f)?;
            let random = id.unit() == "IOPS";
            let mbs = o.bytes as f64 / o.seconds / 1e6;
            let v = if random {
                o.ops as f64 / o.seconds
            } else {
                mbs
            };
            r.samples.push(Sample {
                value: v,
                seconds: o.seconds,
                mb_s: random.then_some(mbs),
            });
            values.push(v);
            lat.extend(o.latencies_ns);
        }
        r.latency = stats::latency(&mut lat);
    }
    Ok(())
}

pub fn run(
    config: &Config,
    temp: &TempSource,
    cancel: &AtomicBool,
    tick: &mut dyn FnMut(&Progress),
) -> std::result::Result<RunResult, String> {
    run_in(config, temp, cancel, tick, None)
}

pub fn run_in(
    config: &Config,
    temp: &TempSource,
    cancel: &AtomicBool,
    tick: &mut dyn FnMut(&Progress),
    data: Option<&Path>,
) -> std::result::Result<RunResult, String> {
    let c = config.validate()?;
    let facts = facts::record();
    let id = new_id();
    let started = now_ms();
    let clock = Instant::now();
    let threads = resolve_threads(&c);
    let system = system::inventory(c.storage.as_ref().map(|s| s.folder.as_path()), temp);
    let first = temp();
    let mut thermal = Thermal {
        available: first.celsius.is_some(),
        note: first.note.clone(),
        sensor: first.sensor.clone(),
        limit_c: c.temp_limit_c,
        start_c: first.celsius,
        max_c: first.celsius,
        end_c: None,
        tripped: false,
        samples: first
            .celsius
            .map(|t| vec![[0.0, t as f64]])
            .unwrap_or_default(),
    };
    let stop = Stop::new(cancel);
    let current = Mutex::new(first.celsius);
    let samples = Mutex::new(thermal.samples.clone());
    let done = AtomicBool::new(false);
    let mut tests: Vec<TestResult> = c
        .tests
        .iter()
        .map(|t| blank(*t, t.threads(threads), &c))
        .collect();
    let mut store: Option<StorageRun> = None;
    let mut error = None;
    if let Some(t) = first.celsius.filter(|t| *t > c.temp_limit_c) {
        stop.trip(t);
    }
    std::thread::scope(|sc| {
        if thermal.available {
            sc.spawn(|| {
                let t0 = Instant::now();
                while !done.load(Ordering::SeqCst) {
                    for _ in 0..10 {
                        if done.load(Ordering::SeqCst) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    if let Some(t) = temp().celsius {
                        if let Ok(mut g) = current.lock() {
                            *g = Some(t);
                        }
                        if let Ok(mut s) = samples.lock() {
                            if s.len() < 20_000 {
                                s.push([t0.elapsed().as_secs_f64(), t as f64]);
                            }
                        }
                        if t > c.temp_limit_c {
                            stop.trip(t);
                        }
                    }
                }
            });
        }
        let mut ctx = Ctx {
            stop: &stop,
            started: clock,
            run: id.clone(),
            count: tests.len(),
            reps: c.repetitions,
            finished: vec![],
            temp: &current,
            tick,
            last: Instant::now(),
        };
        let mut session: Option<std::result::Result<Session, String>> = None;
        let mut halted = false;
        for (i, r) in tests.iter_mut().enumerate() {
            let tid = r.id;
            if halted {
                break;
            }
            let t0 = Instant::now();
            let res = match stop.check() {
                Err(e) => Err(e),
                Ok(()) => run_test(
                    tid,
                    i,
                    &c,
                    r.threads,
                    data,
                    &mut session,
                    &mut store,
                    &mut ctx,
                    r,
                ),
            };
            r.duration_ms = t0.elapsed().as_millis() as u64;
            match res {
                Ok(()) => r.status = TestStatus::Completed,
                Err(e) => {
                    r.status = status_of(&e);
                    r.error = Some(e.to_string());
                    if !matches!(e, Error::Failed(_)) {
                        halted = true;
                        error = Some(e.to_string());
                    }
                }
            }
            let vals: Vec<f64> = r.samples.iter().map(|s| s.value).collect();
            r.stats = stats::summarize(&vals);
            ctx.finished.push(Finished {
                id: tid,
                status: r.status,
                mean: r.stats.as_ref().map(|s| s.mean),
                cv_percent: r.stats.as_ref().map(|s| s.cv_percent),
            });
            ctx.emit(Some(tid), i, c.repetitions, Phase::Cleanup, 1.0, true);
        }
        if let Some(Ok(mut s)) = session.take() {
            let rm = s.tmp.remove();
            if let Some(st) = store.as_mut() {
                st.removed = rm.is_ok();
                st.remove_error = rm.err();
            }
        }
        done.store(true, Ordering::SeqCst);
        let n = tests.len();
        ctx.emit(None, n, 0, Phase::Done, 1.0, true);
    });
    thermal.samples = samples.into_inner().unwrap_or_default();
    thermal.end_c = if thermal.available {
        temp().celsius
    } else {
        None
    };
    thermal.max_c = thermal
        .samples
        .iter()
        .map(|s| s[1] as f32)
        .chain(thermal.end_c)
        .fold(None, |m: Option<f32>, x| Some(m.map_or(x, |m| m.max(x))));
    thermal.tripped = stop.thermal.load(Ordering::SeqCst);
    let outcome = if thermal.tripped {
        Outcome::ThermalStop
    } else if cancel.load(Ordering::SeqCst)
        && tests.iter().any(|t| t.status != TestStatus::Completed)
    {
        Outcome::Cancelled
    } else if tests.iter().any(|t| t.status == TestStatus::Failed) {
        Outcome::Failed
    } else {
        Outcome::Completed
    };
    if outcome == Outcome::Failed && error.is_none() {
        error = tests
            .iter()
            .find_map(|t| t.error.as_ref().map(|e| format!("{}: {e}", t.id.id())));
    }
    if let Some(st) = &store {
        if let Some(e) = &st.remove_error {
            error = Some(e.clone());
        }
    }
    let finished = now_ms();
    Ok(RunResult {
        id,
        label: None,
        started,
        finished,
        duration_ms: clock.elapsed().as_millis() as u64,
        outcome,
        error,
        methodology_version: crate::METHODOLOGY_VERSION.into(),
        app_version: crate::VERSION.into(),
        build: crate::build_profile().into(),
        target: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        system,
        config: c,
        threads,
        tests,
        thermal,
        storage: store,
        facts: Some(facts),
        history_error: None,
    })
}
