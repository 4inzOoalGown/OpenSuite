mod common;

use common::{call, code, docx_part, host, make_docx, ok};
use serde_json::{json, Value};
use std::path::Path;

fn seg_by<'a>(segs: &'a Value, source: &str) -> &'a Value {
    segs.as_array()
        .unwrap()
        .iter()
        .find(|s| s["source"] == source)
        .unwrap_or_else(|| panic!("no segment {source} in {segs}"))
}

#[test]
fn builtin_engine_is_honest_and_learns_from_approvals() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let r = ok(
        &h,
        "translate_text",
        json!({ "text": "The printer is ready. Load paper.\n\nPrinter", "src": "en", "tgt": "de" }),
    );
    let segs = r["segments"].as_array().unwrap();
    assert_eq!(segs.len(), 3);
    assert!(
        segs.iter()
            .all(|s| s["status"] == "new" && s["target"] == ""),
        "{r}"
    );
    assert_eq!(r["translated"], 0);
    assert_eq!(r["target"], "The printer is ready. Load paper.\n\nPrinter");
    let hid = r["history_id"].as_i64().unwrap();

    let u = ok(
        &h,
        "update_history",
        json!({ "id": hid, "segments": [{ "n": 1, "target": "Der Drucker ist bereit.", "status": "approved" }] }),
    );
    assert_eq!(u["translated"], 1);
    assert_eq!(
        u["target"],
        "Der Drucker ist bereit. Load paper.\n\nPrinter"
    );

    let did = ok(
        &h,
        "dict_save",
        json!({ "name": "Office", "src": "en", "tgt": "de" }),
    )["id"]
        .as_i64()
        .unwrap();
    ok(
        &h,
        "dict_entry_save",
        json!({ "dict": did, "source": "Load paper.", "target": "Papier einlegen." }),
    );
    ok(
        &h,
        "term_save",
        json!({ "term": { "src": "en", "tgt": "de", "source": "printer", "target": "Drucker" } }),
    );

    let r = ok(
        &h,
        "translate_text",
        json!({ "text": "The printer is ready. Load paper. The printer is not ready.\n\nPrinter", "src": "en", "tgt": "de" }),
    );
    let segs = &r["segments"];
    let a = seg_by(segs, "The printer is ready.");
    assert_eq!(
        (
            a["status"].as_str(),
            a["engine"].as_str(),
            a["score"].as_i64()
        ),
        (Some("translated"), Some("tm"), Some(100))
    );
    let b = seg_by(segs, "Load paper.");
    assert_eq!(
        (b["engine"].as_str(), b["target"].as_str()),
        (Some("dictionary"), Some("Papier einlegen."))
    );
    let c = seg_by(segs, "The printer is not ready.");
    assert_eq!(c["status"], "draft");
    assert_eq!(c["engine"], "tm_fuzzy");
    assert!((75..100).contains(&c["score"].as_i64().unwrap()), "{c}");
    let g = seg_by(segs, "Printer");
    assert_eq!(
        (g["engine"].as_str(), g["target"].as_str()),
        (Some("glossary"), Some("Drucker"))
    );
    assert_eq!(c["terms"], 1);

    let info = ok(
        &h,
        "segment_info",
        json!({ "src": "en", "tgt": "de", "source": "The printer is not ready.", "target": "Das Gerät ist nicht bereit." }),
    );
    assert_eq!(info["tm"][0]["target"], "Der Drucker ist bereit.");
    assert_eq!(info["missing"], json!(["printer"]));
    assert_eq!(info["terms"][0]["target"], "Drucker");

    let hist = ok(&h, "history", json!({ "q": "not ready" }));
    assert_eq!(hist["items"].as_array().unwrap().len(), 1);
    assert_eq!(hist["total"], 2);
    let item = ok(&h, "history_item", json!({ "id": hid }));
    assert_eq!(item["segments"][0]["status"], "approved");
    assert_eq!(code(&h, "delete_history", json!({})), "required");
    assert_eq!(
        ok(&h, "delete_history", json!({ "all": true }))["deleted"],
        2
    );
    assert_eq!(
        code(
            &h,
            "translate_text",
            json!({ "text": "x", "src": "en", "tgt": "en" })
        ),
        "same_language"
    );
    assert_eq!(
        code(
            &h,
            "translate_text",
            json!({ "text": "x", "src": "en", "tgt": "xx" })
        ),
        "unsupported_language"
    );
}

