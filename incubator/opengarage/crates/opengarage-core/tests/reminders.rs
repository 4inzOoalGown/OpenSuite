mod common;

use common::*;
use serde_json::{json, Value};
use std::path::Path;

struct Setup {
    v: i64,
    oil: i64,
    brakes: i64,
    mfk: i64,
    tyres: i64,
    filter: i64,
    monthly: i64,
}

fn setup(d: &Path) -> Setup {
    let v = vehicle(
        d,
        json!({ "purchase_date": "2022-01-31", "purchase_km": 0 }),
    );
    let item = |name: &str, km: Value, months: Value, extra: Value| {
        let mut r = json!({ "name": name, "interval_km": km, "interval_months": months });
        for (k, x) in extra.as_object().unwrap() {
            r[k] = x.clone();
        }
        save(d, "item", v, r)["id"].as_i64().unwrap()
    };
    let oil = item("Oil", json!(15_000), json!(12), json!({}));
    let brakes = item(
        "Brakes",
        json!(20_000),
        Value::Null,
        json!({ "base_km": 20_000 }),
    );
    let mfk = item(
        "MFK",
        Value::Null,
        json!(12),
        json!({ "base_date": "2024-02-29" }),
    );
    let tyres = item("Tyres", json!(40_000), json!(48), json!({}));
    let filter = item("Cabin filter", json!(5_000), Value::Null, json!({}));
    let monthly = item("Check", Value::Null, json!(1), json!({}));
    save(
        d,
        "service",
        v,
        json!({ "date": "2024-01-31", "km": 30_000, "title": "Big service", "items": [oil, tyres, filter, monthly] }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-07-31", "km": 36_000 }),
    );
    Setup {
        v,
        oil,
        brakes,
        mfk,
        tyres,
        filter,
        monthly,
    }
}

fn rem(d: &Path, v: i64, today: &str, item: i64) -> Value {
    call(d, "reminders", json!({ "vehicle_id": v, "today": today }))
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["item_id"] == item)
        .unwrap()
        .clone()
}

#[test]
fn date_and_km_whichever_comes_first() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let s = setup(d);
    let r = rem(d, s.v, "2024-12-01", s.oil);
    assert_eq!(r["last_date"], "2024-01-31");
    assert_eq!(r["last_km"], 30_000);
    assert_eq!(r["due_date"], "2025-01-31");
    assert_eq!(r["due_km"], 45_000);
    assert_eq!(r["current_km"], 36_000);
    assert_eq!(r["km_left"], 9_000);
    assert_eq!(
        r["projected_date"], "2025-04-30",
        "9000 km at 6000 km per 182 days = 273 days after 2024-07-31"
    );
    assert_eq!(r["next_date"], "2025-01-31");
    assert_eq!(r["due_by"], "date");
    assert_eq!(r["status"], "ok");
    assert_eq!(rem(d, s.v, "2025-01-05", s.oil)["status"], "soon");
    assert_eq!(rem(d, s.v, "2025-01-30", s.oil)["days_left"], 1);
    let due = rem(d, s.v, "2025-01-31", s.oil);
    assert_eq!(
        (
            due["status"].as_str(),
            due["days_left"].as_i64(),
            due["estimated"].as_bool()
        ),
        (Some("due"), Some(0), Some(false))
    );

    let t = rem(d, s.v, "2024-12-01", s.tyres);
    assert_eq!(t["due_date"], "2028-01-31");
    assert_eq!(t["projected_date"], "2027-05-29", "34000 km need 1032 days");
    assert_eq!(t["next_date"], "2027-05-29");
    assert_eq!(t["due_by"], "km");
    assert_eq!(t["status"], "ok");
}

