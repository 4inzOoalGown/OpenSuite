use openbench_core::run::{Config, Outcome, Phase, Profile, TestStatus};
use openbench_core::service::{self, Env};
use openbench_core::storage::{IoMode, StorageConfig, TempFile};
use openbench_core::system::{fixed_temp, Reading, TempSource};
use openbench_core::{history, run, Category, RunResult, TestId};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn no_sensor() -> TempSource {
    Arc::new(|| Reading {
        celsius: None,
        sensor: None,
        note: Some("no sensor in this test".into()),
    })
}

fn tiny(folder: Option<&Path>, tests: &[TestId]) -> Config {
    Config {
        profile: Profile::Custom,
        tests: tests.to_vec(),
        repetitions: 2,
        warmup: true,
        threads: 2,
        memory_mib: 2,
        storage: folder.map(|f| StorageConfig {
            folder: f.to_path_buf(),
            file_mib: 16,
            random_seconds: 0.2,
            direct: true,
            fail_after_ops: None,
        }),
        temp_limit_c: 90.0,
        work_divisor: 256,
    }
}

fn files_in(p: &Path) -> Vec<String> {
    std::fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect()
}

fn run_cfg(c: &Config, temp: TempSource, cancel_at: Option<(TestId, Phase)>) -> RunResult {
    let cancel = AtomicBool::new(false);
    let mut phases = vec![];
    let r = run::run(c, &temp, &cancel, &mut |p| {
        phases.push((p.test, p.phase));
        if let (Some((t, ph)), Some(pt)) = (cancel_at, p.test) {
            if t == pt && ph == p.phase {
                cancel.store(true, Ordering::SeqCst);
            }
        }
    })
    .unwrap();
    assert_eq!(phases.last().unwrap().1, Phase::Done);
    r
}

