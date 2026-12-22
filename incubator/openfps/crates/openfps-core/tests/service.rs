use openfps_core::service::Host;
use openfps_core::telemetry::FakeSampler;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .display()
        .to_string()
}

fn host(dir: &std::path::Path) -> Host {
    Host::new(
        dir.to_path_buf(),
        Box::new(FakeSampler { n: 0 }),
        true,
        Duration::from_millis(20),
    )
}

fn ok(h: &Host, cmd: &str, args: Value) -> Value {
    h.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn code(h: &Host, cmd: &str, args: Value) -> String {
    h.run(cmd, &args).unwrap_err().code.to_string()
}

#[test]
fn import_list_rename_delete() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let p = ok(
        &h,
        "import_preview",
        json!({ "path": fixture("presentmon-1x.csv") }),
    );
    assert_eq!(p["format"], "presentmon");
    assert_eq!(p["processes"][0]["key"], "game.exe:1234");
    assert_eq!(p["processes"][0]["stats"]["stutters"], 2);
    let r = ok(
        &h,
        "import",
        json!({ "path": fixture("presentmon-1x.csv"), "name": "Run A" }),
    );
    let a = r["id"].as_i64().unwrap();
    assert_eq!(r["summary"]["frames"], 10);
    assert_eq!(r["summary"]["dropped"], 1);
    let b = ok(
        &h,
        "import",
        json!({ "path": fixture("Synthetic Game_2026-12-03_12-00-00.csv") }),
    )["id"]
        .as_i64()
        .unwrap();
    let list = ok(&h, "sessions", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 2);
    let s = ok(&h, "session", json!({ "id": b }));
    assert_eq!(s["name"], "Synthetic Game");
    assert_eq!(s["source"], "mangohud_csv");
    assert_eq!(s["system"]["cpu"], "Synthetic CPU 8-Core");
    assert_eq!(s["frametimes"].as_array().unwrap().len(), 150);
    assert_eq!(s["stats"]["stutters"], 1);
    ok(
        &h,
        "update_session",
        json!({ "id": a, "name": "Renamed", "notes": "1080p low" }),
    );
    let s = ok(&h, "session", json!({ "id": a }));
    assert_eq!(
        (s["name"].as_str(), s["notes"].as_str()),
        (Some("Renamed"), Some("1080p low"))
    );
    assert_eq!(
        code(&h, "update_session", json!({ "id": a, "name": "  " })),
        "required"
    );
    let c = ok(&h, "compare", json!({ "a": a, "b": b }));
    assert_eq!(c["deltas"][0]["key"], "avg_fps");
    assert_eq!(c["curve_a"].as_array().unwrap().len(), 16);
    ok(&h, "delete_session", json!({ "id": a }));
    assert_eq!(code(&h, "session", json!({ "id": a })), "not_found");
    assert_eq!(code(&h, "delete_session", json!({ "id": a })), "not_found");
    assert_eq!(ok(&h, "info", json!({}))["sessions"], 1);
}

#[test]
fn import_errors() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    assert_eq!(
        code(&h, "import", json!({ "path": fixture("unknown.csv") })),
        "format"
    );
    assert_eq!(
        code(
            &h,
            "import",
            json!({ "path": fixture("Synthetic Game_2026-12-03_12-00-00_summary.csv") })
        ),
        "mangohud_summary"
    );
    assert_eq!(
        code(&h, "import", json!({ "path": "/no/such/file.csv" })),
        "io"
    );
    assert_eq!(code(&h, "import", json!({ "path": d.path() })), "not_file");
    assert_eq!(
        code(
            &h,
            "import",
            json!({ "path": fixture("presentmon-2x.csv"), "process": "nope.exe" })
        ),
        "not_found"
    );
    assert_eq!(code(&h, "import", json!({})), "required");
    assert_eq!(code(&h, "nope", json!({})), "unknown_command");
}

