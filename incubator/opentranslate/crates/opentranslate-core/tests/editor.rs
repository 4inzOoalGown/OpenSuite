mod common;

use common::{call, code, docx_part, host, make_docx, make_zip, ok};
use opentranslate_core::service::Host;
use serde_json::{json, Value};
use std::path::Path;

fn open(h: &Host, dir: &Path, name: &str, body: &[u8]) -> i64 {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    ok(
        h,
        "open_document",
        json!({ "path": p.display().to_string(), "src": "en", "tgt": "de" }),
    )["id"]
        .as_i64()
        .unwrap()
}

fn segs(h: &Host, doc: i64) -> Vec<Value> {
    ok(h, "document", json!({ "id": doc }))["segments"]
        .as_array()
        .unwrap()
        .clone()
}

fn rows(h: &Host, doc: i64) -> Vec<(i64, String, String, String)> {
    segs(h, doc)
        .iter()
        .map(|s| {
            let g = |k: &str| s[k].as_str().unwrap().to_string();
            (
                s["n"].as_i64().unwrap(),
                g("source"),
                g("target"),
                g("status"),
            )
        })
        .collect()
}

fn row(n: i64, a: &str, b: &str, st: &str) -> (i64, String, String, String) {
    (n, a.into(), b.into(), st.into())
}

fn set(h: &Host, doc: i64, n: i64, target: &str, status: &str) {
    ok(
        h,
        "update_segment",
        json!({ "doc": doc, "n": n, "target": target, "status": status, "force": true }),
    );
}

fn export(h: &Host, dir: &Path, doc: i64) -> (Vec<u8>, Value) {
    let p = dir.join("export.bin");
    let r = ok(
        h,
        "export_document",
        json!({ "doc": doc, "path": p.display().to_string(), "overwrite": true }),
    );
    (std::fs::read(p).unwrap(), r)
}

#[test]
fn split_join_and_undo_keep_the_export() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let doc = open(
        &h,
        d.path(),
        "a.docx",
        &make_docx(
            r#"<w:p><w:r><w:t xml:space="preserve">Open the </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>door</w:t></w:r><w:r><w:t xml:space="preserve">; close the window. Go on.</w:t></w:r></w:p><w:p><w:r><w:t>Next one.</w:t></w:r></w:p>"#,
        ),
    );
    let first = "Open the ⟦1⟧door⟦2⟧; close the window.";
    assert_eq!(segs(&h, doc)[0]["source"], first);
    set(
        &h,
        doc,
        1,
        "Öffne die ⟦1⟧Tür⟦2⟧; schliesse das Fenster.",
        "approved",
    );
    set(&h, doc, 3, "Weiter.", "translated");
    let start = rows(&h, doc);
    let before = docx_part(&export(&h, d.path(), doc).0, "word/document.xml");
    let at = "Open the ⟦1⟧door⟦2⟧;".chars().count();
    let to = "Öffne die ⟦1⟧Tür⟦2⟧;".chars().count();
    let split =
        |at: usize, to: Option<usize>| json!({ "doc": doc, "n": 1, "at": at, "target_at": to });
    for bad in [0, 11, 500] {
        assert_eq!(
            code(&h, "split_segment", split(bad, None)),
            "split_position",
            "{bad}"
        );
    }
    ok(&h, "split_segment", split(at, Some(to)));
    let after = rows(&h, doc);
    assert_eq!(
        after[..3],
        [
            row(
                1,
                "Open the ⟦1⟧door⟦2⟧;",
                "Öffne die ⟦1⟧Tür⟦2⟧;",
                "translated"
            ),
            row(
                2,
                "close the window.",
                "schliesse das Fenster.",
                "translated"
            ),
            row(3, "Go on.", "", "new"),
        ]
    );
    assert_eq!(after[3], row(4, "Next one.", "Weiter.", "translated"));
    let text = |b: &[u8]| docx_part(b, "word/document.xml");
    assert_eq!(text(&export(&h, d.path(), doc).0), before);
    assert_eq!(
        ok(&h, "document", json!({ "id": doc }))["undo"],
        json!({ "kind": "split", "n": 1 })
    );

    ok(&h, "join_segments", json!({ "doc": doc, "n": 1 }));
    let j = rows(&h, doc);
    assert_eq!(
        j[0],
        row(
            1,
            first,
            "Öffne die ⟦1⟧Tür⟦2⟧; schliesse das Fenster.",
            "translated"
        )
    );
    ok(&h, "join_segments", json!({ "doc": doc, "n": 1 }));
    let j = rows(&h, doc);
    assert_eq!(j.len(), 3);
    assert_eq!(j[0].3, "draft");
    assert!(j[0].2.ends_with("Fenster. Go on."), "{:?}", j[0]);
    assert_eq!(text(&export(&h, d.path(), doc).0), before);
    assert_eq!(
        code(&h, "join_segments", json!({ "doc": doc, "n": 1 })),
        "join_paragraph"
    );
    assert_eq!(
        code(&h, "join_segments", json!({ "doc": doc, "n": 9 })),
        "not_found"
    );

    let undo = json!({ "doc": doc });
    ok(&h, "undo_segments", undo.clone());
    ok(&h, "undo_segments", undo.clone());
    assert_eq!(rows(&h, doc), after);
    set(&h, doc, 2, "mach es zu.", "translated");
    assert_eq!(code(&h, "undo_segments", undo.clone()), "undo_changed");
    ok(&h, "undo_segments", json!({ "doc": doc, "force": true }));
    assert_eq!(rows(&h, doc), start);
    assert_eq!(code(&h, "undo_segments", undo), "nothing_to_undo");
    assert_eq!(
        ok(&h, "document", json!({ "id": doc }))["undo"],
        Value::Null
    );
    ok(&h, "delete_document", json!({ "id": doc }));
}

