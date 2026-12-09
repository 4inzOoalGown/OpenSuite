use opendriver_app_lib::{with_commands, Ctx};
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

fn driver(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    invoke(w, "driver", json!({ "cmd": cmd, "args": args }))
}

#[test]
fn example_inventory_through_ipc() {
    let a = app();
    let v = driver(
        &a.win,
        "inventory",
        json!({ "example": true, "lang": "de" }),
    )
    .unwrap();
    assert_eq!(v["origin"], "fixture");
    assert_eq!(v["platform"], "windows");
    let devices = v["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 25);
    let p = devices.iter().find(|d| d["problem"]["code"] == 10).unwrap();
    assert_eq!(
        p["problem"]["meaning"],
        "Das Gerät kann nicht gestartet werden."
    );
}

#[test]
fn live_inventory_through_ipc() {
    let a = app();
    let v = driver(&a.win, "inventory", json!({ "lang": "en" })).unwrap();
    assert_eq!(v["origin"], "live");
    assert!(v["read_only"]
        .as_str()
        .unwrap()
        .contains("does not install, update, replace or download drivers"));
    if cfg!(windows) {
        assert_eq!(v["platform"], "windows");
    }
    if cfg!(target_os = "linux") {
        assert_eq!(v["platform"], "linux");
    }
}

#[test]
fn export_writes_into_the_data_folder() {
    let a = app();
    let v = driver(
        &a.win,
        "export",
        json!({ "example": true, "format": "csv" }),
    )
    .unwrap();
    let p = std::path::PathBuf::from(v["path"].as_str().unwrap());
    assert!(p.starts_with(a.dir.path().join("data").join("exports")));
    let csv = std::fs::read_to_string(&p).unwrap();
    assert_eq!(csv.lines().count(), 26);
    let e = driver(
        &a.win,
        "export",
        json!({ "example": true, "path": p, "format": "csv" }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().starts_with("file exists already"));
    let e = driver(&a.win, "bogus", json!({})).unwrap_err();
    assert_eq!(e, json!("unknown command: bogus"));
}
