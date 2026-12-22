use openlearn_app_lib::{with_commands, Ctx};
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
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(dir.path().join("data")));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        _dir: dir,
        _app: a,
        win,
    }
}

fn invoke(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        w,
        InvokeRequest {
            cmd: "run".into(),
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

#[test]
fn library_practice_and_exam_through_ipc() {
    let a = app();
    let w = &a.win;
    assert_eq!(
        invoke(w, "info", json!({})).unwrap()["algorithm"],
        "Leitner system, 5 boxes"
    );
    assert_eq!(
        invoke(w, "example_load", json!({})).unwrap()["imported"],
        34
    );
    let qs = invoke(w, "questions", json!({ "origin": "ai" })).unwrap();
    assert_eq!(qs.as_array().unwrap().len(), 34);
    assert_eq!(qs[0]["card"]["box"], 0);
    let q = invoke(
        w,
        "practice_queue",
        json!({ "today": "2026-12-09", "new_limit": 5 }),
    )
    .unwrap();
    let first = &q["questions"][0];
    assert_eq!(first["origin"]["kind"], "ai");
    let r = invoke(
        w,
        "practice_answer",
        json!({ "id": first["id"], "response": null, "today": "2026-12-09" }),
    )
    .unwrap();
    assert_eq!(
        (r["correct"].clone(), r["box_after"].clone()),
        (json!(false), json!(1))
    );
    let e = invoke(
        w,
        "exam_start",
        json!({ "config": { "count": 25, "step": 0.5, "seed": 9 } }),
    )
    .unwrap();
    assert_eq!(e["count"], 25);
    let r = invoke(w, "exam_submit", json!({ "id": e["id"], "responses": {} })).unwrap();
    assert_eq!(r["grade"], 1.0);
    assert_eq!(r["passed"], false);
    assert!(r["formula"]
        .as_str()
        .unwrap()
        .starts_with("grade = 1 + 5 × 0 / "));
    assert_eq!(r["ai_items"], 25);
    assert_eq!(
        invoke(w, "exams", json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let s = invoke(w, "stats", json!({ "today": "2026-12-10" })).unwrap();
    assert_eq!(s["exams"], 1);
}

#[test]
fn import_errors_and_unknown_commands_are_reported() {
    let a = app();
    let w = &a.win;
    let p = invoke(w, "import_preview", json!({ "format": "json", "content": "[{\"subject\":\"S\",\"topic\":\"T\",\"type\":\"numeric\",\"prompt\":\"P\"}]", "label": "x.json" })).unwrap();
    assert_eq!(p["invalid"], 1);
    assert_eq!(p["rows"][0]["errors"][0], "value is missing");
    let e = invoke(w, "import_commit", json!({ "format": "json", "content": "[{\"subject\":\"S\",\"topic\":\"T\",\"type\":\"numeric\",\"prompt\":\"P\"}]" })).unwrap_err();
    assert!(e.as_str().unwrap().contains("nothing was imported"), "{e}");
    assert_eq!(invoke(w, "tree", json!({})).unwrap(), json!([]));
    let e = invoke(w, "drop_everything", json!({})).unwrap_err();
    assert_eq!(e, "unknown command drop_everything");
}
