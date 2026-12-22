mod common;

use common::*;
use opengarage_core::sha256_file;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;

const KINDS: &[&str] = &[
    "odometer", "fuel", "service", "cost", "part", "item", "document",
];

fn populate(d: &Path, files: &Path) -> i64 {
    let v = vehicle(
        d,
        json!({ "name": "Golf \"Daily\", blue", "make": "VW", "model": "Golf", "year": 2019, "vin": "WVWZZZ1JZ3W386752", "plate": "ZH 123456", "purchase_date": "2022-03-15", "purchase_km": 12_000, "purchase_price": 2_150_000, "notes": "=cmd" }),
    );
    let oil = save(
        d,
        "item",
        v,
        json!({ "name": "Oil", "interval_km": 15_000, "interval_months": 12 }),
    )["id"]
        .clone();
    let svc = save(d, "service", v, json!({ "date": "2023-03-10", "km": 25_000, "title": "Annual service", "workshop": "Garage Muster", "amount": 48_550, "items": [oil] }))["id"].clone();
    save(
        d,
        "service",
        v,
        json!({ "kind": "repair", "date": "2023-08-01", "km": 30_000, "title": "Brake pads", "amount": 32_000 }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-01-01", "km": 38_000, "note": "winter" }),
    );
    fuel(d, v, "2023-01-01", 22_000, 45_000, 8_550, true, false);
    fuel(d, v, "2023-01-20", 22_700, 42_000, 7_980, true, false);
    save(
        d,
        "cost",
        v,
        json!({ "date": "2023-01-05", "category": "insurance", "amount": 98_000, "period_from": "2023-01-01", "period_to": "2023-12-31" }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2023-02-01", "category": "vignette", "amount": 4_000, "note": "=1+2" }),
    );
    save(
        d,
        "part",
        v,
        json!({ "date": "2023-03-10", "name": "Oil filter", "part_number": "W 712/95", "brand": "Mann", "amount": 1_890, "km": 25_000, "service_id": svc, "warranty_until": "2025-03-10" }),
    );
    std::fs::create_dir_all(files).unwrap();
    let inv = files.join("invoice.pdf");
    std::fs::write(&inv, b"%PDF-1.4 synthetic invoice 485.50\n%%EOF\n").unwrap();
    let photo = files.join("dash.jpg");
    std::fs::write(&photo, [0xffu8, 0xd8, 0xff, 0xe0, 1, 2, 3, 4, 0xff, 0xd9]).unwrap();
    call(
        d,
        "add_document",
        json!({ "vehicle_id": v, "path": inv, "category": "invoice", "service_id": svc, "today": "2023-03-11" }),
    );
    call(
        d,
        "add_document",
        json!({ "vehicle_id": v, "path": photo, "name": "Dashboard", "category": "photo", "today": "2023-03-12" }),
    );
    call(
        d,
        "add_document",
        json!({ "vehicle_id": v, "path": inv, "name": "Invoice copy", "today": "2023-03-13" }),
    );
    v
}

fn snapshot(d: &Path) -> Value {
    let mut out = json!({ "vehicles": call(d, "vehicles", json!({ "today": "2024-06-01" })) });
    for v in out["vehicles"].clone().as_array().unwrap() {
        let id = v["vehicle"]["id"].as_i64().unwrap();
        for k in KINDS {
            out[format!("{id}-{k}")] = call(d, "list", json!({ "kind": k, "vehicle_id": id }));
        }
    }
    out
}

fn attachment_hashes(d: &Path) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for sub in std::fs::read_dir(d.join("attachments")).unwrap().flatten() {
        if sub.path().is_dir() {
            for f in std::fs::read_dir(sub.path()).unwrap().flatten() {
                v.push((
                    f.file_name().to_string_lossy().into_owned(),
                    sha256_file(&f.path()).unwrap().0,
                ));
            }
        }
    }
    v.sort();
    v
}

#[test]
fn data_persists_after_reopening_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("data");
    let v = populate(&d, &dir.path().join("in"));
    let before = snapshot(&d);
    let docs = before[format!("{v}-document")].as_array().unwrap().clone();
    assert_eq!(docs.len(), 3);
    assert_eq!(
        docs[0]["stored"], docs[2]["stored"],
        "identical content is stored once"
    );
    assert_eq!(attachment_hashes(&d).len(), 2);
    for doc in &docs {
        let p = d.join(doc["stored"].as_str().unwrap());
        assert_eq!(sha256_file(&p).unwrap().0, doc["sha256"].as_str().unwrap());
    }
    let c = rusqlite::Connection::open(d.join("garage.sqlite3")).unwrap();
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM fuel", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 2);
    drop(c);
    assert_eq!(snapshot(&d), before);
    let s = &before[format!("{v}-service")][0];
    assert_eq!(s["items"].as_array().unwrap().len(), 1);
    let f = before[format!("{v}-fuel")][0].clone();
    let mut edited = f.clone();
    edited["station"] = json!("Migrol");
    edited["amount"] = json!(8_600);
    call(
        d.as_path(),
        "save",
        json!({ "kind": "fuel", "record": edited }),
    );
    let docs_id = docs[1]["id"].clone();
    call(
        &d,
        "update_document",
        json!({ "id": docs_id, "name": "Dash photo", "category": "photo" }),
    );
    call(
        &d,
        "delete",
        json!({ "kind": "cost", "id": before[format!("{v}-cost")][1]["id"] }),
    );
    let after = snapshot(&d);
    assert_eq!(after[format!("{v}-fuel")][0]["station"], "Migrol");
    assert_eq!(after[format!("{v}-fuel")][0]["amount"], 8_600);
    assert_eq!(after[format!("{v}-cost")].as_array().unwrap().len(), 1);
    assert_eq!(after[format!("{v}-document")][1]["name"], "Dash photo");
    call(&d, "delete_document", json!({ "id": docs[0]["id"] }));
    assert_eq!(
        attachment_hashes(&d).len(),
        2,
        "still referenced by the copy"
    );
    call(&d, "delete_document", json!({ "id": docs[2]["id"] }));
    assert_eq!(attachment_hashes(&d).len(), 1);
    call(&d, "delete_vehicle", json!({ "id": v }));
    assert_eq!(attachment_hashes(&d).len(), 0);
    let info = call(&d, "info", json!({}));
    assert!(
        info["counts"].as_object().unwrap().values().all(|n| n == 0),
        "{info}"
    );
}