fn write(dir: &Path, name: &str, body: &[u8]) -> String {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p.display().to_string()
}

#[test]
fn documents_keep_formatting_and_export_safely() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    ok(
        &h,
        "tm_add",
        json!({ "src": "en", "tgt": "de", "source": "Read the ⟦1⟧manual⟦2⟧ first.", "target": "Lies zuerst das ⟦1⟧Handbuch⟦2⟧." }),
    );
    let md = write(d.path(), "guide.md", b"# Guide\n\nRead the [manual](https://example.org/m) first. Then `run` it.\n\n```\ncode stays\n```\n");
    let doc = ok(
        &h,
        "open_document",
        json!({ "path": md, "src": "en", "tgt": "de" }),
    );
    assert_eq!(doc["format"], "markdown");
    let id = doc["id"].as_i64().unwrap();
    let r = ok(
        &h,
        "pretranslate",
        json!({ "doc": id, "engine": "builtin" }),
    );
    assert_eq!(r["translated"], 1);
    let full = ok(&h, "document", json!({ "id": id }));
    let segs = &full["segments"];
    assert_eq!(segs.as_array().unwrap().len(), 3);
    assert_eq!(
        full["suggested"],
        d.path().join("guide.de.md").display().to_string()
    );
    let s2 = seg_by(segs, "Then ⟦3⟧ it.");
    ok(
        &h,
        "update_segment",
        json!({ "doc": id, "n": s2["n"], "target": "Dann ⟦3⟧ ausführen.", "status": "approved" }),
    );
    let s0 = seg_by(segs, "Guide");
    assert_eq!(
        code(
            &h,
            "update_segment",
            json!({ "doc": id, "n": s0["n"], "target": "Anleitung ⟦1⟧", "status": "approved" })
        ),
        "tags_mismatch"
    );
    ok(
        &h,
        "update_segment",
        json!({ "doc": id, "n": s0["n"], "target": "Anleitung", "status": "translated" }),
    );
    let out = d.path().join("guide.de.md");
    let e = ok(
        &h,
        "export_document",
        json!({ "doc": id, "path": out.display().to_string() }),
    );
    assert_eq!(e["untranslated"], 0);
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(text, "# Anleitung\n\nLies zuerst das [Handbuch](https://example.org/m). Dann `run` ausführen.\n\n```\ncode stays\n```\n");
    assert_eq!(
        code(
            &h,
            "export_document",
            json!({ "doc": id, "path": out.display().to_string() })
        ),
        "exists"
    );
    ok(
        &h,
        "export_document",
        json!({ "doc": id, "path": out.display().to_string(), "overwrite": true }),
    );
    assert_eq!(
        code(&h, "export_document", json!({ "doc": id, "path": md })),
        "same_as_source"
    );
    assert_eq!(
        code(
            &h,
            "export_document",
            json!({ "doc": id, "path": "relative.md" })
        ),
        "not_absolute"
    );
    let bad = seg_by(segs, "Guide");
    ok(
        &h,
        "update_segment",
        json!({ "doc": id, "n": bad["n"], "target": "Anleitung ⟦9⟧", "status": "translated" }),
    );
    let full = ok(&h, "document", json!({ "id": id }));
    assert_eq!(
        seg_by(&full["segments"], "Guide")["issues"],
        json!(["tags"])
    );
    let err = call(
        &h,
        "export_document",
        json!({ "doc": id, "path": d.path().join("x.md").display().to_string() }),
    )
    .unwrap_err();
    assert_eq!(err.code, "tags_mismatch");
    assert_eq!(err.params["segments"], json!([bad["n"]]));
    assert!(!d.path().join("x.md").exists());
    let docs = ok(&h, "documents", json!({}));
    assert_eq!(docs[0]["segments"], 3);
    ok(&h, "delete_document", json!({ "id": id }));
    assert_eq!(ok(&h, "documents", json!({})), json!([]));
}

