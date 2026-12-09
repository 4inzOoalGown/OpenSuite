use opensearch_app_lib::{with_commands, Ctx};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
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

struct Fx {
    _dir: tempfile::TempDir,
    tree: std::path::PathBuf,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
    events: Arc<Mutex<Vec<Value>>>,
}

fn fixture(files: usize) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    for i in 0..files {
        let d = tree.join(format!("d{}", i / 500));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("file-{i:05}.txt")), vec![b'x'; i % 7]).unwrap();
    }
    std::fs::write(tree.join("Quarterly Report.pdf"), b"pdf").unwrap();
    let app = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    app.manage(Ctx::new(dir.path().join("data")));
    let win = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let events = Arc::new(Mutex::new(vec![]));
    let ev = events.clone();
    app.listen("index-progress", move |e| {
        ev.lock()
            .unwrap()
            .push(serde_json::from_str(e.payload()).unwrap())
    });
    Fx {
        _dir: dir,
        tree,
        _app: app,
        win,
        events,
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

#[test]
fn folders_index_search_and_progress() {
    let fx = fixture(3000);
    let w = &fx.win;
    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(st["roots"], json!([]));
    let e = call(w, "index", json!({"root": null})).unwrap_err();
    assert!(e.as_str().unwrap().contains("add one first"), "{e}");
    let st = call(w, "add_root", json!({"path": fx.tree})).unwrap();
    let id = st["roots"][0]["id"].clone();
    let e = call(w, "add_root", json!({"path": fx.tree.join("d0")})).unwrap_err();
    assert!(e.as_str().unwrap().contains("overlaps"));

    let reps = call(w, "index", json!({"root": id})).unwrap();
    assert_eq!(reps[0]["added"], 3000 + 6 + 1);
    assert_eq!(reps[0]["cancelled"], false);

    let r = call(
        w,
        "search",
        json!({"query": {"text": "report", "limit": 10}, "remember": true, "exclusive": true}),
    )
    .unwrap();
    assert_eq!(r["total"], 1);
    assert_eq!(r["hits"][0]["name"], "Quarterly Report.pdf");
    let r = call(w, "search", json!({"query": {"exts": ["txt"], "sort": "size", "desc": true, "offset": 200, "limit": 200}, "remember": false})).unwrap();
    assert_eq!(
        (
            r["total"].as_u64(),
            r["hits"].as_array().unwrap().len(),
            r["offset"].as_u64()
        ),
        (Some(3000), 200, Some(200))
    );
    let e = call(
        w,
        "search",
        json!({"query": {"text": "(", "regex": true}, "remember": false}),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("regular expression"));
    let e = call(w, "search", json!({"remember": false})).unwrap_err();
    assert!(e.as_str().unwrap().contains("query"), "{e}");

    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(st["recent"], json!(["report"]));
    assert_eq!(st["roots"][0]["files"], 3001);
    assert_eq!(st["roots"][0]["complete"], true);

    std::fs::remove_file(fx.tree.join("Quarterly Report.pdf")).unwrap();
    let reps = call(w, "index", json!({"root": null})).unwrap();
    assert_eq!(reps[0]["removed"], 1);
    let _ = &fx.events;
}

#[test]
fn exclusions_saved_searches_and_open_guard() {
    let fx = fixture(20);
    let w = &fx.win;
    call(w, "add_root", json!({"path": fx.tree})).unwrap();
    call(w, "index", json!({"root": null})).unwrap();
    let st = call(w, "add_exclude", json!({"pattern": "*.pdf"})).unwrap();
    assert_eq!(st["excludes"], json!(["*.pdf"]));
    let r = call(
        w,
        "search",
        json!({"query": {"text": "report"}, "remember": false}),
    )
    .unwrap();
    assert_eq!(r["total"], 0);
    call(w, "remove_exclude", json!({"pattern": "*.pdf"})).unwrap();

    let st = call(
        w,
        "save_search",
        json!({"name": "Texts", "query": {"exts": ["txt"]}}),
    )
    .unwrap();
    assert_eq!(st["saved"][0]["name"], "Texts");
    assert_eq!(st["saved"][0]["query"]["exts"], json!(["txt"]));
    let st = call(w, "delete_saved", json!({"name": "Texts"})).unwrap();
    assert_eq!(st["saved"], json!([]));
    assert!(call(w, "delete_saved", json!({"name": "Texts"})).is_err());

    let outside = std::env::temp_dir().join("not-indexed.txt");
    let e = call(w, "open_path", json!({"path": outside})).unwrap_err();
    assert!(e.as_str().unwrap().contains("not in the index"));
    let e = call(w, "reveal_path", json!({"path": "/"})).unwrap_err();
    assert!(e.as_str().unwrap().contains("not in the index"));

    let id = call(w, "get_status", json!({})).unwrap()["roots"][0]["id"].clone();
    let st = call(w, "remove_root", json!({"id": id})).unwrap();
    assert_eq!(st["stats"]["files"], 0);
}

#[test]
fn cancel_is_reset_and_progress_is_emitted() {
    let fx = fixture(30000);
    let w = &fx.win;
    call(w, "add_root", json!({"path": fx.tree})).unwrap();
    call(w, "cancel_index", json!({})).unwrap();
    let reps = call(w, "index", json!({"root": null})).unwrap();
    assert_eq!(
        reps[0]["cancelled"], false,
        "a stale cancel must not stop the next run"
    );
    assert_eq!(reps[0]["seen"], 30000 + 60 + 1);
    let ev = fx.events.lock().unwrap();
    if reps[0]["duration_ms"].as_u64().unwrap() > 250 {
        assert!(!ev.is_empty(), "progress events during a long run");
        assert!(ev[0]["seen"].as_u64().unwrap() > 0);
    }
}

#[test]
fn content_search_watching_settings_and_request_ids() {
    let fx = fixture(30);
    let w = &fx.win;
    std::fs::write(
        fx.tree.join("minutes.txt"),
        "Budget approved by the steering committee",
    )
    .unwrap();
    let st = call(w, "add_root", json!({"path": fx.tree})).unwrap();
    let id = st["roots"][0]["id"].clone();
    assert_eq!(st["roots"][0]["content"], false);
    assert_eq!(st["settings"]["watch"], true);
    let st = call(
        w,
        "set_root_options",
        json!({"id": id, "content": true, "content_max": 4096}),
    )
    .unwrap();
    assert_eq!(st["roots"][0]["content"], true);
    assert_eq!(st["roots"][0]["content_max"], 4096);
    let reps = call(w, "index", json!({"root": null})).unwrap();
    assert_eq!(reps[0]["content"]["indexed"], 31, "{reps}");

    let r = call(
        w,
        "search",
        json!({"query": {"text": "steering", "content": true}, "remember": false, "exclusive": true, "request": 5}),
    )
    .unwrap();
    assert_eq!(r["total"], 1);
    assert_eq!(r["plan"], "content");
    assert!(r["hits"][0]["snippet"]
        .as_str()
        .unwrap()
        .contains("\u{2}steering\u{3}"));
    let stale = call(
        w,
        "search",
        json!({"query": {"text": "file", "offset": 200}, "remember": false, "request": 4}),
    )
    .unwrap_err();
    assert_eq!(stale, json!("cancelled"));
    let page = call(
        w,
        "search",
        json!({"query": {"text": "minutes"}, "remember": false, "request": 5}),
    )
    .unwrap();
    assert_eq!(page["total"], 1);

    let ws = call(w, "watch_status", json!({})).unwrap();
    assert_eq!(ws["running"], false);
    let ws = call(w, "watch_start", json!({})).unwrap();
    assert_eq!(ws["running"], true);
    let t = std::time::Instant::now();
    loop {
        let ws = call(w, "watch_status", json!({})).unwrap();
        if ws["busy"] == false && ws["roots"][0]["state"] == "watching" {
            break;
        }
        assert!(t.elapsed().as_secs() < 20, "{ws}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let ws = call(w, "watch_stop", json!({})).unwrap();
    assert_eq!(ws["running"], false);

    let st = call(w, "set_settings", json!({"settings": {"watch": false}})).unwrap();
    assert_eq!(st["settings"]["watch"], false);
    let st = call(w, "set_root_options", json!({"id": id, "content": false})).unwrap();
    assert_eq!(st["roots"][0]["content_files"], 0);
}
