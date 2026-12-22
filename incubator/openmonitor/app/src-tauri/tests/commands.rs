use openmonitor_app_lib::{with_commands, Ctx};
use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::webview::InvokeRequest;
use tauri::{App, WebviewWindow, WebviewWindowBuilder};

#[cfg(windows)]
const ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "tauri://localhost";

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

fn app(ctx: Ctx) -> (App<MockRuntime>, WebviewWindow<MockRuntime>) {
    let app = with_commands(mock_builder())
        .manage(ctx)
        .build(mock_context(noop_assets()))
        .unwrap();
    let w = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    (app, w)
}

#[test]
fn sampling_starts_delivers_and_stops() {
    let (_app, w) = app(Ctx::default());
    assert_eq!(
        call(&w, "samples", json!({"since": -1})).unwrap(),
        json!([])
    );
    assert_eq!(call(&w, "start", json!({"interval_ms": 10})).unwrap(), 250);
    let started = std::time::Instant::now();
    let s = loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let s = call(&w, "samples", json!({"since": -1})).unwrap();
        if s.as_array().unwrap().len() >= 2 || started.elapsed().as_secs() >= 15 {
            break s;
        }
    };
    let n = s.as_array().unwrap().len();
    let most = started.elapsed().as_millis() as usize / 250 + 2;
    assert!((2..=most).contains(&n), "{n} samples, at most {most}");
    assert!(s[0]["mem_total"].as_u64().unwrap() > 0);
    assert!(["available", "unavailable"].contains(&s[0]["gpu"]["state"].as_str().unwrap()));
    let last = s[n - 1]["at_ms"].as_i64().unwrap();
    assert_eq!(
        call(&w, "samples", json!({"since": last})).unwrap(),
        json!([])
    );
    call(&w, "stop", json!({})).unwrap();
    let before = call(&w, "samples", json!({"since": -1}))
        .unwrap()
        .as_array()
        .unwrap()
        .len();
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(
        call(&w, "samples", json!({"since": -1}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        before
    );
}

#[test]
fn alerts_processes_recording_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let (_app, w) = app(Ctx::new(Some(dir.path().to_path_buf())));
    let info = call(&w, "info", json!({})).unwrap();
    assert!(info["cpu"]["logical_cores"].as_u64().unwrap() >= 1);
    let rules = call(&w, "alerts_get", json!({})).unwrap();
    assert_eq!(rules.as_array().unwrap().len(), 4);
    let one = json!([{"id": 1, "metric": "cpu", "threshold": -1.0, "seconds": 0, "enabled": true}]);
    assert_eq!(call(&w, "alerts_set", json!({"rules": one})).unwrap(), one);
    assert!(dir.path().join("alerts.json").exists());
    assert!(call(&w, "alerts_set", json!({"rules": [one[0], one[0]]})).is_err());
    let rec = call(&w, "record_start", json!({"max_mb": 1})).unwrap();
    assert_eq!(rec["active"], true);
    call(
        &w,
        "set_processes",
        json!({"enabled": true, "interval_ms": 500}),
    )
    .unwrap();
    call(&w, "start", json!({"interval_ms": 250, "gpu": false})).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1300));
    let ev = call(&w, "alert_events", json!({"since": 0})).unwrap();
    assert_eq!(ev.as_array().unwrap().len(), 1, "{ev}");
    assert_eq!(ev[0]["metric"], "cpu");
    let p = call(
        &w,
        "processes",
        json!({"sort": "pid", "desc": false, "limit": 3}),
    )
    .unwrap();
    let rows = p["rows"].as_array().unwrap();
    assert!(!rows.is_empty() && rows.len() <= 3);
    assert!(rows[0]["pid"].as_u64() <= rows[rows.len() - 1]["pid"].as_u64());
    let since = p["unix_ms"].clone();
    let same = call(&w, "processes", json!({"sort": "pid", "since": since})).unwrap();
    if same["unix_ms"] == since {
        assert_eq!(same["unchanged"], true);
        assert!(same["rows"].as_array().unwrap().is_empty());
        assert!(same.to_string().len() < 160, "{same}");
    }
    let full = call(&w, "processes", json!({"sort": "pid", "since": 0})).unwrap();
    assert_eq!(full["unchanged"], false);
    assert!(!full["rows"].as_array().unwrap().is_empty());
    call(&w, "stop", json!({})).unwrap();
    call(&w, "set_processes", json!({"enabled": false})).unwrap();
    let st = call(&w, "stats", json!({"window_ms": 60000})).unwrap();
    assert_eq!(st[0]["key"], "cpu");
    let rec = call(&w, "record_stop", json!({})).unwrap();
    assert_eq!(rec["active"], false);
    assert!(rec["rows"].as_u64().unwrap() >= 2);
    assert_eq!(call(&w, "record_status", json!({})).unwrap(), rec);
    let csv = call(&w, "export_csv", json!({})).unwrap();
    assert!(csv.as_str().unwrap().starts_with("time_ms,cpu_percent,"));
    call(&w, "alerts_clear", json!({})).unwrap();
    assert_eq!(
        call(&w, "alert_events", json!({"since": 0})).unwrap(),
        json!([])
    );
}