#[test]
fn every_format_round_trips_through_the_service() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let did = ok(
        &h,
        "dict_save",
        json!({ "name": "Test", "src": "en", "tgt": "de" }),
    )["id"]
        .as_i64()
        .unwrap();
    for (s, t) in [
        ("Hello world.", "Hallo Welt."),
        ("Second line.", "Zweite Zeile."),
        ("Open", "Öffnen"),
        ("Confidential", "Vertraulich"),
        ("Welcome", "Willkommen"),
    ] {
        ok(
            &h,
            "dict_entry_save",
            json!({ "dict": did, "source": s, "target": t }),
        );
    }
    let docx = make_docx(
        r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Hello world.</w:t></w:r></w:p><w:p><w:r><w:t>Untouched text here.</w:t></w:r></w:p>"#,
    );
    let files: Vec<(&str, Vec<u8>, &str, &str)> = vec![
        ("a.txt", b"Hello world.\r\n\r\nSecond line.\r\n".to_vec(), "text", "Hallo Welt.\r\n\r\nZweite Zeile.\r\n"),
        ("a.html", b"<html><body><h1 title=\"Open\">Welcome</h1><p>Hello world.</p><script>Welcome</script></body></html>".to_vec(), "html", "<html><body><h1 title=\"Öffnen\">Willkommen</h1><p>Hallo Welt.</p><script>Welcome</script></body></html>"),
        ("a.srt", b"1\n00:00:01,000 --> 00:00:02,000\nHello world.\n\n2\n00:00:03,000 --> 00:00:04,000\n<i>Second line.</i>\n".to_vec(), "srt", "1\n00:00:01,000 --> 00:00:02,000\nHallo Welt.\n\n2\n00:00:03,000 --> 00:00:04,000\n<i>Second line.</i>\n"),
        ("a.vtt", b"WEBVTT\n\n00:01.000 --> 00:02.000 line:0\nHello world.\n".to_vec(), "vtt", "WEBVTT\n\n00:01.000 --> 00:02.000 line:0\nHallo Welt.\n"),
        ("a.po", b"msgid \"\"\nmsgstr \"\"\n\nmsgid \"Open\"\nmsgstr \"\"\n\nmsgid \"Close\"\nmsgstr \"\"\n".to_vec(), "po", "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Open\"\nmsgstr \"Öffnen\"\n\nmsgid \"Close\"\nmsgstr \"\"\n"),
        ("a.xlf", br#"<xliff version="1.2"><file source-language="en"><body><trans-unit id="1"><source>Open</source></trans-unit></body></file></xliff>"#.to_vec(), "xliff12", r#"<xliff version="1.2"><file source-language="en" target-language="de"><body><trans-unit id="1"><source>Open</source><target state="translated">Öffnen</target></trans-unit></body></file></xliff>"#),
    ];
    for (name, body, fmt, expected) in &files {
        let p = write(d.path(), name, body);
        let doc = ok(
            &h,
            "open_document",
            json!({ "path": p, "src": "en", "tgt": "de" }),
        );
        assert_eq!(doc["format"], *fmt, "{name}");
        let id = doc["id"].as_i64().unwrap();
        ok(
            &h,
            "pretranslate",
            json!({ "doc": id, "engine": "builtin" }),
        );
        let out = d.path().join(format!("out-{name}"));
        ok(
            &h,
            "export_document",
            json!({ "doc": id, "path": out.display().to_string() }),
        );
        assert_eq!(std::fs::read_to_string(&out).unwrap(), *expected, "{name}");
    }
    let p = write(d.path(), "a.docx", &docx);
    let doc = ok(
        &h,
        "open_document",
        json!({ "path": p, "src": "en", "tgt": "de" }),
    );
    assert_eq!(doc["format"], "docx");
    assert_eq!(doc["segments"], 3);
    let id = doc["id"].as_i64().unwrap();
    let r = ok(&h, "pretranslate", json!({ "doc": id }));
    assert_eq!(
        (r["translated"].as_i64(), r["untranslated"].as_i64()),
        (Some(2), Some(1))
    );
    let out = d.path().join("out.docx");
    let e = ok(
        &h,
        "export_document",
        json!({ "doc": id, "path": out.display().to_string() }),
    );
    assert_eq!(e["untranslated"], 1);
    let bytes = std::fs::read(&out).unwrap();
    let x = docx_part(&bytes, "word/document.xml");
    assert!(
        x.contains(
            r#"<w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Hallo Welt.</w:t></w:r>"#
        ),
        "{x}"
    );
    assert!(x.contains("<w:t>Untouched text here.</w:t>"));
    assert!(docx_part(&bytes, "word/header1.xml").contains("Vertraulich"));
    let pdf = write(d.path(), "a.pdf", b"%PDF-1.4");
    assert_eq!(
        code(
            &h,
            "open_document",
            json!({ "path": pdf, "src": "en", "tgt": "de" })
        ),
        "unsupported_format"
    );
    let empty = write(d.path(), "e.md", b"```\nonly code\n```\n");
    assert_eq!(
        code(
            &h,
            "open_document",
            json!({ "path": empty, "src": "en", "tgt": "de" })
        ),
        "nothing_to_translate"
    );
}

