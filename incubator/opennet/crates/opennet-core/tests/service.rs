mod common;
use common::*;
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn unconfirmed_scope_refuses_every_probe_and_sends_nothing() {
    let t = host_with(json!([{ "net": "127.0.0.1" }]), false);
    let (_l, port) = listener();
    let h = &t.h;
    let creds = json!({ "version": "2c", "community": "public" });
    assert_eq!(
        code(h.run("check", &json!({ "address": "127.0.0.1", "ports": [port] }))),
        "scope_unconfirmed"
    );
    assert_eq!(
        code(h.run(
            "latency",
            &json!({ "address": "127.0.0.1", "ports": [port] })
        )),
        "scope_unconfirmed"
    );
    assert_eq!(
        code(h.run("trace", &json!({ "address": "127.0.0.1" }))),
        "scope_unconfirmed"
    );
    assert_eq!(
        code(h.run(
            "dns_query",
            &json!({ "server": "127.0.0.1:47353", "name": "x.test" })
        )),
        "scope_unconfirmed"
    );
    assert_eq!(
        code(h.run(
            "snmp_get",
            &json!({ "target": "127.0.0.1", "port": 47361, "creds": creds })
        )),
        "scope_unconfirmed"
    );
    assert_eq!(
        code(h.run(
            "bw_run",
            &json!({ "peer": "127.0.0.1", "port": 47301, "code": "1" })
        )),
        "scope_unconfirmed"
    );
    assert_eq!(
        code(h.run(
            "device_check",
            &json!({ "ips": ["127.0.0.1"], "ports": [port] })
        )),
        "scope_unconfirmed"
    );
    assert_eq!(h.limiter().issued(), 0);
    let s = h.run("scope", &json!({})).unwrap();
    assert_eq!(s["confirmed"], false);
}

#[test]
fn out_of_scope_targets_are_refused_before_any_probe() {
    let t = host();
    let h = &t.h;
    let creds = json!({ "version": "2c", "community": "public" });
    for target in ["127.0.0.2", "192.168.1.1", "8.8.8.8", "::1"] {
        assert_eq!(
            code(h.run("check", &json!({ "address": target, "ports": [80] }))),
            "out_of_scope",
            "{target}"
        );
        assert_eq!(
            code(h.run("latency", &json!({ "address": target, "port": 80 }))),
            "out_of_scope"
        );
        assert_eq!(
            code(h.run("trace", &json!({ "address": target }))),
            "out_of_scope"
        );
        assert_eq!(
            code(h.run("dns_query", &json!({ "server": target, "name": "x.test" }))),
            "out_of_scope"
        );
        assert_eq!(
            code(h.run("snmp_walk", &json!({ "target": target, "creds": creds }))),
            "out_of_scope"
        );
        assert_eq!(
            code(h.run("bw_run", &json!({ "peer": target, "code": "1" }))),
            "out_of_scope"
        );
        assert_eq!(
            code(h.run("device_check", &json!({ "ips": [target], "ports": [80] }))),
            "out_of_scope"
        );
    }
    assert_eq!(
        code(h.run(
            "check",
            &json!({ "address": "255.255.255.255", "ports": [80] })
        )),
        "forbidden_target"
    );
    assert_eq!(
        code(h.run("check", &json!({ "address": "224.0.0.1", "ports": [80] }))),
        "forbidden_target"
    );
    assert_eq!(h.limiter().issued(), 0);
    let r = h
        .run("scope_test", &json!({ "target": "127.0.0.2" }))
        .unwrap();
    assert_eq!(r["addresses"][0]["allowed"], false);
    assert_eq!(r["addresses"][0]["reason"], "out_of_scope");
    assert_eq!(r["addresses"][0]["class"], "loopback");
}

#[test]
fn scope_editor_rules() {
    let t = host();
    let h = &t.h;
    assert_eq!(
        code(h.run(
            "scope_save",
            &json!({ "entries": [{ "net": "0.0.0.0/0", "public": true }], "confirm": true })
        )),
        "forbidden_range"
    );
    assert_eq!(
        code(h.run(
            "scope_save",
            &json!({ "entries": [{ "net": "8.8.8.0/24", "public": true }], "confirm": true })
        )),
        "public_range"
    );
    assert_eq!(
        code(h.run(
            "scope_save",
            &json!({ "entries": [{ "net": "8.8.8.8" }], "confirm": true })
        )),
        "public_needs_ack"
    );
    assert_eq!(code(h.run("scope_save", &json!({ "entries": [{ "net": "10.0.0.0/8" }, { "net": "10.1.2.3/8" }], "confirm": true }))), "duplicate_entry");
    let r = h.run("scope_save", &json!({ "entries": [{ "net": "192.0.2.10", "public": true, "label": "lab" }, { "net": "10.1.2.3/16" }], "confirm": false })).unwrap();
    assert_eq!(r["entries"][0]["class"], "public");
    assert_eq!(r["entries"][1]["net"], "10.1.0.0/16");
    assert_eq!(r["confirmed"], false);
    assert_eq!(
        code(h.run("check", &json!({ "address": "10.1.0.5", "ports": [80] }))),
        "scope_unconfirmed"
    );
}

