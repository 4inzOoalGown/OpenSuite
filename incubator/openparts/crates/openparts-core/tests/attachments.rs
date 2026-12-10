mod common;

use common::*;
use openparts_core::attachments::{self, sha256_bytes};
use openparts_core::{backup, db, service};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn source(f: &Fx, name: &str, bytes: &[u8]) -> PathBuf {
    let d = f.dir.path().join("originals");
    fs::create_dir_all(&d).unwrap();
    let p = d.join(name);
    fs::write(&p, bytes).unwrap();
    p
}

fn png() -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.extend((0..5000u32).map(|i| (i * 7 % 251) as u8));
    v
}

#[test]
fn attachments_are_copied_hashed_and_originals_untouched() {
    let mut f = fx();
    let pdf = b"%PDF-1.4 synthetic datasheet".repeat(400);
    let src = source(&f, "Datasheet M8 bolt.pdf", &pdf);
    let data = f.data();
    let photo = source(&f, "photo.png", &png());
    let folder = f.dir.path().join("originals");
    let nope = f.dir.path().join("nope.pdf");
    let before = fs::metadata(&src).unwrap().modified().unwrap();
    let a = attachments::add(&mut f.c, &data, f.a, &src, None, "DIN 933").unwrap();
    assert_eq!(
        (a.kind.as_str(), a.name.as_str()),
        ("datasheet", "Datasheet M8 bolt.pdf")
    );
    assert_eq!(a.sha256, sha256_bytes(&pdf));
    assert_eq!(a.sha256.len(), 64);
    assert_eq!(a.size as usize, pdf.len());
    assert!(
        a.stored.starts_with(&format!("a{}-Datasheet_M8_bolt", f.a)) && a.stored.ends_with(".pdf"),
        "{}",
        a.stored
    );
    let copy = attachments::path(&f.c, &f.data(), a.id).unwrap();
    assert!(copy.starts_with(f.data().join("attachments")));
    assert_eq!(fs::read(&copy).unwrap(), pdf);
    assert_eq!(fs::read(&src).unwrap(), pdf, "original unchanged");
    assert_eq!(fs::metadata(&src).unwrap().modified().unwrap(), before);
    assert_eq!(
        attachments::add(&mut f.c, &data, f.a, &src, None, "")
            .unwrap_err()
            .code,
        "duplicate_attachment"
    );
    assert_eq!(
        fs::read_dir(f.data().join("attachments")).unwrap().count(),
        1,
        "refused copy removed"
    );
    let img = attachments::add(&mut f.c, &data, f.a, &photo, None, "").unwrap();
    assert_eq!(img.kind, "image");
    let v = service::run(&f.data(), "attachment_data", &json!({ "id": img.id })).unwrap();
    assert!(v["data"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,iVBORw0KGgo"));
    assert_eq!(
        openparts_core::catalog::get_article(&f.c, f.a)
            .unwrap()
            .attachments,
        2
    );
    assert!(attachments::verify(&f.c, &f.data(), None).unwrap().ok);

    fs::write(&copy, b"tampered").unwrap();
    let r = attachments::verify(&f.c, &f.data(), Some(f.a)).unwrap();
    assert!(!r.ok);
    assert_eq!((r.checked, r.changed, r.missing), (2, 1, 0));
    assert_eq!(
        attachments::path(&f.c, &f.data(), a.id).unwrap_err().code,
        "attachment_changed"
    );
    fs::remove_file(&copy).unwrap();
    assert_eq!(
        attachments::verify(&f.c, &f.data(), None).unwrap().missing,
        1
    );
    assert_eq!(
        attachments::path(&f.c, &f.data(), a.id).unwrap_err().code,
        "attachment_missing"
    );

    let gone = attachments::remove(&mut f.c, &data, img.id).unwrap();
    assert!(
        !f.data().join("attachments").join(&gone.stored).exists(),
        "app copy removed"
    );
    assert!(
        f.dir.path().join("originals/photo.png").exists(),
        "original kept"
    );
    assert_eq!(attachments::list(&f.c, Some(f.a)).unwrap().len(), 1);
    assert_eq!(
        attachments::add(&mut f.c, &data, f.a, &nope, None, "")
            .unwrap_err()
            .code,
        "io"
    );
    assert_eq!(
        attachments::add(&mut f.c, &data, f.a, &folder, None, "")
            .unwrap_err()
            .code,
        "not_a_file"
    );
    assert_eq!(
        attachments::add(&mut f.c, &data, f.a, &src, Some("video"), "")
            .unwrap_err()
            .code,
        "invalid"
    );
    assert!(attachments::stored_path(&f.data(), "../evil").is_err());
}

#[test]
fn backup_carries_attachments_and_restore_verifies_them() {
    let mut f = fx();
    let pdf = b"%PDF-1.4 datasheet".repeat(100);
    let src = source(&f, "ds.pdf", &pdf);
    let data = f.data();
    let a = attachments::add(&mut f.c, &data, f.a, &src, None, "").unwrap();
    let out = f.dir.path().join("out");
    fs::create_dir(&out).unwrap();
    let b = backup::backup(&f.c, &f.data(), &out).unwrap();
    assert_eq!(
        (b.attachments, b.attachments_missing, b.schema),
        (1, 0, db::SCHEMA)
    );
    assert_eq!(
        backup::check(std::path::Path::new(&b.path))
            .unwrap()
            .attachments,
        1
    );

    attachments::remove(&mut f.c, &data, a.id).unwrap();
    assert!(attachments::list(&f.c, None).unwrap().is_empty());
    let r = backup::restore(&f.data(), std::path::Path::new(&b.path)).unwrap();
    assert_eq!(
        (r.attachments, r.attachments_written, r.attachments_missing),
        (1, 1, 0)
    );
    let c = f.conn();
    let back = attachments::list(&c, None).unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(
        fs::read(attachments::path(&c, &f.data(), back[0].id).unwrap()).unwrap(),
        pdf
    );
    assert!(
        !db::has_table(&c, "backup_files").unwrap(),
        "the file table stays in the backup only"
    );
    let safety = backup::check(std::path::Path::new(&r.safety_copy)).unwrap();
    assert_eq!(safety.attachments, 0);

    let bad = out.join("bad-blob.sqlite");
    fs::copy(&b.path, &bad).unwrap();
    {
        let k = rusqlite::Connection::open(&bad).unwrap();
        k.execute("UPDATE backup_files SET data = X'00'", [])
            .unwrap();
    }
    let e = backup::restore(&f.data(), &bad).unwrap_err();
    assert_eq!(e.code, "backup_attachment_corrupt");
    assert_eq!(
        attachments::list(&f.conn(), None).unwrap().len(),
        1,
        "live data unchanged"
    );

    fs::remove_file(attachments::path(&c, &f.data(), back[0].id).unwrap()).unwrap();
    let partial = backup::backup(&c, &f.data(), &out).unwrap();
    assert_eq!(
        (partial.attachments, partial.attachments_missing),
        (1, 1),
        "a missing file is reported, not invented"
    );
    let r = backup::restore(&f.data(), std::path::Path::new(&b.path)).unwrap();
    assert_eq!(
        r.attachments_written, 1,
        "the backup repairs the missing app copy"
    );
    assert!(attachments::verify(&f.conn(), &f.data(), None).unwrap().ok);
}
