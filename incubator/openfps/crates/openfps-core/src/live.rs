use crate::capture::Capture;
use crate::sources::{self, FrameSource, Spec};
use crate::stats;
use crate::store::Store;
use crate::telemetry::{Reading, Sample, Sampler, SystemInfo};
use crate::{now_ms, Error, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const RECENT_MS: f64 = 10_000.0;
pub const MAX_RECORD_FRAMES: usize = 20_000_000;

struct Running {
    source: Box<dyn FrameSource>,
    kind: String,
    detail: String,
    started_ms: i64,
}

struct Recording {
    name: String,
    created: Instant,
    delay: Duration,
    duration: Option<Duration>,
    started_ms: i64,
    started: Option<Instant>,
    frames: Vec<f32>,
    samples: Vec<Sample>,
    unavailable: BTreeMap<String, String>,
    telemetry_source: Vec<String>,
    system: Option<SystemInfo>,
    last_sample: Option<Instant>,
    app: Option<String>,
    kind: String,
    detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Saved {
    pub id: i64,
    pub name: String,
    pub frames: usize,
    pub reason: String,
}

#[derive(Default)]
struct State {
    capture: Option<Running>,
    error: Option<Error>,
    recent: VecDeque<f32>,
    recent_sum: f64,
    total_frames: u64,
    rec: Option<Recording>,
    last_saved: Option<Saved>,
    worker: bool,
    saving: Option<String>,
    last_reading: Option<(Instant, Reading)>,
}

#[derive(Clone)]
pub struct Engine {
    state: Arc<Mutex<State>>,
    sampler: Arc<Mutex<Box<dyn Sampler>>>,
    data: PathBuf,
    synthetic_allowed: bool,
    tick: Duration,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Engine {
    pub fn new(
        data: PathBuf,
        sampler: Box<dyn Sampler>,
        synthetic_allowed: bool,
        tick: Duration,
    ) -> Engine {
        Engine {
            state: Arc::new(Mutex::new(State::default())),
            sampler: Arc::new(Mutex::new(sampler)),
            data,
            synthetic_allowed,
            tick,
        }
    }

    pub fn synthetic_allowed(&self) -> bool {
        self.synthetic_allowed
    }

    pub fn reading(&self, max_age: Duration) -> Reading {
        {
            let st = lock(&self.state);
            if let Some((at, r)) = &st.last_reading {
                if at.elapsed() < max_age {
                    return r.clone();
                }
            }
        }
        let r = lock(&self.sampler).sample();
        lock(&self.state).last_reading = Some((Instant::now(), r.clone()));
        r
    }

    pub fn system(&self) -> SystemInfo {
        lock(&self.sampler).system()
    }

    pub fn start(&self, spec: &Spec) -> Result<()> {
        if lock(&self.state).capture.is_some() {
            return Err(Error::new("busy", "a capture is already running"));
        }
        let src = sources::open(spec, self.synthetic_allowed)?;
        self.start_source(src, spec.kind(), &spec.detail());
        Ok(())
    }

    pub fn start_source(&self, source: Box<dyn FrameSource>, kind: &str, detail: &str) {
        let mut st = lock(&self.state);
        if let Some(mut old) = st.capture.take() {
            old.source.stop();
        }
        st.capture = Some(Running {
            source,
            kind: kind.into(),
            detail: detail.into(),
            started_ms: now_ms(),
        });
        st.error = None;
        st.recent.clear();
        st.recent_sum = 0.0;
        st.total_frames = 0;
        self.ensure_worker(&mut st);
    }

    fn ensure_worker(&self, st: &mut State) {
        if st.worker {
            return;
        }
        st.worker = true;
        let me = self.clone();
        std::thread::spawn(move || me.run());
    }

    pub fn stop(&self) -> Option<Saved> {
        let saved = self.finish("stopped");
        let mut st = lock(&self.state);
        if let Some(mut c) = st.capture.take() {
            c.source.stop();
        }
        saved
    }

    pub fn record_start(
        &self,
        name: &str,
        duration_s: Option<f64>,
        delay_s: Option<f64>,
    ) -> Result<()> {
        let system = self.system();
        let mut st = lock(&self.state);
        let Some((kind, detail)) = st
            .capture
            .as_ref()
            .map(|c| (c.kind.clone(), c.detail.clone()))
        else {
            return Err(Error::new("no_capture", "start a frame source first"));
        };
        if st.rec.is_some() {
            return Err(Error::new("busy", "a recording is already running"));
        }
        let duration = match duration_s {
            Some(d) if !(1.0..=86_400.0).contains(&d) => {
                return Err(Error::invalid(
                    "duration",
                    "the duration must be between 1 s and 24 h",
                ))
            }
            Some(d) => Some(Duration::from_secs_f64(d)),
            None => None,
        };
        let delay = match delay_s {
            Some(d) if !(0.0..=600.0).contains(&d) => {
                return Err(Error::invalid(
                    "delay",
                    "the delay must be between 0 and 600 s",
                ))
            }
            Some(d) => Duration::from_secs_f64(d),
            None => Duration::ZERO,
        };
        st.rec = Some(Recording {
            name: name.trim().to_string(),
            created: Instant::now(),
            delay,
            duration,
            started_ms: if delay.is_zero() { now_ms() } else { 0 },
            started: delay.is_zero().then(Instant::now),
            frames: Vec::new(),
            samples: Vec::new(),
            unavailable: BTreeMap::new(),
            telemetry_source: Vec::new(),
            system: Some(system),
            last_sample: None,
            app: None,
            kind,
            detail,
        });
        st.last_saved = None;
        self.ensure_worker(&mut st);
        Ok(())
    }

    pub fn record_cancel(&self) -> bool {
        lock(&self.state).rec.take().is_some()
    }

    pub fn record_stop(&self) -> Result<Option<Saved>> {
        if lock(&self.state).rec.is_none() {
            return Err(Error::new("not_recording", "no recording is running"));
        }
        Ok(self.finish("stopped"))
    }

    fn finish(&self, reason: &str) -> Option<Saved> {
        let rec = {
            let mut st = lock(&self.state);
            let rec = st.rec.take()?;
            st.saving = Some(rec.name.clone());
            rec
        };
        let (kind, detail) = (rec.kind.clone(), rec.detail.clone());
        if rec.frames.is_empty() {
            lock(&self.state).saving = None;
            return None;
        }
        let mut warnings = Vec::new();
        if reason == "source_error" {
            warnings.push("source_stopped".to_string());
        }
        let cap = Capture {
            synthetic: kind == "synthetic",
            source: kind,
            source_detail: detail,
            app: rec.app.clone().unwrap_or_default(),
            frametimes: rec.frames,
            dropped: 0,
            sampled: false,
            samples: rec.samples,
            unavailable: rec.unavailable,
            telemetry_source: rec.telemetry_source.join(", "),
            system: rec.system,
            warnings,
            started_ms: rec.started_ms,
        };
        let saved = Store::open(&self.data).and_then(|mut s| s.insert(&rec.name, &cap));
        let mut st = lock(&self.state);
        st.saving = None;
        match saved {
            Ok(id) => {
                let s = Saved {
                    id,
                    name: if rec.name.is_empty() {
                        cap.app.clone()
                    } else {
                        rec.name.clone()
                    },
                    frames: cap.frametimes.len(),
                    reason: reason.into(),
                };
                st.last_saved = Some(s.clone());
                Some(s)
            }
            Err(e) => {
                st.error = Some(e);
                None
            }
        }
    }

    fn run(&self) {
        loop {
            std::thread::sleep(self.tick);
            let mut need_sample = false;
            let mut finish: Option<&'static str> = None;
            {
                let mut st = lock(&self.state);
                if st.capture.is_none() && st.rec.is_none() {
                    st.worker = false;
                    return;
                }
                let polled = match st.capture.as_mut() {
                    Some(c) => Some((c.source.poll(), c.source.app())),
                    None => None,
                };
                match polled {
                    Some((Ok(frames), app)) => {
                        let st = &mut *st;
                        for &f in &frames {
                            st.recent.push_back(f);
                            st.recent_sum += f as f64;
                        }
                        while st.recent_sum > RECENT_MS && st.recent.len() > 1 {
                            if let Some(x) = st.recent.pop_front() {
                                st.recent_sum -= x as f64;
                            }
                        }
                        st.total_frames += frames.len() as u64;
                        if let Some(r) = st.rec.as_mut() {
                            if r.started.is_none() && r.created.elapsed() >= r.delay {
                                r.started = Some(Instant::now());
                                r.started_ms = now_ms();
                            }
                            if let Some(t) = r.started {
                                if r.frames.len() + frames.len() <= MAX_RECORD_FRAMES {
                                    r.frames.extend_from_slice(&frames);
                                }
                                if r.app.is_none() {
                                    r.app = app;
                                }
                                need_sample = r
                                    .last_sample
                                    .is_none_or(|s| s.elapsed() >= Duration::from_secs(1));
                                if r.duration.is_some_and(|d| t.elapsed() >= d) {
                                    finish = Some("duration");
                                }
                            }
                        }
                    }
                    Some((Err(e), _)) => {
                        if let Some(mut c) = st.capture.take() {
                            c.source.stop();
                        }
                        st.error = Some(e);
                        if st.rec.is_some() {
                            finish = Some("source_error");
                        }
                    }
                    None => {
                        finish = Some("source_error");
                    }
                }
            }
            if need_sample {
                let r = lock(&self.sampler).sample();
                let mut st = lock(&self.state);
                if let Some(rec) = st.rec.as_mut() {
                    let t0 = rec.started_ms as f64;
                    let mut s = r.sample.clone();
                    s.t_ms = (s.t_ms - t0).max(0.0);
                    rec.samples.push(s);
                    rec.last_sample = Some(Instant::now());
                    for (k, v) in &r.unavailable {
                        rec.unavailable
                            .entry(k.clone())
                            .or_insert_with(|| v.clone());
                    }
                    for src in [r.gpu_source.clone(), Some("sysinfo".to_string())]
                        .into_iter()
                        .flatten()
                    {
                        if !rec.telemetry_source.contains(&src) {
                            rec.telemetry_source.push(src);
                        }
                    }
                }
                st.last_reading = Some((Instant::now(), r));
            }
            if let Some(reason) = finish {
                self.finish(reason);
            }
        }
    }

    pub fn snapshot(&self, recent_ms: f64) -> Value {
        let reading = self.reading(Duration::from_millis(900));
        let st = lock(&self.state);
        let mut recent: Vec<f32> = Vec::new();
        let mut sum = 0.0;
        for &f in st.recent.iter().rev() {
            if sum >= recent_ms || recent.len() >= 3000 {
                break;
            }
            sum += f as f64;
            recent.push(f);
        }
        recent.reverse();
        let mut n1 = 0usize;
        let mut s1 = 0.0f64;
        for &f in st.recent.iter().rev() {
            if s1 >= 1000.0 {
                break;
            }
            s1 += f as f64;
            n1 += 1;
        }
        let running = st.capture.is_some();
        let window: Vec<f32> = st.recent.iter().copied().collect();
        let w = stats::compute(&window);
        let saving = st.saving.as_ref().map(|n| json!({ "name": n, "state": "saving", "elapsed_ms": 0, "frames": 0, "duration_ms": null, "delay_left_ms": null }));
        let rec = st.rec.as_ref().map(|r| {
            let elapsed = r.started.map(|t| t.elapsed().as_millis() as u64);
            json!({
                "name": r.name,
                "state": if r.started.is_some() { "recording" } else { "waiting" },
                "elapsed_ms": elapsed.unwrap_or(0),
                "frames": r.frames.len(),
                "duration_ms": r.duration.map(|d| d.as_millis() as u64),
                "delay_left_ms": if r.started.is_none() { Some(r.delay.saturating_sub(r.created.elapsed()).as_millis() as u64) } else { None },
            })
        });
        json!({
            "status": if st.capture.is_some() { "running" } else if st.error.is_some() { "error" } else { "idle" },
            "error": st.error.as_ref().map(|e| json!({ "code": e.code, "message": e.message, "params": e.params })),
            "source": st.capture.as_ref().map(|c| json!({
                "kind": c.kind, "detail": c.detail, "app": c.source.app(), "started_ms": c.started_ms,
            })),
            "fps": (running && n1 > 0 && s1 > 0.0).then(|| n1 as f64 * 1000.0 / s1),
            "frametime": st.recent.back().filter(|_| running),
            "low1": (running && w.frames >= 10).then_some(w.low1_fps),
            "window_avg": (w.frames > 0).then_some(w.avg_fps),
            "recent": recent,
            "total_frames": st.total_frames,
            "telemetry": reading,
            "recording": rec.or(saving),
            "last_saved": st.last_saved,
            "synthetic_allowed": self.synthetic_allowed,
        })
    }
}
