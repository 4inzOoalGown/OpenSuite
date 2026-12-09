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
        7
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
