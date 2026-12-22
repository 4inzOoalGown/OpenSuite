use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn run(data: &Path, args: &[&str]) -> (bool, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_opengarage"))
        .arg("--data")
        .arg(data)
        .args(args)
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
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v.get("err").is_none(), "{v}");
    v["ok"].clone()
}

#[test]
fn records_survive_separate_processes_and_reports_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("data");
    let v = ipc(&d, "save_vehicle", json!({ "vehicle": { "kind": "motorcycle", "name": "Ténéré", "fuel": "petrol", "currency": "EUR", "id_kind": "frame", "vin": "JYADJ123" } }))["vehicle"]["id"].clone();
    for (date, km, q, full) in [
        ("2024-04-01", 8_000, 12_000, true),
        ("2024-04-10", 8_200, 5_000, false),
        ("2024-04-20", 8_400, 9_000, true),
    ] {
        ipc(
            &d,
            "save",
            json!({ "kind": "fuel", "record": { "vehicle_id": v, "date": date, "km": km, "quantity": q, "amount": q / 5, "full": full } }),
        );
    }
    ipc(
        &d,
        "save",
        json!({ "kind": "item", "record": { "vehicle_id": v, "name": "Chain", "interval_km": 1_000, "base_km": 7_500 } }),
    );
    let (ok, out, err) = run(&d, &["--today", "2024-04-21", "vehicles"]);
    assert!(ok, "{err}");
    assert!(
        out.contains("Ténéré") && out.contains("8,400 km") && out.contains("due 0 · soon 1"),
        "{out}"
    );
    let (_, out, _) = run(&d, &["consumption", &v.to_string()]);
    assert!(out.contains("3.50 l/100 km"), "(5 + 9) l / 400 km: {out}");
    let (_, out, _) = run(&d, &["costs", &v.to_string()]);
    assert!(
        out.contains("EUR 52.00") && out.contains("EUR 0.130/km"),
        "52.00 EUR / 400 km: {out}"
    );
    let (_, out, _) = run(&d, &["--today", "2024-04-21", "reminders"]);
    assert!(out.starts_with("soon") && out.contains("Chain"), "{out}");
    let csv = dir.path().join("fuel.csv");
    let (ok, _, err) = run(
        &d,
        &[
            "export",
            &v.to_string(),
            "fuel",
            "--out",
            csv.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    let body = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(body.lines().count(), 4);
    assert!(body.lines().nth(3).unwrap().contains("3.50"));
    let (ok, _, err) = run(
        &d,
        &[
            "export",
            &v.to_string(),
            "fuel",
            "--out",
            csv.to_str().unwrap(),
        ],
    );
    assert!(!ok && err.contains("already exists"));
}

#[test]
fn backup_verify_and_restore_from_the_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("data");
    let v = ipc(&d, "save_vehicle", json!({ "vehicle": { "kind": "car", "name": "Zoe", "fuel": "electric", "currency": "CHF" } }))["vehicle"]["id"].clone();
    let doc = dir.path().join("lease.pdf");
    std::fs::write(&doc, b"%PDF-1.4 lease").unwrap();
    ipc(&d, "add_document", json!({ "vehicle_id": v, "path": doc }));
    let zip = dir.path().join("b.zip");
    let (ok, out, err) = run(&d, &["backup", zip.to_str().unwrap()]);
    assert!(ok && out.contains("2 files"), "{out}{err}");
    let (ok, out, _) = run(&d, &["verify", zip.to_str().unwrap()]);
    assert!(
        ok && out.contains("\nok: 1 attachments") && out.starts_with("ok       archive"),
        "{out}"
    );
    let (ok, _, err) = run(&d, &["restore", zip.to_str().unwrap(), "--replace"]);
    assert!(!ok && err.contains("--yes"), "{err}");
    let into = dir.path().join("copy");
    let (ok, out, err) = run(
        &d,
        &[
            "restore",
            zip.to_str().unwrap(),
            "--into",
            into.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert!(out.contains("restored into"));
    let docs = ipc(
        &into,
        "list",
        json!({ "kind": "document", "vehicle_id": v }),
    );
    assert_eq!(docs[0]["original_name"], "lease.pdf");
    let (ok, out, err) = run(
        &d,
        &["restore", zip.to_str().unwrap(), "--replace", "--yes"],
    );
    assert!(ok && out.contains("previous data kept in"), "{out}{err}");
}

#[test]
fn pdf_report_backup_verification_and_maintenance_from_the_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("data");
    let v = ipc(&d, "save_vehicle", json!({ "vehicle": { "kind": "car", "name": "CLI car", "fuel": "petrol", "currency": "CHF", "purchase_date": "2024-01-01", "purchase_km": 1_000 } }))["vehicle"]["id"].as_i64().unwrap();
    let vs = v.to_string();
    let (ok, out, err) = run(&d, &["templates", &vs]);
    assert!(
        ok && out.contains("timing_belt") && !out.contains("chain"),
        "{out}{err}"
    );
    let item = ipc(&d, "apply_templates", json!({ "vehicle_id": v, "items": [{ "template": "oil", "name": "Oil and filter", "interval_km": 15_000, "interval_months": 12 }] }))["created"][0].as_i64().unwrap();
    let is = item.to_string();
    let (ok, out, err) = run(
        &d,
        &[
            "--today",
            "2024-06-01",
            "postpone",
            &is,
            "--until",
            "2025-03-01",
            "--reason",
            "Booked in March",
        ],
    );
    assert!(
        ok && out.contains("postponed until 2025-03-01"),
        "{out}{err}"
    );
    let (ok, _, err) = run(
        &d,
        &[
            "--today",
            "2024-06-01",
            "postpone",
            &is,
            "--until",
            "2025-03-01",
            "--reason",
            " ",
        ],
    );
    assert!(!ok && err.contains("reason"), "{err}");
    let (ok, out, err) = run(
        &d,
        &[
            "done",
            &is,
            "--date",
            "2024-07-01",
            "--km",
            "9000",
            "--amount",
            "21000",
        ],
    );
    assert!(
        ok && out.contains("Oil and filter on 2024-07-01"),
        "{out}{err}"
    );
    let (ok, out, _) = run(&d, &["--today", "2024-07-02", "history", &is]);
    assert!(
        ok && out.contains("2024-07-01  done") && out.contains("Booked in March"),
        "{out}"
    );

    let pdf = dir.path().join("report.pdf");
    let (ok, out, err) = run(
        &d,
        &[
            "--today",
            "2024-12-31",
            "export",
            &vs,
            "pdf",
            "--lang",
            "de",
            "--from",
            "2024-01-01",
            "--to",
            "2024-12-31",
            "--out",
            pdf.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert!(out.contains("report.pdf"));
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF-") && lopdf_like_trailer(&bytes));
    let (ok, _, err) = run(&d, &["export", &vs, "pdf", "--out", pdf.to_str().unwrap()]);
    assert!(!ok && err.contains("already exists"), "{err}");

    let zip = dir.path().join("b.zip");
    let (ok, out, err) = run(&d, &["backup", zip.to_str().unwrap(), "--verify"]);
    assert!(ok, "{err}");
    for k in [
        "archive",
        "manifest",
        "entries",
        "files",
        "database",
        "counts",
        "documents",
    ] {
        assert!(
            out.lines().any(|l| l.starts_with("ok") && l.contains(k)),
            "{k}: {out}"
        );
    }
    let (ok, out, _) = run(&d, &["verify", zip.to_str().unwrap()]);
    assert!(ok && out.contains("integrity_check: ok"), "{out}");
    let bad = dir.path().join("bad.zip");
    std::fs::write(&bad, b"PK not really").unwrap();
    let (ok, out, err) = run(&d, &["verify", bad.to_str().unwrap()]);
    assert!(
        !ok && out.starts_with("failed   archive") && err.contains("problem:"),
        "{out}{err}"
    );

    let f = dir.path().join("vignette.pdf");
    std::fs::write(&f, b"vignette").unwrap();
    let doc = ipc(
        &d,
        "add_document",
        json!({ "vehicle_id": v, "path": f, "name": "Vignette", "category": "vignette", "expires": "2025-01-31", "today": "2024-12-01" }),
    );
    let (ok, out, _) = run(
        &d,
        &["--today", "2025-01-10", "documents", "--expiring", "30"],
    );
    assert!(
        ok && out.contains("Vignette") && out.contains("2025-01-31"),
        "{out}"
    );
    let (ok, out, _) = run(&d, &["verify-documents"]);
    assert!(ok && out.contains("1 documents checked: 1 ok"), "{out}");
    let stored = doc["stored"]
        .as_str()
        .unwrap()
        .split('/')
        .fold(d.clone(), |p, s| p.join(s));
    std::fs::write(&stored, b"changed").unwrap();
    let (ok, out, err) = run(&d, &["verify-documents"]);
    assert!(
        !ok && out.contains("1 changed") && err.contains("changed: Vignette"),
        "{out}{err}"
    );
    assert!(stored.exists());
}

fn lopdf_like_trailer(b: &[u8]) -> bool {
    let tail = String::from_utf8_lossy(&b[b.len().saturating_sub(64)..]).into_owned();
    tail.contains("startxref") && tail.trim_end().ends_with("%%EOF")
}
