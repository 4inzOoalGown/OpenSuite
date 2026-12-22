use chrono::{Duration, Utc};
use openhub_app_lib::{with_commands, Ctx};
use openhub_core::catalog::{encode_public, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::{App, Artifact, ArtifactKind, Catalog, Channel, Release};
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::webview::InvokeRequest;
#[cfg(windows)]
const ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "tauri://localhost";

use tauri::{Listener, Manager, WebviewWindow, WebviewWindowBuilder};

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut w = zip::ZipWriter::new(&mut buf);
    for (n, d) in files {
        let opts = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
        w.start_file(*n, opts).unwrap();
        w.write_all(d).unwrap();
    }
    w.finish().unwrap();
    buf.into_inner()
}

fn release(repo: &Path, v: &str, size: usize) -> Release {
    let mut body = format!("#!/bin/sh\necho {v} > launched\n").into_bytes();
    body.resize(size.max(body.len()), b'#');
    let data = zip(&[("run.sh", &body)]);
    let name = format!("demo-{v}.zip");
    std::fs::write(repo.join(&name), &data).unwrap();
    Release {
        version: v.parse().unwrap(),
        channel: Channel::Stable,
        published: Utc::now(),
        notes: format!("demo {v}"),
        artifacts: vec![Artifact {
            platform: openhub_core::current_platform(),
            kind: ArtifactKind::Zip,
            url: name,
            size: data.len() as u64,
            sha256: sha256_hex(&data),
            entry: Some("run.sh".into()),
            publisher: None,
        }],
    }
}

struct Fx {
    secret: String,
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
    source: String,
    public: String,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
    events: Arc<Mutex<Vec<Value>>>,
}

fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let key = generate_key();
    let cat = Catalog {
        schema: 1,
        sequence: 1,
        issued: Utc::now() - Duration::hours(1),
        expires: Utc::now() + Duration::days(30),
        apps: vec![App {
            id: "demo".into(),
            name: "Demo".into(),
            category: "system".into(),
            summary: "Test".into(),
            homepage: String::new(),
            license: "MIT".into(),
            releases: vec![
                release(&repo, "1.0.0", 10),
                release(&repo, "1.1.0", 2_000_000),
            ],
        }],
    };
    std::fs::write(
        repo.join("catalog.json"),
        serde_json::to_vec(&cat.sign(&[&key]).unwrap()).unwrap(),
    )
    .unwrap();
    let root = dir.path().join("hub");
    let app = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    app.manage(Ctx::new(root.clone()));
    let win = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let events = Arc::new(Mutex::new(vec![]));
    let ev = events.clone();
    app.listen("progress", move |e| {
        ev.lock()
            .unwrap()
            .push(serde_json::from_str(e.payload()).unwrap())
    });
    Fx {
        source: repo.join("catalog.json").to_string_lossy().into(),
        public: serde_json::to_string(&encode_public(&key.verifying_key())).unwrap(),
        root,
        secret: openhub_core::catalog::encode_secret(&key),
        _dir: dir,
        _app: app,
        win,
        events,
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
    .map(|r| r.deserialize::<Value>().unwrap())
}

