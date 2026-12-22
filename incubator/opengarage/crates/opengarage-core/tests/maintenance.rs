mod common;

use common::*;
use serde_json::{json, Value};
use std::path::Path;

fn rem(d: &Path, vid: i64, today: &str, item: i64) -> Value {
    call(d, "reminders", json!({ "vehicle_id": vid, "today": today }))
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["item_id"] == item && r["source"] == "item")
        .cloned()
        .unwrap()
}

fn setup(d: &Path) -> (i64, i64) {
    let v = vehicle(
        d,
        json!({ "purchase_date": "2024-01-01", "purchase_km": 10_000 }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-03-01", "km": 13_000 }),
    );
    let oil = save(
        d,
        "item",
        v,
        json!({ "name": "Oil and filter", "interval_km": 10_000, "interval_months": 12, "template": "oil" }),
    )["id"]
        .as_i64()
        .unwrap();
    (v, oil)
}

#[test]
fn templates_match_the_vehicle_and_are_applied_in_one_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let car = vehicle(d, json!({ "name": "Petrol car" }));
    let bike = vehicle(d, json!({ "name": "Bike", "kind": "motorcycle" }));
    let ev = vehicle(d, json!({ "name": "EV", "fuel": "electric" }));
    let keys = |v: i64, lang: &str| -> Vec<String> {
        call(d, "templates", json!({ "vehicle_id": v, "lang": lang }))
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["key"].as_str().unwrap().to_string())
            .collect()
    };
    let k = keys(car, "en");
    assert!(
        k.contains(&"oil".into()) && k.contains(&"timing_belt".into()) && k.contains(&"mfk".into())
    );
    assert!(!k.contains(&"chain".into()) && !k.contains(&"battery_12v".into()));
    let k = keys(bike, "en");
    assert!(
        k.contains(&"chain".into())
            && k.contains(&"moto_oil".into())
            && !k.contains(&"timing_belt".into())
    );
    let k = keys(ev, "en");
    assert!(
        k.contains(&"battery_12v".into())
            && !k.contains(&"oil".into())
            && !k.contains(&"spark_plugs".into())
    );
    let de = call(d, "templates", json!({ "vehicle_id": car, "lang": "de" }));
    assert!(de.to_string().contains("Zahnriemen"));

    let r = call(
        d,
        "apply_templates",
        json!({ "vehicle_id": car, "items": [
            { "template": "oil", "name": "Oil and filter", "interval_km": 20_000, "interval_months": 24 },
            { "template": "mfk", "name": "MFK inspection", "interval_months": 36, "base_date": "2024-05-01" },
        ] }),
    );
    assert_eq!(r["created"].as_array().unwrap().len(), 2);
    let items = call(d, "list", json!({ "kind": "item", "vehicle_id": car }));
    let oil = items
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "Oil and filter")
        .unwrap();
    assert_eq!(
        (
            oil["interval_km"].as_i64(),
            oil["interval_months"].as_i64(),
            oil["template"].as_str()
        ),
        (Some(20_000), Some(24), Some("oil"))
    );
    let t = call(d, "templates", json!({ "vehicle_id": car }));
    assert_eq!(
        t.as_array()
            .unwrap()
            .iter()
            .find(|x| x["key"] == "oil")
            .unwrap()["exists"],
        true
    );

    let r = call(
        d,
        "apply_templates",
        json!({ "vehicle_id": car, "items": [{ "name": "oil and filter", "interval_km": 5_000 }, { "name": "Brake fluid", "interval_months": 24 }] }),
    );
    assert_eq!(r["skipped"], json!(["oil and filter"]));
    assert_eq!(r["created"].as_array().unwrap().len(), 1);

    let e = fail(
        d,
        "apply_templates",
        json!({ "vehicle_id": car, "items": [{ "name": "Air filter", "interval_km": 30_000 }, { "name": "Broken", "interval_km": 0 }] }),
    );
    assert_eq!(e.code, "positive");
    assert_eq!(e.params["item"], "Broken");
    let n = call(d, "list", json!({ "kind": "item", "vehicle_id": car }));
    assert_eq!(
        n.as_array().unwrap().len(),
        3,
        "the valid first item was rolled back too"
    );
}

