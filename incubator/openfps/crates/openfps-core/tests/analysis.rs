use openfps_core::analysis::{self, bottleneck, Run};
use openfps_core::service::Host;
use openfps_core::stats::{compute, stutter_list};
use openfps_core::store::{Store, Summary, DB_FILE};
use openfps_core::telemetry::{FakeSampler, Sample, SystemInfo};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn host(dir: &std::path::Path) -> Host {
    Host::new(
        dir.to_path_buf(),
        Box::new(FakeSampler { n: 0 }),
        true,
        Duration::from_millis(20),
    )
}

#[test]
fn stutter_needs_factor_and_eight_ms() {
    let mut ft = vec![4.0f32; 100];
    ft[50] = 11.9;
    ft[70] = 12.0;
    let l = stutter_list(&ft);
    assert_eq!(l.len(), 1);
    assert_eq!((l[0].frame, l[0].ms, l[0].median_ms), (71, 12.0, 4.0));
    assert!((l[0].t_ms - (69.0 * 4.0 + 11.9)).abs() < 1e-3);
    let mut ft = vec![20.0f32; 100];
    ft[50] = 40.0;
    ft[70] = 41.0;
    assert_eq!(stutter_list(&ft).len(), 1);
}

#[test]
fn stutter_rate_longest_and_share() {
    let mut ft = vec![10.0f32; 598];
    ft.extend([30.0, 40.0]);
    let s = compute(&ft);
    assert_eq!(s.stutters, 2);
    let total = 5980.0 + 70.0;
    assert!((s.stutters_per_min - 2.0 * 60_000.0 / total).abs() < 1e-9);
    assert_eq!(s.stutter_max_ms, 40.0);
    assert!((s.stutter_share - 7000.0 / total).abs() < 1e-9);
    let s = compute(&[10.0; 100]);
    assert_eq!((s.stutters_per_min, s.stutter_share), (0.0, 0.0));
}

fn load(gpu: Option<f32>, cores: &[f32], n: usize) -> Vec<Sample> {
    vec![
        Sample {
            gpu_util: gpu,
            cores: cores.to_vec(),
            ..Sample::default()
        };
        n
    ]
}

#[test]
fn bottleneck_rule() {
    let steady = vec![16.7f32; 600];
    let uneven: Vec<f32> = (0..600)
        .map(|i| if i % 2 == 0 { 8.0 } else { 14.0 })
        .collect();
    let v = |src: &str, ft: &[f32], s: &[Sample]| {
        let b = bottleneck(src, ft, s);
        (b.verdict, b.reason)
    };
    let is = |a: &str, b: &str| (a.to_string(), b.to_string());
    let pm = "presentmon";
    assert_eq!(
        v(pm, &uneven, &load(Some(98.0), &[40.0, 95.0], 10)),
        is("gpu", "gpu")
    );
    assert_eq!(
        v(pm, &uneven, &load(Some(60.0), &[40.0, 95.0], 10)),
        is("cpu", "cpu")
    );
    assert_eq!(
        v(pm, &steady, &load(Some(60.0), &[40.0, 50.0], 10)),
        is("limit", "limit")
    );
    assert_eq!(
        v(pm, &uneven, &load(Some(60.0), &[40.0, 50.0], 10)),
        is("unclear", "between")
    );
    assert_eq!(
        v(pm, &steady, &load(Some(90.0), &[40.0, 95.0], 10)),
        is("unclear", "between")
    );
    assert_eq!(
        v("mangohud", &steady, &load(Some(60.0), &[40.0], 10)),
        is("unclear", "between")
    );
    assert_eq!(
        v(pm, &steady, &load(Some(98.0), &[40.0], 4)),
        is("unclear", "few")
    );
    for s in [
        load(None, &[99.0], 10),
        load(Some(99.0), &[], 10),
        Vec::new(),
    ] {
        assert_eq!(v(pm, &steady, &s), is("unclear", "missing"));
    }
    let mut s = load(Some(98.0), &[40.0], 6);
    s.extend(load(None, &[40.0], 10));
    assert_eq!(v(pm, &steady, &s), is("unclear", "few"));
}

