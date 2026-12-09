mod common;

use common::*;
use serde_json::json;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn consumption_full_to_full_with_partial_and_missed_fills() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let v = vehicle(d, json!({}));
    fuel(d, v, "2024-01-02", 9_800, 10_000, 2_000, false, false);
    fuel(d, v, "2024-01-05", 10_000, 40_000, 8_000, true, false);
    fuel(d, v, "2024-01-20", 10_300, 20_000, 4_100, false, false);
    fuel(d, v, "2024-02-01", 10_600, 25_000, 5_000, true, false);
    fuel(d, v, "2024-02-20", 11_100, 35_000, 7_000, true, true);
    fuel(d, v, "2024-03-10", 11_500, 30_000, 6_000, true, false);
    fuel(d, v, "2024-03-30", 12_000, 32_500, 6_500, true, false);
    let c = call(d, "consumption", json!({ "vehicle_id": v }));
    let fills = c["fills"].as_array().unwrap();
    let reasons: Vec<_> = fills
        .iter()
        .map(|f| f["reason"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(
        reasons,
        vec![
            "no_full_before",
            "reference",
            "partial",
            "",
            "missed",
            "",
            ""
        ]
    );
    let cons: Vec<_> = fills.iter().map(|f| f["consumption"].as_f64()).collect();
    assert!(close(cons[3].unwrap(), 7.5), "(20 + 25) l / 600 km = 7.5");
    assert_eq!(fills[3]["distance"], 600);
    assert_eq!(fills[3]["segment_quantity"], 45_000);
    assert!(cons[4].is_none());
    assert!(close(cons[5].unwrap(), 7.5), "30 l / 400 km = 7.5");
    assert!(close(cons[6].unwrap(), 6.5), "32.5 l / 500 km = 6.5");
    let u = &c["units"][0];
    assert_eq!(u["unit"], "l");
    assert_eq!(u["segments"], 3);
    assert_eq!(u["distance"], 1500);
    assert!(close(
        u["average"].as_f64().unwrap(),
        107.5 / 1500.0 * 100.0
    ));
    assert!(close(u["min"].as_f64().unwrap(), 6.5));
    assert!(close(u["max"].as_f64().unwrap(), 7.5));
    assert!(
        close(fills[1]["price_per_unit"].as_f64().unwrap(), 200.0),
        "80.00 CHF / 40 l = 2.00 CHF/l"
    );
    assert_eq!(c["mixed"], false);
}

#[test]
fn electric_consumption_in_kwh() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let v = vehicle(d, json!({ "fuel": "electric" }));
    fuel(d, v, "2024-05-01", 5_000, 50_000, 1_500, true, false);
    fuel(d, v, "2024-05-05", 5_250, 20_000, 600, false, false);
    fuel(d, v, "2024-05-10", 5_500, 30_000, 900, true, false);
    let c = call(d, "consumption", json!({ "vehicle_id": v }));
    assert_eq!(c["fills"][0]["unit"], "kwh");
    assert!(
        close(c["units"][0]["average"].as_f64().unwrap(), 10.0),
        "50 kWh / 500 km = 10 kWh/100 km"
    );
}

#[test]
fn consumption_uses_effective_distance_across_an_odometer_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let v = vehicle(d, json!({}));
    fuel(d, v, "2024-01-01", 99_800, 40_000, 8_000, true, false);
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-01-10", "km": 0, "replaced": true, "old_final_km": 100_000 }),
    );
    fuel(d, v, "2024-01-20", 400, 36_000, 7_200, true, false);
    let c = call(d, "consumption", json!({ "vehicle_id": v }));
    assert_eq!(c["fills"][1]["effective_km"], 100_400);
    assert_eq!(c["fills"][1]["distance"], 600);
    assert!(close(c["fills"][1]["consumption"].as_f64().unwrap(), 6.0));
}

