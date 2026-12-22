use openaudit_app_lib::{with_commands, Ctx};
use openaudit_core::probe::FixtureProbe;
use openaudit_core::service::Host;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, WebviewWindow, WebviewWindowBuilder};

#[cfg(windows)]
const ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "tauri://localhost";

struct App {
    dir: tempfile::TempDir,
    steps: Arc<Mutex<Vec<String>>>,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/openaudit-core/tests/fixtures")
}

fn app(host: &str) -> App {
    let dir = tempfile::tempdir().unwrap();
    let probe = FixtureProbe::open(&fixtures().join("hosts").join(host)).unwrap();
    let h = Host::new(dir.path().join("data"), Arc::new(probe));
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(h));
    let steps = Arc::new(Mutex::new(Vec::new()));
    let s2 = steps.clone();
    a.listen_any("audit-progress", move |e| {
        s2.lock()
            .unwrap()
            .push(e.payload().trim_matches('"').to_string())
    });
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        dir,
        steps,
        _app: a,
        win,
    }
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
fn audit_through_tauri_ipc_emits_progress_and_stores_the_run() {
    let a = app("windows-basic");
    let w = &a.win;
    let info = call(w, "info", json!({})).unwrap();
    assert_eq!(info["hostname"], "FIXTURE-WIN-01");
    assert_eq!(info["os"], "windows");
    assert_eq!(
        err_code(call(w, "run", json!({ "id": "latest" })).unwrap_err()),
        "no_runs"
    );
    let r = call(w, "run_audit", json!({})).unwrap();
    assert_eq!(r["summary"]["score"], 46);
    assert_eq!(r["summary"]["needs_admin"], 2);
    let steps = a.steps.lock().unwrap().clone();
    assert!(
        steps.contains(&"firewall".to_string()) && steps.contains(&"dependencies".to_string()),
        "{steps:?}"
    );
    let runs = call(w, "runs", json!({})).unwrap();
    assert_eq!(runs[0]["id"], r["id"]);
    let f = r["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["status"] == "needs_admin")
        .unwrap()
        .clone();
    assert!(f["reason"].as_str().unwrap().contains("administrator"));
    assert!(!f["source"].as_str().unwrap().is_empty());
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}

#[test]
fn baseline_and_report_through_tauri_ipc() {
    let a = app("linux-weak");
    let w = &a.win;
    call(w, "run_audit", json!({})).unwrap();
    assert_eq!(
        err_code(call(w, "delete_baseline", json!({ "id": "builtin-default" })).unwrap_err()),
        "builtin_readonly"
    );
    let b = call(
        w,
        "duplicate_baseline",
        json!({ "id": "builtin-default", "name": "Mine" }),
    )
    .unwrap();
    let id = b["id"].as_str().unwrap();
    call(
        w,
        "save_settings",
        json!({ "active_baseline": id, "hide_host": true }),
    )
    .unwrap();
    let r = call(w, "run_audit", json!({})).unwrap();
    assert_eq!(r["baseline"]["name"], "Mine");
    let out = a.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let p = call(
        w,
        "export_report",
        json!({ "id": "latest", "format": "md", "path": out, "hide_host": true }),
    )
    .unwrap();
    let text = std::fs::read_to_string(p["path"].as_str().unwrap()).unwrap();
    assert!(!text.contains("fixture-linux-01") && text.contains("OA-L-012"));
    assert_eq!(
        err_code(
            call(
                w,
                "export_report",
                json!({ "id": "latest", "format": "md", "path": "rel" })
            )
            .unwrap_err()
        ),
        "not_absolute"
    );
}