#[test]
fn setup_refresh_install_update_rollback_uninstall() {
    let fx = fixture();
    let w = &fx.win;
    assert_eq!(call(w, "get_status", json!({})).unwrap()["state"], "setup");

    let e = call(w, "setup_hub", json!({"args": {"source": fx.source, "keys": ["{not json"], "threshold": 1, "channel": "stable"}})).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("public key"), "{e}");
    let e = call(w, "setup_hub", json!({"args": {"source": fx.source, "keys": [fx.public], "threshold": 2, "channel": "stable"}})).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("threshold"), "{e}");
    let st = call(w, "setup_hub", json!({"args": {"source": fx.source, "keys": [fx.public], "threshold": 1, "channel": "stable"}})).unwrap();
    assert_eq!(st["state"], "ready");
    assert_eq!(st["overview"]["sequence"], Value::Null);

    let st = call(w, "refresh", json!({})).unwrap();
    assert_eq!(st["overview"]["sequence"], 1);
    assert_eq!(st["overview"]["apps"][0]["latest"]["version"], "1.1.0");

    let r = call(w, "install", json!({"id": "demo", "version": "1.0.0"})).unwrap();
    assert_eq!(
        r,
        json!({"kind": "installed", "id": "demo", "version": "1.0.0", "path": r["path"], "notes": [], "signature": null, "publisher": {"state": "unconfigured"}})
    );
    let r = call(w, "install", json!({"id": "demo"})).unwrap();
    assert_eq!(r["version"], "1.1.0");
    let ev = fx.events.lock().unwrap().clone();
    assert!(ev.len() >= 2, "progress events: {ev:?}");
    let last = ev.last().unwrap();
    assert_eq!(last["id"], "demo");
    assert_eq!(last["done"], last["total"]);

    let st = call(w, "get_status", json!({})).unwrap();
    let inst = &st["overview"]["apps"][0]["installed"];
    assert_eq!(inst["version"], "1.1.0");
    assert_eq!(
        inst["artifacts"]["1.1.0"]["sha256"],
        st["overview"]["apps"][0]["latest"]["sha256"]
    );
    assert!(inst["artifacts"]["1.0.0"]["sha256"].is_string());

    assert_eq!(call(w, "rollback", json!({"id": "demo"})).unwrap(), "1.0.0");
    let e = call(w, "rollback", json!({"id": "missing"})).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("not installed"));
    let e = call(w, "install", json!({"version": "1.0.0"})).unwrap_err();
    assert!(e.as_str().unwrap().contains("id"), "{e}");

    let h = call(w, "history", json!({})).unwrap();
    let actions: Vec<&str> = h
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["install", "update", "rollback"]);

    call(w, "uninstall", json!({"id": "demo"})).unwrap();
    assert!(!fx.root.join("apps/demo").exists());
}

#[test]
fn settings_and_launch() {
    let fx = fixture();
    let w = &fx.win;
    call(
        w,
        "setup_hub",
        json!({"args": {"source": fx.source, "keys": [fx.public], "channel": "stable"}}),
    )
    .unwrap();
    call(w, "refresh", json!({})).unwrap();
    let st = call(
        w,
        "configure",
        json!({"settings": {"channel": "experimental", "keep_installers": 5}}),
    )
    .unwrap();
    assert_eq!(st["overview"]["channel"], "experimental");
    assert_eq!(st["overview"]["keep_installers"], 5);
    let e = call(w, "configure", json!({"settings": {"keep_installers": 0}})).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("keep_installers"));
    let e = call(w, "configure", json!({"settings": {"threshold": 3}})).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("threshold"));
    let e = call(w, "launch", json!({"id": "demo"})).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("not installed"));
    call(w, "install", json!({"id": "demo", "version": "1.0.0"})).unwrap();
    if cfg!(unix) {
        let l = call(w, "launch", json!({"id": "demo"})).unwrap();
        assert!(l["pid"].as_u64().unwrap() > 0);
        let p = std::path::PathBuf::from(l["path"].as_str().unwrap());
        assert!(p.ends_with("run.sh"));
        let marker = p.parent().unwrap().join("launched");
        let t = std::time::Instant::now();
        while !marker.exists() && t.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(std::fs::read_to_string(marker).unwrap().trim(), "1.0.0");
    }
    let l = call(w, "local_apps", json!({})).unwrap();
    let e = call(w, "launch_local", json!({"name": "OpenCalc"})).unwrap_err();
    if cfg!(windows) {
        assert_eq!(l["supported"], true);
        assert_eq!(l["test_data"], false);
        assert_eq!(e["code"], "OH-NOT-FOUND");
        assert!(e["message"]
            .as_str()
            .unwrap()
            .contains("not installed on this computer"));
    } else {
        assert_eq!(l["supported"], false);
        assert!(l["reason"]
            .as_str()
            .unwrap()
            .contains("only exists on Windows"));
        assert_eq!(e["code"], "OH-REFUSED");
    }
    let h = call(w, "history", json!({})).unwrap();
    assert!(
        h.as_array()
            .unwrap()
            .iter()
            .any(|x| x["app"] == "OpenCalc" && x["action"] == "launch" && x["ok"] == false),
        "refused local start is in the history"
    );
}

