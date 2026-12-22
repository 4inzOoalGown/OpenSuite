use openprint_app_lib::{with_commands, Ctx, Notifier};
use openprint_core::secrets::{Keychain, PlainFile, Secrets};
use openprint_core::service::Host;
use openprint_fake::{Auth, Fake, Kind};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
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

type Sent = Arc<Mutex<Vec<(String, String)>>>;

struct App {
    dir: tempfile::TempDir,
    sent: Sent,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app(notifier: bool) -> App {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let secrets = Secrets {
        keychain: Box::new(Keychain { disabled: true }),
        file: PlainFile::new(&data),
    };
    let sent: Sent = Arc::default();
    let mut ctx = Ctx::new(Host::new(data, secrets));
    if notifier {
        let s = sent.clone();
        let n: Notifier =
            Arc::new(move |t: &str, b: &str| s.lock().unwrap().push((t.into(), b.into())));
        ctx = ctx.with_notifier(n);
    }
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(ctx);
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        dir,
        sent,
        _app: a,
        win,
    }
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

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    invoke(w, "call", json!({ "cmd": cmd, "args": args }))
}

fn ok(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Value {
    call(w, cmd, args).unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
}

fn err(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Value {
    let e = call(w, cmd, args).expect_err("should fail");
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()
}

fn printer(w: &WebviewWindow<MockRuntime>, id: i64) -> Value {
    ok(w, "poll", json!({}))["printers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap()
        .clone()
}

#[test]
fn moonraker_limits_queue_and_estop_through_tauri_ipc() {
    let f = Fake::start(Kind::Moonraker, 0, Auth::None, 0.5).unwrap();
    let a = app(false);
    let w = &a.win;
    let p = ok(
        w,
        "save_printer",
        json!({ "printer": { "name": "Voron", "kind": "moonraker", "url": f.url, "profile_id": 1, "auth": "none" } }),
    );
    let id = p["id"].as_i64().unwrap();
    assert_eq!(p["encrypted"], false);
    assert_eq!(printer(w, id)["phase"], "idle");

    let d = ok(w, "printer_detail", json!({ "id": id }));
    assert_eq!(d["limits"]["nozzle"]["max"], 260.0);
    assert_eq!(d["limits"]["nozzle"]["firmware_max"], 285.0);
    let e = err(
        w,
        "set_temperature",
        json!({ "id": id, "heater": "tool0", "target": 270 }),
    );
    assert_eq!(e["code"], "above_limit");
    let e = err(
        w,
        "set_temperature",
        json!({ "id": id, "heater": "tool0", "target": 250 }),
    );
    assert_eq!(e["code"], "confirm_required");
    assert!(f.state().scripts.is_empty());
    ok(
        w,
        "set_temperature",
        json!({ "id": id, "heater": "tool0", "target": 250, "confirm": true }),
    );
    assert_eq!(
        f.state().scripts,
        vec!["SET_HEATER_TEMPERATURE HEATER=extruder TARGET=250".to_string()]
    );

    let bad = a.dir.path().join("bad.gcode");
    std::fs::write(&bad, "; SYNTHETIC FIXTURE\nG28\nM104 S300\nM500\n").unwrap();
    let c = ok(w, "check_file", json!({ "path": bad, "printer_id": id }));
    assert_eq!(c["blocked"], true);
    let lines: Vec<u64> = c["check"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, vec![3, 4]);
    assert_eq!(
        err(w, "queue_add", json!({ "path": bad }))["code"],
        "gcode_blocked"
    );

    let good = a.dir.path().join("cube.gcode");
    std::fs::write(&good, "; SYNTHETIC FIXTURE\nG28\nM104 S215\nG1 X10 E1\n").unwrap();
    let j = ok(w, "queue_add", json!({ "path": good }));
    let jid = j["id"].as_i64().unwrap();
    assert_eq!(
        err(w, "queue_start", json!({ "id": jid, "printer_id": id }))["code"],
        "bed_clear_required"
    );
    assert!(f.state().files.iter().all(|x| x.name != "cube.gcode"));
    ok(
        w,
        "queue_start",
        json!({ "id": jid, "printer_id": id, "bed_clear": true }),
    );
    assert_eq!(f.state().state, "printing");
    assert_eq!(
        err(w, "emergency_stop", json!({ "id": id }))["code"],
        "confirm_required"
    );
    assert!(!f.state().emergency);
    ok(w, "emergency_stop", json!({ "id": id, "confirm": true }));
    assert!(f.state().emergency);
}

#[test]
fn plaintext_fallback_notifications_and_errors_through_tauri_ipc() {
    let f = Fake::start(
        Kind::OctoPrint,
        0,
        Auth::ApiKey("SYNTHETIC-KEY".into()),
        0.5,
    )
    .unwrap();
    let a = app(true);
    let w = &a.win;
    let input = json!({ "name": "Octo", "kind": "octoprint", "url": f.url, "profile_id": 1, "auth": "api_key" });
    let e = err(
        w,
        "save_printer",
        json!({ "printer": input, "secret": "SYNTHETIC-KEY" }),
    );
    assert_eq!(e["code"], "keychain_unavailable");
    assert_eq!(ok(w, "printers", json!({})), json!([]));
    let p = ok(
        w,
        "save_printer",
        json!({ "printer": input, "secret": "SYNTHETIC-KEY", "allow_plaintext": true }),
    );
    assert_eq!(p["secret_in"], "file");
    let file = a.dir.path().join("data").join("credentials-PLAINTEXT.json");
    assert!(file.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert_eq!(ok(w, "info", json!({}))["plaintext_credentials"], true);
    let id = p["id"].as_i64().unwrap();
    assert_eq!(printer(w, id)["phase"], "idle");
    let s = ok(w, "snapshot", json!({ "id": id }));
    assert_eq!(s["mime"], "image/png");
    assert!(s["data"].as_str().unwrap().len() > 100);

    assert_eq!(
        invoke(
            w,
            "notify",
            json!({ "title": "OpenPrint: done", "body": "cube.gcode" })
        )
        .unwrap(),
        json!(true)
    );
    assert_eq!(
        a.sent.lock().unwrap().clone(),
        vec![("OpenPrint: done".to_string(), "cube.gcode".to_string())]
    );
    assert_eq!(err(w, "frobnicate", json!({}))["code"], "unknown_command");
    assert_eq!(
        err(
            w,
            "save_printer",
            json!({ "printer": { "name": "B", "kind": "bambu", "url": "http://127.0.0.1:1", "profile_id": 1, "auth": "none" } })
        )["code"],
        "bambu_unsupported"
    );
}

#[test]
fn notify_without_notifier_reports_false() {
    let a = app(false);
    assert_eq!(
        invoke(&a.win, "notify", json!({ "title": "x", "body": "y" })).unwrap(),
        json!(false)
    );
}
