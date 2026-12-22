use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use std::io::Write;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub fn zip(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in parts {
        z.start_file(*name, opt).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn rels(items: &[(&str, &str, &str)]) -> String {
    let list: String = items
        .iter()
        .map(|(id, kind, target)| {
            format!(r#"<Relationship Id="{id}" Type="{REL}/{kind}" Target="{target}"/>"#)
        })
        .collect();
    format!("<Relationships>{list}</Relationships>")
}

pub fn docx(paragraphs: &[&str], footnote: &str) -> Vec<u8> {
    let p = |t: &str| format!(r#"<w:p><w:r><w:t xml:space="preserve">{t}</w:t></w:r></w:p>"#);
    let body: String = paragraphs.iter().map(|t| p(t)).collect();
    zip(&[
        (
            "_rels/.rels",
            &rels(&[("rId1", "officeDocument", "word/document2.xml")]),
        ),
        (
            "word/document2.xml",
            &format!(
                r#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#
            ),
        ),
        (
            "word/_rels/document2.xml.rels",
            &rels(&[("rId7", "footnotes", "footnotes.xml")]),
        ),
        (
            "word/footnotes.xml",
            &format!(r#"<w:footnotes xmlns:w="w">{}</w:footnotes>"#, p(footnote)),
        ),
    ])
}

pub fn xlsx(sheet: &str, shared: &[&str], rows: &str) -> Vec<u8> {
    let strings: String = shared
        .iter()
        .map(|s| format!("<si><t>{s}</t></si>"))
        .collect();
    zip(&[
        (
            "xl/workbook.xml",
            &format!(
                r#"<workbook xmlns:r="{REL}"><sheets><sheet name="{sheet}" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            &rels(&[
                ("rId1", "worksheet", "/xl/worksheets/sheet1.xml"),
                ("rId2", "sharedStrings", "sharedStrings.xml"),
            ]),
        ),
        ("xl/sharedStrings.xml", &format!("<sst>{strings}</sst>")),
        (
            "xl/worksheets/sheet1.xml",
            &format!("<worksheet><sheetData>{rows}</sheetData></worksheet>"),
        ),
    ])
}

pub fn pptx(slide: &str) -> Vec<u8> {
    zip(&[
        (
            "ppt/presentation.xml",
            &format!(
                r#"<p:presentation xmlns:p="p" xmlns:r="{REL}"><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst></p:presentation>"#
            ),
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            &rels(&[("rId2", "slide", "slides/slide1.xml")]),
        ),
        (
            "ppt/slides/slide1.xml",
            &format!(
                r#"<p:sld xmlns:p="p" xmlns:a="a"><a:p><a:r><a:t>{slide}</a:t></a:r></a:p></p:sld>"#
            ),
        ),
    ])
}

pub fn odf(body: &str) -> Vec<u8> {
    zip(&[
        ("META-INF/manifest.xml", "<manifest/>"),
        (
            "content.xml",
            &format!("<office:document-content>{body}</office:document-content>"),
        ),
    ])
}

pub fn pdf_doc(pages: &[&[u8]], compress: bool) -> Document {
    let mut doc = Document::with_version("1.5");
    let tree = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    });
    let kids: Vec<Object> = pages
        .iter()
        .map(|content| {
            let mut s = Stream::new(dictionary! {}, content.to_vec());
            if compress {
                s.compress().unwrap();
            }
            let content = doc.add_object(s);
            let page = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => tree, "Contents" => content,
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            });
            page.into()
        })
        .collect();
    let count = kids.len() as i64;
    doc.objects.insert(
        tree,
        dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }.into(),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    doc.trailer.set("Root", catalog);
    doc
}

pub fn pdf_page(text: &str) -> Vec<u8> {
    let bytes: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
    let operations = vec![
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec!["F1".into(), 11.into()]),
        Operation::new("Td", vec![50.into(), 780.into()]),
        Operation::new("Tj", vec![Object::string_literal(bytes)]),
        Operation::new("ET", vec![]),
    ];
    Content { operations }.encode().unwrap()
}

pub fn save(mut doc: Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

pub fn pdf(pages: &[&str]) -> Vec<u8> {
    let pages: Vec<Vec<u8>> = pages.iter().map(|t| pdf_page(t)).collect();
    let pages: Vec<&[u8]> = pages.iter().map(Vec::as_slice).collect();
    save(pdf_doc(&pages, true))
}

pub fn utf16(text: &str, little: bool) -> Vec<u8> {
    format!("\u{feff}{text}")
        .encode_utf16()
        .flat_map(|u| {
            if little {
                u.to_le_bytes()
            } else {
                u.to_be_bytes()
            }
        })
        .collect()
}
