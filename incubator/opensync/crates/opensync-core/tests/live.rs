mod common;
use common::*;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

fn within(what: &str, secs: u64, mut f: impl FnMut() -> bool) -> Duration {
    let t = Instant::now();
    while !f() {
        assert!(
            t.elapsed() < Duration::from_secs(secs),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    t.elapsed()
}

fn start(peers: &[&Peer]) {
    for p in peers {
        p.run("settings_save", json!({ "interval_secs": 86_400 }));
        p.host.node.start_background();
    }
    for p in peers {
        for f in p.run("overview", json!({}))["folders"].as_array().unwrap() {
            let id = f["id"].as_str().unwrap();
            within("watch", 20, || p.folder(id)["watch"] == "active");
        }
    }
    settled(peers);
}

fn settled(peers: &[&Peer]) -> Vec<usize> {
    let count = || peers.iter().map(|p| log_len(p)).collect::<Vec<_>>();
    let mut last = count();
    let mut since = Instant::now();
    let end = Instant::now() + Duration::from_secs(60);
    while since.elapsed() < Duration::from_secs(8) {
        assert!(Instant::now() < end, "sessions never stop: {last:?}");
        std::thread::sleep(Duration::from_millis(100));
        let now = count();
        if now != last {
            last = now;
            since = Instant::now();
        }
    }
    last
}

fn stop(peers: &[&Peer]) {
    for p in peers {
        p.host.node.stop();
    }
}

fn two(folder: &str) -> (Peer, Peer) {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    a.write("base.txt", b"base");
    a.share(folder, &[&b]);
    b.share(folder, &[&a]);
    (a, b)
}

#[test]
fn changes_travel_soon_and_two_instances_come_to_rest() {
    let (a, b) = two("w");
    start(&[&a, &b]);
    assert_eq!(a.tree(), b.tree());
    let n = settled(&[&a, &b]);

    a.write("new/deep/one.txt", b"one");
    let t = within("change on B", 20, || {
        b.read("new/deep/one.txt").as_deref() == Some(b"one")
    });
    assert!(t >= Duration::from_secs(2), "no quiet period: {t:?}");
    let m = settled(&[&a, &b]);
    assert!(
        m[0] - n[0] <= 2 && m[1] - n[1] <= 2,
        "one change, sessions {n:?} -> {m:?}"
    );

    for i in 0..30 {
        a.write(&format!("bulk/{i}.txt"), &noise(i, 5000));
        b.write(&format!("other/{i}.txt"), &noise(100 + i, 5000));
    }
    b.write("base.txt", b"changed on B");
    std::fs::remove_file(a.root.join("new/deep/one.txt")).unwrap();
    within("both ways", 30, || {
        a.tree() == b.tree() && a.tree().len() == 61
    });
    assert_eq!(a.read("base.txt").unwrap(), b"changed on B");
    let k = settled(&[&a, &b]);
    assert!(
        k[0] - m[0] <= 5 && k[1] - m[1] <= 5,
        "sessions {m:?} -> {k:?}"
    );
    assert_eq!(a.tree(), b.tree());

    a.run("folder_update", json!({ "id": "w", "ignore": ["*.tmp"] }));
    a.write("cache.tmp", b"ignored");
    std::fs::read(a.root.join("base.txt")).unwrap();
    assert_eq!(settled(&[&a, &b]), k, "an ignored file starts no session");
    stop(&[&a, &b]);
}

#[test]
fn a_conflict_reaches_both_sides_and_stops() {
    let (a, b) = two("c");
    start(&[&a, &b]);
    a.write("base.txt", b"edited on A");
    std::thread::sleep(Duration::from_millis(30));
    b.write("base.txt", b"edited on B, later");
    let n = settled(&[&a, &b]);
    assert_eq!(a.tree(), b.tree());
    assert_eq!(a.tree().len(), 2, "{:?}", a.tree());
    assert_eq!(a.read("base.txt").unwrap(), b"edited on B, later");
    assert!(n.iter().all(|n| *n <= 9), "{n:?}");
    stop(&[&a, &b]);
}

#[test]
fn constant_change_is_synchronised_at_most_every_ten_seconds() {
    let (a, b) = two("k");
    start(&[&a, &b]);
    let n = log_len(&a);
    let t = Instant::now();
    let mut first = None;
    let mut i = 0;
    while t.elapsed() < Duration::from_secs(24) {
        a.write("busy.log", format!("line {i}").as_bytes());
        a.write(&format!("part/{}.txt", i % 7), &noise(i, 100));
        i += 1;
        if first.is_none() && b.read("part/0.txt").is_some() {
            first = Some(t.elapsed());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let first = first.expect("nothing arrived while the folder kept changing");
    assert!(first >= Duration::from_secs(9), "{first:?}");
    let during = log_len(&a) - n;
    assert!((1..=4).contains(&during), "{during} sessions in 24 s");
    settled(&[&a, &b]);
    assert_eq!(a.tree(), b.tree());
    stop(&[&a, &b]);
}

#[test]
fn a_change_passes_through_a_middle_device() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    let c = Peer::new("C");
    pair(&a, &b);
    pair(&b, &c);
    a.share("r", &[&b]);
    b.share("r", &[&a, &c]);
    c.share("r", &[&b]);
    start(&[&a, &b, &c]);
    a.write("note.txt", b"from A");
    within("change on C", 40, || {
        c.read("note.txt").as_deref() == Some(b"from A")
    });
    settled(&[&a, &b, &c]);
    stop(&[&a, &b, &c]);
}

#[test]
fn the_switch_and_a_replaced_folder_are_followed() {
    let (a, b) = two("s");
    start(&[&a, &b]);
    assert_eq!(a.run("info", json!({}))["watch"], true);
    a.run("settings_save", json!({ "watch": false }));
    within("watch off", 20, || a.folder("s")["watch"].is_null());
    a.write("later.txt", b"later");
    std::thread::sleep(Duration::from_secs(5));
    assert!(b.read("later.txt").is_none());
    a.run("settings_save", json!({ "watch": true }));
    within("caught up after switching on", 30, || {
        b.read("later.txt").is_some()
    });

    let away = a.dir.path().join("away");
    std::fs::rename(&a.root, &away).unwrap();
    within("watch gone", 20, || a.folder("s")["watch"].is_null());
    assert_eq!(a.folder("s")["state"], "missing");
    std::fs::rename(&away, &a.root).unwrap();
    within("watch back", 20, || a.folder("s")["watch"] == "active");
    a.write("after.txt", b"after");
    within("change after remount", 30, || b.read("after.txt").is_some());
    stop(&[&a, &b]);
}

fn move_b(a: &Peer, b: &Peer, to: &str) {
    a.run("device_update", json!({ "id": b.id, "address": to }));
}

fn first(v: Value) -> Value {
    v[0].clone()
}

#[test]
fn a_found_address_is_tried_when_the_entered_one_is_dead() {
    let (a, b) = two("d");
    let c = Peer::new("C");
    let dead = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let dead_addr = dead.local_addr().unwrap().to_string();
    move_b(&a, &b, &dead_addr);
    let own = a.id.clone();
    let feed = |key: &str, at: Vec<SocketAddr>| {
        a.host
            .node
            .found
            .resolved(key, &own, &b.id, "B\u{7} nearby", at)
    };

    feed("spoofed", vec![c.addr]);
    let s = first(a.run("sync", json!({ "device": b.id })));
    assert_eq!(s["ok"], false, "{s}");
    assert_eq!(s["error_code"], "connect_timeout", "{s}");
    assert!(b.read("base.txt").is_none());
    assert_eq!(log_len(&c), 0);

    feed("real", vec![b.addr]);
    let o = a.run("overview", json!({}));
    assert_eq!(o["discovery"]["devices"][0]["name"], "B nearby");
    assert_eq!(o["discovery"]["devices"][0]["paired"], true);
    assert_eq!(o["discovery"]["status"]["running"], false);
    let s = first(a.run("sync", json!({ "device": b.id })));
    assert_eq!(s["ok"], true, "{s}");
    assert_eq!(s["address"], b.addr.to_string());
    assert_eq!(b.read("base.txt").unwrap(), b"base");
    assert_eq!(log_len(&c), 0);
    let o = a.run("overview", json!({}));
    assert_eq!(o["devices"][0]["address"], dead_addr);
    assert_eq!(o["devices"][0]["last_address"], b.addr.to_string());
    assert_eq!(o["devices"].as_array().unwrap().len(), 1);

    a.host.node.found.resolved(
        "stranger",
        &own,
        &c.id,
        "C",
        vec!["192.0.2.1:22700".parse().unwrap()],
    );
    let o = a.run("overview", json!({}));
    assert_eq!(o["devices"].as_array().unwrap().len(), 1);
    assert_eq!(o["pending_devices"].as_array().unwrap().len(), 0);
    let found = o["discovery"]["devices"].as_array().unwrap();
    assert!(found
        .iter()
        .any(|d| d["id"] == c.id && d["paired"] == false));
}
