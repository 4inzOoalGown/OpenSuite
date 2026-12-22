use opencalc_app_lib::{with_commands, Ctx, COMMANDS};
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
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx {
        data: dir.path().join("data"),
        documents: Some(dir.path().to_path_buf()),
    });
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App { dir, _app: a, win }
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

#[test]
fn catalog_and_calculation_through_ipc() {
    let a = app();
    let c = call(&a.win, "catalog", json!({ "lang": "de" })).unwrap();
    let n: usize = c["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["calcs"].as_array().unwrap().len())
        .sum();
    assert_eq!(n, 23);
    assert!(c["disclaimer"]
        .as_str()
        .unwrap()
        .contains("NIN (SN 411000)"));
    let o = call(
        &a.win,
        "calculate",
        json!({ "calc": "ohm", "mode": "I", "inputs": { "U": { "value": "230", "unit": "V" }, "R": { "value": "4,7", "unit": "kΩ" } }, "lang": "de" }),
    )
    .unwrap();
    assert_eq!(o["ok"], true);
    assert_eq!(o["results"][0]["text"], "48.94 mA");
    assert_eq!(o["conversions"][0], "R = 4.7 kΩ = 4’700 Ω");
    assert_eq!(o["steps"][0]["formula"], "I = U / R");
    let bad = call(
        &a.win,
        "calculate",
        json!({ "calc": "ohm", "mode": "I", "inputs": { "U": { "value": "230", "unit": "V" }, "R": { "value": "-1", "unit": "Ω" } } }),
    )
    .unwrap();
    assert_eq!(bad["ok"], false);
    assert!(bad["steps"].as_array().unwrap().is_empty());
    assert_eq!(bad["errors"][0]["key"], "R");
}

#[test]
fn project_save_reopen_duplicate_and_export() {
    let a = app();
    let w = &a.win;
    let p = call(w, "project_create", json!({ "name": "Mock project" })).unwrap();
    let id = p["id"].as_str().unwrap().to_string();
    let entry = json!({ "name": "Feeder", "calc": "vdrop", "mode": "dU", "notes": "n",
        "inputs": { "system": "three", "l": { "value": "50", "unit": "m" }, "I": { "value": "20", "unit": "A" },
                    "Rp": { "value": "1.83", "unit": "Ω/km" }, "Xp": { "value": "0.08", "unit": "Ω/km" },
                    "cosphi": { "value": "0.9", "unit": "" }, "Un": { "value": "400", "unit": "V" } } });
    let r = call(w, "entry_save", json!({ "project": id, "entry": entry })).unwrap();
    let eid = r["id"].as_str().unwrap().to_string();
    let d = call(w, "entry_duplicate", json!({ "project": id, "id": eid })).unwrap();
    assert_eq!(d["project"]["entries"].as_array().unwrap().len(), 2);
    let got = call(w, "project_get", json!({ "id": id })).unwrap();
    assert_eq!(got["entries"][0]["inputs"]["l"]["unit"], "m");
    let list = call(w, "projects", json!({})).unwrap();
    assert_eq!(list["projects"][0]["entries"], 2);

    let dir = invoke(w, "export_dir", json!({})).unwrap();
    assert_eq!(dir.as_str().unwrap(), a.dir.path().display().to_string());
    let out = a.dir.path().join("mock.pdf");
    let e = call(
        w,
        "export_pdf",
        json!({ "project": id, "path": out, "lang": "en" }),
    )
    .unwrap();
    let n = e["pages"].as_u64().unwrap();
    assert!(n >= 3, "{n}");
    let doc = lopdf::Document::load(&out).unwrap();
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    assert_eq!(pages.len() as u64, n);
    let text = doc
        .extract_text(&pages)
        .unwrap()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("Mock project"), "{text}");
    assert!(text.contains("Feeder"), "{text}");
    assert!(text.contains("0.7283 %"), "{text}");
    assert!(text.contains(&format!("Page {n} of {n}")), "{text}");
    let again = call(w, "export_pdf", json!({ "project": id, "path": out })).unwrap_err();
    assert!(again.as_str().unwrap().starts_with("exists:"), "{again}");
    call(
        w,
        "export_pdf",
        json!({ "project": id, "entry": eid, "path": out, "overwrite": true }),
    )
    .unwrap();
    assert!((lopdf::Document::load(&out).unwrap().get_pages().len() as u64) < n);
    assert!(!std::fs::read_dir(a.dir.path()).unwrap().any(|f| f
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains(".tmp")));
}

#[test]
fn unknown_commands_and_bad_arguments_are_refused() {
    let a = app();
    let e = call(&a.win, "delete_everything", json!({})).unwrap_err();
    assert_eq!(e, json!("unknown command delete_everything"));
    assert!(call(&a.win, "project_get", json!({ "id": "../../etc/passwd" })).is_err());
    assert!(call(
        &a.win,
        "calculate",
        json!({ "calc": "nope", "mode": "", "inputs": {} })
    )
    .is_err());
    assert!(invoke(&a.win, "not_registered", json!({})).is_err());
    assert_eq!(COMMANDS.len(), 17);
}

#[test]
fn sweep_csv_and_comparison_through_ipc() {
    let a = app();
    let w = &a.win;
    let inputs =
        |r: &str| json!({ "U": { "value": "230", "unit": "V" }, "R": { "value": r, "unit": "Ω" } });
    let sweep = json!({ "calc": "ohm", "mode": "I", "inputs": inputs("100"), "vary": "R", "from": "0", "to": "200", "points": 3 });
    let s = call(w, "sweep", sweep.clone()).unwrap();
    assert_eq!(s["rows"][0]["ok"], false);
    assert_eq!(s["rows"][1]["cells"][0]["text"], "2.300");
    let mut csv = sweep;
    csv["path"] = json!(a.dir.path().join("a.csv"));
    call(w, "export_csv", csv.clone()).unwrap();
    let e = call(w, "export_csv", csv).unwrap_err();
    assert!(e.as_str().unwrap().starts_with("exists:"), "{e}");
    let p = call(w, "project_create", json!({ "name": "P" })).unwrap();
    let variants =
        json!([{ "name": "A", "inputs": inputs("100") }, { "name": "B", "inputs": inputs("50") }]);
    let c = call(
        w,
        "compare",
        json!({ "calc": "ohm", "mode": "I", "variants": variants }),
    )
    .unwrap();
    assert_eq!(c["results"][0]["cells"][1]["diff"], "+2.300 A");
    let saved = call(
        w,
        "comparison_save",
        json!({ "project": p["id"], "comparison": { "name": "V", "calc": "ohm", "mode": "I", "variants": variants } }),
    )
    .unwrap();
    let left = call(
        w,
        "comparison_delete",
        json!({ "project": p["id"], "id": saved["id"] }),
    )
    .unwrap();
    assert!(left.get("comparisons").is_none());
}
