mod common;

use common::{docx_part, make_zip};
use opentranslate_core::formats::{detect, extract, rebuild, Doc, Format, State, Target};
use std::path::Path;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn rels(list: &[(&str, &str, &str)]) -> String {
    let rows: String = list
        .iter()
        .map(|(id, kind, to)| {
            format!(r#"<Relationship Id="{id}" Type="{REL}/{kind}" Target="{to}"/>"#)
        })
        .collect();
    format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rows}</Relationships>"#
    )
}

fn t(s: &str) -> Option<Target> {
    Some(Target {
        text: s.into(),
        state: State::Translated,
    })
}

fn texts(d: &Doc) -> Vec<&str> {
    d.units.iter().map(|u| u.text.as_str()).collect()
}

fn code(f: Format, bytes: &[u8]) -> &'static str {
    extract(f, bytes).unwrap_err().code
}

fn unchanged(f: Format, bytes: &[u8], names: &[&str]) {
    let n = extract(f, bytes).unwrap().units.len();
    let out = rebuild(f, bytes, &vec![None; n], "de").unwrap();
    for name in names {
        assert_eq!(docx_part(&out, name), docx_part(bytes, name), "{name}");
    }
}

fn xlsx(sst: &str, sheet: &str) -> Vec<u8> {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    make_zip(&[
        ("[Content_Types].xml", "<Types/>"),
        (
            "_rels/.rels",
            &rels(&[("r", "officeDocument", "/xl/workbook.xml")]),
        ),
        (
            "xl/workbook.xml",
            &format!(
                r#"<x:workbook xmlns:x="{main}" xmlns:r="{REL}"><x:sheets><x:sheet name="Data &amp; more" sheetId="7" r:id="rId1"/></x:sheets></x:workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            &rels(&[
                ("rId1", "worksheet", "worksheets/sheet1.xml"),
                ("rId2", "sharedStrings", "/xl/sharedStrings.xml"),
            ]),
        ),
        (
            "xl/worksheets/_rels/sheet1.xml.rels",
            &rels(&[("t", "table", "../tables/table1.xml")]),
        ),
        (
            "xl/tables/table1.xml",
            &format!(r#"<table xmlns="{main}" ref="A5:B7" totalsRowCount="1"/>"#),
        ),
        (
            "xl/sharedStrings.xml",
            &format!("\u{feff}<x:sst xmlns:x=\"{main}\">{sst}</x:sst>"),
        ),
        (
            "xl/worksheets/sheet1.xml",
            &format!(r#"<worksheet xmlns="{main}"><sheetData>{sheet}</sheetData></worksheet>"#),
        ),
    ])
}

const SST: &str = r#"<x:si><x:t>Unused text</x:t></x:si><x:si><x:t>Line one&#10;line &quot;two&quot;</x:t></x:si><x:si/><x:si><x:r><x:t xml:space="preserve">This is </x:t></x:r><x:r><x:rPr><x:b/></x:rPr><x:t>bo</x:t></x:r><x:r><x:rPr><x:b/></x:rPr><x:t>ld</x:t></x:r><x:rPh sb="0" eb="1"><x:t>ruby</x:t></x:rPh></x:si><x:si><x:t>Header</x:t></x:si><x:si><x:t>Total</x:t></x:si><x:si><x:t>Formula result</x:t></x:si>"#;
const SHEET: &str = r#"<row><c t="s"><v>1</v></c><c><v>3</v></c><c t="s"><v>3</v></c></row><row r="5"><c r="A5" t="s"><v>4</v></c><c r="D5" t="s"><v>4</v></c></row><row r="7"><c r="B7" t="s"><v>5</v></c></row><row r="9"><c r="A9" t="str"><f>"Hello"&amp;A1</f><v>Hello there</v></c><c r="B9" t="s"><f>A2</f><v>6</v></c><c r="AB9" t="inlineStr"><is><t>Inline text</t></is></c><c r="AC9" t="s"><v>1</v></c><c r="AD9" t="s"><v>99</v></c></row>"#;

#[test]
fn xlsx_cells_only() {
    let b = xlsx(SST, SHEET);
    assert_eq!(detect(Path::new("a.XLSX"), &b).unwrap(), Format::Xlsx);
    let d = extract(Format::Xlsx, &b).unwrap();
    assert_eq!(
        texts(&d),
        ["Line one\nline \"two\"", "This is ⟦1⟧bold", "Inline text"]
    );
    let ctx: Vec<&str> = d.units.iter().map(|u| u.context.as_str()).collect();
    assert_eq!(ctx, ["Data & more!A1", "Data & more!C1", "Data & more!AB9"]);
    let parts = ["xl/sharedStrings.xml", "xl/worksheets/sheet1.xml"];
    unchanged(Format::Xlsx, &b, &parts);
    let out = rebuild(
        Format::Xlsx,
        &b,
        &[t("Zeile 1\n<zwei>"), t("Das ist ⟦1⟧fett "), t("Text")],
        "de",
    )
    .unwrap();
    let want = SST
        .replace("Line one&#10;line &quot;two&quot;", "Zeile 1\n&lt;zwei&gt;")
        .replace("This is ", "Das ist ")
        .replace("<x:t>bo<", "<x:t xml:space=\"preserve\">fett <")
        .replace("<x:t>ld<", "<x:t><")
        .replace(r#"<x:rPh sb="0" eb="1"><x:t>ruby</x:t></x:rPh>"#, "");
    let got = docx_part(&out, parts[0]);
    assert!(got.starts_with('\u{feff}') && got.contains(&want), "{got}");
    let sheet = docx_part(&out, parts[1]);
    assert!(
        sheet.contains(&SHEET.replace("Inline text", "Text")),
        "{sheet}"
    );
    let long = "x".repeat(32_768);
    assert_eq!(
        rebuild(Format::Xlsx, &b, &[t(&long), None, None], "de")
            .unwrap_err()
            .code,
        "too_long"
    );
}

fn pptx(slide: &str, notes: &str) -> Vec<u8> {
    let ns = format!(
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="{REL}""#
    );
    let wrap = |root: &str, body: &str| {
        format!("<p:{root} {ns}><p:cSld><p:txBody>{body}</p:txBody></p:cSld></p:{root}>")
    };
    make_zip(&[
        (
            "_rels/.rels",
            &rels(&[("r", "officeDocument", "ppt/presentation.xml")]),
        ),
        (
            "ppt/presentation.xml",
            &format!(
                r#"<p:presentation {ns}><p:sldIdLst><p:sldId id="256" r:id="r9"/><p:sldId id="257" r:id="r2"/></p:sldIdLst></p:presentation>"#
            ),
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            &rels(&[
                ("r2", "slide", "slides/slide1.xml"),
                ("r9", "slide", "slides/slide2.xml"),
            ]),
        ),
        (
            "ppt/slides/slide1.xml",
            &wrap("sld", "<a:p><a:r><a:t>Last slide</a:t></a:r></a:p>"),
        ),
        ("ppt/slides/slide2.xml", &wrap("sld", slide)),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            &rels(&[("n", "notesSlide", "../notesSlides/notesSlide1.xml")]),
        ),
        ("ppt/notesSlides/notesSlide1.xml", &wrap("notes", notes)),
    ])
}

#[test]
fn pptx_slides_and_notes() {
    let slide = r#"<a:p><a:pPr lvl="1"/><a:r><a:rPr lang="en-US" dirty="0"/><a:t>Some </a:t></a:r><a:r><a:rPr lang="en-US" err="1"/><a:t>wrods</a:t></a:r><a:br/><a:r><a:rPr lang="en-US" b="1"><a:hlinkClick r:id="r1"/></a:rPr><a:t>bold</a:t></a:r><a:fld id="{1}" type="slidenum"><a:rPr/><a:t>Number</a:t></a:fld><a:endParaRPr lang="en-US"/></a:p><a:p><a:r><a:t>42</a:t></a:r></a:p><a:p/>"#;
    let b = pptx(slide, "<a:p><a:r><a:t>Speak slowly.</a:t></a:r></a:p>");
    let d = extract(Format::Pptx, &b).unwrap();
    assert_eq!(
        texts(&d),
        ["Some wrods⟦1⟧bold", "Speak slowly.", "Last slide"]
    );
    let ctx: Vec<&str> = d.units.iter().map(|u| u.context.as_str()).collect();
    assert_eq!(ctx, ["slide 1", "slide 1 notes", "slide 2"]);
    let parts = ["ppt/slides/slide2.xml", "ppt/notesSlides/notesSlide1.xml"];
    unchanged(Format::Pptx, &b, &parts);
    let out = rebuild(
        Format::Pptx,
        &b,
        &[t("Einige\nWörter⟦1⟧fett"), None, None],
        "de",
    )
    .unwrap();
    let want = slide
        .replace(">Some <", ">Einige Wörter<")
        .replace(">wrods<", "><")
        .replace(">bold<", ">fett<");
    let got = docx_part(&out, parts[0]);
    assert!(got.contains(&want), "{got}");
    assert_eq!(docx_part(&out, parts[1]), docx_part(&b, parts[1]));
}

fn odt(body: &str, manifest: &str) -> Vec<u8> {
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0""#;
    make_zip(&[
        ("mimetype", "application/vnd.oasis.opendocument.text"),
        (
            "content.xml",
            &format!("<office:document-content {ns}><office:body><office:text>{body}</office:text></office:body></office:document-content>"),
        ),
        (
            "styles.xml",
            &format!("<office:document-styles {ns}><text:p>Page header</text:p></office:document-styles>"),
        ),
        ("META-INF/manifest.xml", manifest),
    ])
}

#[test]
fn odt_paragraphs_notes_and_boxes() {
    let body = r#"<text:tracked-changes><text:p>Deleted text</text:p></text:tracked-changes><text:p text:style-name="P1"><text:span text:style-name="T1">It&apos;s  whole<text:soft-page-break/></text:span></text:p><text:p>A <text:span text:style-name="T2">red</text:span> car<text:note><text:note-citation>1</text:note-citation><text:note-body><text:p>Foot &quot;note&quot;</text:p></text:note-body></text:note> drives<office:annotation><text:p>Remark</text:p></office:annotation> on<text:s text:c="2"/>and <text:page-number>1</text:page-number>.</text:p><text:p><draw:frame><draw:text-box><text:p>Boxed</text:p></draw:text-box></draw:frame></text:p><text:p/>"#;
    let b = odt(body, "<manifest/>");
    let d = extract(Format::Odt, &b).unwrap();
    assert_eq!(
        texts(&d),
        [
            "It's whole",
            "A ⟦1⟧red⟦2⟧ car⟦3⟧ drives⟦4⟧ on⟦5⟧and ⟦6⟧.",
            "Foot \"note\"",
            "Boxed",
            "Page header"
        ]
    );
    unchanged(Format::Odt, &b, &["content.xml", "styles.xml"]);
    let none = || None;
    let out = rebuild(
        Format::Odt,
        &b,
        &[none(), none(), t("Fuss  note\n\tEnde &"), none(), none()],
        "de",
    )
    .unwrap();
    let want = body.replace(
        "Foot &quot;note&quot;",
        r#"Fuss <text:s text:c="1"/>note<text:line-break/><text:tab/>Ende &amp;"#,
    );
    let got = docx_part(&out, "content.xml");
    assert!(got.contains(&want), "{got}");
    let out = rebuild(
        Format::Odt,
        &b,
        &[
            t("Ganz"),
            t("Ein Auto⟦3⟧, ⟦1⟧rot⟦2⟧⟦4⟧⟦5⟧, ⟦6⟧."),
            t("Fussnote"),
            t("Kasten"),
            t("Kopf"),
        ],
        "de",
    )
    .unwrap();
    let got = docx_part(&out, "content.xml");
    for w in [
        r#"<text:span text:style-name="T1">Ganz<text:soft-page-break/></text:span>"#,
        r#"<text:p>Ein Auto<text:note><text:note-citation>1</text:note-citation><text:note-body><text:p>Fussnote</text:p></text:note-body></text:note>, <text:span text:style-name="T2">rot</text:span><office:annotation><text:p>Remark</text:p></office:annotation><text:s text:c="2"/>, <text:page-number>1</text:page-number>.</text:p>"#,
        "<text:p>Kasten</text:p>",
        "<text:p>Deleted text</text:p>",
    ] {
        assert!(got.contains(w), "{w}\n{got}");
    }
    assert!(docx_part(&out, "styles.xml").contains("<text:p>Kopf</text:p>"));
    let e = rebuild(
        Format::Odt,
        &b,
        &[none(), t("⟦2⟧rot⟦1⟧ ⟦3⟧⟦4⟧⟦5⟧⟦6⟧"), none(), none(), none()],
        "de",
    );
    assert_eq!(e.unwrap_err().code, "tags_order");
}

#[test]
fn refuses_what_it_cannot_read() {
    for f in [Format::Xlsx, Format::Pptx, Format::Odt] {
        assert_eq!(code(f, b"not a zip"), "bad_file");
        assert_eq!(code(f, b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"), "encrypted");
        assert_eq!(code(f, &make_zip(&[("a.txt", "x")])), "bad_file");
    }
    assert_eq!(code(Format::Pptx, &xlsx(SST, SHEET)), "bad_file");
    assert_eq!(code(Format::Xlsx, &pptx("", "")), "bad_file");
    assert_eq!(
        code(Format::Odt, &odt("", "<manifest:encryption-data/>")),
        "encrypted"
    );
    assert_eq!(
        code(
            Format::Odt,
            &make_zip(&[
                ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
                ("content.xml", "<a/>")
            ])
        ),
        "bad_file"
    );
    let dtd = r#"<!DOCTYPE x [<!ENTITY e SYSTEM "file:///etc/passwd">]><x>&e;</x>"#;
    assert_eq!(
        code(Format::Odt, &make_zip(&[("content.xml", dtd)])),
        "unsafe_xml"
    );
    let nested = "<text:note><text:p>x".repeat(300);
    assert_eq!(
        code(Format::Odt, &odt(&format!("<text:p>{nested}"), "")),
        "bad_file"
    );
    let bomb = "a".repeat(65 * 1024 * 1024);
    assert_eq!(
        code(
            Format::Odt,
            &make_zip(&[("content.xml", &format!("<a>{bomb}</a>"))])
        ),
        "too_large"
    );
}
