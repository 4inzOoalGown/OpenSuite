use opendns_app_lib::{with_commands, Ctx};
use opendns_core::config::{self, Config, LocalRecord, RecordType};
use opendns_core::service::Host;
use opendns_core::tls::Roots;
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
    _dir: tempfile::TempDir,
    app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config::default();
    c.listen.port = 0;
    c.upstreams.clear();
    c.records.push(LocalRecord {
        name: "nas.home.arpa".into(),
        rtype: RecordType::A,
        value: "192.168.1.5".into(),
        ttl: 60,
    });
    config::save(dir.path(), &c, None).unwrap();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(Host::new(
        dir.path().to_path_buf(),
        Roots::only(vec![]),
        true,
    )));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        _dir: dir,
        app: a,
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
fn configuration_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let c = call(w, "config", json!({})).unwrap();
    assert_eq!(c["revision"], 1);
    let mut c2 = c.clone();
    c2["groups"] = json!([{ "id": "kids", "name": "Kids", "clients": ["192.168.1.50/32"], "blocking": true, "categories": ["ads"] }]);
    let saved = call(w, "save_config", json!({ "config": c2, "revision": 1 })).unwrap();
    assert_eq!(saved["groups"][0]["categories"], json!(["ads"]));
    assert_eq!(
        err_code(call(w, "save_config", json!({ "config": c2, "revision": 1 })).unwrap_err()),
        "config_changed"
    );
    call(
        w,
        "add_rule",
        json!({ "kind": "block", "rule": "ads.example.test" }),
    )
    .unwrap();
    let e = call(
        w,
        "explain",
        json!({ "name": "x.ads.example.test", "client": "192.168.1.50" }),
    )
    .unwrap();
    assert_eq!(e["group"], "kids");
    assert_eq!(e["decision"]["decision"], "blocked");
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}

#[test]
fn in_process_service_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    assert_eq!(call(w, "status", json!({})).unwrap()["mode"], "stopped");
    let s = call(w, "start", json!({})).unwrap();
    assert!(s["udp"].as_str().unwrap().starts_with("127.0.0.1:"));
    let r = call(w, "lookup", json!({ "name": "nas.home.arpa" })).unwrap();
    assert_eq!(r["answers"][0]["data"], "192.168.1.5");
    assert_eq!(r["authoritative"], true);
    let st = call(w, "status", json!({})).unwrap();
    assert_eq!(st["mode"], "in_process");
    assert_eq!(st["server"]["counters"]["local"], 1);
    call(w, "stop", json!({})).unwrap();
    assert_eq!(call(w, "status", json!({})).unwrap()["mode"], "stopped");
    a.app.state::<Ctx>().host.shutdown();
}
