mod common;
use common::*;
use openindex_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct T {
    root: PathBuf,
    host: Host,
    _dir: tempfile::TempDir,
}

impl Drop for T {
    fn drop(&mut self) {
        self.host.stop_watching();
        self.host.wait_idle(Duration::from_secs(10));
    }
}

fn setup(data: &str) -> T {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let root = base.join("docs");
    write(&root.join("a.txt"), "The roof repair is planned.\n");
    let host = Host::system(base.join(data), Wait::Background);
    T {
        root,
        host,
        _dir: dir,
    }
}

impl T {
    fn run(&self, cmd: &str, args: Value) -> Value {
        self.host
            .run(cmd, &args)
            .unwrap_or_else(|e| panic!("{cmd}: {}", e.to_json()))
    }
    fn hits(&self, q: &str) -> i64 {
        self.run("search", json!({ "q": q, "mode": "keyword" }))["total_docs"]
            .as_i64()
            .unwrap()
    }
    fn runs(&self) -> i64 {
        self.run("index_status", json!({}))["run"]
            .as_i64()
            .unwrap_or(0)
    }
}

fn within(what: &str, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(40);
    while !f() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_watched_folder_is_indexed_soon_after_a_change() {
    let t = setup("data");
    let f = t.run("add_folder", json!({ "path": t.root }));
    assert_eq!(f["watch"], false);
    t.host.start_watching();
    write(&t.root.join("b.txt"), "Before the switch\n");
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(t.runs(), 0, "off by default");
    assert_eq!(t.run("folders", json!({}))[0]["watch_state"], Value::Null);

    t.run("update_folder", json!({ "id": 1, "watch": true }));
    within("watched", || {
        t.run("folders", json!({}))[0]["watch_state"] == "active"
    });
    within("first run", || t.hits("roof") == 1 && t.hits("switch") == 1);
    assert_eq!(t.run("index_status", json!({}))["auto"], true);

    let sub = t.root.join("new/sub");
    write(&sub.join("c.txt"), "quasarfluff order\n");
    within("new folder", || t.hits("quasarfluff") == 1);
    write(&sub.join("c.txt"), "zebracorn order\n");
    within("changed", || t.hits("zebracorn") == 1);
    assert_eq!(t.hits("quasarfluff"), 0);
    std::fs::remove_file(t.root.join("b.txt")).unwrap();
    within("deleted", || t.hits("switch") == 0);

    t.run("update_folder", json!({ "id": 1 }));
    assert_eq!(t.run("folders", json!({}))[0]["watch"], true, "kept");
    t.run("update_folder", json!({ "id": 1, "watch": false }));
    within("off", || {
        t.run("folders", json!({}))[0]["watch_state"].is_null()
    });
    t.host.wait_idle(Duration::from_secs(10));
    std::thread::sleep(Duration::from_secs(1));
    let n = t.runs();
    write(&t.root.join("d.txt"), "Too late\n");
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(t.runs(), n);
}

#[test]
fn an_index_inside_the_watched_folder_does_not_trigger_itself() {
    let t = setup("docs/index");
    t.run("add_folder", json!({ "path": t.root, "watch": true }));
    t.host.start_watching();
    within("first run", || t.hits("roof") == 1);
    t.host.wait_idle(Duration::from_secs(10));
    let n = t.runs();
    write(&t.root.join("tool.bin"), "not a document");
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(t.runs(), n);
}

#[test]
fn an_empty_mount_point_does_not_empty_the_index_by_itself() {
    let t = setup("data");
    t.run("add_folder", json!({ "path": t.root, "watch": true }));
    t.host.start_watching();
    within("first run", || t.hits("roof") == 1);
    t.host.wait_idle(Duration::from_secs(10));
    let n = t.runs();
    std::fs::remove_file(t.root.join("a.txt")).unwrap();
    within("next run", || t.runs() > n);
    t.host.wait_idle(Duration::from_secs(10));
    assert_eq!(t.hits("roof"), 1);
    let s = t.run("index_status", json!({}));
    assert!(s["folder_errors"][0]["detail"]
        .as_str()
        .unwrap()
        .contains("empty"));
    t.run("index_start", json!({}));
    within("by hand", || t.hits("roof") == 0);
}

#[test]
fn a_watched_folder_can_be_removed_while_it_is_followed() {
    let t = setup("data");
    t.run("add_folder", json!({ "path": t.root, "watch": true }));
    t.host.start_watching();
    within("first run", || t.hits("roof") == 1);
    write(&t.root.join("e.txt"), "Late change\n");
    std::thread::sleep(Duration::from_millis(2900));
    t.run("remove_folder", json!({ "id": 1 }));
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(t.run("folders", json!({})), json!([]));
    assert_eq!(t.hits("roof"), 0);
    assert!(t.root.join("a.txt").exists());
}
