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
    assert!(ok && out.starts_with("ok: 1 attachments"), "{out}");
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
