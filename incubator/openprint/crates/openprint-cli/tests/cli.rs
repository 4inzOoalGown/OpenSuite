use openprint_fake::{Auth, Fake, Kind};
use serde_json::Value;
use std::process::Command;

fn run(data: &std::path::Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_openprint"))
        .arg("--data")
        .arg(data)
        .args(args)
        .env("OPENPRINT_NO_KEYCHAIN", "1")
        .env("SYNTHETIC_KEY_VAR", "SYNTHETIC-KEY")
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn add_poll_and_list_printers() {
    let m = Fake::start(Kind::Moonraker, 0, Auth::None, 0.25).unwrap();
    let o = Fake::start(
        Kind::OctoPrint,
        0,
        Auth::ApiKey("SYNTHETIC-KEY".into()),
        0.25,
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (c, out, _) = run(dir.path(), &["add", "Voron", "moonraker", &m.url]);
    assert_eq!(c, 0, "{out}");
    let (c, _, err) = run(
        dir.path(),
        &[
            "add",
            "Ender",
            "octoprint",
            &o.url,
            "--auth",
            "api_key",
            "--secret-env",
            "SYNTHETIC_KEY_VAR",
        ],
    );
    assert_ne!(c, 0);
    assert!(err.contains("keychain"), "{err}");
    let (c, out, err) = run(
        dir.path(),
        &[
            "add",
            "Ender",
            "octoprint",
            &o.url,
            "--auth",
            "api_key",
            "--secret-env",
            "SYNTHETIC_KEY_VAR",
            "--allow-plaintext",
        ],
    );
    assert_eq!(c, 0, "{err}");
    assert!(
        out.contains("credential: file") && err.contains("UNENCRYPTED"),
        "{out}{err}"
    );
    assert!(!out.contains("SYNTHETIC-KEY") && !err.contains("SYNTHETIC-KEY"));
    let (c, out, _) = run(dir.path(), &["poll"]);
    assert_eq!(c, 0);
    assert!(
        out.contains("Voron") && out.contains("Ender") && out.matches("idle").count() == 2,
        "{out}"
    );
    assert!(out.contains("(unencrypted)"));
    let (_, out, _) = run(dir.path(), &["ipc", "printers", "{}"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"].as_array().unwrap().len(), 2);
    let (_, out, _) = run(dir.path(), &["ipc", "frobnicate", "{}"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v["err"].as_str().unwrap().contains("unknown_command"));
}

#[test]
fn check_reports_blocked_lines_and_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.gcode");
    std::fs::write(&bad, "; SYNTHETIC FIXTURE\nG28\nM500\n").unwrap();
    let (c, out, _) = run(dir.path(), &["check", bad.to_str().unwrap()]);
    assert_eq!(c, 2, "{out}");
    assert!(
        out.contains("line      3") && out.contains("firmware_save"),
        "{out}"
    );
    let good = dir.path().join("good.gcode");
    std::fs::write(&good, "; SYNTHETIC FIXTURE\nG28\nM104 S200\n").unwrap();
    let (c, out, _) = run(dir.path(), &["check", good.to_str().unwrap()]);
    assert_eq!(c, 0, "{out}");
}
