use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../openocr-core/tests/fixtures")
        .join(name)
}

fn run(data: &Path, tess: Option<&Path>, args: &[&str]) -> (i32, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_openocr"));
    c.env("OPENOCR_DATA", data).args(args);
    match tess {
        Some(t) => c.env("OPENOCR_TESSERACT", t),
        None => c.env_remove("OPENOCR_TESSERACT"),
    };
    let o = c.output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn help_lists_the_commands() {
    let d = tempfile::tempdir().unwrap();
    let (code, out, _) = run(d.path(), None, &["--help"]);
    assert_eq!(code, 0);
    for c in [
        "engine",
        "add",
        "recognize",
        "list",
        "show",
        "export",
        "delete",
        "eval",
    ] {
        assert!(out.contains(c), "{c} missing in {out}");
    }
    assert!(!out.contains("ipc"));
}

#[test]
fn a_missing_engine_exits_with_2_and_prints_install_hints() {
    let d = tempfile::tempdir().unwrap();
    let missing = d.path().join("nope").join("tesseract");
    let (code, out, err) = run(&d.path().join("data"), Some(&missing), &["engine"]);
    assert_eq!(code, 2, "{out}{err}");
    let all = format!("{out}{err}");
    assert!(
        all.contains("not found") || all.contains("configured_missing"),
        "{all}"
    );
    assert!(all.to_lowercase().contains("install"), "{all}");
}

#[test]
fn files_are_added_listed_and_removed_without_an_engine() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let missing = d.path().join("nope").join("tesseract");
    let (code, _, err) = run(
        &data,
        Some(&missing),
        &[
            "add",
            fixture("multi.tif").to_str().unwrap(),
            fixture("scan.pdf").to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    let (code, out, _) = run(&data, Some(&missing), &["list", "--json"]);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    let docs = v.as_array().unwrap();
    assert_eq!(docs.len(), 2);
    assert!(
        docs.iter()
            .all(|d| d["status"] == "new" && d["page_count"] == 2),
        "{out}"
    );
    let id = docs[0]["id"].as_i64().unwrap().to_string();
    let (code, _, err) = run(&data, Some(&missing), &["recognize", &id]);
    assert_ne!(code, 0);
    assert!(
        err.contains("engine_missing") || err.to_lowercase().contains("tesseract"),
        "{err}"
    );
    let out_dir = d.path().join("out");
    std::fs::create_dir(&out_dir).unwrap();
    let (code, _, err) = run(
        &data,
        Some(&missing),
        &[
            "export",
            &id,
            "--format",
            "txt",
            "--dir",
            out_dir.to_str().unwrap(),
        ],
    );
    assert_ne!(code, 0);
    assert!(
        err.contains("nothing_to_export")
            || err.contains("not recognised")
            || err.contains("no recognised"),
        "{err}"
    );
    assert_eq!(std::fs::read_dir(&out_dir).unwrap().count(), 0);
    let (code, _, _) = run(&data, Some(&missing), &["delete", &id]);
    assert_eq!(code, 0);
    let (_, out, _) = run(&data, Some(&missing), &["list", "--json"]);
    assert_eq!(
        serde_json::from_str::<Value>(&out)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(fixture("multi.tif").exists());
}

#[test]
fn ipc_answers_with_ok_or_err_json() {
    let d = tempfile::tempdir().unwrap();
    let (code, out, _) = run(d.path(), None, &["ipc", "no_such_command", "{}"]);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(
        v["err"].as_str().unwrap().contains("unknown_command"),
        "{out}"
    );
    let (_, out, _) = run(d.path(), None, &["ipc", "info", "{}"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"]["version"], env!("CARGO_PKG_VERSION"));
    let (_, out, _) = run(d.path(), None, &["ipc", "document", "{\"id\": 99}"]);
    assert!(out.contains("not_found"), "{out}");
}

#[test]
fn eval_reports_error_rates_against_the_reference() {
    let d = tempfile::tempdir().unwrap();
    let (code, out, _) = run(&d.path().join("data"), None, &["ipc", "engine", "{}"]);
    assert_eq!(code, 0);
    let e: Value = serde_json::from_str(&out).unwrap();
    if e["ok"]["found"] != true {
        eprintln!("SKIPPED (Tesseract not installed)");
        return;
    }
    let (code, out, err) = run(
        &d.path().join("data"),
        None,
        &[
            "eval",
            fixture("de-sans.png").to_str().unwrap(),
            "--gt",
            fixture("de-sans.gt.txt").to_str().unwrap(),
            "--lang",
            "deu",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    let cer = v["cer"].as_f64().unwrap_or_else(|| panic!("{out}"));
    assert!(cer < 0.03, "{out}");
}

#[test]
fn a_folder_is_imported_once_with_supported_files_only() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let missing = d.path().join("nope").join("tesseract");
    let folder = fixture("");
    for _ in 0..2 {
        let (code, _, err) = run(
            &data,
            Some(&missing),
            &["add", "--folder", folder.to_str().unwrap()],
        );
        assert_eq!(code, 0, "{err}");
    }
    let (_, out, _) = run(&data, Some(&missing), &["list", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    let names: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 11, "{names:?}");
    assert!(
        names
            .iter()
            .all(|n| !n.ends_with(".txt") && !n.ends_with(".json")),
        "{names:?}"
    );
}

#[test]
fn ipc_reads_long_arguments_from_standard_input() {
    use std::io::Write;
    let d = tempfile::tempdir().unwrap();
    let ipc = |body: &[u8]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_openocr"))
            .env("OPENOCR_DATA", d.path())
            .args(["ipc", "import_image", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(body).unwrap();
        let o = c.wait_with_output().unwrap();
        (
            o.status.success(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        )
    };
    let time = r#"{"year":2026,"month":12,"day":22,"hour":14,"minute":5}"#;
    let long = "A".repeat(400_000);
    let (ok, out) = ipc(format!(r#"{{"image":"{long}","time":{time}}}"#).as_bytes());
    assert!(ok && out.contains("clipboard_format"), "{out}");
    let (ok, _) = ipc(b"no json");
    assert!(!ok);
}
