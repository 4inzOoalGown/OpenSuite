mod common;
use common::*;
use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
use lopdf::{dictionary, Object, SaveOptions, Stream};
use opensearch_core::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

struct Fx {
    _t: tempfile::TempDir,
    data: PathBuf,
    tree: PathBuf,
    root: i64,
}

fn fx(files: &[(&str, Vec<u8>)]) -> Fx {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("tree");
    fs::create_dir_all(&tree).unwrap();
    let data = t.path().join("data");
    let root = Index::open(&data).unwrap().add_root(&tree).unwrap().id;
    let f = Fx {
        data,
        tree,
        root,
        _t: t,
    };
    for (name, body) in files {
        f.put(name, body);
    }
    f
}

impl Fx {
    fn ix(&self) -> Index {
        Index::open(&self.data).unwrap()
    }
    fn put(&self, name: &str, body: &[u8]) {
        let p = self.tree.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    fn on(&self, max: Option<i64>) {
        self.ix().set_root_options(self.root, true, max).unwrap();
    }
    fn index(&self) -> ContentReport {
        service::index(&self.data, None, &AtomicBool::new(false), &mut |_| {})
            .unwrap()
            .remove(0)
            .content
            .unwrap()
    }
    fn hits(&self, words: &str) -> Vec<String> {
        let q = Query {
            text: words.into(),
            content: true,
            ..Default::default()
        };
        let r = self.ix().search(&q).unwrap();
        r.hits.into_iter().map(|h| h.name).collect()
    }
    fn until(&self, words: &str, want: &[&str]) {
        let t = Instant::now();
        while self.hits(words) != want {
            assert!(
                t.elapsed() < Duration::from_secs(20),
                "{words}: expected {want:?}, got {:?}",
                self.hits(words)
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

fn encrypted(text: &str, password: &str) -> Vec<u8> {
    let mut doc = pdf_doc(&[&pdf_page(text)], true);
    doc.trailer.set(
        "ID",
        Object::Array(vec![
            Object::string_literal("0123456789abcdef"),
            Object::string_literal("0123456789abcdef"),
        ]),
    );
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &doc,
        owner_password: "owner",
        user_password: password,
        key_length: 128,
        permissions: Permissions::all(),
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    save(doc)
}

#[test]
fn text_is_found_in_every_document_format() {
    let row = r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>12500</v></c><c r="C1" t="inlineStr"><is><t>Solaranlage</t></is></c></row>"#;
    let f = fx(&[
        ("a.pdf", pdf(&["Erste Seite", "Die Wärmepumpe wurde gewartet"])),
        ("b.docx", docx(&["Offerte &amp; Wärmepumpe", "Zweiter Absatz"], "Fussnotentext")),
        ("c.xlsx", xlsx("Kosten", &["Wärmepumpe"], row)),
        ("d.pptx", pptx("Wärmepumpe im Vergleich")),
        ("e.odt", odf(r#"<text:p>Zur <text:span>Wärme</text:span>pumpe<text:s/>gehört<text:note><text:note-citation>1</text:note-citation><text:note-body><text:p>Randnotiz</text:p></text:note-body></text:note></text:p><text:tracked-changes><text:p>Gelöschtes</text:p></text:tracked-changes>"#)),
        ("f.ods", odf(r#"<table:table table:name="Inventar"><table:table-row><table:table-cell><text:p>Wärmepumpe</text:p></table:table-cell><table:table-cell><text:p>Ventil</text:p></table:table-cell></table:table-row></table:table>"#)),
        ("g.odp", odf("<draw:page><text:p>Wärmepumpe</text:p><presentation:notes><text:p>Sprechernotiz</text:p></presentation:notes></draw:page>")),
        ("h.txt", utf16("Wärmepumpe klein", true)),
        ("i.csv", utf16("Wärmepumpe;gross", false)),
        ("j.txt", utf16("Wärmepumpe", true)[2..].to_vec()),
        ("k.docx.bak", docx(&["Wärmepumpe"], "")),
        ("scan.pdf", save(pdf_doc(&[b"0 0 100 100 re f"], true))),
        ("~$b.docx", b"owner".to_vec()),
    ]);
    service::index(&f.data, None, &AtomicBool::new(false), &mut |_| {}).unwrap();
    assert!(f.hits("wärmepumpe").is_empty());
    f.on(None);
    let c = f.index();
    assert_eq!(
        (c.indexed, c.binary, c.no_text, c.skipped, c.errors),
        (9, 2, 1, 0, 0),
        "{c:?}"
    );
    assert_eq!(f.ix().roots().unwrap()[0].content_files, 9);
    assert_eq!(
        f.hits("wärmepumpe"),
        ["a.pdf", "b.docx", "c.xlsx", "d.pptx", "e.odt", "f.ods", "g.odp", "h.txt", "i.csv"]
    );
    for (words, name) in [
        ("erste", "a.pdf"),
        ("fussnotentext", "b.docx"),
        ("kosten 12500 solaranlage", "c.xlsx"),
        ("randnotiz", "e.odt"),
        ("inventar ventil", "f.ods"),
        ("gross", "i.csv"),
    ] {
        assert_eq!(f.hits(words), [name], "{words}");
    }
    assert!(f.hits("gelöschtes").is_empty() && f.hits("sprechernotiz").is_empty());
    let r = f
        .ix()
        .search(&Query {
            text: "b content:offerte".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        r.hits[0].snippet.as_deref(),
        Some("\u{2}Offerte\u{3} & Wärmepumpe\nZweiter Absatz\nFussnotentext\n")
    );
    let again = f.index();
    assert_eq!((again.indexed, again.no_text, again.binary), (0, 0, 0));
}

#[test]
fn pdf_variants_are_read() {
    let mut packed = Vec::new();
    pdf_doc(&[&pdf_page("objektstrom")], true)
        .save_with_options(
            &mut packed,
            SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .build(),
        )
        .unwrap();
    assert!(packed.windows(7).any(|w| w == b"/ObjStm"));
    let mut shifted = pdf(&["verschoben"]);
    let at = shifted.windows(6).position(|w| w == b"endobj").unwrap() + 6;
    shifted.splice(at..at, *b"\n% padding\n");
    let f = fx(&[
        ("packed.pdf", packed),
        ("restricted.pdf", encrypted("nur lesen", "")),
        ("shifted.pdf", shifted),
    ]);
    f.on(None);
    let c = f.index();
    assert_eq!((c.indexed, c.skipped), (3, 0), "{c:?}");
    assert_eq!(f.hits("objektstrom"), ["packed.pdf"]);
    assert_eq!(f.hits("lesen"), ["restricted.pdf"]);
    assert_eq!(f.hits("verschoben"), ["shifted.pdf"]);
}

#[test]
fn pdf_words_are_split_where_the_page_shows_a_gap() {
    let page = b"BT /F1 10 Tf 1 0 0 1 50 700 Tm (in) Tj 1 0 0 1 60.5 700 Tm (Zuerich) Tj \
        1 0 0 1 50 680 Tm (Rech) Tj 1 0 0 1 73.4 680 Tm (nung) Tj ET \
        BT /F1 1 Tf 10 0 0 10 50 660 Tm [(Kern) -20 (ing) -250 (hilft)] TJ T* (am) ' (Ende) ' ET";
    let mut doc = pdf_doc(&[page], true);
    let widths: Vec<Object> = (32..256)
        .map(|c| match c as u8 as char {
            'i' => 222.into(),
            'R' => 722.into(),
            'c' => 500.into(),
            _ => 556.into(),
        })
        .collect();
    for o in doc.objects.values_mut() {
        if let Ok(d) = o.as_dict_mut() {
            if d.has_type(b"Font") {
                d.set("FirstChar", 32);
                d.set("Widths", widths.clone());
            }
        }
    }
    let f = fx(&[("a.pdf", save(doc))]);
    f.on(None);
    f.index();
    let q = Query {
        text: "content:kerning".into(),
        ..Default::default()
    };
    assert_eq!(
        f.ix().search(&q).unwrap().hits[0].snippet.as_deref(),
        Some("in Zuerich\nRechnung\n\u{2}Kerning\u{3} hilft\nam\nEnde\n")
    );
}

#[test]
fn broken_encrypted_and_bomb_files_are_skipped_and_counted() {
    let spaces = " ".repeat(129 << 20);
    let object_stream = |body: &[u8], first: i64, n: i64| {
        let mut doc = pdf_doc(&[&pdf_page("versteckt")], true);
        let mut s = Stream::new(
            dictionary! { "Type" => "ObjStx", "N" => n, "First" => first },
            body.to_vec(),
        );
        s.compress().unwrap();
        doc.add_object(s);
        let mut out = save(doc);
        let at = out.windows(7).position(|w| w == b"/ObjStx").unwrap();
        out[at..at + 7].copy_from_slice(b"/ObjStm");
        out
    };
    let index: String = (0..20_000).map(|i| format!("{} 0 ", 1000 + i)).collect();
    let amplified = format!("{index}[{}]", "1 ".repeat(100_000));
    let mut cut = docx(&["abgeschnitten"], "");
    cut.truncate(cut.len() / 2);
    let mut nested = b"%PDF-1.5\n1 0 obj\n".to_vec();
    nested.extend(b"[<</A".repeat(200_000));
    let f = fx(&[
        ("a-bomb.docx", zip(&[("word/document.xml", &spaces)])),
        ("b-bomb.pdf", save(pdf_doc(&[&vec![b' '; 65 << 20]], true))),
        ("c-bomb.pdf", object_stream(&vec![b' '; 65 << 20], 0, 0)),
        ("d-cut.docx", cut),
        ("e-text.pdf", b"not a pdf".to_vec()),
        ("f-nested.pdf", nested),
        ("g-locked.pdf", encrypted("geheim", "secret")),
        (
            "h-locked.docx",
            b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 container".to_vec(),
        ),
        (
            "i-locked.odt",
            zip(&[
                ("META-INF/manifest.xml", "<m:encryption-data/>"),
                ("content.xml", "x"),
            ]),
        ),
        ("j-empty.xlsx", zip(&[("other.xml", "<a/>")])),
        ("k-bad.odt", odf("<text:p>Anfang</text:p><!-- offen")),
        ("l-zero.pdf", Vec::new()),
        (
            "y-amplified.pdf",
            object_stream(amplified.as_bytes(), index.len() as i64, 20_000),
        ),
        ("z-good.docx", docx(&["Danach geht es weiter"], "")),
    ]);
    f.on(None);
    let c = f.index();
    assert_eq!((c.indexed, c.skipped, c.errors), (2, 12, 0), "{c:?}");
    assert_eq!(c.skipped_samples.len(), 12);
    let why = |name: &str| {
        c.skipped_samples
            .iter()
            .find(|s| s.contains(name))
            .unwrap()
            .clone()
    };
    for name in ["a-bomb.docx", "b-bomb.pdf", "c-bomb.pdf"] {
        assert!(why(name).ends_with("too large when unpacked"), "{c:?}");
    }
    for name in ["g-locked.pdf", "h-locked.docx", "i-locked.odt"] {
        assert!(why(name).contains("password protected"), "{c:?}");
    }
    assert_eq!(f.hits("weiter"), ["z-good.docx"]);
    assert_eq!(f.hits("versteckt"), ["y-amplified.pdf"]);
    let again = f.index();
    assert_eq!((again.indexed, again.skipped), (0, 0));
    f.put("d-cut.docx", &docx(&["repariert"], ""));
    assert_eq!(f.index().indexed, 1);
    assert_eq!(f.hits("repariert"), ["d-cut.docx"]);
}

#[test]
fn limits_and_exclusions_apply_to_documents() {
    let long = "x".repeat(1 << 20);
    let cells = r#"<row><c t="s"><v>0</v></c></row>"#.repeat(5000);
    let f = fx(&[
        ("big.txt", vec![b'a'; 5000]),
        (
            "big.pdf",
            pdf(&[&"wort ".repeat(3000), &"ende ".repeat(3000)]),
        ),
        ("wide.xlsx", xlsx("Vorne", &[&long], &cells)),
        ("privat/x.pdf", pdf(&["wort"])),
    ]);
    fs::File::create(f.tree.join("huge.pdf"))
        .unwrap()
        .set_len(extract::MAX_FILE as u64 + 1)
        .unwrap();
    f.ix().add_exclude("privat").unwrap();
    f.on(Some(1024));
    let c = f.index();
    assert_eq!((c.indexed, c.skipped, c.errors), (2, 0, 0), "{c:?}");
    assert!(c.bytes < (extract::MAX_TEXT + 100_000) as u64, "{c:?}");
    assert_eq!(f.hits("wort ende"), ["big.pdf"]);
    assert_eq!(f.hits("vorne"), ["wide.xlsx"]);
    f.ix().set_root_options(f.root, false, None).unwrap();
    assert!(f.hits("wort").is_empty());
}

#[test]
fn an_index_from_before_documents_is_kept_and_completed() {
    let f = fx(&[
        ("notes.txt", b"plain words".to_vec()),
        ("data.txt", b"bin\0ary".to_vec()),
        ("report.pdf", pdf(&["quarterly figures"])),
        ("wide.txt", utf16("sixteen bits", true)),
    ]);
    f.on(None);
    f.index();
    f.ix().save_search("Mine", &Query::default()).unwrap();
    {
        let c = rusqlite::Connection::open(f.data.join("index.db")).unwrap();
        c.execute_batch(
            "DELETE FROM content_fts WHERE rowid IN (SELECT id FROM entries WHERE name IN ('report.pdf', 'wide.txt'));
             DELETE FROM content_state WHERE id IN (SELECT id FROM entries WHERE name = 'report.pdf');
             UPDATE content_state SET indexed = 0 WHERE id IN (SELECT id FROM entries WHERE name = 'wide.txt');
             PRAGMA user_version = 2;",
        )
        .unwrap();
    }
    assert_eq!(f.hits("plain"), ["notes.txt"]);
    assert!(f.hits("quarterly").is_empty() && f.hits("sixteen").is_empty());
    let w = Watcher::start(&f.data, WatchOptions::default(), None).unwrap();
    f.until("quarterly", &["report.pdf"]);
    f.until("sixteen", &["wide.txt"]);
    assert!(w.wait_idle(Duration::from_secs(20)));
    assert_eq!(w.status().totals.content, 2);
    drop(w);
    assert_eq!(f.ix().saved().unwrap().len(), 1);
    assert_eq!((f.index().indexed, f.index().binary), (0, 0));
}

#[test]
fn watcher_keeps_document_contents_up_to_date() {
    let f = fx(&[("old.docx", docx(&["bestehend"], ""))]);
    f.on(None);
    f.index();
    let opts = WatchOptions {
        debounce: Duration::from_millis(100),
        ..Default::default()
    };
    let w = Watcher::start(&f.data, opts, None).unwrap();
    assert!(w.wait_idle(Duration::from_secs(20)));
    f.put("new.pdf", &pdf(&["Erstfassung"]));
    f.until("erstfassung", &["new.pdf"]);
    f.put("new.pdf", &pdf(&["Zweite Fassung, etwas mehr"]));
    f.until("zweite", &["new.pdf"]);
    assert!(f.hits("erstfassung").is_empty());
    f.put("~download.tmp", &docx(&["Umbenannt"], ""));
    std::thread::sleep(Duration::from_millis(400));
    assert!(w.wait_idle(Duration::from_secs(20)));
    fs::rename(f.tree.join("~download.tmp"), f.tree.join("final.docx")).unwrap();
    f.until("umbenannt", &["final.docx"]);
    fs::rename(f.tree.join("final.docx"), f.tree.join("final.old")).unwrap();
    f.until("umbenannt", &[]);
    f.put("broken.docx", b"PK broken");
    let t = Instant::now();
    while w.status().totals.skipped == 0 {
        assert!(t.elapsed() < Duration::from_secs(20), "{:?}", w.status());
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(w.status().errors, 0, "{:?}", w.status());
    fs::remove_file(f.tree.join("new.pdf")).unwrap();
    f.until("zweite", &[]);
    assert_eq!(f.hits("bestehend"), ["old.docx"]);
}

#[test]
fn stopped_content_run_is_finished_by_the_next_one() {
    let f = fx(&[("a.docx", docx(&["Fortsetzung"], ""))]);
    service::index(&f.data, None, &AtomicBool::new(false), &mut |_| {}).unwrap();
    f.on(None);
    let mut ix = f.ix();
    let root = ix.root(f.root).unwrap();
    let c = ix.index_content(&root, &AtomicBool::new(true)).unwrap();
    assert!(c.cancelled && c.indexed == 0, "{c:?}");
    assert_eq!(f.index().indexed, 1);
    assert_eq!(f.hits("fortsetzung"), ["a.docx"]);
}
