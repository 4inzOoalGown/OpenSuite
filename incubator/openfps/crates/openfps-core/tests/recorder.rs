use openfps_core::live::Engine;
use openfps_core::sources::FrameSource;
use openfps_core::store::Store;
use openfps_core::telemetry::FakeSampler;
use openfps_core::{Error, Result};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Scripted {
    queue: Arc<Mutex<Vec<Vec<f32>>>>,
    fail_when_empty: bool,
    delivered: bool,
}

impl FrameSource for Scripted {
    fn poll(&mut self) -> Result<Vec<f32>> {
        let mut q = self.queue.lock().unwrap();
        if q.is_empty() {
            if self.fail_when_empty && self.delivered {
                return Err(Error::new(
                    "presentmon.denied",
                    "failed to start trace session (access denied)",
                ));
            }
            return Ok(vec![]);
        }
        self.delivered = true;
        Ok(q.remove(0))
    }
    fn app(&self) -> Option<String> {
        Some("scripted.exe".into())
    }
}

fn engine(dir: &std::path::Path) -> Engine {
    Engine::new(
        dir.to_path_buf(),
        Box::new(FakeSampler { n: 0 }),
        true,
        Duration::from_millis(20),
    )
}

fn wait(mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn records_exact_frames_from_a_scripted_source_and_stores_them() {
    let d = tempfile::tempdir().unwrap();
    let e = engine(d.path());
    let q = Arc::new(Mutex::new(Vec::new()));
    e.start_source(
        Box::new(Scripted {
            queue: q.clone(),
            fail_when_empty: false,
            delivered: false,
        }),
        "presentmon",
        "scripted",
    );
    e.record_start("Scripted run", None, None).unwrap();
    q.lock().unwrap().push(vec![10.0, 10.0, 10.0, 10.0, 10.0]);
    q.lock().unwrap().push(vec![30.0, 10.0, 10.0, 25.0, 10.0]);
    wait(|| q.lock().unwrap().is_empty() && e.snapshot(0.0)["recording"]["frames"] == 10);
    std::thread::sleep(Duration::from_millis(60));
    let live = e.snapshot(1000.0);
    assert_eq!(live["status"], "running");
    assert_eq!(live["recording"]["state"], "recording");
    assert_eq!(live["source"]["app"], "scripted.exe");
    assert_eq!(live["recent"].as_array().unwrap().len(), 10);
    let saved = e.record_stop().unwrap().unwrap();
    assert_eq!(saved.frames, 10);
    assert_eq!(saved.name, "Scripted run");
    let s = Store::open(d.path()).unwrap().get(saved.id).unwrap();
    assert_eq!(
        s.frametimes,
        vec![10.0, 10.0, 10.0, 10.0, 10.0, 30.0, 10.0, 10.0, 25.0, 10.0]
    );
    assert_eq!(s.stats.stutters, 2);
    assert!((s.stats.low1_fps - 1000.0 / 30.0).abs() < 1e-6);
    assert_eq!(s.summary.app, "scripted.exe");
    assert_eq!(s.summary.source, "presentmon");
    assert!(!s.samples.is_empty());
    assert!(s.samples[0].gpu_util.is_some());
    assert_eq!(
        s.unavailable["vram"],
        "not reported by the synthetic sampler"
    );
    assert_eq!(s.system.unwrap().cpu, "Synthetic CPU");
    assert!(e.record_stop().is_err());
    e.stop();
    assert_eq!(e.snapshot(0.0)["status"], "idle");
}

#[test]
fn timed_recording_with_synthetic_source_stops_itself() {
    let d = tempfile::tempdir().unwrap();
    let e = engine(d.path());
    e.start(&openfps_core::sources::Spec::Synthetic { fps: Some(200.0) })
        .unwrap();
    let t0 = Instant::now();
    e.record_start("", Some(1.0), None).unwrap();
    wait(|| e.snapshot(0.0)["recording"].is_null());
    let el = t0.elapsed();
    assert!(el >= Duration::from_secs(1), "{el:?}");
    let live = e.snapshot(0.0);
    let saved = &live["last_saved"];
    assert_eq!(saved["reason"], "duration");
    let n = saved["frames"].as_u64().unwrap();
    assert!((150..=260).contains(&n), "{n} frames for 1 s at 200 fps");
    let s = Store::open(d.path())
        .unwrap()
        .get(saved["id"].as_i64().unwrap())
        .unwrap();
    assert!(s.summary.synthetic);
    assert_eq!(s.summary.name, "Synthetic frame source");
    assert!(
        (s.stats.avg_fps - 200.0).abs() < 25.0,
        "{}",
        s.stats.avg_fps
    );
    e.stop();
}

#[test]
fn delay_and_cancel() {
    let d = tempfile::tempdir().unwrap();
    let e = engine(d.path());
    assert_eq!(
        e.record_start("x", None, None).unwrap_err().code,
        "no_capture"
    );
    e.start(&openfps_core::sources::Spec::Synthetic { fps: None })
        .unwrap();
    assert_eq!(
        e.record_start("x", Some(0.5), None).unwrap_err().code,
        "invalid"
    );
    e.record_start("x", None, Some(30.0)).unwrap();
    let l = e.snapshot(0.0);
    assert_eq!(l["recording"]["state"], "waiting");
    assert!(l["recording"]["delay_left_ms"].as_u64().unwrap() > 20_000);
    assert_eq!(e.record_start("y", None, None).unwrap_err().code, "busy");
    assert!(e.record_cancel());
    assert!(e.snapshot(0.0)["recording"].is_null());
    assert_eq!(Store::open(d.path()).unwrap().count().unwrap(), 0);
    e.stop();
}

#[test]
fn source_failure_saves_partial_recording_and_reports_the_reason() {
    let d = tempfile::tempdir().unwrap();
    let e = engine(d.path());
    let q = Arc::new(Mutex::new(Vec::new()));
    e.start_source(
        Box::new(Scripted {
            queue: q.clone(),
            fail_when_empty: true,
            delivered: false,
        }),
        "presentmon",
        "scripted",
    );
    e.record_start("Partial", None, None).unwrap();
    q.lock().unwrap().push(vec![16.0; 50]);
    wait(|| e.snapshot(0.0)["status"] == "error" && !e.snapshot(0.0)["last_saved"].is_null());
    let l = e.snapshot(0.0);
    assert_eq!(l["error"]["code"], "presentmon.denied");
    assert_eq!(l["last_saved"]["reason"], "source_error");
    let s = Store::open(d.path())
        .unwrap()
        .get(l["last_saved"]["id"].as_i64().unwrap())
        .unwrap();
    assert_eq!(s.frametimes.len(), 50);
    assert!(s.warnings.contains(&"source_stopped".to_string()));
    assert_eq!(s.summary.source, "presentmon");
}

#[test]
fn synthetic_source_is_refused_outside_test_mode() {
    let d = tempfile::tempdir().unwrap();
    let e = Engine::new(
        d.path().to_path_buf(),
        Box::new(FakeSampler { n: 0 }),
        false,
        Duration::from_millis(20),
    );
    let err = e
        .start(&openfps_core::sources::Spec::Synthetic { fps: None })
        .unwrap_err();
    assert_eq!(err.code, "synthetic.off");
}
