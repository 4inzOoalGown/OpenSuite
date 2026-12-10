use openocr_app_lib::{with_commands, Ctx};
use openocr_core::service::{Host, Mode};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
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
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/openocr-core/tests/fixtures")
}

fn app(tesseract: Option<PathBuf>) -> App {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path().join("data"), Mode::Background, tesseract).unwrap();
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

fn wait_status(w: &WebviewWindow<MockRuntime>, id: i64, want: &[&str], secs: u64) -> Value {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        let d = call(w, "document", json!({ "id": id })).unwrap();
        if want.contains(&d["doc"]["status"].as_str().unwrap()) {
            return d;
        }
        assert!(Instant::now() < end, "status stayed {}", d["doc"]["status"]);
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn tesseract_installed(a: &App) -> bool {
    let e = call(&a.win, "engine", json!({})).unwrap();
    if e["found"] != true {
        eprintln!("SKIPPED (Tesseract not installed): {}", e["problem"]);
        return false;
    }
    true
}

#[test]
fn missing_engine_is_reported_through_tauri_ipc() {
    let a = app(Some(PathBuf::from("/nonexistent/tesseract")));
    let w = &a.win;
    let info = call(w, "info", json!({})).unwrap();
    assert_eq!(info["background"], true);
    let e = call(w, "engine", json!({})).unwrap();
    assert_eq!(e["found"], false);
    assert_eq!(e["problem"], "configured_missing");
    let f = fixtures().join("en-sans.png");
    let r = call(w, "import", json!({ "paths": [f] })).unwrap();
    let id = r["added"][0].as_i64().unwrap();
    let d = call(w, "document", json!({ "id": id })).unwrap();
    assert_eq!(d["doc"]["status"], "new");
    assert_eq!(d["pages"][0]["dpi"], 300.0);
    assert_eq!(
        err_code(call(w, "recognize", json!({ "id": id })).unwrap_err()),
        "engine_missing"
    );
    let img = call(
        w,
        "page_image",
        json!({ "id": id, "page": 0, "view": "original", "max": 400 }),
    )
    .unwrap();
    assert!(img["data"]
        .as_str()
        .unwrap()
        .starts_with("data:image/jpeg;base64,"));
    assert_eq!(img["width"], 2100);
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
    assert_eq!(
        err_code(call(w, "import", json!({ "paths": ["relative.png"] })).unwrap_err()),
        "not_absolute"
    );
}

#[test]
fn recognise_edit_and_export_through_tauri_ipc() {
    let a = app(None);
    if !tesseract_installed(&a) {
        return;
    }
    let w = &a.win;
    let r = call(w, "import", json!({ "paths": [fixtures().join("en-sans.png")], "queue": true, "options": { "langs": ["eng"] } })).unwrap();
    assert_eq!(r["run"]["background"], true);
    let id = r["added"][0].as_i64().unwrap();
    let d = wait_status(w, id, &["done", "failed", "partial"], 120);
    assert_eq!(d["doc"]["status"], "done");
    assert!(d["doc"]["mean_conf"].as_f64().unwrap() > 80.0);
    let p = call(w, "page", json!({ "id": id, "page": 0 })).unwrap();
    assert!(p["text"].as_str().unwrap().contains("hinges"));
    let words = p["words"].as_array().unwrap();
    let k = words
        .iter()
        .position(|x| x["text"] == "hinges,")
        .unwrap_or(0);
    let p = call(
        w,
        "save_word",
        json!({ "id": id, "page": 0, "word": k, "text": "HINGES" }),
    )
    .unwrap();
    assert_eq!(p["words"][k]["edited"], true);
    assert_eq!(p["words"][k]["ocr_text"], words[k]["text"]);
    let out = a.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let e = call(
        w,
        "export",
        json!({ "id": id, "format": "txt", "dir": out }),
    )
    .unwrap();
    let txt = std::fs::read_to_string(e["path"].as_str().unwrap()).unwrap();
    assert!(txt.contains("HINGES"), "{txt}");
    let e2 = call(
        w,
        "export",
        json!({ "id": id, "format": "txt", "dir": out }),
    )
    .unwrap();
    assert_ne!(e["path"], e2["path"]);
    assert_eq!(
        std::fs::read_to_string(e["path"].as_str().unwrap()).unwrap(),
        txt
    );
}

#[test]
fn cancel_kills_the_engine_and_cleans_temp_files() {
    let a = app(None);
    if !tesseract_installed(&a) {
        return;
    }
    let w = &a.win;
    let r = call(w, "import", json!({ "paths": [fixtures().join("multi.tif")], "queue": true, "options": { "langs": ["eng", "deu"] } })).unwrap();
    let id = r["added"][0].as_i64().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let j = call(w, "jobs", json!({})).unwrap();
        if j["current"]["stage"] == "recognize" {
            break;
        }
        assert!(Instant::now() < end, "never reached the recognition stage");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        call(w, "cancel", json!({ "id": id })).unwrap()["result"],
        "cancelling"
    );
    let d = wait_status(w, id, &["cancelled", "done", "partial", "failed"], 60);
    assert_eq!(d["doc"]["status"], "cancelled");
    assert!(d["pages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["status"] == "cancelled"));
    let tmp = a.dir.path().join("data").join("tmp");
    let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().flatten().collect();
    assert!(left.is_empty(), "{left:?}");
    let j = call(w, "jobs", json!({})).unwrap();
    assert!(j["current"].is_null());
}
