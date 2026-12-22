mod common;
use common::*;
use openindex_core::extract::{extract, Format, SegKind, Unit};
use std::path::Path;

fn run(p: &Path) -> openindex_core::extract::Outcome {
    let f = Format::of(p).unwrap();
    extract(
        f,
        &p.file_name().unwrap().to_string_lossy(),
        &std::fs::read(p).unwrap(),
    )
}

#[test]
fn docx_paragraphs_pages_and_title() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("a.docx");
    docx(
        &p,
        "Lease & Terms",
        &[
            P::Text("First paragraph about rent."),
            P::Text("Second <one>."),
            P::PageBreak,
            P::Text("Third on page two."),
        ],
    );
    let e = run(&p).unwrap();
    assert_eq!(e.title.as_deref(), Some("Lease & Terms"));
    assert_eq!(e.segments.len(), 2);
    assert_eq!(e.segments[0].kind, SegKind::Page);
    assert_eq!(
        e.segments[0].text,
        "First paragraph about rent.\nSecond <one>."
    );
    assert_eq!(e.segments[1].text, "Third on page two.");
    assert_eq!(e.segments[1].base, 3);
    assert_eq!(e.segments[1].unit, Some(Unit::Paragraph));
}

#[test]
fn docx_without_breaks_is_one_section() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("b.docx");
    docx(&p, "", &[P::Text("Only text."), P::Text("More.")]);
    let e = run(&p).unwrap();
    assert_eq!(e.segments.len(), 1);
    assert_eq!(e.segments[0].kind, SegKind::Section);
    assert_eq!(e.title, None);
}

#[test]
fn xlsx_sheets_rows_shared_and_inline_strings() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("budget.xlsx");
    xlsx(
        &p,
        &[
            (
                "Budget",
                vec![
                    (1, vec!["Item", "Cost"]),
                    (4, vec!["Solar panels", "12500"]),
                ],
            ),
            ("Notes", vec![(2, vec!["Approved by board"])]),
        ],
    );
    let e = run(&p).unwrap();
    assert_eq!(e.segments.len(), 2);
    assert_eq!(e.segments[0].label, "Budget");
    assert_eq!(e.segments[0].kind, SegKind::Sheet);
    assert_eq!(e.segments[0].text, "Item\tCost\n\n\nSolar panels\t12500");
    assert_eq!(e.segments[1].base, 2);
    assert_eq!(e.segments[1].text, "Approved by board");
}

#[test]
fn pptx_slides_in_presentation_order() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("deck.pptx");
    pptx(
        &p,
        &[
            &["Kickoff", "Goals for 2027"],
            &["Risks"],
            &["Budget summary"],
        ],
    );
    let e = run(&p).unwrap();
    let t: Vec<&str> = e.segments.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(t, ["Kickoff\nGoals for 2027", "Risks", "Budget summary"]);
    assert_eq!(e.segments[2].kind, SegKind::Slide);
    assert_eq!(e.segments[2].label, "3");
}

#[test]
fn odf_text_sheet_and_presentation() {
    let d = tempfile::tempdir().unwrap();
    let t = d.path().join("brief.odt");
    odt(
        &t,
        "Kurzbericht",
        &[
            P::Text("Die Heizung  wurde ersetzt."),
            P::PageBreak,
            P::Text("Kosten folgen."),
        ],
    );
    let e = run(&t).unwrap();
    assert_eq!(e.title.as_deref(), Some("Kurzbericht"));
    assert_eq!(e.segments.len(), 2);
    assert_eq!(e.segments[0].text, "Die Heizung  wurde ersetzt.");
    assert_eq!(e.segments[1].base, 2);
    let s = d.path().join("liste.ods");
    ods(
        &s,
        &[(
            "Inventar",
            vec![(1, vec!["Pumpe", "3"]), (5, vec!["Ventil", "8"])],
        )],
    );
    let e = run(&s).unwrap();
    assert_eq!(e.segments[0].label, "Inventar");
    assert_eq!(e.segments[0].text, "Pumpe\t3\n\n\n\nVentil\t8");
    let pr = d.path().join("folien.odp");
    odp(&pr, &[&["Agenda"], &["Wärmepumpe", "Ergebnisse"]]);
    let e = run(&pr).unwrap();
    assert_eq!(e.segments.len(), 2);
    assert_eq!(e.segments[1].text, "Wärmepumpe\nErgebnisse");
    assert!(!e.segments.iter().any(|s| s.text.contains("speaker notes")));
}

