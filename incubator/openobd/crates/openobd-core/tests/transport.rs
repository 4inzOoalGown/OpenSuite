use openobd_core::service::Host;
use openobd_core::sim::{Scenario, SimConfig};
use openobd_core::simserver;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn call(h: &Host, cmd: &str, a: Value) -> Value {
    h.run(cmd, &a)
        .unwrap_or_else(|e| panic!("{cmd}: {}", e.to_json()))
}

fn exercise(h: &Host, expect_protocol: u64) {
    let s = call(h, "status", json!({}));
    assert_eq!(s["adapter"]["protocol"], expect_protocol);
    assert!(s["vehicle"]["vin_info"]["valid"] == true);
    assert!(!s["dtcs"]["dtcs"].as_array().unwrap().is_empty());
    call(
        h,
        "live_start",
        json!({ "pids": ["0C", "0D"], "interval_ms": 100 }),
    );
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let r = call(h, "live_read", json!({ "since": 0 }));
        if r["seq"].as_u64().unwrap() >= 3 && r["latest"]["0C"].is_object() {
            break;
        }
        assert!(Instant::now() < end, "no live data: {r}");
        std::thread::sleep(Duration::from_millis(50));
    }
    call(h, "live_stop", json!({}));
    call(h, "disconnect", json!({}));
}

#[test]
fn tcp_loopback_simulator() {
    let srv = simserver::serve_tcp("127.0.0.1:0", SimConfig::new(Scenario::Can11)).unwrap();
    let port: u16 = srv.endpoint.rsplit(':').next().unwrap().parse().unwrap();
    assert!(port > 0);
    let d = tempfile::tempdir().unwrap();
    let h = Host::new(d.path().to_path_buf());
    let s = call(
        &h,
        "connect",
        json!({ "kind": "tcp", "address": srv.endpoint, "simulated_endpoint": true }),
    );
    assert_eq!(s["source"]["kind"], "tcp");
    assert_eq!(s["adapter"]["ecus"], json!(["7E8", "7E9"]));
    exercise(&h, 6);
    srv.stop();
}

#[test]
fn tcp_refuses_non_loopback_and_reports_closed_port() {
    assert!(simserver::serve_tcp("0.0.0.0:0", SimConfig::default()).is_err());
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    drop(l);
    let d = tempfile::tempdir().unwrap();
    let h = Host::new(d.path().to_path_buf());
    let e = h
        .run("connect", &json!({ "kind": "tcp", "address": addr }))
        .unwrap_err();
    assert_eq!(e.code, "open_failed");
}

#[cfg(target_os = "linux")]
#[test]
fn pseudo_terminal_serial_simulator() {
    for (sc, proto) in [
        (Scenario::Can11, 6),
        (Scenario::Iso9141, 3),
        (Scenario::Can29, 7),
    ] {
        let srv = simserver::serve_pty(SimConfig::new(sc)).unwrap();
        assert!(srv.endpoint.starts_with("/dev/pts/"), "{}", srv.endpoint);
        let d = tempfile::tempdir().unwrap();
        let h = Host::new(d.path().to_path_buf());
        let s = call(
            &h,
            "connect",
            json!({ "kind": "serial", "port": srv.endpoint, "baud": 38400 }),
        );
        assert_eq!(s["source"]["kind"], "serial");
        assert_eq!(s["source"]["simulated"], false);
        exercise(&h, proto);
        srv.stop();
    }
}

#[test]
fn readings_go_to_the_garage_outbox() {
    let mut cfg = SimConfig::new(Scenario::BmwE70);
    cfg.engine_running = false;
    let srv = simserver::serve_tcp("127.0.0.1:0", cfg).unwrap();
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("garage-outbox");
    let h = Host::new(d.path().to_path_buf());
    let messages = || -> Vec<Value> {
        let mut l: Vec<_> = std::fs::read_dir(&out)
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().path())
            .collect();
        l.sort();
        l.iter()
            .map(|p| serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap())
            .collect()
    };
    let read = |cmd: &str| {
        call(&h, cmd, json!({}));
        while call(&h, "coding_status", json!({}))["running"] == true {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    call(
        &h,
        "connect",
        json!({ "kind": "tcp", "address": srv.endpoint, "simulated_endpoint": true }),
    );
    call(&h, "dtcs", json!({}));
    read("faults_start");
    assert!(messages().is_empty());

    call(
        &h,
        "connect",
        json!({ "kind": "tcp", "address": srv.endpoint }),
    );
    call(&h, "dtcs", json!({}));
    read("faults_start");
    read("coding_start");
    let m = messages();
    let kinds: Vec<_> = m.iter().map(|x| x["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["obd", "obd", "bmw", "coding"]);
    for x in &m {
        assert_eq!(
            (x["format"].as_str(), x["simulated"].as_bool()),
            (Some("openobd.garage-export"), Some(false))
        );
        assert_eq!(x["vehicle"]["vin"], m[0]["vehicle"]["vin"]);
        assert_eq!(x["session"], m[0]["session"]);
    }
    assert!(m[0]["vehicle"]["vin"].is_string());
    assert_eq!(
        m[2]["bmw"]["units"][3]["faults"].as_array().unwrap().len(),
        3
    );
    assert_eq!(m[3]["coding"]["units"], 4);

    let mut s = call(&h, "settings", json!({}));
    assert_eq!(s["garage"], true);
    s["garage"] = json!(false);
    call(&h, "save_settings", json!({ "settings": s }));
    call(&h, "dtcs", json!({}));
    assert_eq!(messages().len(), 4);
    srv.stop();
}
