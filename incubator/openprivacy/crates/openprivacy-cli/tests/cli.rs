use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn run(data: &Path, args: &[&str]) -> (bool, String, String) {
    run_with(data, None, args)
}

fn run_with(data: &Path, fake: Option<&Path>, args: &[&str]) -> (bool, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_openprivacy"));
    match fake {
        Some(f) => c.env("OPENPRIVACY_FAKE_REGISTRY", f),
        None => c.env_remove("OPENPRIVACY_FAKE_REGISTRY"),
    };
    let o = c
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
        assert_eq!(inv["items"].as_array().unwrap().len(), 15);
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

const FAKE: &str = r#"{
  "description": "simulated registry for the CLI test",
  "keys": {
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced": { "Start_TrackProgs": { "type": 4, "data": "01000000" } },
    "HKCU\\Software\\Microsoft\\Speech_OneCore\\Settings\\OnlineSpeechPrivacy": { "HasAccepted": { "type": 4, "data": "01000000" } },
    "HKLM\\SOFTWARE\\Policies\\Microsoft\\InputPersonalization": { "AllowInputPersonalization": { "type": 4, "data": "00000000" } }
  }
}"#;

fn fake_value(f: &Path, key: &str, name: &str) -> Value {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
    v["keys"][key][name].clone()
}

#[test]
fn change_flow_with_plan_id_approval_on_a_simulated_registry() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("fake.json");
    std::fs::write(&f, FAKE).unwrap();
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    let (ok, out, err) = run_with(d.path(), Some(&f), &["change", "plan", "app_launches"]);
    assert!(ok, "{err}");
    assert!(out.contains(r"write:     HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\Start_TrackProgs = REG_DWORD 0x00000000 (0)"), "{out}");
    let id = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("plan id:"))
        .unwrap()
        .trim()
        .to_string();

    std::fs::write(&f, FAKE.replacen("01000000", "02000000", 1)).unwrap();
    let (ok, out, _) = run_with(d.path(), Some(&f), &["change", "apply", "--approve", &id]);
    assert!(
        !ok && out.contains("no longer matches the current state"),
        "{out}"
    );
    assert_eq!(fake_value(&f, key, "Start_TrackProgs")["data"], "02000000");

    std::fs::write(&f, FAKE).unwrap();
    let (ok, out, err) = run_with(d.path(), Some(&f), &["change", "apply", "--approve", &id]);
    assert!(ok, "{out}{err}");
    assert!(
        out.starts_with("Changed and verified by reading back"),
        "{out}"
    );
    assert_eq!(
        fake_value(&f, key, "Start_TrackProgs"),
        json!({ "type": 4, "data": "00000000" })
    );
    let journal: Value = serde_json::from_str(
        &std::fs::read_to_string(d.path().join("changes").join("journal.json")).unwrap(),
    )
    .unwrap();
    let e = &journal["entries"][0];
    assert_eq!(e["state"], "applied");
    assert_eq!(
        e["original"],
        json!({ "existed": true, "type": 4, "type_name": "REG_DWORD", "data": "01000000", "display": "1 (REG_DWORD 0x00000001)" })
    );

    let (ok, out, _) = run_with(d.path(), Some(&f), &["change", "plan", "online_speech"]);
    assert!(
        !ok && out.contains("REFUSED:   Managed by your organisation"),
        "{out}"
    );
    let (ok, out, _) = run_with(
        d.path(),
        Some(&f),
        &["change", "apply", "--approve", "online_speech-000000000000"],
    );
    assert!(!ok && out.contains("Managed by your organisation"), "{out}");
    assert_eq!(
        fake_value(
            &f,
            r"HKCU\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy",
            "HasAccepted"
        )["data"],
        "01000000"
    );

    let entry = e["id"].as_str().unwrap();
    let (ok, out, _) = run_with(
        d.path(),
        Some(&f),
        &["--lang", "de", "change", "restore", entry],
    );
    assert!(ok, "{out}");
    assert!(out.starts_with("Wiederhergestellt und geprüft"), "{out}");
    assert_eq!(fake_value(&f, key, "Start_TrackProgs")["data"], "01000000");
    let (ok, out, _) = run_with(d.path(), Some(&f), &["change", "journal"]);
    assert!(ok && out.contains("restored"), "{out}");
}

#[cfg(not(windows))]
#[test]
fn changes_are_not_available_without_windows() {
    let d = tempfile::tempdir().unwrap();
    let (ok, _, err) = run(d.path(), &["change", "plan", "language_list"]);
    assert!(
        !ok && err.contains("Changes are not available on this system"),
        "{err}"
    );
    let v = ipc(
        d.path(),
        "change_apply",
        json!({ "approve": "language_list-000000000000" }),
    );
    assert!(v["err"]
        .as_str()
        .unwrap()
        .contains("not available on this system"));
}

#[test]
fn snapshots_notice_a_setting_that_was_switched_back() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("fake.json");
    std::fs::write(&f, FAKE).unwrap();
    let call = |cmd: &str, args: Value| -> Value {
        let (ok, out, err) = run_with(d.path(), Some(&f), &["ipc", cmd, &args.to_string()]);
        assert!(ok, "{err}");
        let v: Value = serde_json::from_str(&out).unwrap();
        assert!(v["err"].is_null(), "{v}");
        v["ok"].clone()
    };
    assert_eq!(call("snapshot_check", json!({}))["state"], "first");
    let plan = call("change_plan", json!({ "setting": "app_launches" }));
    let o = call("change_apply", json!({ "approve": plan["plan_id"] }));
    assert_eq!(o["ok"], true);
    assert!(o["snapshot_error"].is_null(), "{o}");
    assert_eq!(call("snapshot_check", json!({}))["state"], "unchanged");
    let l = call("snapshot_list", json!({}));
    assert_eq!(l["items"].as_array().unwrap().len(), 2);
    let sides = json!({ "lang": "de", "from": l["items"][1]["id"], "to": "now" });
    let c = call("snapshot_compare", sides);
    assert_eq!(c["changes"][0]["item"], "app_launches");
    assert_eq!(c["changes"][0]["after"], "Aus");
    assert_eq!(c["changes"][0]["by_app"], true);

    std::fs::write(&f, FAKE).unwrap();
    let k = call("snapshot_check", json!({}));
    assert_eq!((&k["state"], &k["changes"]), (&json!("changed"), &json!(1)));
    let c = call(
        "snapshot_compare",
        json!({ "from": k["from"], "to": k["to"] }),
    );
    assert_eq!(c["changes"][0]["by_app"], false);
    assert_eq!(c["changes"][0]["after"], "On");

    let store = Path::new(l["folder"].as_str().unwrap());
    assert!(store.starts_with(d.path().join("snapshots")));
    assert!(!d.path().join("snapshots").join("live").exists());
}
