mod common;
use common::*;
use opensync_core::index::BLOCK;
use serde_json::json;
use std::time::Instant;

#[test]
fn unpaired_devices_are_rejected_and_listed_as_pending() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    a.write("secret.txt", b"only for paired devices");
    a.add(&b);
    a.share("f", &[&b]);
    let s = a.sync(&b);
    assert!(!s.ok, "{s:?}");
    assert_eq!(s.bytes_in + s.bytes_out, 0);
    wait_until("pending device", || {
        !b.run("overview", json!({}))["pending_devices"]
            .as_array()
            .unwrap()
            .is_empty()
    });
    let o = b.run("overview", json!({}));
    let pending = o["pending_devices"].as_array().unwrap();
    assert_eq!(pending.len(), 1, "{o}");
    assert_eq!(pending[0]["id"], a.id.as_str());
    assert!(pending[0]["address"]
        .as_str()
        .unwrap()
        .starts_with("127.0.0.1:"));

    let c = Peer::new("C");
    b.add(&a);
    a.run(
        "device_add",
        json!({ "id": c.id, "name": "wrong pin", "address": b.addr.to_string() }),
    );
    a.share_more("g", &c);
    let s = a.sync(&c);
    assert!(
        !s.ok && s.error_code.as_deref() == Some("connect_failed"),
        "{s:?}"
    );
    assert!(b.read("secret.txt").is_none());
}

trait More {
    fn share_more(&self, id: &str, with: &Peer);
}
impl More for Peer {
    fn share_more(&self, id: &str, with: &Peer) {
        let p = self.dir.path().join(id);
        std::fs::create_dir_all(&p).unwrap();
        self.run(
            "folder_add",
            json!({ "id": id, "path": p.display().to_string(), "devices": [with.id] }),
        );
    }
}

#[test]
fn two_peers_synchronise_both_directions_with_statistics() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    a.write("hello.txt", b"hello from A");
    a.write("deep/nested/dir/big.bin", &noise(1, 3 * 1024 * 1024 + 17));
    a.write("empty.txt", b"");
    b.write("from-b.md", b"# written on B");
    a.share("docs", &[&b]);
    b.share("docs", &[&a]);
    let s = a.sync(&b);
    assert!(s.ok, "{s:?}");
    let ra = folder_report(&s, "docs");
    assert_eq!(ra.files_in, 1);
    assert_eq!(a.tree(), b.tree());
    assert_eq!(a.tree().len(), 4);
    assert!(s.bytes_out >= 3 * 1024 * 1024, "{s:?}");
    assert!(s.end >= s.start);
    wait_until("B session logged", || log_len(&b) == 1);
    let log = b.run("log", json!({}));
    let incoming = &log[0];
    assert_eq!(incoming["outgoing"], false);
    assert_eq!(incoming["files_in"], 3);
    assert_eq!(
        incoming["bytes_in"].as_u64().unwrap(),
        3 * 1024 * 1024 + 17 + 12
    );
    let s2 = a.sync(&b);
    assert!(s2.ok);
    assert_eq!(s2.bytes_in + s2.bytes_out, 0, "nothing to transfer: {s2:?}");
    let f = a.folder("docs");
    assert_eq!(f["state"], "synced");
    assert_eq!(f["counts"]["files"], 4);
    let v = b.run("verify", json!({ "folder": "docs" }));
    assert_eq!(v["ok"], 4);
    assert!(v["mismatch"].as_array().unwrap().is_empty());
}

#[test]
fn incremental_transfer_only_sends_changed_blocks_and_keeps_versions() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    let mut data = noise(2, 4 * 1024 * 1024);
    a.write("video.raw", &data);
    a.share("m", &[&b]);
    b.share("m", &[&a]);
    assert!(a.sync(&b).ok);
    data[BLOCK * 9 + 5..BLOCK * 9 + 21].copy_from_slice(b"changed in place");
    a.write("video.raw", &data);
    let s = b.sync(&a);
    assert!(s.ok, "{s:?}");
    let r = folder_report(&s, "m");
    assert_eq!(r.files_in, 1);
    assert_eq!(r.bytes_in, BLOCK as u64, "only one block travels: {r:?}");
    assert_eq!(r.reused, (data.len() - BLOCK) as u64);
    assert_eq!(b.read("video.raw").unwrap(), data);
    let vs = b.run("versions", json!({ "folder": "m" }));
    let vs = vs.as_array().unwrap();
    assert_eq!(vs.len(), 1);
    assert_eq!(vs[0]["path"], "video.raw");
    b.run(
        "version_restore",
        json!({ "folder": "m", "id": vs[0]["id"] }),
    );
    assert_eq!(b.read("video.raw").unwrap(), noise(2, 4 * 1024 * 1024));
    let s = b.sync(&a);
    assert!(s.ok);
    assert_eq!(a.read("video.raw").unwrap(), noise(2, 4 * 1024 * 1024));
    assert_eq!(a.tree(), b.tree());
}

