use openbench_core::facts::{Facts, PowerSource};
use openbench_core::run::{Outcome, Sample};
use openbench_core::service::{self, Env};
use openbench_core::then_now::{evaluate, Change, FactState, FactValue, Status, ThenNow};
use openbench_core::{compare, export, history, stats, Category, RunResult, TestId};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::AtomicBool;

const OLD_EXPORT: &str = include_str!("data/export-1.0.json");

fn old_runs() -> Vec<RunResult> {
    serde_json::from_str(OLD_EXPORT).unwrap()
}

fn synthetic(id: &str, minutes: u64, factor: impl Fn(TestId) -> f64) -> RunResult {
    let mut r = old_runs().remove(0);
    r.id = id.into();
    r.started += minutes * 60_000;
    for t in &mut r.tests {
        t.samples = [0.999, 1.0, 1.001]
            .iter()
            .map(|k| Sample {
                value: 100.0 * k * factor(t.id),
                seconds: 1.0,
                mb_s: None,
            })
            .collect();
        let v: Vec<f64> = t.samples.iter().map(|s| s.value).collect();
        t.stats = stats::summarize(&v);
    }
    r
}

fn change(t: &ThenNow, c: Category) -> Change {
    t.areas
        .iter()
        .find(|a| a.category == Some(c))
        .unwrap()
        .change
}

fn call(data: &Path, cmd: &str, args: Value) -> Result<Value, String> {
    let env = Env::new(data.to_path_buf());
    service::dispatch(&env, cmd, &args, &AtomicBool::new(false), &mut |_| {})
}

#[test]
fn files_of_version_1_0_open_and_stay_comparable() {
    let dir = tempfile::tempdir().unwrap();
    let results = dir.path().join("results");
    std::fs::create_dir(&results).unwrap();
    let raw: Vec<Value> = serde_json::from_str(OLD_EXPORT).unwrap();
    for r in &raw {
        let p = results.join(format!("{}.json", r["id"].as_str().unwrap()));
        std::fs::write(p, serde_json::to_vec_pretty(r).unwrap()).unwrap();
    }
    let runs = old_runs();
    assert!(runs.iter().all(|r| r.methodology_version == "1.0"
        && r.facts.is_none()
        && r.tests.len() == 20
        && r.config.tests.len() == 20));
    assert_eq!(serde_json::to_value(&runs).unwrap(), json!(raw));
    assert_eq!(history::list(dir.path()).unwrap().len(), 2);
    assert_eq!(export::csv(&runs).lines().count(), 41);

    let first = runs.iter().min_by_key(|r| r.started).unwrap();
    call(dir.path(), "set_reference", json!({ "id": first.id })).unwrap();
    let t: ThenNow =
        serde_json::from_value(call(dir.path(), "then_now", json!({})).unwrap()).unwrap();
    assert_eq!(t.status, Status::Compared, "{:?}", t.blocked);
    assert_eq!(t.reference.unwrap().id, first.id);
    assert_eq!(t.trend.len(), 20);
    assert!(t.trend.iter().all(|x| x.points.len() == 2));
    for code in ["power_source", "power_plan", "cpu_load"] {
        let f = t.facts.iter().find(|f| f.code == code).unwrap();
        assert_eq!(f.state, FactState::NotRecorded, "{code}");
    }

    let mut now = synthetic("new", 60, |_| 1.0);
    now.methodology_version = "1.1".into();
    let c = compare::compare(first, &now);
    assert!(c.warnings.iter().all(|w| w.code != "methodology"), "{c:?}");
    now.methodology_version = "2.0".into();
    let c = compare::compare(first, &now);
    assert!(c.warnings.iter().any(|w| w.code == "methodology"));
}