#[test]
fn history_size_hidden_window_and_tray_settings() {
    let (_app, w) = app(Ctx::default());
    let h = call(&w, "set_history", json!({"samples": 600})).unwrap();
    assert_eq!(h["cap"], 600);
    assert_eq!(
        call(&w, "set_history", json!({"samples": 5})).unwrap()["cap"],
        60
    );
    assert_eq!(call(&w, "history_info", json!({})).unwrap()["cap"], 60);
    call(&w, "start", json!({"interval_ms": 1000, "gpu": false})).unwrap();
    let t = call(&w, "set_hidden", json!({"hidden": true})).unwrap();
    assert_eq!(t["background"], true);
    assert_eq!(t["sample_ms"], 5000);
    assert_eq!(t["hidden"], json!(["page"]));
    let t = call(&w, "set_hidden", json!({"hidden": false})).unwrap();
    assert_eq!(t["background"], false);
    assert_eq!(t["sample_ms"], 1000);
    assert_eq!(call(&w, "throttle", json!({})).unwrap(), t);
    let tray = call(
        &w,
        "set_tray",
        json!({"enabled": false, "close_to_tray": true}),
    )
    .unwrap();
    assert_eq!(
        tray,
        json!({"tray": false, "close_to_tray": false, "error": null})
    );
    call(&w, "stop", json!({})).unwrap();
}

#[test]
fn process_details_and_end_through_tauri_ipc() {
    let (_app, w) = app(Ctx::default());
    let mut child = std::process::Command::new(if cfg!(windows) { "ping" } else { "sleep" })
        .args(if cfg!(windows) {
            &["-n", "60", "127.0.0.1"][..]
        } else {
            &["60"][..]
        })
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let d = call(&w, "process_details", json!({"pid": pid})).unwrap();
    assert_eq!((&d["pid"], &d["blocked"]), (&json!(pid), &Value::Null));
    let force = !d["polite"].as_bool().unwrap();
    let r = call(
        &w,
        "end_process",
        json!({"pid": pid, "key": "x", "force": force}),
    )
    .unwrap();
    assert_eq!(r["state"], "gone");
    assert!(child.try_wait().unwrap().is_none());
    let r = call(
        &w,
        "end_process",
        json!({"pid": pid, "key": d["key"], "force": force}),
    )
    .unwrap();
    assert_eq!(r["state"], "ended", "{r}");
    child.wait().unwrap();
    assert_eq!(
        call(&w, "process_details", json!({"pid": pid})).unwrap(),
        Value::Null
    );
    let me = std::process::id();
    let r = call(
        &w,
        "end_process",
        json!({"pid": me, "key": "x", "force": force}),
    )
    .unwrap();
    assert_eq!(r["reason"]["code"], "proc.own", "{r}");
    assert!(call(&w, "end_process", json!({"pid": pid})).is_err());
}

#[test]
fn notifications_are_on_by_default_and_can_be_switched_off() {
    let (_app, w) = app(Ctx::default());
    let n = call(&w, "set_notify", json!({"enabled": true, "lang": "de"})).unwrap();
    assert_eq!(n, json!({"enabled": true, "lang": "de"}));
    let n = call(&w, "set_notify", json!({"enabled": false})).unwrap();
    assert_eq!(n, json!({"enabled": false, "lang": "de"}));
}
