use opencable_app_lib::{with_commands, Ctx};
use opencable_core::service::Host;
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
    let host = Host::new(dir.path().join("data"));
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(host));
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
fn sample_project_edit_undo_save_and_export_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let s = call(w, "snapshot", json!({})).unwrap();
    assert_eq!(s["project"]["cables"], json!([]));
    call(w, "new", json!({ "name": "Test", "sample": true })).unwrap();
    let s = call(w, "snapshot", json!({})).unwrap();
    assert_eq!(s["analysis"]["totals"]["cables"], 48);
    assert_eq!(s["analysis"]["totals"]["routed"], 47);
    assert_eq!(s["analysis"]["totals"]["no_route"], 1);

    let r = call(
        w,
        "set_cable_field",
        json!({ "ids": ["W1"], "field": "drum", "value": "D-07" }),
    )
    .unwrap();
    assert_eq!(r["result"], 1);
    let s = call(w, "snapshot", json!({})).unwrap();
    assert_eq!(s["dirty"], true);
    assert_eq!(s["undo"], "edit cables");
    assert_eq!(s["project"]["cables"][0]["drum"], "D-07");
    call(w, "undo", json!({})).unwrap();
    let s = call(w, "snapshot", json!({})).unwrap();
    assert_eq!(s["project"]["cables"][0]["drum"], "");
    call(w, "redo", json!({})).unwrap();

    let path = a.dir.path().join("p.json");
    call(w, "save", json!({ "path": path })).unwrap();
    assert!(path.exists());
    call(w, "save", json!({})).unwrap();
    assert!(a.dir.path().join("p.json.bak").exists());

    let xlsx = a.dir.path().join("out.xlsx");
    let r = call(
        w,
        "export",
        json!({ "kind": "xlsx", "path": xlsx, "lang": "de" }),
    )
    .unwrap();
    assert!(r["bytes"].as_u64().unwrap() > 1000);
    let bytes = std::fs::read(&xlsx).unwrap();
    assert_eq!(&bytes[..2], b"PK");
    let csv = a.dir.path().join("pull.csv");
    call(
        w,
        "export",
        json!({ "kind": "csv_pulling", "path": csv, "lang": "en", "delimiter": ";" }),
    )
    .unwrap();
    let text = std::fs::read_to_string(&csv).unwrap();
    assert!(text.starts_with('\u{feff}'));
    assert!(text.contains("D-07"));
}

#[test]
fn errors_and_ifc_import_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    assert_eq!(
        err_code(call(w, "nope", json!({})).unwrap_err()),
        "unknown_command"
    );
    assert_eq!(
        err_code(call(w, "undo", json!({})).unwrap_err()),
        "nothing_to_undo"
    );
    let ifc = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/opencable-core/tests/fixtures/sample-mm.ifc");
    let p = call(w, "ifc_preview", json!({ "path": ifc })).unwrap();
    assert_eq!(p["segments"].as_array().unwrap().len(), 3);
    let r = call(w, "ifc_import", json!({ "path": ifc, "tolerance": 0.05 })).unwrap();
    assert_eq!(r["result"]["segments_added"], 3);
    let s = call(w, "snapshot", json!({})).unwrap();
    assert_eq!(s["project"]["segments"].as_array().unwrap().len(), 4);
    assert_eq!(
        err_code(call(w, "new", json!({ "name": "x" })).unwrap_err()),
        "unsaved_changes"
    );
    call(
        w,
        "new",
        json!({ "name": "x", "sample": true, "force": true }),
    )
    .unwrap();
    let e = call(
        w,
        "set_cable_field",
        json!({ "ids": ["W1"], "field": "status", "value": "lost" }),
    )
    .unwrap_err();
    assert_eq!(err_code(e), "invalid");
    let missing = a.dir.path().join("missing.json");
    let e = call(w, "open", json!({ "path": missing, "force": true })).unwrap_err();
    assert_eq!(err_code(e), "io");
}