#[test]
fn short_run_of_every_test_through_the_service() {
    let dir = tempfile::tempdir().unwrap();
    let disk = dir.path().join("disk");
    std::fs::create_dir(&disk).unwrap();
    let env = Env {
        data: dir.path().join("data"),
        temp: no_sensor(),
    };
    let cfg = tiny(Some(&disk), &TestId::ALL);
    let mut ticks = 0;
    let v = service::dispatch(
        &env,
        "run",
        &json!({ "config": cfg, "label": " first " }),
        &AtomicBool::new(false),
        &mut |_| ticks += 1,
    )
    .unwrap();
    assert!(ticks > 40, "{ticks}");
    let r: RunResult = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(r.outcome, Outcome::Completed, "{:?}", r.error);
    assert_eq!(r.label.as_deref(), Some("first"));
    assert_eq!(r.tests.len(), 25);
    assert!(r.facts.is_some());
    assert_eq!(r.methodology_version, openbench_core::METHODOLOGY_VERSION);
    assert_eq!(r.app_version, env!("CARGO_PKG_VERSION"));
    assert!(!r.system.cpu_model.is_empty() && r.system.logical_threads >= 1);
    for t in &r.tests {
        assert_eq!(t.status, TestStatus::Completed, "{:?} {:?}", t.id, t.error);
        let s = t.stats.as_ref().unwrap();
        assert_eq!(s.n, 2, "{:?}", t.id);
        assert!(
            s.mean > 0.0 && s.min <= s.mean && s.mean <= s.max,
            "{:?} {s:?}",
            t.id
        );
        assert_eq!(t.samples.len(), 2);
        assert!(!t.work.is_empty());
        assert_eq!(
            t.threads,
            match t.id {
                TestId::RandReadMt | TestId::RandWriteMt => 4,
                TestId::MemReadMt | TestId::MemWriteMt | TestId::MemCopyMt => 2,
                _ if t.id.cpu().is_some_and(|c| c.1) => 2,
                _ => 1,
            }
        );
        assert_eq!(t.warmup, t.category != Category::Storage);
        if t.category == Category::Cpu {
            assert!(t.checksum.is_some());
        }
    }
    for id in [
        TestId::RandRead,
        TestId::RandWrite,
        TestId::RandReadMt,
        TestId::RandWriteMt,
    ] {
        let t = r.tests.iter().find(|t| t.id == id).unwrap();
        let l = t.latency.as_ref().unwrap();
        assert!(
            l.count > 10 && l.p50_us <= l.p95_us && l.p95_us <= l.p99_us && l.p99_us <= l.max_us
        );
        assert_eq!(l.histogram.iter().map(|b| b.count).sum::<u64>(), l.count);
        assert!(t.samples.iter().all(|s| s.mb_s.unwrap() > 0.0));
    }
    let st = r.storage.as_ref().unwrap();
    assert!(st.removed && st.remove_error.is_none());
    assert!(st.target.is_some());
    assert!(r
        .tests
        .iter()
        .filter(|t| t.category == Category::Storage)
        .all(|t| t.io.as_ref() == st.io.as_ref()));
    assert!(
        files_in(&disk).is_empty(),
        "temp file left: {:?}",
        files_in(&disk)
    );
    assert!(files_in(&env.data.join("pending")).is_empty());
    assert!(!r.thermal.available && r.thermal.note.is_some() && r.thermal.max_c.is_none());

    let h = service::dispatch(
        &env,
        "history",
        &json!({}),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(h.as_array().unwrap().len(), 1);
    assert_eq!(h[0]["id"], v["id"]);
    let loaded = service::dispatch(
        &env,
        "load_run",
        &json!({ "id": r.id }),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    let back = serde_json::from_value::<RunResult>(loaded).unwrap();
    assert_eq!(back.id, r.id);
    assert_eq!(back.tests.len(), r.tests.len());
    for (x, y) in back.tests.iter().zip(&r.tests) {
        let (a, b) = (
            x.stats.as_ref().unwrap().mean,
            y.stats.as_ref().unwrap().mean,
        );
        assert!((a - b).abs() <= b.abs() * 1e-12, "{:?}", x.id);
        assert_eq!(x.checksum, y.checksum);
    }
}

#[test]
fn cpu_results_are_repeatable_between_runs() {
    let cpu: Vec<TestId> = TestId::ALL
        .iter()
        .copied()
        .filter(|t| t.category() == Category::Cpu)
        .collect();
    let a = run_cfg(&tiny(None, &cpu), no_sensor(), None);
    let b = run_cfg(&tiny(None, &cpu), no_sensor(), None);
    for (x, y) in a.tests.iter().zip(&b.tests) {
        assert_eq!(x.checksum, y.checksum, "{:?}", x.id);
    }
}

#[test]
fn cancel_during_a_storage_test_deletes_the_file() {
    for (test, phase) in [
        (TestId::SeqWrite, Phase::Prepare),
        (TestId::SeqRead, Phase::Measure),
        (TestId::RandWrite, Phase::Measure),
        (TestId::RandReadMt, Phase::Measure),
        (TestId::RandWriteMt, Phase::Measure),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut c = tiny(
            Some(dir.path()),
            &[
                TestId::MemRead,
                TestId::SeqWrite,
                TestId::SeqRead,
                TestId::RandRead,
                TestId::RandWrite,
                TestId::RandReadMt,
                TestId::RandWriteMt,
            ],
        );
        c.storage.as_mut().unwrap().file_mib = 64;
        let r = run_cfg(&c, no_sensor(), Some((test, phase)));
        assert_eq!(r.outcome, Outcome::Cancelled);
        let t = r.tests.iter().find(|t| t.id == test).unwrap();
        assert_eq!(t.status, TestStatus::Cancelled);
        assert_eq!(r.tests[0].status, TestStatus::Completed);
        assert!(r
            .tests
            .iter()
            .skip_while(|x| x.id != test)
            .skip(1)
            .all(|t| t.status == TestStatus::NotRun));
        assert!(r.storage.as_ref().unwrap().removed);
        assert!(
            files_in(dir.path()).is_empty(),
            "{test:?}: {:?}",
            files_in(dir.path())
        );
    }
}

#[test]
fn an_io_error_fails_the_test_and_deletes_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = tiny(
        Some(dir.path()),
        &[TestId::SeqWrite, TestId::SeqRead, TestId::MemLatency],
    );
    c.storage.as_mut().unwrap().fail_after_ops = Some(40);
    let r = run_cfg(&c, no_sensor(), None);
    assert_eq!(r.outcome, Outcome::Failed);
    assert!(
        r.error.as_deref().unwrap().contains("injected I/O error"),
        "{:?}",
        r.error
    );
    assert_eq!(r.tests[0].id, TestId::MemLatency);
    assert_eq!(r.tests[0].status, TestStatus::Completed);
    assert!(r.tests[1..].iter().all(|t| t.status == TestStatus::Failed));
    assert!(files_in(dir.path()).is_empty());
    assert!(r.storage.unwrap().removed);
}

#[test]
fn an_io_error_in_one_thread_stops_all_and_deletes_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = tiny(Some(dir.path()), &[TestId::RandWriteMt]);
    let s = c.storage.as_mut().unwrap();
    s.fail_after_ops = Some(60);
    s.random_seconds = 30.0;
    let t0 = std::time::Instant::now();
    let r = run_cfg(&c, no_sensor(), None);
    assert!(t0.elapsed().as_secs() < 25);
    assert_eq!(r.tests[0].status, TestStatus::Failed);
    assert!(r.error.unwrap().contains("injected I/O error"));
    assert!(files_in(dir.path()).is_empty());
}

