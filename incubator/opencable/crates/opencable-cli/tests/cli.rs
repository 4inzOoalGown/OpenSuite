use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_opencable"))
        .arg("--data")
        .arg(data)
        .args(args)
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

#[test]
fn new_info_check_and_exports() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let f = d.path().join("demo.ocable.json");
    let fs = f.to_str().unwrap();
    let o = run(&data, &["new", fs, "--sample"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(
        !run(&data, &["new", fs]).status.success(),
        "refuses to overwrite"
    );
    let o = run(&data, &["info", fs]);
    assert!(
        text(&o).contains("cables      48 (routed 47"),
        "{}",
        text(&o)
    );
    let o = run(&data, &["info", fs, "--json"]);
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["totals"]["segments"], 13);
    let o = run(&data, &["check", fs]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("no_route"), "{}", text(&o));
    let x = d.path().join("out.xlsx");
    let o = run(
        &data,
        &[
            "export",
            fs,
            "--kind",
            "xlsx",
            "--out",
            x.to_str().unwrap(),
            "--lang",
            "de",
        ],
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let sheets = opencable_core_read(&x);
    assert_eq!(sheets, 5);
    let c = d.path().join("cables.csv");
    let o = run(
        &data,
        &[
            "export",
            fs,
            "--kind",
            "csv_cables",
            "--out",
            c.to_str().unwrap(),
            "--delimiter",
            ";",
        ],
    );
    assert!(o.status.success());
    let csv = std::fs::read_to_string(&c).unwrap();
    assert_eq!(csv.trim_end().lines().count(), 49);
    let o = run(
        &data,
        &["export", fs, "--kind", "pdf", "--out", c.to_str().unwrap()],
    );
    assert!(!o.status.success());
}

#[test]
fn site_exports() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let f = d.path().join("demo.json");
    let fs = f.to_str().unwrap();
    assert!(run(&data, &["new", fs, "--sample"]).status.success());
    for (kind, head) in [("pdf_cutting", "%PDF-"), ("pdf_labels", "%PDF-")] {
        let x = d.path().join(kind);
        let mut args = vec!["export", fs, "--kind", kind, "--out", x.to_str().unwrap()];
        if kind == "pdf_labels" {
            args.extend(["--sheet", r#"{"cols":2,"rows":8,"order":"walk"}"#]);
        }
        let o = run(&data, &args);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(std::fs::read(&x).unwrap().starts_with(head.as_bytes()));
    }
    let x = d.path().join("l.csv");
    let xs = x.to_str().unwrap();
    let base = ["export", fs, "--kind", "csv_labels", "--out", xs];
    assert!(run(&data, &base).status.success());
    assert_eq!(std::fs::read_to_string(&x).unwrap().lines().count(), 97);
    for bad in ["nonsense", r#"{"cols":0}"#] {
        let mut args = base.to_vec();
        args.extend(["--sheet", bad]);
        assert!(!run(&data, &args).status.success(), "{bad}");
    }
}

fn opencable_core_read(p: &Path) -> usize {
    let b = std::fs::read(p).unwrap();
    assert_eq!(&b[..2], b"PK");
    let s = String::from_utf8_lossy(&b);
    s.matches("xl/worksheets/sheet").count() / 2
}

#[test]
fn ifc_import_preview_and_commit() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let f = d.path().join("p.json");
    let fs = f.to_str().unwrap();
    assert!(run(&data, &["new", fs, "--name", "IFC"]).status.success());
    let fx = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../opencable-core/tests/fixtures/sample-mm.ifc"
    );
    let o = run(&data, &["import-ifc", fs, fx]);
    let out = text(&o);
    assert!(out.contains("schema IFC4, unit 0.001 m, 3 carrier segments, 1 fittings, 2 equipment, 1 cable segments (not imported), 1 skipped"), "{out}");
    assert!(out.contains("unsupported_geometry"));
    assert!(out.contains("preview only"));
    let o = run(&data, &["import-ifc", fs, fx, "--commit"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let p: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert_eq!(p["segments"].as_array().unwrap().len(), 4);
    assert_eq!(p["equipment"].as_array().unwrap().len(), 2);
    assert!(Path::new(&format!("{fs}.bak")).exists());
}

#[test]
fn generate_route_and_ipc() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let f = d.path().join("g.json");
    let fs = f.to_str().unwrap();
    let o = run(
        &data,
        &["generate", fs, "--cables", "200", "--segments", "100"],
    );
    assert!(
        text(&o).contains("200 cables, 100 segments"),
        "{}",
        text(&o)
    );
    let o = run(&data, &["route", fs, "--write"]);
    assert!(text(&o).contains("of 200 cables"), "{}", text(&o));
    assert!(text(&o).contains("0 affected"), "{}", text(&o));
    let o = run(&data, &["ipc", "snapshot", "{}", "--project", fs]);
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["analysis"]["totals"]["cables"], 200);
    let o = run(&data, &["ipc", "frobnicate"]);
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    let e: Value = serde_json::from_str(v["err"].as_str().unwrap()).unwrap();
    assert_eq!(e["code"], "unknown_command");
}

#[test]
fn serve_keeps_state_between_requests() {
    let d = tempfile::tempdir().unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_opencable"))
        .arg("--data")
        .arg(d.path())
        .arg("serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut i = c.stdin.take().unwrap();
        writeln!(i, r#"{{"id":1,"cmd":"new","args":{{"sample":true}}}}"#).unwrap();
        writeln!(
            i,
            r#"{{"id":2,"cmd":"set_name","args":{{"name":"Served"}}}}"#
        )
        .unwrap();
        writeln!(i, "not json").unwrap();
        writeln!(i, r#"{{"id":3,"cmd":"snapshot"}}"#).unwrap();
    }
    let out = c.wait_with_output().unwrap();
    let lines: Vec<Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 4);
    assert!(lines[2]["err"].as_str().unwrap().starts_with("bad request"));
    assert_eq!(lines[3]["id"], 3);
    assert_eq!(lines[3]["ok"]["project"]["name"], "Served");
    assert_eq!(lines[3]["ok"]["dirty"], true);
}
