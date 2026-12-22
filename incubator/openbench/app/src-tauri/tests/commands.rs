use openbench_app_lib::{with_commands, Ctx};
use openbench_core::service::Env;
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

fn app(temp: Option<f32>) -> App {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("disk")).unwrap();
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::with_env(
        Env::new(dir.path().join("data")).with_temp(temp),
    ));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App { dir, _app: a, win }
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

fn config(a: &App, tests: &[&str]) -> Value {
    json!({
        "profile": "custom", "tests": tests, "repetitions": 2, "warmup": false, "threads": 2, "memory_mib": 2,
        "temp_limit_c": 90.0, "work_divisor": 256,
        "storage": { "folder": a.dir.path().join("disk"), "file_mib": 16, "random_seconds": 0.2, "direct": true }
    })
}

#[test]
fn run_history_compare_export_and_delete() {
    let a = app(None);
    let w = &a.win;
    let d = call(w, "defaults", json!({})).unwrap();
    assert_eq!(d["tests"].as_array().unwrap().len(), 25);
    assert_eq!(
        d["methodology_version"],
        openbench_core::METHODOLOGY_VERSION
    );
    assert!(call(w, "methodology", json!({}))
        .unwrap()
        .as_str()
        .unwrap()
        .starts_with("# OpenBench methodology"));
    let s = call(
        w,
        "system_info",
        json!({ "folder": a.dir.path().join("disk") }),
    )
    .unwrap();
    assert!(s["logical_threads"].as_u64().unwrap() >= 1);
    assert!(s["storage"]["available"].as_u64().is_some());
    let f = call(
        w,
        "check_folder",
        json!({ "path": a.dir.path().join("disk") }),
    )
    .unwrap();
    assert!(f["io"]["mode"] == "direct" || f["io"]["mode"] == "cached");

    let tests = [
        "cpu.integer.multi",
        "memory.latency",
        "storage.seq_write",
        "storage.rand_read",
    ];
    let r = call(
        w,
        "run",
        json!({ "config": config(&a, &tests), "label": "mock" }),
    )
    .unwrap();
    assert_eq!(r["outcome"], "completed", "{}", r["error"]);
    assert_eq!(r["label"], "mock");
    assert_eq!(r["tests"].as_array().unwrap().len(), 4);
    assert_eq!(r["tests"][0]["threads"], 2);
    assert!(r["tests"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["stats"]["n"] == 2));
    assert_eq!(r["storage"]["removed"], true);
    assert_eq!(
        std::fs::read_dir(a.dir.path().join("disk"))
            .unwrap()
            .count(),
        0
    );
    let r2 = call(w, "run", json!({ "config": config(&a, &tests[..2]) })).unwrap();
    let (ia, ib) = (r["id"].as_str().unwrap(), r2["id"].as_str().unwrap());

    let h = call(w, "history", json!({})).unwrap();
    assert_eq!(h.as_array().unwrap().len(), 2);
    assert_eq!(
        call(w, "load_run", json!({ "id": ia })).unwrap()["tests"],
        r["tests"]
    );
    let c = call(w, "compare", json!({ "base": ia, "other": ib })).unwrap();
    assert_eq!(c["rows"].as_array().unwrap().len(), 4);
    assert_eq!(
        c["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["verdict"] == "missing")
            .count(),
        2
    );
    let set = call(w, "compare", json!({ "base": [ia, ib], "other": [ib] })).unwrap();
    assert_eq!(set["base"].as_array().unwrap().len(), 2);
    assert_eq!(set["rule"]["min_samples"], 3);
    assert!(set["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["basis"] == "repetitions"));
    assert_eq!(
        call(w, "then_now", json!({})).unwrap()["status"],
        "no_reference"
    );
    call(w, "set_reference", json!({ "id": ia, "on": true })).unwrap();
    let t = call(w, "then_now", json!({ "id": ib })).unwrap();
    assert_eq!(t["status"], "compared", "{}", t["blocked"]);
    assert_eq!(t["reference"]["id"], ia);
    assert_eq!(t["overall"]["change"], "insufficient");
    let e = call(w, "export", json!({ "ids": [ia], "format": "csv" })).unwrap();
    assert_eq!(e["content"].as_str().unwrap().lines().count(), 5);
    let out = a.dir.path().join("out.json");
    call(
        w,
        "export",
        json!({ "ids": [ia, ib], "format": "json", "path": out }),
    )
    .unwrap();
    let arr: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(arr.as_array().unwrap().len(), 2);
    assert_eq!(
        call(w, "set_label", json!({ "id": ib, "label": "second" })).unwrap()["label"],
        "second"
    );
    call(w, "delete_run", json!({ "id": ia })).unwrap();
    assert_eq!(
        call(w, "history", json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(call(w, "load_run", json!({ "id": ia })).is_err());
}

#[test]
fn devices_are_refused_and_nothing_is_written() {
    let a = app(None);
    let mut c = config(&a, &["storage.seq_read"]);
    c["storage"]["folder"] = json!(if cfg!(windows) {
        "\\\\.\\PhysicalDrive0"
    } else {
        "/dev"
    });
    let e = call(&a.win, "run", json!({ "config": c })).unwrap_err();
    assert!(
        e.as_str().unwrap().contains("never opens raw devices"),
        "{e}"
    );
    let e = call(&a.win, "check_folder", json!({ "path": "/dev/sda" })).unwrap_err();
    assert!(
        e.as_str().unwrap().contains("never opens raw devices"),
        "{e}"
    );
    assert!(call(&a.win, "history", json!({}))
        .unwrap()
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn stale_cancel_does_not_stop_the_next_run() {
    let a = app(None);
    call(&a.win, "cancel", json!({})).unwrap();
    let r = call(
        &a.win,
        "run",
        json!({ "config": config(&a, &["cpu.sha256.single"]) }),
    )
    .unwrap();
    assert_eq!(r["outcome"], "completed");
}

#[test]
fn thermal_safeguard_through_the_command() {
    let a = app(Some(96.0));
    let r = call(
        &a.win,
        "run",
        json!({ "config": config(&a, &["cpu.integer.single", "storage.seq_write"]) }),
    )
    .unwrap();
    assert_eq!(r["outcome"], "thermal_stop");
    assert_eq!(r["thermal"]["start_c"], 96.0);
    assert_eq!(r["tests"][0]["status"], "stopped");
    assert_eq!(
        std::fs::read_dir(a.dir.path().join("disk"))
            .unwrap()
            .count(),
        0
    );
}
