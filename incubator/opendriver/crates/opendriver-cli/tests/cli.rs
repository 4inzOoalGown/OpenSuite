use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn run(data: &Path, args: &[&str]) -> (bool, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_opendriver"))
        .arg("--data")
        .arg(data)
        .args(args)
        .env_remove("OPENDRIVER_SYS_ROOT")
        .env_remove("OPENDRIVER_PROC_MODULES")
        .env_remove("OPENDRIVER_IDS_DIR")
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
fn example_devices_table_flagged_and_json() {
    let d = tempfile::tempdir().unwrap();
    let (ok, out, err) = run(d.path(), &["--example", "devices"]);
    assert!(ok, "{err}");
    assert!(out.starts_with("Read-only inventory"));
    assert!(out.contains("FIXTURE: "));
    assert!(out.contains("code 10: This device cannot start."));
    assert!(out.trim_end().ends_with("25 devices"));
    let (ok, out, _) = run(
        d.path(),
        &[
            "--example",
            "--lang",
            "de",
            "devices",
            "--flagged",
            "--json",
        ],
    );
    assert!(ok);
    let v: Value = serde_json::from_str(&out).unwrap();
    let names: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 5, "{names:?}");
    assert!(names.contains(&"Example USB-SERIAL CH340 (COM5)"));
    let headphones = v
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["problem"]["code"] == 22)
        .unwrap();
    assert_eq!(
        headphones["problem"]["meaning"],
        "Dieses Gerät ist deaktiviert."
    );
}

#[test]
fn ipc_inventory_live_and_errors() {
    let d = tempfile::tempdir().unwrap();
    let v = ipc(d.path(), "inventory", json!({ "lang": "en" }));
    let inv = &v["ok"];
    assert_eq!(inv["origin"], "live");
    assert!(inv["read_only"]
        .as_str()
        .unwrap()
        .starts_with("Read-only inventory"));
    if cfg!(windows) {
        assert_eq!(inv["platform"], "windows");
    } else if cfg!(target_os = "linux") {
        assert_eq!(inv["platform"], "linux");
        assert!(inv["source"].as_str().unwrap().starts_with("/sys"));
    }
    let v = ipc(d.path(), "defaults", json!({}));
    assert!(v["ok"]["exports"].as_str().unwrap().ends_with("exports"));
    let v = ipc(d.path(), "nope", json!({}));
    assert_eq!(v["err"], "unknown command: nope");
    let v = ipc(
        d.path(),
        "inventory",
        json!({ "fixture": d.path().join("missing.json") }),
    );
    assert!(v["err"].as_str().unwrap().starts_with("cannot read"));
    std::fs::write(d.path().join("bad.json"), "{").unwrap();
    let v = ipc(
        d.path(),
        "inventory",
        json!({ "fixture": d.path().join("bad.json") }),
    );
    assert!(v["err"].as_str().unwrap().starts_with("invalid fixture"));
}

#[test]
fn exports_never_overwrite_without_consent() {
    let d = tempfile::tempdir().unwrap();
    let v = ipc(
        d.path(),
        "export",
        json!({ "format": "csv", "example": true }),
    );
    let p = v["ok"]["path"].as_str().unwrap().to_string();
    assert!(p.contains("exports") && p.ends_with(".csv"));
    assert_eq!(v["ok"]["devices"], 25);
    let csv = std::fs::read_to_string(&p).unwrap();
    assert!(csv.starts_with("\u{feff}name,class,bus,status"));

    let out = d.path().join("drivers.json");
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
    assert!(stdout.contains("drivers.json"));
    let j: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(j["app"], "OpenDriver");
    let (ok, _, err) = run(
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
    assert!(!ok && err.contains("file exists already"), "{err}");
    let (ok, _, _) = run(
        d.path(),
        &[
            "--example",
            "export",
            "--format",
            "json",
            "--overwrite",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok);
    let v = ipc(
        d.path(),
        "export",
        json!({ "format": "csv", "path": d.path().join("no/such/dir/x.csv") }),
    );
    assert!(v["err"]
        .as_str()
        .unwrap()
        .starts_with("folder does not exist"));
    let v = ipc(d.path(), "export", json!({ "format": "xml" }));
    assert_eq!(v["err"], "unknown export format: xml");
}
