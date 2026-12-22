use crate::Error;
use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Start,
    End,
    Empty,
    Text,
    Other,
}

#[derive(Debug, Clone)]
pub struct Tok {
    pub kind: Kind,
    pub name: String,
    pub start: usize,
    pub end: usize,
}

impl Tok {
    pub fn raw<'a>(&self, src: &'a str) -> &'a str {
        &src[self.start..self.end]
    }
    pub fn is(&self, kind: Kind, name: &str) -> bool {
        self.kind == kind && local(&self.name) == name
    }
}

pub fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

pub fn tokens(src: &str) -> Result<Vec<Tok>, String> {
    let mut r = Reader::from_str(src);
    r.config_mut().trim_text(false);
    let mut out: Vec<Tok> = Vec::new();
    loop {
        let start = r.buffer_position() as usize;
        let ev = r
            .read_event()
            .map_err(|e| format!("XML error at byte {}: {e}", r.error_position()))?;
        let end = r.buffer_position() as usize;
        let tag_name = || {
            let raw = src[start..end]
                .trim_start_matches('<')
                .trim_start_matches('/');
            raw.split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
                .unwrap_or("")
                .to_string()
        };
        let (kind, name) = match &ev {
            Event::Start(_) => (Kind::Start, tag_name()),
            Event::Empty(_) => (Kind::Empty, tag_name()),
            Event::End(_) => (Kind::End, tag_name()),
            Event::Text(_) | Event::GeneralRef(_) | Event::CData(_) => (Kind::Text, String::new()),
            Event::Eof => break,
            _ => (Kind::Other, String::new()),
        };
        if kind == Kind::Text {
            if let Some(last) = out.last_mut() {
                if last.kind == Kind::Text && last.end == start {
                    last.end = end;
                    continue;
                }
            }
        }
        out.push(Tok {
            kind,
            name,
            start,
            end,
        });
    }
    Ok(out)
}

const MAX_DEPTH: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ns {
    Sheet,
    Slide,
    Drawing,
    OdfText,
    OdfDraw,
    OdfOffice,
    Other,
}

fn known_ns(uri: &str) -> Ns {
    match uri {
        "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
        | "http://purl.oclc.org/ooxml/spreadsheetml/main" => Ns::Sheet,
        "http://schemas.openxmlformats.org/presentationml/2006/main"
        | "http://purl.oclc.org/ooxml/presentationml/main" => Ns::Slide,
        "http://schemas.openxmlformats.org/drawingml/2006/main"
        | "http://purl.oclc.org/ooxml/drawingml/main" => Ns::Drawing,
        "urn:oasis:names:tc:opendocument:xmlns:text:1.0" => Ns::OdfText,
        "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" => Ns::OdfDraw,
        "urn:oasis:names:tc:opendocument:xmlns:office:1.0" => Ns::OdfOffice,
        _ => Ns::Other,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Ev<'a> {
    pub kind: Kind,
    pub ns: Ns,
    pub local: &'a str,
    pub start: usize,
    pub end: usize,
    pub depth: usize,
    pub raw: &'a str,
}

impl Ev<'_> {
    pub fn is(&self, ns: Ns, local: &str) -> bool {
        self.ns == ns && self.local == local
    }
    pub fn attr(&self, name: &str) -> Option<String> {
        attr_spans(self.raw)
            .into_iter()
            .find(|(n, ..)| n == name)
            .map(|(_, _, s, e)| unescape(&self.raw[s..e]))
    }
    pub fn rel_id(&self) -> Option<String> {
        attr_spans(self.raw)
            .into_iter()
            .find(|(n, ..)| n.contains(':') && local(n) == "id")
            .map(|(_, _, s, e)| unescape(&self.raw[s..e]))
    }
}