#[test]
fn temp_file_is_deleted_when_dropped_or_removed() {
    let dir = tempfile::tempdir().unwrap();
    {
        let t = TempFile::create(dir.path(), 4096, true).unwrap();
        assert!(t.path().exists());
        assert!(t
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("openbench-"));
    }
    assert!(files_in(dir.path()).is_empty());
    let mut t = TempFile::create(dir.path(), 4096, false).unwrap();
    assert_eq!(t.io.mode, IoMode::Cached);
    assert!(t
        .io
        .note
        .as_deref()
        .unwrap()
        .contains("may include OS cache"));
    t.remove().unwrap();
    t.remove().unwrap();
    assert!(files_in(dir.path()).is_empty());
}

#[test]
fn cached_mode_is_labelled() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = tiny(Some(dir.path()), &[TestId::SeqRead]);
    c.storage.as_mut().unwrap().direct = false;
    let r = run_cfg(&c, no_sensor(), None);
    assert_eq!(r.outcome, Outcome::Completed);
    let io = r.tests[0].io.as_ref().unwrap();
    assert_eq!(io.mode, IoMode::Cached);
    assert!(io.note.as_deref().unwrap().contains("may include OS cache"));
}

#[cfg(target_os = "linux")]
#[test]
fn direct_io_is_used_where_the_file_system_supports_it() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let io = openbench_core::storage::probe(dir.path(), true).unwrap();
    println!("{io:?}");
    if io.mode == IoMode::Direct {
        assert_eq!(io.method, "O_DIRECT");
    } else {
        assert!(io.note.unwrap().contains("O_DIRECT"));
    }
    assert!(files_in(dir.path()).is_empty());
}

