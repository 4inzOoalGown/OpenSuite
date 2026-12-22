mod common;

use common::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const VIN: &str = "WBAFF41000L123456";

fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let data = t.path().join("org.openecosystem.opengarage");
    let out = t.path().join("org.openecosystem.openobd/garage-outbox");
    std::fs::create_dir_all(&out).unwrap();
    (t, data, out)
}

fn msg(id: &str, at: &str, vin: Option<&str>, km: Option<f64>, codes: &[&str]) -> Value {
    let l: Vec<Value> = codes
        .iter()
        .map(|c| json!({ "code": c, "kind": "stored", "ecu": "7E8" }))
        .collect();
    json!({
        "format": "openobd.garage-export", "version": 2, "id": id, "kind": "obd", "read_at": at,
        "simulated": false, "vehicle": { "vin": vin, "name": "X5" }, "odometer_km": km,
        "diagnostics": { "dtcs": l }
    })
}

fn put(out: &Path, name: &str, m: &Value) {
    std::fs::write(out.join(name), m.to_string()).unwrap();
}

fn left(out: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(out)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    v.sort();
    v
}

fn sync(d: &Path) -> Value {
    call(d, "obd_sync", json!({}))
}

#[test]
fn reading_goes_to_the_car_with_the_same_vin() {
    let (_t, d, out) = setup();
    let x5 = vehicle(&d, json!({ "name": "X5", "vin": VIN }));
    let other = vehicle(&d, json!({ "name": "206" }));
    put(
        &out,
        "a.json",
        &msg(
            "1",
            "2026-05-01T10:00:00Z",
            Some(VIN),
            Some(181_234.6),
            &["P0420", "P0420"],
        ),
    );
    let r = sync(&d);
    assert_eq!(
        (r["added"].as_i64(), r["open"].as_array().unwrap().len()),
        (Some(1), 0)
    );
    assert!(left(&out).is_empty());
    let l = call(&d, "diagnostics", json!({ "vehicle_id": x5 }));
    assert_eq!(l.as_array().unwrap().len(), 1);
    assert_eq!(l[0]["km_state"], "added");
    assert_eq!(
        call(&d, "diagnostics", json!({ "vehicle_id": other })),
        json!([])
    );
    let odo = call(&d, "readings", json!({ "vehicle_id": x5 }));
    assert_eq!(odo["readings"][0]["km"], 181_234, "{odo}");
    let t = call(
        &d,
        "timeline",
        json!({ "vehicle_id": x5, "today": "2026-05-02" }),
    );
    let row = t
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["type"] == "diagnostic")
        .unwrap();
    assert_eq!(
        (row["title"].as_str(), &row["items"], row["count"].as_i64()),
        (Some("obd"), &json!(["P0420"]), Some(1))
    );
    assert_eq!(sync(&d)["added"], 0);
}

#[test]
fn unchanged_reading_of_one_day_stays_one_entry() {
    let (_t, d, out) = setup();
    let x5 = vehicle(&d, json!({ "vin": VIN }));
    for (i, (h, km)) in [("08", 1000.0), ("09", 1010.0)].iter().enumerate() {
        put(
            &out,
            &format!("{i}.json"),
            &msg(
                &i.to_string(),
                &format!("2026-05-01T{h}:00:00Z"),
                Some(VIN),
                Some(*km),
                &["P0420"],
            ),
        );
    }
    put(
        &out,
        "2.json",
        &msg("2", "2026-05-01T10:00:00Z", Some(VIN), None, &[]),
    );
    sync(&d);
    let l = call(&d, "diagnostics", json!({ "vehicle_id": x5 }));
    assert_eq!(l.as_array().unwrap().len(), 2, "{l}");
    assert_eq!(l[1]["read_at"], "2026-05-01T09:00:00Z");
    assert_eq!(l[1]["km"], 1010);
    assert_eq!(l[0]["km_state"], "none");
}

