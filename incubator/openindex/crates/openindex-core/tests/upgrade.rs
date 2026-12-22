mod common;
use common::*;
use openindex_core::service::{Host, Wait};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::Path;

const V1: &[u8] = include_bytes!("data/index-v1.sqlite");
const NOTES: &str = "The roof repair is planned for March.\n";
const LETTER: &str = "{\\rtf1\\ansi Der Mietvertrag endet im Juni.\\par}";

fn documents(root: &Path) {
    write(&root.join("notes.txt"), NOTES);
    write(&root.join("letter.rtf"), LETTER);
    pptx_notes(
        &root.join("deck.pptx"),
        &[&["Kickoff"], &["Risks"]],
        &[(2, "Ask the quasarfluff supplier")],
    );
}

#[test]
#[ignore = "writes the documents for a new fixture"]
fn write_fixture_documents() {
    documents(Path::new(&std::env::var("FIXTURE_DOCS").unwrap()));
}

fn old_index(root: &Path, data: &Path) {
    documents(root);
    std::fs::create_dir_all(data).unwrap();
    std::fs::write(data.join("index.sqlite"), V1).unwrap();
    let c = Connection::open(data.join("index.sqlite")).unwrap();
    c.execute("UPDATE folders SET path=?1", [root.to_string_lossy()])
        .unwrap();
    for rel in ["notes.txt", "letter.rtf", "deck.pptx"] {
        let p = root.join(rel);
        let m = std::fs::metadata(&p).unwrap();
        let mtime = m
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let n = c
            .execute(
                "UPDATE docs SET path=?1, size=?2, mtime=?3 WHERE rel=?4",
                params![p.to_string_lossy(), m.len() as i64, mtime, rel],
            )
            .unwrap();
        assert_eq!(n, 1, "{rel}");
    }
}

fn count(h: &Host, q: &str) -> i64 {
    h.run("search", &json!({ "q": q, "mode": "keyword" }))
        .unwrap()["total_docs"]
        .as_i64()
        .unwrap()
}

#[test]
fn an_index_from_version_1_opens_and_only_upgraded_formats_are_read_again() {
    let d = tempfile::tempdir().unwrap();
    let (root, data) = (d.path().join("docs"), d.path().join("data"));
    old_index(&root, &data);
    {
        let c = Connection::open(data.join("index.sqlite")).unwrap();
        let v: String = c
            .query_row("SELECT value FROM meta WHERE key='schema'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(v, "1");
        assert!(c.prepare("SELECT extractor FROM docs").is_err());
        assert!(c.prepare("SELECT watch FROM folders").is_err());
    }
    let h = Host::system(data.clone(), Wait::Foreground);
    let f = h.run("folders", &json!({})).unwrap();
    assert_eq!(f[0]["watch"], false);
    assert_eq!(f[0]["counts"]["indexed"], 2);
    assert_eq!(count(&h, "roof"), 1);
    assert_eq!(count(&h, "quasarfluff"), 0);
    assert_eq!(count(&h, "Mietvertrag"), 0);

    let p: Value = h.run("index_start", &json!({})).unwrap();
    assert_eq!(p["state"], "finished", "{p}");
    assert_eq!((&p["updated"], &p["unchanged"]), (&json!(2), &json!(1)));
    assert_eq!(count(&h, "roof"), 1);
    assert_eq!(count(&h, "quasarfluff"), 1);
    assert_eq!(count(&h, "Mietvertrag"), 1);

    let p = h.run("index_start", &json!({})).unwrap();
    assert_eq!((&p["updated"], &p["unchanged"]), (&json!(0), &json!(3)));
    let c = Connection::open(data.join("index.sqlite")).unwrap();
    let ok: String = c
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ok, "ok");
}

#[test]
fn a_moved_file_of_an_upgraded_format_is_read_again() {
    let d = tempfile::tempdir().unwrap();
    let (root, data) = (d.path().join("docs"), d.path().join("data"));
    old_index(&root, &data);
    std::fs::rename(root.join("deck.pptx"), root.join("deck-2.pptx")).unwrap();
    std::fs::rename(root.join("notes.txt"), root.join("notes-2.txt")).unwrap();
    let h = Host::system(data, Wait::Foreground);
    let p = h.run("index_start", &json!({})).unwrap();
    assert_eq!((&p["renamed"], &p["added"]), (&json!(1), &json!(1)), "{p}");
    assert_eq!(count(&h, "quasarfluff"), 1);
    assert_eq!(count(&h, "roof"), 1);
}

#[test]
fn several_processes_can_open_an_old_index_at_once() {
    let d = tempfile::tempdir().unwrap();
    let (root, data) = (d.path().join("docs"), d.path().join("data"));
    old_index(&root, &data);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                let h = Host::system(data.clone(), Wait::Foreground);
                assert_eq!(count(&h, "roof"), 1);
            });
        }
    });
}

#[test]
fn an_index_from_a_newer_version_is_left_alone() {
    let d = tempfile::tempdir().unwrap();
    let h = Host::system(d.path().to_path_buf(), Wait::Foreground);
    h.run("info", &json!({})).unwrap();
    let c = Connection::open(d.path().join("index.sqlite")).unwrap();
    c.execute("UPDATE meta SET value='3' WHERE key='schema'", [])
        .unwrap();
    assert_eq!(h.run("info", &json!({})).unwrap_err().code, "index_newer");
}
