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
