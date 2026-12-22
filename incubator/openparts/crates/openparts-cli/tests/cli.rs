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
    let mut child = Command::new(env!("CARGO_BIN_EXE_openparts"))
        .arg("--data")
        .arg(d)
        .args(["ipc", "scan", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), br#"{"code":"A-2"}"#).unwrap();
    let o = child.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["name"], "Oil filter");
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

#[test]
fn ean_suppliers_orders_reports_attachments_and_label_sheets() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let o = out.to_str().unwrap();
    assert_eq!(ok(d, &["ean", "400638133393"]).trim(), "4006381333931");
    assert!(ok(d, &["ean", "4006381333931"]).contains("valid EAN-13"));
    let r = run(d, &["ean", "4006381333932"]);
    assert!(!r.status.success());
    assert!(
        String::from_utf8_lossy(&r.stderr).contains("check digit"),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    ok(d, &["add-location", "A1"]);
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
            "--gtin",
            "4006381333931",
        ],
    );
    assert!(
        !run(d, &["add-article", "P-2", "Nut", "--gtin", "4006381333939"])
            .status
            .success()
    );
    assert!(ok(d, &["scan", "4006381333931"]).contains("Hex bolt M8x40"));
    ok(
        d,
        &["add-supplier", "Bossard", "--customer-number", "K-4711"],
    );
    assert!(ok(d, &["suppliers"]).contains("K-4711"));
    ok(
        d,
        &[
            "supplier-price",
            "P-1",
            "Bossard",
            "--supplier-number",
            "BN-933",
            "--price",
            "0.30",
            "--date",
            "2026-12-01",
        ],
    );
    assert!(
        !run(d, &["supplier-price", "P-1", "Bossard", "--price", "0.30"])
            .status
            .success()
    );
    let po = ok(d, &["order", "new", "Bossard"]).trim().to_string();
    assert!(po.starts_with("PO-") && po.ends_with("-0001"), "{po}");
    ok(d, &["order", "line", &po, "P-1", "5"]);
    ok(d, &["order", "send", &po]);
    assert!(ok(d, &["report", "low"]).contains("P-1,Hex bolt M8x40,pcs,,0,10,5,10,5"));
    let r = run(d, &["order", "receive", &po, "--to", "A1", "P-1=7"]);
    assert!(!r.status.success());
    assert!(
        String::from_utf8_lossy(&r.stderr).contains("more than ordered"),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    assert!(ok(d, &["order", "receive", &po, "--to", "A1", "P-1=3"]).contains("now partial"));
    assert!(ok(
        d,
        &[
            "order",
            "receive",
            &po,
            "--to",
            "A1",
            "--confirm-over",
            "P-1=3"
        ]
    )
    .contains("now received"));
    let show = ok(d, &["order", "show", &po]);
    assert!(
        show.contains("ordered        5 received        6") && show.contains("0.30"),
        "{show}"
    );
    assert!(
        ok(d, &["list"]).contains("Hex bolt M8x40")
            && ok(d, &["list", "--json"]).contains("\"stock\": 6.0")
    );
    let po2 = ok(d, &["order", "new", "Bossard"]).trim().to_string();
    ok(d, &["order", "cancel", &po2, "--note", "not needed"]);
    assert!(ok(d, &["order", "list"]).contains("cancelled"));
    assert!(!ok(d, &["order", "list", "--open"]).contains(&po2));

    let file = dir.path().join("ds.pdf");
    std::fs::write(&file, b"%PDF-1.4 synthetic").unwrap();
    assert!(ok(d, &["attach", "P-1", file.to_str().unwrap()]).contains("sha256 "));
    assert!(ok(d, &["attachments", "P-1"]).contains("datasheet"));
    assert!(ok(d, &["verify-attachments"]).contains("1 checked, 0 missing, 0 changed"));
    let back = ok(d, &["backup", "--dir", o]);
    assert!(back.contains("verified backup"), "{back}");
    assert!(ok(d, &["detach", "1"]).contains("removed"));
    assert!(file.exists());

    assert!(ok(
        d,
        &["report", "movements", "--from", "2000-01-01", "--dir", o]
    )
    .contains("1 rows written"));
    let pdf = ok(d, &["report", "pdf", "--dir", o, "--lang", "de"]);
    assert!(std::fs::read(pdf.trim()).unwrap().starts_with(b"%PDF-"));
    assert!(!run(d, &["report", "movements", "--from", "2026-02-30"])
        .status
        .success());
    assert!(ok(d, &["templates"]).contains("A4 3 x 8"));
    let l = ok(
        d,
        &[
            "labels",
            "A4 3 x 8, 70 x 37 mm, EAN",
            "--dir",
            o,
            "--skip",
            "2",
            "P-1*3",
        ],
    );
    assert!(l.contains("3 labels written"), "{l}");
}
