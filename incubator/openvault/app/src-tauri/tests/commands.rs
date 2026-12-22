use openvault_app_lib::{with_commands, Ctx};
use openvault_core::service::{Clipboard, Clock, Host, MemoryClipboard};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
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

const PW: &str = "synthetic master passphrase 7";

struct Fake(AtomicI64);
impl Clock for Fake {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct App {
    dir: tempfile::TempDir,
    clock: Arc<Fake>,
    clip: Arc<MemoryClipboard>,
    host: Host,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(Fake(AtomicI64::new(1_796_299_200_000)));
    let clip = Arc::new(MemoryClipboard::default());
    let host =
        Host::new(dir.path().join("vault.ovault"), clock.clone(), clip.clone()).with_test_mode();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(host.clone()));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        dir,
        clock,
        clip,
        host,
        _app: a,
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

fn ok(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Value {
    call(w, cmd, args).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn err_code(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> String {
    let e = call(w, cmd, args).unwrap_err();
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_string()
}

fn create(w: &WebviewWindow<MockRuntime>) {
    ok(
        w,
        "create",
        json!({ "password": PW, "kdf": { "m_kib": 8192, "t": 1, "p": 1 }, "allow_weak": true }),
    );
}

#[test]
fn vault_lifecycle_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let st = ok(w, "status", json!({}));
    assert_eq!(st["exists"], false);
    assert_eq!(st["unlocked"], false);
    assert_eq!(
        err_code(
            w,
            "create",
            json!({ "password": PW, "kdf": { "m_kib": 8192, "t": 1, "p": 1 } })
        ),
        "kdf_weak"
    );
    create(w);
    assert_eq!(ok(w, "status", json!({}))["unlocked"], true);
    let id = ok(w, "add", json!({ "item": { "title": "Example mail", "username": "anna@example.test", "password": "Tr0ub4dor&3-synthetic", "urls": ["https://mail.example.test"], "notes": "synthetic note" } }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let list = ok(w, "list", json!({}));
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let text = list.to_string();
    assert!(
        !text.contains("Tr0ub4dor") && !text.contains("synthetic note"),
        "list must hold metadata only"
    );
    assert_eq!(list["items"][0]["has_password"], true);
    let detail = ok(w, "get", json!({ "id": id }));
    assert!(!detail.to_string().contains("Tr0ub4dor"));
    assert_eq!(
        ok(w, "reveal", json!({ "id": id, "field": "password" }))["value"],
        "Tr0ub4dor&3-synthetic"
    );
    ok(w, "copy", json!({ "id": id, "field": "username" }));
    assert_eq!(
        ok(w, "clipboard_test", json!({})),
        json!("anna@example.test")
    );
    ok(w, "lock", json!({}));
    assert!(a.clip.get().is_none(), "locking clears our clipboard value");
    assert_eq!(err_code(w, "list", json!({})), "locked");
    assert_eq!(
        err_code(w, "reveal", json!({ "id": id, "field": "password" })),
        "locked"
    );
    assert_eq!(
        err_code(
            w,
            "unlock",
            json!({ "password": "wrong synthetic password" })
        ),
        "wrong_password_or_damaged"
    );
    ok(w, "unlock", json!({ "password": PW }));
    assert_eq!(
        ok(w, "list", json!({}))["items"][0]["title"],
        "Example mail"
    );
    assert!(a.dir.path().join("vault.ovault").is_file());
}

#[test]
fn idle_lock_and_clipboard_clear_through_ticks() {
    let a = app();
    let w = &a.win;
    create(w);
    ok(
        w,
        "save_settings",
        json!({ "settings": { "lock_minutes": 1, "clipboard_seconds": 5, "lock_on_sleep": true } }),
    );
    ok(
        w,
        "copy_value",
        json!({ "value": "generated-synthetic-value" }),
    );
    assert!(
        ok(w, "status", json!({}))["clipboard_in_ms"]
            .as_i64()
            .unwrap()
            > 0
    );
    for _ in 0..6 {
        a.clock.0.fetch_add(1000, Ordering::SeqCst);
        a.host.tick();
    }
    assert!(a.clip.get().is_none(), "clipboard cleared after 5 s");
    for _ in 0..60 {
        a.clock.0.fetch_add(1000, Ordering::SeqCst);
        a.host.tick();
    }
    let st = ok(w, "status", json!({}));
    assert_eq!(st["unlocked"], false);
    assert_eq!(st["lock_reason"], "idle");
}

#[test]
fn errors_and_file_commands_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    assert_eq!(err_code(w, "nope", json!({})), "unknown_command");
    create(w);
    assert_eq!(
        err_code(w, "add", json!({ "item": { "title": "" } })),
        "required"
    );
    assert_eq!(
        err_code(w, "backup", json!({ "path": "relative.ovault" })),
        "not_absolute"
    );
    let csv = a.dir.path().join("import.csv");
    std::fs::write(&csv, "name,login_username,login_password,login_uri,login_totp,folder,notes,type\nForum,zed,synthetic-pw-1,https://forum.example.test,,Hobby,,login\n").unwrap();
    let prev = ok(
        w,
        "import_preview",
        json!({ "path": csv, "format": "auto", "skip_duplicates": true }),
    );
    assert_eq!(prev["format"], "bitwarden");
    assert_eq!(prev["items"], 1);
    assert_eq!(
        ok(
            w,
            "import_commit",
            json!({ "path": csv, "format": "auto", "skip_duplicates": true })
        )["imported"],
        1
    );
    let qr = concat!(env!("CARGO_MANIFEST_DIR"), "/../e2e/fixtures/totp.png");
    let read = ok(
        w,
        "read_totp_qr",
        json!({ "path": std::path::absolute(qr).unwrap() }),
    );
    assert!(read["value"]
        .as_str()
        .unwrap()
        .starts_with("otpauth://totp/Example%20Shop:anna?secret="));
    assert_eq!(
        err_code(w, "read_totp_qr", json!({ "path": csv })),
        "image_format"
    );
    let out = a.dir.path().join("export.csv");
    assert_eq!(
        err_code(w, "export_csv", json!({ "path": out })),
        "confirm_required"
    );
    assert!(!out.exists());
    ok(
        w,
        "export_csv",
        json!({ "path": out, "confirm_plaintext": true }),
    );
    assert!(std::fs::read_to_string(&out)
        .unwrap()
        .contains("synthetic-pw-1"));
    let bak = a.dir.path().join("backup.ovault");
    ok(w, "backup", json!({ "path": bak }));
    assert_eq!(err_code(w, "backup", json!({ "path": bak })), "file_exists");
    assert_eq!(&std::fs::read(&bak).unwrap()[..8], b"OVLT\r\n\x1a\n");
}
