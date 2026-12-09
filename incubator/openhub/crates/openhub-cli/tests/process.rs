use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn run(root: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_openhub"));
    c.arg("--root").arg(root).args(args).stdin(Stdio::null());
    for (k, v) in env {
        c.env(k, v);
    }
    c.output().unwrap()
}

fn ok(o: &Output) -> String {
    assert!(
        o.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut w = zip::ZipWriter::new(&mut buf);
    for (n, d) in files {
        w.start_file(*n, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(d).unwrap();
    }
    w.finish().unwrap();
    buf.into_inner()
}

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn setup(versions: &[&str]) -> Env {
    setup_sized(versions, 0)
}

fn noise(n: usize) -> Vec<u8> {
    let mut x: u64 = 0x9e3779b97f4a7c15;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn setup_sized(versions: &[&str], size: usize) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let root = d.join("hub");
    let repo = d.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let s = |p: &Path| p.to_string_lossy().into_owned();
    ok(&run(
        &root,
        &[
            "keygen",
            "--secret",
            &s(&d.join("k.secret")),
            "--public",
            &s(&d.join("k.pub")),
        ],
        &[],
    ));
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let releases: Vec<_> = versions
        .iter()
        .map(|v| {
            let data = zip(&[("app.txt", v.as_bytes()), ("blob.bin", &noise(size))]);
            let name = format!("demo-{v}.zip");
            std::fs::write(repo.join(&name), &data).unwrap();
            let sha = ok(&run(&root, &["hash", &s(&repo.join(&name))], &[])).split_whitespace().next().unwrap().to_string();
            serde_json::json!({"version": v, "channel": "stable", "published": "2026-12-01T00:00:00Z",
                "artifacts": [{"platform": platform, "kind": "zip", "url": name, "size": data.len(), "sha256": sha, "entry": "app.txt"}]})
        })
        .collect();
    let cat = serde_json::json!({"schema": 1, "sequence": 1, "issued": "2026-12-01T00:00:00Z", "expires": "2099-01-01T00:00:00Z",
        "apps": [{"id": "demo", "name": "Demo", "category": "system", "summary": "Test app", "releases": releases}]});
    std::fs::write(d.join("catalog.json"), serde_json::to_vec(&cat).unwrap()).unwrap();
    ok(&run(
        &root,
        &[
            "sign",
            "--key",
            &s(&d.join("k.secret")),
            &s(&d.join("catalog.json")),
            "--out",
            &s(&repo.join("catalog.json")),
        ],
        &[],
    ));
    ok(&run(
        &root,
        &[
            "init",
            "--source",
            &s(&repo.join("catalog.json")),
            "--trust",
            &s(&d.join("k.pub")),
        ],
        &[],
    ));
    ok(&run(&root, &["refresh"], &[]));
    Env { _dir: dir, root }
}

fn state(root: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(root.join("state.json")).unwrap()).unwrap()
}

#[test]
fn another_process_holding_the_lock_is_reported_as_busy() {
    let e = setup(&["0.1.0"]);
    let lock = openhub_core::acquire_lock(&e.root, "install something in the test").unwrap();
    let o = run(&e.root, &["install", "demo", "-y"], &[]);
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("busy") && err.contains("install something in the test"),
        "{err}"
    );
    assert!(state(&e.root)["installed"].as_object().unwrap().is_empty());
    drop(lock);
    ok(&run(&e.root, &["install", "demo", "-y"], &[]));
}

