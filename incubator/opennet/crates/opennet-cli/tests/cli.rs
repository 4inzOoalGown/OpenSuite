use serde_json::Value;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_opennet"))
        .arg("--data")
        .arg(data)
        .args(args)
        .output()
        .unwrap()
}

fn ok(data: &Path, args: &[&str]) -> String {
    let o = run(data, args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}

fn fail(data: &Path, args: &[&str]) -> String {
    let o = run(data, args);
    assert!(!o.status.success(), "{args:?} should fail");
    String::from_utf8(o.stderr).unwrap()
}

fn setup() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    ok(
        &data,
        &[
            "limits",
            "--rate",
            "10",
            "--concurrency",
            "4",
            "--host-interval-ms",
            "250",
            "--timeout-ms",
            "1000",
        ],
    );
    (d, data)
}

#[test]
fn scope_must_be_confirmed_and_contain_the_target() {
    let (_d, data) = setup();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port().to_string();
    ok(&data, &["scope", "remove", "127.0.0.0/8"]);
    ok(&data, &["scope", "add", "127.0.0.1", "--label", "loopback"]);
    let e = fail(&data, &["check", "127.0.0.1", "--port", &port]);
    assert!(e.contains("scope_unconfirmed"), "{e}");
    let s = ok(&data, &["scope", "confirm"]);
    assert!(
        s.contains("Scope confirmed") && s.contains("127.0.0.1/32"),
        "{s}"
    );
    let c = ok(&data, &["check", "127.0.0.1", "--port", &port]);
    assert!(c.contains("UP") && c.contains("open"), "{c}");
    let e = fail(&data, &["check", "127.0.0.2", "--port", &port]);
    assert!(e.contains("out_of_scope"), "{e}");
    let e = fail(&data, &["scope", "add", "8.8.8.8"]);
    assert!(e.contains("public_needs_ack"), "{e}");
    let e = fail(&data, &["scope", "add", "8.8.0.0/16", "--public"]);
    assert!(e.contains("public_range"), "{e}");
    let s = ok(&data, &["scope", "add", "192.0.2.5", "--public"]);
    assert!(
        s.contains("NOT confirmed"),
        "adding an entry needs a new confirmation: {s}"
    );
    let t = ok(&data, &["scope", "test", "127.0.0.2"]);
    assert!(t.contains("refused"), "{t}");
}

#[test]
fn limits_above_caps_are_refused() {
    let (_d, data) = setup();
    let e = fail(&data, &["limits", "--rate", "50"]);
    assert!(e.contains("limit_range"), "{e}");
    let e = fail(&data, &["limits", "--host-interval-ms", "10"]);
    assert!(e.contains("limit_range"), "{e}");
    let l = ok(&data, &["limits"]);
    assert!(l.contains("rate 10 probes/s (cap 10)"), "{l}");
}

#[test]
fn ipc_json_targets_latency_and_report() {
    let (d, data) = setup();
    ok(&data, &["scope", "defaults"]);
    ok(&data, &["scope", "confirm"]);
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port().to_string();
    std::thread::spawn(move || {
        for s in l.incoming() {
            drop(s)
        }
    });
    let r: Value = serde_json::from_str(&ok(&data, &["ipc", "info"])).unwrap();
    assert_eq!(r["ok"]["scope_confirmed"], true);
    let r: Value = serde_json::from_str(&ok(&data, &["ipc", "nope"])).unwrap();
    assert!(r["err"].as_str().unwrap().contains("unknown_command"));
    ok(
        &data,
        &[
            "targets",
            "add",
            "Loop",
            "127.0.0.1",
            "--port",
            &port,
            "--monitor",
            "--interval",
            "30",
        ],
    );
    let m = ok(&data, &["monitor", "--once"]);
    assert!(m.contains("UP"), "{m}");
    let lat: Value = serde_json::from_str(&ok(
        &data,
        &[
            "--json",
            "latency",
            "127.0.0.1",
            "--count",
            "3",
            "--port",
            &port,
            "--method",
            "tcp",
        ],
    ))
    .unwrap();
    assert_eq!(lat["stats"]["received"], 3);
    let h = ok(&data, &["history", "1", "--range", "1h"]);
    assert!(h.contains("1 checks, 1 up, availability 100.00 %"), "{h}");
    let out = d.path().join("reports");
    std::fs::create_dir(&out).unwrap();
    let p = ok(&data, &["report", "--dir", out.to_str().unwrap()]);
    assert!(p.contains(".md") && p.contains(".json"), "{p}");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
    let i = ok(&data, &["info"]);
    assert!(
        i.contains("ICMP:") && i.contains("Limits: 10 probes/s"),
        "{i}"
    );
}

#[test]
fn connection_and_internet_log_need_the_confirmed_scope() {
    let (_d, data) = setup();
    let c: Value = serde_json::from_str(&ok(&data, &["--json", "connection"])).unwrap();
    assert_eq!(c["steps"].as_array().unwrap().len(), 4);
    assert_ne!(c["steps"][3]["status"], "ok");
    let e = fail(
        &data,
        &["connection", "--internet", "198.51.100.7", "--confirm"],
    );
    assert!(e.contains("scope_unconfirmed"), "{e}");
    let l = ok(&data, &["internet-log"]);
    assert!(l.contains("not set up"), "{l}");
    let e = fail(&data, &["internet-log", "--start"]);
    assert!(e.contains("scope_unconfirmed"), "{e}");
    ok(&data, &["scope", "confirm"]);
    let e = fail(&data, &["connection", "--internet", "198.51.100.7"]);
    assert!(e.contains("public_needs_ack"), "{e}");
}