#[test]
fn documents_detect_changed_copies() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("data");
    let v = populate(&d, &dir.path().join("in"));
    let docs = call(&d, "list", json!({ "kind": "document", "vehicle_id": v }));
    let p = call(&d, "document_path", json!({ "id": docs[1]["id"] }));
    let p = Path::new(p.as_str().unwrap()).to_path_buf();
    assert!(p.starts_with(&d) && p.extension().unwrap() == "jpg");
    std::fs::write(&p, b"tampered").unwrap();
    assert_eq!(
        fail(&d, "document_path", json!({ "id": docs[1]["id"] })).code,
        "document_changed"
    );
    let chk = call(&d, "check_documents", json!({ "vehicle_id": v }));
    assert_eq!(
        chk.as_array()
            .unwrap()
            .iter()
            .filter(|c| c["ok"] == false)
            .count(),
        1
    );
    assert_eq!(
        fail(
            &d,
            "add_document",
            json!({ "vehicle_id": v, "path": dir.path().join("missing.pdf") })
        )
        .code,
        "source_missing"
    );
}

#[test]
fn exports_contain_the_recorded_data() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("data");
    let v = populate(&d, &dir.path().join("in"));
    let read = |kind: &str| {
        let r = call(
            &d,
            "export",
            json!({ "vehicle_id": v, "kind": kind, "today": "2024-06-01", "lang": "de" }),
        );
        let p = r["path"].as_str().unwrap().to_string();
        let body = std::fs::read_to_string(&p).unwrap();
        assert_eq!(body.len() as u64, r["bytes"].as_u64().unwrap());
        assert!(p.starts_with(d.join("exports").to_str().unwrap()));
        body
    };
    let fuel = parse_csv(&read("fuel"));
    assert_eq!(fuel.len(), 3);
    assert_eq!(col(&fuel, "date"), vec!["2023-01-01", "2023-01-20"]);
    assert_eq!(col(&fuel, "odometer_km"), vec!["22000", "22700"]);
    assert_eq!(col(&fuel, "quantity"), vec!["45.000", "42.000"]);
    assert_eq!(col(&fuel, "amount"), vec!["85.50", "79.80"]);
    assert_eq!(col(&fuel, "currency"), vec!["CHF", "CHF"]);
    assert_eq!(
        col(&fuel, "consumption_per_100km"),
        vec!["", "6.00"],
        "42 l / 700 km"
    );
    let services = parse_csv(&read("services"));
    assert_eq!(
        col(&services, "title"),
        vec!["Annual service", "Brake pads"]
    );
    assert_eq!(col(&services, "items"), vec!["Oil", ""]);
    assert_eq!(col(&services, "amount"), vec!["485.50", "320.00"]);
    let costs = parse_csv(&read("costs"));
    let total: i64 = col(&costs, "amount")
        .iter()
        .map(|a| opengarage_core::money::parse_amount(a).unwrap())
        .sum();
    assert_eq!(
        total,
        8_550 + 7_980 + 48_550 + 32_000 + 98_000 + 4_000 + 1_890
    );
    assert_eq!(costs.len() - 1, 7);
    let odo = parse_csv(&read("odometer"));
    assert_eq!(col(&odo, "km").first().unwrap(), "12000");
    assert_eq!(col(&odo, "km").last().unwrap(), "38000");
    let parts = parse_csv(&read("parts"));
    assert_eq!(col(&parts, "part_number"), vec!["W 712/95"]);
    let rem = parse_csv(&read("reminders"));
    assert_eq!(col(&rem, "item"), vec!["Oil"]);
    assert_eq!(col(&rem, "due_date"), vec!["2024-03-10"]);
    assert_eq!(col(&rem, "status"), vec!["overdue"]);
    let html = read("report");
    assert!(html.contains("Golf &quot;Daily&quot;, blue"));
    assert!(html.contains("WVWZZZ1JZ3W386752"));
    assert!(
        html.contains("CHF 2’009.70"),
        "2023 running costs in de-CH format"
    );
    assert!(html.contains("10.03.2023"));
    assert!(html.contains("6.00 l/100 km"));
    assert!(html.contains("Garage Muster"));
    assert!(html.contains("W 712/95"));
    assert!(html.contains(
        &call(&d, "list", json!({ "kind": "document", "vehicle_id": v }))[0]["sha256"]
            .as_str()
            .unwrap()
            .to_string()
    ));
    assert!(html.contains("<tr data-period=\"2023\" data-currency=\"CHF\">"));
    let en = call(
        &d,
        "export",
        json!({ "vehicle_id": v, "kind": "report", "today": "2024-06-01", "lang": "en" }),
    );
    let en = std::fs::read_to_string(en["path"].as_str().unwrap()).unwrap();
    assert!(
        en.contains("CHF 2,009.70") && en.contains("Vehicle report") && en.contains("01/06/2024")
    );
    let target = dir.path().join("fuel.csv");
    call(
        &d,
        "export",
        json!({ "vehicle_id": v, "kind": "fuel", "path": target }),
    );
    assert_eq!(
        fail(
            &d,
            "export",
            json!({ "vehicle_id": v, "kind": "fuel", "path": target })
        )
        .code,
        "exists"
    );
    assert!(
        col(&costs, "description").contains(&"'=1+2".to_string()),
        "formula-like text is neutralised"
    );
}