fn run(id: i64, avg: f64) -> Run {
    Run {
        summary: Summary {
            id,
            name: format!("Run {id}"),
            app: "Game.exe".into(),
            source: "presentmon".into(),
            source_detail: String::new(),
            started_ms: id * 1000,
            created_ms: 0,
            frames: 1000,
            duration_ms: 60_000.0,
            avg_fps: avg,
            low1_fps: avg / 2.0,
            low01_fps: avg / 3.0,
            stutters: 0,
            dropped: 0,
            sampled: false,
            synthetic: false,
            notes: String::new(),
        },
        system: None,
    }
}

fn system(driver: &str, gpu: &str) -> Option<SystemInfo> {
    Some(SystemInfo {
        driver: Some(driver.into()),
        gpus: vec![gpu.into()],
        ..SystemInfo::default()
    })
}

#[test]
fn hints_for_runs_that_do_not_compare() {
    let a = run(1, 100.0);
    let mut b = run(2, 100.0);
    b.summary.source = "presentmon_csv".into();
    assert!(analysis::hints(&a, &b).is_empty());
    b.summary.source = "mangohud_csv".into();
    b.summary.duration_ms = 120_000.0;
    b.summary.app = "other".into();
    assert_eq!(analysis::hints(&a, &b), ["game", "source", "length"]);
    let (mut a, mut b) = (run(1, 1.0), run(2, 1.0));
    a.system = system("1", "GPU A");
    assert!(analysis::hints(&a, &b).is_empty());
    b.system = system("2", "GPU B");
    assert_eq!(analysis::hints(&a, &b), ["driver", "hardware"]);
}

#[test]
fn games_group_runs_and_judge_the_spread() {
    let mut runs = vec![run(1, 100.0), run(2, 104.0)];
    runs[0].summary.app = "game.EXE".into();
    let names = BTreeMap::from([("game.exe".to_string(), "My game".to_string())]);
    let g = analysis::games(&runs, &names);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].name.as_deref(), Some("My game"));
    assert!(g[0].spread.is_none());
    runs.push(run(3, 101.0));
    let g = analysis::games(&runs, &names);
    assert_eq!((g[0].best_avg, g[0].latest_avg), (104.0, 101.0));
    let s = &g[0].spread.as_ref().unwrap().avg_fps;
    assert_eq!(s.runs, 3);
    assert!((s.mean - 305.0 / 3.0).abs() < 1e-9);
    assert!((s.sd - (13.0f64 / 3.0).sqrt()).abs() < 1e-9);
    assert!((s.limit.unwrap() - 2.0 * 8f64.sqrt()).abs() < 1e-9);
    assert_eq!((s.diff, s.within), (Some(-3.0), Some(true)));
    runs[2].summary.avg_fps = 120.0;
    let p = analysis::pair_spread(3, 2, &runs).unwrap();
    assert_eq!(p.avg_fps.within, Some(false));
    assert!(analysis::pair_spread(2, 2, &runs).is_none());
    runs[1].summary.duration_ms = 1000.0;
    assert!(analysis::games(&runs, &names)[0].spread.is_none());
    runs.push(run(4, 100.0));
    runs[3].summary.app = String::new();
    assert_eq!(analysis::games(&runs, &names).len(), 2);
}

