use std::path::Path;
use std::process::{Command, Output};

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_openclean"))
        .arg("--data")
        .arg(data)
        .args(args)
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn analyse_clean_and_restore_from_the_command_line() {
    let t = tempfile::tempdir().unwrap();
    let files = t.path().join("files");
    let data = t.path().join("data");
    for n in ["a", "b"] {
        std::fs::create_dir_all(files.join(n)).unwrap();
        std::fs::write(files.join(n).join("x.iso"), vec![9u8; 2 << 20]).unwrap();
    }
    let f = files.to_str().unwrap();
    let o = run(&data, &["analyze", "--no-temp", "--no-cache", "--dupes", f]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("Duplicate"), "{}", text(&o));

    let o = run(&data, &["items", "--category", "duplicate"]);
    assert_eq!(text(&o).lines().count(), 2, "{}", text(&o));

    let o = run(&data, &["clean", "2"]);
    assert!(!o.status.success());
    assert!(text(&o).contains("--yes"));
    assert!(files.join("b/x.iso").exists());

    let o = run(&data, &["clean", "1", "2", "--yes"]);
    assert!(!o.status.success());
    assert!(text(&o).contains("keep at least one"), "{}", text(&o));

    let o = run(&data, &["clean", "2", "--yes"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(!files.join("b/x.iso").exists());
    let batch = text(&run(&data, &["quarantine"]))
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();

    let o = run(&data, &["usage"]);
    assert!(
        text(&o).contains("held: 1 items in 1 batches, 2.0 MiB"),
        "{}",
        text(&o)
    );
    assert!(text(&o).contains("limit: none"), "{}", text(&o));

    let o = run(&data, &["restore", &batch]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(files.join("b/x.iso").exists());

    let o = run(
        &data,
        &["settings", "--limit-mib", "1", "--margin-mib", "8"],
    );
    assert!(text(&o).contains("limit: 1.0 MiB"), "{}", text(&o));
    assert!(text(&o).contains("margin: 8.0 MiB"), "{}", text(&o));
    let o = run(&data, &["clean", "2", "--yes"]);
    assert!(!o.status.success());
    assert!(text(&o).contains("limit"), "{}", text(&o));
    assert!(files.join("b/x.iso").exists());
    let o = run(&data, &["settings", "--no-limit"]);
    assert!(text(&o).contains("limit: none"), "{}", text(&o));
    assert!(text(&run(&data, &["history"])).contains("restore"));
}

#[test]
fn ipc_reports_errors_as_json() {
    let t = tempfile::tempdir().unwrap();
    let o = run(t.path(), &["ipc", "restore", r#"{"batch":"missing"}"#]);
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["err"].as_str().unwrap().contains("missing"));
    let o = run(t.path(), &["ipc", "get_status"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["ok"]["batches"].as_array().unwrap().is_empty());
}
