use opentranslate_app_lib::{with_commands, Ctx};
use opentranslate_core::secrets::{Keychain, PlainFile, Secrets};
use opentranslate_core::service::Host;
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
    let data = dir.path().join("data");
    let secrets = Secrets {
        keychain: Box::new(Keychain { disabled: true }),
        file: PlainFile::new(&data),
    };
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(Host::new(data, secrets, None)));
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
fn text_translation_terms_and_memory_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let info = call(w, "info", json!({})).unwrap();
    assert_eq!(info["version"], "0.1.0");
    assert_eq!(info["formats"].as_array().unwrap().len(), 12);
    let engines = call(w, "engines", json!({})).unwrap();
    assert_eq!(engines.as_array().unwrap().len(), 5);
    assert_eq!(engines[0]["available"], true);
    assert_eq!(engines[3]["reason"], "disabled");
    call(w, "term_save", json!({ "term": { "src": "en", "tgt": "de", "source": "Settings", "target": "Einstellungen" } })).unwrap();
    let r = call(w, "translate_text", json!({ "text": "Settings\n\nOpen the door.", "src": "en", "tgt": "de", "engine": "builtin" })).unwrap();
    assert_eq!(r["segments"][0]["target"], "Einstellungen");
    assert_eq!(r["segments"][1]["status"], "new");
    assert_eq!(r["target"], "Einstellungen\n\nOpen the door.");
    let id = r["history_id"].clone();
    let u = call(w, "update_history", json!({ "id": id, "segments": [{ "n": 2, "target": "Öffne die Tür.", "status": "approved" }] })).unwrap();
    assert_eq!(u["target"], "Einstellungen\n\nÖffne die Tür.");
    let tm = call(w, "tm", json!({ "src": "en", "tgt": "de" })).unwrap();
    assert_eq!(tm["total"], 1);
    let again = call(
        w,
        "translate_text",
        json!({ "text": "Open the door.", "src": "en", "tgt": "de", "engine": "builtin" }),
    )
    .unwrap();
    assert_eq!(again["segments"][0]["engine"], "tm");
    assert_eq!(
        err_code(
            call(
                w,
                "translate_text",
                json!({ "text": "x", "src": "en", "tgt": "de", "engine": "deepl" })
            )
            .unwrap_err()
        ),
        "cloud_confirm_required"
    );
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}

#[test]
fn document_roundtrip_and_overwrite_protection_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let src = a.dir.path().join("guide.md");
    std::fs::write(&src, "# Settings\n\nRun `make` now.\n").unwrap();
    call(w, "term_save", json!({ "term": { "src": "en", "tgt": "de", "source": "Settings", "target": "Einstellungen" } })).unwrap();
    let d = call(
        w,
        "open_document",
        json!({ "path": src, "src": "en", "tgt": "de" }),
    )
    .unwrap();
    let id = d["id"].clone();
    assert_eq!(d["segments"], 2);
    let p = call(w, "pretranslate", json!({ "doc": id, "engine": "builtin" })).unwrap();
    assert_eq!(p["translated"], 1);
    let full = call(w, "document", json!({ "id": id })).unwrap();
    let n2 = full["segments"][1]["n"].clone();
    assert!(full["segments"][1]["source"]
        .as_str()
        .unwrap()
        .contains("⟦1⟧"));
    assert_eq!(
        err_code(
            call(
                w,
                "update_segment",
                json!({ "doc": id, "n": n2, "target": "Jetzt ausführen.", "status": "approved" })
            )
            .unwrap_err()
        ),
        "tags_mismatch"
    );
    call(
        w,
        "update_segment",
        json!({ "doc": id, "n": n2, "target": "Führen Sie ⟦1⟧ jetzt aus.", "status": "approved" }),
    )
    .unwrap();
    let out = full["suggested"].as_str().unwrap().to_string();
    assert!(out.ends_with("guide.de.md"));
    call(w, "export_document", json!({ "doc": id, "path": out })).unwrap();
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "# Einstellungen\n\nFühren Sie `make` jetzt aus.\n"
    );
    assert_eq!(
        err_code(call(w, "export_document", json!({ "doc": id, "path": out })).unwrap_err()),
        "exists"
    );
    assert_eq!(
        err_code(call(w, "export_document", json!({ "doc": id, "path": src })).unwrap_err()),
        "same_as_source"
    );
    assert_eq!(
        std::fs::read_to_string(&src).unwrap(),
        "# Settings\n\nRun `make` now.\n"
    );
}
