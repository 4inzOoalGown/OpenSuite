use openschema_app_lib::with_commands;
use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::webview::InvokeRequest;
use tauri::{WebviewWindow, WebviewWindowBuilder};

#[cfg(windows)]
const ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "tauri://localhost";

struct App {
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app() -> App {
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App { _app: a, win }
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

fn err(e: Value) -> Value {
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()
}

#[test]
fn library_sample_and_analysis_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let info = call(w, "info", json!({})).unwrap();
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    let lib = call(w, "library", json!({})).unwrap();
    assert!(lib["symbols"].as_array().unwrap().len() >= 20);
    assert!(lib["components"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["part"].as_str().unwrap().starts_with("GENERIC-")));
    let p = call(w, "sample", json!({})).unwrap();
    assert_eq!(p["pages"].as_array().unwrap().len(), 5);
    let page = p["pages"][1]["id"].clone();
    let r = call(
        w,
        "analyze",
        json!({ "project": p, "page": page, "lang": "de" }),
    )
    .unwrap();
    assert_eq!(r["stats"]["errors"], 0);
    assert_eq!(r["stats"]["warnings"], 0);
    assert_eq!(r["page"], page);
    assert!(r["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["t"] == "text" && i["s"] == "Stromlaufplan"));
}

#[test]
fn numbering_and_checks_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let p = call(w, "sample", json!({})).unwrap();
    let cleared = call(w, "clear_numbers", json!({ "project": p })).unwrap();
    assert!(cleared["cleared"].as_u64().unwrap() > 0);
    let mut q = cleared["project"].clone();
    let r = call(w, "analyze", json!({ "project": q })).unwrap();
    assert_eq!(r["stats"]["numbered"], 0);
    let n = call(w, "number", json!({ "project": q, "mode": "all" })).unwrap();
    assert_eq!(n["outcome"]["numbered"], p_numbered(&p));
    q = n["project"].clone();
    let again = call(w, "number", json!({ "project": q, "mode": "all" })).unwrap();
    assert_eq!(again["project"], q);
    assert_eq!(again["outcome"]["changed"], 0);
    let pg = q["pages"][2].clone();
    let sym = pg["symbols"][0]["id"].as_str().unwrap().to_string();
    q["pages"][2]["wires"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "wx", "a": { "sym": sym, "pin": "zz" }, "b": { "x": 300, "y": 200 } }));
    let r = call(w, "analyze", json!({ "project": q })).unwrap();
    let codes: Vec<&str> = r["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"broken_reference"), "{codes:?}");
    assert!(codes.contains(&"dangling_wire"), "{codes:?}");
}

fn p_numbered(p: &Value) -> Value {
    let n: usize = p["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|pg| pg["wires"].as_array().unwrap())
        .filter(|w| w.get("number").is_some())
        .count();
    json!(n)
}

#[test]
fn save_open_and_exports_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let dir = tempfile::tempdir().unwrap();
    let p = call(w, "sample", json!({})).unwrap();
    let file = dir.path().join("plan.oschema");
    let f = file.to_str().unwrap();
    let s = call(w, "save", json!({ "project": p, "path": f })).unwrap();
    assert_eq!(s["backup"], Value::Null);
    let s2 = call(w, "save", json!({ "project": p, "path": f })).unwrap();
    assert!(s2["backup"].is_string());
    assert!(dir.path().join("plan.oschema.bak").is_file());
    let o = call(w, "open", json!({ "path": f })).unwrap();
    assert_eq!(o["project"], p);
    assert_eq!(o["backup_exists"], true);

    let pdf = dir.path().join("plan.pdf");
    let r = call(
        w,
        "export_pdf",
        json!({ "project": p, "path": pdf.to_str().unwrap() }),
    )
    .unwrap();
    assert_eq!(r["pages"], 5);
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-1.4"));
    let e = err(call(
        w,
        "export_pdf",
        json!({ "project": p, "path": pdf.to_str().unwrap() }),
    )
    .unwrap_err());
    assert_eq!(e["code"], "exists");
    call(
        w,
        "export_pdf",
        json!({ "project": p, "path": pdf.to_str().unwrap(), "overwrite": true }),
    )
    .unwrap();

    let r = call(w, "export_dxf", json!({ "project": p, "dir": dir.path().to_str().unwrap(), "pages": [p["pages"][1]["id"]] })).unwrap();
    let files = r["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    let dxf = std::fs::read_to_string(files[0].as_str().unwrap()).unwrap();
    assert!(dxf.contains("AC1009"));

    let csv = dir.path().join("wires.csv");
    let r = call(
        w,
        "export_csv",
        json!({ "project": p, "kind": "wires", "path": csv.to_str().unwrap(), "lang": "de" }),
    )
    .unwrap();
    assert!(r["rows"].as_u64().unwrap() > 20);
    assert!(std::fs::read_to_string(&csv)
        .unwrap()
        .starts_with("number,at,from,to,"));
}

#[test]
fn errors_are_structured_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let e = err(call(w, "nope", json!({})).unwrap_err());
    assert_eq!(e["code"], "unknown_command");
    let e = err(call(w, "open", json!({ "path": "relative.oschema" })).unwrap_err());
    assert_eq!(e["code"], "not_absolute");
    let e = err(call(w, "analyze", json!({})).unwrap_err());
    assert_eq!(e["code"], "required");
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.oschema");
    std::fs::write(&bad, b"{\"format\":\"something-else\",\"version\":1}").unwrap();
    let e = err(call(w, "open", json!({ "path": bad.to_str().unwrap() })).unwrap_err());
    assert_eq!(e["code"], "wrong_format");
    let e = err(call(
        w,
        "report",
        json!({ "project": call(w, "sample", json!({})).unwrap(), "kind": "zzz" }),
    )
    .unwrap_err());
    assert_eq!(e["code"], "invalid");
}
