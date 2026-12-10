use openmesh3d_app_lib::{with_commands, Ctx};
use openmesh3d_core::service::Host;
use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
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
    a.manage(Ctx::new(Host::new(dir.path().join("data"))));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App { dir, _app: a, win }
}

fn req(cmd: &str, body: Value) -> InvokeRequest {
    InvokeRequest {
        cmd: cmd.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: ORIGIN.parse().unwrap(),
        body: InvokeBody::Json(body),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    }
}

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(w, req("call", json!({ "cmd": cmd, "args": args })))
        .map(|b| b.deserialize::<Value>().unwrap())
}

fn binary(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Vec<u8> {
    match get_ipc_response(w, req("binary", json!({ "cmd": cmd, "args": args }))).unwrap() {
        InvokeResponseBody::Raw(b) => b,
        InvokeResponseBody::Json(j) => panic!("expected raw bytes, got JSON {j}"),
    }
}

fn err_code(e: Value) -> String {
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_string()
}

fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

#[test]
fn open_analyze_repair_undo_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let file = a.dir.path().join("holed.obj");
    std::fs::write(&file, "# SYNTHETIC\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nv 0 0 1\nv 1 0 1\nv 0 1 1\nv 1 1 1\nf 1 3 4\nf 1 4 2\nf 1 2 6\nf 1 6 5\nf 3 7 8\nf 3 8 4\nf 1 5 7\nf 1 7 3\nf 2 4 8\nf 2 8 6\n").unwrap();
    let r = call(w, "open", json!({ "path": file })).unwrap();
    let id = r["objects"][0]["id"].clone();
    assert_eq!(r["objects"][0]["faces"], 10);
    let rep = call(w, "analyze", json!({ "id": id })).unwrap();
    assert_eq!(rep["report"]["holes"], 1);
    assert_eq!(rep["report"]["boundary_edges"], 4);
    assert_eq!(rep["report"]["closed"], false);
    let ov = binary(w, "overlay", json!({ "id": id, "kind": "boundary" }));
    assert_eq!(&ov[..4], b"OMOV");
    assert_eq!((u32le(&ov, 4), u32le(&ov, 8)), (1, 8));
    let fix = call(w, "repair", json!({ "id": id, "op": "fill_holes" })).unwrap();
    assert_eq!(fix["change"]["holes_filled"], 1);
    assert_eq!(fix["object"]["faces"], 12);
    assert_eq!(fix["object"]["can_undo"], "fill_holes");
    let rep = call(w, "analyze", json!({ "id": id })).unwrap();
    assert_eq!(rep["report"]["closed"], true);
    assert!((rep["report"]["volume"].as_f64().unwrap() - 1.0).abs() < 1e-12);
    let buf = binary(w, "mesh_buffer", json!({ "id": id }));
    assert_eq!(&buf[..4], b"OM3D");
    assert_eq!((u32le(&buf, 8), u32le(&buf, 12)), (8, 12));
    assert_eq!(buf.len(), 48 + 8 * 12 + 12 * 12);
    let u = call(w, "undo", json!({ "id": id })).unwrap();
    assert_eq!(u["object"]["faces"], 10);
    assert_eq!(u["object"]["can_redo"], "fill_holes");
    let out = a.dir.path().join("fixed.3mf");
    call(w, "redo", json!({ "id": id })).unwrap();
    let e = call(
        w,
        "export",
        json!({ "ids": [id], "path": out, "unit": "millimeter" }),
    )
    .unwrap();
    assert!(e["bytes"].as_u64().unwrap() > 200);
    let back = call(w, "open", json!({ "path": out })).unwrap();
    assert_eq!(back["objects"][0]["faces"], 12);
    assert_eq!(back["objects"][0]["unit"], "millimeter");
}

#[test]
fn boolean_printability_and_errors_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let c1 = call(w, "add_primitive", json!({ "kind": "cube", "size": 10.0 })).unwrap();
    let c2 = call(w, "add_primitive", json!({ "kind": "cube", "size": 10.0 })).unwrap();
    call(
        w,
        "transform",
        json!({ "id": c2["id"], "translate": [5.0, 5.0, 5.0] }),
    )
    .unwrap();
    let u = call(
        w,
        "boolean",
        json!({ "a": c1["id"], "b": c2["id"], "op": "union" }),
    )
    .unwrap();
    let rep = call(w, "analyze", json!({ "id": u["object"]["id"] })).unwrap();
    assert!((rep["report"]["volume"].as_f64().unwrap() - 1875.0).abs() < 1e-6);
    let p = call(w, "printability", json!({ "id": c1["id"] })).unwrap();
    assert_eq!(p["report"]["verdict"], "ok");
    call(w, "save_settings", json!({ "print": { "min_wall_mm": 0.8, "overhang_deg": 45.0, "min_feature_mm": 0.4, "build_mm": [5.0, 5.0, 5.0], "max_overhang_percent": 10.0 } })).unwrap();
    let p = call(w, "printability", json!({ "id": c1["id"] })).unwrap();
    assert_eq!(p["report"]["verdict"], "fail");
    assert!(a.dir.path().join("data/settings.json").exists());
    let s = call(
        w,
        "section",
        json!({ "id": c1["id"], "origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0] }),
    )
    .unwrap();
    assert!((s["area"].as_f64().unwrap() - 100.0).abs() < 1e-9);
    let hit = call(
        w,
        "pick",
        json!({ "origin": [2.0, 2.0, 50.0], "dir": [0.0, 0.0, -1.0] }),
    )
    .unwrap();
    assert!((hit["hit"]["point"][2].as_f64().unwrap() - 15.0).abs() < 1e-9);
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
    assert_eq!(
        err_code(call(w, "analyze", json!({ "id": 999 })).unwrap_err()),
        "no_object"
    );
    assert_eq!(
        err_code(
            call(
                w,
                "open",
                json!({ "path": a.dir.path().join("missing.stl") })
            )
            .unwrap_err()
        ),
        "io"
    );
}