#[test]
fn pdf_text_pages_and_scanned_pdf() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("report.pdf");
    pdf(
        &p,
        "Annual Report",
        &[
            "Revenue grew by 12 percent.\nCosts were stable.",
            "Outlook for 2027 is positive.",
        ],
    );
    let e = run(&p).unwrap();
    assert_eq!(e.title.as_deref(), Some("Annual Report"));
    assert_eq!(e.segments.len(), 2);
    assert!(
        e.segments[0].text.contains("Revenue grew by 12 percent."),
        "{:?}",
        e.segments[0].text
    );
    assert!(e.segments[1].text.contains("Outlook for 2027"));
    assert_eq!(e.segments[1].kind, SegKind::Page);
    let s = d.path().join("scan.pdf");
    pdf(&s, "", &["", ""]);
    let err = run(&s).unwrap_err();
    assert_eq!(err.status, "no_text");
    assert_eq!(err.detail, "no text layer, OCR not done");
}

#[test]
fn pdf_positioned_text_keeps_lines_and_words_apart() {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream, StringFormat};
    let lit = |s: &str| Object::String(s.as_bytes().to_vec(), StringFormat::Literal);
    let r = |v: f64| Object::Real(v);
    let mut ops = vec![
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec!["F1".into(), 12.into()]),
        Operation::new("Td", vec![72.into(), 740.into()]),
        Operation::new("Tj", vec![lit("Service schedule")]),
        Operation::new("Td", vec![0.into(), (-16).into()]),
        Operation::new("Tj", vec![lit("The compressor")]),
        Operation::new("Td", vec![90.into(), 0.into()]),
        Operation::new("Tj", vec![lit("interval")]),
        Operation::new("ET", vec![]),
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec!["F1".into(), 1.into()]),
        Operation::new(
            "Tm",
            vec![r(10.0), r(0.0), r(0.0), r(10.0), r(72.0), r(700.0)],
        ),
        Operation::new(
            "TJ",
            vec![Object::Array(vec![
                lit("Kern"),
                (-20).into(),
                lit("ing"),
                (-250).into(),
                lit("works"),
            ])],
        ),
        Operation::new("ET", vec![]),
    ];
    for (i, c) in "glyphs".chars().enumerate() {
        ops.push(Operation::new("BT", vec![]));
        ops.push(Operation::new("Tf", vec!["F1".into(), 10.into()]));
        ops.push(Operation::new(
            "Tm",
            vec![
                r(1.0),
                r(0.0),
                r(0.0),
                r(1.0),
                r(72.0 + 5.5 * i as f64),
                r(680.0),
            ],
        ));
        ops.push(Operation::new("Tj", vec![lit(&c.to_string())]));
        ops.push(Operation::new("ET", vec![]));
    }
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let res = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let cid = doc.add_object(Stream::new(
        dictionary! {},
        Content { operations: ops }.encode().unwrap(),
    ));
    let pid = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "Contents" => cid, "Resources" => res, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()] });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => vec![pid.into()], "Count" => 1 },
        ),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("positioned.pdf");
    doc.save(&p).unwrap();
    let e = run(&p).unwrap();
    let t = &e.segments[0].text;
    assert_eq!(
        t.lines().collect::<Vec<_>>(),
        [
            "Service schedule",
            "The compressor interval",
            "Kerning works",
            "glyphs"
        ],
        "{t:?}"
    );
}