#[test]
fn split_without_target_or_spaces() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let doc = open(&h, d.path(), "a.txt", b"left/right 2026\n");
    ok(&h, "split_segment", json!({ "doc": doc, "n": 1, "at": 5 }));
    ok(&h, "split_segment", json!({ "doc": doc, "n": 2, "at": 5 }));
    assert_eq!(
        rows(&h, doc),
        [
            row(1, "left/", "", "new"),
            row(2, "right", "", "new"),
            row(3, "2026", "2026", "translated")
        ]
    );
    set(&h, doc, 1, "links/", "translated");
    set(&h, doc, 2, "rechts", "translated");
    let (out, _) = export(&h, d.path(), doc);
    assert_eq!(out, b"links/rechts 2026\n");
}

#[test]
fn quality_hints_can_be_ignored_and_rules_switched_off() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let doc = open(
        &h,
        d.path(),
        "a.txt",
        b"Pay 1,234.50 now. Then stop.\n\nUse 5 files.\n",
    );
    set(&h, doc, 1, "Jetzt 1’234.50 zahlen.", "translated");
    set(&h, doc, 3, "6 Dateien verwenden", "translated");
    let q = ok(&h, "quality", json!({ "doc": doc }));
    let hints = q["hints"].as_array().unwrap();
    let got: Vec<_> = hints
        .iter()
        .map(|x| (x["n"].as_i64().unwrap(), x["rule"].as_str().unwrap()))
        .collect();
    assert_eq!(got, [(3, "numbers"), (3, "punctuation")]);
    assert_eq!(
        q["counts"],
        json!({ "errors": 1, "hints": 1, "ignored": 0 })
    );
    assert_eq!(q["rules"].as_array().unwrap().len(), 10);
    let (out, r) = export(&h, d.path(), doc);
    assert!(String::from_utf8(out).unwrap().contains("6 Dateien"));
    assert_eq!(r["quality"]["errors"], 1);

    let ign = |v: bool| json!({ "doc": doc, "key": hints[0]["key"], "ignored": v });
    ok(&h, "quality_ignore", ign(true));
    ok(&h, "split_segment", json!({ "doc": doc, "n": 1, "at": 3 }));
    let q = ok(&h, "quality", json!({ "doc": doc }));
    let first = q["hints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["rule"] == "numbers" && x["n"] == 4)
        .unwrap()
        .clone();
    assert_eq!(first["ignored"], true);
    ok(&h, "undo_segments", json!({ "doc": doc }));
    assert_eq!(
        ok(&h, "quality", json!({ "doc": doc }))["counts"],
        json!({ "errors": 0, "hints": 1, "ignored": 1 })
    );
    ok(&h, "quality_ignore", ign(false));
    let mut s = ok(&h, "settings", json!({}));
    s["quality_off"] = json!(["numbers"]);
    ok(&h, "save_settings", json!({ "settings": s }));
    let q = ok(&h, "quality", json!({ "doc": doc }));
    assert_eq!(
        q["counts"],
        json!({ "errors": 0, "hints": 1, "ignored": 0 })
    );
    assert_eq!(
        q["rules"][2],
        json!({ "id": "numbers", "error": true, "on": false })
    );
    s["quality_off"] = json!(["nope"]);
    assert_eq!(
        code(&h, "save_settings", json!({ "settings": s })),
        "invalid"
    );
    assert_eq!(
        code(
            &h,
            "quality_ignore",
            json!({ "doc": doc, "key": "x", "ignored": true })
        ),
        "invalid"
    );
}

