mod common;

use common::*;
use opengarage_core::sha256_file;
use serde_json::{json, Value};
use std::path::Path;

struct Setup {
    v: i64,
    other: i64,
    svc: i64,
    cost: i64,
    part: i64,
    other_cost: i64,
}

fn setup(d: &Path) -> Setup {
    let v = vehicle(d, json!({ "name": "Golf" }));
    let other = vehicle(d, json!({ "name": "Bike", "kind": "motorcycle" }));
    let svc = save(
        d,
        "service",
        v,
        json!({ "date": "2024-03-01", "km": 20_000, "title": "Service" }),
    )["id"]
        .as_i64()
        .unwrap();
    let cost = save(
        d,
        "cost",
        v,
        json!({ "date": "2024-01-05", "category": "insurance", "amount": 98_000 }),
    )["id"]
        .as_i64()
        .unwrap();
    let part = save(
        d,
        "part",
        v,
        json!({ "date": "2024-03-01", "name": "Battery", "amount": 19_900 }),
    )["id"]
        .as_i64()
        .unwrap();
    let other_cost = save(
        d,
        "cost",
        other,
        json!({ "date": "2024-01-05", "category": "tax", "amount": 5_000 }),
    )["id"]
        .as_i64()
        .unwrap();
    Setup {
        v,
        other,
        svc,
        cost,
        part,
        other_cost,
    }
}

fn file(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

#[test]
fn links_expiry_and_categories_are_validated_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let s = setup(d);
    let f = file(dir.path(), "policy.pdf", "%PDF-1.4 policy 980.00");
    let doc = call(
        d,
        "add_document",
        json!({ "vehicle_id": s.v, "path": f, "name": "Policy 2024", "category": "insurance", "expires": "2024-12-31", "cost_id": s.cost, "today": "2024-01-06" }),
    );
    assert_eq!(
        (
            doc["expires"].as_str(),
            doc["cost_id"].as_i64(),
            doc["category"].as_str()
        ),
        (Some("2024-12-31"), Some(s.cost), Some("insurance"))
    );
    let e = fail(
        d,
        "add_document",
        json!({ "vehicle_id": s.v, "path": f, "cost_id": s.other_cost, "today": "2024-01-06" }),
    );
    assert_eq!(e.code, "link_other_vehicle");
    assert_eq!(
        call(d, "list", json!({ "kind": "document", "vehicle_id": s.v }))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let id = doc["id"].as_i64().unwrap();
    let u = call(
        d,
        "update_document",
        json!({ "id": id, "name": "Policy 2024 (renewed)", "category": "insurance", "expires": "2025-12-31", "cost_id": s.cost, "part_id": s.part, "service_id": s.svc, "note": "renewed" }),
    );
    assert_eq!(
        (
            u["expires"].as_str(),
            u["part_id"].as_i64(),
            u["service_id"].as_i64(),
            u["note"].as_str()
        ),
        (
            Some("2025-12-31"),
            Some(s.part),
            Some(s.svc),
            Some("renewed")
        )
    );
    let e = fail(
        d,
        "update_document",
        json!({ "id": id, "name": "x", "category": "insurance", "part_id": 9999 }),
    );
    assert_eq!(e.code, "not_found");
    let e = fail(
        d,
        "update_document",
        json!({ "id": id, "name": "x", "category": "nonsense" }),
    );
    assert_eq!(e.code, "invalid");
    let kept = call(d, "list", json!({ "kind": "document", "vehicle_id": s.v }))[0].clone();
    assert_eq!(
        kept["name"], "Policy 2024 (renewed)",
        "failed updates change nothing"
    );
    call(d, "delete", json!({ "kind": "cost", "id": s.cost }));
    let after = call(d, "list", json!({ "kind": "document", "vehicle_id": s.v }))[0].clone();
    assert!(after["cost_id"].is_null());
    assert_eq!(after["part_id"], s.part);
    let _ = s.other;
}

#[test]
fn documents_can_be_searched_and_filtered() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let s = setup(d);
    let add = |name: &str, cat: &str, exp: Option<&str>, extra: Value| {
        let f = file(dir.path(), &format!("{name}.pdf"), name);
        let mut a = json!({ "vehicle_id": s.v, "path": f, "name": name, "category": cat, "expires": exp, "today": "2024-06-01" });
        for (k, v) in extra.as_object().unwrap() {
            a[k] = v.clone();
        }
        call(d, "add_document", a)["id"].as_i64().unwrap()
    };
    let ins = add(
        "Insurance certificate",
        "insurance",
        Some("2024-12-31"),
        json!({ "cost_id": s.cost }),
    );
    let vig = add(
        "Motorway vignette",
        "vignette",
        Some("2025-01-31"),
        json!({}),
    );
    let inv = add(
        "Service invoice",
        "invoice",
        None,
        json!({ "service_id": s.svc, "note": "Garage Meier oil change" }),
    );
    let f = file(dir.path(), "bike.pdf", "bike");
    call(
        d,
        "add_document",
        json!({ "vehicle_id": s.other, "path": f, "name": "Bike insurance", "category": "insurance", "today": "2024-06-01" }),
    );
    let ids = |f: Value| -> Vec<i64> {
        let mut a = f;
        a["today"] = json!("2024-12-15");
        call(d, "find_documents", a)
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_i64().unwrap())
            .collect()
    };
    assert_eq!(ids(json!({ "vehicle_id": s.v })), vec![ins, vig, inv]);
    assert_eq!(ids(json!({ "category": "insurance" })).len(), 2);
    assert_eq!(
        ids(json!({ "vehicle_id": s.v, "category": "insurance" })),
        vec![ins]
    );
    assert_eq!(
        ids(json!({ "vehicle_id": s.v, "q": "meier" })),
        vec![inv],
        "note is searched"
    );
    assert_eq!(
        ids(json!({ "vehicle_id": s.v, "q": "VIGNETTE" })),
        vec![vig]
    );
    assert_eq!(
        ids(json!({ "vehicle_id": s.v, "expiring_within": 30 })),
        vec![ins]
    );
    assert_eq!(
        ids(json!({ "vehicle_id": s.v, "expiring_within": 60 })),
        vec![ins, vig]
    );
    assert_eq!(
        ids(json!({ "vehicle_id": s.v, "linked": "service" })),
        vec![inv]
    );
    assert_eq!(
        ids(json!({ "vehicle_id": s.v, "linked": "cost" })),
        vec![ins]
    );
    assert_eq!(
        ids(json!({ "vehicle_id": s.v, "linked": "none" })),
        vec![vig]
    );
}

