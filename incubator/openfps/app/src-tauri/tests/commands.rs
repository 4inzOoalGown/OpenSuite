use openfps_app_lib::{overlay_geometry, overlay_open, with_commands, Ctx, Geometry};
use openfps_core::service::Host;
use openfps_core::telemetry::FakeSampler;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::webview::InvokeRequest;
use tauri::{Manager, WebviewWindow, WebviewWindowBuilder};

#[cfg(windows)]
const ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "tauri://localhost";

struct App {
    _dir: tempfile::TempDir,
    app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/openfps-core/tests/fixtures")
        .join(name)
        .display()
        .to_string()
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::new(
        dir.path().join("data"),
        Box::new(FakeSampler { n: 0 }),
        true,
        Duration::from_millis(20),
    );
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(host));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        _dir: dir,
        app: a,
        win,
    }
}

fn invoke(w: &WebviewWindow<MockRuntime>, cmd: &str, body: Value) -> Result<Value, Value> {
    get_ipc_response(
        w,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: ORIGIN.parse().unwrap(),
            body: InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|b| b.deserialize::<Value>().unwrap())
}

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    invoke(w, "call", json!({ "cmd": cmd, "args": args }))
}

fn err_code(e: Value) -> String {
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn import_compare_export_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let info = call(w, "info", json!({})).unwrap();
    assert_eq!(info["version"], "0.1.0");
    assert_eq!(info["synthetic"], true);
    let one = call(
        w,
        "import",
        json!({ "path": fixture("presentmon-2x.csv"), "name": "PM 2" }),
    )
    .unwrap();
    let two = call(
        w,
        "import",
        json!({ "path": fixture("Synthetic Game_2026-12-03_12-00-00.csv") }),
    )
    .unwrap();
    let (x, y) = (one["id"].as_i64().unwrap(), two["id"].as_i64().unwrap());
    let list = call(w, "sessions", json!({})).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 2);
    let c = call(w, "compare", json!({ "a": x, "b": y })).unwrap();
    assert_eq!(c["a"]["name"], "PM 2");
    assert!(c["deltas"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["key"] == "low1_fps"));
    let out = a._dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let files = call(
        w,
        "export",
        json!({ "ids": [x, y], "dir": out, "formats": ["md", "html"], "lang": "de" }),
    )
    .unwrap();
    assert_eq!(files["files"].as_array().unwrap().len(), 2);
    let html = files["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|f| f.ends_with(".html"))
        .unwrap();
    let html = std::fs::read_to_string(html).unwrap();
    assert!(html.contains("<svg") && !html.contains("<script"));
    assert_eq!(
        err_code(call(w, "import", json!({ "path": fixture("unknown.csv") })).unwrap_err()),
        "format"
    );
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}

#[test]
fn synthetic_recording_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let live = call(
        w,
        "capture_start",
        json!({ "source": "synthetic", "fps": 120 }),
    )
    .unwrap();
    assert_eq!(live["status"], "running");
    call(
        w,
        "record_start",
        json!({ "name": "IPC run", "duration_s": 1 }),
    )
    .unwrap();
    let t = Instant::now();
    let saved = loop {
        let l = call(w, "live", json!({ "recent_ms": 1000 })).unwrap();
        if !l["last_saved"].is_null() {
            break l["last_saved"].clone();
        }
        assert!(
            t.elapsed() < Duration::from_secs(15),
            "recording was not saved: {l}"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(saved["name"], "IPC run");
    assert_eq!(saved["reason"], "duration");
    assert!(saved["frames"].as_u64().unwrap() > 50);
    let s = call(w, "session", json!({ "id": saved["id"] })).unwrap();
    assert_eq!(s["synthetic"], true);
    assert_eq!(
        s["unavailable"]["vram"],
        "not reported by the synthetic sampler"
    );
    call(w, "capture_stop", json!({})).unwrap();
    assert_eq!(
        err_code(call(w, "record_stop", json!({})).unwrap_err()),
        "not_recording"
    );
}

#[test]
fn overlay_window_is_a_separate_click_through_window() {
    let a = app();
    let w = &a.win;
    let s = invoke(w, "overlay_state", json!({})).unwrap();
    assert_eq!(s["open"], false);
    assert_eq!(s["config"]["corner"], "top-left");
    let ctx = a.app.state::<Ctx>();
    let s = overlay_open(a.app.handle(), &ctx, (0.0, 0.0, 1920.0, 1080.0)).unwrap();
    assert_eq!(s["open"], true);
    assert_eq!(invoke(w, "overlay_state", json!({})).unwrap()["open"], true);
    assert_eq!(s["click_through"], true);
    assert_eq!(s["move_mode"], false);
    let ov = a
        .app
        .get_webview_window("overlay")
        .expect("overlay window exists");
    assert_ne!(ov.label(), "main");
    let s = invoke(w, "overlay_move", json!({ "on": true })).unwrap();
    assert_eq!(s["move_mode"], true);
    assert_eq!(s["click_through"], false);
    let s = invoke(w, "overlay_move", json!({ "on": false })).unwrap();
    assert_eq!(s["click_through"], true);
    assert_eq!(s["config"]["corner"], "custom");
    assert!(s["config"]["custom_x"].is_number());
    invoke(w, "overlay_hide", json!({})).unwrap();
    assert_eq!(
        invoke(w, "overlay_state", json!({})).unwrap()["open"],
        false
    );
    let e = invoke(w, "overlay_move", json!({ "on": true })).unwrap_err();
    assert_eq!(err_code(e), "overlay_closed");
}

#[test]
fn overlay_geometry_follows_corner_offsets_and_metrics() {
    let cfg = json!({ "metrics": ["fps", "frametime", "cpu"], "corner": "top-left", "offset_x": 10, "offset_y": 20, "font_size": 14 });
    let g = overlay_geometry(&cfg, (0.0, 0.0, 1920.0, 1080.0));
    assert_eq!(
        g,
        Geometry {
            width: 210.0,
            height: 77.0,
            x: 10.0,
            y: 20.0,
            physical: false
        }
    );
    let mut br = cfg.clone();
    br["corner"] = json!("bottom-right");
    let g = overlay_geometry(&br, (1920.0, 0.0, 2560.0, 1440.0));
    assert_eq!(
        (g.x, g.y),
        (1920.0 + 2560.0 - 210.0 - 10.0, 1440.0 - 77.0 - 20.0)
    );
    let mut graph = cfg.clone();
    graph["metrics"] = json!(["fps", "graph"]);
    graph["font_size"] = json!(20);
    let g = overlay_geometry(&graph, (0.0, 0.0, 800.0, 600.0));
    assert_eq!(
        (g.width, g.height),
        (300.0, (30.0 + 14.0 + 68.0 + 6.0_f64).round())
    );
    let mut custom = cfg.clone();
    custom["corner"] = json!("custom");
    custom["custom_x"] = json!(-1200);
    custom["custom_y"] = json!(300);
    let g = overlay_geometry(&custom, (0.0, 0.0, 800.0, 600.0));
    assert_eq!((g.x, g.y, g.physical), (-1200.0, 300.0, true));
    let mut big = cfg;
    big["font_size"] = json!(99);
    assert_eq!(
        overlay_geometry(&big, (0.0, 0.0, 800.0, 600.0)).width,
        480.0
    );
}
