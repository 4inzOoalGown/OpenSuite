use openmonitor_app_lib::{with_commands, Ctx};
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
fn sampling_starts_delivers_and_stops() {
    let app = with_commands(mock_builder())
        .manage(Ctx::default())
        .build(mock_context(noop_assets()))
        .unwrap();
    let w = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    assert_eq!(
        call(&w, "samples", json!({"since": -1})).unwrap(),
        json!([])
    );
    assert_eq!(call(&w, "start", json!({"interval_ms": 10})).unwrap(), 250);
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let s = call(&w, "samples", json!({"since": -1})).unwrap();
    let n = s.as_array().unwrap().len();
    assert!((2..=6).contains(&n), "{n} samples");
    assert!(s[0]["mem_total"].as_u64().unwrap() > 0);
    assert_eq!(s[0]["gpu"]["state"], "unavailable");
    let last = s[n - 1]["at_ms"].as_i64().unwrap();
    assert_eq!(
        call(&w, "samples", json!({"since": last})).unwrap(),
        json!([])
    );
    call(&w, "stop", json!({})).unwrap();
    let before = call(&w, "samples", json!({"since": -1}))
        .unwrap()
        .as_array()
        .unwrap()
        .len();
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(
        call(&w, "samples", json!({"since": -1}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        before
    );
}