#[test]
fn limits_are_capped_and_enforced_through_the_service() {
    let t = host();
    let h = &t.h;
    for bad in [
        json!({ "rate": 11, "concurrency": 2, "host_interval_ms": 1000, "timeout_ms": 2000 }),
        json!({ "rate": 4, "concurrency": 5, "host_interval_ms": 1000, "timeout_ms": 2000 }),
        json!({ "rate": 4, "concurrency": 2, "host_interval_ms": 100, "timeout_ms": 2000 }),
        json!({ "rate": 4, "concurrency": 2, "host_interval_ms": 1000, "timeout_ms": 60000 }),
    ] {
        assert_eq!(
            code(h.run("limits_save", &json!({ "limits": bad }))),
            "limit_range"
        );
    }
    assert_eq!(h.run("limits", &json!({})).unwrap()["limits"], fast());
    let (l, port) = listener();
    std::thread::spawn(move || {
        for s in l.incoming() {
            drop(s)
        }
    });
    let start = Instant::now();
    let r = h
        .run(
            "latency",
            &json!({ "address": "127.0.0.1", "port": port, "count": 5, "method": "tcp" }),
        )
        .unwrap();
    assert!(
        start.elapsed() >= Duration::from_millis(990),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(r["stats"]["received"], 5);
    assert_eq!(r["method"], "tcp");
    assert_eq!(
        code(h.run(
            "latency",
            &json!({ "address": "127.0.0.1", "port": port, "count": 21 })
        )),
        "limit_range"
    );
    assert_eq!(
        code(h.run(
            "check",
            &json!({ "address": "127.0.0.1", "ports": [1, 2, 3, 4, 5] })
        )),
        "too_many_ports"
    );
    let a = h.run("activity", &json!({})).unwrap();
    assert_eq!(a["issued"], 5);
}

#[test]
fn connectivity_check_history_and_availability() {
    let t = host();
    let h = &t.h;
    if cfg!(windows) {
        h.run("limits_save", &json!({ "limits": { "rate": 4, "concurrency": 2, "host_interval_ms": 1000, "timeout_ms": 5000 } })).unwrap();
    }
    let (l, open) = listener();
    std::thread::spawn(move || {
        for s in l.incoming() {
            drop(s)
        }
    });
    let closed = closed_port();
    let r = h.run("target_save", &json!({ "target": { "name": "Loopback service", "address": "127.0.0.1", "ports": [open, closed], "monitor": true, "interval_s": 30 } })).unwrap();
    let id = r["id"].as_i64().unwrap();
    let c = h.run("check", &json!({ "id": id })).unwrap();
    assert_eq!(c["up"], true);
    let probes = c["probes"].as_array().unwrap();
    let tcp: Vec<_> = probes.iter().filter(|p| p["method"] == "tcp").collect();
    assert_eq!(tcp.len(), 2);
    assert_eq!(tcp[0]["state"], "open");
    assert_eq!(tcp[1]["state"], "closed");
    assert_eq!(tcp[1]["reachable"], true);
    let icmp = probes.iter().find(|p| p["method"] == "icmp");
    let info = h.run("info", &json!({})).unwrap();
    if info["icmp"]["available"] == true {
        assert_eq!(icmp.unwrap()["state"], "reply");
        assert_eq!(c["method"], "icmp+tcp");
    } else {
        assert!(icmp.is_none());
        assert_eq!(c["method"], "tcp");
        assert!(info["icmp"]["reason"].is_string());
    }
    let r = h.run("target_save", &json!({ "target": { "name": "Down", "address": "127.0.0.1", "ports": [closed], "interval_s": 30 } })).unwrap();
    let down = r["id"].as_i64().unwrap();
    let c2 = h.run("check", &json!({ "id": down })).unwrap();
    if info["icmp"]["available"] != true {
        assert_eq!(c2["up"], false);
    }
    let hist = h
        .run("history", &json!({ "id": id, "range": "1h" }))
        .unwrap();
    assert_eq!(hist["checks"].as_array().unwrap().len(), 1);
    assert_eq!(hist["availability"]["pct"], 100.0);
    let detail = h
        .run(
            "check_detail",
            &json!({ "check_id": hist["checks"][0]["id"] }),
        )
        .unwrap();
    assert!(detail.as_array().unwrap().len() >= 2);
    let ts = h.run("targets", &json!({})).unwrap();
    assert_eq!(ts.as_array().unwrap().len(), 2);
    let p = h.run("monitor_pass", &json!({})).unwrap();
    assert_eq!(
        p.as_array().unwrap().len(),
        0,
        "checked a moment ago, not due"
    );
    let p = h.run("monitor_pass", &json!({ "force": true })).unwrap();
    assert_eq!(p.as_array().unwrap().len(), 1, "only the monitored target");
    let d = h.run("devices", &json!({})).unwrap();
    assert!(d["devices"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["ip"] == "127.0.0.1" && x["in_scope"] == true));
    assert_eq!(
        code(h.run(
            "target_save",
            &json!({ "target": { "name": "x", "address": "127.0.0.1", "interval_s": 5 } })
        )),
        "limit_range"
    );
    assert_eq!(
        code(h.run(
            "target_save",
            &json!({ "target": { "name": "x", "address": "bad host" } })
        )),
        "bad_target"
    );
    h.run("target_delete", &json!({ "id": down })).unwrap();
}

#[test]
fn trace_to_loopback() {
    let t = host();
    let r =
        t.h.run("trace", &json!({ "address": "127.0.0.1", "max_hops": 3 }))
            .unwrap();
    let st = t.h.run("trace_status", &json!({})).unwrap();
    if st["available"] == true {
        assert_eq!(r["reached"], true, "{r}");
        assert_eq!(r["hops"].as_array().unwrap().len(), 1);
        assert_eq!(r["hops"][0]["ip"], "127.0.0.1");
    } else {
        assert!(r["unavailable"].is_string());
        assert!(r["hops"].as_array().unwrap().is_empty());
    }
    assert_eq!(
        code(t.h.run("trace", &json!({ "address": "127.0.0.1", "max_hops": 31 }))),
        "limit_range"
    );
}

#[test]
fn dns_queries_against_a_fake_server() {
    let dns = fake_dns();
    let t = host();
    let h = &t.h;
    let s = dns.addr.to_string();
    let r = h
        .run(
            "dns_query",
            &json!({ "server": s, "name": "host.opennet.test", "rtype": "A" }),
        )
        .unwrap();
    assert_eq!(r["rcode"], "NOERROR");
    assert_eq!(r["answers"][0]["data"], "10.0.0.7");
    assert_eq!(r["answers"][0]["ttl"], 300);
    assert_eq!(r["transport"], "udp");
    let r = h
        .run(
            "dns_query",
            &json!({ "server": s, "name": "big.opennet.test", "rtype": "A" }),
        )
        .unwrap();
    assert_eq!(r["transport"], "tcp");
    assert_eq!(r["answers"].as_array().unwrap().len(), 2);
    let r = h
        .run(
            "dns_query",
            &json!({ "server": s, "name": "nx.opennet.test", "rtype": "A" }),
        )
        .unwrap();
    assert_eq!(r["rcode"], "NXDOMAIN");
    let r = h
        .run(
            "dns_query",
            &json!({ "server": s, "name": "txt.opennet.test", "rtype": "TXT" }),
        )
        .unwrap();
    assert!(r["answers"][0]["data"]
        .as_str()
        .unwrap()
        .contains("synthetic=1"));
    assert_eq!(
        code(h.run(
            "dns_query",
            &json!({ "server": s, "name": "zone.test", "rtype": "AXFR" })
        )),
        "bad_rtype"
    );
    assert_eq!(dns.queries.load(Ordering::SeqCst), 5);
    let logs = h.run("logs", &json!({ "kind": "dns" })).unwrap();
    assert_eq!(logs.as_array().unwrap().len(), 4);
    let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let r = h.run(
        "dns_query",
        &json!({ "server": silent.local_addr().unwrap().to_string(), "name": "a.test" }),
    );
    assert_eq!(code(r), "dns_timeout");
}

#[test]
fn snmp_v2c_read_only_against_a_fake_agent() {
    let agent = fake_agent("opennet-test");
    let t = host();
    let h = &t.h;
    let creds = json!({ "version": "2c", "community": "opennet-test" });
    let port = agent.addr.port();
    let r = h
        .run(
            "snmp_get",
            &json!({ "target": "127.0.0.1", "port": port, "creds": creds }),
        )
        .unwrap();
    let vb = r["varbinds"].as_array().unwrap();
    assert_eq!(vb.len(), 6);
    assert_eq!(vb[0]["name"], "sysDescr");
    assert_eq!(vb[0]["value"], "Synthetic SNMP agent for OpenNet tests");
    assert_eq!(vb[1]["value"], "1.3.6.1.4.1.99999");
    assert_eq!(vb[2]["value"], "8640123 (1d 00:00:01)");
    let w = h.run("snmp_walk", &json!({ "target": "127.0.0.1", "port": port, "creds": creds, "root": "1.3.6.1.2.1.1" })).unwrap();
    assert_eq!(w["varbinds"].as_array().unwrap().len(), 6);
    assert_eq!(w["complete"], true);
    let w = h.run("snmp_walk", &json!({ "target": "127.0.0.1", "port": port, "creds": creds, "root": "1.3.6.1.2.1", "max": 10 })).unwrap();
    assert_eq!(w["varbinds"].as_array().unwrap().len(), 10);
    assert_eq!(w["note"], "limit_reached");
    let i = h
        .run(
            "snmp_if",
            &json!({ "target": "127.0.0.1", "port": port, "creds": creds }),
        )
        .unwrap();
    let rows = i["interfaces"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1]["descr"], "eth0");
    assert_eq!(rows[1]["in_octets"], 123456);
    assert_eq!(rows[2]["oper"], "down");
    let bad = json!({ "version": "2c", "community": "wrong" });
    assert_eq!(
        code(h.run(
            "snmp_get",
            &json!({ "target": "127.0.0.1", "port": port, "creds": bad })
        )),
        "snmp_timeout"
    );
    assert_eq!(code(h.run("snmp_get", &json!({ "target": "127.0.0.1", "port": port, "creds": { "version": "1", "community": "x" } }))), "snmp_version");
    assert_eq!(agent.sets.load(Ordering::SeqCst), 0);
    let logs = h.run("logs", &json!({ "kind": "snmp" })).unwrap();
    assert!(
        !logs.to_string().contains("opennet-test"),
        "community must not be logged"
    );
}