#[test]
fn lower_odometer_keeps_the_reading() {
    let (_t, d, out) = setup();
    let x5 = vehicle(&d, json!({ "vin": VIN }));
    save(
        &d,
        "odometer",
        x5,
        json!({ "date": "2026-04-01", "km": 200_000 }),
    );
    put(
        &out,
        "a.json",
        &msg("1", "2026-05-01T10:00:00Z", Some(VIN), Some(500.0), &[]),
    );
    sync(&d);
    let l = call(&d, "diagnostics", json!({ "vehicle_id": x5 }));
    assert_eq!(l[0]["km_state"], "refused");
    let odo = call(&d, "readings", json!({ "vehicle_id": x5 }));
    assert_eq!(odo["readings"].as_array().unwrap().len(), 1);
}

#[test]
fn unknown_cars_wait_for_an_answer() {
    let (_t, d, out) = setup();
    let p206 = vehicle(&d, json!({ "name": "206" }));
    put(
        &out,
        "a.json",
        &msg("1", "2026-05-01T10:00:00Z", None, None, &["P1340"]),
    );
    put(
        &out,
        "b.json",
        &msg("2", "2026-05-01T11:00:00Z", Some(VIN), Some(9000.0), &[]),
    );
    put(
        &out,
        "c.json",
        &msg("3", "2026-05-02T11:00:00Z", Some(VIN), Some(9100.0), &[]),
    );
    let r = sync(&d);
    let open = r["open"].as_array().unwrap();
    assert_eq!(open.len(), 3);
    let no_vin = open.iter().find(|o| o["vin"].is_null()).unwrap()["id"].clone();
    call(
        &d,
        "assign_diagnostic",
        json!({ "id": no_vin, "vehicle_id": p206 }),
    );
    let e = fail(
        &d,
        "assign_diagnostic",
        json!({ "id": no_vin, "vehicle_id": p206 }),
    );
    assert_eq!(e.code, "obd_assigned");
    let taken = vehicle(&d, json!({ "vin": "WVWZZZ1JZ3W386752" }));
    let id = sync(&d)["open"][0]["id"].clone();
    let e = fail(
        &d,
        "assign_diagnostic",
        json!({ "id": id, "vehicle_id": taken }),
    );
    assert_eq!(e.code, "obd_other_vin");
    let blank = vehicle(&d, json!({ "name": "X5" }));
    call(
        &d,
        "assign_diagnostic",
        json!({ "id": id, "vehicle_id": blank }),
    );
    let l = call(&d, "diagnostics", json!({ "vehicle_id": blank }));
    assert_eq!(l.as_array().unwrap().len(), 2, "{l}");
    assert!(l
        .as_array()
        .unwrap()
        .iter()
        .all(|x| x["km_state"] == "added"));
    let v = call(&d, "vehicles", json!({ "today": "2026-05-03" }));
    assert!(v
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["vehicle"]["id"] == blank && x["vehicle"]["vin"] == VIN));
    assert_eq!(sync(&d)["open"], json!([]));
}

#[test]
fn a_new_vehicle_claims_its_readings() {
    let (_t, d, out) = setup();
    put(
        &out,
        "a.json",
        &msg("1", "2026-05-01T10:00:00Z", Some(VIN), None, &[]),
    );
    assert_eq!(sync(&d)["open"].as_array().unwrap().len(), 1);
    let v = vehicle(&d, json!({ "vin": VIN }));
    let r = sync(&d);
    assert_eq!((r["claimed"].as_i64(), &r["open"]), (Some(1), &json!([])));
    let l = call(&d, "diagnostics", json!({ "vehicle_id": v }));
    call(&d, "delete_diagnostic", json!({ "id": l[0]["id"] }));
    assert_eq!(
        call(&d, "diagnostics", json!({ "vehicle_id": v })),
        json!([])
    );
}

