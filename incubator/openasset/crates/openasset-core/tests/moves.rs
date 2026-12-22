mod common;

use common::*;
use openasset_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn call(h: &Host, cmd: &str, args: Value) -> Value {
    h.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
}

fn all(h: &Host) -> Vec<Value> {
    call(
        h,
        "search",
        json!({ "query": { "status": "all", "limit": 1000 } }),
    )["items"]
        .as_array()
        .unwrap()
        .clone()
}

fn at(h: &Host, p: &Path) -> Value {
    let end = std::fs::canonicalize(p.parent().unwrap())
        .map(|d| d.join(p.file_name().unwrap()))
        .unwrap_or(p.to_path_buf())
        .display()
        .to_string();
    let end = end.trim_start_matches(r"\\?\");
    all(h)
        .into_iter()
        .find(|a| a["path"] == end)
        .unwrap_or_else(|| panic!("no {end}"))
}

struct World {
    d: tempfile::TempDir,
    h: Host,
    ids: [i64; 2],
}

impl World {
    fn p(&self, rel: &str) -> PathBuf {
        rel.split('/')
            .fold(self.d.path().to_path_buf(), |p, x| p.join(x))
    }
    fn mv(&self, a: &str, b: &str) {
        std::fs::create_dir_all(self.p(b).parent().unwrap()).unwrap();
        std::fs::rename(self.p(a), self.p(b)).unwrap();
    }
    fn png(&self, rel: &str, seed: u8) {
        write(
            &self.p(rel),
            &encode(&gradient(40, 30, seed), image::ImageFormat::Png),
        );
    }
    fn scan(&self) -> Value {
        call(&self.h, "scan_start", json!({}))["progress"].clone()
    }
    fn scan_one(&self, i: usize) -> Value {
        call(&self.h, "scan_start", json!({ "library_id": self.ids[i] }))["progress"].clone()
    }
    fn label(&self, rel: &str) -> i64 {
        let id = at(&self.h, &self.p(rel))["id"].as_i64().unwrap();
        call(
            &self.h,
            "set_tags",
            json!({ "ids": [id], "add": ["hero", "sky"] }),
        );
        call(&self.h, "set_rating", json!({ "ids": [id], "rating": 4 }));
        call(
            &self.h,
            "set_licence",
            json!({ "id": id, "licence": "CC0-1.0", "source_url": "https://example.org/a", "attribution": "Me" }),
        );
        for (k, n) in [("collection", "Best"), ("project", "Jam")] {
            call(
                &self.h,
                "create_group",
                json!({ "kind": k, "name": n, "ids": [id] }),
            );
        }
        id
    }
    fn assert_label(&self, id: i64, rel: &str) {
        let d = call(&self.h, "asset", json!({ "id": id }));
        assert_eq!(d["asset"], at(&self.h, &self.p(rel)));
        assert_eq!(d["asset"]["status"], "ok");
        assert_eq!(d["asset"]["tags"], json!(["hero", "sky"]));
        assert_eq!(d["asset"]["rating"], 4);
        assert_eq!(
            (&d["licence"], &d["source_url"], &d["attribution"]),
            (
                &json!("CC0-1.0"),
                &json!("https://example.org/a"),
                &json!("Me")
            )
        );
        assert_eq!(d["collections"][0]["name"], "Best");
        assert_eq!(d["projects"][0]["name"], "Jam");
        let name = rel.rsplit('/').next().unwrap();
        let q = call(
            &self.h,
            "search",
            json!({ "query": { "q": format!("{} hero", name.split('.').next().unwrap()) } }),
        );
        assert_eq!(q["total"], 1, "search index follows the file");
    }
    fn open(&self) -> Vec<(String, usize)> {
        call(&self.h, "moved", json!({}))["open"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| {
                (
                    o["reason"].as_str().unwrap().to_string(),
                    o["present"].as_array().unwrap().len(),
                )
            })
            .collect()
    }
}

fn world(files: &[(&str, u8)], b_first: bool) -> World {
    let d = tempfile::tempdir().unwrap();
    let mut w = World {
        h: Host::new(d.path().join("data"), Wait::Foreground),
        d,
        ids: [0, 0],
    };
    for (f, s) in files {
        w.png(f, *s);
    }
    let names = if b_first { ["z", "b"] } else { ["a", "b"] };
    for (i, n) in names.iter().enumerate() {
        std::fs::create_dir_all(w.p(n)).unwrap();
        w.ids[i] = call(
            &w.h,
            "add_library",
            json!({ "path": w.p(n).display().to_string() }),
        )["id"]
            .as_i64()
            .unwrap();
    }
    w.scan();
    w
}

#[test]
fn renamed_and_moved_files_keep_everything() {
    let w = world(&[("a/one.png", 1), ("a/two.png", 2)], false);
    let id = w.label("a/one.png");
    let before = snapshot(&w.p("a"));
    w.mv("a/one.png", "a/deep/er/renamed.png");
    let p = w.scan();
    assert_eq!(
        (&p["moved"], &p["new"], &p["missing"], &p["unchanged"]),
        (&json!(1), &json!(0), &json!(0), &json!(1)),
        "{p}"
    );
    w.assert_label(id, "a/deep/er/renamed.png");
    assert_eq!(all(&w.h).len(), 2);
    let m = call(&w.h, "moved", json!({}));
    assert_eq!(
        (&m["total"], m["recent"].as_array().unwrap().len()),
        (&json!(0), 1)
    );
    assert_eq!(m["recent"][0]["auto"], true);
    assert_eq!(m["recent"][0]["asset_id"], id);
    let hashes = |s: &std::collections::BTreeMap<String, (String, std::time::SystemTime)>| {
        let mut v: Vec<_> = s.values().cloned().collect();
        v.sort();
        v
    };
    assert_eq!(hashes(&before), hashes(&snapshot(&w.p("a"))));
    let p = w.scan();
    assert_eq!((&p["moved"], &p["unchanged"]), (&json!(0), &json!(2)));
    w.mv("a/deep/er/renamed.png", "a/one.png");
    assert_eq!(w.scan()["moved"], 1);
    w.assert_label(id, "a/one.png");
}

#[test]
fn moves_between_libraries_work_in_any_order() {
    for b_first in [false, true] {
        let from = if b_first { "z" } else { "a" };
        for way in 0..3 {
            let w = world(&[(&format!("{from}/one.png"), 1), ("b/x.png", 9)], b_first);
            let id = w.label(&format!("{from}/one.png"));
            w.mv(&format!("{from}/one.png"), "b/sub/new.png");
            let moved = match way {
                0 => w.scan(),
                1 => {
                    assert_eq!(w.scan_one(0)["missing"], 1);
                    w.scan_one(1)
                }
                _ => {
                    assert_eq!(w.scan_one(1)["new"], 1);
                    w.scan_one(0)
                }
            };
            assert_eq!(moved["moved"], 1, "{b_first} {way} {moved}");
            assert_eq!(
                (&moved["new"], &moved["missing"]),
                (&json!(0), &json!(0)),
                "{moved}"
            );
            w.assert_label(id, "b/sub/new.png");
            assert_eq!(at(&w.h, &w.p("b/sub/new.png"))["library_id"], w.ids[1]);
            assert_eq!(w.scan()["unchanged"], 2);
        }
    }
}

#[test]
fn a_deleted_duplicate_is_not_a_move_in_any_order() {
    for b_first in [false, true] {
        let from = if b_first { "z" } else { "a" };
        let one = format!("{from}/one.png");
        let w = world(&[(&one, 1)], b_first);
        w.label(&one);
        w.png("b/copy.png", 1);
        w.scan();
        std::fs::remove_file(w.p(&one)).unwrap();
        let p = w.scan();
        assert_eq!((&p["moved"], &p["missing"]), (&json!(0), &json!(1)), "{p}");
        assert_eq!(w.open(), vec![("known".to_string(), 1)]);
        assert_eq!(at(&w.h, &w.p("b/copy.png"))["tags"], json!([]));
        assert_eq!(call(&w.h, "summary", json!({}))["moved"], 1);
    }
}

#[test]
fn ambiguous_moves_wait_for_the_user() {
    let w = world(&[("a/one.png", 1), ("a/keep.png", 2)], false);
    let id = w.label("a/one.png");
    w.png("a/first.png", 1);
    w.mv("a/one.png", "b/second.png");
    let p = w.scan();
    assert_eq!(
        (&p["moved"], &p["new"], &p["missing"]),
        (&json!(0), &json!(2), &json!(1))
    );
    assert_eq!(w.open(), vec![("several".to_string(), 2)]);
    let other = at(&w.h, &w.p("a/keep.png"))["id"].clone();
    let second = at(&w.h, &w.p("b/second.png"))["id"].clone();
    let code = |a: Value, b: Value| {
        w.h.run("same_file", &json!({ "missing": a, "present": b }))
            .unwrap_err()
            .code
    };
    assert_eq!(code(json!(id), other), "other_content");
    assert_eq!(code(second.clone(), json!(id)), "not_a_move");
    assert_eq!(code(json!(id), json!(9999)), "not_found");
    call(
        &w.h,
        "set_tags",
        json!({ "ids": [second], "add": ["extra"] }),
    );
    call(&w.h, "set_rating", json!({ "ids": [second], "rating": 1 }));
    call(
        &w.h,
        "same_file",
        json!({ "missing": id, "present": second }),
    );
    let d = call(&w.h, "asset", json!({ "id": id }));
    assert_eq!(d["asset"]["tags"], json!(["extra", "hero", "sky"]));
    assert_eq!(
        (&d["asset"]["rating"], &d["licence"]),
        (&json!(4), &json!("CC0-1.0"))
    );
    assert_eq!(d["asset"]["name"], "second.png");
    assert!(w.open().is_empty());
    assert_eq!(call(&w.h, "moved", json!({}))["recent"][0]["auto"], false);
    let p = w.scan();
    assert_eq!(
        (&p["unchanged"], &p["moved"], &p["missing"]),
        (&json!(3), &json!(0), &json!(0))
    );
}

#[test]
fn two_missing_copies_and_own_edits_are_ambiguous() {
    let w = world(&[("a/one.png", 1), ("a/twin.png", 1)], false);
    w.mv("a/one.png", "b/one.png");
    std::fs::remove_file(w.p("a/twin.png")).unwrap();
    assert_eq!(w.scan()["moved"], 0);
    assert_eq!(
        w.open(),
        vec![("several".to_string(), 1), ("several".to_string(), 1)]
    );

    let w = world(&[("a/one.png", 1)], false);
    w.label("a/one.png");
    w.mv("a/one.png", "b/one.png");
    w.scan_one(1);
    let new = at(&w.h, &w.p("b/one.png"))["id"].clone();
    call(&w.h, "set_rating", json!({ "ids": [new], "rating": 2 }));
    assert_eq!(w.scan_one(0)["moved"], 0);
    assert_eq!(w.open(), vec![("edits".to_string(), 1)]);
}

#[test]
fn an_edited_or_empty_file_is_never_joined() {
    let w = world(&[("a/one.png", 1)], false);
    w.label("a/one.png");
    write(&w.p("a/empty.mp3"), b"");
    w.scan();
    std::fs::remove_file(w.p("a/one.png")).unwrap();
    w.png("a/other.png", 7);
    w.mv("a/empty.mp3", "a/empty2.mp3");
    let p = w.scan();
    assert_eq!((&p["moved"], &p["missing"]), (&json!(0), &json!(2)), "{p}");
    assert_eq!(w.open(), vec![("unsure".to_string(), 1)]);
}

#[test]
fn unplugged_library_is_not_a_move() {
    let w = world(&[("a/one.png", 1)], false);
    w.label("a/one.png");
    w.png("b/backup.png", 1);
    std::fs::rename(w.p("a"), w.p("away")).unwrap();
    assert_eq!(w.scan()["moved"], 0);
    std::fs::rename(w.p("away"), w.p("a")).unwrap();
    assert_eq!(w.scan()["moved"], 0);
    assert_eq!(at(&w.h, &w.p("a/one.png"))["rating"], 4);
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_tree(&p, &q);
        } else {
            std::fs::write(&q, std::fs::read(&p).unwrap()).unwrap();
        }
    }
}

