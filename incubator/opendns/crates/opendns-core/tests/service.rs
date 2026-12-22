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

#[test]
fn explain_uses_the_decision_of_the_server_step_by_step() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.rules.block = vec!["metrics.test".into(), "ads.test".into()];
    c.rules.allow = vec!["ok.ads.test".into()];
    config::save(d.path(), &c, None).unwrap();
    let app = host(d.path(), true);
    let other = host(d.path(), false);
    let explain = |h: &Host, n: &str| h.run("explain", &json!({ "name": n })).unwrap();
    assert_eq!(
        explain(&other, "cname-cloak.test")["targets"],
        "unavailable"
    );
    app.run("start", &json!({})).unwrap();
    for h in [&app, &other] {
        assert_eq!(explain(h, "cname-cloak.test")["targets"], "not_cached");
        assert_eq!(explain(h, "ads.test")["targets"], "not_needed");
    }
    assert_eq!(up.count.load(std::sync::atomic::Ordering::SeqCst), 0);
    let live = |n: &str| {
        let r = app.run("lookup", &json!({ "name": n })).unwrap();
        r["answers"].as_array().unwrap().last().unwrap()["data"].clone()
    };
    assert_eq!(live("cname-cloak.test"), "0.0.0.0");
    assert_eq!(live("a.test"), "192.0.2.1");
    for h in [&app, &other] {
        let e = explain(h, "cname-cloak.test");
        assert_eq!(e["targets"], "known");
        assert_eq!(e["decision"]["decision"], "blocked");
        assert_eq!(
            e["decision"]["rule"],
            "CNAME tracker.metrics.test → metrics.test"
        );
        let last = e["steps"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last["name"], "tracker.metrics.test");
        assert_eq!(last["stage"], "own_block");
        assert_eq!(last["found"], "match");
        assert_eq!(explain(h, "a.test")["targets"], "none");
        let e = explain(h, "x.ok.ads.test");
        assert_eq!(e["decision"]["decision"], "allowed");
        assert_eq!(e["steps"].as_array().unwrap().len(), 1);
        assert_eq!(e["steps"][0]["rule"], "ok.ads.test");
    }
    app.run("pause", &json!({ "length": "5m" })).unwrap();
    assert_eq!(live("ads.test"), "192.0.2.1");
    for h in [&app, &other] {
        let e = explain(h, "ads.test");
        assert_eq!(e["steps"][0]["step"], "paused");
        assert_eq!(e["decision"]["decision"], "none");
        let p = h
            .run(
                "preview_rule",
                &json!({ "kind": "allow", "name": "ads.test" }),
            )
            .unwrap();
        assert_eq!(p["before"]["decision"]["decision"], "blocked");
        assert_eq!(p["after"]["decision"]["decision"], "allowed");
    }
    let r = app.run("resume", &json!({})).unwrap();
    assert_eq!(r["pauses"], json!([]));
    assert_eq!(live("ads.test"), "0.0.0.0");
    app.run("stop", &json!({})).unwrap();
}

#[test]
fn pause_commands_check_group_and_length() {
    let d = tempfile::tempdir().unwrap();
    let mut c = config::Config::default();
    c.groups.push(config::Group {
        id: "kids".into(),
        name: "Kids".into(),
        clients: vec!["192.168.1.50".into()],
        ..config::Group::default()
    });
    config::save(d.path(), &c, None).unwrap();
    let h = host(d.path(), false);
    let err = |a: Value| code(h.run("pause", &a).unwrap_err());
    assert_eq!(err(json!({})), "required");
    assert_eq!(err(json!({ "length": "forever" })), "invalid");
    assert_eq!(err(json!({ "length": "5m", "group": "nope" })), "not_found");
    h.run("pause", &json!({ "length": "1h", "group": "kids" }))
        .unwrap();
    h.run("pause", &json!({ "length": "5m" })).unwrap();
    let s = h.run("status", &json!({})).unwrap();
    assert_eq!(s["pauses"].as_array().unwrap().len(), 2);
    let left = s["pauses"][1]["left_ms"].as_i64().unwrap();
    assert!((290_000..=300_000).contains(&left), "{left}");
    assert_eq!(s["config"]["revision"], 1);
    let r = h.run("resume", &json!({ "group": "*" })).unwrap();
    assert_eq!(r["pauses"][0]["group"], "kids");
    let e = h
        .run("explain", &json!({ "name": "a.test", "group": "kids" }))
        .unwrap();
    assert_eq!(e["steps"][0]["step"], "paused");
    let e = h
        .run("explain", &json!({ "name": "a.test", "group": "default" }))
        .unwrap();
    assert_eq!(e["steps"][0]["step"], "rule");
    c.groups.clear();
    config::save(d.path(), &c, None).unwrap();
    assert_eq!(
        h.run("status", &json!({})).unwrap()["pauses"],
        json!([]),
        "a removed group has no pause"
    );
}

