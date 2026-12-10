use openphoto_app_lib::{with_commands, Ctx};
use openphoto_core::service::Host;
use openphoto_core::synth;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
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
    app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    synth::fixtures(&dir.path().join("photos")).unwrap();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(Host::new(dir.path().join("data"))));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App { dir, app: a, win }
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

fn import(a: &App) -> Value {
    let path = a.dir.path().join("photos");
    call(
        &a.win,
        "import",
        json!({ "path": path, "recursive": true, "job": "imp" }),
    )
    .unwrap()
}

fn id_of(a: &App, name: &str) -> i64 {
    let list = call(&a.win, "photos", json!({ "filter": {} })).unwrap();
    list.as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap()["id"]
        .as_i64()
        .unwrap()
}

#[test]
fn import_reports_and_emits_progress_through_tauri_ipc() {
    let a = app();
    let events = Arc::new(AtomicUsize::new(0));
    let n = events.clone();
    a.app.listen_any("progress", move |_| {
        n.fetch_add(1, Ordering::SeqCst);
    });
    let r = import(&a);
    let raw = call(&a.win, "info", json!({})).unwrap()["raw_decoder"].is_string();
    assert_eq!(
        r["added"].as_array().unwrap().len(),
        if raw { 5 } else { 4 }
    );
    assert_eq!(r["unsupported"], 1);
    assert_eq!(
        r["failed"].as_array().unwrap().len(),
        if raw { 1 } else { 2 }
    );
    assert!(events.load(Ordering::SeqCst) > 0);
    let again = import(&a);
    assert_eq!(again["added"], json!([]));
    let lib = call(&a.win, "library", json!({})).unwrap();
    assert_eq!(lib["folders"].as_array().unwrap().len(), 1);
    assert_eq!(
        err_code(call(&a.win, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
    assert_eq!(
        err_code(call(&a.win, "import", json!({ "path": "relative/dir" })).unwrap_err()),
        "not_absolute"
    );
}

#[test]
fn edits_history_and_render_through_tauri_ipc() {
    let a = app();
    import(&a);
    let id = id_of(&a, "patches.png");
    let r0 = call(&a.win, "render", json!({ "id": id, "max": 64 })).unwrap();
    assert_eq!(r0["w"], 64);
    assert!(r0["url"].as_str().unwrap().starts_with("data:image/"));
    let mut edit = call(&a.win, "photo", json!({ "id": id })).unwrap()["edit"].clone();
    edit["exposure"] = json!(1.0);
    let d = call(
        &a.win,
        "save_edit",
        json!({ "id": id, "edit": edit, "label": "exposure" }),
    )
    .unwrap();
    assert_eq!(d["pos"], 1);
    assert_eq!(d["groups"], json!(["exposure"]));
    let r1 = call(&a.win, "render", json!({ "id": id, "max": 64 })).unwrap();
    let mean = |r: &Value| {
        r["histogram"]["l"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, v)| i as f64 * v.as_f64().unwrap())
            .sum::<f64>()
            / r["histogram"]["pixels"].as_f64().unwrap()
    };
    assert!(
        mean(&r1) > mean(&r0) + 20.0,
        "{} vs {}",
        mean(&r1),
        mean(&r0)
    );
    let u = call(&a.win, "undo", json!({ "id": id })).unwrap();
    assert_eq!(u["pos"], 0);
    assert_eq!(u["edit"]["exposure"], 0.0);
    assert_eq!(
        err_code(call(&a.win, "undo", json!({ "id": id })).unwrap_err()),
        "no_step"
    );
    edit["exposure"] = json!(99.0);
    assert_eq!(
        err_code(
            call(
                &a.win,
                "save_edit",
                json!({ "id": id, "edit": edit, "label": "x" })
            )
            .unwrap_err()
        ),
        "out_of_range"
    );
}

#[test]
fn export_never_overwrites_without_consent_through_tauri_ipc() {
    let a = app();
    import(&a);
    let id = id_of(&a, "gradient.jpg");
    let out = a.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let settings = json!({ "dir": out, "format": "png", "bits": 16, "template": "{name}" });
    let r = call(
        &a.win,
        "export",
        json!({ "ids": [id], "settings": settings, "on_conflict": "ask", "job": "e1" }),
    )
    .unwrap();
    assert_eq!(r["written"].as_array().unwrap().len(), 1);
    let f = out.join("gradient.png");
    let first = std::fs::read(&f).unwrap();
    assert_eq!(&first[1..4], b"PNG");
    let e = call(
        &a.win,
        "export",
        json!({ "ids": [id], "settings": settings, "on_conflict": "ask", "job": "e2" }),
    )
    .unwrap_err();
    assert_eq!(err_code(e), "conflicts");
    let r = call(
        &a.win,
        "export",
        json!({ "ids": [id], "settings": settings, "on_conflict": "rename", "job": "e3" }),
    )
    .unwrap();
    assert!(r["written"][0]["path"]
        .as_str()
        .unwrap()
        .ends_with("gradient (2).png"));
    assert_eq!(std::fs::read(&f).unwrap(), first);
    let into_original =
        json!({ "dir": a.dir.path().join("photos"), "format": "jpeg", "template": "{name}" });
    let r = call(
        &a.win,
        "export",
        json!({ "ids": [id], "settings": into_original, "on_conflict": "overwrite", "job": "e4" }),
    )
    .unwrap();
    assert_eq!(r["written"], json!([]));
    assert_eq!(r["skipped"][0]["conflict"], "original");
}