#[test]
fn cancel_before_install_is_reset_and_busy_lock_is_reported() {
    let fx = fixture();
    let w = &fx.win;
    call(
        w,
        "setup_hub",
        json!({"args": {"source": fx.source, "keys": [fx.public], "channel": "stable"}}),
    )
    .unwrap();
    call(w, "refresh", json!({})).unwrap();
    call(w, "cancel", json!({})).unwrap();
    assert_eq!(
        call(w, "install", json!({"id": "demo"})).unwrap()["version"],
        "1.1.0",
        "a stale cancel does not stop the next install"
    );
    let lock = openhub_core::acquire_lock(&fx.root, "another window").unwrap();
    let e = call(w, "uninstall", json!({"id": "demo"})).unwrap_err();
    assert!(
        e["message"].as_str().unwrap().contains("busy")
            && e["message"].as_str().unwrap().contains("another window"),
        "{e}"
    );
    drop(lock);
    call(w, "uninstall", json!({"id": "demo"})).unwrap();
}

fn tuf_repo(fx: &Fx, legacy: bool) -> openhub_core::tuf::dev::DevRepo {
    use openhub_core::tuf::dev::{DevRepo, Options};
    let dir = fx._dir.path().join("tuf");
    let mut repo = DevRepo::create(
        &dir,
        Options {
            root_keys: if legacy {
                vec![openhub_core::catalog::decode_secret(&fx.secret).unwrap()]
            } else {
                vec![]
            },
            ..Options::default()
        },
    )
    .unwrap();
    let files = fx._dir.path().join("tuf-files");
    std::fs::create_dir_all(&files).unwrap();
    let rels: Vec<Release> = ["1.0.0", "2.0.0"]
        .iter()
        .map(|v| release(&files, v, 10))
        .collect();
    for r in &rels {
        let name = &r.artifacts[0].url;
        repo.add_target(name, &std::fs::read(files.join(name)).unwrap())
            .unwrap();
    }
    let doc = openhub_core::tuf::CatalogDocument {
        schema: 2,
        issued: Utc::now() - Duration::hours(1),
        apps: vec![App {
            id: "demo".into(),
            name: "Demo".into(),
            category: "system".into(),
            summary: "Test".into(),
            homepage: String::new(),
            license: "MIT".into(),
            releases: rels,
        }],
    };
    repo.add_target("catalog.json", &serde_json::to_vec(&doc).unwrap())
        .unwrap();
    repo.publish().unwrap();
    repo
}

#[test]
fn switch_to_tuf_keeps_installs_and_reports_trust_state() {
    let fx = fixture();
    let w = &fx.win;
    call(
        w,
        "setup_hub",
        json!({"args": {"source": fx.source, "keys": [fx.public], "channel": "stable"}}),
    )
    .unwrap();
    call(w, "refresh", json!({})).unwrap();
    call(w, "install", json!({"id": "demo", "version": "1.0.0"})).unwrap();
    let before =
        call(w, "get_status", json!({})).unwrap()["overview"]["apps"][0]["installed"].clone();
    assert_eq!(before["artifacts"]["1.0.0"]["metadata"], Value::Null);
    let repo = tuf_repo(&fx, true);

    let e = call(
        w,
        "use_tuf",
        json!({"args": {"source": repo.source(), "root": "{not json"}}),
    )
    .unwrap_err();
    assert!(
        e["message"]
            .as_str()
            .unwrap()
            .contains("root metadata cannot be read"),
        "{e}"
    );
    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(st["overview"]["format"], "signed");

    let st = call(w, "use_tuf", json!({"args": {"source": repo.source()}})).unwrap();
    let ov = &st["overview"];
    assert_eq!(ov["format"], "tuf");
    assert_eq!(ov["sequence"], 1);
    assert_eq!(ov["tuf"]["root"]["version"], 1);
    assert_eq!(ov["tuf"]["targets"]["threshold"], 2);
    assert_eq!(ov["tuf"]["test_repository"], true);
    assert_eq!(ov["source_status"][0]["source"], repo.source());
    assert_eq!(ov["source_status"][0]["status"]["error"], Value::Null);
    assert_eq!(ov["source_status"][0]["status"]["metadata"]["timestamp"], 1);
    assert_eq!(ov["apps"][0]["installed"], before);

    let r = call(w, "install", json!({"id": "demo"})).unwrap();
    assert_eq!(r["version"], "2.0.0");
    let st = call(w, "get_status", json!({})).unwrap();
    let inst = &st["overview"]["apps"][0]["installed"];
    assert_eq!(inst["artifacts"]["2.0.0"]["metadata"]["targets"], 1);
    assert_eq!(inst["artifacts"]["1.0.0"], before["artifacts"]["1.0.0"]);

    std::fs::write(repo.metadata_dir().join("timestamp.json"), b"{}").unwrap();
    let e = call(w, "refresh", json!({})).unwrap_err();
    assert!(
        e["message"]
            .as_str()
            .unwrap()
            .contains("update metadata refused"),
        "{e}"
    );
    let st = call(w, "get_status", json!({})).unwrap();
    let s0 = &st["overview"]["source_status"][0]["status"];
    assert!(s0["error"].as_str().unwrap().contains("timestamp"), "{s0}");
    assert!(s0["verified"].is_string());
    assert_eq!(st["overview"]["sequence"], 1);
    let h = call(w, "history", json!({})).unwrap();
    assert!(h.as_array().unwrap().iter().any(|e| e["action"] == "trust"));
}