#[test]
fn verifying_all_documents_reports_missing_and_changed_files_without_deleting() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let s = setup(d);
    let add = |name: &str, body: &str| {
        let f = file(dir.path(), &format!("{name}.pdf"), body);
        call(
            d,
            "add_document",
            json!({ "vehicle_id": s.v, "path": f, "name": name, "today": "2024-06-01" }),
        )
    };
    let a = add("Invoice A", "content A");
    let b = add("Invoice B", "content B");
    let c = add("Invoice C", "content C");
    let copy = add("Invoice C copy", "content C");
    let r = call(d, "verify_documents", json!({}));
    assert_eq!(
        (
            r["checked"].as_i64(),
            r["ok"].as_i64(),
            r["files"].as_i64(),
            r["bytes"].as_i64()
        ),
        (Some(4), Some(4), Some(3), Some(27))
    );
    let path = |doc: &Value| {
        doc["stored"]
            .as_str()
            .unwrap()
            .split('/')
            .fold(d.to_path_buf(), |p, s| p.join(s))
    };
    std::fs::remove_file(path(&a)).unwrap();
    std::fs::write(path(&c), "tampered C").unwrap();
    let before_b = sha256_file(&path(&b)).unwrap();
    let r = call(d, "verify_documents", json!({ "vehicle_id": s.v }));
    assert_eq!(
        (
            r["checked"].as_i64(),
            r["ok"].as_i64(),
            r["missing"].as_i64(),
            r["changed"].as_i64()
        ),
        (Some(4), Some(1), Some(1), Some(2))
    );
    let by = |id: &Value| {
        r["documents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == *id)
            .unwrap()
            .clone()
    };
    assert_eq!(by(&a["id"])["problem"], "missing");
    assert!(by(&a["id"])["actual_sha256"].is_null());
    let ch = by(&c["id"]);
    assert_eq!(ch["problem"], "changed");
    assert_eq!(ch["expected_sha256"], c["sha256"]);
    assert_eq!(
        ch["actual_sha256"],
        opengarage_core::sha256_bytes(b"tampered C")
    );
    assert_eq!(by(&copy["id"])["problem"], "changed");
    assert_eq!(by(&b["id"])["ok"], true);
    assert_eq!(
        std::fs::read_to_string(path(&c)).unwrap(),
        "tampered C",
        "the changed file is left in place"
    );
    assert_eq!(sha256_file(&path(&b)).unwrap(), before_b);
    assert_eq!(
        call(d, "list", json!({ "kind": "document", "vehicle_id": s.v }))
            .as_array()
            .unwrap()
            .len(),
        4,
        "no record is removed"
    );
    assert_eq!(
        call(d, "verify_documents", json!({ "vehicle_id": s.other }))["checked"],
        0
    );
}
