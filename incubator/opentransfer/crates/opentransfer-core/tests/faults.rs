#![cfg(feature = "fault-injection")]
mod common;
use common::*;
use serde_json::json;
use std::sync::atomic::Ordering;

const MIB: usize = 1 << 20;

fn pair_ab() -> (Dev, Dev) {
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    a.receive();
    b.receive();
    pair(&a, &b);
    (a, b)
}

fn parts(a: &Dev) -> Vec<(String, u64)> {
    let dir = a.down.join(".opentransfer-partial");
    let mut v: Vec<(String, u64)> = std::fs::read_dir(&dir)
        .map(|r| {
            r.flatten()
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        e.metadata().unwrap().len(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn visible(a: &Dev) -> Vec<String> {
    files_under(&a.down)
        .into_iter()
        .filter(|f| !f.starts_with(".opentransfer-partial"))
        .collect()
}

fn interrupt(a: &Dev, b: &Dev, f: &std::path::Path, at: usize) -> String {
    let faults = &b.h.node().faults;
    faults.abort_now.store(false, Ordering::SeqCst);
    faults.stall_after.store(at as u64, Ordering::SeqCst);
    let id = send(b, a, f);
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    a.wait_state("receiver has the data before the stall", |s| {
        s["transfers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["done_bytes"].as_u64().unwrap() >= at as u64)
    });
    faults.abort_now.store(true, Ordering::SeqCst);
    assert_eq!(b.finished(&id)["status"], "interrupted");
    faults.stall_after.store(u64::MAX, Ordering::SeqCst);
    faults.abort_now.store(false, Ordering::SeqCst);
    id
}

fn send(b: &Dev, a: &Dev, path: &std::path::Path) -> String {
    b.call("send", json!({ "fingerprint": a.fp(), "paths": [path] }))["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn interrupted_transfer_resumes_and_verifies() {
    let (a, b) = pair_ab();
    let f = b.dir.path().join("video.bin");
    let bytes = data(12 * MIB + 777, 9);
    std::fs::write(&f, &bytes).unwrap();
    interrupt(&a, &b, &f, 5 * MIB);
    let t = a.last_in(1);
    assert_eq!(t["status"], "interrupted", "{t}");
    assert!(
        visible(&a).is_empty(),
        "no partial file presented as complete: {:?}",
        visible(&a)
    );
    let p = parts(&a);
    assert_eq!(p.len(), 1);
    assert!(
        p[0].0.ends_with(".part") && p[0].1 >= 4 * MIB as u64,
        "{p:?}"
    );

    let id = send(&b, &a, &f);
    let o = a.offer();
    let off = o["files"][0]["offset"].as_u64().unwrap();
    assert!(
        off >= 4 * MIB as u64 && off % MIB as u64 == 0,
        "resume offset {off}"
    );
    assert_eq!(o["needed"], bytes.len() as u64 - off);
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    let tb = b.finished(&id);
    assert_eq!(tb["status"], "completed", "{tb}");
    assert_eq!(tb["files"][0]["offset"], off);
    let ta = a.last_in(2);
    assert_eq!(ta["status"], "completed");
    assert_eq!(
        ta["files"][0]["received_hash"],
        blake3::hash(&bytes).to_hex().to_string()
    );
    assert_eq!(std::fs::read(a.down.join("video.bin")).unwrap(), bytes);
    assert!(parts(&a).is_empty());
    println!("resumed at offset {off} of {}", bytes.len());
}

#[test]
fn changed_source_does_not_resume() {
    let (a, b) = pair_ab();
    let f = b.dir.path().join("doc.bin");
    std::fs::write(&f, data(6 * MIB, 1)).unwrap();
    interrupt(&a, &b, &f, 3 * MIB);
    assert_eq!(parts(&a).len(), 1);
    assert!(parts(&a)[0].1 >= 2 * MIB as u64);
    let v2 = data(6 * MIB, 2);
    std::fs::write(&f, &v2).unwrap();
    let id = send(&b, &a, &f);
    let o = a.offer();
    assert_eq!(o["files"][0]["offset"], 0);
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    assert_eq!(b.finished(&id)["status"], "completed");
    assert_eq!(std::fs::read(a.down.join("doc.bin")).unwrap(), v2);
    assert!(
        parts(&a).is_empty(),
        "stale partial data removed: {:?}",
        parts(&a)
    );
    assert!(!a.down.join("doc (1).bin").exists());
}

#[test]
fn aborted_connection_without_full_chunk_restarts_cleanly() {
    let (a, b) = pair_ab();
    let f = b.dir.path().join("v.bin");
    let bytes = data(4 * MIB + 5, 6);
    std::fs::write(&f, &bytes).unwrap();
    b.h.node()
        .faults
        .abort_after
        .store(2 * MIB as u64, Ordering::SeqCst);
    let id = send(&b, &a, &f);
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    assert_eq!(b.finished(&id)["status"], "interrupted");
    assert!(visible(&a).is_empty());
    b.h.node()
        .faults
        .abort_after
        .store(u64::MAX, Ordering::SeqCst);
    let id = send(&b, &a, &f);
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    assert_eq!(b.finished(&id)["status"], "completed");
    assert_eq!(std::fs::read(a.down.join("v.bin")).unwrap(), bytes);
}

fn running(a: &Dev) -> serde_json::Value {
    let s = a.wait_state("running transfer with data", |s| {
        s["transfers"].as_array().unwrap().iter().any(|t| {
            t["status"] == "running" && t["done_bytes"].as_u64().unwrap() >= 2 * MIB as u64
        })
    });
    s["transfers"][0].clone()
}

#[test]
fn receiver_cancel_leaves_safe_state() {
    let (a, b) = pair_ab();
    let f = b.dir.path().join("big.bin");
    std::fs::write(&f, data(8 * MIB, 3)).unwrap();
    b.h.node()
        .faults
        .stall_after
        .store(2 * MIB as u64, Ordering::SeqCst);
    let id = send(&b, &a, &f);
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    let t = running(&a);
    assert!(!parts(&a).is_empty());
    a.call("cancel", json!({ "id": t["id"] }));
    assert_eq!(b.finished(&id)["status"], "cancelled_by_peer");
    assert_eq!(a.last_in(1)["status"], "cancelled");
    assert!(visible(&a).is_empty());
    assert!(parts(&a).is_empty());
}

#[test]
fn sender_cancel_leaves_safe_state() {
    let (a, b) = pair_ab();
    let f = b.dir.path().join("big.bin");
    std::fs::write(&f, data(8 * MIB, 4)).unwrap();
    b.h.node()
        .faults
        .stall_after
        .store(2 * MIB as u64, Ordering::SeqCst);
    let id = send(&b, &a, &f);
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    running(&a);
    b.call("cancel", json!({ "id": id }));
    assert_eq!(b.finished(&id)["status"], "cancelled");
    let t = a.last_in(1);
    assert_eq!(t["status"], "cancelled_by_peer", "{t}");
    assert!(visible(&a).is_empty());
    assert!(parts(&a).is_empty());
}

#[test]
fn corrupted_chunk_is_detected() {
    let (a, b) = pair_ab();
    let f = b.dir.path().join("x.bin");
    std::fs::write(&f, data(3 * MIB, 5)).unwrap();
    b.h.node()
        .faults
        .corrupt_chunk
        .store(true, Ordering::SeqCst);
    let id = send(&b, &a, &f);
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    let t = a.last_in(1);
    assert_eq!(t["status"], "failed");
    assert_eq!(t["error"]["code"], "chunk_corrupt");
    let tb = b.finished(&id);
    assert!(
        tb["status"] == "failed" || tb["status"] == "cancelled_by_peer",
        "{tb}"
    );
    assert!(visible(&a).is_empty());
    assert!(parts(&a).is_empty());
}

#[test]
fn files_for_several_devices_are_hashed_once_and_one_broken_receiver_does_not_stop_the_others() {
    let s = Dev::new("Sender");
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    s.receive();
    for d in [&a, &b] {
        d.receive();
        pair(d, &s);
    }
    let dir = s.dir.path().join("Set");
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = data(6 * MIB, 4);
    std::fs::write(dir.join("one.bin"), &bytes).unwrap();
    std::fs::write(dir.join("two.bin"), data(1000, 5)).unwrap();
    let faults = &s.h.node().faults;
    faults.stall_after.store(3 * MIB as u64, Ordering::SeqCst);
    let r = s.call(
        "send",
        json!({ "fingerprints": [a.fp(), b.fp()], "paths": [dir] }),
    );
    let ids: Vec<String> = serde_json::from_value(r["ids"].clone()).unwrap();
    for d in [&a, &b] {
        let o = d.offer();
        assert_eq!(o["file_count"], 2);
        d.call("offer_decide", json!({ "id": o["id"], "accept": true }));
        d.wait_state("data before the stall", |x| {
            x["transfers"][0]["done_bytes"].as_u64().unwrap_or(0) >= 3 * MIB as u64
        });
    }
    assert_eq!(faults.hashed_files.load(Ordering::SeqCst), 2);
    a.call("set_receive", json!({ "enabled": false }));
    let t = s.finished(&ids[0]);
    assert_eq!(t["status"], "interrupted", "{t}");
    faults.stall_after.store(u64::MAX, Ordering::SeqCst);
    let t = s.finished(&ids[1]);
    assert_eq!(t["status"], "completed", "{t}");
    assert_eq!(b.last_in(1)["checksum"], t["checksum"]);
    assert_eq!(std::fs::read(b.down.join("Set/one.bin")).unwrap(), bytes);
    assert!(visible(&a).is_empty());
}
