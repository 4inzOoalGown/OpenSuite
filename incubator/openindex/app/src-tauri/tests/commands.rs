use openindex_app_lib::{with_commands, Ctx};
use openindex_core::service::{Host, Wait};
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
    let docs = dir.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(
        docs.join("plan.md"),
        "# Plan\n\nThe roof repair is scheduled for March.\n",
    )
    .unwrap();
    std::fs::write(
        docs.join("notes.txt"),
        "Water the tomatoes every evening.\n",
    )
    .unwrap();
    let host = Host::system(dir.path().join("data"), Wait::Background);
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

fn wait_finished(w: &WebviewWindow<MockRuntime>) -> Value {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let s = call(w, "index_status", json!({})).unwrap();
        if s["running"] == false && s["state"] != "starting" {
            return s;
        }
        assert!(
            std::time::Instant::now() < end,
            "indexing did not finish: {s}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn background_indexing_search_and_preview_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let f = call(
        w,
        "add_folder",
        json!({ "path": a.dir.path().join("docs") }),
    )
    .unwrap();
    assert_eq!(f["id"], 1);
    let s = call(w, "index_start", json!({})).unwrap();
    assert_eq!(s["running"], true);
    let s = wait_finished(w);
    assert_eq!(s["state"], "finished");
    assert_eq!(s["added"], 2);
    let r = call(w, "search", json!({ "q": "roof", "mode": "hybrid" })).unwrap();
    assert_eq!(r["results"][0]["doc"]["rel"], "plan.md");
    let p = &r["results"][0]["passages"][0];
    let v = call(
        w,
        "preview",
        json!({ "doc": r["results"][0]["doc"]["id"], "chunk": p["chunk"] }),
    )
    .unwrap();
    assert!(v["text"].as_str().unwrap().contains("roof repair"));
    let folders = call(w, "folders", json!({})).unwrap();
    assert_eq!(folders[0]["counts"]["indexed"], 2);
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}

#[test]
fn ask_is_extractive_and_generation_is_off_by_default() {
    let a = app();
    let w = &a.win;
    call(
        w,
        "add_folder",
        json!({ "path": a.dir.path().join("docs") }),
    )
    .unwrap();
    call(w, "index_start", json!({})).unwrap();
    wait_finished(w);
    let r = call(w, "ask", json!({ "question": "When is the roof repair?" })).unwrap();
    assert!(r["extract"][0]["text"].as_str().unwrap().contains("March"));
    assert!(r["generated"].is_null());
    assert_eq!(
        err_code(call(w, "ask", json!({ "question": "roof?", "generate": true })).unwrap_err()),
        "generation_disabled"
    );
    let s = call(w, "settings", json!({})).unwrap();
    assert_eq!(s["generation"]["enabled"], false);
    let r = call(w, "remove_folder", json!({ "id": 1 })).unwrap();
    assert_eq!(r["documents"], 2);
    let r = call(w, "search", json!({ "q": "roof" })).unwrap();
    assert_eq!(r["results"], json!([]));
}
