use openbim_app_lib::{with_commands, Ctx};
use openbim_core::service::Host;
use serde_json::{json, Value};
use std::path::PathBuf;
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

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/openbim-core/tests/fixtures")
        .join(name)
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
fn federation_and_clash_detection_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let info = call(w, "info", json!({})).unwrap();
    assert_eq!(info["schemas"], json!(["IFC2X3", "IFC4"]));
    let mut ids = Vec::new();
    for f in ["architecture.ifc", "structure.ifc", "mep.ifc"] {
        let r = call(w, "add_model", json!({ "path": fixture(f) })).unwrap();
        ids.push(r["entry"]["id"].as_str().unwrap().to_string());
    }
    let p = call(w, "project", json!({})).unwrap();
    assert_eq!(p["models"].as_array().unwrap().len(), 3);
    assert_eq!(p["models"][1]["state"]["schema"], "IFC2X3");
    let mesh = call(w, "mesh", json!({ "id": ids[0] })).unwrap();
    assert_eq!(mesh["elements"], 12);
    assert!(mesh["triangles"].as_u64().unwrap() > 100);
    let al = call(
        w,
        "align_georef",
        json!({ "id": ids[2], "reference": ids[0] }),
    )
    .unwrap();
    assert_eq!(al["transform"]["tx"], 10.0);
    let t = call(
        w,
        "save_clash_test",
        json!({ "test": { "id": "", "name": "MEP", "a": { "models": [ids[2]] }, "b": { "models": [ids[0], ids[1]] }, "tolerance": 0.001, "clearance": 0.0 } }),
    )
    .unwrap();
    let r = call(w, "run_clash", json!({ "id": t["id"] })).unwrap();
    assert_eq!(r["last"]["clashes"].as_array().unwrap().len(), 5);
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
    assert_eq!(
        err_code(call(w, "add_model", json!({ "path": fixture("mep.ifc") })).unwrap_err()),
        "duplicate"
    );
    assert!(a.dir.path().join("data/project.json").exists());
}

#[test]
fn issues_and_bcf_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let i = call(
        w,
        "save_issue",
        json!({ "issue": { "guid": "", "title": "Shaft too small", "status": "", "topic_type": "", "labels": ["HVAC"] } }),
    )
    .unwrap();
    let guid = i["guid"].as_str().unwrap().to_string();
    assert_eq!(i["status"], "Open");
    call(
        w,
        "add_comment",
        json!({ "guid": guid, "text": "Needs 1.2 m" }),
    )
    .unwrap();
    let out = a.dir.path().join("issues.bcf");
    let e = call(w, "bcf_export", json!({ "path": out, "version": "3.0" })).unwrap();
    assert_eq!(e["topics"], 1);
    call(w, "delete_issue", json!({ "guid": guid })).unwrap();
    let imp = call(w, "bcf_import", json!({ "path": out })).unwrap();
    assert_eq!(imp["added"], 1);
    let all = call(w, "issues", json!({})).unwrap();
    assert_eq!(all[0]["comments"][0]["text"], "Needs 1.2 m");
    assert_eq!(
        err_code(
            call(
                w,
                "save_issue",
                json!({ "issue": { "guid": "", "title": " " } })
            )
            .unwrap_err()
        ),
        "required"
    );
}
