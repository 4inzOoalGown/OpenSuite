use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openschema"))
}

fn run(args: &[&str]) -> (bool, String) {
    let o = bin().args(args).output().unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr),
    )
}

#[test]
fn sample_check_number_report_and_exports() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("demo.oschema");
    let fs = f.to_str().unwrap();
    assert!(run(&["sample", fs]).0);
    assert!(!run(&["sample", fs]).0, "does not overwrite");
    let (ok, out) = run(&["check", fs]);
    assert!(ok, "{out}");
    assert!(out.contains("0 errors, 0 warnings"), "{out}");
    let (ok, out) = run(&["info", fs]);
    assert!(ok && out.contains("pages      5"), "{out}");
    let (ok, out) = run(&["number", fs]);
    assert!(ok && out.contains("changed 0"), "{out}");
    let (ok, out) = run(&[
        "number",
        fs,
        "--scheme",
        "wire",
        "--prefix",
        "W",
        "--dry-run",
    ]);
    assert!(ok && !out.contains("changed 0"), "{out}");
    let (ok, out) = run(&["report", fs, "terminals"]);
    assert!(
        ok && out.contains("=A1+C1-X1") && out.contains("=A1+F1-M1:U1"),
        "{out}"
    );
    let (ok, out) = run(&["netlist", fs]);
    assert!(ok && out.contains("L1"), "{out}");
    let csv = dir.path().join("bom.csv");
    assert!(run(&["report", fs, "bom", "--csv", csv.to_str().unwrap()]).0);
    assert!(std::fs::read_to_string(&csv)
        .unwrap()
        .contains("GENERIC-CT-3P-1NO1NC"));
    let pdf = dir.path().join("demo.pdf");
    assert!(run(&["pdf", fs, pdf.to_str().unwrap()]).0);
    let (ok, out) = run(&["verify", pdf.to_str().unwrap()]);
    assert!(ok && out.contains("5 pages"), "{out}");
    let dxf = dir.path().join("dxf");
    std::fs::create_dir(&dxf).unwrap();
    let (ok, out) = run(&["dxf", fs, dxf.to_str().unwrap()]);
    assert!(ok, "{out}");
    let first = out.lines().next().unwrap().trim().to_string();
    let (ok, out) = run(&["verify", &first]);
    assert!(
        ok && out.contains("AC1009") && out.contains("LINE"),
        "{out}"
    );
    let (ok, _) = run(&["report", fs, "nope"]);
    assert!(!ok);
}

#[test]
fn check_fails_on_errors() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("bad.oschema");
    let mut p: Value =
        serde_json::from_slice(&bin().args(["ipc", "sample"]).output().unwrap().stdout).unwrap();
    let mut proj = p["ok"].take();
    proj["pages"][2]["symbols"][0]["symbol"] = Value::String("nope".into());
    std::fs::write(&f, serde_json::to_vec(&proj).unwrap()).unwrap();
    let (ok, out) = run(&["check", f.to_str().unwrap()]);
    assert!(!ok);
    assert!(out.contains("unknown_symbol"), "{out}");
}

#[test]
fn ipc_reads_arguments_from_stdin() {
    let mut c = bin()
        .args(["ipc", "analyze", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let p: Value = serde_json::from_slice(
        &bin()
            .args(["ipc", "generate", r#"{"pages":30,"wires_per_page":100}"#])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let body = serde_json::to_vec(&serde_json::json!({ "project": p["ok"] })).unwrap();
    assert!(
        body.len() > 200_000,
        "larger than one command line argument may be"
    );
    c.stdin.take().unwrap().write_all(&body).unwrap();
    let out = c.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"]["stats"]["wires"], 3000);
    let o = bin().args(["ipc", "frobnicate"]).output().unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["err"].as_str().unwrap().contains("unknown_command"));
}

#[test]
fn bench_runs_on_a_small_generated_project() {
    let dir = tempfile::tempdir().unwrap();
    let (ok, out) = run(&[
        "bench",
        "--pages",
        "3",
        "--wires-per-page",
        "40",
        "--out",
        dir.path().to_str().unwrap(),
    ]);
    assert!(ok, "{out}");
    assert!(
        out.contains("number again") && out.contains("0 changed"),
        "{out}"
    );
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        0,
        "bench removes its files"
    );
}
