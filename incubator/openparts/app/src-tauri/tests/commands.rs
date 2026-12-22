use openparts_app_lib::{with_commands, Ctx};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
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
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
    opened: Arc<Mutex<Vec<PathBuf>>>,
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let opened = Arc::new(Mutex::new(vec![]));
    let log = opened.clone();
    a.manage(
        Ctx::new(dir.path().join("data")).with_opener(move |p: &Path| {
            log.lock().unwrap().push(p.to_path_buf());
            Ok(())
        }),
    );
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        dir,
        _app: a,
        win,
        opened,
    }
}

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    invoke(w, "call", json!({ "cmd": cmd, "args": args }))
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

fn err_code(e: Value) -> String {
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn articles_and_movements_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let shelf = call(w, "save_location", json!({ "code": "SHELF-A" })).unwrap()["id"]
        .as_i64()
        .unwrap();
    let van = call(w, "save_location", json!({ "code": "VAN" })).unwrap()["id"]
        .as_i64()
        .unwrap();
    let art = call(w, "save_article", json!({ "article": { "number": "P-1", "name": "Hex bolt", "min_stock": 5, "location_id": shelf } })).unwrap();
    let id = art["id"].as_i64().unwrap();
    let r = call(
        w,
        "move",
        json!({ "kind": "receipt", "article_id": id, "qty": 8, "to_location_id": shelf }),
    )
    .unwrap();
    assert_eq!(r["article"]["stock"], 8.0);
    let e = call(
        w,
        "move",
        json!({ "kind": "issue", "article_id": id, "qty": 9, "from_location_id": shelf }),
    )
    .unwrap_err();
    assert_eq!(err_code(e), "insufficient_stock");
    let e = call(w, "move", json!({ "kind": "adjustment", "article_id": id, "counted": 7, "location_id": shelf, "reason": "" })).unwrap_err();
    assert_eq!(err_code(e), "reason_required");
    call(w, "move", json!({ "kind": "transfer", "article_id": id, "qty": 4, "from_location_id": shelf, "to_location_id": van })).unwrap();
    call(
        w,
        "move",
        json!({ "kind": "issue", "article_id": id, "qty": 4, "from_location_id": shelf }),
    )
    .unwrap();
    let low = call(w, "low_stock", json!({})).unwrap();
    assert_eq!(low.as_array().unwrap().len(), 1);
    let d = call(w, "get_article", json!({ "id": id })).unwrap();
    assert_eq!(d["history"].as_array().unwrap().len(), 3);
    assert_eq!(d["stock"][0]["code"], "VAN");
    assert_eq!(call(w, "verify", json!({})).unwrap()["ok"], true);
    assert_eq!(call(w, "scan", json!({ "code": "p-1" })).unwrap()["id"], id);
    let l = call(w, "label", json!({ "id": id })).unwrap();
    assert!(l["svg"].as_str().unwrap().contains("Hex bolt"));
    let l = call(w, "label", json!({ "id": id, "code": "qr_code128" })).unwrap();
    assert_eq!(l["code128"]["text"], "P-1");
    assert!(l["code128_error"].is_null());
    let e = call(w, "frobnicate", json!({})).unwrap_err();
    assert_eq!(err_code(e), "unknown_command");
}

