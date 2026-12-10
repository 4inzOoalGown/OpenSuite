use opennet_app_lib::{with_commands, Ctx};
use opennet_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::net::TcpListener;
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
    let host = Host::new(dir.path().join("data"), Wait::Background);
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(host));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    let app = App { dir, _app: a, win };
    call(
        &app.win,
        "limits_save",
        json!({ "limits": { "rate": 10, "concurrency": 4, "host_interval_ms": 250, "timeout_ms": 1000 } }),
    )
    .unwrap();
    app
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
fn probes_are_refused_until_the_scope_is_confirmed_and_outside_it() {
    let a = app();
    let w = &a.win;
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let info = call(w, "info", json!({})).unwrap();
    assert_eq!(info["scope_confirmed"], false);
    assert_eq!(
        err_code(
            call(
                w,
                "check",
                json!({ "address": "127.0.0.1", "ports": [port] })
            )
            .unwrap_err()
        ),
        "scope_unconfirmed"
    );
    call(
        w,
        "scope_save",
        json!({ "entries": [{ "net": "127.0.0.1", "label": "loopback", "public": false }], "confirm": true }),
    )
    .unwrap();
    assert_eq!(
        err_code(
            call(
                w,
                "check",
                json!({ "address": "127.0.0.2", "ports": [port] })
            )
            .unwrap_err()
        ),
        "out_of_scope"
    );
    assert_eq!(
        err_code(call(w, "trace", json!({ "address": "8.8.8.8" })).unwrap_err()),
        "out_of_scope"
    );
    assert_eq!(
        err_code(
            call(
                w,
                "dns_query",
                json!({ "server": "9.9.9.9", "name": "example.org" })
            )
            .unwrap_err()
        ),
        "out_of_scope"
    );
    assert_eq!(
        err_code(
            call(
                w,
                "scope_save",
                json!({ "entries": [{ "net": "8.8.8.0/24", "label": "", "public": true }], "confirm": true })
            )
            .unwrap_err()
        ),
        "public_range"
    );
    assert_eq!(call(w, "info", json!({})).unwrap()["issued"], 0);
    let r = call(
        w,
        "check",
        json!({ "address": "127.0.0.1", "ports": [port] }),
    )
    .unwrap();
    assert_eq!(r["up"], true);
    assert!(r["method"].as_str().unwrap().contains("tcp"));
    assert!(
        call(w, "info", json!({})).unwrap()["issued"]
            .as_u64()
            .unwrap()
            >= 1
    );
}

#[test]
fn targets_history_limits_and_report_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    call(
        w,
        "scope_save",
        json!({ "entries": [{ "net": "127.0.0.0/8", "label": "loopback", "public": false }], "confirm": true }),
    )
    .unwrap();
    let t = call(
        w,
        "target_save",
        json!({ "target": { "name": "Local service", "address": "127.0.0.1", "ports": [port], "monitor": true, "interval_s": 60, "notes": "" } }),
    )
    .unwrap();
    let id = t["id"].as_i64().unwrap();
    let tcp_ok = |c: &Value| {
        c["probes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["method"] == "tcp")
            .unwrap()["ok"]
            .clone()
    };
    let icmp_ok = |c: &Value| {
        c["probes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["method"] == "icmp" && p["ok"] == true)
    };
    let first = call(w, "check", json!({ "id": id })).unwrap();
    assert_eq!(tcp_ok(&first), true);
    assert_eq!(first["up"], true);
    drop(l);
    let second = call(w, "check", json!({ "id": id })).unwrap();
    assert_eq!(tcp_ok(&second), false);
    assert_eq!(second["up"], icmp_ok(&second));
    let h = call(w, "history", json!({ "id": id, "range": "1h" })).unwrap();
    assert_eq!(h["availability"]["checks"], 2);
    assert_eq!(
        h["availability"]["up"],
        if icmp_ok(&second) { 2 } else { 1 }
    );
    assert_eq!(
        err_code(
            call(
                w,
                "limits_save",
                json!({ "limits": { "rate": 50, "concurrency": 2, "host_interval_ms": 1000, "timeout_ms": 2000 } })
            )
            .unwrap_err()
        ),
        "limit_range"
    );
    assert_eq!(call(w, "limits", json!({})).unwrap()["limits"]["rate"], 10);
    let out = a.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let e = call(w, "report_export", json!({ "dir": out, "range": "24h" })).unwrap();
    let md = std::fs::read_to_string(e["markdown"].as_str().unwrap()).unwrap();
    assert!(md.contains("Local service"));
    let topo = call(w, "topology", json!({})).unwrap();
    assert_eq!(topo["inferred"], true);
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}
