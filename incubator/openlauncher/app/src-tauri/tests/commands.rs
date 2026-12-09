use openlauncher_app_lib::{with_commands, Ctx};
use openlauncher_core::env::{Env, Os};
use openlauncher_core::launch::{Child, Plan, Spawner};
use openlauncher_core::service::{Host, Wait};
use serde_json::{json, Value};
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

#[derive(Default)]
struct Fake(Mutex<Vec<Plan>>);
struct Done;
impl Child for Done {
    fn wait(&mut self) -> std::io::Result<Option<i32>> {
        Ok(Some(0))
    }
    fn id(&self) -> u32 {
        1
    }
}
impl Spawner for Fake {
    fn spawn(&self, plan: &Plan) -> std::io::Result<Box<dyn Child>> {
        self.0.lock().unwrap().push(plan.clone());
        Ok(Box::new(Done))
    }
}

struct App {
    dir: tempfile::TempDir,
    fake: Arc<Fake>,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let lib = root.join("ext");
    std::fs::create_dir_all(lib.join("steamapps")).unwrap();
    std::fs::write(
        lib.join("steamapps/appmanifest_620.acf"),
        "// SYNTHETIC FIXTURE\n\"AppState\" { \"appid\" \"620\" \"name\" \"Portal 2\" \"installdir\" \"Portal 2\" \"StateFlags\" \"4\" }",
    )
    .unwrap();
    let fake = Arc::new(Fake::default());
    let host = Host::new(
        dir.path().join("data"),
        Env::under(&root, Os::current()),
        fake.clone(),
        Wait::Background,
    );
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    a.manage(Ctx::new(host));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App {
        dir,
        fake,
        _app: a,
        win,
    }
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

fn err_code(e: Value) -> String {
    serde_json::from_str::<Value>(e.as_str().unwrap()).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn library_and_store_detection_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let lib = call(w, "library", json!({})).unwrap();
    assert_eq!(lib["games"], json!([]));
    assert_eq!(lib["stores"].as_array().unwrap().len(), 5);
    assert!(lib["stores"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["found"] == false));
    let ext = a.dir.path().join("root").join("ext");
    call(
        w,
        "save_settings",
        json!({ "extra_dirs": { "steam": [ext] } }),
    )
    .unwrap();
    let lib = call(w, "library", json!({})).unwrap();
    assert_eq!(lib["games"][0]["key"], "steam:620");
    call(
        w,
        "set_favourite",
        json!({ "key": "steam:620", "favourite": true }),
    )
    .unwrap();
    call(
        w,
        "set_tags",
        json!({ "key": "steam:620", "tags": ["Puzzle"] }),
    )
    .unwrap();
    let g = call(w, "game", json!({ "key": "steam:620" })).unwrap();
    assert_eq!(g["game"]["favourite"], true);
    assert_eq!(g["plan"]["url"], "steam://rungameid/620");
    assert_eq!(
        err_code(call(w, "frobnicate", json!({})).unwrap_err()),
        "unknown_command"
    );
}

#[test]
fn manual_launch_needs_confirmation_through_tauri_ipc() {
    let a = app();
    let w = &a.win;
    let r = call(
        w,
        "save_entry",
        json!({ "entry": { "name": "Tool", "program": "/opt/tool/run", "args": "--fast" } }),
    )
    .unwrap();
    let key = r["key"].as_str().unwrap().to_string();
    let p = call(w, "launch_plan", json!({ "key": key })).unwrap();
    assert_eq!(p["confirmed"], false);
    let fp = p["plan"]["fingerprint"].clone();
    assert_eq!(
        err_code(call(w, "launch", json!({ "key": key, "fingerprint": fp })).unwrap_err()),
        "confirm_required"
    );
    assert!(a.fake.0.lock().unwrap().is_empty());
    call(
        w,
        "launch",
        json!({ "key": key, "fingerprint": fp, "confirm": true }),
    )
    .unwrap();
    assert_eq!(a.fake.0.lock().unwrap()[0].args, vec!["--fast"]);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let s = call(w, "sessions", json!({ "key": key })).unwrap();
        if s[0]["end"].is_i64() {
            assert_eq!(s[0]["exit"], 0);
            break;
        }
        assert!(std::time::Instant::now() < end, "session end not recorded");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let out = a.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let e = call(w, "export", json!({ "dir": out })).unwrap();
    assert_eq!(e["entries"], 1);
}