#[test]
fn concurrent_edits_keep_both_versions_and_user_picks() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    a.write("notes.txt", b"base");
    a.share("n", &[&b]);
    b.share("n", &[&a]);
    assert!(a.sync(&b).ok);
    a.write("notes.txt", b"edited on A");
    std::thread::sleep(std::time::Duration::from_millis(30));
    b.write("notes.txt", b"edited on B, later");
    let s = a.sync(&b);
    assert!(s.ok, "{s:?}");
    assert_eq!(
        a.run("conflicts", json!({ "folder": "n" }))
            .as_array()
            .unwrap()
            .len(),
        1,
        "listed right after the session"
    );
    let s = a.sync(&b);
    assert!(s.ok, "{s:?}");
    assert_eq!(a.tree(), b.tree());
    let t = a.tree();
    assert_eq!(t.len(), 2, "{t:?}");
    assert_eq!(a.read("notes.txt").unwrap(), b"edited on B, later");
    let c = a.run("conflicts", json!({ "folder": "n" }));
    let c = c.as_array().unwrap();
    assert_eq!(c.len(), 1, "{c:?}");
    let cp = c[0]["path"].as_str().unwrap().to_string();
    assert!(
        cp.starts_with("notes.sync-conflict-") && cp.ends_with(".txt"),
        "{cp}"
    );
    assert_eq!(c[0]["original"], "notes.txt");
    assert_eq!(c[0]["device"], &a.id[..7]);
    assert_eq!(a.read(&cp).unwrap(), b"edited on A");
    assert_eq!(a.folder("n")["counts"]["conflicts"], 1);
    a.run(
        "conflict_resolve",
        json!({ "folder": "n", "path": cp, "keep": "conflict" }),
    );
    assert_eq!(a.read("notes.txt").unwrap(), b"edited on A");
    assert!(a.read(&cp).is_none());
    assert!(a.sync(&b).ok);
    assert_eq!(b.read("notes.txt").unwrap(), b"edited on A");
    assert!(b.read(&cp).is_none());
    assert_eq!(a.tree(), b.tree());
    assert!(b
        .run("conflicts", json!({ "folder": "n" }))
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn deletions_propagate_and_mass_deletion_pauses_for_confirmation() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    for i in 0..20 {
        a.write(&format!("d/f{i:02}.txt"), format!("file {i}").as_bytes());
    }
    a.share("x", &[&b]);
    b.share("x", &[&a]);
    assert!(a.sync(&b).ok);
    assert_eq!(b.tree().len(), 20);
    std::fs::remove_file(a.root.join("d/f00.txt")).unwrap();
    std::fs::remove_file(a.root.join("d/f01.txt")).unwrap();
    assert!(a.sync(&b).ok);
    assert_eq!(b.tree().len(), 18);
    assert!(b
        .run("versions", json!({ "folder": "x" }))
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["path"] == "d/f00.txt"));

    a.run(
        "folder_update",
        json!({ "id": "x", "guard": { "max_percent": 100, "max_count": 0, "min_files": 0 } }),
    );
    for i in 2..17 {
        std::fs::remove_file(a.root.join(format!("d/f{i:02}.txt"))).unwrap();
    }
    let n = log_len(&b);
    a.sync(&b);
    wait_until("B session logged", || log_len(&b) > n);
    assert_eq!(b.tree().len(), 18, "files must stay on B");
    let log = b.run("log", json!({ "limit": 1 }));
    assert_eq!(log[0]["ok"], false);
    assert_eq!(log[0]["folders"][0]["state"], "paused");
    assert_eq!(log[0]["folders"][0]["skipped_deletes"], 15);
    let f = b.folder("x");
    assert_eq!(f["state"], "needs_decision");
    assert_eq!(f["paused"]["reason"], "mass_deletion");
    assert_eq!(f["paused"]["deletes"], 15);
    assert_eq!(f["paused"]["device"], a.id.as_str());
    assert_eq!(f["pause_paths"], 15);

    b.run("deletions_reject", json!({ "folder": "x" }));
    assert_eq!(b.folder("x")["paused"], serde_json::Value::Null);
    let s = b.sync(&a);
    assert!(s.ok, "{s:?}");
    assert_eq!(a.tree().len(), 18, "B restored the files on A");
    assert_eq!(a.tree(), b.tree());

    for i in 2..17 {
        std::fs::remove_file(a.root.join(format!("d/f{i:02}.txt"))).unwrap();
    }
    let n = log_len(&b);
    a.sync(&b);
    wait_until("B paused", || log_len(&b) > n);
    assert_eq!(b.folder("x")["state"], "needs_decision");
    b.run("deletions_approve", json!({ "folder": "x" }));
    let s = b.sync(&a);
    assert!(s.ok, "{s:?}");
    assert_eq!(b.tree().len(), 3);
    assert_eq!(a.tree(), b.tree());
    assert!(b.folder("x")["approved"].is_null());
}

