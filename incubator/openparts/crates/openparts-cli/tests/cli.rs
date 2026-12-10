use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_openparts"))
        .arg("--data")
        .arg(data)
        .args(args)
        .env_remove("RUST_BACKTRACE")
        .output()
        .unwrap()
}

fn ok(data: &Path, args: &[&str]) -> String {
    let o = run(data, args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).to_string()
}

#[test]
fn stock_commands_refuse_negative_stock() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    ok(d, &["add-location", "A1", "--name", "Shelf A"]);
    ok(d, &["add-location", "VAN"]);
    ok(
        d,
        &[
            "add-article",
            "P-1",
            "Hex bolt M8x40",
            "--location",
            "A1",
            "--min-stock",
            "10",
            "--price",
            "0.35",
        ],
    );
    assert!(ok(d, &["receive", "P-1", "12", "--to", "A1"]).contains("stock now 12"));
    assert!(ok(
        d,
        &["issue", "P-1", "4", "--from", "A1", "--reference", "Job 17"]
    )
    .contains("stock now 8"));
    let o = run(d, &["issue", "P-1", "9", "--from", "A1"]);
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("not enough stock of P-1 at A1: 8 pcs available, 9 pcs requested"),
        "{err}"
    );
    ok(d, &["transfer", "P-1", "3", "--from", "A1", "--to", "VAN"]);
    let o = run(
        d,
        &[
            "adjust",
            "P-1",
            "--counted",
            "4",
            "--at",
            "A1",
            "--reason",
            " ",
        ],
    );
    assert!(String::from_utf8_lossy(&o.stderr).contains("needs a reason"));
    assert!(ok(
        d,
        &[
            "adjust",
            "P-1",
            "--counted",
            "4",
            "--at",
            "A1",
            "--reason",
            "count"
        ]
    )
    .contains("adjusted by -1"));
    let list = ok(d, &["list", "--low"]);
    assert!(list.contains("P-1") && list.contains("LOW"), "{list}");
    let h = ok(d, &["history", "P-1"]);
    assert_eq!(h.lines().count(), 4, "{h}");
    assert!(ok(d, &["verify"]).contains("\"ok\": true"));
}

#[test]
fn import_dry_run_writes_nothing_and_ipc_returns_json() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let csv = dir.path().join("p.csv");
    std::fs::write(
        &csv,
        "number;name;location;stock\nA-1;Air filter;S1;2\nA-2;;S1;1\n",
    )
    .unwrap();
    let out = ok(d, &["import", csv.to_str().unwrap()]);
    assert!(
        out.contains("line 3: name is required") && out.contains("nothing written"),
        "{out}"
    );
    let o = run(d, &["import", csv.to_str().unwrap(), "--commit"]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("nothing was imported"));
    let v: Value = serde_json::from_str(&ok(d, &["ipc", "list_articles", "{}"])).unwrap();
    assert_eq!(v["ok"], serde_json::json!([]));
    std::fs::write(
        &csv,
        "number;name;location;stock\nA-1;Air filter;S1;2\nA-2;Oil filter;S1;1\n",
    )
    .unwrap();
    assert!(ok(d, &["import", csv.to_str().unwrap(), "--commit"]).contains("imported: 2 created"));
    let v: Value = serde_json::from_str(&ok(d, &["ipc", "scan", r#"{"code":"a-2"}"#])).unwrap();
    assert_eq!(v["ok"]["name"], "Oil filter");
    let v: Value = serde_json::from_str(&ok(
        d,
        &[
            "ipc",
            "move",
            r#"{"kind":"issue","article_id":1,"qty":5,"from_location_id":1}"#,
        ],
    ))
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(v["err"].as_str().unwrap()).unwrap()["code"],
        "insufficient_stock"
    );
    let exp = dir.path().join("exp");
    std::fs::create_dir(&exp).unwrap();
    assert!(ok(d, &["export", "stock", "--dir", exp.to_str().unwrap()]).contains("2 rows written"));
    assert!(ok(d, &["backup", "--dir", exp.to_str().unwrap()]).contains("verified backup"));
}

#[test]
fn label_with_code128() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let out = dir.path().join("labels");
    std::fs::create_dir(&out).unwrap();
    let o = out.to_str().unwrap();
    ok(d, &["add-article", "P-2001", "Hex bolt M8"]);
    ok(d, &["add-article", "ÖL-1", "Motor oil"]);
    let svg = ok(d, &["label", "P-2001", "--dir", o, "--code128"]);
    let text = std::fs::read_to_string(svg.trim()).unwrap();
    assert_eq!(text.matches("<g transform=").count(), 2);
    let png = ok(
        d,
        &["label", "P-2001", "--dir", o, "--format", "code128_png"],
    );
    assert!(png.trim().ends_with("label-P-2001-code128.png"), "{png}");
    let r = run(d, &["label", "ÖL-1", "--dir", o, "--code128"]);
    assert!(!r.status.success());
    assert!(
        String::from_utf8_lossy(&r.stderr).contains("is not printable ASCII"),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
}
