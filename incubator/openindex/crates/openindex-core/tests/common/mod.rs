#![allow(dead_code)]
use std::io::Write;
use std::path::Path;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn zip_file(path: &Path, parts: &[(&str, String)]) {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).unwrap();
    }
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in parts {
        z.start_file(*name, opt).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

const CT: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#;

fn core(title: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><cp:coreProperties xmlns:cp="x" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
        esc(title)
    )
}

pub enum P<'a> {
    Text(&'a str),
    PageBreak,
}

pub fn docx(path: &Path, title: &str, paras: &[P]) {
    let mut body = String::new();
    for p in paras {
        match p {
            P::Text(t) => body.push_str(&format!(
                r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
                esc(t)
            )),
            P::PageBreak => body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#),
        }
    }
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    zip_file(
        path,
        &[
            ("[Content_Types].xml", CT.into()),
            ("word/document.xml", doc),
            ("docProps/core.xml", core(title)),
        ],
    );
}

pub type Rows<'a> = Vec<(u32, Vec<&'a str>)>;

pub fn xlsx(path: &Path, sheets: &[(&str, Rows)]) {
    let mut shared: Vec<String> = Vec::new();
    let mut wb = String::from(
        r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>"#,
    );
    let mut rels = String::from(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    let mut parts: Vec<(String, String)> = Vec::new();
    for (i, (name, rows)) in sheets.iter().enumerate() {
        let n = i + 1;
        wb.push_str(&format!(
            r#"<sheet name="{}" sheetId="{n}" r:id="rId{n}"/>"#,
            esc(name)
        ));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{n}" Type="worksheet" Target="worksheets/sheet{n}.xml"/>"#
        ));
        let mut x = String::from(
            r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        );
        for (r, cells) in rows {
            x.push_str(&format!(r#"<row r="{r}">"#));
            for (c, v) in cells.iter().enumerate() {
                let col = (b'A' + c as u8) as char;
                if v.parse::<f64>().is_ok() {
                    x.push_str(&format!(r#"<c r="{col}{r}"><v>{v}</v></c>"#));
                } else if c % 2 == 0 {
                    shared.push(v.to_string());
                    x.push_str(&format!(
                        r#"<c r="{col}{r}" t="s"><v>{}</v></c>"#,
                        shared.len() - 1
                    ));
                } else {
                    x.push_str(&format!(
                        r#"<c r="{col}{r}" t="inlineStr"><is><t>{}</t></is></c>"#,
                        esc(v)
                    ));
                }
            }
            x.push_str("</row>");
        }
        x.push_str("</sheetData></worksheet>");
        parts.push((format!("xl/worksheets/sheet{n}.xml"), x));
    }
    wb.push_str("</sheets></workbook>");
    rels.push_str("</Relationships>");
    let mut ss = String::from(
        r#"<?xml version="1.0"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    );
    for s in &shared {
        ss.push_str(&format!("<si><t>{}</t></si>", esc(s)));
    }
    ss.push_str("</sst>");
    let mut all: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", CT.into()),
        ("xl/workbook.xml", wb),
        ("xl/_rels/workbook.xml.rels", rels),
        ("xl/sharedStrings.xml", ss),
    ];
    for (n, b) in &parts {
        all.push((n.as_str(), b.clone()));
    }
    zip_file(path, &all);
}

pub fn pptx(path: &Path, slides: &[&[&str]]) {
    pptx_notes(path, slides, &[]);
}

pub fn pptx_notes(path: &Path, slides: &[&[&str]], notes: &[(usize, &str)]) {
    let mut pres = String::from(
        r#"<?xml version="1.0"?><p:presentation xmlns:p="p" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst>"#,
    );
    let mut rels = String::from(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    let mut parts: Vec<(String, String)> = Vec::new();
    let n_slides = slides.len();
    for (i, lines) in slides.iter().enumerate() {
        let n = i + 1;
        let file = n_slides - i;
        pres.push_str(&format!(r#"<p:sldId id="{}" r:id="rId{n}"/>"#, 255 + n));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{n}" Type="slide" Target="slides/slide{file}.xml"/>"#
        ));
        let mut x = String::from(
            r#"<?xml version="1.0"?><p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:txBody>"#,
        );
        for l in lines.iter() {
            x.push_str(&format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", esc(l)));
        }
        x.push_str("</p:txBody></p:sp></p:spTree></p:cSld></p:sld>");
        parts.push((format!("ppt/slides/slide{file}.xml"), x));
        if let Some((_, t)) = notes.iter().find(|(s, _)| *s == n) {
            parts.push((
                format!("ppt/slides/_rels/slide{file}.xml.rels"),
                format!(r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide{n}.xml"/></Relationships>"#),
            ));
            parts.push((
                format!("ppt/notesSlides/notesSlide{n}.xml"),
                format!(r#"<p:notes xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="sldNum"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:fld><a:t>4711</a:t></a:fld></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#, esc(t)),
            ));
        }
    }
    pres.push_str("</p:sldIdLst></p:presentation>");
    rels.push_str("</Relationships>");
    let mut all: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", CT.into()),
        ("ppt/presentation.xml", pres),
        ("ppt/_rels/presentation.xml.rels", rels),
    ];
    for (n, b) in &parts {
        all.push((n.as_str(), b.clone()));
    }
    zip_file(path, &all);
}

const ODF_NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0""#;

fn odf(path: &Path, mime: &str, title: &str, body: String) {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {ODF_NS}><office:body>{body}</office:body></office:document-content>"#
    );
    let meta = format!(
        r#"<?xml version="1.0"?><office:document-meta xmlns:office="o" xmlns:dc="http://purl.org/dc/elements/1.1/"><office:meta><dc:title>{}</dc:title></office:meta></office:document-meta>"#,
        esc(title)
    );
    zip_file(
        path,
        &[
            ("mimetype", mime.into()),
            ("content.xml", content),
            ("meta.xml", meta),
            (
                "META-INF/manifest.xml",
                r#"<?xml version="1.0"?><manifest:manifest xmlns:manifest="m"/>"#.into(),
            ),
        ],
    );
}

pub fn odt(path: &Path, title: &str, paras: &[P]) {
    let mut b = String::from("<office:text>");
    for p in paras {
        match p {
            P::Text(t) => b.push_str(&format!(
                "<text:p>{}</text:p>",
                esc(t).replace("  ", r#" <text:s/>"#)
            )),
            P::PageBreak => b.push_str("<text:soft-page-break/>"),
        }
    }
    b.push_str("</office:text>");
    odf(path, "application/vnd.oasis.opendocument.text", title, b);
}

pub fn ods(path: &Path, sheets: &[(&str, Rows)]) {
    let mut b = String::from("<office:spreadsheet>");
    for (name, rows) in sheets {
        b.push_str(&format!(r#"<table:table table:name="{}">"#, esc(name)));
        let mut at = 1;
        for (r, cells) in rows {
            if *r > at {
                b.push_str(&format!(r#"<table:table-row table:number-rows-repeated="{}"><table:table-cell/></table:table-row>"#, r - at));
            }
            b.push_str("<table:table-row>");
            for c in cells {
                b.push_str(&format!(
                    "<table:table-cell><text:p>{}</text:p></table:table-cell>",
                    esc(c)
                ));
            }
            b.push_str("</table:table-row>");
            at = r + 1;
        }
        b.push_str("</table:table>");
    }
    b.push_str("</office:spreadsheet>");
    odf(
        path,
        "application/vnd.oasis.opendocument.spreadsheet",
        "",
        b,
    );
}

pub fn odp(path: &Path, slides: &[&[&str]]) {
    let mut b = String::from("<office:presentation>");
    for (i, lines) in slides.iter().enumerate() {
        b.push_str(&format!(
            r#"<draw:page draw:name="page{}"><draw:frame><draw:text-box>"#,
            i + 1
        ));
        for l in lines.iter() {
            b.push_str(&format!("<text:p>{}</text:p>", esc(l)));
        }
        b.push_str("</draw:text-box></draw:frame><presentation:notes><draw:frame><draw:text-box><text:p>speaker notes not indexed</text:p></draw:text-box></draw:frame></presentation:notes></draw:page>");
    }
    b.push_str("</office:presentation>");
    odf(
        path,
        "application/vnd.oasis.opendocument.presentation",
        "",
        b,
    );
}

pub fn pdf(path: &Path, title: &str, pages: &[&str]) {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream, StringFormat};
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let res = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let mut kids = Vec::new();
    for text in pages {
        let mut ops = Vec::new();
        if text.is_empty() {
            ops.push(Operation::new(
                "re",
                vec![50.into(), 50.into(), 200.into(), 200.into()],
            ));
            ops.push(Operation::new("f", vec![]));
        } else {
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new("Tf", vec!["F1".into(), 11.into()]));
            ops.push(Operation::new("TL", vec![14.into()]));
            ops.push(Operation::new("Td", vec![50.into(), 780.into()]));
            for line in text.lines() {
                let bytes: Vec<u8> = line
                    .chars()
                    .map(|c| if (c as u32) < 256 { c as u8 } else { b'?' })
                    .collect();
                ops.push(Operation::new(
                    "Tj",
                    vec![Object::String(bytes, StringFormat::Literal)],
                ));
                ops.push(Operation::new("T*", vec![]));
            }
            ops.push(Operation::new("ET", vec![]));
        }
        let content = Content { operations: ops };
        let cid = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let pid = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "Contents" => cid, "Resources" => res, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()] });
        kids.push(pid.into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    if !title.is_empty() {
        let info = doc.add_object(dictionary! { "Title" => Object::string_literal(title) });
        doc.trailer.set("Info", info);
    }
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).unwrap();
    }
    doc.save(path).unwrap();
}

pub fn write(path: &Path, text: &str) {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

pub fn epub(path: &Path, title: &str, chapters: &[&str], encryption: Option<&str>) {
    let mut items = String::new();
    let mut spine = String::new();
    let mut parts: Vec<(String, String)> = Vec::new();
    for (i, c) in chapters.iter().enumerate() {
        let n = i + 1;
        items.push_str(&format!(
            r#"<item id="c{n}" href="text/ch%20{n}.xhtml" media-type="application/xhtml+xml"/>"#
        ));
        spine.push_str(&format!(r#"<itemref idref="c{n}"/>"#));
        parts.push((
            format!("OEBPS/text/ch {n}.xhtml"),
            format!("<html><head><title/><script>alert(1)</script></head><body>{c}</body></html>"),
        ));
    }
    parts.push((
        "OEBPS/content.opf".into(),
        format!(
            r#"<package><metadata><dc:title xmlns:dc="d">{}</dc:title></metadata><manifest><item id="css" href="a.css" media-type="text/css"/>{items}</manifest><spine><itemref idref="css"/>{spine}</spine></package>"#,
            esc(title)
        ),
    ));
    parts.push((
        "META-INF/container.xml".into(),
        r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#
            .into(),
    ));
    if let Some(uri) = encryption {
        parts.push((
            "META-INF/encryption.xml".into(),
            format!(r#"<encryption><EncryptedData><CipherData><CipherReference URI="{uri}"/></CipherData></EncryptedData></encryption>"#),
        ));
    }
    let all: Vec<(&str, String)> = parts.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    zip_file(path, &all);
}

pub fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for (i, c) in b.chunks(3).enumerate() {
        if i > 0 && i % 19 == 0 {
            out.push_str("\r\n");
        }
        let v = u32::from(c[0]) << 16
            | u32::from(*c.get(1).unwrap_or(&0)) << 8
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            out.push(if k <= c.len() {
                T[(v >> (18 - 6 * k)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

pub fn eml(subject: &str, body: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut s = format!("From: \"Anna Muster\" <anna@example.org>\r\nTo: Ben <ben@example.org>, info@example.org\r\nCc: Cleo <cleo@example.org>\r\nSubject: {subject}\r\nDate: Thu, 12 Mar 2026 10:15:00 +0100\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b0\"\r\n\r\n--b0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{body}\r\n");
    for (name, data) in files {
        s.push_str(&format!("--b0\r\nContent-Type: application/octet-stream; name=\"{name}\"\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename=\"{name}\"\r\n\r\n{}\r\n", base64(data)));
    }
    s.push_str("--b0--\r\n");
    s.into_bytes()
}
