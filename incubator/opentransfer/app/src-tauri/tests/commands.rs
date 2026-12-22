use opentransfer_app_lib::{with_commands, Ctx};
use opentransfer_core::service::Host;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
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
    peer: Host,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
    opened: Arc<Mutex<Vec<String>>>,
}

fn settings(name: &str, down: &std::path::Path) -> Value {
    json!({ "settings": { "device_name": name, "download_dir": down, "listen_addr": "127.0.0.1", "port": 0, "discovery": false } })
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path().join("app")).unwrap();
    let peer = Host::open(dir.path().join("peer")).unwrap();
    peer.run(
        "save_settings",
        &settings("CLI peer", &dir.path().join("peer-down")),
    )
    .unwrap();
    peer.run("set_receive", &json!({ "enabled": true }))
        .unwrap();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let opened: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = opened.clone();
    a.manage(Ctx::new(host).with_opener(move |u| {
        log.lock().unwrap().push(u.into());
        Ok(())
    }));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        dir,
        peer,
        _app: a,
        win,
        opened,
    }
}

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    invoke(w, "call", json!({ "cmd": cmd, "args": args }))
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

fn ok(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Value {
    call(w, cmd, args).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn err_code(e: Value) -> String {
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn pairing_and_receiving_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let down = a.dir.path().join("app-down");
    ok(w, "save_settings", settings("Desktop", &down));
    let st = ok(w, "set_receive", json!({ "enabled": true }));
    assert!(st["listening"].as_str().unwrap().starts_with("127.0.0.1:"));
    let code = ok(w, "invite_start", json!({ "address": "127.0.0.1" }))["code"].clone();
    let pid = a.peer.run("pair", &json!({ "code": code })).unwrap()["id"].clone();
    let p = until("app pairing confirm", || {
        let s = ok(w, "state", json!({}));
        (s["pairings"][0]["status"] == "confirm").then(|| s["pairings"][0].clone())
    });
    assert_eq!(p["peer_name"], "CLI peer");
    let peer_sas = a.peer.run("state", &json!({})).unwrap()["pairings"][0]["sas"].clone();
    assert_eq!(p["sas"], peer_sas);
    ok(w, "pair_decide", json!({ "id": p["id"], "accept": true }));
    a.peer
        .run("pair_decide", &json!({ "id": pid, "accept": true }))
        .unwrap();
    until("paired", || {
        (ok(w, "peers", json!({})).as_array().unwrap().len() == 1).then_some(())
    });

    let src = a.dir.path().join("note.txt");
    std::fs::write(&src, "synthetic test content\n").unwrap();
    let app_fp = ok(w, "info", json!({}))["fingerprint"].clone();
    let id = a
        .peer
        .run("send", &json!({ "fingerprint": app_fp, "paths": [src] }))
        .unwrap()["id"]
        .clone();
    let offer = until("offer in app", || {
        let s = ok(w, "state", json!({}));
        s["offers"].as_array().unwrap().first().cloned()
    });
    assert_eq!(offer["peer_name"], "CLI peer");
    assert_eq!(offer["files"][0]["path"], "note.txt");
    assert!(!down.join("note.txt").exists());
    ok(
        w,
        "offer_decide",
        json!({ "id": offer["id"], "accept": true }),
    );
    let t = until("history", || {
        ok(w, "history", json!({}))
            .as_array()
            .unwrap()
            .first()
            .cloned()
            .filter(|t| t["status"] != "running")
    });
    assert_eq!(t["status"], "completed");
    assert_eq!(
        std::fs::read_to_string(down.join("note.txt")).unwrap(),
        "synthetic test content\n"
    );
    let sent = until("peer history", || {
        a.peer
            .run("history", &json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .cloned()
    });
    assert_eq!(sent["checksum"], t["checksum"]);
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}

#[test]
fn declined_offer_writes_nothing_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let down = a.dir.path().join("app-down");
    ok(w, "save_settings", settings("Desktop", &down));
    ok(w, "set_receive", json!({ "enabled": true }));
    let code = ok(w, "invite_start", json!({ "address": "127.0.0.1" }))["code"].clone();
    let pid = a.peer.run("pair", &json!({ "code": code })).unwrap()["id"].clone();
    let p = until("confirm", || {
        let s = ok(w, "state", json!({}));
        (s["pairings"][0]["status"] == "confirm").then(|| s["pairings"][0].clone())
    });
    ok(w, "pair_decide", json!({ "id": p["id"], "accept": true }));
    a.peer
        .run("pair_decide", &json!({ "id": pid, "accept": true }))
        .unwrap();
    until("paired", || {
        (ok(w, "peers", json!({})).as_array().unwrap().len() == 1).then_some(())
    });
    let src = a.dir.path().join("x.bin");
    std::fs::write(&src, [1u8; 1000]).unwrap();
    let app_fp = ok(w, "info", json!({}))["fingerprint"].clone();
    a.peer
        .run("send", &json!({ "fingerprint": app_fp, "paths": [src] }))
        .unwrap();
    let offer = until("offer", || {
        ok(w, "state", json!({}))["offers"]
            .as_array()
            .unwrap()
            .first()
            .cloned()
    });
    ok(
        w,
        "offer_decide",
        json!({ "id": offer["id"], "accept": false }),
    );
    let t = until("history", || {
        ok(w, "history", json!({}))
            .as_array()
            .unwrap()
            .first()
            .cloned()
    });
    assert_eq!(t["status"], "declined");
    assert!(!down.join("x.bin").exists());
}

#[test]
fn only_received_web_addresses_can_be_opened() {
    let a = app();
    let w = &a.win;
    ok(
        w,
        "save_settings",
        settings("Desktop", &a.dir.path().join("app-down")),
    );
    ok(w, "set_receive", json!({ "enabled": true }));
    let code = ok(w, "invite_start", json!({ "address": "127.0.0.1" }))["code"].clone();
    let pid = a.peer.run("pair", &json!({ "code": code })).unwrap()["id"].clone();
    let p = until("confirm", || {
        let s = ok(w, "state", json!({}));
        (s["pairings"][0]["status"] == "confirm").then(|| s["pairings"][0].clone())
    });
    ok(w, "pair_decide", json!({ "id": p["id"], "accept": true }));
    a.peer
        .run("pair_decide", &json!({ "id": pid, "accept": true }))
        .unwrap();
    until("paired", || {
        (ok(w, "peers", json!({})).as_array().unwrap().len() == 1).then_some(())
    });
    let app_fp = ok(w, "info", json!({}))["fingerprint"].clone();
    let receive = |text: &str| {
        a.peer
            .run("send_text", &json!({ "fingerprint": app_fp, "text": text }))
            .unwrap();
        let offer = until("offer", || {
            ok(w, "state", json!({}))["offers"]
                .as_array()
                .unwrap()
                .first()
                .cloned()
        });
        assert_eq!(offer["kind"], "text");
        let id = json!({ "id": offer["id"] });
        assert_eq!(
            err_code(invoke(w, "open_link", id.clone()).unwrap_err()),
            "text_gone"
        );
        ok(
            w,
            "offer_decide",
            json!({ "id": offer["id"], "accept": true }),
        );
        until("text", || call(w, "text", id.clone()).ok());
        id
    };
    let link = receive("https://b\u{fc}cher.example/?q=1&x=\"y\"\n");
    assert!(a.opened.lock().unwrap().is_empty());
    invoke(w, "open_link", link).unwrap();
    assert_eq!(
        *a.opened.lock().unwrap(),
        ["https://xn--bcher-kva.example/?q=1&x=%22y%22"]
    );
    for t in ["file:///etc/passwd", "javascript:alert(1)", "just words"] {
        let id = receive(t);
        assert_eq!(err_code(invoke(w, "open_link", id).unwrap_err()), "no_link");
    }
    assert_eq!(a.opened.lock().unwrap().len(), 1);
}
