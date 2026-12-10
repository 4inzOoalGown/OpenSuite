use opensync_app_lib::{with_commands, Ctx};
use opensync_core::service::{Host, Mode};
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
    let host = Host::open(&dir.path().join("data"), Mode::Service).unwrap();
    host.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(host));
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
fn pairing_sharing_and_sync_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let ov = call(w, "overview", json!({})).unwrap();
    assert_eq!(ov["info"]["mode"], "service");
    assert!(ov["info"]["listening"]
        .as_str()
        .unwrap()
        .starts_with("127.0.0.1:"));
    let my_id = ov["info"]["id"].as_str().unwrap().to_string();

    let peer_dir = tempfile::tempdir().unwrap();
    let peer = Host::open(&peer_dir.path().join("data"), Mode::Service).unwrap();
    let peer_addr = peer.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let peer_id = peer.run("info", &json!({})).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    peer.run("device_add", &json!({ "id": my_id, "name": "app" }))
        .unwrap();

    assert_eq!(
        err_code(call(w, "device_add", json!({ "id": "ABC" })).unwrap_err()),
        "bad_device_id"
    );
    call(
        w,
        "device_add",
        json!({ "id": peer_id, "name": "Peer", "address": peer_addr.to_string() }),
    )
    .unwrap();
    let root = a.dir.path().join("docs");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("sub/a.txt"), "synthetic test content").unwrap();
    let r = call(
        w,
        "folder_add",
        json!({ "id": "docs", "label": "Docs", "path": root, "devices": [peer_id] }),
    )
    .unwrap();
    assert_eq!(r["scan"]["files"], 1);

    let s = call(w, "sync", json!({ "device": peer_id })).unwrap();
    assert_eq!(s[0]["ok"], true, "{s}");
    let pend = peer.run("overview", &json!({})).unwrap();
    assert_eq!(pend["pending_folders"][0]["id"], "docs");
    let proot = peer_dir.path().join("docs");
    peer.run(
        "folder_accept",
        &json!({ "id": "docs", "device": my_id, "path": proot, "create": true }),
    )
    .unwrap();
    let s = call(w, "sync", json!({ "device": peer_id })).unwrap();
    assert_eq!(s[0]["ok"], true, "{s}");
    assert_eq!(
        std::fs::read_to_string(proot.join("sub/a.txt")).unwrap(),
        "synthetic test content"
    );

    let files = call(w, "files", json!({ "folder": "docs", "show": "live" })).unwrap();
    assert_eq!(files["files"][0]["path"], "sub/a.txt");
    let v = call(w, "verify", json!({ "folder": "docs" })).unwrap();
    assert_eq!(v["ok"], 1);
    let log = call(w, "log", json!({ "limit": 10 })).unwrap();
    assert_eq!(log.as_array().unwrap().len(), 2);
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}

#[test]
fn settings_and_folder_guard_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    call(
        w,
        "settings_save",
        json!({ "device_name": "Desk", "down_kib": 512, "up_kib": 256 }),
    )
    .unwrap();
    let ov = call(w, "overview", json!({})).unwrap();
    assert_eq!(ov["info"]["name"], "Desk");
    assert_eq!(ov["info"]["limits"]["down_kib"], 512);
    let root = a.dir.path().join("f");
    call(
        w,
        "folder_add",
        json!({ "id": "f", "path": root, "create": true }),
    )
    .unwrap();
    assert_eq!(
        err_code(
            call(
                w,
                "folder_update",
                json!({ "id": "f", "ignore": ["[unclosed"] })
            )
            .unwrap_err()
        ),
        "bad_pattern"
    );
    call(w, "folder_pause", json!({ "id": "f" })).unwrap();
    let ov = call(w, "overview", json!({})).unwrap();
    assert_eq!(ov["folders"][0]["state"], "paused");
    assert_eq!(
        err_code(call(w, "deletions_approve", json!({ "folder": "f" })).unwrap_err()),
        "not_paused"
    );
    call(w, "folder_resume", json!({ "id": "f" })).unwrap();
    std::fs::remove_file(root.join(".opensync").join("folder.json")).unwrap();
    let ov = call(w, "overview", json!({})).unwrap();
    assert_eq!(ov["folders"][0]["state"], "marker_missing");
}