#[test]
fn snmp_code_never_writes() {
    let src = include_str!("../src/snmp.rs");
    assert!(!src.contains(".set("), "SNMP SET must not be used");
    assert!(!src.contains("SetRequest"));
}

#[test]
fn bandwidth_between_two_opennet_endpoints() {
    let t = host();
    let h = &t.h;
    let s = h
        .run(
            "bw_server_start",
            &json!({ "bind": "127.0.0.1", "port": 0, "code": "424242" }),
        )
        .unwrap();
    let addr: std::net::SocketAddr = s["server"]["addr"].as_str().unwrap().parse().unwrap();
    let up = h.run("bw_run", &json!({ "peer": "127.0.0.1", "port": addr.port(), "code": "424242", "mode": "up", "secs": 1 })).unwrap();
    assert!(up["bytes"].as_u64().unwrap() > 0);
    assert!(up["mbps"].as_f64().unwrap() > 0.0);
    assert_eq!(up["measured_by"], "server");
    let down = h.run("bw_run", &json!({ "peer": "127.0.0.1", "port": addr.port(), "code": "424242", "mode": "down", "secs": 1 })).unwrap();
    assert!(down["bytes"].as_u64().unwrap() > 0);
    assert_eq!(code(h.run("bw_run", &json!({ "peer": "127.0.0.1", "port": addr.port(), "code": "000000", "mode": "up", "secs": 1 }))), "bw_refused");
    assert_eq!(
        code(h.run(
            "bw_run",
            &json!({ "peer": "127.0.0.1", "port": addr.port(), "code": "424242", "secs": 11 })
        )),
        "limit_range"
    );
    let st = h.run("bw_server", &json!({})).unwrap();
    assert_eq!(st["server"]["sessions"].as_array().unwrap().len(), 3);
    assert_eq!(st["server"]["locked"], false);
    for _ in 1..opennet_core::bandwidth::MAX_BAD_CODES {
        assert_eq!(code(h.run("bw_run", &json!({ "peer": "127.0.0.1", "port": addr.port(), "code": "000001", "mode": "up", "secs": 1 }))), "bw_refused");
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    let st = h.run("bw_server", &json!({})).unwrap();
    assert_eq!(st["server"]["locked"], true);
    assert_eq!(
        st["server"]["bad_codes"],
        opennet_core::bandwidth::MAX_BAD_CODES
    );
    assert!(h.run("bw_run", &json!({ "peer": "127.0.0.1", "port": addr.port(), "code": "424242", "mode": "up", "secs": 1 })).is_err());
    h.run("bw_server_stop", &json!({})).unwrap();
    assert_eq!(h.run("bw_server", &json!({})).unwrap()["running"], false);
    assert_eq!(
        code(h.run(
            "bw_server_start",
            &json!({ "bind": "192.0.2.77", "port": 0 })
        )),
        "bw_bind"
    );
}

#[test]
fn bandwidth_client_sends_no_bulk_data_to_a_foreign_service() {
    let t = host();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let got = Arc::new(AtomicUsize::new(0));
    let g = got.clone();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = l.accept() {
            s.write_all(b"220 some other service\r\n").unwrap();
            s.set_read_timeout(Some(Duration::from_millis(1500)))
                .unwrap();
            let mut b = [0u8; 65536];
            while let Ok(n) = s.read(&mut b) {
                if n == 0 {
                    break;
                }
                g.fetch_add(n, Ordering::SeqCst);
            }
        }
    });
    assert_eq!(
        code(t.h.run(
            "bw_run",
            &json!({ "peer": "127.0.0.1", "port": port, "code": "1", "mode": "up", "secs": 1 })
        )),
        "bw_not_opennet"
    );
    std::thread::sleep(Duration::from_millis(1700));
    assert!(
        got.load(Ordering::SeqCst) < 64,
        "{} bytes sent",
        got.load(Ordering::SeqCst)
    );
}

