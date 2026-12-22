mod common;

use common::*;
use opengarage_core::db::{DB_FILE, MIGRATIONS};
use opengarage_core::{backup, sha256_bytes, sha256_file};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;

fn populate(d: &Path, files: &Path) -> i64 {
    let v = vehicle(
        d,
        json!({ "purchase_date": "2023-01-01", "purchase_km": 1_000 }),
    );
    let oil = save(
        d,
        "item",
        v,
        json!({ "name": "Oil", "interval_km": 15_000 }),
    )["id"]
        .clone();
    save(
        d,
        "service",
        v,
        json!({ "date": "2023-06-01", "km": 8_000, "title": "Service", "items": [oil] }),
    );
    call(
        d,
        "postpone_item",
        json!({ "item_id": oil, "date": "2023-06-02", "until_km": 30_000, "reason": "test" }),
    );
    std::fs::create_dir_all(files).unwrap();
    let f = files.join("invoice.pdf");
    std::fs::write(&f, b"%PDF-1.4 synthetic\n%%EOF\n").unwrap();
    call(
        d,
        "add_document",
        json!({ "vehicle_id": v, "path": f, "category": "invoice", "expires": "2025-01-01", "today": "2023-06-02" }),
    );
    v
}

fn statuses(i: &Value) -> Vec<(String, String)> {
    i["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["key"].as_str().unwrap().to_string(),
                c["status"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn rewrite(src: &Path, dst: &Path, f: impl Fn(&str, Vec<u8>) -> Vec<u8>) {
    let mut z = zip::ZipArchive::new(std::fs::File::open(src).unwrap()).unwrap();
    let mut w = zip::ZipWriter::new(std::fs::File::create(dst).unwrap());
    for i in 0..z.len() {
        let mut e = z.by_index(i).unwrap();
        let name = e.name().unwrap().to_string();
        let mut b = Vec::new();
        e.read_to_end(&mut b).unwrap();
        w.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(&f(&name, b)).unwrap();
    }
    w.finish().unwrap();
}

#[test]
fn verify_checks_every_step_without_changing_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    populate(d, &dir.path().join("files"));
    let zip = dir.path().join("b.zip");
    call(d, "backup", json!({ "path": zip }));
    let before = sha256_file(&zip).unwrap();
    let i = call(d, "verify_backup", json!({ "path": zip }));
    assert_eq!(i["ok"], true, "{i}");
    let keys: Vec<(String, String)> = [
        "archive",
        "manifest",
        "entries",
        "files",
        "database",
        "counts",
        "documents",
    ]
    .iter()
    .map(|k| (k.to_string(), "ok".to_string()))
    .collect();
    assert_eq!(statuses(&i), keys);
    assert_eq!(i["archive_sha256"], before.0);
    assert_eq!(i["archive_size"], before.1);
    assert_eq!(i["documents_checked"], 1);
    assert_eq!(
        (
            i["db_counts"]["item_events"].as_i64(),
            i["db_counts"]["vehicles"].as_i64()
        ),
        (Some(1), Some(1))
    );
    assert!(i["checks"][4]["detail"]
        .as_str()
        .unwrap()
        .contains("integrity_check: ok"));
    assert_eq!(
        sha256_file(&zip).unwrap(),
        before,
        "verification only reads the archive"
    );
    let last = &call(d, "settings", json!({}))["last_verified_backup"];
    assert_eq!(
        (last["path"].as_str(), last["sha256"].as_str()),
        (Some(zip.to_str().unwrap()), Some(before.0.as_str()))
    );
    let leftovers: Vec<_> = std::fs::read_dir(d)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('.'))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temporary copies are removed: {leftovers:?}"
    );
}