pub fn walk<'a>(
    format: &str,
    src: &'a str,
    f: &mut dyn FnMut(&Ev<'a>) -> crate::Result<()>,
) -> crate::Result<()> {
    let bad = |d: String| Error::bad_file(format, d);
    let mut r = Reader::from_str(src);
    r.config_mut().trim_text(false);
    let mut scopes: Vec<(usize, &str, Ns)> = Vec::new();
    let mut depth = 0usize;
    loop {
        let start = r.buffer_position() as usize;
        let ev = r
            .read_event()
            .map_err(|e| bad(format!("XML error at byte {}: {e}", r.error_position())))?;
        let end = r.buffer_position() as usize;
        let raw = &src[start..end];
        let kind = match &ev {
            Event::Start(_) => Kind::Start,
            Event::Empty(_) => Kind::Empty,
            Event::End(_) => Kind::End,
            Event::Text(_) | Event::CData(_) => Kind::Text,
            Event::GeneralRef(_) => {
                let name = raw.trim_start_matches('&').trim_end_matches(';');
                if !name.starts_with('#') && !matches!(name, "amp" | "lt" | "gt" | "quot" | "apos")
                {
                    return Err(bad(format!("unknown entity {raw}")));
                }
                Kind::Text
            }
            Event::DocType(_) => {
                return Err(Error::new(
                    "unsafe_xml",
                    "the file contains a document type definition",
                )
                .with("format", format))
            }
            Event::Eof => break,
            _ => Kind::Other,
        };
        let mut out = Ev {
            kind,
            ns: Ns::Other,
            local: "",
            start,
            end,
            depth,
            raw,
        };
        if matches!(kind, Kind::Start | Kind::Empty | Kind::End) {
            if kind == Kind::End {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| bad("unexpected end tag".into()))?;
                out.depth = depth;
            } else if raw.contains("xmlns") {
                for (n, ns, s, e) in attr_spans(raw) {
                    let prefix = if n == "xmlns" {
                        ""
                    } else if n.starts_with("xmlns:") {
                        &raw[ns + 6..ns + n.len()]
                    } else {
                        continue;
                    };
                    scopes.push((depth, prefix, known_ns(&raw[s..e])));
                }
            }
            let name = raw
                .trim_start_matches('<')
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
                .unwrap_or("");
            let (prefix, local) = name.split_once(':').unwrap_or(("", name));
            out.local = local;
            out.ns = scopes
                .iter()
                .rev()
                .find(|x| x.1 == prefix)
                .map_or(Ns::Other, |x| x.2);
        }
        f(&out)?;
        if kind == Kind::Start {
            depth += 1;
            if depth > MAX_DEPTH {
                return Err(bad("the XML is nested too deeply".into()));
            }
        } else if matches!(kind, Kind::End | Kind::Empty) {
            while scopes.last().is_some_and(|x| x.0 >= out.depth) {
                scopes.pop();
            }
        }
    }
    if depth != 0 {
        return Err(bad("the XML ends too early".into()));
    }
    Ok(())
}

pub fn decode(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find("<![CDATA[") {
        out.push_str(&unescape(&rest[..i]));
        let body = &rest[i + 9..];
        let e = body.find("]]>").unwrap_or(body.len());
        out.push_str(&body[..e]);
        rest = body.get(e + 3..).unwrap_or("");
    }
    out.push_str(&unescape(rest));
    out
}

fn unescape(s: &str) -> String {
    match quick_xml::escape::unescape(s) {
        Ok(c) => c.into_owned(),
        Err(_) => s.to_string(),
    }
}

pub fn escape_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '\u{0}'..='\u{8}'
            | '\u{b}'
            | '\u{c}'
            | '\u{e}'..='\u{1f}'
            | '\u{fffe}'
            | '\u{ffff}' => {}
            c => o.push(c),
        }
    }
    o
}

pub fn escape_attr(s: &str) -> String {
    escape_text(s).replace('"', "&quot;")
}