#[test]
fn local_mass_deletion_and_unmounted_folder_do_not_spread() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    for i in 0..20 {
        a.write(&format!("f{i:02}.txt"), format!("file {i}").as_bytes());
    }
    a.share("y", &[&b]);
    b.share("y", &[&a]);
    assert!(a.sync(&b).ok);
    for i in 0..15 {
        std::fs::remove_file(b.root.join(format!("f{i:02}.txt"))).unwrap();
    }
    let s = b.sync(&a);
    assert!(!s.ok);
    assert_eq!(a.tree().len(), 20);
    let f = b.folder("y");
    assert_eq!(f["paused"]["reason"], "local_mass_deletion");
    assert_eq!(f["paused"]["deletes"], 15);
    b.run("deletions_reject", json!({ "folder": "y" }));
    assert!(b.sync(&a).ok);
    assert_eq!(b.tree().len(), 20, "files restored from A");
    assert_eq!(a.tree(), b.tree());

    let moved = b.dir.path().join("unmounted");
    std::fs::rename(&b.root, &moved).unwrap();
    std::fs::create_dir_all(&b.root).unwrap();
    let s = b.sync(&a);
    assert!(!s.ok);
    assert_eq!(folder_report(&s, "y").failed[0].code, "marker_missing");
    assert_eq!(b.folder("y")["state"], "marker_missing");
    assert_eq!(a.tree().len(), 20);
    std::fs::remove_dir(&b.root).unwrap();
    std::fs::rename(&moved, &b.root).unwrap();
    assert!(b.sync(&a).ok);
}

#[test]
fn selective_sync_ignore_patterns_and_per_device_subfolders() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    a.write("docs/a.txt", b"doc");
    a.write("docs/debug.log", b"log");
    a.write("music/b.mp3", b"mp3");
    a.write("private/c.txt", b"private");
    a.share("s", &[&b]);
    b.share("s", &[&a]);
    a.run(
        "folder_update",
        json!({ "id": "s", "shares": [{ "device": b.id, "include": ["docs", "music"] }] }),
    );
    b.run(
        "folder_update",
        json!({ "id": "s", "ignore": ["*.log"], "include": ["docs"] }),
    );
    assert_eq!(
        b.err("folder_update", json!({ "id": "s", "ignore": ["a["] })),
        "bad_pattern"
    );
    b.write("docs/local.log", b"stays here");
    let s = b.sync(&a);
    assert!(s.ok, "{s:?}");
    let t: Vec<String> = b.tree().into_iter().map(|x| x.0).collect();
    assert_eq!(
        t,
        vec!["docs/a.txt".to_string(), "docs/local.log".to_string()]
    );
    assert!(a.read("docs/local.log").is_none());
    b.run("folder_update", json!({ "id": "s", "include": [] }));
    assert!(b.sync(&a).ok);
    let t: Vec<String> = b.tree().into_iter().map(|x| x.0).collect();
    assert_eq!(
        t,
        vec![
            "docs/a.txt".to_string(),
            "docs/local.log".to_string(),
            "music/b.mp3".to_string()
        ]
    );
}

#[test]
fn pending_folder_offer_is_accepted_and_three_devices_relay() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    let c = Peer::new("C");
    pair(&a, &b);
    pair(&b, &c);
    a.write("plan.txt", b"version 1");
    a.share("team", &[&b]);
    let s = a.sync(&b);
    assert!(s.ok);
    let o = b.run("overview", json!({}));
    assert_eq!(o["pending_folders"][0]["id"], "team");
    assert_eq!(o["pending_folders"][0]["device"], a.id.as_str());
    b.run(
        "folder_accept",
        json!({ "id": "team", "device": a.id, "path": b.root.display().to_string() }),
    );
    assert!(b.run("overview", json!({}))["pending_folders"]
        .as_array()
        .unwrap()
        .is_empty());
    b.run(
        "folder_update",
        json!({ "id": "team", "shares": [{ "device": a.id }, { "device": c.id }] }),
    );
    c.share("team", &[&b]);
    assert!(a.sync(&b).ok);
    assert!(c.sync(&b).ok);
    assert_eq!(c.read("plan.txt").unwrap(), b"version 1");
    a.write("plan.txt", b"version 2 from A");
    assert!(b.sync(&a).ok);
    assert!(b.sync(&c).ok);
    assert_eq!(c.read("plan.txt").unwrap(), b"version 2 from A");
    assert_eq!(a.tree(), c.tree());
}

