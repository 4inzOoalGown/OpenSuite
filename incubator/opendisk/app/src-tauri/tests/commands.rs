use opendisk_app_lib::{with_commands, Ctx};
use serde_json::{json, Value};
use std::path::Path;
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

struct Fx {
    dir: tempfile::TempDir,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn put(root: &Path, rel: &str, v: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, format!("{v}\n")).unwrap();
}

fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path().join("sys");
    put(&sys, "block/nvme0n1/size", "1000215216");
    put(&sys, "block/nvme0n1/device/model", "Example NVMe");
    put(&sys, "block/nvme0n1/nvme0n1p1/partition", "1");
    put(&sys, "block/nvme0n1/nvme0n1p1/start", "2048");
    put(&sys, "block/nvme0n1/nvme0n1p1/size", "1048576");
    put(&sys, "block/sda/size", "7814037168");
    std::fs::create_dir_all(dir.path().join("out")).unwrap();
    let app = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    app.manage(Ctx::new(dir.path().join("data"), Some(sys)).saving_to(dir.path().join("out")));
    let win = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    Fx {
        dir,
        _app: app,
        win,
    }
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

#[test]
fn inventory_comes_from_the_fixture_and_is_recorded() {
    let fx = fixture();
    let w = &fx.win;
    let inv = call(w, "get_inventory", json!({ "fixture": "/" })).unwrap();
    let source = inv["source"].as_str().unwrap().to_string();
    assert!(source.starts_with("fixture: "), "{source}");
    assert!(source.ends_with("sys"), "{source}");
    let devs = inv["devices"]["value"].as_array().unwrap();
    assert_eq!(devs.len(), 2);
    assert_eq!(devs[0]["partitions"][0]["start"], 2048 * 512);
    assert_eq!(
        devs[0]["health"]["nvme"]["percentage_used"]["code"],
        "needs_root"
    );
    assert_eq!(
        devs[1]["health"]["nvme"]["percentage_used"]["code"],
        "not_nvme"
    );

    call(w, "get_inventory", json!({})).unwrap();
    let h = call(w, "history", json!({ "source": source })).unwrap();
    assert_eq!(h.as_array().unwrap().len(), 2);
    assert_eq!(h[0]["devices"][0]["name"], "nvme0n1");
    let none = call(w, "history", json!({ "source": "this computer" })).unwrap();
    assert_eq!(none, json!([]));
    assert!(fx.dir.path().join("data/history.jsonl").exists());
}

#[test]
fn reports_are_exported_in_every_format() {
    let fx = fixture();
    for (f, ext, needle) in [
        ("json", "json", "\"devices\""),
        ("text", "txt", "OpenDisk report"),
        ("html", "html", "<h1>OpenDisk report</h1>"),
        ("csv", "csv", "source,collected_utc,device"),
    ] {
        let p = call(&fx.win, "export_report", json!({ "format": f })).unwrap();
        let p = p.as_str().unwrap();
        assert!(p.ends_with(&format!("opendisk-report.{ext}")), "{p}");
        assert!(std::fs::read_to_string(p).unwrap().contains(needle));
    }
    let e = call(&fx.win, "export_report", json!({ "format": "pdf" })).unwrap_err();
    assert!(e.as_str().unwrap().contains("unknown report format"), "{e}");
}
