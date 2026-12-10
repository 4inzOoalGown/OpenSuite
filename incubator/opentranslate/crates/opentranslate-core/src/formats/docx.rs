use super::{Doc, Enc, Format, Piece, Target, Unit};
use crate::text::{self, ph, Part};
use crate::xml::{self, Kind, Tok};
use crate::{Error, Result};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

const MAX_PART: u64 = 64 * 1024 * 1024;

fn is_part(name: &str) -> bool {
    name == "word/document.xml"
        || name == "word/footnotes.xml"
        || name == "word/endnotes.xml"
        || ((name.starts_with("word/header") || name.starts_with("word/footer"))
            && name.ends_with(".xml")
            && !name[5..].contains('/'))
}

#[derive(Debug, Clone)]
struct Group {
    ranges: Vec<(usize, usize, String)>,
    text: String,
}

#[derive(Debug, Clone)]
enum RunPart {
    T(usize, usize, String, String),
    F,
}

struct Pb {
    parts: Vec<(String, RunPart)>,
    run: Option<(String, Vec<RunPart>)>,
    run_depth: usize,
    link: u32,
}

fn finish(pb: Pb) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let mut last_key: Option<String> = None;
    for (key, p) in pb.parts {
        match p {
            RunPart::F => last_key = None,
            RunPart::T(a, b, name, t) => {
                if last_key.as_deref() == Some(key.as_str()) {
                    let g = out.last_mut().unwrap();
                    g.ranges.push((a, b, name));
                    g.text.push_str(&t);
                } else {
                    out.push(Group {
                        ranges: vec![(a, b, name)],
                        text: t,
                    });
                    last_key = Some(key);
                }
            }
        }
    }
    out
}

fn matching(toks: &[Tok], i: usize) -> usize {
    let name = &toks[i].name;
    let mut depth = 0;
    for (k, t) in toks.iter().enumerate().skip(i) {
        if &t.name == name {
            match t.kind {
                Kind::Start => depth += 1,
                Kind::End => {
                    depth -= 1;
                    if depth == 0 {
                        return k;
                    }
                }
                _ => {}
            }
        }
    }
    toks.len() - 1
}