#[test]
fn broken_and_legacy_files_report_problems() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("broken.docx");
    write(&p, "not a zip");
    assert_eq!(run(&p).unwrap_err().status, "error");
    let p = d.path().join("broken.pdf");
    write(&p, "%PDF-1.4 garbage");
    assert_eq!(run(&p).unwrap_err().status, "error");
    let p = d.path().join("old.doc");
    std::fs::write(&p, [0xD0, 0xCF, 0x11, 0xE0, 0, 0]).unwrap();
    assert_eq!(run(&p).unwrap_err().status, "unsupported");
}

#[test]
fn html_markdown_csv() {
    let d = tempfile::tempdir().unwrap();
    let h = d.path().join("page.html");
    write(&h, "<html><head><title>Garden plan</title></head><body><p>Plant tomatoes in May.</p><script>var x=1;</script></body></html>");
    let e = run(&h).unwrap();
    assert_eq!(e.title.as_deref(), Some("Garden plan"));
    assert_eq!(e.segments[0].text, "Plant tomatoes in May.");
    let m = d.path().join("notes.md");
    write(&m, "# Meeting notes\n\nDiscussed the roof.\n");
    assert_eq!(run(&m).unwrap().title.as_deref(), Some("Meeting notes"));
    let c = d.path().join("t.csv");
    write(&c, "name,city\n\"Muster, Max\",Bern\n");
    assert_eq!(
        run(&c).unwrap().segments[0].text,
        "name\tcity\nMuster, Max\tBern"
    );
}

fn read(name: &str, bytes: &[u8]) -> openindex_core::extract::Outcome {
    extract(Format::of(Path::new(name)).unwrap(), name, bytes)
}

#[test]
fn pptx_speaker_notes_name_their_slide() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("deck.pptx");
    pptx_notes(
        &p,
        &[&["Kickoff"], &["Risks"], &["Budget"]],
        &[(2, "Mention the quasarfluff supplier")],
    );
    let e = run(&p).unwrap();
    assert_eq!(e.pages, 3);
    assert_eq!(e.segments.len(), 4);
    assert_eq!(e.segments[1].text, "Risks");
    assert_eq!(e.segments[3].kind, SegKind::Notes);
    assert_eq!(e.segments[3].label, "2");
    assert_eq!(e.segments[3].text, "Mention the quasarfluff supplier");
}

#[test]
fn epub_chapters_in_reading_order_without_scripts() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("book.epub");
    epub(
        &p,
        "Garten & Haus",
        &["<h1>Eins</h1><p>Tomaten&#160;giessen</p>", "<p>Zwei</p>"],
        Some("OEBPS/fonts/a.otf"),
    );
    let e = run(&p).unwrap();
    assert_eq!(e.title.as_deref(), Some("Garten & Haus"));
    assert_eq!(e.segments.len(), 2);
    assert_eq!(e.segments[0].kind, SegKind::Chapter);
    assert_eq!(
        e.segments[0].text.replace('\u{a0}', " "),
        "Eins\nTomaten giessen"
    );
    assert_eq!(e.segments[1].label, "2");
    epub(&p, "", &["<p>x</p>"], Some("OEBPS/text/ch%201.xhtml"));
    assert_eq!(run(&p).unwrap_err().status, "encrypted");
    zip_file(&p, &[("mimetype", "application/epub+zip".into())]);
    assert_eq!(run(&p).unwrap_err().status, "error");
}

#[test]
fn an_epub_that_unpacks_to_too_much_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("bomb.epub");
    let big = format!("<!--{}--><p>x</p>", "a".repeat(60 * 1024 * 1024));
    let ch: Vec<&str> = (0..5).map(|_| big.as_str()).collect();
    epub(&p, "", &ch, None);
    assert!(std::fs::metadata(&p).unwrap().len() < 1024 * 1024);
    assert_eq!(run(&p).unwrap_err().status, "too_large");
}

