#![cfg(feature = "fault-injection")]
mod common;
use common::*;
use opensync_core::fault;
use opensync_core::index::BLOCK;
use opensync_core::service::{Host, Mode};
use serde_json::json;
use std::path::Path;
use std::sync::Mutex;

static SERIAL: Mutex<()> = Mutex::new(());

fn visible_files_are_complete(a: &Peer, b_root: &Path) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir(b_root).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == ".opensync" {
            continue;
        }
        let got = std::fs::read(e.path()).unwrap();
        assert_eq!(Some(got), a.read(&name), "{name} is incomplete or wrong");
        n += 1;
    }
    n
}

#[test]
fn child() {
    let Ok(data) = std::env::var("OPENSYNC_CHILD_DATA") else {
        return;
    };
    fault::from_env();
    let h = Host::open(Path::new(&data), Mode::OneShot).unwrap();
    let peer = std::env::var("OPENSYNC_CHILD_PEER").unwrap();
    let r = h.run("sync", &json!({ "device": peer }));
    eprintln!("child finished without fault: {r:?}");
    std::process::exit(3);
}

fn run_child(data: &Path, peer: &str, spec: &str) -> std::process::ExitStatus {
    std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env("OPENSYNC_CHILD_DATA", data)
        .env("OPENSYNC_CHILD_PEER", peer)
        .env("OPENSYNC_FAULT", spec)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
}

fn setup(files: usize) -> (Peer, Peer, Vec<u8>) {
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    let big = noise(9, 16 * BLOCK + 999);
    a.write("a-big.bin", &big);
    for i in 0..files {
        a.write(
            &format!("small{i:02}.txt"),
            format!("small file {i}").as_bytes(),
        );
    }
    a.share("f", &[&b]);
    b.share("f", &[&a]);
    (a, b, big)
}

#[test]
fn interrupted_transfer_leaves_no_partial_file_and_resumes() {
    let _s = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (a, b, big) = setup(3);
    fault::arm_blocks(5, false);
    let s = b.sync(&a);
    fault::disarm();
    assert!(!s.ok);
    assert_eq!(s.error_code.as_deref(), Some("fault"), "{s:?}");
    assert!(
        b.read("a-big.bin").is_none(),
        "partial file visible under its real name"
    );
    assert_eq!(visible_files_are_complete(&a, &b.root), 0);
    let tmp: Vec<_> = std::fs::read_dir(b.root.join(".opensync/tmp"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(tmp.len(), 1);
    let s = b.sync(&a);
    assert!(s.ok, "{s:?}");
    let r = folder_report(&s, "f");
    assert_eq!(r.resumed, 6 * BLOCK as u64, "{r:?}");
    assert_eq!(r.bytes_in, (big.len() - 6 * BLOCK) as u64 + 3 * 12);
    assert_eq!(b.read("a-big.bin").unwrap(), big);
    assert_eq!(a.tree(), b.tree());
    assert_eq!(
        std::fs::read_dir(b.root.join(".opensync/tmp"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn killed_process_during_block_transfer_recovers() {
    let _s = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (a, b, big) = setup(2);
    let Peer {
        dir: bdir,
        data: bdata,
        root: broot,
        host: bhost,
        ..
    } = b;
    drop(bhost);
    let st = run_child(&bdata, &a.id, "blocks=7:abort");
    assert!(
        !st.success() && st.code() != Some(3),
        "child must be killed by the fault: {st:?}"
    );
    assert_eq!(visible_files_are_complete(&a, &broot), 0);
    let h = Host::open(&bdata, Mode::Service).unwrap();
    let v = h.run("sync", &json!({ "device": a.id })).unwrap();
    assert_eq!(v[0]["ok"], true, "{v}");
    assert_eq!(
        v[0]["folders"][0]["resumed"].as_u64().unwrap(),
        8 * BLOCK as u64
    );
    assert_eq!(std::fs::read(broot.join("a-big.bin")).unwrap(), big);
    assert_eq!(visible_files_are_complete(&a, &broot), 3);
    drop(bdir);
}

#[test]
fn killed_process_after_files_replays_journal_without_new_versions() {
    let _s = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (a, b, _) = setup(10);
    let Peer {
        dir: bdir,
        data: bdata,
        root: broot,
        host: bhost,
        ..
    } = b;
    drop(bhost);
    let st = run_child(&bdata, &a.id, "files=3:abort");
    assert!(!st.success() && st.code() != Some(3), "{st:?}");
    assert_eq!(visible_files_are_complete(&a, &broot), 4);
    let journal = std::fs::read_to_string(broot.join(".opensync/journal.jsonl")).unwrap();
    assert_eq!(journal.lines().count(), 4);
    let h = Host::open(&bdata, Mode::Service).unwrap();
    let addr = h.listen("127.0.0.1:0".parse().unwrap()).unwrap();
    a.run(
        "device_update",
        json!({ "id": h.node.id(), "address": addr.to_string() }),
    );
    let v = h.run("sync", &json!({ "device": a.id })).unwrap();
    assert_eq!(v[0]["ok"], true, "{v}");
    assert_eq!(v[0]["files_in"], 7, "{v}");
    assert!(!broot.join(".opensync/journal.jsonl").exists());
    let back = a.run("sync", json!({ "device": h.node.id() }));
    assert_eq!(back[0]["ok"], true, "{back}");
    assert_eq!(back[0]["files_in"], 0, "no spurious new versions: {back}");
    assert_eq!(back[0]["folders"][0]["needed"], 0, "{back}");
    assert_eq!(visible_files_are_complete(&a, &broot), 11);
    drop(bdir);
}

#[test]
fn a_folder_that_cannot_be_watched_uses_the_interval() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let a = Peer::new("A");
    let b = Peer::new("B");
    pair(&a, &b);
    a.share("f", &[&b]);
    b.share("f", &[&a]);
    a.run("settings_save", json!({ "interval_secs": 5 }));
    fault::arm_watch(true);
    a.host.node.start_background();
    wait_until("watch failed", || a.folder("f")["watch"] == "limit");
    assert!(!a.folder("f")["watch_error"].as_str().unwrap().is_empty());
    std::thread::sleep(std::time::Duration::from_secs(4));
    a.write("slow.txt", b"found by the interval");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while b.read("slow.txt").is_none() {
        assert!(std::time::Instant::now() < end, "the interval did not run");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    fault::arm_watch(false);
    a.host.node.stop();
}