#[test]
fn import_backup_and_restore_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let csv = a.dir.path().join("in.csv");
    std::fs::write(
        &csv,
        "number,name,location,stock\nX-1,Fuse 10 A,BOX,20\nX-2,,BOX,1\n",
    )
    .unwrap();
    let p = call(w, "import_preview", json!({ "path": csv })).unwrap();
    assert_eq!(p["error_rows"], 1);
    assert_eq!(
        err_code(call(w, "import_commit", json!({ "path": csv })).unwrap_err()),
        "import_errors"
    );
    assert_eq!(call(w, "list_articles", json!({})).unwrap(), json!([]));
    std::fs::write(
        &csv,
        "number,name,location,stock\nX-1,Fuse 10 A,BOX,20\nX-2,Fuse 15 A,BOX,1\n",
    )
    .unwrap();
    assert_eq!(
        call(w, "import_commit", json!({ "path": csv })).unwrap()["created"],
        2
    );
    let out = a.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let b = call(w, "backup", json!({ "dir": out })).unwrap();
    call(
        w,
        "save_article",
        json!({ "article": { "number": "LATE", "name": "after backup" } }),
    )
    .unwrap();
    let r = call(w, "restore", json!({ "path": b["path"] })).unwrap();
    assert_eq!(r["articles"], 2);
    assert_eq!(
        call(w, "list_articles", json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let bad = out.join("bad.sqlite");
    std::fs::write(
        &bad,
        b"not a database at all, just text that is long enough",
    )
    .unwrap();
    assert_eq!(
        err_code(call(w, "restore", json!({ "path": bad })).unwrap_err()),
        "not_database"
    );
    let e = call(
        w,
        "export_csv",
        json!({ "kind": "articles", "dir": out, "delimiter": ";" }),
    )
    .unwrap();
    assert!(std::fs::read_to_string(e["path"].as_str().unwrap())
        .unwrap()
        .contains("X-1;Fuse 10 A"));
}

#[test]
fn orders_attachments_reports_and_label_sheets_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let shelf = call(w, "save_location", json!({ "code": "SHELF-A" })).unwrap()["id"].clone();
    let art = call(w, "save_article", json!({ "article": { "number": "P-1", "name": "Hex bolt", "min_stock": 5, "location_id": shelf, "gtin": "4006381333931" } })).unwrap();
    let id = art["id"].as_i64().unwrap();
    assert_eq!(
        call(w, "scan", json!({ "code": "4006381333931" })).unwrap()["id"],
        id
    );
    assert_eq!(
        err_code(call(w, "scan", json!({ "code": "4006381333938" })).unwrap_err()),
        "gtin_check"
    );
    let sup = call(
        w,
        "save_supplier",
        json!({ "supplier": { "name": "Bossard", "customer_number": "K-1" } }),
    )
    .unwrap()["id"]
        .clone();
    let o = call(w, "save_order", json!({ "order": { "supplier_id": sup } })).unwrap();
    let line = call(w, "save_order_line", json!({ "line": { "order_id": o["id"], "article_id": id, "qty": 4, "unit_price": "0.30" } })).unwrap();
    call(
        w,
        "order_status",
        json!({ "id": o["id"], "status": "ordered" }),
    )
    .unwrap();
    assert_eq!(
        call(w, "get_article", json!({ "id": id })).unwrap()["article"]["on_order"],
        4.0
    );
    let rcv = json!({ "order_id": o["id"], "lines": [{ "line_id": line["id"], "qty": 5, "location_id": shelf }] });
    assert_eq!(
        err_code(call(w, "receive_order", rcv.clone()).unwrap_err()),
        "over_receive"
    );
    let mut ok = rcv;
    ok["confirm_over"] = json!(true);
    assert_eq!(
        call(w, "receive_order", ok).unwrap()["order"]["status"],
        "received"
    );
    assert_eq!(
        call(w, "get_article", json!({ "id": id })).unwrap()["article"]["stock"],
        5.0
    );

    let src = a.dir.path().join("ds.pdf");
    std::fs::write(&src, b"%PDF-1.4 synthetic").unwrap();
    let att = call(
        w,
        "add_attachment",
        json!({ "article_id": id, "path": src }),
    )
    .unwrap();
    let opened = invoke(w, "open_attachment", json!({ "id": att["id"] })).unwrap();
    let p = PathBuf::from(opened.as_str().unwrap());
    assert!(p.starts_with(a.dir.path().join("data").join("attachments")));
    assert_eq!(*a.opened.lock().unwrap(), vec![p.clone()]);
    std::fs::write(&p, b"changed").unwrap();
    assert_eq!(
        err_code(invoke(w, "open_attachment", json!({ "id": att["id"] })).unwrap_err()),
        "attachment_changed"
    );
    assert_eq!(
        a.opened.lock().unwrap().len(),
        1,
        "a changed copy is not opened"
    );
    let script = a.dir.path().join("setup.bat");
    std::fs::write(&script, b"echo synthetic").unwrap();
    let att2 = call(
        w,
        "add_attachment",
        json!({ "article_id": id, "path": script }),
    )
    .unwrap();
    assert_eq!(
        err_code(invoke(w, "open_attachment", json!({ "id": att2["id"] })).unwrap_err()),
        "attachment_not_openable"
    );
    assert_eq!(
        a.opened.lock().unwrap().len(),
        1,
        "a script is never handed to the opener"
    );

    let out = a.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let r = call(
        w,
        "export_report",
        json!({ "format": "pdf", "dir": out, "lang": "de" }),
    )
    .unwrap();
    assert!(std::fs::read(r["path"].as_str().unwrap())
        .unwrap()
        .starts_with(b"%PDF-"));
    let t = call(w, "label_templates", json!({})).unwrap();
    let ean = t
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["code"] == "ean")
        .unwrap();
    let s = call(
        w,
        "render_labels",
        json!({ "template_id": ean["id"], "items": [{ "id": id, "copies": 2 }] }),
    )
    .unwrap();
    assert_eq!(
        (s["labels"].as_i64(), s["bars"]["kind"].as_str()),
        (Some(2), Some("ean13"))
    );
}