fn rewrite_zip(src: &Path, dst: &Path, edit: impl Fn(&str, Vec<u8>) -> Option<(String, Vec<u8>)>) {
    let mut z = zip::ZipArchive::new(std::fs::File::open(src).unwrap()).unwrap();
    let mut w = zip::ZipWriter::new(std::fs::File::create(dst).unwrap());
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        if let Some((n, b)) = edit(&name, b) {
            w.start_file(n, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(&b).unwrap();
        }
    }
    w.finish().unwrap();
}

#[test]
fn backup_and_restore_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("data");
    populate(&d, &dir.path().join("in"));
    let before = snapshot(&d);
    let hashes = attachment_hashes(&d);
    let zip_path = dir.path().join("garage-backup.zip");
    let b = call(&d, "backup", json!({ "path": zip_path }));
    assert_eq!(b["manifest"]["files"].as_array().unwrap().len(), 3);
    assert_eq!(b["manifest"]["counts"]["documents"], 3);
    assert!(b["warnings"].as_array().unwrap().is_empty());
    assert_eq!(
        fail(&d, "backup", json!({ "path": zip_path })).code,
        "exists"
    );
    let i = call(&d, "inspect_backup", json!({ "path": zip_path }));
    assert_eq!(i["ok"], true, "{i}");
    assert_eq!(i["attachments"], 2);

    let restored = dir.path().join("restored");
    let r = call(
        &d,
        "restore",
        json!({ "path": zip_path, "mode": "new", "target": restored }),
    );
    assert!(r["kept"].is_null());
    assert_eq!(snapshot(&restored), before);
    assert_eq!(attachment_hashes(&restored), hashes);
    assert_eq!(
        fail(
            &d,
            "restore",
            json!({ "path": zip_path, "mode": "new", "target": restored })
        )
        .code,
        "target_not_empty"
    );

    let v = before["vehicles"][0]["vehicle"]["id"].as_i64().unwrap();
    save(
        &d,
        "cost",
        v,
        json!({ "date": "2024-02-01", "category": "parking", "amount": 500 }),
    );
    assert_eq!(
        fail(
            &d,
            "restore",
            json!({ "path": zip_path, "mode": "replace" })
        )
        .code,
        "confirm_required"
    );
    assert_eq!(
        call(&d, "list", json!({ "kind": "cost", "vehicle_id": v }))
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let r = call(
        &d,
        "restore",
        json!({ "path": zip_path, "mode": "replace", "confirm": true }),
    );
    let kept = Path::new(r["kept"].as_str().unwrap()).to_path_buf();
    assert!(kept.join("garage.sqlite3").is_file());
    assert_eq!(attachment_hashes(&kept), hashes);
    assert_eq!(snapshot(&d), before);
    assert_eq!(attachment_hashes(&d), hashes);
    let old = rusqlite::Connection::open(kept.join("garage.sqlite3")).unwrap();
    let n: i64 = old
        .query_row("SELECT COUNT(*) FROM costs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 3, "the replaced data is kept, not deleted");
}

#[test]
fn damaged_or_foreign_archives_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().join("data");
    populate(&d, &dir.path().join("in"));
    let good = dir.path().join("good.zip");
    call(&d, "backup", json!({ "path": good }));
    let before = snapshot(&d);

    let bad = dir.path().join("flipped.zip");
    rewrite_zip(&good, &bad, |n, mut b| {
        if n.ends_with(".jpg") {
            b[5] ^= 1;
        }
        Some((n.to_string(), b))
    });
    let i = call(&d, "inspect_backup", json!({ "path": bad }));
    assert_eq!(i["ok"], false);
    assert!(
        i["problems"][0]
            .as_str()
            .unwrap()
            .contains("does not match its SHA-256"),
        "{i}"
    );
    let target = dir.path().join("t1");
    assert_eq!(
        fail(
            &d,
            "restore",
            json!({ "path": bad, "mode": "new", "target": target })
        )
        .code,
        "backup_invalid"
    );
    assert!(!target.exists());
    assert_eq!(
        fail(
            &d,
            "restore",
            json!({ "path": bad, "mode": "replace", "confirm": true })
        )
        .code,
        "backup_invalid"
    );
    assert_eq!(snapshot(&d), before);

    let slip = dir.path().join("slip.zip");
    rewrite_zip(&good, &slip, |n, b| {
        Some((
            if n.ends_with(".jpg") {
                "../evil.jpg".to_string()
            } else {
                n.to_string()
            },
            b,
        ))
    });
    let i = call(&d, "inspect_backup", json!({ "path": slip }));
    assert_eq!(i["ok"], false);
    assert!(i["problems"].to_string().contains("evil"));

    let extra = dir.path().join("extra.zip");
    rewrite_zip(&good, &extra, |n, b| {
        Some((
            if n.ends_with(".pdf") {
                "attachments/zz/unlisted.pdf".to_string()
            } else {
                n.to_string()
            },
            b,
        ))
    });
    assert_eq!(
        call(&d, "inspect_backup", json!({ "path": extra }))["ok"],
        false
    );

    let nomanifest = dir.path().join("nomanifest.zip");
    rewrite_zip(&good, &nomanifest, |n, b| {
        (n != "manifest.json").then(|| (n.to_string(), b))
    });
    assert_eq!(
        fail(&d, "inspect_backup", json!({ "path": nomanifest })).code,
        "archive_invalid"
    );
    let notzip = dir.path().join("note.txt");
    std::fs::write(&notzip, "hello").unwrap();
    assert_eq!(
        fail(&d, "inspect_backup", json!({ "path": notzip })).code,
        "archive_invalid"
    );
}