#[test]
fn database_of_the_first_version_is_migrated() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join(DB_FILE);
    std::fs::copy(fixture("openfps-0.1.0.sqlite"), &db).unwrap();
    let raw = rusqlite::Connection::open(&db).unwrap();
    let version = |c: &rusqlite::Connection| -> i64 {
        c.query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    };
    let old: i64 = raw
        .query_row("SELECT stutters FROM sessions WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!((version(&raw), old), (0, 3));
    drop(raw);
    for _ in 0..2 {
        let s = Store::open(d.path()).unwrap();
        let list = s.list().unwrap();
        assert_eq!(list.len(), 4);
        let fast = s.get(1).unwrap();
        assert_eq!(fast.summary.notes, "old note");
        assert_eq!((fast.summary.stutters, fast.stats.stutters), (1, 1));
        assert_eq!(fast.stutter_list[0].frame, 401);
        assert_eq!(fast.stats.stutter_max_ms, 30.0);
        assert_eq!(fast.frametimes.len(), 600);
        assert_eq!(s.get(2).unwrap().stats.stutters, 2);
        assert_eq!(s.get(4).unwrap().samples[0].cores.len(), 4);
        assert_eq!(
            s.setting("settings").unwrap().unwrap()["overlay"]["opacity"],
            0.5
        );
    }
    assert_eq!(version(&rusqlite::Connection::open(&db).unwrap()), 1);
    let h = host(d.path());
    let g = h.run("games", &json!({})).unwrap();
    assert_eq!(g.as_array().unwrap().len(), 4);
    h.run(
        "rename_game",
        &json!({ "key": "fast.exe", "name": " Fast " }),
    )
    .unwrap();
    let name = |h: &Host| {
        let g = h.run("games", &json!({})).unwrap();
        g.as_array()
            .unwrap()
            .iter()
            .find(|x| x["key"] == "fast.exe")
            .unwrap()["name"]
            .clone()
    };
    assert_eq!(name(&h), "Fast");
    assert_eq!(name(&host(d.path())), "Fast");
    h.run("rename_game", &json!({ "key": "fast.exe", "name": "" }))
        .unwrap();
    assert!(name(&h).is_null());
    for (args, code) in [
        (json!({ "key": "nope", "name": "x" }), "not_found"),
        (
            json!({ "key": "fast.exe", "name": "x".repeat(201) }),
            "invalid",
        ),
    ] {
        assert_eq!(h.run("rename_game", &args).unwrap_err().code, code);
    }
}

#[test]
fn stutters_in_exports_and_not_for_mangohud() {
    let d = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    std::fs::copy(fixture("openfps-0.1.0.sqlite"), d.path().join(DB_FILE)).unwrap();
    let h = host(d.path());
    let export = |args: Value| -> Vec<String> {
        h.run("export", &args).unwrap()["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| std::fs::read_to_string(p.as_str().unwrap()).unwrap())
            .collect()
    };
    let one = export(
        json!({ "id": 1, "dir": out.path(), "formats": ["json", "md", "html"], "lang": "de" }),
    );
    let j: Value = serde_json::from_str(&one[0]).unwrap();
    assert_eq!(j["session"]["stutter_list"][0]["frame"], 401);
    assert!(
        one[1].contains("| Längster Ruckler (ms) | 30.00 |"),
        "{}",
        one[1]
    );
    assert!(one[1].contains("| 401 | 30.00 | 4.20 |"), "{}", one[1]);
    assert!(
        one[1].contains("Fast run: unklar – GPU-Last oder"),
        "{}",
        one[1]
    );
    assert!(one[2].contains("<path d=") && one[2].contains("Was bremst?"));
    let mh = export(json!({ "id": 3, "dir": out.path(), "formats": ["json", "md"] }));
    let j: Value = serde_json::from_str(&mh[0]).unwrap();
    assert!(j["session"]["stats"]["stutters"].is_null() && j["session"]["stutters"].is_null());
    assert_eq!(j["session"]["stutter_list"], json!([]));
    assert!(
        mh[1].contains("| Stutters | unavailable: MangoHud rows are samples"),
        "{}",
        mh[1]
    );
    let c = h.run("compare", &json!({ "a": 1, "b": 3 })).unwrap();
    assert_eq!(c["stutters_unavailable"], "mangohud_rows");
    assert_eq!(c["hints"], json!(["game", "source"]));
    let keys: Vec<&str> = c["deltas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["key"].as_str().unwrap())
        .collect();
    assert!(!keys.iter().any(|k| k.starts_with("stutter")), "{keys:?}");
    let two = export(json!({ "ids": [1, 3], "dir": out.path(), "formats": ["md"] }));
    assert!(two[0].contains("different sources"), "{}", two[0]);
}
