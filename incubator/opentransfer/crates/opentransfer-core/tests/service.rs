mod common;
use common::*;
use serde_json::json;

#[test]
fn settings_are_validated_and_discovery_is_off_by_default() {
    let d = Dev::new("Desk");
    let s = d.call("settings", json!({}));
    assert_eq!(s["discovery"], false);
    let st = d.state();
    assert_eq!(st["receive"], false);
    assert_eq!(st["listening"], json!(null));
    assert_eq!(st["discovery"]["enabled"], false);
    let mut bad = s.clone();
    bad["download_dir"] = json!("relative/dir");
    assert_eq!(
        d.err("save_settings", json!({ "settings": bad })).code,
        "not_absolute"
    );
    let mut bad = s.clone();
    bad["device_name"] = json!("  ");
    assert_eq!(
        d.err("save_settings", json!({ "settings": bad })).code,
        "required"
    );
    let mut bad = s.clone();
    bad["listen_addr"] = json!("example.com");
    assert_eq!(
        d.err("save_settings", json!({ "settings": bad })).code,
        "invalid"
    );
    assert_eq!(d.err("frobnicate", json!({})).code, "unknown_command");
    assert_eq!(
        d.err("send", json!({ "fingerprint": "00", "paths": ["/x"] }))
            .code,
        "not_found"
    );
    let info = d.call("info", json!({}));
    assert_eq!(info["name"], "Desk");
    assert_eq!(info["fingerprint"].as_str().unwrap().len(), 64);
}

#[test]
fn receive_switch_opens_and_closes_the_listener() {
    let d = Dev::new("Desk");
    let addr = d.receive();
    assert!(addr.starts_with("127.0.0.1:"));
    let sock = std::net::UdpSocket::bind(&addr);
    assert!(sock.is_err(), "port is in use while receiving");
    d.call("set_receive", json!({ "enabled": false }));
    assert!(
        std::net::UdpSocket::bind(&addr).is_ok(),
        "port released after receive off"
    );
    assert!(d.has_event("receive_on") && d.has_event("receive_off"));
}

#[test]
fn sending_unsafe_local_names_is_refused_early() {
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    a.receive();
    b.receive();
    pair(&a, &b);
    let p = b.dir.path().join("src");
    std::fs::create_dir_all(&p).unwrap();
    #[cfg(unix)]
    {
        std::fs::write(p.join("a:b.txt"), b"x").unwrap();
        let e = b.err(
            "send",
            json!({ "fingerprint": a.fp(), "paths": [p.join("a:b.txt")] }),
        );
        assert_eq!(e.code, "unsafe_path");
    }
    assert_eq!(
        b.err(
            "send",
            json!({ "fingerprint": a.fp(), "paths": ["relative.txt"] })
        )
        .code,
        "not_absolute"
    );
    let pv = b.call("preview", json!({ "paths": [b.dir.path().join("data")] }));
    assert!(pv["files"].as_u64().unwrap() >= 2);
}