#[test]
fn ipc_uses_the_shared_service() {
    let e = setup(&["0.1.0"]);
    let out: serde_json::Value = serde_json::from_str(&ok(&run(
        &e.root,
        &["ipc", "install", r#"{"id":"demo"}"#],
        &[],
    )))
    .unwrap();
    assert_eq!(out["ok"]["kind"], "installed");
    assert_eq!(out["ok"]["version"], "0.1.0");
    let st: serde_json::Value =
        serde_json::from_str(&ok(&run(&e.root, &["ipc", "get_status"], &[]))).unwrap();
    assert_eq!(st["ok"]["state"], "ready");
    assert_eq!(
        st["ok"]["overview"]["apps"][0]["installed"]["version"],
        "0.1.0"
    );
    let bad: serde_json::Value =
        serde_json::from_str(&ok(&run(&e.root, &["ipc", "nope"], &[]))).unwrap();
    assert!(bad["err"].as_str().unwrap().contains("unknown command"));
    let missing: serde_json::Value =
        serde_json::from_str(&ok(&run(&e.root, &["ipc", "rollback", "{}"], &[]))).unwrap();
    assert!(missing["err"].as_str().unwrap().contains("argument id"));
}

#[cfg(feature = "fault-injection")]
#[test]
fn killed_install_is_recovered_by_the_next_process() {
    for (point, expect) in [
        ("after-download", "0.1.0"),
        ("after-extract", "0.1.0"),
        ("after-move", "0.1.0"),
        ("after-state", "0.2.0"),
    ] {
        let e = setup(&["0.1.0", "0.2.0"]);
        ok(&run(
            &e.root,
            &["install", "demo", "--version", "0.1.0", "-y"],
            &[],
        ));
        let o = run(
            &e.root,
            &["install", "demo", "--version", "0.2.0", "-y"],
            &[("OPENHUB_FAULT", point)],
        );
        assert!(!o.status.success(), "{point}: process should have aborted");
        assert!(
            e.root.join("pending.json").exists(),
            "{point}: journal left behind"
        );
        ok(&run(&e.root, &["refresh"], &[]));
        assert!(!e.root.join("pending.json").exists(), "{point}");
        let st = state(&e.root);
        assert_eq!(st["installed"]["demo"]["version"], expect, "{point}");
        let dirs: Vec<String> = std::fs::read_dir(e.root.join("apps/demo"))
            .unwrap()
            .flatten()
            .map(|d| d.file_name().to_string_lossy().into())
            .collect();
        let mut dirs = dirs;
        dirs.sort();
        let want: Vec<String> = if expect == "0.2.0" {
            vec!["0.1.0".into(), "0.2.0".into()]
        } else {
            vec!["0.1.0".into()]
        };
        assert_eq!(dirs, want, "{point}");
        let left: Vec<String> = std::fs::read_dir(e.root.join("staging"))
            .unwrap()
            .flatten()
            .map(|d| d.file_name().to_string_lossy().into())
            .collect();
        assert!(
            left.iter()
                .all(|n| n.starts_with("demo-0.2.0-") && n.ends_with(".part")),
            "{point}: only a resumable download may stay: {left:?}"
        );
        let h = ok(&run(&e.root, &["history"], &[]));
        assert!(h.contains("recover"), "{point}: {h}");
        ok(&run(
            &e.root,
            &["install", "demo", "--version", "0.2.0", "-y"],
            &[],
        ));
    }
}

#[cfg(feature = "fault-injection")]
#[test]
fn killed_uninstall_is_completed_by_the_next_process() {
    let e = setup(&["0.1.0"]);
    ok(&run(&e.root, &["install", "demo", "-y"], &[]));
    let o = run(
        &e.root,
        &["uninstall", "demo", "-y"],
        &[("OPENHUB_FAULT", "uninstall-after-state")],
    );
    assert!(!o.status.success());
    assert!(e.root.join("apps/demo").exists());
    ok(&run(&e.root, &["refresh"], &[]));
    assert!(!e.root.join("apps/demo").exists());
    assert!(state(&e.root)["installed"].as_object().unwrap().is_empty());
}

#[test]
fn ipc_cancel_on_stdin_stops_the_download_cleanly() {
    let e = setup_sized(&["0.1.0"], 16 << 20);
    let mut c = Command::new(env!("CARGO_BIN_EXE_openhub"))
        .arg("--root")
        .arg(&e.root)
        .args(["ipc", "install", r#"{"id":"demo"}"#])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.as_mut().unwrap().write_all(b"cancel\n").unwrap();
    let o = c.wait_with_output().unwrap();
    let out: serde_json::Value = serde_json::from_str(&ok(&o)).unwrap();
    assert_eq!(out["err"], "cancelled", "{out}");
    assert!(state(&e.root)["installed"].as_object().unwrap().is_empty());
    assert!(!e.root.join("pending.json").exists());
    let staged = std::fs::read_dir(e.root.join("staging"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(staged, 0);
    let out: serde_json::Value = serde_json::from_str(&ok(&run(
        &e.root,
        &["ipc", "install", r#"{"id":"demo"}"#],
        &[],
    )))
    .unwrap();
    assert_eq!(out["ok"]["version"], "0.1.0");
}