#[test]
fn export_writes_all_formats() {
    let d = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let a = ok(
        &h,
        "import",
        json!({ "path": fixture("presentmon-1x.csv"), "name": "Run <A>" }),
    )["id"]
        .as_i64()
        .unwrap();
    let b = ok(
        &h,
        "import",
        json!({ "path": fixture("presentmon-2x.csv") }),
    )["id"]
        .as_i64()
        .unwrap();
    let r = ok(
        &h,
        "export",
        json!({ "id": a, "dir": out.path(), "formats": ["csv", "telemetry", "json", "md", "html"], "lang": "de" }),
    );
    let files: Vec<String> = r["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect();
    assert_eq!(files.len(), 5);
    let csv = std::fs::read_to_string(&files[0]).unwrap();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "frame,time_ms,frametime_ms,fps");
    assert_eq!(lines.len(), 11);
    assert_eq!(lines[6], "6,80.000,30.000,33.33");
    let j: Value = serde_json::from_str(&std::fs::read_to_string(&files[2]).unwrap()).unwrap();
    assert_eq!(j["format"], "openfps-session");
    assert_eq!(j["session"]["stats"]["stutters"], 2);
    assert_eq!(j["session"]["frametimes"].as_array().unwrap().len(), 10);
    let md = std::fs::read_to_string(&files[3]).unwrap();
    assert!(md.contains("# OpenFPS-Bericht: Run <A>"), "{md}");
    assert!(md.contains("| 1 % Low (FPS) | 33.3 |"), "{md}");
    assert!(md.contains("99. Perzentil"));
    let html = std::fs::read_to_string(&files[4]).unwrap();
    assert!(html.contains("Run &lt;A&gt;") && !html.contains("Run <A>"));
    assert!(html.contains("<svg") && html.contains("<polygon"));
    assert!(!html.contains("<script"));
    let r = ok(
        &h,
        "export",
        json!({ "ids": [a, b], "dir": out.path(), "formats": ["md", "html"] }),
    );
    let md = std::fs::read_to_string(r["files"][0].as_str().unwrap()).unwrap();
    assert!(
        md.contains("OpenFPS comparison")
            && md.contains("| Average FPS | 74.1 | 121.4 | +47.3 (+63.8 %) |"),
        "{md}"
    );
    assert_eq!(
        code(
            &h,
            "export",
            json!({ "ids": [a, b], "dir": out.path(), "formats": ["csv"] })
        ),
        "invalid"
    );
    assert_eq!(
        code(
            &h,
            "export",
            json!({ "id": a, "dir": "/no/such/dir", "formats": ["md"] })
        ),
        "not_dir"
    );
}

#[test]
fn settings_are_validated_and_merged() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let s = ok(&h, "settings", json!({}));
    assert_eq!(s["overlay"]["corner"], "top-left");
    let logs = d.path().display().to_string();
    let s = ok(
        &h,
        "save_settings",
        json!({ "settings": { "overlay": { "opacity": 0.5, "metrics": ["fps", "graph"] }, "mangohud": { "folder": logs } } }),
    );
    assert_eq!(s["overlay"]["opacity"], 0.5);
    assert_eq!(s["overlay"]["font_size"], 14);
    assert_eq!(ok(&h, "settings", json!({}))["mangohud"]["folder"], logs);
    assert_eq!(
        code(
            &h,
            "save_settings",
            json!({ "settings": { "overlay": { "opacity": 5 } } })
        ),
        "invalid"
    );
    assert_eq!(
        code(
            &h,
            "save_settings",
            json!({ "settings": { "overlay": { "metrics": ["fps", "hack"] } } })
        ),
        "invalid"
    );
    assert_eq!(
        code(
            &h,
            "save_settings",
            json!({ "settings": { "overlay": { "corner": "middle" } } })
        ),
        "invalid"
    );
    assert_eq!(ok(&h, "settings", json!({}))["overlay"]["opacity"], 0.5);
    let src = ok(&h, "sources", json!({}));
    assert_eq!(src["mangohud"]["exists"], true);
    assert_eq!(src["presentmon"]["configured"], false);
    assert_eq!(src["synthetic"]["allowed"], true);
}

#[test]
fn live_recording_through_dispatch() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    assert_eq!(code(&h, "record_stop", json!({})), "not_recording");
    assert_eq!(
        code(&h, "capture_start", json!({ "source": "presentmon" })),
        "presentmon.not_set"
    );
    ok(
        &h,
        "record_start",
        json!({ "source": "synthetic", "fps": 100, "name": "Dispatch run" }),
    );
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let l = ok(&h, "live", json!({}));
        if l["recording"]["frames"].as_u64().unwrap_or(0) >= 30 && l["fps"].as_f64().is_some() {
            assert!(l["telemetry"]["sample"]["cpu"].as_f64().is_some());
            break;
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    }
    let r = ok(&h, "record_stop", json!({}));
    assert_eq!(r["saved"]["name"], "Dispatch run");
    let s = ok(&h, "capture_stop", json!({}));
    assert!(s["saved"].is_null());
    let list = ok(&h, "sessions", json!({}));
    assert_eq!(list[0]["synthetic"], true);
    assert_eq!(ok(&h, "live", json!({}))["status"], "idle");
}