#[test]
fn bandwidth_limits_hold_the_measured_rate() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    a.write("blob.bin", &noise(3, 3 * 1024 * 1024));
    a.share("bw", &[&b]);
    b.share("bw", &[&a]);
    b.run("settings_save", json!({ "down_kib": 1024 }));
    let t = Instant::now();
    let s = b.sync(&a);
    let secs = t.elapsed().as_secs_f64();
    assert!(s.ok, "{s:?}");
    let rate = s.bytes_in as f64 / 1024.0 / secs;
    println!(
        "download limit 1024 KiB/s: {} bytes in {secs:.2} s = {rate:.0} KiB/s",
        s.bytes_in
    );
    assert!((1024.0 * 0.25..=1024.0 * 1.10).contains(&rate), "{rate}");

    b.run("settings_save", json!({ "down_kib": 0 }));
    a.run("settings_save", json!({ "up_kib": 512 }));
    a.write("blob2.bin", &noise(4, 1536 * 1024));
    let t = Instant::now();
    let s = b.sync(&a);
    let secs = t.elapsed().as_secs_f64();
    assert!(s.ok);
    let rate = s.bytes_in as f64 / 1024.0 / secs;
    println!(
        "upload limit 512 KiB/s: {} bytes in {secs:.2} s = {rate:.0} KiB/s",
        s.bytes_in
    );
    assert!((512.0 * 0.25..=512.0 * 1.10).contains(&rate), "{rate}");
    assert_eq!(a.tree(), b.tree());
}

#[test]
fn verify_reports_silent_corruption() {
    let a = Peer::new("A");
    a.write("data.bin", &noise(5, 300_000));
    a.run(
        "folder_add",
        json!({ "id": "v", "path": a.root.display().to_string() }),
    );
    a.run("scan", json!({ "folder": "v" }));
    let p = a.root.join("data.bin");
    let m = std::fs::metadata(&p).unwrap().modified().unwrap();
    let mut d = std::fs::read(&p).unwrap();
    d[1000] ^= 0xff;
    std::fs::write(&p, &d).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(m)
        .unwrap();
    let v = a.run("verify", json!({ "folder": "v" }));
    assert_eq!(v["ok"], 0);
    assert_eq!(v["mismatch"][0]["path"], "data.bin");
    assert_eq!(v["mismatch"][0]["modified"], false);
}

#[test]
fn input_validation() {
    let a = Peer::new("A");
    assert_eq!(
        a.err("device_add", json!({ "id": "nope" })),
        "bad_device_id"
    );
    assert_eq!(a.err("device_add", json!({ "id": a.id })), "own_device");
    assert_eq!(
        a.err("folder_add", json!({ "path": "relative/path" })),
        "not_absolute"
    );
    assert_eq!(a.err("nothing", json!({})), "unknown_command");
    a.run(
        "folder_add",
        json!({ "id": "one", "path": a.root.display().to_string() }),
    );
    let inner = a.root.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    assert_eq!(
        a.err("folder_add", json!({ "path": inner.display().to_string() })),
        "overlap"
    );
    assert_eq!(
        a.err("folder_update", json!({ "id": "one", "include": ["../x"] })),
        "bad_subfolder"
    );
    assert_eq!(
        a.err(
            "conflict_resolve",
            json!({ "folder": "one", "path": "a.txt", "keep": "original" })
        ),
        "not_conflict"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn names_differing_only_in_case_are_reported_on_a_case_insensitive_folder() {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    a.write("Readme.txt", b"first");
    a.write("readme.txt", b"second");
    a.share("i", &[&b]);
    b.share("i", &[&a]);
    std::fs::write(b.root.join(".opensync/FOLDER.JSON"), b"{}").unwrap();
    let s = b.sync(&a);
    let r = folder_report(&s, "i");
    assert_eq!(r.state, "incomplete");
    assert_eq!(r.failed.len(), 1, "{r:?}");
    assert_eq!(r.failed[0].path, "readme.txt");
    assert_eq!(r.failed[0].code, "case_clash");
    assert_eq!(b.read("Readme.txt").unwrap(), b"first");
    assert!(b.read("readme.txt").is_none());
    assert_eq!(a.tree().len(), 2, "nothing is deleted on the other side");
    std::fs::remove_file(b.root.join(".opensync/FOLDER.JSON")).unwrap();
    assert!(b.sync(&a).ok);
    assert_eq!(a.tree(), b.tree());
}