#[test]
fn damaged_archives_are_reported_step_by_step_and_never_recorded_as_verified() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    populate(d, &dir.path().join("files"));
    let good = dir.path().join("good.zip");
    call(d, "backup", json!({ "path": good, "verify": true }));

    let flipped = dir.path().join("flipped.zip");
    rewrite(&good, &flipped, |n, mut b| {
        if n.starts_with("attachments/") {
            b[0] ^= 0xff;
        }
        b
    });
    let i = call(d, "verify_backup", json!({ "path": flipped }));
    assert_eq!(i["ok"], false);
    let st = statuses(&i);
    assert_eq!(st[3], ("files".into(), "failed".into()));
    assert_eq!(st[4], ("database".into(), "skipped".into()));
    assert!(i["problems"][0]
        .as_str()
        .unwrap()
        .contains("does not match its SHA-256"));

    let counts = dir.path().join("counts.zip");
    rewrite(&good, &counts, |n, b| {
        if n == "manifest.json" {
            let mut m: Value = serde_json::from_slice(&b).unwrap();
            m["counts"]["vehicles"] = json!(7);
            serde_json::to_vec(&m).unwrap()
        } else {
            b
        }
    });
    let i = call(d, "verify_backup", json!({ "path": counts }));
    assert_eq!(i["ok"], false);
    let st = statuses(&i);
    assert_eq!(
        (st[4].1.as_str(), st[5].1.as_str(), st[6].1.as_str()),
        ("ok", "failed", "ok")
    );

    let notzip = dir.path().join("notzip.zip");
    std::fs::write(&notzip, b"not a zip").unwrap();
    let i = call(d, "verify_backup", json!({ "path": notzip }));
    assert_eq!(i["ok"], false);
    assert_eq!(statuses(&i)[0], ("archive".into(), "failed".into()));
    assert!(statuses(&i)[1..].iter().all(|s| s.1 == "skipped"));
    let i = call(
        d,
        "verify_backup",
        json!({ "path": dir.path().join("missing.zip") }),
    );
    assert_eq!(i["ok"], false);

    let last = &call(d, "settings", json!({}))["last_verified_backup"];
    assert_eq!(
        last["path"],
        good.to_str().unwrap(),
        "failed checks never replace the last verified backup"
    );
}

#[test]
fn backup_with_verification_never_overwrites_the_last_verified_backup() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let v = populate(d, &dir.path().join("files"));
    let zip = dir.path().join("verified.zip");
    let r = call(d, "backup", json!({ "path": zip, "verify": true }));
    assert_eq!(r["verification"]["ok"], true, "{r}");
    let h = sha256_file(&zip).unwrap();
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-01-01", "km": 20_000 }),
    );
    assert_eq!(
        fail(d, "backup", json!({ "path": zip, "verify": true })).code,
        "exists"
    );
    assert_eq!(sha256_file(&zip).unwrap(), h);
    let parts: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(parts.is_empty());
    assert_eq!(
        call(d, "settings", json!({}))["last_verified_backup"]["sha256"],
        h.0
    );
}

#[test]
fn a_backup_written_by_the_previous_schema_verifies_and_restores() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old.sqlite3");
    {
        let c = rusqlite::Connection::open(&old).unwrap();
        c.execute_batch(MIGRATIONS[0]).unwrap();
        c.execute_batch(MIGRATIONS[1]).unwrap();
        c.pragma_update(None, "user_version", 2).unwrap();
        c.execute("INSERT INTO vehicles (kind, name, fuel, currency) VALUES ('car', 'Schema 2 car', 'petrol', 'CHF')", []).unwrap();
        c.execute(
            "INSERT INTO items (vehicle_id, name, interval_months) VALUES (1, 'MFK', 36)",
            [],
        )
        .unwrap();
    }
    let counts = backup::counts(&rusqlite::Connection::open(&old).unwrap()).unwrap();
    assert!(!counts.contains_key("item_events"));
    let bytes = std::fs::read(&old).unwrap();
    let manifest = json!({ "format": "opengarage-backup", "version": 1, "created": 1_700_000_000u64, "app_version": "0.1.0", "schema_version": 2,
        "files": [{ "path": DB_FILE, "size": bytes.len(), "sha256": sha256_bytes(&bytes) }], "counts": counts });
    let zip = dir.path().join("schema2.zip");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
    w.start_file("manifest.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    w.write_all(manifest.to_string().as_bytes()).unwrap();
    w.start_file(DB_FILE, zip::write::SimpleFileOptions::default())
        .unwrap();
    w.write_all(&bytes).unwrap();
    w.finish().unwrap();
    let d = &dir.path().join("data");
    let i = call(d, "verify_backup", json!({ "path": zip }));
    assert_eq!(i["ok"], true, "{i}");
    let target = dir.path().join("restored");
    call(
        d,
        "restore",
        json!({ "path": zip, "mode": "new", "target": target }),
    );
    let info = call(&target, "info", json!({}));
    assert_eq!(info["schema_version"], opengarage_core::db::SCHEMA_VERSION);
    let items = call(&target, "list", json!({ "kind": "item", "vehicle_id": 1 }));
    assert_eq!(
        (items[0]["name"].as_str(), items[0]["lead_days"].is_null()),
        (Some("MFK"), true)
    );
}
