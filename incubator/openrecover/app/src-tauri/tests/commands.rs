#[path = "../../../crates/openrecover-core/tests/fixtures/mod.rs"]
mod fixtures;

use fixtures::*;
use openrecover_app_lib::{with_commands, Ctx};
use openrecover_core::Kind;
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
    fx: Fx,
    img: Image,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app(free: Option<u64>) -> App {
    let mut img = Image::new(51);
    let mut rng = Rng::new(52);
    img.filler(4000);
    img.put(Kind::Png, &png(&mut rng, 6000));
    img.filler(4000);
    img.put(Kind::Pdf, &pdf(&mut rng, 3000));
    img.filler(4000);
    let fx = setup(&img.data);
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let ctx = Ctx::new(fx.dir.path().join("data"));
    a.manage(match free {
        Some(n) => ctx.with_free_space(n),
        None => ctx,
    });
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        fx,
        img,
        _app: a,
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
fn recovery_history_preview_and_thumbnail() {
    let a = app(None);
    let w = &a.win;
    assert_eq!(
        call(w, "defaults", json!({})).unwrap()["kinds"]
            .as_array()
            .unwrap()
            .len(),
        15
    );
    let s = call(w, "check_source", json!({ "path": a.fx.image })).unwrap();
    assert_eq!(s["size"], a.img.data.len());
    assert!(
        call(w, "check_output", json!({ "path": a.fx.out })).unwrap()["free"]
            .as_u64()
            .unwrap()
            > 0
    );
    let r = call(
        w,
        "recover",
        json!({ "source": a.fx.image, "output": a.fx.out, "kinds": ["png", "pdf", "jpeg"], "caps": { "pdf": 1 << 20 } }),
    )
    .unwrap();
    assert_eq!(r["outcome"], "completed");
    let files = r["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["type"], "png");
    assert_eq!(files[1]["type"], "pdf");
    assert!(files.iter().all(|f| f["status"] == "complete"));
    assert_eq!(files[1]["sha256"], sha(&a.img.placed[1].2));
    let id = r["id"].as_str().unwrap();
    let h = call(w, "history", json!({})).unwrap();
    assert_eq!(h.as_array().unwrap().len(), 1);
    assert_eq!(h[0]["id"], id);
    assert_eq!(
        call(w, "load_run", json!({ "id": id })).unwrap()["files"],
        r["files"]
    );
    let png_at = a.img.placed[0].0;
    let p = call(w, "preview", json!({ "id": id, "offset": png_at })).unwrap();
    assert!(p["hex"]
        .as_str()
        .unwrap()
        .starts_with("89504e470d0a1a0a0000000d49484452"));
    assert_eq!(p["hex"].as_str().unwrap().len(), 512);
    let t = call(w, "thumbnail", json!({ "id": id, "offset": png_at })).unwrap();
    assert!(t.as_str().unwrap().starts_with("data:image/png;base64,"));
    let t = call(
        w,
        "thumbnail",
        json!({ "id": id, "offset": a.img.placed[1].0 }),
    )
    .unwrap();
    assert!(t.is_null());
}

#[test]
fn devices_and_bad_output_are_refused() {
    let a = app(None);
    let e = call(
        &a.win,
        "recover",
        json!({ "source": "/dev/sda", "output": a.fx.out, "kinds": ["png"] }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("Make an image first"), "{e}");
    let e = call(
        &a.win,
        "recover",
        json!({ "source": a.fx.image, "output": a.fx.image, "kinds": ["png"] }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("is the image itself"), "{e}");
    let e = call(
        &a.win,
        "check_output",
        json!({ "path": a.fx.out.join("nope") }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("does not exist"), "{e}");
}

#[test]
fn no_space_is_reported() {
    let a = app(Some(10));
    let e = call(
        &a.win,
        "recover",
        json!({ "source": a.fx.image, "output": a.fx.out, "kinds": ["png"] }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("not enough free space"), "{e}");
    assert!(std::fs::read_dir(&a.fx.out).unwrap().next().is_none());
}

#[test]
fn stale_cancel_does_not_stop_the_next_recovery() {
    let a = app(None);
    call(&a.win, "cancel", json!({})).unwrap();
    let r = call(
        &a.win,
        "recover",
        json!({ "source": a.fx.image, "output": a.fx.out, "kinds": ["png"] }),
    )
    .unwrap();
    assert_eq!(r["outcome"], "completed");
    assert_eq!(r["files"].as_array().unwrap().len(), 1);
}

#[test]
fn file_system_analysis_preview_and_recovery() {
    use std::io::Read;
    let a = app(None);
    let w = &a.win;
    let gz = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/openrecover-core/tests/images/gpt-ntfs.img.gz");
    let mut b = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(gz).unwrap())
        .read_to_end(&mut b)
        .unwrap();
    let image = a.fx.dir.path().join("gpt-ntfs.img");
    std::fs::write(&image, &b).unwrap();
    let r = call(w, "fs_analyze", json!({ "source": image })).unwrap();
    assert_eq!(r["table"]["scheme"], "gpt");
    let e = r["volumes"][0]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "frag.txt")
        .unwrap()
        .clone();
    let p = call(
        w,
        "fs_preview",
        json!({ "source": image, "partition": 1, "id": e["id"] }),
    )
    .unwrap();
    assert!(p["hex"].as_str().unwrap().starts_with("6e66726167"));
    let rep = call(
        w,
        "fs_recover",
        json!({ "source": image, "output": a.fx.out, "partition": 1, "ids": [e["id"]] }),
    )
    .unwrap();
    assert_eq!(rep["outcome"], "completed");
    let f = &rep["files"][0];
    let got = std::fs::read(
        std::path::Path::new(rep["output"].as_str().unwrap()).join(f["file"].as_str().unwrap()),
    )
    .unwrap();
    assert_eq!(sha(&got), f["sha256"].as_str().unwrap());
    assert_eq!(got.len(), 38500);
    let h = call(w, "history", json!({})).unwrap();
    assert_eq!(h[0]["mode"], "filesystem");
    let err = call(w, "fs_analyze", json!({ "source": "/dev/sda" })).unwrap_err();
    assert!(err.as_str().unwrap().contains("raw device"));
    assert_eq!(sha(&std::fs::read(&image).unwrap()), sha(&b));
}

#[test]
fn imaging_copies_verifies_and_refuses_devices_and_overwrites() {
    let a = app(None);
    let w = &a.win;
    let id = call(w, "image_source", json!({ "source": a.fx.image })).unwrap();
    assert_eq!(id["size"], a.img.data.len());
    let dest = a.fx.dir.path().join("copy.img");
    assert!(call(w, "image_status", json!({ "destination": dest }))
        .unwrap()
        .is_null());
    let r = call(
        w,
        "image_create",
        json!({ "source": a.fx.image, "destination": dest }),
    )
    .unwrap();
    assert_eq!(r["outcome"], "completed");
    assert_eq!(r["verified"], true);
    assert_eq!(r["source_unchanged"], true);
    assert_eq!(r["sha256"], sha(&a.img.data));
    assert_eq!(std::fs::read(&dest).unwrap(), a.img.data);
    let side = std::fs::read_to_string(a.fx.dir.path().join("copy.img.sha256")).unwrap();
    assert_eq!(side, format!("{}  copy.img\n", sha(&a.img.data)));
    assert!(a.fx.dir.path().join("copy.img.imaging.json").exists());
    let e = call(
        w,
        "image_create",
        json!({ "source": a.fx.image, "destination": dest }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("exists"), "{e}");
    let e = call(
        w,
        "image_create",
        json!({ "source": a.fx.image, "destination": a.fx.image }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("source"), "{e}");
    let e = call(w, "image_source", json!({ "source": "/dev/sda" })).unwrap_err();
    assert!(
        e.as_str().unwrap().contains("physical devices is disabled"),
        "{e}"
    );
    assert_eq!(sha(&std::fs::read(&a.fx.image).unwrap()), sha(&a.img.data));
}

#[test]
fn scan_preview_and_selected_recovery() {
    let a = app(None);
    let w = &a.win;
    let s = call(
        w,
        "scan",
        json!({ "source": a.fx.image, "kinds": ["png", "pdf"], "caps": null }),
    )
    .unwrap();
    assert_eq!(s["files"].as_array().unwrap().len(), 2);
    assert!(std::fs::read_dir(&a.fx.out).unwrap().next().is_none());
    let f = &s["files"][0];
    let p = call(
        w,
        "preview_file",
        json!({ "source": a.fx.image, "offset": f["offset"], "length": f["length"] }),
    )
    .unwrap();
    assert!(p["image"].as_str().unwrap().starts_with("data:image/png"));
    let r = call(
        w,
        "recover_selected",
        json!({ "source": a.fx.image, "output": a.fx.out, "kinds": s["kinds"], "caps": s["caps"], "by_type": true,
            "items": [{ "offset": f["offset"], "length": f["length"], "type": f["type"] }] }),
    )
    .unwrap();
    assert_eq!(r["outcome"], "completed");
    assert_eq!(r["files"].as_array().unwrap().len(), 1);
    assert!(r["files"][0]["file"].as_str().unwrap().starts_with("png/"));
    assert_eq!(r["files"][0]["sha256"], sha(&a.img.placed[0].2));
    assert_eq!(r["selection"]["files"], 1);
    let e = call(
        w,
        "scan",
        json!({ "source": "/dev/sda", "kinds": ["png"], "caps": null }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("raw device"), "{e}");
    let h = call(w, "history", json!({})).unwrap();
    assert_eq!(h.as_array().unwrap().len(), 1);
}
