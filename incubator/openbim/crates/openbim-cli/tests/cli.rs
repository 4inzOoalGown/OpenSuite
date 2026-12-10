use std::path::PathBuf;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openbim"))
}

fn fx(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../openbim-core/tests/fixtures")
        .join(name)
}

#[test]
fn inspect_prints_schema_and_unsupported_geometry() {
    let o = bin()
        .args(["inspect", "--json"])
        .arg(fx("architecture.ifc"))
        .output()
        .unwrap();
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["schema"], "IFC4");
    assert_eq!(v["elements"], 12);
    assert_eq!(v["unsupported"]["IFCADVANCEDBREP"], 1);
}

#[test]
fn project_flow_and_ipc_errors() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let run = |args: &[&str]| {
        let o = bin().arg("--data").arg(&data).args(args).output().unwrap();
        assert!(
            o.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    };
    let a = run(&["add", fx("architecture.ifc").to_str().unwrap()]);
    let s = run(&["add", fx("structure.ifc").to_str().unwrap()]);
    let m = run(&["add", fx("mep.ifc").to_str().unwrap()]);
    let id = |x: &str| x.split('\t').next().unwrap().to_string();
    let (a, s, m) = (id(&a), id(&s), id(&m));
    run(&["align", &m, &a]);
    let out = run(&[
        "clash",
        "--name",
        "t",
        "--a",
        &m,
        "--b",
        &format!("{a},{s}"),
    ]);
    assert!(out.starts_with("5 clashes"), "{out}");
    let ipc = run(&["ipc", "nope", "{}"]);
    assert!(
        ipc.contains("\"err\"") && ipc.contains("unknown_command"),
        "{ipc}"
    );
    let missing = serde_json::json!({ "path": d.path().join("missing.ifc") }).to_string();
    let ipc = run(&["ipc", "add_model", &missing]);
    assert!(ipc.contains("\\\"code\\\":\\\"io\\\""), "{ipc}");
    let mut c = bin()
        .arg("--data")
        .arg(&data)
        .args(["ipc", "set_project", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let big = "x".repeat(300_000);
    std::io::Write::write_all(
        c.stdin.as_mut().unwrap(),
        serde_json::json!({ "name": "P", "author": big })
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    drop(c.stdin.take());
    let o = c.wait_with_output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(
        v["ok"]["author"].as_str().unwrap().len(),
        300_000,
        "args larger than a command line are read from stdin"
    );
    let rep = d.path().join("rep");
    run(&["report", rep.to_str().unwrap()]);
    assert!(rep.join("coordination-report.html").exists());
}

#[test]
fn bench_counts_expected_synthetic_clashes() {
    let o = bin()
        .args(["bench", "--storeys", "2", "--nx", "8", "--ny", "6"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["elements"], 2 * 8 * 6 * 6);
    assert_eq!(v["clashes"], v["clashes_expected_by_construction"]);
}