#[test]
fn annual_costs_and_cost_per_km_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let v = vehicle(
        d,
        json!({ "purchase_date": "2023-01-01", "purchase_km": 20_000, "purchase_price": 1_800_000 }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-01-01", "km": 32_000 }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2025-01-01", "km": 44_000 }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2023-01-15", "category": "insurance", "amount": 120_000 }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2023-03-01", "category": "tax", "amount": 40_000 }),
    );
    save(
        d,
        "service",
        v,
        json!({ "date": "2023-06-01", "title": "Service", "amount": 60_000 }),
    );
    fuel(d, v, "2023-07-01", 26_000, 50_000, 100_000, true, false);
    save(
        d,
        "cost",
        v,
        json!({ "date": "2023-08-01", "category": "toll", "amount": 5_000, "currency": "EUR" }),
    );
    save(
        d,
        "part",
        v,
        json!({ "date": "2023-09-01", "name": "Wiper blades", "quantity": 2 }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2024-01-15", "category": "insurance", "amount": 115_000 }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2025-03-01", "category": "insurance", "amount": 10_000 }),
    );
    let r = call(d, "costs", json!({ "vehicle_id": v }));
    let rep = &r["report"];
    assert_eq!(rep["currencies"], json!(["CHF", "EUR"]));
    let y = |k: &str| {
        rep["years"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == k)
            .unwrap()
            .clone()
    };
    let y23 = y("2023");
    assert_eq!(y23["totals"]["CHF"], 320_000, "1200 + 400 + 600 + 1000 CHF");
    assert_eq!(
        y23["totals"]["EUR"], 5_000,
        "EUR kept separate, not converted"
    );
    assert_eq!(y23["by_category"]["insurance"]["CHF"], 120_000);
    assert_eq!(y23["by_category"]["fuel"]["CHF"], 100_000);
    assert_eq!(y23["by_category"]["maintenance"]["CHF"], 60_000);
    assert!(
        y23["by_category"].get("parts").is_none(),
        "part without amount adds no cost"
    );
    assert_eq!(y23["distance"], 12_000);
    assert_eq!(y23["distance_complete"], true);
    assert!(close(
        y23["per_km"]["CHF"].as_f64().unwrap(),
        320_000.0 / 12_000.0
    ));
    assert!(close(
        y23["per_km"]["EUR"].as_f64().unwrap(),
        5_000.0 / 12_000.0
    ));
    let y24 = y("2024");
    assert_eq!(y24["totals"]["CHF"], 115_000);
    assert_eq!(y24["distance"], 12_000);
    let y25 = y("2025");
    assert!(y25["distance"].is_null(), "no readings after 2025-01-01");
    assert!(y25["per_km"].as_object().unwrap().is_empty());
    let all = &rep["all"];
    assert_eq!(all["totals"]["CHF"], 445_000);
    assert_eq!(all["distance"], 24_000);
    assert!(close(
        all["per_km"]["CHF"].as_f64().unwrap(),
        445_000.0 / 24_000.0
    ));
    let m = |k: &str| {
        rep["months"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == k)
            .unwrap()
            .clone()
    };
    assert_eq!(m("2023-06")["totals"]["CHF"], 60_000);
    assert_eq!(
        m("2023-07")["distance"],
        1011,
        "6000 km * 31 / 184 days = 1010.87"
    );
    assert_eq!(r["purchase"]["amount"], 1_800_000);
}

#[test]
fn all_time_cost_per_km_starts_in_the_first_year_with_costs() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let v = vehicle(
        d,
        json!({ "purchase_date": "2020-01-01", "purchase_km": 0 }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-01-01", "km": 40_000 }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2025-01-01", "km": 50_000 }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2024-05-01", "category": "insurance", "amount": 100_000 }),
    );
    let all = call(d, "costs", json!({ "vehicle_id": v }))["report"]["all"].clone();
    assert_eq!(all["from"], "2024-01-01");
    assert_eq!(
        all["distance"], 10_000,
        "2020 to 2023 had no recorded costs"
    );
    assert!(close(all["per_km"]["CHF"].as_f64().unwrap(), 10.0));
}

#[test]
fn odometer_must_not_go_backwards_unless_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let v = vehicle(d, json!({}));
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-01-01", "km": 50_000 }),
    );
    let e = save_err(
        d,
        "fuel",
        v,
        json!({ "date": "2024-02-01", "km": 49_000, "quantity": 30_000 }),
    );
    assert_eq!(e.code, "odometer_backwards");
    assert_eq!(e.params["prev_km"], 50_000);
    let e = save_err(
        d,
        "service",
        v,
        json!({ "date": "2023-12-01", "km": 51_000, "title": "x" }),
    );
    assert_eq!(e.code, "odometer_backwards");
    assert_eq!(
        call(d, "list", json!({ "kind": "fuel", "vehicle_id": v }))
            .as_array()
            .unwrap()
            .len(),
        0,
        "rolled back"
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-01-01", "km": 49_990 }),
    );
    let rep = save(
        d,
        "odometer",
        v,
        json!({ "date": "2024-03-01", "km": 10, "replaced": true, "old_final_km": 52_000 }),
    );
    save(
        d,
        "fuel",
        v,
        json!({ "date": "2024-04-01", "km": 1_010, "quantity": 30_000 }),
    );
    let r = call(d, "readings", json!({ "vehicle_id": v }));
    let last = r["readings"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["effective"], 53_000);
    let e = fail(d, "delete", json!({ "kind": "odometer", "id": rep["id"] }));
    assert_eq!(e.code, "odometer_backwards");
    assert_eq!(
        call(d, "list", json!({ "kind": "odometer", "vehicle_id": v }))
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let e = save_err(
        d,
        "odometer",
        v,
        json!({ "date": "2024-03-05", "km": 0, "replaced": true, "old_final_km": 5 }),
    );
    assert_eq!(e.code, "odometer_old_final");
}

#[test]
fn amounts_are_kept_per_currency_and_vin_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let r = call(
        d,
        "save_vehicle",
        json!({ "vehicle": { "kind": "motorcycle", "name": "Bike", "fuel": "petrol", "currency": "EUR", "vin": "zfa31200000123456" } }),
    );
    assert_eq!(r["vehicle"]["vin"], "ZFA31200000123456");
    assert_eq!(r["vin"]["region"], "europe");
    let v = r["vehicle"]["id"].as_i64().unwrap();
    let f = save(
        d,
        "fuel",
        v,
        json!({ "date": "2024-01-01", "km": 100, "quantity": 10_000, "amount": 1_990 }),
    );
    assert_eq!(f["currency"], "EUR", "vehicle default currency");
    let e = fail(
        d,
        "save_vehicle",
        json!({ "vehicle": { "kind": "car", "name": "X", "fuel": "petrol", "currency": "CHF", "vin": "WVWZZZ1JZ3W38675O" } }),
    );
    assert_eq!(e.code, "vin_chars");
    let e = fail(
        d,
        "save_vehicle",
        json!({ "vehicle": { "kind": "car", "name": "X", "fuel": "petrol", "currency": "USD" } }),
    );
    assert_eq!(e.code, "invalid");
}