#[test]
fn eml_headers_body_and_attachments() {
    let d = tempfile::tempdir().unwrap();
    let sheet = d.path().join("b.xlsx");
    xlsx(&sheet, &[("Budget", vec![(1, vec!["Solar panels"])])]);
    let inner = eml(
        "Inner",
        "Inner body text",
        &[("deep.txt", b"deepest words")],
    );
    let m = eml(
        "=?utf-8?Q?Offerte_W=C3=A4rmepumpe?=",
        "Guten Tag\r\nAnbei die Offerte.",
        &[
            ("../../list.txt", b"first line\nsecond line"),
            ("budget.xlsx", &std::fs::read(&sheet).unwrap()),
            ("photo.jpg", b"\xff\xd8 not text"),
            ("broken.docx", b"PK nothing"),
            ("fwd.eml", &inner),
        ],
    );
    let e = read("mail.eml", &m).unwrap();
    assert_eq!(e.title.as_deref(), Some("Offerte Wärmepumpe"));
    let head = &e.segments[0].text;
    for s in [
        "Subject: Offerte Wärmepumpe",
        "From: Anna Muster <anna@example.org>",
        "To: Ben <ben@example.org>, info@example.org",
        "Cc: Cleo <cleo@example.org>",
        "Date: 2026-03-12 10:15",
        "Attachments: list.txt, budget.xlsx, photo.jpg, broken.docx, fwd.eml",
        "Anbei die Offerte.",
    ] {
        assert!(head.contains(s), "{s} in {head}");
    }
    let labels: Vec<&str> = e.segments[1..].iter().map(|s| s.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "list.txt",
            "budget.xlsx › Budget",
            "fwd.eml",
            "fwd.eml › deep.txt"
        ]
    );
    assert!(e.segments[1..]
        .iter()
        .all(|s| s.kind == SegKind::Attachment));
    assert_eq!(e.segments[1].text, "first line\nsecond line");
    let note = e.note.unwrap();
    assert!(
        note.contains("broken.docx") && !note.contains("photo.jpg"),
        "{note}"
    );
}

#[test]
fn eml_html_body_is_reduced_to_text() {
    let m = b"From: a@example.org\nSubject: Hi\nContent-Type: text/html; charset=iso-8859-1\n\n<html><head><style>p{}</style></head><body><p>Gr\xfcezi</p><img src=\"https://tracker.example/x.png\"><script>alert(1)</script></body></html>";
    let t = &read("a.eml", m).unwrap().segments[0].text;
    assert!(t.ends_with("Grüezi"), "{t}");
    assert!(!t.contains("tracker") && !t.contains("alert"), "{t}");
    assert_eq!(read("a.eml", b"").unwrap_err().status, "error");
    assert_eq!(read("a.eml", b"just words").unwrap_err().status, "error");
}

#[test]
fn hostile_mail_nesting_is_bounded() {
    let mut m = eml("Level 0", "text", &[]);
    for i in 1..8 {
        m = eml(&format!("Level {i}"), "text", &[("next.eml", &m)]);
    }
    let e = read("a.eml", &m).unwrap();
    assert_eq!(e.segments.len(), 4);
    assert!(e.note.unwrap().contains("nested too deeply"));

    let deep: String = "Subject: x\nContent-Type: message/rfc822\n\n".repeat(400);
    assert!(read("a.eml", deep.as_bytes()).is_ok());
    let deep: String = "Subject: x\nContent-Type: message/rfc822\n\n".repeat(200_000);
    assert_eq!(read("a.eml", deep.as_bytes()).unwrap_err().status, "error");

    let mut multi = String::from("Subject: x\n");
    for i in 0..50_000 {
        multi.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=\"b{i}\"\n\n--b{i}\n"
        ));
    }
    let t = std::time::Instant::now();
    let _ = read("a.eml", multi.as_bytes());
    let many: Vec<(String, &[u8])> = (0..150)
        .map(|i| (format!("{i}.txt"), &b"word"[..]))
        .collect();
    let many: Vec<(&str, &[u8])> = many.iter().map(|(n, b)| (n.as_str(), *b)).collect();
    let e = read("a.eml", &eml("x", "y", &many)).unwrap();
    assert_eq!(e.segments.len(), 101);
    assert!(e.note.unwrap().contains("limit"));
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn props(header: usize, list: &[(u32, u64)]) -> Vec<u8> {
    let mut b = vec![0u8; header];
    for (k, v) in list {
        b.extend(k.to_le_bytes());
        b.extend([0; 4]);
        b.extend(v.to_le_bytes());
    }
    b
}