#[test]
fn whichever_comes_first_with_projection_basis_and_configurable_lead() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let (v, oil) = setup(d);
    let r = rem(d, v, "2024-06-01", oil);
    assert_eq!(r["last_from"], "purchase");
    assert_eq!(r["due_date"], "2025-01-01");
    assert_eq!(r["due_km"], 20_000);
    assert_eq!(r["km_left"], 7_000);
    assert_eq!(
        r["projected_date"], "2024-07-19",
        "7000 km at 3000 km per 60 days = 140 days after 2024-03-01"
    );
    assert_eq!(
        (r["next_date"].as_str(), r["due_by"].as_str()),
        (Some("2024-07-19"), Some("km"))
    );
    assert_eq!(
        r["rate"],
        json!({ "km_per_day": 50.0, "from": "2024-01-01", "to": "2024-03-01", "km": 3_000, "days": 60 })
    );
    assert_eq!(
        (
            r["status"].as_str(),
            r["lead_days"].as_i64(),
            r["lead_km"].as_i64()
        ),
        (Some("ok"), Some(30), Some(1_000))
    );

    assert_eq!(
        call(
            d,
            "set_lead",
            json!({ "lead": { "days": 60, "km": 1_500 } })
        )["days"],
        60
    );
    assert_eq!(
        call(d, "settings", json!({}))["lead"],
        json!({ "days": 60, "km": 1_500 })
    );
    let r = rem(d, v, "2024-06-01", oil);
    assert_eq!(
        (r["status"].as_str(), r["estimated"].as_bool()),
        (Some("soon"), Some(true)),
        "48 days to the projected date with a 60-day lead"
    );
    assert_eq!(
        fail(d, "set_lead", json!({ "lead": { "days": -1, "km": 0 } })).code,
        "lead_range"
    );

    let mut it = call(d, "list", json!({ "kind": "item", "vehicle_id": v }))[0].clone();
    it["lead_days"] = json!(10);
    call(d, "save", json!({ "kind": "item", "record": it }));
    assert_eq!(
        rem(d, v, "2024-06-01", oil)["status"],
        "ok",
        "item lead overrides the default"
    );
    assert_eq!(rem(d, v, "2024-07-10", oil)["status"], "soon");
    assert_eq!(
        (
            rem(d, v, "2024-07-19", oil)["status"].as_str(),
            rem(d, v, "2024-07-19", oil)["estimated"].as_bool()
        ),
        (Some("due"), Some(true))
    );
    assert_eq!(
        (
            rem(d, v, "2024-07-20", oil)["status"].as_str(),
            rem(d, v, "2024-07-20", oil)["estimated"].as_bool()
        ),
        (Some("overdue"), Some(true))
    );

    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-07-25", "km": 20_500 }),
    );
    let r = rem(d, v, "2024-07-25", oil);
    assert_eq!(
        (
            r["status"].as_str(),
            r["estimated"].as_bool(),
            r["km_left"].as_i64(),
            r["due_by"].as_str()
        ),
        (Some("overdue"), Some(false), Some(-500), Some("km"))
    );
    let s = call(d, "vehicles", json!({ "today": "2024-07-25" }));
    assert_eq!(
        (s[0]["overdue"].as_i64(), s[0]["due"].as_i64()),
        (Some(1), Some(0))
    );
}

