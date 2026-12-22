use openclean_app_lib::{with_commands, Ctx};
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

struct Fx {
    _dir: tempfile::TempDir,
    files: PathBuf,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    for n in ["a", "b", "c"] {
        std::fs::create_dir_all(files.join(n)).unwrap();
        std::fs::write(files.join(n).join("setup.exe"), vec![7u8; 300_000]).unwrap();
    }
    let app = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    app.manage(Ctx::new(dir.path().join("data")));
    let win = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    Fx {
        _dir: dir,
        files,
        _app: app,
        win,
    }
}

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, body: Value) -> Result<Value, Value> {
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

fn options(fx: &Fx) -> Value {
    json!({"temp": false, "cache": false, "temp_dirs": [], "cache_dirs": [], "dupe_roots": [fx.files], "dupe_min": 1, "large_roots": [], "large_min": 1 << 30, "temp_min_age_days": 2, "excludes": []})
}

#[test]
fn analyse_clean_restore_purge() {
    let fx = fixture();
    let w = &fx.win;
    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(st["analysis"], Value::Null);
    assert_eq!(st["batches"], json!([]));

    let a = call(w, "analyze", json!({"options": options(&fx)})).unwrap();
    assert_eq!(a["groups"][0]["items"].as_array().unwrap().len(), 3);
    let id = a["id"].as_str().unwrap();
    let ids: Vec<u64> = a["groups"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();

    let e = call(w, "clean", json!({"analysis": id, "items": ids})).unwrap_err();
    assert!(e.as_str().unwrap().contains("keep at least one"), "{e}");
    let e = call(w, "clean", json!({"analysis": "old", "items": [ids[0]]})).unwrap_err();
    assert!(e.as_str().unwrap().contains("analyse again"), "{e}");

    let r = call(w, "clean", json!({"analysis": id, "items": &ids[1..]})).unwrap();
    assert_eq!(r["moved"], 2);
    assert_eq!(r["bytes"], 600_000);
    let left = ["a", "b", "c"]
        .iter()
        .filter(|n| fx.files.join(n).join("setup.exe").exists())
        .count();
    assert_eq!(left, 1);

    let st = call(w, "get_status", json!({})).unwrap();
    let batch = st["batches"][0]["id"].as_str().unwrap().to_string();
    let r = call(w, "restore", json!({"batch": batch})).unwrap();
    assert_eq!(r["moved"], 2);
    let left = ["a", "b", "c"]
        .iter()
        .filter(|n| fx.files.join(n).join("setup.exe").exists())
        .count();
    assert_eq!(left, 3);

    let a = call(w, "analyze", json!({"options": options(&fx)})).unwrap();
    let first = a["groups"][0]["items"][0].as_u64().unwrap();
    let r = call(
        w,
        "clean",
        json!({"analysis": a["id"], "items": [first], "confirm": {"network": false}}),
    )
    .unwrap();
    let v = call(w, "verify", json!({"batch": r["batch"]})).unwrap();
    assert_eq!(
        (v["checked"].as_u64(), v["ok"].as_u64()),
        (Some(1), Some(1)),
        "{v}"
    );
    let e = call(w, "rollback_restore", json!({"batch": r["batch"]})).unwrap_err();
    assert!(
        e.as_str().unwrap().contains("no interrupted restore"),
        "{e}"
    );
    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(st["interrupted"], json!([]));
    let n = call(
        w,
        "purge",
        json!({"batch": r["batch"], "even_if_changed": false}),
    )
    .unwrap();
    assert_eq!(n["bytes"], 300_000);
    assert_eq!(n["verified"], 1);
    let st = call(w, "get_status", json!({})).unwrap();
    let actions: Vec<&str> = st["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["clean", "restore", "clean", "purge"]);
}

#[test]
fn reveal_only_accepts_analysed_paths() {
    let fx = fixture();
    let e = call(&fx.win, "reveal_path", json!({"path": "/etc/passwd"})).unwrap_err();
    assert!(e.as_str().unwrap().contains("not part of the analysis"));
    let e = call(&fx.win, "restore", json!({"batch": "../../x"})).unwrap_err();
    assert!(e.as_str().unwrap().contains("invalid"), "{e}");
}

#[test]
fn stale_cancel_does_not_stop_the_next_analysis() {
    let fx = fixture();
    call(&fx.win, "cancel", json!({})).unwrap();
    let a = call(&fx.win, "analyze", json!({"options": options(&fx)})).unwrap();
    assert_eq!(a["items"].as_array().unwrap().len(), 3);
}

#[test]
fn a_quarantine_limit_is_saved_and_refuses_a_clean() {
    let fx = fixture();
    let w = &fx.win;
    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(st["quarantine"]["items"], 0);
    assert_eq!(st["settings"]["quarantine_limit"], Value::Null);
    let u = call(
        w,
        "set_settings",
        json!({"settings": {"quarantine_limit": 100_000, "free_margin": 0}}),
    )
    .unwrap();
    assert_eq!(u["limit"], 100_000);
    let a = call(w, "analyze", json!({"options": options(&fx)})).unwrap();
    let first = a["groups"][0]["items"][0].as_u64().unwrap();
    let e = call(w, "clean", json!({"analysis": a["id"], "items": [first]})).unwrap_err();
    assert!(e.as_str().unwrap().contains("limit"), "{e}");
    assert_eq!(
        ["a", "b", "c"]
            .iter()
            .filter(|n| fx.files.join(n).join("setup.exe").exists())
            .count(),
        3
    );
    call(
        w,
        "set_settings",
        json!({"settings": {"quarantine_limit": null, "free_margin": 0}}),
    )
    .unwrap();
    let r = call(w, "clean", json!({"analysis": a["id"], "items": [first]})).unwrap();
    assert_eq!(r["moved"], 1);
    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(st["quarantine"]["items"], 1);
    assert_eq!(st["quarantine"]["bytes"], 300_000);
}

#[test]
fn disk_usage_is_measured_with_progress_and_selects_nothing() {
    use std::sync::{Arc, Mutex};
    use tauri::Listener;
    let fx = fixture();
    let w = &fx.win;
    assert_eq!(call(w, "disk_status", json!({})).unwrap(), Value::Null);
    let seen = Arc::new(Mutex::new(vec![]));
    let sink = seen.clone();
    w.listen_any("progress", move |e| {
        let v: Value = serde_json::from_str(e.payload()).unwrap();
        sink.lock().unwrap().push(v);
    });
    call(w, "cancel", json!({})).unwrap();
    let d = call(w, "disk_scan", json!({"root": fx.files})).unwrap();
    assert_eq!(
        (d["bytes"].as_u64(), d["files"].as_u64()),
        (Some(900_000), Some(3))
    );
    let last = seen.lock().unwrap().last().cloned().unwrap();
    assert_eq!(last, json!({"phase": "disk", "count": 3, "bytes": 900_000}));
    let l = call(w, "disk_level", json!({"scan": d["id"], "folder": 0})).unwrap();
    assert_eq!(l["entries"].as_array().unwrap().len(), 3);
    let e = call(w, "disk_level", json!({"scan": "old", "folder": 0})).unwrap_err();
    assert!(e.as_str().unwrap().contains("measure again"), "{e}");
    assert_eq!(call(w, "disk_status", json!({})).unwrap(), d);

    let e = call(w, "clean", json!({"analysis": d["id"], "items": [0, 1]})).unwrap_err();
    assert!(e.as_str().unwrap().contains("no analysis yet"), "{e}");
    let e = call(w, "reveal_path", json!({"path": "/etc/passwd"})).unwrap_err();
    assert!(
        e.as_str().unwrap().contains("not part of the analysis"),
        "{e}"
    );
    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(
        (&st["analysis"], &st["batches"]),
        (&Value::Null, &json!([]))
    );
    assert!(fx.files.join("a/setup.exe").exists());
}
