mod common;

use common::*;
use opendns_core::config;
use opendns_core::service::Host;
use opendns_core::tls::Roots;
use serde_json::{json, Value};
use std::time::Duration;

fn host(dir: &std::path::Path, serve: bool) -> Host {
    Host::new(dir.to_path_buf(), Roots::only(vec![]), serve)
}

fn code(e: opendns_core::Error) -> &'static str {
    e.code
}

#[test]
fn config_round_trip_with_revision_check() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), false);
    let c = h.run("config", &json!({})).unwrap();
    assert_eq!(c["revision"], 0);
    assert_eq!(c["listen"]["address"], "127.0.0.1");
    let mut c2 = c.clone();
    c2["cache"]["max_entries"] = json!(500);
    let saved = h
        .run("save_config", &json!({ "config": c2, "revision": 0 }))
        .unwrap();
    assert_eq!(saved["revision"], 1);
    assert_eq!(
        code(
            h.run("save_config", &json!({ "config": c2, "revision": 0 }))
                .unwrap_err()
        ),
        "config_changed"
    );
    let mut bad = saved.clone();
    bad["exposure"]["allowed_clients"] = json!(["8.8.8.0/24"]);
    assert_eq!(
        code(
            h.run("save_config", &json!({ "config": bad, "revision": 1 }))
                .unwrap_err()
        ),
        "public_clients"
    );
    let v = h.run("validate_config", &json!({ "config": bad })).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], "public_clients");
    assert_eq!(config::load(d.path()).unwrap().cache.max_entries, 500);
}

#[test]
fn rules_explain_and_status_when_stopped() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), false);
    h.run(
        "add_rule",
        &json!({ "kind": "block", "rule": "||Tracker.Test^" }),
    )
    .unwrap();
    h.run(
        "add_rule",
        &json!({ "kind": "block", "rule": "tracker.test" }),
    )
    .unwrap();
    assert_eq!(
        config::load(d.path()).unwrap().rules.block,
        vec!["tracker.test"]
    );
    let e = h
        .run("explain", &json!({ "name": "a.tracker.test" }))
        .unwrap();
    assert_eq!(e["decision"]["decision"], "blocked");
    assert_eq!(e["decision"]["rule"], "tracker.test");
    h.run(
        "remove_rule",
        &json!({ "kind": "block", "rule": "tracker.test" }),
    )
    .unwrap();
    assert_eq!(
        h.run("explain", &json!({ "name": "a.tracker.test" }))
            .unwrap()["decision"]["decision"],
        "none"
    );
    assert_eq!(
        code(
            h.run("explain", &json!({ "name": "bad name" }))
                .unwrap_err()
        ),
        "bad_domain"
    );
    let s = h.run("status", &json!({})).unwrap();
    assert_eq!(s["mode"], "stopped");
    assert_eq!(s["exposure"]["ok"], true);
    assert_eq!(
        code(h.run("start", &json!({})).unwrap_err()),
        "desktop_only"
    );
    assert_eq!(
        code(h.run("lookup", &json!({ "name": "a.test" })).unwrap_err()),
        "not_running"
    );
    let p = h.run("presets", &json!({})).unwrap();
    assert!(p["lists"]
        .as_array()
        .unwrap()
        .iter()
        .all(|l| l["licence"].is_string() && l["url"].as_str().unwrap().starts_with("https://")));
}

#[test]
fn in_process_service_lookup_log_and_stats() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    config::save(d.path(), &config_with(up.addr), None).unwrap();
    let h = host(d.path(), true);
    let st = h.run("start", &json!({})).unwrap();
    assert!(st["udp"].as_str().unwrap().starts_with("127.0.0.1:"));
    assert_eq!(
        code(h.run("start", &json!({})).unwrap_err()),
        "already_running"
    );
    let other = host(d.path(), true);
    assert_eq!(
        code(other.run("start", &json!({})).unwrap_err()),
        "already_running",
        "status file of the running service is respected"
    );
    let r = h
        .run("lookup", &json!({ "name": "a.test", "type": "A" }))
        .unwrap();
    assert_eq!(r["rcode"], "NOERROR");
    assert_eq!(r["answers"][0]["data"], "192.0.2.1");
    h.run("add_rule", &json!({ "kind": "block", "rule": "a.test" }))
        .unwrap();
    let r = h.run("lookup", &json!({ "name": "a.test" })).unwrap();
    assert_eq!(
        r["answers"][0]["data"], "0.0.0.0",
        "saved rules apply at once in the app"
    );
    let r = h.run("lookup", &json!({ "name": "nx.test" })).unwrap();
    assert_eq!(r["rcode"], "NXDOMAIN");
    wait_until("log", Duration::from_secs(5), || {
        h.run("querylog", &json!({})).unwrap()["total"] == json!(3)
    });
    let l = h
        .run("querylog", &json!({ "filter": { "outcome": "blocked" } }))
        .unwrap();
    assert_eq!(l["rows"].as_array().unwrap().len(), 1);
    let s = h.run("stats", &json!({ "hours": 24 })).unwrap();
    let last: &Value = s["hours"].as_array().unwrap().last().unwrap();
    assert_eq!(last["total"], 3);
    assert_eq!(last["blocked"], 1);
    let status = h.run("status", &json!({})).unwrap();
    assert_eq!(status["mode"], "in_process");
    assert_eq!(status["server"]["counters"]["blocked"], 1);
    let ext = host(d.path(), false).run("status", &json!({})).unwrap();
    assert_eq!(ext["mode"], "external");
    h.run("stop", &json!({})).unwrap();
    assert_eq!(h.run("status", &json!({})).unwrap()["mode"], "stopped");
    let c = h.run("clear_log", &json!({ "stats": true })).unwrap();
    assert_eq!(c["log_rows"], 3);
    assert_eq!(h.run("querylog", &json!({})).unwrap()["total"], 0);
}