#[test]
fn areas_follow_the_comparison_rule() {
    let base = synthetic("base", 0, |_| 1.0);
    let eval = |r: &RunResult| evaluate(r, std::slice::from_ref(&base), &[base.clone(), r.clone()]);

    let t = eval(&synthetic("same", 1, |_| 1.01));
    assert_eq!(t.status, Status::Compared);
    assert_eq!(t.overall.as_ref().unwrap().change, Change::Same);
    assert_eq!(t.overall.unwrap().tests, 20);

    let slow = synthetic("slow", 1, |id| match id.category() {
        Category::Cpu if id.higher_is_better() => 0.8,
        Category::Storage => 1.2,
        _ => 1.0,
    });
    let t = eval(&slow);
    assert_eq!(change(&t, Category::Cpu), Change::Slower);
    assert_eq!(change(&t, Category::Memory), Change::Same);
    assert_eq!(change(&t, Category::Storage), Change::Faster);
    let o = t.overall.unwrap();
    assert_eq!((o.change, o.slower, o.faster), (Change::Mixed, 12, 4));

    let latency = synthetic(
        "lat",
        1,
        |id| {
            if id == TestId::MemLatency {
                1.3
            } else {
                1.0
            }
        },
    );
    let t = eval(&latency);
    assert_eq!(change(&t, Category::Memory), Change::PartlySlower);
    assert_eq!(t.overall.unwrap().change, Change::PartlySlower);

    let mut few = synthetic("few", 1, |_| 0.5);
    for x in &mut few.tests {
        x.samples.truncate(2);
        let v: Vec<f64> = x.samples.iter().map(|s| s.value).collect();
        x.stats = stats::summarize(&v);
    }
    let t = eval(&few);
    assert_eq!(t.overall.unwrap().change, Change::Insufficient);

    let mut cpu_only = synthetic("cpu", 1, |_| 1.0);
    cpu_only.tests.retain(|t| t.category == Category::Cpu);
    cpu_only.storage = None;
    let t = eval(&cpu_only);
    assert_eq!(change(&t, Category::Storage), Change::Missing);
    assert_eq!(t.overall.unwrap().tests, 12);

    let mut extended = synthetic("ext", 1, |_| 1.0);
    let mut extra = extended.tests[12].clone();
    extra.id = TestId::MemReadMt;
    extended.tests.push(extra);
    let t = eval(&extended);
    let memory = t
        .areas
        .iter()
        .find(|a| a.category == Some(Category::Memory))
        .unwrap();
    assert_eq!((memory.tests, memory.change), (4, Change::Same));
}

#[test]
fn incomparable_runs_get_no_statement() {
    let base = synthetic("base", 10, |_| 1.0);
    let refs = [base.clone()];
    let status = |r: &RunResult| {
        let t = evaluate(r, &refs, &refs);
        assert!(t.status == Status::Compared || t.overall.is_none());
        t
    };
    let mut r = synthetic("other", 20, |_| 0.5);
    r.system.cpu_model = "Another CPU".into();
    let t = status(&r);
    assert_eq!(t.status, Status::NotComparable);
    assert_eq!(t.blocked[0].code, "cpu");
    assert_eq!(t.trend_runs, 0);

    assert_eq!(
        status(&synthetic("early", 1, |_| 0.5)).status,
        Status::Older
    );
    let mut r = synthetic("stopped", 20, |_| 0.5);
    r.outcome = Outcome::Cancelled;
    assert_eq!(status(&r).status, Status::NotCompleted);
    assert_eq!(evaluate(&base, &refs, &refs).status, Status::IsReference);
    assert_eq!(evaluate(&base, &[], &refs).status, Status::NoReference);

    let mut r = synthetic("disk", 20, |id| {
        if id.category() == Category::Storage {
            0.5
        } else {
            1.0
        }
    });
    r.storage.as_mut().unwrap().file_mib = 1024;
    let t = status(&r);
    assert_eq!(change(&t, Category::Storage), Change::NotComparable);
    let o = t.overall.unwrap();
    assert_eq!((o.change, o.tests), (Change::Same, 16));
}

