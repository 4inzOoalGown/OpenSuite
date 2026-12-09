use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn run(data: &Path, args: &[&str]) -> (bool, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_openprivacy"))
        .arg("--data")
        .arg(data)
        .args(args)
        .env("XDG_CONFIG_HOME", data.join("cfg"))
        .env("XDG_CONFIG_DIRS", data.join("etc"))
        .env("XDG_DATA_HOME", data.join("share"))
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn ipc(data: &Path, cmd: &str, args: Value) -> Value {
    let (ok, out, err) = run(data, &["ipc", cmd, &args.to_string()]);
    assert!(ok, "{err}");
    serde_json::from_str(&out).unwrap()
}

#[test]
fn example_inventory_table_and_json() {
    let d = tempfile::tempdir().unwrap();
    let (ok, out, err) = run(d.path(), &["--example", "inventory"]);
    assert!(ok, "{err}");
    assert!(out.contains("FIXTURE: synthetic Windows 11 example"));
    assert!(out.contains("Required (1), set by policy"));
    assert!(out.contains(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection\AllowTelemetry = 1 (REG_DWORD 0x00000001)"));
    let (ok, out, _) = run(
        d.path(),
        &["--example", "--lang", "de", "inventory", "--json"],
    );
    assert!(ok);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["lang"], "de");
    assert_eq!(v["items"][2]["title"], "Werbe-ID");
}

#[test]
fn ipc_inventory_live_and_errors() {
    let d = tempfile::tempdir().unwrap();
    let v = ipc(d.path(), "inventory", json!({ "lang": "en" }));
    let inv = &v["ok"];
    assert_eq!(inv["origin"], "live");
    if cfg!(windows) {
        assert_eq!(inv["platform"], "windows");
        assert_eq!(inv["items"].as_array().unwrap().len(), 11);
    } else if cfg!(target_os = "linux") {
        assert_eq!(inv["platform"], "linux");
        assert!(inv["notice"]
            .as_str()
            .unwrap()
            .starts_with("Windows-only inventory; on Linux these checks are not available"));
        assert_eq!(inv["items"][0]["id"], "lx_autostart");
    }
    let v = ipc(d.path(), "nope", json!({}));
    assert_eq!(v["err"], "unknown command: nope");
    let v = ipc(
        d.path(),
        "inventory",
        json!({ "fixture": d.path().join("missing.json") }),
    );
    assert!(v["err"].as_str().unwrap().starts_with("cannot read"));
}

#[test]
fn exports_never_overwrite_without_consent() {
    let d = tempfile::tempdir().unwrap();
    let v = ipc(
        d.path(),
        "export",
        json!({ "format": "html", "example": true }),
    );
    let p = v["ok"]["path"].as_str().unwrap().to_string();
    assert!(p.contains("exports") && p.ends_with(".html"));
    let html = std::fs::read_to_string(&p).unwrap();
    assert!(html.contains("Fixture data") && html.contains("Advertising ID"));

    let out = d.path().join("report.json");
    let (ok, stdout, err) = run(
        d.path(),
        &[
            "--example",
            "export",
            "--format",
            "json",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert!(stdout.contains("report.json"));
    let j: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(j["app"], "OpenPrivacy");
    let (ok, _, err) = run(
        d.path(),
        &["--example", "export", "--out", out.to_str().unwrap()],
    );
    assert!(!ok && err.contains("file exists already"), "{err}");
    let (ok, _, _) = run(
        d.path(),
        &[
            "--example",
            "export",
            "--overwrite",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok);
    let v = ipc(
        d.path(),
        "export",
        json!({ "format": "html", "path": d.path().join("no/such/dir/x.html") }),
    );
    assert!(v["err"]
        .as_str()
        .unwrap()
        .starts_with("folder does not exist"));
    let v = ipc(d.path(), "export", json!({ "format": "xml" }));
    assert_eq!(v["err"], "unknown export format: xml");
}