#[test]
fn existing_translations_in_po_and_xliff_are_kept() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let p = write(
        d.path(),
        "m.po",
        b"#, fuzzy\nmsgid \"Save\"\nmsgstr \"Sichern\"\n\nmsgid \"Quit\"\nmsgstr \"Beenden\"\n",
    );
    let id = ok(
        &h,
        "open_document",
        json!({ "path": p, "src": "en", "tgt": "de" }),
    )["id"]
        .as_i64()
        .unwrap();
    let full = ok(&h, "document", json!({ "id": id }));
    assert_eq!(seg_by(&full["segments"], "Save")["status"], "draft");
    assert_eq!(seg_by(&full["segments"], "Quit")["engine"], "file");
    ok(
        &h,
        "update_segment",
        json!({ "doc": id, "n": 1, "target": "Speichern", "status": "approved" }),
    );
    let out = d.path().join("m.de.po");
    ok(
        &h,
        "export_document",
        json!({ "doc": id, "path": out.display().to_string() }),
    );
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "msgid \"Save\"\nmsgstr \"Speichern\"\n\nmsgid \"Quit\"\nmsgstr \"Beenden\"\n"
    );
    let tm = ok(&h, "tm", json!({ "src": "en", "tgt": "de" }));
    assert_eq!(tm["items"][0]["target"], "Speichern");
    assert_eq!(tm["items"][0]["origin"], "approved");
}

