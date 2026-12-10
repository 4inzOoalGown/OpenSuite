use openprivacy_app_lib::{with_commands, Ctx};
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
    a.manage(Ctx::new(dir.path().join("data")));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App { dir, _app: a, win }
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

fn privacy(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    invoke(w, "privacy", json!({ "cmd": cmd, "args": args }))
}

#[test]
fn example_inventory_through_ipc() {
    let a = app();
    let v = privacy(
        &a.win,
        "inventory",
        json!({ "example": true, "lang": "de" }),
    )
    .unwrap();
    assert_eq!(v["origin"], "fixture");
    assert_eq!(v["items"].as_array().unwrap().len(), 14);
    assert_eq!(v["items"][11]["setting"], "language_list");
    assert_eq!(v["changes"]["available"], false);
    assert_eq!(
        v["items"][0]["value"],
        "Erforderlich (1), durch Richtlinie gesetzt"
    );
}

#[test]
fn live_inventory_through_ipc() {
    let a = app();
    let v = privacy(&a.win, "inventory", json!({ "lang": "en" })).unwrap();
    assert_eq!(v["origin"], "live");
    assert!(v["read_only"].as_str().unwrap().contains("changes nothing"));
    if cfg!(windows) {
        assert_eq!(v["platform"], "windows");
    }
    if cfg!(target_os = "linux") {
        assert_eq!(v["platform"], "linux");
        assert!(v["notice"].as_str().unwrap().contains("not available"));
    }
}

#[test]
fn export_writes_into_the_data_folder() {
    let a = app();
    let v = privacy(
        &a.win,
        "export",
        json!({ "example": true, "format": "json" }),
    )
    .unwrap();
    let p = std::path::PathBuf::from(v["path"].as_str().unwrap());
    assert!(p.starts_with(a.dir.path().join("data").join("exports")));
    let j: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(j["origin"], "fixture");
    let e = privacy(
        &a.win,
        "export",
        json!({ "example": true, "path": p, "format": "json" }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().starts_with("file exists already"));
    let e = privacy(&a.win, "bogus", json!({})).unwrap_err();
    assert_eq!(e, json!("unknown command: bogus"));
}

#[test]
fn change_commands_through_ipc_without_writing() {
    let a = app();
    let l = privacy(&a.win, "change_list", json!({ "lang": "en" })).unwrap();
    assert_eq!(l["settings"].as_array().unwrap().len(), 3);
    let j = privacy(&a.win, "change_journal", json!({})).unwrap();
    assert!(std::path::PathBuf::from(j["journal"].as_str().unwrap())
        .starts_with(a.dir.path().join("data").join("changes")));
    assert_eq!(j["entries"].as_array().unwrap().len(), 0);
    let r = privacy(
        &a.win,
        "change_plan",
        json!({ "lang": "en", "setting": "app_launches" }),
    );
    if cfg!(windows) {
        assert_eq!(l["available"], true);
        assert!(r.unwrap()["plan_id"]
            .as_str()
            .unwrap()
            .starts_with("app_launches-"));
    } else {
        assert_eq!(l["available"], false);
        assert!(r
            .unwrap_err()
            .as_str()
            .unwrap()
            .starts_with("Changes are not available on this system"));
    }
}
