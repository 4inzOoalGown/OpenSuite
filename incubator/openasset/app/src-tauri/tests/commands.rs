use openasset_app_lib::{with_commands, Ctx};
use openasset_core::service::{Host, Wait};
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
    let host = Host::new(dir.path().join("data"), Wait::Background);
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

fn wait_scan(w: &WebviewWindow<MockRuntime>) -> Value {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let s = call(w, "scan_status", json!({})).unwrap();
        if s["progress"]["running"] == false {
            return s;
        }
        assert!(std::time::Instant::now() < end, "scan did not finish");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn background_indexing_search_and_tags_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let lib = a.dir.path().join("lib");
    std::fs::create_dir_all(lib.join("models")).unwrap();
    let stl = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
    std::fs::write(lib.join("models/tri.stl"), stl).unwrap();
    std::fs::write(lib.join("models/tri2.stl"), stl).unwrap();
    std::fs::write(lib.join("models/bad.stl"), "nonsense").unwrap();
    let info = call(w, "info", json!({})).unwrap();
    assert_eq!(info["fts5"], true);
    let r = call(
        w,
        "add_library",
        json!({ "path": lib.display().to_string() }),
    )
    .unwrap();
    assert!(r["id"].is_i64());
    let s = call(w, "scan_start", json!({})).unwrap();
    assert_eq!(s["progress"]["running"], true);
    let s = wait_scan(w);
    assert_eq!(s["progress"]["state"], "done");
    assert_eq!(s["last"][0]["files"], 3);
    let p = call(w, "search", json!({ "query": { "q": "tri" } })).unwrap();
    assert_eq!(p["total"], 2);
    let id = p["items"][0]["id"].clone();
    call(w, "set_tags", json!({ "ids": [id], "add": ["Prop"] })).unwrap();
    let p = call(w, "search", json!({ "query": { "q": "tag:prop" } })).unwrap();
    assert_eq!(p["total"], 1);
    let d = call(w, "duplicates", json!({})).unwrap();
    assert_eq!(d[0]["count"], 2);
    let t = call(w, "thumbs", json!({ "ids": [id] })).unwrap();
    assert!(t[id.to_string()]["data"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    let bad = call(w, "search", json!({ "query": { "q": "bad" } })).unwrap();
    assert_eq!(bad["items"][0]["status"], "error");
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
    assert_eq!(
        err_code(call(w, "add_library", json!({ "path": "x" })).unwrap_err()),
        "not_absolute"
    );
    assert_eq!(
        std::fs::read_to_string(lib.join("models/tri.stl")).unwrap(),
        stl
    );
}
