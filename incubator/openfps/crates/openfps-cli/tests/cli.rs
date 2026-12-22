use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../openfps-core/tests/fixtures")
        .join(name)
        .display()
        .to_string()
}

fn run(data: &std::path::Path, args: &[&str]) -> (bool, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_openfps"))
        .arg("--data")
        .arg(data)
        .args(args)
        .env("OPENFPS_SYNTHETIC", "1")
        .env("OPENFPS_FAKE_TELEMETRY", "1")
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn stats_of_a_file_without_storing() {
    let d = tempfile::tempdir().unwrap();
    let (ok, out, err) = run(d.path(), &["stats", &fixture("presentmon-1x.csv")]);
    assert!(ok, "{err}");
    assert!(
        out.contains("PresentMon 1.x (msBetweenPresents), process game.exe:1234"),
        "{out}"
    );
    assert!(out.contains("1 % low fps       33.3"), "{out}");
    assert!(out.contains("stutters          2"), "{out}");
    let (ok, out, _) = run(
        d.path(),
        &[
            "stats",
            "--json",
            &fixture("presentmon-2x.csv"),
            "--process",
            "Launcher.exe",
        ],
    );
    assert!(ok);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["frames"], 3);
    let (ok, _, err) = run(d.path(), &["stats", &fixture("unknown.csv")]);
    assert!(
        !ok && err.contains("neither a PresentMon CSV nor a MangoHud log"),
        "{err}"
    );
    assert!(
        !d.path().join("openfps.sqlite").exists()
            || run(d.path(), &["list", "--json"]).1.trim() == "[]"
    );
}

#[test]
fn import_list_export_and_ipc() {
    let d = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let (ok, o, err) = run(
        d.path(),
        &[
            "import",
            &fixture("Synthetic Game_2026-12-03_12-00-00.csv"),
            "--name",
            "Mango run",
        ],
    );
    assert!(ok, "{err}");
    assert!(
        o.contains("imported session 1: Mango run (150 frames"),
        "{o}"
    );
    let (_, o, _) = run(d.path(), &["list", "--json"]);
    let v: Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v[0]["source"], "mangohud_csv");
    let (ok, o, err) = run(
        d.path(),
        &[
            "export",
            "1",
            "--dir",
            out.path().to_str().unwrap(),
            "--format",
            "csv,md",
            "--lang",
            "de",
        ],
    );
    assert!(ok, "{err}");
    let files: Vec<&str> = o.lines().collect();
    assert_eq!(files.len(), 2);
    assert!(std::fs::read_to_string(files[1])
        .unwrap()
        .contains("Durchschnittliche FPS"));
    let (_, o, _) = run(d.path(), &["ipc", "session", "{\"id\":1}"]);
    let v: Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["ok"]["frametimes"].as_array().unwrap().len(), 150);
    let (_, o, _) = run(d.path(), &["ipc", "session", "{\"id\":99}"]);
    let v: Value = serde_json::from_str(&o).unwrap();
    assert!(v["err"].as_str().unwrap().contains("not_found"));
    let (ok, o, _) = run(d.path(), &["delete", "1"]);
    assert!(ok && o.contains("deleted session 1"));
}

#[test]
fn timed_record_with_the_synthetic_source() {
    let d = tempfile::tempdir().unwrap();
    let (ok, o, err) = run(
        d.path(),
        &[
            "record",
            "--source",
            "synthetic",
            "--duration",
            "1",
            "--name",
            "CLI run",
        ],
    );
    assert!(ok, "{err}");
    assert!(o.contains("saved session 1:"), "{o}");
    assert!(o.contains("average fps"), "{o}");
    let (_, o, _) = run(d.path(), &["show", "1"]);
    assert!(o.contains("synthetic test data, not a measurement"), "{o}");
}

#[test]
fn help_lists_commands() {
    let d = tempfile::tempdir().unwrap();
    let (ok, o, _) = run(d.path(), &["--help"]);
    assert!(ok);
    for c in ["stats", "import", "record", "export", "compare"] {
        assert!(o.contains(c), "{o}");
    }
    assert!(!o.contains("ipc"));
}

#[test]
fn sources_takes_one_real_telemetry_sample() {
    let d = tempfile::tempdir().unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_openfps"))
        .arg("--data")
        .arg(d.path())
        .arg("sources")
        .env_remove("OPENFPS_FAKE_TELEMETRY")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{out}");
    let docs: Vec<Value> = serde_json::Deserializer::from_str(&out)
        .into_iter::<Value>()
        .map(|v| v.unwrap())
        .collect();
    assert_eq!(docs.len(), 2, "{out}");
    let r = &docs[1]["reading"];
    for (k, f) in [
        ("cpu", "cpu"),
        ("ram", "ram_used"),
        ("gpu_util", "gpu_util"),
    ] {
        let known = r["sample"][f].is_number();
        let reason = r["unavailable"][k].as_str().is_some_and(|s| !s.is_empty());
        assert!(known || reason, "{k}: {out}");
    }
    assert!(
        docs[1]["system"]["cores_logical"].as_u64().unwrap_or(0) > 0,
        "{out}"
    );
}