#[test]
fn glossary_terms_are_enforced_and_exchanged() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let csv = write(
        d.path(),
        "g.csv",
        "source,target,note\nprinter,Drucker,device\ntray,Fach,\n,missing,\n".as_bytes(),
    );
    let r = ok(
        &h,
        "terms_import",
        json!({ "path": csv, "src": "en", "tgt": "de" }),
    );
    assert_eq!(
        (r["added"].as_i64(), r["skipped"].as_i64()),
        (Some(2), Some(1))
    );
    let r = ok(
        &h,
        "terms_import",
        json!({ "path": csv, "src": "en", "tgt": "de" }),
    );
    assert_eq!(
        (r["added"].as_i64(), r["updated"].as_i64()),
        (Some(0), Some(2))
    );
    let tbx_out = d.path().join("g.tbx");
    ok(
        &h,
        "terms_export",
        json!({ "path": tbx_out.display().to_string(), "src": "en", "tgt": "de", "format": "tbx" }),
    );
    let d2 = tempfile::tempdir().unwrap();
    let h2 = host(d2.path(), None);
    let r = ok(
        &h2,
        "terms_import",
        json!({ "path": tbx_out.display().to_string(), "src": "en", "tgt": "de" }),
    );
    assert_eq!(r["added"], 2);
    assert_eq!(
        ok(
            &h2,
            "terms",
            json!({ "src": "en", "tgt": "de", "q": "druck" })
        )[0]["note"],
        "device"
    );
    let csv_out = d.path().join("g-out.csv");
    ok(
        &h,
        "terms_export",
        json!({ "path": csv_out.display().to_string() }),
    );
    assert!(std::fs::read_to_string(&csv_out).unwrap().starts_with(
        "src,tgt,source,target,note,case_sensitive\r\nen,de,printer,Drucker,device,0\r\n"
    ));
    assert_eq!(
        code(
            &h,
            "terms_export",
            json!({ "path": csv_out.display().to_string() })
        ),
        "exists"
    );

    let txt = write(d.path(), "t.txt", b"Remove the tray from the printer.");
    let id = ok(
        &h,
        "open_document",
        json!({ "path": txt, "src": "en", "tgt": "de" }),
    )["id"]
        .as_i64()
        .unwrap();
    let full = ok(&h, "document", json!({ "id": id }));
    assert_eq!(full["segments"][0]["terms"], 2);
    let e = call(&h, "update_segment", json!({ "doc": id, "n": 1, "target": "Nehmen Sie das Fach aus dem Gerät.", "status": "approved" })).unwrap_err();
    assert_eq!(e.code, "term_missing");
    assert_eq!(e.params["terms"], "printer");
    let v = ok(
        &h,
        "update_segment",
        json!({ "doc": id, "n": 1, "target": "Nehmen Sie das Fach aus dem Gerät.", "status": "approved", "force": true }),
    );
    assert_eq!(v["status"], "approved");
    assert_eq!(v["issues"], json!(["terms"]));
    let v = ok(
        &h,
        "update_segment",
        json!({ "doc": id, "n": 1, "target": "Nehmen Sie das Fach aus dem Drucker.", "status": "approved" }),
    );
    assert_eq!(v["issues"], json!([]));
    let t = ok(&h, "terms", json!({ "src": "en", "tgt": "de" }));
    let tid = t[0]["id"].as_i64().unwrap();
    ok(&h, "term_delete", json!({ "id": tid }));
    assert_eq!(code(&h, "term_delete", json!({ "id": tid })), "not_found");
    assert_eq!(
        code(
            &h,
            "term_save",
            json!({ "term": { "src": "en", "tgt": "de", "source": " ", "target": "x" } })
        ),
        "required"
    );
}

#[test]
fn tmx_and_dictionary_import_export() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let tmx = write(d.path(), "m.tmx", br#"<?xml version="1.0"?><tmx version="1.4"><header srclang="en-US"/><body><tu><tuv xml:lang="en-US"><seg>Good morning.</seg></tuv><tuv xml:lang="de-CH"><seg>Guten Morgen.</seg></tuv></tu><tu><tuv xml:lang="en"><seg>Only English</seg></tuv></tu></body></tmx>"#);
    let r = ok(
        &h,
        "tm_import",
        json!({ "path": tmx, "src": "en", "tgt": "de" }),
    );
    assert_eq!(
        (
            r["units"].as_i64(),
            r["added"].as_i64(),
            r["skipped"].as_i64()
        ),
        (Some(2), Some(1), Some(1))
    );
    let t = ok(
        &h,
        "translate_text",
        json!({ "text": "Good morning.", "src": "en", "tgt": "de", "history": false }),
    );
    assert_eq!(t["target"], "Guten Morgen.");
    assert!(t["history_id"].is_null());
    let out = d.path().join("out.tmx");
    assert_eq!(
        ok(
            &h,
            "tm_export",
            json!({ "path": out.display().to_string(), "src": "en", "tgt": "de" })
        )["entries"],
        1
    );
    assert!(std::fs::read_to_string(&out)
        .unwrap()
        .contains("<seg>Guten Morgen.</seg>"));
    let did = ok(
        &h,
        "dict_save",
        json!({ "name": "Words", "src": "en", "tgt": "de" }),
    )["id"]
        .as_i64()
        .unwrap();
    let csv = write(
        d.path(),
        "d.csv",
        b"source,target\nscanner,Scanner\nink,Tinte\nink,Tinte\nbroken\n",
    );
    let r = ok(&h, "dict_import", json!({ "dict": did, "path": csv }));
    assert_eq!(
        (
            r["added"].as_i64(),
            r["skipped"].as_i64(),
            r["duplicates"].as_i64()
        ),
        (Some(2), Some(1), Some(1))
    );
    let info = ok(
        &h,
        "segment_info",
        json!({ "src": "en", "tgt": "de", "source": "Replace the ink." }),
    );
    assert_eq!(info["dict"][0]["target"], "Tinte");
    ok(
        &h,
        "dict_save",
        json!({ "id": did, "name": "Words", "enabled": false }),
    );
    let info = ok(
        &h,
        "segment_info",
        json!({ "src": "en", "tgt": "de", "source": "Replace the ink." }),
    );
    assert_eq!(info["dict"], json!([]));
    assert_eq!(ok(&h, "dicts", json!({}))[0]["entries"], 2);
    ok(&h, "dict_delete", json!({ "id": did }));
    assert_eq!(ok(&h, "dicts", json!({})), json!([]));
}

