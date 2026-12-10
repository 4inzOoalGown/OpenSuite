use openobd_app_lib::{with_commands, Ctx};
use openobd_core::service::Host;
use serde_json::{json, Value};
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
    dir: tempfile::TempDir,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(Host::new(dir.path().join("data"))));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App { dir, _app: a, win }
}

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        w,
        InvokeRequest {
            cmd: "call".into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: ORIGIN.parse().unwrap(),
            body: InvokeBody::Json(json!({ "cmd": cmd, "args": args })),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|b| b.deserialize::<Value>().unwrap())
}

fn err_code(e: Value) -> String {
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn simulator_scan_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    assert_eq!(call(w, "status", json!({})).unwrap()["connected"], false);
    assert_eq!(
        err_code(call(w, "dtcs", json!({})).unwrap_err()),
        "not_connected"
    );
    let s = call(
        w,
        "connect",
        json!({ "kind": "simulator", "scenario": "can11" }),
    )
    .unwrap();
    assert_eq!(s["source"]["simulated"], true);
    assert_eq!(s["adapter"]["protocol"], 6);
    let d = call(w, "dtcs", json!({})).unwrap();
    assert_eq!(d["dtcs"].as_array().unwrap().len(), 5);
    assert_eq!(d["freeze"][0]["dtc"], "P0133");
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_cmd"
    );
}

#[test]
fn clear_is_refused_by_default_and_report_exports_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    call(
        w,
        "connect",
        json!({ "kind": "simulator", "scenario": "can11", "engine_running": false }),
    )
    .unwrap();
    assert_eq!(
        err_code(call(w, "clear_prepare", json!({})).unwrap_err()),
        "clear_disabled"
    );
    let r = call(w, "report_create", json!({ "notes": "" })).unwrap();
    let out = a.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let e = call(
        w,
        "report_export",
        json!({ "id": r["id"], "dir": out, "formats": ["md"] }),
    )
    .unwrap();
    let md = std::fs::read_to_string(e["paths"][0].as_str().unwrap()).unwrap();
    assert!(md.contains("P0420"));
    let s = call(w, "status", json!({})).unwrap();
    assert_eq!(s["dtcs"]["dtcs"].as_array().unwrap().len(), 5);
}