#[test]
fn reasons_come_from_recorded_facts() {
    let gib = |n: u64| n << 30;
    let mut a = synthetic("a", 0, |_| 1.0);
    let mut b = synthetic("b", 1, |_| 0.8);
    a.facts = Some(Facts {
        power_source: Some(PowerSource::Mains),
        power_plan: Some("balanced".into()),
        cpu_load_percent: Some(2.0),
    });
    b.facts = Some(Facts {
        power_source: Some(PowerSource::Battery),
        power_plan: Some("balanced".into()),
        cpu_load_percent: Some(45.0),
    });
    a.thermal.max_c = Some(60.0);
    b.thermal.max_c = Some(63.0);
    b.app_version = "0.2.0".into();
    for (r, free) in [(&mut a, 200), (&mut b, 20)] {
        let s = r.system.storage.as_mut().unwrap();
        s.total = Some(gib(500));
        s.available = Some(gib(free));
    }
    let t = evaluate(&b, std::slice::from_ref(&a), &[a.clone(), b.clone()]);
    let state = |c: &str| t.facts.iter().find(|f| f.code == c).unwrap();
    for (code, want) in [
        ("power_source", FactState::Differs),
        ("power_plan", FactState::Alike),
        ("cpu_load", FactState::Differs),
        ("temperature", FactState::Alike),
        ("app_version", FactState::Differs),
        ("free_disk", FactState::Differs),
        ("ram_total", FactState::Alike),
        ("os", FactState::Alike),
    ] {
        assert_eq!(state(code).state, want, "{code}");
    }
    assert_eq!(
        state("power_source").run,
        Some(FactValue::Text("battery".into()))
    );
    assert_eq!(state("cpu_load").run, Some(FactValue::Number(45.0)));
}

#[test]
fn references_are_kept_per_group_and_survive_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let mut c = synthetic("other-cpu", 3, |_| 1.0);
    c.system.cpu_model = "Another CPU".into();
    let mut stopped = synthetic("stopped", 4, |_| 1.0);
    stopped.outcome = Outcome::Cancelled;
    for r in [
        &synthetic("a", 1, |_| 1.0),
        &synthetic("b", 2, |_| 1.0),
        &c,
        &stopped,
    ] {
        history::save(data, r).unwrap();
    }
    let refs = || history::references(data);
    for id in ["a", "other-cpu", "b"] {
        call(data, "set_reference", json!({ "id": id })).unwrap();
    }
    assert_eq!(refs(), ["other-cpu", "b"]);
    assert!(call(data, "set_reference", json!({ "id": "stopped" }))
        .unwrap_err()
        .contains("completed"));
    assert!(call(data, "set_reference", json!({ "id": "../x" })).is_err());
    let h = call(data, "history", json!({})).unwrap();
    let marked: Vec<&str> = h
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["reference"] == true)
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(marked, ["other-cpu", "b"]);

    let small = {
        let mut r = synthetic("x", 0, |_| 1.0);
        r.tests.truncate(1);
        r
    };
    for i in 0..history::KEEP {
        let mut r = small.clone();
        r.id = format!("fill-{i}");
        r.started += 3_600_000 + i as u64;
        let body = serde_json::to_vec(&r).unwrap();
        std::fs::write(data.join("results").join(format!("fill-{i}.json")), body).unwrap();
    }
    history::save(data, &synthetic("last", 9000, |_| 1.0)).unwrap();
    assert!(history::load(data, "b").is_ok());
    assert!(history::load(data, "a").is_err());

    call(data, "set_reference", json!({ "id": "b", "on": false })).unwrap();
    assert_eq!(refs(), ["other-cpu"]);
    call(data, "delete_run", json!({ "id": "other-cpu" })).unwrap();
    assert!(refs().is_empty());
    std::fs::write(data.join(history::REFERENCES), b"{damaged").unwrap();
    assert!(refs().is_empty());
}
