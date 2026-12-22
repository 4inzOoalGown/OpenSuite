use openobd_core::service::Host;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn host() -> (tempfile::TempDir, Host) {
    let d = tempfile::tempdir().unwrap();
    let h = Host::new(d.path().join("data"));
    (d, h)
}

fn call(h: &Host, cmd: &str, a: Value) -> Value {
    h.run(cmd, &a)
        .unwrap_or_else(|e| panic!("{cmd}: {}", e.to_json()))
}

fn code(h: &Host, cmd: &str, a: Value) -> String {
    h.run(cmd, &a).unwrap_err().code.to_string()
}

fn connect(h: &Host, scenario: &str, running: bool, changed: bool) {
    call(
        h,
        "connect",
        json!({ "kind": "simulator", "scenario": scenario, "engine_running": running, "coding_changed": changed }),
    );
}

fn finish(h: &Host) -> Value {
    let end = Instant::now() + Duration::from_secs(50);
    loop {
        let p = call(h, "coding_status", json!({}));
        if p["running"] == false {
            return p;
        }
        assert!(Instant::now() < end, "timed out: {p}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn read(h: &Host) -> Value {
    call(h, "coding_start", json!({}));
    let p = finish(h);
    assert_eq!(p["error"], Value::Null);
    assert_eq!(p["complete"], true);
    call(h, "coding_get", json!({ "id": p["result"] }))
}

#[test]
fn bmw_read_compare_export() {
    let (d, h) = host();
    connect(&h, "bmw_e70", false, false);
    let a = read(&h);
    let units = a["units"].as_array().unwrap();
    let addrs: Vec<&str> = units.iter().map(|u| u["addr"].as_str().unwrap()).collect();
    assert_eq!(addrs, ["12", "40", "60", "72"]);
    assert_eq!(units[0]["refused"], "11");
    assert_eq!(units[3]["name"], "FRM");
    let c = units[3]["coding"].as_array().unwrap();
    assert_eq!(c.len(), 5);
    assert_eq!(c[4]["id"], "223505");
    assert_eq!(c[0]["id"], "223000");
    assert_eq!(c[0]["data"], "72737071767774757A7B7879");
    assert!(units[3]["ident"].as_array().unwrap().len() >= 3);

    let s = call(&h, "status", json!({}));
    assert_eq!(s["connected"], true);
    assert_eq!(call(&h, "vehicle", json!({}))["vin"], a["vin"]);
    call(&h, "dtcs", json!({}));

    connect(&h, "bmw_e70", false, true);
    let b = read(&h);
    let x = call(&h, "coding_diff", json!({ "a": a["id"], "b": b["id"] }));
    assert_eq!(x["same_vin"], true);
    let rows = x["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (&rows[0]["addr"], &rows[0]["id"]),
        (&json!("72"), &json!("223001"))
    );

    let e = call(
        &h,
        "coding_export",
        json!({ "id": a["id"], "dir": d.path() }),
    );
    let f: Value =
        serde_json::from_slice(&std::fs::read(e["path"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(f["format"], "openobd.coding");
    assert_eq!(f["units"], a["units"]);
    call(&h, "coding_delete", json!({ "id": a["id"] }));
    assert_eq!(call(&h, "codings", json!({})).as_array().unwrap().len(), 1);
    assert_eq!(
        code(&h, "coding_get", json!({ "id": a["id"] })),
        "not_found"
    );
}

#[test]
fn bmw_faults_of_all_units() {
    let (d, h) = host();
    connect(&h, "bmw_e70", true, false);
    assert_eq!(call(&h, "faults", json!({})), Value::Null);
    assert_eq!(
        code(&h, "faults_export", json!({ "dir": d.path() })),
        "faults_none"
    );
    call(&h, "faults_start", json!({}));
    let mut seen = std::collections::BTreeSet::new();
    let p = loop {
        for t in call(&h, "trace", json!({})).as_array().unwrap() {
            if t["dir"] == "tx" {
                seen.insert(t["text"].as_str().unwrap().to_string());
            }
        }
        let p = call(&h, "coding_status", json!({}));
        if p["running"] == false {
            break p;
        }
        assert_eq!(p["kind"], "faults");
    };
    assert_eq!(
        (&p["error"], &p["complete"]),
        (&Value::Null, &Value::Bool(true))
    );
    assert!(seen.contains("1802FFFF"));
    for c in &seen {
        assert!(!c.starts_with("14") && !c.starts_with("04"), "{c}");
    }
    let f = call(&h, "faults", json!({}));
    let u = f["units"].as_array().unwrap();
    let got: Vec<_> = u
        .iter()
        .map(|x| {
            (
                x["addr"].as_str().unwrap(),
                x["result"].as_str().unwrap(),
                x["faults"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("12", "ok", 1),
            ("40", "refused", 0),
            ("60", "ok", 0),
            ("72", "ok", 3)
        ]
    );
    let x = &u[3]["faults"][0];
    assert_eq!(
        (&x["code"], &x["state"], &x["symptom"], &x["lamp"]),
        (
            &json!("9CAC"),
            &json!("active"),
            &json!("no_signal"),
            &json!(true)
        )
    );
    let e = call(&h, "faults_export", json!({ "dir": d.path() }));
    let j: Value =
        serde_json::from_slice(&std::fs::read(e["path"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(j["format"], "openobd.faults");
    call(&h, "dtcs", json!({}));
    assert_eq!(call(&h, "codings", json!({})), json!([]));
    connect(&h, "can11", false, false);
    assert_eq!(call(&h, "faults", json!({})), Value::Null);
    assert_eq!(code(&h, "faults_start", json!({})), "coding_unknown");
    connect(&h, "peugeot_206", false, false);
    assert_eq!(code(&h, "faults_start", json!({})), "faults_bmw_only");
}

#[test]
fn peugeot_reads_engine_unit_only() {
    let (_d, h) = host();
    connect(&h, "peugeot_206", false, false);
    let a = read(&h);
    assert_eq!(a["profile"], "kwp");
    let u = a["units"].as_array().unwrap();
    assert_eq!(u.len(), 1);
    assert_eq!(u[0]["addr"], "10");
    assert_eq!(u[0]["ident"][0]["data"], "53494D32303647544930303031");
    assert_eq!(u[0]["coding"][0]["id"], "2180");
    call(&h, "dtcs", json!({}));
}

#[test]
fn refusals() {
    let (_d, h) = host();
    assert_eq!(code(&h, "coding_start", json!({})), "not_connected");
    connect(&h, "bmw_e70", true, false);
    assert_eq!(code(&h, "coding_start", json!({})), "engine_running");
    connect(&h, "can11", false, false);
    assert_eq!(code(&h, "coding_start", json!({})), "coding_unknown");
    connect(&h, "iso9141", false, false);
    assert_eq!(
        code(&h, "coding_start", json!({ "profile": "kwp" })),
        "coding_protocol"
    );
    connect(&h, "can11", false, false);
    call(&h, "coding_start", json!({ "profile": "bmw_e" }));
    assert_eq!(finish(&h)["error"]["code"], "coding_none");
}

#[test]
fn stop_keeps_partial_and_blocks_other_reads() {
    let (_d, h) = host();
    connect(&h, "bmw_e70", false, false);
    call(&h, "coding_start", json!({ "deep": true }));
    assert_eq!(code(&h, "dtcs", json!({})), "coding_running");
    assert_eq!(call(&h, "status", json!({}))["connected"], true);
    let end = Instant::now() + Duration::from_secs(30);
    while call(&h, "coding_status", json!({}))["values"].as_u64() < Some(2) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    let p = call(&h, "coding_stop", json!({}));
    assert_eq!(p["running"], false);
    let c = call(&h, "coding_get", json!({ "id": p["result"] }));
    assert_eq!(c["complete"], false);
    call(&h, "dtcs", json!({}));
}

#[test]
fn only_reading_commands_are_sent() {
    let (_d, h) = host();
    connect(&h, "bmw_e70", false, false);
    call(&h, "coding_start", json!({}));
    let mut seen = std::collections::BTreeSet::new();
    loop {
        for t in call(&h, "trace", json!({})).as_array().unwrap() {
            if t["dir"] == "tx" {
                seen.insert(t["text"].as_str().unwrap().to_string());
            }
        }
        if call(&h, "coding_status", json!({}))["running"] == false {
            break;
        }
    }
    assert!(seen.len() > 200);
    for c in &seen {
        assert!(
            openobd_core::elm::allowed(c, false) || openobd_core::elm::allowed_read(c),
            "{c}"
        );
        assert!(
            c.starts_with("AT")
                || c == "STI"
                || !matches!(
                    &c[..2],
                    "2E" | "3B" | "27" | "31" | "10" | "11" | "14" | "04"
                ),
            "{c}"
        );
    }
}