#[test]
fn marking_done_creates_the_service_in_one_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let (v, oil) = setup(d);
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-07-25", "km": 20_500 }),
    );
    let e = fail(
        d,
        "complete_item",
        json!({ "item_id": oil, "date": "2024-07-26", "km": 15_000, "amount": 12_000 }),
    );
    assert_eq!(e.code, "odometer_backwards");
    assert_eq!(
        call(d, "list", json!({ "kind": "service", "vehicle_id": v })),
        json!([])
    );
    assert_eq!(
        call(
            d,
            "item_history",
            json!({ "item_id": oil, "today": "2024-07-26" })
        )["entries"],
        json!([])
    );

    let r = call(
        d,
        "complete_item",
        json!({ "item_id": oil, "date": "2024-07-26", "km": 20_600, "workshop": "Garage Muster", "amount": 18_950, "today": "2024-07-26" }),
    );
    let s = &r["service"];
    assert_eq!(
        (
            s["title"].as_str(),
            s["kind"].as_str(),
            s["km"].as_i64(),
            s["amount"].as_i64(),
            s["currency"].as_str()
        ),
        (
            Some("Oil and filter"),
            Some("service"),
            Some(20_600),
            Some(18_950),
            Some("CHF")
        )
    );
    assert_eq!(s["items"], json!([oil]));
    let r = rem(d, v, "2024-07-26", oil);
    assert_eq!(
        (
            r["last_from"].as_str(),
            r["last_km"].as_i64(),
            r["due_km"].as_i64(),
            r["due_date"].as_str(),
            r["status"].as_str()
        ),
        (
            Some("service"),
            Some(20_600),
            Some(30_600),
            Some("2025-07-26"),
            Some("ok")
        )
    );
    let costs = call(d, "costs", json!({ "vehicle_id": v }));
    assert_eq!(costs["report"]["all"]["totals"]["CHF"], 18_950);

    call(
        d,
        "complete_item",
        json!({ "item_id": oil, "date": "2025-08-01", "km": 31_000 }),
    );
    let h = call(
        d,
        "item_history",
        json!({ "item_id": oil, "today": "2025-08-02" }),
    );
    let e = h["entries"].as_array().unwrap();
    assert_eq!(e.len(), 2);
    assert_eq!(
        (
            e[0]["date"].as_str(),
            e[0]["km_since"].as_i64(),
            e[0]["days_since"].as_i64(),
            e[0]["from_reminder"].as_bool()
        ),
        (Some("2025-08-01"), Some(10_400), Some(371), Some(true))
    );
    assert_eq!(h["reminder"]["due_km"], 41_000);
}

