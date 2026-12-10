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

fn err(h: &Host, cmd: &str, a: Value) -> String {
    h.run(cmd, &a)
        .map(|v| panic!("{cmd} should fail: {v}"))
        .unwrap_err()
        .code
        .to_string()
}

fn sim(h: &Host, scenario: &str, extra: Value) -> Value {
    let mut a = json!({ "kind": "simulator", "scenario": scenario });
    for (k, v) in extra.as_object().unwrap() {
        a[k] = v.clone();
    }
    call(h, "connect", a)
}

fn wait(mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !f() {
        assert!(Instant::now() < end, "timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn codes(s: &Value, kind: &str) -> Vec<String> {
    s["dtcs"]["dtcs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["kind"] == kind)
        .map(|d| {
            format!(
                "{}@{}",
                d["code"].as_str().unwrap(),
                d["ecu"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn can11_vehicle_dtcs_and_freeze_frame() {
    let (_d, h) = host();
    let s = sim(&h, "can11", json!({}));
    assert_eq!(s["connected"], true);
    assert_eq!(s["source"]["simulated"], true);
    assert_eq!(s["adapter"]["id"], "ELM327 v1.5");
    assert_eq!(s["adapter"]["protocol"], 6);
    assert_eq!(s["adapter"]["auto"], true);
    assert_eq!(s["adapter"]["ecus"], json!(["7E8", "7E9"]));
    assert_eq!(s["adapter"]["voltage"], 14.1);
    let v = &s["vehicle"];
    assert_eq!(v["vin_info"]["check_digit"], "valid");
    assert_eq!(v["vin_info"]["region"], "north_america");
    assert_eq!(v["vin_info"]["model_years"], json!([2026]));
    assert_eq!(v["mil"], true);
    assert_eq!(v["obd_standard_name"], "OBD-II (CARB)");
    assert_eq!(v["fuel_type_key"], "gasoline");
    assert_eq!(v["odometer_km"].as_f64().map(|x| x >= 123456.0), Some(true));
    let ecm = v["ecus"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "7E8")
        .unwrap();
    assert_eq!(ecm["name"], "ECM-EngineControl");
    assert_eq!(
        ecm["calibration_ids"],
        json!(["SIMCAL-ECM-0001", "SIMCAL-ECM-0002"])
    );
    assert_eq!(ecm["cvns"], json!(["1A2B3C4D", "00C0FFEE"]));
    let r = v["readiness"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["ecu"] == "7E8")
        .unwrap();
    assert_eq!(r["dtc_count"], 2);
    assert!(r["monitors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["key"] == "evap" && m["available"] == true && m["complete"] == false));
    assert_eq!(
        codes(&s, "stored"),
        vec!["P0133@7E8", "P0420@7E8", "P0715@7E9"]
    );
    assert_eq!(codes(&s, "pending"), vec!["P0301@7E8"]);
    assert_eq!(codes(&s, "permanent"), vec!["P0420@7E8"]);
    let d = s["dtcs"]["dtcs"].as_array().unwrap()[0].clone();
    assert_eq!(d["description"], Value::Null);
    assert_eq!(d["group"], "fuel_air");
    let f = &s["dtcs"]["freeze"][0];
    assert_eq!(f["dtc"], "P0133");
    assert_eq!(f["ecu"], "7E8");
    let rpm = f["values"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["key"] == "rpm")
        .unwrap();
    assert_eq!(rpm["value"], 2140.0);
    assert_eq!(rpm["raw"], "21 70");
    let p = call(&h, "profiles", json!({}));
    assert_eq!(p.as_array().unwrap().len(), 1);
    assert_eq!(p[0]["vin"], v["vin"]);
    let trace = call(&h, "trace", json!({}));
    let sent: Vec<&str> = trace
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["dir"] == "tx")
        .map(|t| t["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        &sent[..7],
        &["ATZ", "ATE0", "ATL0", "ATS1", "ATH1", "ATAT1", "ATSP0"]
    );
    assert!(!sent.contains(&"04"));
}

#[test]
fn iso9141_legacy_formats() {
    let (_d, h) = host();
    let s = sim(&h, "iso9141", json!({ "protocol": 3 }));
    assert_eq!(s["adapter"]["protocol"], 3);
    assert_eq!(s["adapter"]["auto"], false);
    assert_eq!(s["adapter"]["ecus"], json!(["10"]));
    assert_eq!(
        s["vehicle"]["vin"],
        openobd_core::sim::with_check("1X9KL00003R000123")
    );
    assert_eq!(s["vehicle"]["vin_info"]["model_years"], json!([2003]));
    assert_eq!(
        s["vehicle"]["ecus"][0]["calibration_ids"],
        json!(["SIMCAL-K-1997"])
    );
    assert_eq!(
        codes(&s, "stored"),
        vec!["P0171@10", "P0300@10", "P0442@10", "P0128@10"]
    );
    assert_eq!(s["dtcs"]["freeze"][0]["dtc"], "P0171");
    call(
        &h,
        "live_start",
        json!({ "pids": ["0B", "0C", "0D", "0F"], "interval_ms": 100 }),
    );
    wait(|| call(&h, "live_read", json!({ "since": 0 }))["fuel"]["reason"] == "needs_displacement");
    let vin = s["vehicle"]["vin"].as_str().unwrap();
    call(
        &h,
        "profile_save",
        json!({ "profile": { "vin": vin, "name": "Test car", "notes": "synthetic", "fuel": "petrol", "displacement_l": 1.6 } }),
    );
    wait(|| call(&h, "live_read", json!({ "since": 0 }))["fuel"]["method"] == "speed_density");
    call(&h, "live_stop", json!({}));
}

#[test]
fn can29_diesel_uses_reported_fuel_rate() {
    let (_d, h) = host();
    let s = sim(&h, "can29", json!({}));
    assert_eq!(s["adapter"]["protocol"], 7);
    assert_eq!(s["adapter"]["ecus"], json!(["18DAF110", "18DAF118"]));
    assert_eq!(s["vehicle"]["vin_info"]["region"], "europe");
    assert_eq!(s["vehicle"]["fuel_type_key"], "diesel");
    assert_eq!(
        codes(&s, "pending"),
        vec!["P0401@18DAF110", "U0100@18DAF110"]
    );
    call(
        &h,
        "live_start",
        json!({ "pids": ["0D", "10", "5E"], "interval_ms": 100 }),
    );
    wait(|| call(&h, "live_read", json!({ "since": 0 }))["fuel"]["method"] == "ecu_fuel_rate");
    call(&h, "live_stop", json!({}));
    call(
        &h,
        "live_start",
        json!({ "pids": ["0D", "10"], "interval_ms": 100 }),
    );
    wait(|| {
        call(&h, "live_read", json!({ "since": 0 }))["fuel"]["reason"] == "diesel_needs_fuel_rate"
    });
    call(&h, "disconnect", json!({}));
}

#[test]
fn connection_errors() {
    let (d, h) = host();
    let missing = d.path().join("no-such-port").display().to_string();
    assert_eq!(
        err(
            &h,
            "connect",
            json!({ "kind": "simulator", "scenario": "no_vehicle" })
        ),
        "no_vehicle"
    );
    assert_eq!(
        err(
            &h,
            "connect",
            json!({ "kind": "simulator", "scenario": "can11", "protocol": 3 })
        ),
        "bus_error"
    );
    assert_eq!(
        err(
            &h,
            "connect",
            json!({ "kind": "simulator", "scenario": "iso9141", "protocol": 6 })
        ),
        "bus_error"
    );
    assert_eq!(
        err(
            &h,
            "connect",
            json!({ "kind": "simulator", "scenario": "can11", "bus_error_once": true })
        ),
        "bus_error"
    );
    assert_eq!(
        err(
            &h,
            "connect",
            json!({ "kind": "simulator", "scenario": "x" })
        ),
        "invalid"
    );
    assert_eq!(
        err(&h, "connect", json!({ "kind": "tcp", "address": "nohost" })),
        "invalid"
    );
    assert_eq!(
        err(&h, "connect", json!({ "kind": "serial", "port": missing })),
        "open_failed"
    );
    assert_eq!(err(&h, "dtcs", json!({})), "not_connected");
    assert_eq!(call(&h, "status", json!({}))["connected"], false);
    let s = sim(&h, "can11", json!({ "stn": true }));
    assert_eq!(s["adapter"]["stn"], "STN1110 v4.3.2");
}

#[test]
fn timeouts_are_reported_per_pid_and_polling_continues() {
    let (_d, h) = host();
    sim(
        &h,
        "can11",
        json!({ "timeout_pids": [12], "timeout_ms": 250 }),
    );
    call(
        &h,
        "live_start",
        json!({ "pids": ["0C", "0D"], "interval_ms": 100 }),
    );
    wait(|| {
        let r = call(&h, "live_read", json!({ "since": 0 }));
        r["errors"]["0C"]["code"] == "timeout"
            && r["latest"]["0D"].is_object()
            && r["seq"].as_u64().unwrap() >= 3
    });
    let s = call(&h, "status", json!({}));
    assert!(s["timeouts"].as_u64().unwrap() >= 1);
    call(&h, "live_stop", json!({}));
}

#[test]
fn clear_dtcs_requires_setting_engine_off_and_single_use_confirmation() {
    let (d, h) = host();
    sim(&h, "can11", json!({}));
    assert_eq!(err(&h, "clear_prepare", json!({})), "clear_disabled");
    let mut st = call(&h, "settings", json!({}));
    assert_eq!(st["allow_clear_dtc"], false);
    st["allow_clear_dtc"] = json!(true);
    call(&h, "save_settings", json!({ "settings": st }));
    assert_eq!(err(&h, "clear_prepare", json!({})), "engine_running");
    sim(&h, "can11", json!({ "engine_running": false }));
    let p = call(&h, "clear_prepare", json!({}));
    assert_eq!(p["engine"], "off");
    assert_eq!(p["stored"], 3);
    let token = p["token"].as_str().unwrap().to_string();
    assert_eq!(
        err(&h, "clear_dtcs", json!({ "token": token })),
        "not_acknowledged"
    );
    assert_eq!(
        err(
            &h,
            "clear_dtcs",
            json!({ "token": "wrong", "acknowledged": true })
        ),
        "token_invalid"
    );
    assert_eq!(
        err(
            &h,
            "clear_dtcs",
            json!({ "token": token, "acknowledged": true })
        ),
        "token_invalid"
    );
    let token = call(&h, "clear_prepare", json!({}))["token"]
        .as_str()
        .unwrap()
        .to_string();
    sim(&h, "can11", json!({ "engine_running": true }));
    assert_eq!(
        err(
            &h,
            "clear_dtcs",
            json!({ "token": token, "acknowledged": true })
        ),
        "engine_running"
    );
    sim(&h, "can11", json!({ "engine_running": false }));
    let token = call(&h, "clear_prepare", json!({}))["token"]
        .as_str()
        .unwrap()
        .to_string();
    let r = call(
        &h,
        "clear_dtcs",
        json!({ "token": token, "acknowledged": true }),
    );
    assert_eq!(r["result"]["acknowledged_by"], json!(["7E8", "7E9"]));
    let s = call(&h, "status", json!({}));
    assert!(codes(&s, "stored").is_empty());
    assert_eq!(codes(&s, "permanent"), vec!["P0420@7E8"]);
    assert_eq!(s["vehicle"]["mil"], false);
    assert_eq!(s["dtcs"]["freeze"], json!([]));
    let r = s["vehicle"]["readiness"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["ecu"] == "7E8")
        .unwrap()
        .clone();
    assert!(r["monitors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["key"] == "catalyst" && m["complete"] == false));
    assert_eq!(
        err(
            &h,
            "clear_dtcs",
            json!({ "token": token, "acknowledged": true })
        ),
        "token_invalid"
    );
    let ev = call(&h, "events", json!({}));
    assert_eq!(ev.as_array().unwrap().len(), 1);
    assert_eq!(ev[0]["kind"], "clear_dtcs");
    drop(d);
}

#[test]
fn live_logging_and_csv_export() {
    let (d, h) = host();
    sim(&h, "can11", json!({}));
    let mut st = call(&h, "settings", json!({}));
    st["log_interval_ms"] = json!(100);
    call(&h, "save_settings", json!({ "settings": st }));
    assert_eq!(err(&h, "log_start", json!({})), "live_not_running");
    assert_eq!(
        err(&h, "live_start", json!({ "pids": ["5E"] })),
        "unsupported_pid"
    );
    assert_eq!(
        err(
            &h,
            "live_start",
            json!({ "pids": ["0C"], "interval_ms": 50 })
        ),
        "invalid"
    );
    let many: Vec<String> = (0..17).map(|i| format!("{:02X}", 4 + i)).collect();
    assert_eq!(
        err(&h, "live_start", json!({ "pids": many })),
        "too_many_pids"
    );
    call(
        &h,
        "live_start",
        json!({ "pids": ["0C", "0D", "10", "05"], "interval_ms": 100 }),
    );
    let l = call(&h, "log_start", json!({ "name": "Test drive" }));
    let id = l["id"].as_i64().unwrap();
    assert_eq!(err(&h, "log_start", json!({})), "log_active");
    wait(|| {
        call(&h, "live_read", json!({ "since": 0 }))["log"]["rows"]
            .as_u64()
            .unwrap_or(0)
            >= 5
    });
    let r = call(&h, "live_read", json!({ "since": 0 }));
    assert_eq!(r["fuel"]["method"], "maf");
    let rpm = r["latest"]["0C"]["value"].as_f64().unwrap();
    assert!((700.0..5000.0).contains(&rpm), "{rpm}");
    call(&h, "log_stop", json!({}));
    let logs = call(&h, "logs", json!({}));
    assert_eq!(logs[0]["name"], "Test drive");
    assert!(logs[0]["ended"].is_number());
    let rows = logs[0]["rows"].as_u64().unwrap();
    assert!(rows >= 5);
    let out = d.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let e = call(
        &h,
        "log_export",
        json!({ "id": id, "dir": out.display().to_string() }),
    );
    let csv = std::fs::read_to_string(e["path"].as_str().unwrap()).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next().unwrap(), "time_utc,elapsed_s,Engine speed [rpm],Vehicle speed [km/h],Mass air flow rate [g/s],Engine coolant temperature [°C],Fuel consumption estimate [L/h],Fuel consumption estimate [L/100 km]");
    assert_eq!(lines.count() as u64, rows);
    let s = call(&h, "log_samples", json!({ "id": id, "max": 10 }));
    assert!(s["samples"].as_array().unwrap().len() <= 10);
    assert_eq!(
        err(&h, "log_export", json!({ "id": id, "dir": "relative" })),
        "not_absolute"
    );
    call(&h, "log_delete", json!({ "id": id }));
    assert_eq!(call(&h, "logs", json!({})).as_array().unwrap().len(), 0);
    call(&h, "live_stop", json!({}));
}

#[test]
fn reports_export_without_overwriting() {
    let (d, h) = host();
    sim(&h, "can11", json!({}));
    let r = call(
        &h,
        "report_create",
        json!({ "notes": "Check <oxygen> sensor" }),
    );
    let id = r["id"].as_i64().unwrap();
    assert_eq!(r["format"], "openobd.report");
    assert!(r["snapshot"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["key"] == "rpm"));
    let out = d.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let e = call(
        &h,
        "report_export",
        json!({ "id": id, "dir": out.display().to_string(), "lang": "en" }),
    );
    let paths: Vec<String> = e["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect();
    assert_eq!(paths.len(), 3);
    let html = std::fs::read_to_string(&paths[0]).unwrap();
    assert!(
        html.contains("SIMULATOR")
            && html.contains("P0133")
            && html.contains("Description not available")
    );
    assert!(html.contains("Check &lt;oxygen&gt; sensor"));
    let md = std::fs::read_to_string(&paths[1]).unwrap();
    assert!(md.starts_with("# OpenOBD diagnostic report"));
    let j: Value = serde_json::from_str(&std::fs::read_to_string(&paths[2]).unwrap()).unwrap();
    assert_eq!(j["id"], id);
    let e2 = call(
        &h,
        "report_export",
        json!({ "id": id, "dir": out.display().to_string(), "lang": "de", "formats": ["html"] }),
    );
    let p2 = e2["paths"][0].as_str().unwrap();
    assert!(p2.ends_with("-2.html"), "{p2}");
    assert!(std::fs::read_to_string(p2).unwrap().contains("Fehlercodes"));
    let g = call(
        &h,
        "garage_export",
        json!({ "id": id, "dir": out.display().to_string() }),
    );
    let gj: Value =
        serde_json::from_str(&std::fs::read_to_string(g["path"].as_str().unwrap()).unwrap())
            .unwrap();
    assert_eq!(gj["format"], "openobd.garage-export");
    assert_eq!(gj["simulated"], true);
    assert_eq!(gj["odometer_source"], "obd_mode01_pid_a6");
    assert_eq!(gj["diagnostics"]["dtcs"].as_array().unwrap().len(), 5);
    assert_eq!(call(&h, "reports", json!({}))[0]["dtcs"], 5);
    call(&h, "report_delete", json!({ "id": id }));
    assert_eq!(err(&h, "report_get", json!({ "id": id })), "not_found");
}

#[test]
fn settings_and_profiles_validation() {
    let (_d, h) = host();
    let mut st = call(&h, "settings", json!({}));
    st["poll_interval_ms"] = json!(10);
    assert_eq!(
        err(&h, "save_settings", json!({ "settings": st })),
        "invalid"
    );
    assert_eq!(
        err(&h, "profile_save", json!({ "profile": { "vin": "ABC" } })),
        "invalid"
    );
    let vin = openobd_core::sim::with_check("1X9TSTV00T5000001");
    assert_eq!(
        err(
            &h,
            "profile_save",
            json!({ "profile": { "vin": vin, "displacement_l": 50.0 } })
        ),
        "invalid"
    );
    assert_eq!(
        err(
            &h,
            "profile_save",
            json!({ "profile": { "vin": vin, "name": "a\u{7}b" } })
        ),
        "control_chars"
    );
    let p = call(
        &h,
        "profile_save",
        json!({ "profile": { "vin": vin.to_lowercase(), "name": "Blue car", "notes": "Note", "fuel": "petrol", "displacement_l": 2.0 } }),
    );
    assert_eq!(p["vin"], vin);
    assert_eq!(call(&h, "profiles", json!({}))[0]["name"], "Blue car");
    call(&h, "profile_delete", json!({ "vin": vin }));
    assert_eq!(
        err(&h, "profile_delete", json!({ "vin": vin })),
        "not_found"
    );
    assert_eq!(
        call(&h, "decode_dtc", json!({ "code": "U0100" }))["system"],
        "network"
    );
    assert_eq!(err(&h, "nope", json!({})), "unknown_cmd");
}