#[test]
fn a_catalogue_of_version_1_is_upgraded_without_losses() {
    let d = tempfile::tempdir().unwrap();
    let old = Path::new(FIXTURES).join("v1");
    copy_tree(&old.join("lib"), &d.path().join("lib"));
    let root = std::fs::canonicalize(d.path().join("lib")).unwrap();
    let root = PathBuf::from(root.display().to_string().trim_start_matches(r"\\?\"));
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("openasset.db"),
        std::fs::read(old.join("openasset.db")).unwrap(),
    )
    .unwrap();
    {
        let c = rusqlite::Connection::open(data.join("openasset.db")).unwrap();
        let v: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 1);
        c.execute("UPDATE libraries SET path=?1", [root.display().to_string()])
            .unwrap();
        for id in 1..=4 {
            let rel: String = c
                .query_row("SELECT rel FROM assets WHERE id=?1", [id], |r| r.get(0))
                .unwrap();
            let p = rel.split('/').fold(root.clone(), |p, x| p.join(x));
            let m = std::fs::metadata(&p).map_or(0, |m| openasset_core::mtime_ms(&m));
            c.execute(
                "UPDATE assets SET path=?2, mtime=?3 WHERE id=?1",
                rusqlite::params![id, p.display().to_string(), m],
            )
            .unwrap();
        }
    }
    let hs: Vec<_> = (0..4)
        .map(|_| {
            let p = data.join("openasset.db");
            std::thread::spawn(move || {
                openasset_core::db::open(&p)
                    .map(|_| ())
                    .map_err(|e| e.message)
            })
        })
        .collect();
    for h in hs {
        assert_eq!(h.join().unwrap(), Ok(()));
    }
    let h = Host::new(data.clone(), Wait::Foreground);
    let sky = call(&h, "asset", json!({ "id": 3 }));
    assert_eq!(sky["asset"]["tags"], json!(["hero", "sky"]));
    assert_eq!(
        (&sky["asset"]["rating"], &sky["licence"]),
        (&json!(4), &json!("CC-BY-4.0"))
    );
    assert_eq!(sky["colors"], json!([]));
    assert_eq!(
        call(&h, "similar_to", json!({ "id": 3 }))["state"],
        "pending"
    );
    std::fs::rename(
        root.join("photos").join("sky.png"),
        root.join("trees").join("blue.png"),
    )
    .unwrap();
    let p = call(&h, "scan_start", json!({}))["progress"].clone();
    assert_eq!(
        (&p["state"], &p["moved"], &p["new"], &p["unchanged"]),
        (&json!("done"), &json!(1), &json!(0), &json!(2)),
        "{p}"
    );
    let sky = call(&h, "asset", json!({ "id": 3 }));
    assert_eq!(sky["asset"]["rel"], "trees/blue.png");
    assert_eq!(sky["asset"]["tags"], json!(["hero", "sky"]));
    assert_eq!(sky["asset"]["rating"], 4);
    assert_eq!(sky["attribution"], "Synthetic");
    assert_eq!(sky["collections"][0]["name"], "Heroes");
    assert_eq!(sky["projects"][0]["name"], "Jam");
    assert_eq!(sky["colors"][0]["name"], "blue");
    assert_eq!(call(&h, "similar_to", json!({ "id": 3 }))["state"], "ok");
    assert_eq!(call(&h, "similar_to", json!({ "id": 1 }))["state"], "plain");
    let m = call(&h, "moved", json!({}));
    assert_eq!(
        (&m["total"], &m["open"][0]["reason"]),
        (&json!(1), &json!("known"))
    );
    let (gone, here) = (&m["open"][0]["missing"], &m["open"][0]["present"][0]);
    assert_eq!(
        (&gone["tags"], &here["rel"]),
        (&json!(["oak"]), &json!("trees/tree.png"))
    );
    call(
        &h,
        "same_file",
        json!({ "missing": gone["id"], "present": here["id"] }),
    );
    let tree = call(&h, "asset", json!({ "id": gone["id"] }));
    assert_eq!(
        (&tree["asset"]["rel"], &tree["asset"]["rating"]),
        (&json!("trees/tree.png"), &json!(5))
    );
    assert_eq!(
        call(&h, "scan_start", json!({}))["last"][0]["hashed_bytes"],
        0
    );
    let c = rusqlite::Connection::open(data.join("openasset.db")).unwrap();
    let ok: String = c
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    let v: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!((ok.as_str(), v), ("ok", 2));
}