#[test]
fn batch_translates_several_files_without_overwriting() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    ok(
        &h,
        "tm_add",
        json!({ "src": "en", "tgt": "de", "source": "Hello.", "target": "Hallo." }),
    );
    let out = d.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let a = write(d.path(), "one.txt", b"Hello.");
    let b = write(d.path(), "two.md", b"# Hello.\n\nUnknown sentence.");
    let c = write(d.path(), "three.pdf", b"%PDF");
    std::fs::write(out.join("two.de.md"), "keep me").unwrap();
    let r = ok(
        &h,
        "batch",
        json!({ "paths": [a, b, c], "src": "en", "tgt": "de", "engine": "builtin", "out_dir": out.display().to_string() }),
    );
    let res = r["results"].as_array().unwrap();
    assert_eq!(res[0]["ok"], true);
    assert_eq!(
        std::fs::read_to_string(out.join("one.de.txt")).unwrap(),
        "Hallo."
    );
    assert_eq!(res[1]["error"]["code"], "exists");
    assert_eq!(
        std::fs::read_to_string(out.join("two.de.md")).unwrap(),
        "keep me"
    );
    assert_eq!(res[2]["error"]["code"], "unsupported_format");
    let r = ok(
        &h,
        "batch",
        json!({ "paths": [b], "src": "en", "tgt": "de", "engine": "builtin", "out_dir": out.display().to_string(), "overwrite": true }),
    );
    assert_eq!(r["results"][0]["untranslated"], 1);
    assert_eq!(
        std::fs::read_to_string(out.join("two.de.md")).unwrap(),
        "# Hallo.\n\nUnknown sentence."
    );
    assert_eq!(
        code(
            &h,
            "batch",
            json!({ "paths": [a], "src": "en", "tgt": "de", "out_dir": d.path().join("nope").display().to_string() })
        ),
        "not_a_folder"
    );
}

#[test]
fn settings_are_validated() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let mut s = ok(&h, "settings", json!({}));
    assert_eq!(s["engine"], "builtin");
    s["engines"]["libre_url"] = json!("http://10.0.0.5:5000");
    assert_eq!(
        code(&h, "save_settings", json!({ "settings": s })),
        "not_loopback"
    );
    s["engines"]["libre_url"] = json!("http://localhost:5000");
    s["fuzzy_min"] = json!(30);
    assert_eq!(
        code(&h, "save_settings", json!({ "settings": s })),
        "invalid"
    );
    s["fuzzy_min"] = json!(80);
    s["engines"]["command"]["program"] = json!("argos-translate");
    assert_eq!(
        code(&h, "save_settings", json!({ "settings": s })),
        "not_absolute"
    );
    s["engines"]["command"]["program"] = json!("");
    ok(&h, "save_settings", json!({ "settings": s }));
    assert_eq!(ok(&h, "settings", json!({}))["fuzzy_min"], 80);
    let e = ok(&h, "engines", json!({}));
    let by = |id: &str| {
        e.as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(by("builtin")["available"], true);
    assert_eq!(by("libre")["available"], true);
    assert_eq!(by("command")["reason"], "not_configured");
    assert_eq!(by("deepl")["reason"], "disabled");
    assert_eq!(by("deepl")["leaves_computer"], true);
    assert_eq!(by("google")["host"], "translation.googleapis.com");
    assert_eq!(code(&h, "frobnicate", json!({})), "unknown_command");
    let info = ok(&h, "info", json!({}));
    assert_eq!(info["test_cloud_base"], false);
    assert_eq!(info["formats"].as_array().unwrap().len(), 12);
}