#[test]
fn rule_preview_changes_nothing_and_undo_restores() {
    let d = tempfile::tempdir().unwrap();
    let list = "ads.test\ncdn.ads.test\n*.img.ads.test\nnotads.test\n@@||fine.ads.test^\n";
    std::fs::create_dir_all(d.path().join("lists")).unwrap();
    std::fs::write(d.path().join("lists/ads.txt"), list).unwrap();
    let mut c = config::Config::default();
    c.lists.push(config::FilterList {
        id: "ads".into(),
        name: "Ad list".into(),
        url: "https://lists.invalid/ads.txt".into(),
        ..config::FilterList::default()
    });
    c.rules.allow = vec!["*.wild.test".into(), "keep.shop.test".into()];
    config::save(d.path(), &c, None).unwrap();
    let h = host(d.path(), false);
    let preview = |kind: &str, name: &str| {
        h.run("preview_rule", &json!({ "kind": kind, "name": name }))
            .unwrap()
    };
    let p = preview("allow", "Ads.Test.");
    assert_eq!(p["rule"], "ads.test");
    assert_eq!(p["exists"], false);
    assert_eq!(p["before"]["decision"]["decision"], "blocked");
    assert_eq!(p["after"]["decision"]["decision"], "allowed");
    let step = &p["before"]["steps"][2];
    assert_eq!(step["list_name"], "Ad list");
    assert_eq!(step["rule"], "ads.test");
    assert_eq!(p["below"]["count"], 2);
    assert_eq!(
        p["below"]["examples"],
        json!(["cdn.ads.test", "img.ads.test"])
    );
    let p = preview("block", "shop.test");
    assert_eq!(p["below"]["examples"], json!(["keep.shop.test"]));
    let p = preview("block", "a.wild.test");
    assert_eq!(
        p["after"]["decision"]["decision"], "allowed",
        "an own allow rule wins"
    );
    assert_eq!(config::load(d.path()).unwrap().revision, 1);
    assert_eq!(
        code(
            h.run("preview_rule", &json!({ "kind": "x", "name": "a.test" }))
                .unwrap_err()
        ),
        "invalid"
    );
    let add = |cmd: &str| {
        h.run(cmd, &json!({ "kind": "allow", "rule": "wild.test" }))
            .unwrap()
    };
    add("add_rule");
    assert_eq!(preview("allow", "wild.test")["exists"], true);
    add("remove_rule");
    assert_eq!(config::load(d.path()).unwrap().rules, c.rules);
}

#[test]
fn recently_blocked_respects_the_log_mode() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.rules.block = vec!["ads.test".into(), "b.test".into()];
    config::save(d.path(), &c, None).unwrap();
    let h = host(d.path(), true);
    h.run("start", &json!({})).unwrap();
    for n in ["ads.test", "b.test", "ads.test", "a.test"] {
        h.run("lookup", &json!({ "name": n })).unwrap();
    }
    wait_until("log", Duration::from_secs(5), || {
        h.run("querylog", &json!({})).unwrap()["total"] == json!(4)
    });
    let r = h.run("recent_blocked", &json!({})).unwrap();
    assert_eq!(r["log"], true);
    let names: Vec<_> = r["rows"].as_array().unwrap().iter().collect();
    assert_eq!(names.len(), 2);
    assert_eq!(
        (&names[0]["qname"], &names[0]["n"]),
        (&json!("ads.test"), &json!(2))
    );
    let mut off = config::load(d.path()).unwrap();
    off.privacy.log_mode = config::LogMode::Off;
    config::save(d.path(), &off, None).unwrap();
    assert_eq!(
        h.run("recent_blocked", &json!({})).unwrap(),
        json!({ "log": false, "rows": [] })
    );
    h.run("stop", &json!({})).unwrap();
}
