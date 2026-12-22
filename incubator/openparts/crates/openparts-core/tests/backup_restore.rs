mod common;

use common::*;
use openparts_core::{backup, db, stock};
use std::fs;
use std::io::{Seek, SeekFrom, Write};

fn fill(f: &mut Fx, n: i64) {
    for i in 0..n {
        let id = openparts_core::catalog::save_article(
            &mut f.c,
            &serde_json::json!({ "number": format!("BULK-{i:04}"), "name": format!("Bulk article {i} with a longer description to fill pages"), "notes": "x".repeat(200) }),
        )
        .unwrap()
        .id;
        f.mv(receipt(id, 1_000 + i, f.shelf)).unwrap();
    }
}

#[test]
fn backup_is_verified_and_never_overwrites() {
    let mut f = fx();
    fill(&mut f, 20);
    let dir = f.dir.path().join("backups");
    fs::create_dir(&dir).unwrap();
    let a = backup::backup(&f.c, &f.data(), &dir).unwrap();
    let b = backup::backup(&f.c, &f.data(), &dir).unwrap();
    assert_ne!(a.path, b.path);
    assert_eq!((a.articles, a.movements, a.locations), (22, 20, 2));
    assert!(backup::check(std::path::Path::new(&a.path)).is_ok());
    let names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(
        names.len(),
        2,
        "no partial or journal files left: {names:?}"
    );
    assert_eq!(
        backup::backup(&f.c, &f.data(), &f.dir.path().join("missing"))
            .unwrap_err()
            .code,
        "folder"
    );
}

#[test]
fn restore_replaces_the_data_after_verification_and_keeps_a_safety_copy() {
    let mut f = fx();
    fill(&mut f, 5);
    let dir = f.dir.path().join("b");
    fs::create_dir(&dir).unwrap();
    let saved = backup::backup(&f.c, &f.data(), &dir).unwrap();
    let state = f.snapshot();
    fill_more(&mut f);
    assert_ne!(f.snapshot(), state);
    f.c = rusqlite::Connection::open_in_memory().unwrap();
    let r = backup::restore(&f.data(), std::path::Path::new(&saved.path)).unwrap();
    assert_eq!((r.articles, r.movements), (7, 5));
    f.c = f.conn();
    assert_eq!(f.snapshot(), state);
    f.assert_journal_ok();
    let safety = backup::check(std::path::Path::new(&r.safety_copy)).unwrap();
    assert_eq!((safety.articles, safety.movements), (8, 6));
    assert!(r.safety_copy.contains("backups"));
    f.mv(receipt(f.a, 1_000, f.shelf)).unwrap();
    let leftovers: Vec<_> = fs::read_dir(f.data())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.contains("restore"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

fn fill_more(f: &mut Fx) {
    let id = openparts_core::catalog::save_article(
        &mut f.c,
        &serde_json::json!({ "number": "LATE", "name": "Added after the backup" }),
    )
    .unwrap()
    .id;
    f.mv(receipt(id, 3_000, f.van)).unwrap();
}

fn refused(f: &mut Fx, file: &std::path::Path, code: &str) {
    let before = f.snapshot();
    let e = backup::restore(&f.data(), file).unwrap_err();
    assert_eq!(e.code, code, "{e}");
    f.c = f.conn();
    assert_eq!(
        f.snapshot(),
        before,
        "live data unchanged after a refused restore ({code})"
    );
    assert!(!fs::read_dir(f.data()).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains("restore")));
}

#[test]
fn restore_refuses_damaged_and_foreign_files() {
    let mut f = fx();
    fill(&mut f, 60);
    let dir = f.dir.path().join("b");
    fs::create_dir(&dir).unwrap();
    let good = backup::backup(&f.c, &f.data(), &dir).unwrap();
    fill_more(&mut f);

    let random = dir.join("random.sqlite");
    fs::write(
        &random,
        (0..20_000u32)
            .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    refused(&mut f, &random, "not_database");

    let empty = dir.join("empty.sqlite");
    fs::write(&empty, b"").unwrap();
    refused(&mut f, &empty, "not_openparts");

    let foreign = dir.join("foreign.sqlite");
    rusqlite::Connection::open(&foreign)
        .unwrap()
        .execute_batch("CREATE TABLE t (x); INSERT INTO t VALUES (1);")
        .unwrap();
    refused(&mut f, &foreign, "not_openparts");

    let corrupt = dir.join("corrupt.sqlite");
    fs::copy(&good.path, &corrupt).unwrap();
    let len = fs::metadata(&corrupt).unwrap().len();
    assert!(len >= 4096 * 8, "{len}");
    let mut h = fs::OpenOptions::new().write(true).open(&corrupt).unwrap();
    for page in [3u64, 5, 7] {
        h.seek(SeekFrom::Start(page * 4096 + 8)).unwrap();
        h.write_all(&[0xA5; 600]).unwrap();
    }
    drop(h);
    refused(&mut f, &corrupt, "integrity");

    let tampered = dir.join("tampered.sqlite");
    fs::copy(&good.path, &tampered).unwrap();
    assert_eq!(
        rusqlite::Connection::open(&tampered)
            .unwrap()
            .execute("UPDATE stock SET qty = qty + 5 WHERE article_id = 3", [])
            .unwrap(),
        1
    );
    refused(&mut f, &tampered, "journal_mismatch");

    let newer = dir.join("newer.sqlite");
    fs::copy(&good.path, &newer).unwrap();
    rusqlite::Connection::open(&newer)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    refused(&mut f, &newer, "newer_schema");

    let live = db::path(&f.data());
    refused(&mut f, &live, "same_file");
    refused(&mut f, &dir, "not_a_file");
    refused(&mut f, &dir.join("missing.sqlite"), "io");

    let r = backup::restore(&f.data(), std::path::Path::new(&good.path)).unwrap();
    assert_eq!(r.articles, 62);
    f.c = f.conn();
    assert!(stock::verify(&f.c).unwrap().ok);
    assert!(db::integrity(&f.c).unwrap().is_empty());
}