#[test]
fn report_export_and_topology() {
    let t = host();
    let h = &t.h;
    let (l, open) = listener();
    std::thread::spawn(move || {
        for s in l.incoming() {
            drop(s)
        }
    });
    let id = h.run("target_save", &json!({ "target": { "name": "Loop", "address": "127.0.0.1", "ports": [open], "interval_s": 60 } })).unwrap()["id"].as_i64().unwrap();
    h.run("check", &json!({ "id": id })).unwrap();
    h.run("trace", &json!({ "id": id, "max_hops": 2 })).unwrap();
    let topo = h.run("topology", &json!({})).unwrap();
    assert_eq!(topo["inferred"], true);
    assert!(topo["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["kind"] == "target" && n["label"] == "Loop"));
    let rep = h.run("report", &json!({ "range": "24h" })).unwrap();
    assert_eq!(rep["format"], "opennet-report");
    assert_eq!(rep["targets"][0]["range"]["checks"], 1);
    let out = t.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let e1 = h
        .run("report_export", &json!({ "dir": out, "range": "24h" }))
        .unwrap();
    let e2 = h
        .run("report_export", &json!({ "dir": out, "range": "24h" }))
        .unwrap();
    assert_ne!(e1["markdown"], e2["markdown"]);
    let md = std::fs::read_to_string(e1["markdown"].as_str().unwrap()).unwrap();
    assert!(
        md.contains("# OpenNet diagnostic report")
            && md.contains("| Loop | 127.0.0.1 | 1 | 100.00 % |"),
        "{md}"
    );
    let js: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(e1["json"].as_str().unwrap()).unwrap())
            .unwrap();
    assert_eq!(js["targets"][0]["name"], "Loop");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 4);
    assert_eq!(
        code(h.run("report_export", &json!({ "dir": "relative/dir" }))),
        "not_absolute"
    );
}

#[test]
fn local_information_is_read_without_probes() {
    let t = host();
    let h = &t.h;
    let i = h.run("interfaces", &json!({})).unwrap();
    assert!(i.as_array().unwrap().iter().any(|x| x["loopback"] == true));
    let r = h.run("routes", &json!({})).unwrap();
    assert!(r["items"].is_array());
    let n = h.run("neighbours", &json!({})).unwrap();
    assert!(n["items"].is_array());
    let d = h.run("resolvers", &json!({})).unwrap();
    assert!(d["items"].is_array());
    assert_eq!(h.limiter().issued(), 0);
    assert_eq!(code(h.run("frobnicate", &json!({}))), "unknown_command");
}