fn attr_spans(tag: &str) -> Vec<(String, usize, usize, usize)> {
    let b = tag.as_bytes();
    let mut out = Vec::new();
    let mut i = 1;
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' || b[i] == b'/' || b[i] == b'?' {
            break;
        }
        let ns = i;
        while i < b.len()
            && !b[i].is_ascii_whitespace()
            && b[i] != b'='
            && b[i] != b'>'
            && b[i] != b'/'
        {
            i += 1;
        }
        let name = tag[ns..i].to_string();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            out.push((name, ns, i, i));
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
            let q = b[i];
            let vs = i + 1;
            let mut j = vs;
            while j < b.len() && b[j] != q {
                j += 1;
            }
            out.push((name, ns, vs, j));
            i = (j + 1).min(b.len());
        } else {
            let vs = i;
            while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                i += 1;
            }
            out.push((name, ns, vs, i));
        }
    }
    out
}

pub fn attr(tag: &str, name: &str) -> Option<String> {
    attr_spans(tag)
        .into_iter()
        .find(|(n, ..)| n == name || local(n) == name && !name.contains(':'))
        .map(|(_, _, s, e)| unescape(&tag[s..e]))
}

pub fn attr_value_span(tag: &str, name: &str) -> Option<(usize, usize)> {
    attr_spans(tag)
        .into_iter()
        .find(|(n, ..)| n.eq_ignore_ascii_case(name))
        .map(|(_, _, s, e)| (s, e))
}

pub fn set_attr(tag: &str, name: &str, value: &str) -> String {
    if let Some((_, _, s, e)) = attr_spans(tag).into_iter().find(|(n, ..)| n == name) {
        return format!("{}{}{}", &tag[..s], escape_attr(value), &tag[e..]);
    }
    let cut = if tag.ends_with("/>") {
        tag.len() - 2
    } else {
        tag.len() - 1
    };
    let head = tag[..cut].trim_end();
    format!("{head} {name}=\"{}\"{}", escape_attr(value), &tag[cut..])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walks_with_namespaces() {
        let s = r#"<x:sst xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:si/><y xmlns="http://schemas.openxmlformats.org/drawingml/2006/main"><p/></y><p/></x:sst>"#;
        let mut seen = Vec::new();
        walk("t", s, &mut |e| {
            if e.kind != Kind::End {
                seen.push((e.ns, e.local.to_string(), e.depth));
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(
            seen,
            [
                (Ns::Sheet, "sst".into(), 0),
                (Ns::Sheet, "si".into(), 1),
                (Ns::Drawing, "y".into(), 1),
                (Ns::Drawing, "p".into(), 2),
                (Ns::Other, "p".into(), 1)
            ]
        );
        let code = |s: &str| walk("t", s, &mut |_| Ok(())).unwrap_err().code;
        assert_eq!(
            code("<!DOCTYPE a [<!ENTITY e SYSTEM \"file:///etc/passwd\">]><a>&e;</a>"),
            "unsafe_xml"
        );
        assert_eq!(code("<a>&e;</a>"), "bad_file");
        assert_eq!(code("<a><b></a>"), "bad_file");
        assert_eq!(code("<a><b></b>"), "bad_file");
        assert_eq!(code(&"<a>".repeat(400)), "bad_file");
        assert_eq!(escape_text("a\u{1}<b\n"), "a&lt;b\n");
    }

    #[test]
    fn tokenizes_and_edits() {
        let s = r#"<a x="1"><b>T &amp; <![CDATA[<c>]]></b><e/></a>"#;
        let t = tokens(s).unwrap();
        assert_eq!(t.len(), 6);
        assert_eq!(t[2].kind, Kind::Text);
        assert_eq!(decode(t[2].raw(s)), "T & <c>");
        assert_eq!(t[4].raw(s), "<e/>");
        assert_eq!(
            attr(r#"<t a="1" b='x &amp; y'>"#, "b").as_deref(),
            Some("x & y")
        );
        assert_eq!(
            set_attr(r#"<t a="1">"#, "b", "\"q\""),
            r#"<t a="1" b="&quot;q&quot;">"#
        );
        assert_eq!(set_attr(r#"<t a="1"/>"#, "a", "2"), r#"<t a="2"/>"#);
        assert!(tokens("<a><b></a>").is_err());
    }
}