#[test]
fn thermal_safeguard_stops_the_run() {
    let mut c = tiny(None, &[TestId::IntegerSingle, TestId::MemRead]);
    c.temp_limit_c = 80.0;
    let r = run_cfg(&c, fixed_temp(95.0), None);
    assert_eq!(r.outcome, Outcome::ThermalStop);
    assert!(r.thermal.tripped && r.thermal.available);
    assert_eq!(r.thermal.max_c, Some(95.0));
    assert!(r
        .tests
        .iter()
        .all(|t| t.status == TestStatus::Stopped || t.status == TestStatus::NotRun));
    assert!(r.error.unwrap().contains("thermal safeguard"));

    let hot = Arc::new(std::sync::atomic::AtomicU32::new(50));
    let h = hot.clone();
    let src: TempSource = Arc::new(move || Reading {
        celsius: Some(h.load(Ordering::SeqCst) as f32),
        sensor: Some("test".into()),
        note: None,
    });
    let mut c = tiny(None, &[TestId::MemLatency, TestId::IntegerSingle]);
    c.work_divisor = 1;
    c.memory_mib = 64;
    c.repetitions = 20;
    let cancel = AtomicBool::new(false);
    let r = run::run(&c, &src, &cancel, &mut |p| {
        if p.phase == Phase::Measure && p.rep == 1 {
            hot.store(99, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert_eq!(r.outcome, Outcome::ThermalStop);
    assert_eq!(r.thermal.start_c, Some(50.0));
    assert_eq!(r.thermal.max_c, Some(99.0));
    assert!(r.thermal.samples.len() >= 2);
    assert_eq!(r.tests[0].status, TestStatus::Stopped);

    let r = run_cfg(&tiny(None, &[TestId::MemRead]), fixed_temp(55.0), None);
    assert_eq!(r.outcome, Outcome::Completed);
    assert_eq!(
        (r.thermal.start_c, r.thermal.end_c),
        (Some(55.0), Some(55.0))
    );
}

#[test]
fn invalid_configurations_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let t = AtomicBool::new(false);
    let src = no_sensor();
    let err = |c: Config| run::run(&c, &src, &t, &mut |_| {}).unwrap_err();
    assert!(err(tiny(None, &[TestId::SeqRead])).contains("choose a folder"));
    let mut c = tiny(Some(dir.path()), &[TestId::SeqRead]);
    c.repetitions = 0;
    assert!(err(c).contains("repetitions"));
    assert!(err(tiny(None, &[])).contains("at least one test"));
    for bad in ["/dev", "/dev/shm", "/proc", "\\\\.\\PhysicalDrive0"] {
        let e = err(tiny(Some(Path::new(bad)), &[TestId::SeqRead]));
        assert!(e.contains("device or system path"), "{bad}: {e}");
    }
    let f = dir.path().join("file.txt");
    std::fs::write(&f, b"x").unwrap();
    assert!(err(tiny(Some(&f), &[TestId::SeqRead])).contains("is not a folder"));
    assert!(
        err(tiny(Some(&dir.path().join("missing")), &[TestId::SeqRead])).contains("cannot be used")
    );
    let mut c = tiny(Some(dir.path()), &[TestId::SeqRead]);
    c.storage.as_mut().unwrap().file_mib = 1;
    assert!(err(c).contains("test file size"));
    let mut c = tiny(None, &[TestId::MemRead]);
    c.temp_limit_c = 200.0;
    assert!(err(c).contains("temperature limit"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn history_compare_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let env = Env {
        data: dir.path().join("data"),
        temp: no_sensor(),
    };
    let c = AtomicBool::new(false);
    let call = |cmd: &str, a: Value| service::dispatch(&env, cmd, &a, &c, &mut |_| {});
    let cfg = tiny(
        None,
        &[TestId::IntegerSingle, TestId::MemRead, TestId::MemLatency],
    );
    let a = call("run", json!({ "config": cfg })).unwrap();
    let mut cfg2 = cfg.clone();
    cfg2.tests.push(TestId::Sha256Single);
    cfg2.threads = 1;
    let b = call("run", json!({ "config": cfg2 })).unwrap();
    let (ia, ib) = (a["id"].as_str().unwrap(), b["id"].as_str().unwrap());
    assert_ne!(ia, ib);
    let h = call("history", json!({})).unwrap();
    assert_eq!(h.as_array().unwrap().len(), 2);

    let cmp = call("compare", json!({ "base": ia, "other": ib })).unwrap();
    let rows = cmp["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    let sha = rows
        .iter()
        .find(|r| r["id"] == "cpu.sha256.single")
        .unwrap();
    assert_eq!(sha["verdict"], "missing");
    let lat = rows.iter().find(|r| r["id"] == "memory.latency").unwrap();
    assert_eq!(lat["higher_is_better"], false);
    assert!(lat["delta_percent"].is_number());
    assert!(cmp["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["code"] == "threads"));

    let out = dir.path().join("x.csv");
    let e = call(
        "export",
        json!({ "ids": [ia, ib], "format": "csv", "path": out }),
    )
    .unwrap();
    let csv = std::fs::read_to_string(&out).unwrap();
    assert_eq!(csv, e["content"].as_str().unwrap());
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], openbench_core::export::CSV_HEADER);
    assert_eq!(lines.len(), 1 + 3 + 4);
    let cols = lines[0].split(',').count();
    assert!(
        lines[1..].iter().all(|l| l.split(',').count() >= cols),
        "{}",
        lines[1]
    );
    assert!(
        lines[1].contains(ia)
            && lines[1].contains("cpu.integer.single")
            && lines[1].contains("Mkeys/s")
    );
    assert_eq!(e["filename"], "openbench-2-runs.csv");
    let j = call("export", json!({ "ids": [ia], "format": "json" })).unwrap();
    let back: RunResult = serde_json::from_str(j["content"].as_str().unwrap()).unwrap();
    assert_eq!(back.id, ia);
    assert_eq!(j["filename"], format!("openbench-{ia}.json"));
    assert!(call("export", json!({ "ids": [ia], "format": "xml" })).is_err());

    let l = call("set_label", json!({ "id": ia, "label": "baseline" })).unwrap();
    assert_eq!(l["label"], "baseline");
    assert_eq!(
        history::list(&env.data)
            .unwrap()
            .iter()
            .find(|s| s.id == ia)
            .unwrap()
            .label
            .as_deref(),
        Some("baseline")
    );
    call("delete_run", json!({ "id": ia })).unwrap();
    assert_eq!(
        call("history", json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(call("load_run", json!({ "id": ia }))
        .unwrap_err()
        .contains("unknown run"));
    assert!(call("load_run", json!({ "id": "../../etc/passwd" }))
        .unwrap_err()
        .contains("invalid run id"));
    assert!(call("nope", json!({})).is_err());
    let d = call("defaults", json!({})).unwrap();
    assert_eq!(d["tests"].as_array().unwrap().len(), 25);
    assert_eq!(
        d["profiles"]["quick"]["tests"].as_array().unwrap().len(),
        20
    );
    assert_eq!(
        d["profiles"]["standard"]["tests"].as_array().unwrap().len(),
        25
    );
    assert_eq!(d["profiles"]["quick"]["repetitions"], 3);
    assert!(call("methodology", json!({}))
        .unwrap()
        .as_str()
        .unwrap()
        .contains(openbench_core::METHODOLOGY_VERSION));
}

#[test]
fn check_folder_reports_target_and_io_mode() {
    let dir = tempfile::tempdir().unwrap();
    let env = Env {
        data: dir.path().join("data"),
        temp: no_sensor(),
    };
    let v = service::dispatch(
        &env,
        "check_folder",
        &json!({ "path": dir.path() }),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    assert!(v["free"].as_u64().unwrap() > 0);
    assert!(
        v["io"]["mode"] == "direct"
            || v["io"]["note"]
                .as_str()
                .unwrap()
                .contains("may include OS cache")
    );
    assert!(files_in(dir.path()).is_empty());
    let e = service::dispatch(
        &env,
        "check_folder",
        &json!({ "path": "/dev/sda" }),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.contains("never opens raw devices"), "{e}");
}

#[test]
fn run_sets_use_the_spread_between_runs() {
    let dir = tempfile::tempdir().unwrap();
    let env = Env {
        data: dir.path().join("data"),
        temp: no_sensor(),
    };
    let c = AtomicBool::new(false);
    let call = |cmd: &str, a: Value| service::dispatch(&env, cmd, &a, &c, &mut |_| {});
    let mut cfg = tiny(None, &[TestId::IntegerSingle]);
    cfg.repetitions = 3;
    let r: RunResult =
        serde_json::from_value(call("run", json!({ "config": cfg })).unwrap()).unwrap();
    let make = |id: &str, center: f64| {
        let mut x = r.clone();
        x.id = id.into();
        let t = &mut x.tests[0];
        for (i, s) in t.samples.iter_mut().enumerate() {
            s.value = center * (1.0 + 0.002 * i as f64);
        }
        let v: Vec<f64> = t.samples.iter().map(|s| s.value).collect();
        t.stats = openbench_core::stats::summarize(&v);
        history::save(&env.data, &x).unwrap();
        x
    };
    let base: Vec<RunResult> = [100.0, 130.0, 85.0]
        .iter()
        .enumerate()
        .map(|(i, v)| make(&format!("base-{i}"), *v))
        .collect();
    let other: Vec<RunResult> = [125.0, 90.0, 140.0]
        .iter()
        .enumerate()
        .map(|(i, v)| make(&format!("other-{i}"), *v))
        .collect();

    let one = call("compare", json!({ "base": "base-0", "other": "other-0" })).unwrap();
    let row = &one["rows"][0];
    assert_eq!(row["basis"], "repetitions");
    assert_eq!(row["verdict"], "better");
    assert_eq!(row["base"]["n"], 3);

    let sets = call(
        "compare",
        json!({ "base": ["base-0", "base-1", "base-2"], "other": ["other-0", "other-1", "other-2"] }),
    )
    .unwrap();
    let row = &sets["rows"][0];
    assert_eq!(row["basis"], "runs");
    assert_eq!(
        (row["base_runs"].as_u64(), row["other_runs"].as_u64()),
        (Some(3), Some(3))
    );
    assert_eq!(row["verdict"], "noise");
    let ci = row["ci_percent"].as_array().unwrap();
    assert!(ci[0].as_f64().unwrap() < 0.0 && ci[1].as_f64().unwrap() > 0.0);
    assert_eq!(sets["base"].as_array().unwrap().len(), 3);
    assert_eq!(sets["rule"]["min_samples"], 3);

    let two = call(
        "compare",
        json!({ "base": ["base-0", "base-1"], "other": ["other-0", "other-1"] }),
    )
    .unwrap();
    assert_eq!(two["rows"][0]["basis"], "repetitions");
    assert_eq!(two["rows"][0]["base"]["n"], 6);

    let shifted: Vec<RunResult> = [150.0, 152.0, 149.0]
        .iter()
        .enumerate()
        .map(|(i, v)| make(&format!("fast-{i}"), *v))
        .collect();
    let tight: Vec<RunResult> = [100.0, 101.0, 99.0]
        .iter()
        .enumerate()
        .map(|(i, v)| make(&format!("slow-{i}"), *v))
        .collect();
    fn refs(v: &[RunResult]) -> Vec<&RunResult> {
        v.iter().collect()
    }
    let clear = openbench_core::compare::compare_sets(&refs(&tight), &refs(&shifted));
    assert_eq!(
        clear.rows[0].verdict,
        openbench_core::compare::Verdict::Better
    );
    let noisy = openbench_core::compare::compare_sets(&refs(&base), &refs(&other));
    assert_eq!(
        noisy.rows[0].verdict,
        openbench_core::compare::Verdict::Noise
    );
    assert!(call("compare", json!({ "base": [], "other": "other-0" })).is_err());
}