fn msg_file(put: &[(&str, Vec<u8>)]) -> Vec<u8> {
    use std::io::Write;
    let mut f = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).unwrap();
    for (path, data) in put {
        if let Some((dir, _)) = path.rsplit_once('/').filter(|(d, _)| !d.is_empty()) {
            f.create_storage_all(dir).unwrap();
        }
        f.create_stream(path).unwrap().write_all(data).unwrap();
    }
    f.flush().unwrap();
    f.into_inner().into_inner()
}

#[test]
fn msg_headers_body_and_attachments() {
    let sent = (1_773_310_500_000u64 + 11_644_473_600_000) * 10_000;
    let a = "/__attach_version1.0_#00000000";
    let i = "/__attach_version1.0_#00000001/__substg1.0_3701000D";
    let r = "/__recip_version1.0_#00000000";
    let c = "/__recip_version1.0_#00000001";
    let at = |d: &str, n: &str| format!("{d}/{n}");
    let list = [
        (
            "/__properties_version1.0".into(),
            props(32, &[(0x0039_0040, sent)]),
        ),
        (
            "/__substg1.0_0037001F".into(),
            utf16("Kündigung Mietvertrag"),
        ),
        ("/__substg1.0_0C1A001F".into(), utf16("Anna")),
        ("/__substg1.0_5D01001F".into(), utf16("anna@example.org")),
        ("/__substg1.0_1000001F".into(), utf16("Der Vertrag endet.")),
        (at(r, "__substg1.0_3001001F"), utf16("Ben")),
        (at(r, "__substg1.0_39FE001F"), utf16("ben@example.org")),
        (
            at(c, "__properties_version1.0"),
            props(8, &[(0x0C15_0003, 2)]),
        ),
        (at(c, "__substg1.0_3001001E"), b"Cl\xe9o".to_vec()),
        (at(a, "__substg1.0_3707001F"), utf16("notes.txt")),
        (at(a, "__substg1.0_37010102"), b"plain attachment".to_vec()),
        (at(i, "__properties_version1.0"), props(24, &[])),
        (at(i, "__substg1.0_0037001F"), utf16("Inner")),
        (
            at(i, "__substg1.0_10130102"),
            b"<p>inner <b>html</b></p>".to_vec(),
        ),
    ];
    let list: Vec<(&str, Vec<u8>)> = list.iter().map(|(p, b)| (p.as_str(), b.clone())).collect();
    let bytes = msg_file(&list);
    let e = read("a.msg", &bytes).unwrap();
    assert_eq!(e.title.as_deref(), Some("Kündigung Mietvertrag"));
    let t = &e.segments[0].text;
    for s in [
        "From: Anna <anna@example.org>",
        "To: Ben <ben@example.org>",
        "Cc: Cléo",
        "Date: 2026-03-12 10:15:00 UTC",
        "Attachments: notes.txt, message.msg",
        "Der Vertrag endet.",
    ] {
        assert!(t.contains(s), "{s} in {t}");
    }
    assert_eq!(e.segments[1].text, "plain attachment");
    assert_eq!(e.segments[2].label, "message.msg");
    assert!(e.segments[2].text.ends_with("inner html"));
    for cut in [0, 100, 600, 2000, bytes.len() / 2] {
        let _ = read("a.msg", &bytes[..cut]);
    }
    assert_eq!(read("a.msg", b"no").unwrap_err().status, "error");
    assert_eq!(
        read("a.msg", &msg_file(&[("/x", vec![1])]))
            .unwrap_err()
            .status,
        "error"
    );
}