fn paragraphs(s: &str) -> Result<Vec<Vec<Group>>> {
    let toks = xml::tokens(s).map_err(|e| Error::bad_file("docx", e))?;
    let mut stack: Vec<Pb> = Vec::new();
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        let ln = t.name.strip_prefix("w:").unwrap_or("");
        match t.kind {
            Kind::Start => {
                let direct = stack
                    .last()
                    .is_some_and(|p| p.run.is_some() && depth == p.run_depth + 1);
                if ln == "p" {
                    stack.push(Pb {
                        parts: Vec::new(),
                        run: None,
                        run_depth: 0,
                        link: 0,
                    });
                    depth += 1;
                } else if direct && ln == "rPr" {
                    let e = matching(&toks, i);
                    let raw = s[t.start..toks[e].end].to_string();
                    if let Some(r) = stack.last_mut().and_then(|p| p.run.as_mut()) {
                        r.0.push_str(&raw);
                    }
                    i = e;
                } else if direct && ln == "t" {
                    let e = matching(&toks, i);
                    let txt: String = (i + 1..e).map(|j| xml::decode(toks[j].raw(s))).collect();
                    if let Some(r) = stack.last_mut().and_then(|p| p.run.as_mut()) {
                        r.1.push(RunPart::T(t.start, toks[e].end, t.name.clone(), txt));
                    }
                    i = e;
                } else if ln == "r" && stack.last().is_some_and(|p| p.run.is_none()) {
                    let p = stack.last_mut().unwrap();
                    p.run = Some((format!("#{}", p.link), Vec::new()));
                    p.run_depth = depth;
                    depth += 1;
                } else {
                    if ln == "hyperlink" {
                        if let Some(p) = stack.last_mut() {
                            p.link += 1;
                        }
                    }
                    if direct && ln != "lastRenderedPageBreak" {
                        if let Some(r) = stack.last_mut().and_then(|p| p.run.as_mut()) {
                            r.1.push(RunPart::F);
                        }
                    }
                    depth += 1;
                }
            }
            Kind::Empty => {
                let direct = stack
                    .last()
                    .is_some_and(|p| p.run.is_some() && depth == p.run_depth + 1);
                if direct {
                    if let Some(r) = stack.last_mut().and_then(|p| p.run.as_mut()) {
                        match ln {
                            "rPr" => r.0.push_str(t.raw(s)),
                            "t" | "lastRenderedPageBreak" => {}
                            _ => r.1.push(RunPart::F),
                        }
                    }
                } else if ln == "p" {
                } else if let Some(p) = stack.last_mut() {
                    if p.run.is_none() && matches!(ln, "tab" | "br") {
                        p.parts.push((String::new(), RunPart::F));
                    }
                }
            }
            Kind::End => {
                depth = depth.saturating_sub(1);
                if ln == "p" {
                    if let Some(pb) = stack.pop() {
                        out.push(finish(pb));
                    }
                } else if ln == "r"
                    && stack
                        .last()
                        .is_some_and(|p| p.run.is_some() && p.run_depth == depth)
                {
                    let p = stack.last_mut().unwrap();
                    let (key, parts) = p.run.take().unwrap();
                    for x in parts {
                        p.parts.push((key.clone(), x));
                    }
                } else if ln == "hyperlink" {
                    if let Some(p) = stack.last_mut() {
                        p.link += 1;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(out)
}

fn unit_text(groups: &[Group]) -> String {
    let mut s = String::new();
    for (k, g) in groups.iter().enumerate() {
        if k > 0 {
            s.push_str(&ph(k));
        }
        s.push_str(&g.text);
    }
    s
}

fn open(bytes: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>> {
    zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| Error::bad_file("docx", format!("not a valid DOCX (ZIP) file: {e}")))
}

fn parts(bytes: &[u8]) -> Result<Vec<(String, String)>> {
    let mut z = open(bytes)?;
    let mut names: Vec<String> = z
        .file_names()
        .filter_map(|n| n.ok())
        .map(|n| n.into_owned())
        .filter(|n| is_part(n))
        .collect();
    if !names.iter().any(|n| n == "word/document.xml") {
        return Err(Error::bad_file("docx", "word/document.xml is missing"));
    }
    names.sort_by_key(|n| (n != "word/document.xml", n.clone()));
    let mut out = Vec::new();
    for n in names {
        let mut f = z
            .by_name(&n)
            .map_err(|e| Error::bad_file("docx", e.to_string()))?;
        if f.size() > MAX_PART {
            return Err(
                Error::new("too_large", "a part of the DOCX file is too large")
                    .with("max", MAX_PART / 1024 / 1024),
            );
        }
        let mut s = String::new();
        f.by_ref()
            .take(MAX_PART + 1)
            .read_to_string(&mut s)
            .map_err(|e| Error::bad_file("docx", format!("{n}: {e}")))?;
        out.push((n, s));
    }
    Ok(out)
}

pub fn extract(bytes: &[u8]) -> Result<Doc> {
    let mut units = Vec::new();
    for (name, s) in parts(bytes)? {
        let ctx = name
            .trim_start_matches("word/")
            .trim_end_matches(".xml")
            .to_string();
        for groups in paragraphs(&s)? {
            let text = unit_text(&groups);
            if !text::has_words(&text) {
                continue;
            }
            let n = groups.len().saturating_sub(1);
            units.push(
                Unit::new(text, vec![String::new(); n], Enc::Xml, true).with_context(ctx.clone()),
            );
        }
    }
    let skeleton = (0..units.len()).map(Piece::Unit).collect();
    Ok(Doc {
        format: Format::Docx,
        units,
        skeleton,
        crlf: false,
        bom: false,
    })
}

fn split_groups(t: &str, n: usize) -> Vec<String> {
    let mut out = vec![String::new(); n.max(1)];
    let mut cur = 0usize;
    for p in text::parts(t) {
        match p {
            Part::Text(x) => out[cur].push_str(x),
            Part::Ph(k) if k < out.len() => cur = k,
            Part::Ph(_) => {}
        }
    }
    out
}

pub fn rebuild(bytes: &[u8], targets: &[Option<Target>]) -> Result<Vec<u8>> {
    let mut changed: BTreeMap<String, String> = BTreeMap::new();
    let mut k = 0usize;
    for (name, s) in parts(bytes)? {
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        for groups in paragraphs(&s)? {
            if !text::has_words(&unit_text(&groups)) {
                continue;
            }
            let t = targets.get(k).and_then(|t| t.as_ref());
            k += 1;
            let Some(t) = t else { continue };
            for (g, txt) in groups.iter().zip(split_groups(&t.text, groups.len())) {
                for (j, (a, b, el)) in g.ranges.iter().enumerate() {
                    let rep = if j == 0 {
                        format!(
                            "<{el} xml:space=\"preserve\">{}</{el}>",
                            xml::escape_text(&txt)
                        )
                    } else {
                        format!("<{el}/>")
                    };
                    edits.push((*a, *b, rep));
                }
            }
        }
        if edits.is_empty() {
            continue;
        }
        edits.sort_by_key(|e| e.0);
        let mut out = String::with_capacity(s.len() + 256);
        let mut last = 0;
        for (a, b, r) in edits {
            out.push_str(&s[last..a]);
            out.push_str(&r);
            last = b;
        }
        out.push_str(&s[last..]);
        changed.insert(name, out);
    }
    let mut z = open(bytes)?;
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let zerr = |e: zip::result::ZipError| {
        Error::new("io", format!("DOCX write: {e}")).with("detail", e.to_string())
    };
    for i in 0..z.len() {
        let f = z
            .by_index_raw(i)
            .map_err(|e| Error::bad_file("docx", e.to_string()))?;
        let name = f
            .name()
            .map_err(|e| Error::bad_file("docx", e.to_string()))?
            .into_owned();
        if let Some(body) = changed.get(&name) {
            drop(f);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            w.start_file(name.as_str(), opts).map_err(zerr)?;
            w.write_all(body.as_bytes())
                .map_err(|e| Error::new("io", e.to_string()))?;
        } else {
            w.raw_copy_file(f).map_err(zerr)?;
        }
    }
    Ok(w.finish().map_err(zerr)?.into_inner())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::formats::{extract as ex, rebuild as rb, State};

    pub fn make_docx(body: &str) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file("[Content_Types].xml", o).unwrap();
        w.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#).unwrap();
        w.start_file("word/document.xml", o).unwrap();
        w.write_all(format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#).as_bytes()).unwrap();
        w.start_file("word/media/image1.png", o).unwrap();
        w.write_all(b"\x89PNG synthetic").unwrap();
        w.finish().unwrap().into_inner()
    }

    pub fn document_xml(docx: &[u8]) -> String {
        let mut z = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
        let mut s = String::new();
        z.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut s)
            .unwrap();
        s
    }

    const BODY: &str = r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:rPr><w:b/></w:rPr></w:pPr><w:r><w:t>Annual </w:t></w:r><w:r><w:t>report</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">This is </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r><w:r><w:t xml:space="preserve"> and </w:t></w:r><w:r><w:tab/><w:t>tabbed &amp; done.</w:t></w:r></w:p><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r></w:p><w:p><w:hyperlink w:id="rId4"><w:r><w:t>Link text</w:t></w:r></w:hyperlink><w:r><w:t xml:space="preserve"> after.</w:t></w:r></w:p>"#;

    #[test]
    fn docx_units_and_rebuild() {
        let d = make_docx(BODY);
        let doc = ex(Format::Docx, &d).unwrap();
        let texts: Vec<&str> = doc.units.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Annual report",
                "This is ⟦1⟧bold⟦2⟧ and ⟦3⟧tabbed & done.",
                "Link text⟦1⟧ after."
            ]
        );
        let same = rb(Format::Docx, &d, &[None, None, None], "de").unwrap();
        assert_eq!(document_xml(&same), document_xml(&d));
        let t = vec![
            Some(Target {
                text: "Jahresbericht".into(),
                state: State::Translated,
            }),
            Some(Target {
                text: "Das ist ⟦1⟧fett⟦2⟧ und ⟦3⟧eingerückt & fertig.".into(),
                state: State::Approved,
            }),
            Some(Target {
                text: "Linktext⟦1⟧ danach.".into(),
                state: State::Translated,
            }),
        ];
        let out = rb(Format::Docx, &d, &t, "de").unwrap();
        let x = document_xml(&out);
        assert!(
            x.contains(
                r#"<w:r><w:t xml:space="preserve">Jahresbericht</w:t></w:r><w:r><w:t/></w:r>"#
            ),
            "{x}"
        );
        assert!(
            x.contains(r#"<w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">fett</w:t></w:r>"#),
            "{x}"
        );
        assert!(
            x.contains(
                r#"<w:r><w:tab/><w:t xml:space="preserve">eingerückt &amp; fertig.</w:t></w:r>"#
            ),
            "{x}"
        );
        assert!(x.contains("<w:instrText>PAGE</w:instrText>"));
        assert!(x.contains(r#"<w:hyperlink w:id="rId4"><w:r><w:t xml:space="preserve">Linktext</w:t></w:r></w:hyperlink>"#), "{x}");
        let mut z = zip::ZipArchive::new(Cursor::new(out.as_slice())).unwrap();
        let mut img = Vec::new();
        z.by_name("word/media/image1.png")
            .unwrap()
            .read_to_end(&mut img)
            .unwrap();
        assert_eq!(img, b"\x89PNG synthetic");
        assert!(xml::tokens(&x).is_ok());
        assert_eq!(ex(Format::Docx, b"not a zip").unwrap_err().code, "bad_file");
    }
}
