use opengarage_app_lib::{with_commands, Ctx};
use serde_json::{json, Value};
use std::path::PathBuf;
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

struct App {
    dir: tempfile::TempDir,
    opened: Arc<Mutex<Vec<PathBuf>>>,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app_at(dir: tempfile::TempDir) -> App {
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let opened = Arc::new(Mutex::new(Vec::new()));
    let log = opened.clone();
    a.manage(Ctx::new(dir.path().join("data")).with_opener(move |p| {
        log.lock().unwrap().push(p.to_path_buf());
        Ok(())
    }));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        dir,
        opened,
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

fn garage(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Value {
    invoke(w, "garage", json!({ "cmd": cmd, "args": args }))
        .unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn garage_err(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Value {
    let e = invoke(w, "garage", json!({ "cmd": cmd, "args": args })).unwrap_err();
    serde_json::from_str(e.as_str().unwrap()).unwrap()
}

#[test]
fn records_costs_and_reminders_through_ipc() {
    let a = app_at(tempfile::tempdir().unwrap());
    let w = &a.win;
    let v = garage(w, "save_vehicle", json!({ "vehicle": { "kind": "car", "name": "Octavia", "fuel": "diesel", "currency": "CHF", "purchase_date": "2023-01-01", "purchase_km": 10_000 } }))["vehicle"]["id"].clone();
    garage(
        w,
        "save",
        json!({ "kind": "fuel", "record": { "vehicle_id": v, "date": "2023-02-01", "km": 10_500, "quantity": 40_000, "amount": 7_600, "full": true } }),
    );
    garage(
        w,
        "save",
        json!({ "kind": "fuel", "record": { "vehicle_id": v, "date": "2023-03-01", "km": 11_300, "quantity": 44_000, "amount": 8_400, "full": true } }),
    );
    let item = garage(w, "save", json!({ "kind": "item", "record": { "vehicle_id": v, "name": "MFK", "interval_months": 48 } }))["id"].clone();
    garage(
        w,
        "save",
        json!({ "kind": "service", "record": { "vehicle_id": v, "kind": "inspection", "date": "2023-01-31", "title": "MFK", "amount": 6_000, "items": [item] } }),
    );
    let c = garage(w, "consumption", json!({ "vehicle_id": v }));
    assert_eq!(c["units"][0]["average"], 5.5);
    let r = garage(w, "reminders", json!({ "today": "2027-01-02" }));
    assert_eq!(r[0]["due_date"], "2027-01-31");
    assert_eq!(r[0]["status"], "soon");
    let costs = garage(w, "costs", json!({ "vehicle_id": v }));
    assert_eq!(costs["report"]["years"][0]["totals"]["CHF"], 22_000);
    let e = garage_err(
        w,
        "save",
        json!({ "kind": "fuel", "record": { "vehicle_id": v, "date": "2023-04-01", "km": 11_000, "quantity": 1_000 } }),
    );
    assert_eq!(e["code"], "odometer_backwards");
    assert_eq!(e["params"]["prev_km"], 11_300);
    let t = garage(
        w,
        "timeline",
        json!({ "vehicle_id": v, "today": "2027-01-02" }),
    );
    assert_eq!(t[0]["type"], "due");
    assert_eq!(t[1]["type"], "inspection");
}

#[test]
fn documents_open_with_the_system_handler_after_a_hash_check() {
    let a = app_at(tempfile::tempdir().unwrap());
    let w = &a.win;
    let v = garage(w, "save_vehicle", json!({ "vehicle": { "kind": "motorcycle", "name": "Duke", "fuel": "petrol", "currency": "EUR" } }))["vehicle"]["id"].clone();
    let src = a.dir.path().join("registration.pdf");
    std::fs::write(&src, b"%PDF-1.4 registration").unwrap();
    let d = garage(
        w,
        "add_document",
        json!({ "vehicle_id": v, "path": src, "category": "registration" }),
    );
    let opened = invoke(w, "open_document", json!({ "id": d["id"] })).unwrap();
    let p = PathBuf::from(opened.as_str().unwrap());
    assert_eq!(
        a.opened.lock().unwrap().as_slice(),
        std::slice::from_ref(&p)
    );
    assert_eq!(std::fs::read(&p).unwrap(), b"%PDF-1.4 registration");
    std::fs::write(&p, b"changed").unwrap();
    let e = invoke(w, "open_document", json!({ "id": d["id"] })).unwrap_err();
    assert!(e.as_str().unwrap().contains("document_changed"), "{e}");
    assert_eq!(a.opened.lock().unwrap().len(), 1);

    let x = garage(
        w,
        "export",
        json!({ "vehicle_id": v, "kind": "report", "lang": "de" }),
    );
    invoke(w, "open_export", json!({ "path": x["path"] })).unwrap();
    assert_eq!(a.opened.lock().unwrap().len(), 2);
    let e = invoke(w, "open_export", json!({ "path": src })).unwrap_err();
    assert!(e.as_str().unwrap().contains("outside_exports"), "{e}");
}

#[test]
fn data_survives_an_app_restart_and_backups_restore() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let a = app_at(dir);
    let v = garage(&a.win, "save_vehicle", json!({ "vehicle": { "kind": "car", "name": "Panda", "fuel": "petrol", "currency": "CHF" } }))["vehicle"]["id"].clone();
    garage(
        &a.win,
        "save",
        json!({ "kind": "cost", "record": { "vehicle_id": v, "date": "2024-01-01", "category": "tax", "amount": 31_500 } }),
    );
    let zip = path.join("b.zip");
    garage(&a.win, "backup", json!({ "path": zip }));
    let App { dir, _app, win, .. } = a;
    drop(win);
    drop(_app);
    let b = app_at(dir);
    let list = garage(&b.win, "list", json!({ "kind": "cost", "vehicle_id": v }));
    assert_eq!(list[0]["amount"], 31_500);
    assert_eq!(
        invoke(&b.win, "data_folder", json!({})).unwrap(),
        json!(path.join("data"))
    );
    let e = garage_err(&b.win, "restore", json!({ "path": zip, "mode": "replace" }));
    assert_eq!(e["code"], "confirm_required");
    let r = garage(
        &b.win,
        "restore",
        json!({ "path": zip, "mode": "replace", "confirm": true }),
    );
    assert!(r["kept"].as_str().unwrap().contains("replaced-"));
    assert_eq!(
        garage(&b.win, "vehicles", json!({}))[0]["vehicle"]["name"],
        "Panda"
    );
}

#[test]
fn pdf_report_opens_from_exports_and_backup_is_verified_through_ipc() {
    let a = app_at(tempfile::tempdir().unwrap());
    let w = &a.win;
    let v = garage(w, "save_vehicle", json!({ "vehicle": { "kind": "car", "name": "Fabia", "fuel": "petrol", "currency": "CHF", "purchase_date": "2024-01-01", "purchase_km": 5_000 } }))["vehicle"]["id"].clone();
    let item = garage(w, "apply_templates", json!({ "vehicle_id": v, "items": [{ "template": "mfk", "name": "MFK", "interval_months": 12 }] }))["created"][0].clone();
    let done = garage(
        w,
        "complete_item",
        json!({ "item_id": item, "date": "2024-06-01", "kind": "inspection", "amount": 6_000 }),
    );
    assert_eq!(done["service"]["items"], json!([item]));
    let r = garage(
        w,
        "export",
        json!({ "vehicle_id": v, "kind": "pdf", "lang": "de", "today": "2024-06-02" }),
    );
    let p = r["path"].as_str().unwrap().to_string();
    assert!(p.ends_with(".pdf"));
    assert!(std::fs::read(&p).unwrap().starts_with(b"%PDF-"));
    invoke(w, "open_export", json!({ "path": p })).unwrap();
    assert_eq!(a.opened.lock().unwrap().len(), 1);
    let zip = a.dir.path().join("fabia.zip");
    let b = garage(w, "backup", json!({ "path": zip, "verify": true }));
    assert_eq!(b["verification"]["ok"], true);
    let i = garage(w, "verify_backup", json!({ "path": zip }));
    assert_eq!(i["checks"].as_array().unwrap().len(), 7);
    let s = garage(w, "settings", json!({}));
    assert_eq!(s["last_verified_backup"]["path"], zip.to_str().unwrap());
}