#[test]
fn bad_files_are_put_aside() {
    let (_t, d, out) = setup();
    std::fs::write(out.join("a.json"), "{").unwrap();
    std::fs::write(out.join("b.part"), "{").unwrap();
    let mut m = msg("1", "2026-05-01T10:00:00Z", Some(VIN), None, &[]);
    m["simulated"] = json!(true);
    put(&out, "c.json", &m);
    m["version"] = json!(9);
    put(&out, "d.json", &m);
    let r = sync(&d);
    assert_eq!(
        (r["added"].as_i64(), r["failed"].as_i64()),
        (Some(0), Some(3))
    );
    assert_eq!(left(&out), ["a.bad", "b.part", "c.bad", "d.json"]);
    let p = |n: &str| json!({ "path": out.join(n) });
    assert_eq!(fail(&d, "obd_import", p("c.bad")).code, "obd_simulated");
    assert_eq!(fail(&d, "obd_import", p("d.json")).code, "obd_newer");
    assert_eq!(fail(&d, "obd_import", p("a.bad")).code, "obd_invalid");
}

#[test]
fn reads_exported_files_and_local_days() {
    let (_t, d, out) = setup();
    let v1 = json!({
        "format": "openobd.garage-export", "version": 1, "exported_at": "2026-05-01T23:40:00Z", "simulated": false, "report_id": 4,
        "vehicle": { "vin": VIN, "name": null }, "odometer_km": null,
        "diagnostics": { "read_at": "2026-05-01T23:30:00Z", "mil": true, "dtcs": [{ "code": "P0420", "kind": "stored", "ecu": "7E8" }] }
    });
    put(&out, "e.txt", &v1);
    let a = json!({ "path": out.join("e.txt"), "offset_min": 120 });
    let r = call(&d, "obd_import", a.clone());
    assert_eq!(r["added"], true);
    assert_eq!(r["diagnostic"]["date"], "2026-05-02");
    assert_eq!(call(&d, "obd_import", a)["added"], false);
}

#[test]
fn bmw_and_coding_are_counted() {
    let (_t, d, out) = setup();
    let v = vehicle(&d, json!({ "vin": VIN }));
    let mut m = msg("1", "2026-05-01T10:00:00Z", Some(VIN), None, &[]);
    m["kind"] = json!("bmw");
    m["bmw"] = json!({ "complete": true, "units": [
        { "addr": "12", "name": "DDE", "result": "ok", "faults": [{ "code": "2A82" }, { "code": "4B10" }] },
        { "addr": "60", "name": null, "result": "silent", "faults": [] }
    ] });
    put(&out, "a.json", &m);
    m["id"] = json!("2");
    m["kind"] = json!("coding");
    m["coding"] = json!({ "reading": 3, "complete": false, "units": 4, "values": 77 });
    put(&out, "b.json", &m);
    assert_eq!(sync(&d)["added"], 2);
    let t = call(
        &d,
        "timeline",
        json!({ "vehicle_id": v, "today": "2026-05-02" }),
    );
    let n: Vec<_> = t
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["title"].as_str().unwrap(), r["count"].as_i64().unwrap()))
        .collect();
    assert!(
        n.contains(&("bmw", 2)) && n.contains(&("coding", 77)),
        "{n:?}"
    );
}

#[test]
fn a_connection_without_vin_is_asked_once() {
    let (_t, d, out) = setup();
    let v = vehicle(&d, json!({ "name": "206" }));
    let post = |id: &str, session: &str, codes: &[&str]| {
        let mut m = msg(id, "2026-05-01T10:00:00Z", None, None, codes);
        m["session"] = json!(session);
        put(&out, &format!("{id}.json"), &m);
        sync(&d)["open"].as_array().unwrap().clone()
    };
    post("1", "a", &["P1340"]);
    let open = post("2", "a", &["P1340"]);
    assert_eq!(open.len(), 1);
    call(
        &d,
        "assign_diagnostic",
        json!({ "id": open[0]["id"], "vehicle_id": v }),
    );
    assert!(post("3", "a", &[]).is_empty());
    assert_eq!(post("4", "b", &[]).len(), 1);
    let l = call(&d, "diagnostics", json!({ "vehicle_id": v }));
    assert_eq!(l.as_array().unwrap().len(), 2);
}