#[test]
fn odt_with_swapped_tags_is_reported_and_not_written() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let doc = open(
        &h,
        d.path(),
        "a.odt",
        &make_zip(&[(
            "content.xml",
            r#"<o xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><text:p>A <text:span>red</text:span> car</text:p></o>"#,
        )]),
    );
    set(&h, doc, 1, "Ein ⟦2⟧rotes⟦1⟧ Auto", "translated");
    let q = ok(&h, "quality", json!({ "doc": doc }));
    assert_eq!(q["hints"][0]["kind"], "order");
    let p = d.path().join("x.odt");
    let e = call(
        &h,
        "export_document",
        json!({ "doc": doc, "path": p.display().to_string() }),
    )
    .unwrap_err();
    assert_eq!((e.code, &e.params["segments"]), ("tags_order", &json!([1])));
    assert!(!p.exists());
    set(&h, doc, 1, "Ein ⟦1⟧rotes⟦2⟧ Auto", "translated");
    assert!(docx_part(&export(&h, d.path(), doc).0, "content.xml")
        .contains("<text:p>Ein <text:span>rotes</text:span> Auto</text:p>"));
}

#[test]
fn database_of_version_1_keeps_working() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/v1");
    for f in ["opentranslate.sqlite", "settings.json"] {
        std::fs::copy(old.join(f), data.join(f)).unwrap();
    }
    let h = host(d.path(), None);
    let version = || -> i64 {
        rusqlite::Connection::open(data.join("opentranslate.sqlite"))
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(version(), 1);
    assert_eq!(ok(&h, "settings", json!({}))["fuzzy_min"], 80);
    let counts = ok(&h, "info", json!({}))["counts"].clone();
    assert_eq!(version(), 2);
    assert_eq!(
        counts,
        json!({ "history": 1, "tm": 1, "terms": 1, "dicts": 0, "docs": 2 })
    );
    let old_rows = [
        row(1, "Settings", "Einstellungen", "translated"),
        row(2, "Open the door.", "Öffne die Tür.", "approved"),
        row(3, "Then close it.", "", "new"),
    ];
    assert_eq!(rows(&h, 1), old_rows);
    ok(&h, "join_segments", json!({ "doc": 1, "n": 2 }));
    assert_eq!(
        ok(&h, "quality", json!({ "doc": 1 }))["counts"]["errors"],
        0
    );
    ok(&h, "undo_segments", json!({ "doc": 1 }));
    assert_eq!(rows(&h, 1), old_rows);
    let (out, _) = export(&h, d.path(), 1);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "# Einstellungen\n\nÖffne die Tür. Then close it.\n"
    );
    assert_eq!(rows(&h, 2)[0].1, "Hello ⟦1⟧bold⟦2⟧ world.");
    let (out, _) = export(&h, d.path(), 2);
    assert!(docx_part(&out, "word/document.xml").contains("bold"));
}
