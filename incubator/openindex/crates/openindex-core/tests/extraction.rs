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