#[test]
fn postponing_needs_a_reason_and_ends_with_the_next_service() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let (v, oil) = setup(d);
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-07-25", "km": 20_500 }),
    );
    assert_eq!(rem(d, v, "2024-07-25", oil)["status"], "overdue");
    let base = json!({ "item_id": oil, "date": "2024-07-25", "until_km": 22_000 });
    let mut a = base.clone();
    a["reason"] = json!("  ");
    assert_eq!(fail(d, "postpone_item", a).code, "required");
    let mut a = base.clone();
    a["reason"] = json!("Workshop booked");
    a["until_km"] = json!(20_000);
    assert_eq!(fail(d, "postpone_item", a).code, "postpone_km");
    assert_eq!(fail(d, "postpone_item", json!({ "item_id": oil, "date": "2024-07-25", "until_date": "2024-07-25", "reason": "x" })).code, "postpone_date");
    assert_eq!(
        fail(
            d,
            "postpone_item",
            json!({ "item_id": oil, "date": "2024-07-25", "reason": "x" })
        )
        .code,
        "postpone_target"
    );

    let ev = call(
        d,
        "postpone_item",
        json!({ "item_id": oil, "date": "2024-07-25", "until_date": "2024-08-31", "until_km": 22_000, "reason": "Workshop booked for August" }),
    );
    let r = rem(d, v, "2024-07-26", oil);
    assert_eq!(
        (
            r["due_km"].as_i64(),
            r["due_date"].as_str(),
            r["status"].as_str()
        ),
        (Some(22_000), Some("2024-08-31"), Some("soon"))
    );
    assert_eq!(r["postponed"]["original_due_km"], 20_000);
    assert_eq!(r["postponed"]["original_due_date"], "2025-01-01");
    assert_eq!(r["postponed"]["reason"], "Workshop booked for August");
    let h = call(
        d,
        "item_history",
        json!({ "item_id": oil, "today": "2024-07-26" }),
    );
    assert_eq!(h["entries"][0]["type"], "postponed");
    assert_eq!(h["entries"][0]["reason"], "Workshop booked for August");

    call(
        d,
        "cancel_postponement",
        json!({ "id": ev["id"], "today": "2024-07-26" }),
    );
    assert_eq!(rem(d, v, "2024-07-26", oil)["status"], "overdue");
    let h = call(
        d,
        "item_history",
        json!({ "item_id": oil, "today": "2024-07-26" }),
    );
    assert_eq!(
        (
            h["entries"][0]["type"].as_str(),
            h["entries"][0]["ended"].as_str()
        ),
        (Some("postponed"), Some("2024-07-26")),
        "an ended postponement stays in the history"
    );
    assert_eq!(
        fail(d, "cancel_postponement", json!({ "id": ev["id"] })).code,
        "not_found"
    );

    call(
        d,
        "postpone_item",
        json!({ "item_id": oil, "date": "2024-07-25", "until_km": 22_000, "reason": "Again" }),
    );
    call(
        d,
        "complete_item",
        json!({ "item_id": oil, "date": "2024-08-20", "km": 21_800 }),
    );
    let r = rem(d, v, "2024-08-21", oil);
    assert!(r["postponed"].is_null(), "{r}");
    assert_eq!(r["due_km"], 31_800);
}

#[test]
fn documents_with_an_expiry_date_become_reminders() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let (v, _) = setup(d);
    let f = dir.path().join("policy.pdf");
    std::fs::write(&f, b"%PDF-1.4 synthetic policy\n%%EOF\n").unwrap();
    let add = |name: &str, cat: &str, exp: Option<&str>| {
        call(
            d,
            "add_document",
            json!({ "vehicle_id": v, "path": f, "name": name, "category": cat, "expires": exp, "today": "2024-01-02" }),
        )
    };
    add("Insurance policy 2024", "insurance", Some("2024-12-31"));
    add("Vignette 2024", "vignette", Some("2025-01-31"));
    add("Battery warranty", "warranty", Some("2024-06-30"));
    add("Manual", "manual", None);
    let all = call(
        d,
        "reminders",
        json!({ "vehicle_id": v, "today": "2024-12-15" }),
    );
    let docs: Vec<&Value> = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["source"] == "document")
        .collect();
    assert_eq!(docs.len(), 3);
    let by = |n: &str| docs.iter().find(|r| r["item"] == n).unwrap();
    assert_eq!(
        (
            by("Insurance policy 2024")["status"].as_str(),
            by("Insurance policy 2024")["days_left"].as_i64()
        ),
        (Some("soon"), Some(16))
    );
    assert_eq!(by("Vignette 2024")["status"], "ok");
    assert_eq!(
        (
            by("Battery warranty")["status"].as_str(),
            by("Battery warranty")["category"].as_str()
        ),
        (Some("overdue"), Some("warranty"))
    );
    assert_eq!(
        all[0]["item"], "Battery warranty",
        "overdue first, then by date (30 June before the projected 19 July)"
    );
    let s = call(d, "vehicles", json!({ "today": "2024-12-15" }));
    assert_eq!(
        (s[0]["overdue"].as_i64(), s[0]["soon"].as_i64()),
        (Some(2), Some(1))
    );
    let tl = call(
        d,
        "timeline",
        json!({ "vehicle_id": v, "today": "2024-12-15" }),
    );
    assert!(tl
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["type"] == "expiry" && r["title"] == "Vignette 2024"));
}