#[test]
fn setup_with_a_tuf_root_file() {
    let fx = fixture();
    let w = &fx.win;
    let repo = tuf_repo(&fx, false);
    let root = String::from_utf8(repo.root_bytes().unwrap()).unwrap();
    let e = call(
        w,
        "setup_hub",
        json!({"args": {"source": repo.source(), "root": "{}", "channel": "stable"}}),
    )
    .unwrap_err();
    assert!(
        e["message"].as_str().unwrap().contains("root metadata"),
        "{e}"
    );
    let st = call(
        w,
        "setup_hub",
        json!({"args": {"source": repo.source(), "root": root, "channel": "stable"}}),
    )
    .unwrap();
    assert_eq!(st["overview"]["format"], "tuf");
    assert_eq!(st["overview"]["tuf"], Value::Null);
    let st = call(w, "refresh", json!({})).unwrap();
    assert_eq!(st["overview"]["tuf"]["snapshot"]["version"], 1);
    assert_eq!(st["overview"]["apps"][0]["latest"]["version"], "2.0.0");
}

#[test]
fn queue_stages_file_check_sources_and_error_codes_over_ipc() {
    let fx = fixture();
    let w = &fx.win;
    call(
        w,
        "setup_hub",
        json!({"args": {"source": fx.source, "keys": [fx.public], "channel": "stable"}}),
    )
    .unwrap();
    call(w, "refresh", json!({})).unwrap();
    let r = call(w, "queue_restore", json!({})).unwrap();
    assert_eq!(r["kept"], 0);
    let q = call(w, "queue_add", json!({"id": "demo", "version": "1.0.0"})).unwrap();
    assert_eq!(q["items"][0]["state"], "queued");
    let e = call(w, "queue_add", json!({"id": "demo", "version": null})).unwrap_err();
    assert_eq!(e["code"], "OH-REFUSED");
    let ran = call(w, "queue_run", json!({})).unwrap();
    assert_eq!(ran["item"]["state"], "done", "{ran}");
    let ev = fx.events.lock().unwrap().clone();
    let stages: Vec<&str> = ev.iter().filter_map(|e| e["stage"].as_str()).collect();
    let mut order = stages.clone();
    order.dedup();
    assert_eq!(order, ["download", "verify", "extract", "commit"], "{ev:?}");
    assert!(ev.iter().all(|e| e["item"] == ran["item"]["item"]));
    let none = call(w, "queue_run", json!({})).unwrap();
    assert!(none["item"].is_null());

    let c = call(w, "verify_files", json!({"id": "demo"})).unwrap();
    assert_eq!(c["state"], "intact");
    std::fs::write(fx.root.join("apps/demo/1.0.0/run.sh"), b"#!/bin/sh\n").unwrap();
    let st = call(w, "get_status", json!({})).unwrap();
    assert_eq!(st["overview"]["apps"][0]["files"]["state"], "changed");
    assert_eq!(st["overview"]["apps"][0]["update"], true);
    assert_eq!(st["overview"]["freshness"]["state"], "current");

    let p = call(w, "test_source", json!({"url": fx.source})).unwrap();
    assert_eq!(p["ok"], true);
    let e = call(
        w,
        "configure",
        json!({"settings": {"sources": [{"name": "A", "url": "ftp://x/c.json", "enabled": true}]}}),
    )
    .unwrap_err();
    assert_eq!(e["code"], "OH-INVALID");
    assert!(
        e["message"].as_str().unwrap().contains("source \"A\""),
        "{e}"
    );
    let e = call(w, "open_folder", json!({"path": fx.root.to_string_lossy()})).unwrap_err();
    assert!(
        matches!(e["code"].as_str(), Some("OH-REFUSED" | "OH-NOT-FOUND")),
        "{e}"
    );
}