#[test]
fn km_only_interval_uses_projection_and_reading() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let s = setup(d);
    let b = rem(d, s.v, "2024-10-15", s.brakes);
    assert_eq!(b["last_from"], "base");
    assert_eq!(b["due_km"], 40_000);
    assert_eq!(
        b["projected_date"], "2024-11-30",
        "4000 km need ceil(121.3) = 122 days"
    );
    assert!(b["due_date"].is_null());
    assert_eq!(b["status"], "ok");
    let b = rem(d, s.v, "2024-11-01", s.brakes);
    assert_eq!(
        (b["status"].as_str(), b["estimated"].as_bool()),
        (Some("soon"), Some(true))
    );
    let b = rem(d, s.v, "2024-12-01", s.brakes);
    assert_eq!(
        (b["status"].as_str(), b["estimated"].as_bool()),
        (Some("overdue"), Some(true))
    );
    let f = rem(d, s.v, "2024-08-01", s.filter);
    assert_eq!(f["due_km"], 35_000);
    assert_eq!(f["km_left"], -1_000);
    assert_eq!(
        (
            f["status"].as_str(),
            f["due_by"].as_str(),
            f["estimated"].as_bool()
        ),
        (Some("overdue"), Some("km"), Some(false))
    );
    save(
        d,
        "service",
        s.v,
        json!({ "date": "2024-08-01", "km": 36_100, "title": "Filter", "items": [s.filter] }),
    );
    let f = rem(d, s.v, "2024-08-02", s.filter);
    assert_eq!(
        (f["due_km"].as_i64(), f["status"].as_str()),
        (Some(41_100), Some("ok"))
    );
}

#[test]
fn month_ends_and_leap_years() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let s = setup(d);
    let m = rem(d, s.v, "2024-02-01", s.mfk);
    assert_eq!(m["due_date"], "2025-02-28", "29 Feb 2024 + 12 months");
    assert_eq!(rem(d, s.v, "2025-02-27", s.mfk)["status"], "soon");
    assert_eq!(rem(d, s.v, "2025-02-28", s.mfk)["status"], "due");
    assert_eq!(
        rem(d, s.v, "2024-02-01", s.monthly)["due_date"],
        "2024-02-29",
        "31 Jan 2024 + 1 month"
    );
    save(
        d,
        "service",
        s.v,
        json!({ "date": "2023-01-31", "title": "old", "items": [] }),
    );
    let v2 = vehicle(d, json!({ "name": "Second" }));
    let it = save(
        d,
        "item",
        v2,
        json!({ "name": "Check", "interval_months": 1, "base_date": "2023-01-31" }),
    )["id"]
        .as_i64()
        .unwrap();
    let r = rem(d, v2, "2023-02-01", it);
    assert_eq!(r["due_date"], "2023-02-28");
    assert_eq!(r["status"], "soon");
    assert!(r["reasons"].as_array().unwrap().is_empty());
}

#[test]
fn unavailable_values_have_reasons() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let v = vehicle(d, json!({}));
    let it = save(
        d,
        "item",
        v,
        json!({ "name": "Oil", "interval_km": 10_000, "interval_months": 12 }),
    )["id"]
        .as_i64()
        .unwrap();
    let r = rem(d, v, "2024-01-01", it);
    assert_eq!(r["status"], "unknown");
    assert_eq!(r["reasons"], json!(["no_baseline"]));
    save(
        d,
        "item",
        v,
        json!({ "id": it, "name": "Oil", "interval_km": 10_000, "base_km": 1_000 }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-01-01", "km": 2_000 }),
    );
    let r = rem(d, v, "2024-01-02", it);
    assert_eq!(r["km_left"], 9_000);
    assert!(r["projected_date"].is_null());
    assert_eq!(r["reasons"], json!(["no_rate"]));
    assert_eq!(r["status"], "ok");
    let e = save_err(d, "item", v, json!({ "name": "Nothing" }));
    assert_eq!(e.code, "interval_required");
    let all = call(d, "reminders", json!({ "today": "2024-01-02" }));
    assert_eq!(all.as_array().unwrap().len(), 1);
}
