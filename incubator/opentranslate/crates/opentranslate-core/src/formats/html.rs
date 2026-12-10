use super::{Builder, Enc, Piece, Unit};
use crate::text::ph;

const INLINE: &[&str] = &[
    "a", "abbr", "acronym", "b", "bdi", "bdo", "big", "br", "cite", "data", "dfn", "em", "font",
    "i", "img", "ins", "del", "label", "mark", "q", "s", "small", "span", "strong", "sub", "sup",
    "time", "u", "wbr", "button", "input", "strike",
];
const PROTECT: &[&str] = &["code", "kbd", "samp", "var", "tt"];
const SKIP: &[&str] = &[
    "script", "style", "pre", "textarea", "svg", "math", "template", "noscript",
];
const RAW: &[&str] = &["script", "style", "textarea"];
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

#[derive(Debug, Clone)]
enum Tok {
    Text(usize, usize),
    Tag {
        start: usize,
        end: usize,
        name: String,
        close: bool,
        selfc: bool,
    },
    Other(usize, usize),
}

fn tag_end(b: &[u8], mut i: usize) -> usize {
    let mut q = 0u8;
    while i < b.len() {
        let c = b[i];
        if q != 0 {
            if c == q {
                q = 0;
            }
        } else if c == b'"' || c == b'\'' {
            q = c;
        } else if c == b'>' {
            return i + 1;
        }
        i += 1;
    }
    b.len()
}

fn find_ci(s: &str, from: usize, needle: &str) -> Option<usize> {
    let lower = s[from..].to_ascii_lowercase();
    lower.find(needle).map(|i| i + from)
}

fn tokenize(s: &str) -> Vec<Tok> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut text = 0;
    let push_text = |out: &mut Vec<Tok>, a: usize, z: usize| {
        if z > a {
            out.push(Tok::Text(a, z));
        }
    };
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        if s[i..].starts_with("<!--") {
            push_text(&mut out, text, i);
            let e = s[i + 4..].find("-->").map_or(b.len(), |x| i + 4 + x + 3);
            out.push(Tok::Other(i, e));
            i = e;
            text = e;
            continue;
        }
        let n = b.get(i + 1).copied().unwrap_or(0);
        if n == b'!' || n == b'?' {
            push_text(&mut out, text, i);
            let e = tag_end(b, i);
            out.push(Tok::Other(i, e));
            i = e;
            text = e;
            continue;
        }
        let close = n == b'/';
        let ns = if close { i + 2 } else { i + 1 };
        if !b.get(ns).is_some_and(|c| c.is_ascii_alphabetic()) {
            i += 1;
            continue;
        }
        push_text(&mut out, text, i);
        let mut ne = ns;
        while ne < b.len() && (b[ne].is_ascii_alphanumeric() || b[ne] == b'-' || b[ne] == b':') {
            ne += 1;
        }
        let name = s[ns..ne].to_ascii_lowercase();
        let e = tag_end(b, ne);
        let selfc = s[..e].ends_with("/>");
        out.push(Tok::Tag {
            start: i,
            end: e,
            name: name.clone(),
            close,
            selfc,
        });
        i = e;
        text = e;
        if !close && RAW.contains(&name.as_str()) {
            let stop = find_ci(s, e, &format!("</{name}")).unwrap_or(b.len());
            if stop > e {
                out.push(Tok::Other(e, stop));
            }
            i = stop;
            text = stop;
        }
    }
    push_text(&mut out, text, b.len());
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(n) = name.strip_prefix('#') {
        let v = if let Some(h) = n.strip_prefix(['x', 'X']) {
            u32::from_str_radix(h, 16).ok()
        } else {
            n.parse().ok()
        };
        return v.and_then(char::from_u32);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "hellip" => '…',
        "mdash" => '—',
        "ndash" => '–',
        "laquo" => '«',
        "raquo" => '»',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bdquo" => '„',
        "euro" => '€',
        "auml" => 'ä',
        "ouml" => 'ö',
        "uuml" => 'ü',
        "Auml" => 'Ä',
        "Ouml" => 'Ö',
        "Uuml" => 'Ü',
        "szlig" => 'ß',
        "eacute" => 'é',
        "egrave" => 'è',
        "ecirc" => 'ê',
        "agrave" => 'à',
        "aacute" => 'á',
        "acirc" => 'â',
        "ccedil" => 'ç',
        "ntilde" => 'ñ',
        "middot" => '·',
        "bull" => '•',
        "deg" => '°',
        "times" => '×',
        _ => return None,
    })
}

enum Bit {
    Text(String),
    Unknown(String),
}

fn decode(raw: &str) -> Vec<Bit> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        cur.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after.find(';').filter(|e| {
            *e > 0
                && *e <= 10
                && after[..*e]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '#')
        });
        match end {
            Some(e) => {
                match entity(&after[..e]) {
                    Some(c) => cur.push(c),
                    None => {
                        if !cur.is_empty() {
                            out.push(Bit::Text(std::mem::take(&mut cur)));
                        }
                        out.push(Bit::Unknown(rest[i..i + e + 2].to_string()));
                    }
                }
                rest = &after[e + 1..];
            }
            None => {
                cur.push('&');
                rest = after;
            }
        }
    }
    cur.push_str(rest);
    if !cur.is_empty() {
        out.push(Bit::Text(cur));
    }
    out
}

fn translatable_attrs(name: &str, raw: &str) -> Vec<&'static str> {
    let mut v = vec!["title", "alt", "placeholder", "aria-label"];
    if name == "meta" {
        let n = crate::xml::attr(raw, "name")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let p = crate::xml::attr(raw, "property")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(n.as_str(), "description" | "keywords")
            || matches!(p.as_str(), "og:title" | "og:description")
        {
            v.push("content");
        }
    }
    if name == "input" {
        let t = crate::xml::attr(raw, "type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(t.as_str(), "button" | "submit" | "reset") {
            v.push("value");
        }
    }
    v
}

fn tag_pieces(b: &mut Builder, raw: &str, name: &str) -> Vec<Piece> {
    let mut spans: Vec<(usize, usize)> = translatable_attrs(name, raw)
        .into_iter()
        .filter_map(|a| crate::xml::attr_value_span(raw, a))
        .filter(|(s, e)| *s > 0 && matches!(raw.as_bytes()[s - 1], b'"' | b'\'') && e > s)
        .collect();
    spans.sort_unstable();
    let mut out = Vec::new();
    let mut last = 0;
    for (s, e) in spans {
        let bits = decode(&raw[s..e]);
        if bits.iter().any(|x| matches!(x, Bit::Unknown(_))) {
            continue;
        }
        let text: String = bits
            .into_iter()
            .map(|x| match x {
                Bit::Text(t) | Bit::Unknown(t) => t,
            })
            .collect();
        if !crate::text::has_words(&text) {
            continue;
        }
        let mut u = Unit::new(text, vec![], Enc::HtmlAttr, false).with_context(format!("{name} @"));
        u.raw = Some(raw[s..e].to_string());
        let k = b.add(u);
        out.push(Piece::Fixed(raw[last..s].to_string()));
        out.push(Piece::Unit(k));
        last = e;
    }
    out.push(Piece::Fixed(raw[last..].to_string()));
    out
}

enum Item {
    Text(String),
    Tag(Vec<Piece>),
}

fn flush(b: &mut Builder, flow: &mut Vec<Item>, ctx: &str) {
    if flow.is_empty() {
        return;
    }
    let items = std::mem::take(flow);
    let mut text = String::new();
    let mut tags: Vec<Vec<Piece>> = Vec::new();
    let mut raw = String::new();
    let mut nested = false;
    for it in &items {
        match it {
            Item::Text(r) => {
                raw.push_str(r);
                for bit in decode(r) {
                    match bit {
                        Bit::Text(t) => text.push_str(&t),
                        Bit::Unknown(e) => {
                            tags.push(vec![Piece::Fixed(e)]);
                            text.push_str(&ph(tags.len()));
                        }
                    }
                }
            }
            Item::Tag(p) => {
                for x in p {
                    match x {
                        Piece::Fixed(s) => raw.push_str(s),
                        Piece::Unit(_) => nested = true,
                    }
                }
                tags.push(p.clone());
                text.push_str(&ph(tags.len()));
            }
        }
    }
    if crate::text::has_words(&text) {
        let mut u = Unit::new(text, vec![], Enc::Html, true).with_context(ctx.to_string());
        u.tags = tags;
        if !nested {
            u.raw = Some(raw);
        }
        b.unit(u);
    } else {
        for it in items {
            match it {
                Item::Text(r) => b.fixed(&r),
                Item::Tag(p) => b.pieces(p),
            }
        }
    }
}

pub fn extract(s: &str) -> Builder {
    let toks = tokenize(s);
    let mut b = Builder::new();
    let mut flow: Vec<Item> = Vec::new();
    let mut ctx = String::from("html");
    let mut skip: Vec<String> = Vec::new();
    let mut k = 0;
    while k < toks.len() {
        let t = toks[k].clone();
        k += 1;
        if let Some(top) = skip.last().cloned() {
            match &t {
                Tok::Tag {
                    start,
                    end,
                    name,
                    close,
                    selfc,
                } => {
                    if *name == top && !close && !selfc && !VOID.contains(&name.as_str()) {
                        skip.push(name.clone());
                    } else if *name == top && *close {
                        skip.pop();
                    }
                    b.fixed(&s[*start..*end]);
                }
                Tok::Text(a, z) | Tok::Other(a, z) => b.fixed(&s[*a..*z]),
            }
            continue;
        }
        match t {
            Tok::Text(a, z) => flow.push(Item::Text(s[a..z].to_string())),
            Tok::Other(a, z) => {
                if flow.is_empty() {
                    b.fixed(&s[a..z]);
                } else {
                    flow.push(Item::Tag(vec![Piece::Fixed(s[a..z].to_string())]));
                }
            }
            Tok::Tag {
                start,
                end,
                name,
                close,
                selfc,
            } => {
                let raw = &s[start..end];
                let no = !close
                    && crate::xml::attr(raw, "translate")
                        .is_some_and(|v| v.eq_ignore_ascii_case("no"));
                if !close
                    && (SKIP.contains(&name.as_str()) || no)
                    && !selfc
                    && !VOID.contains(&name.as_str())
                {
                    if INLINE.contains(&name.as_str()) || PROTECT.contains(&name.as_str()) {
                        let mut depth = 1;
                        let mut e = end;
                        while k < toks.len() && depth > 0 {
                            if let Tok::Tag {
                                end: te,
                                name: n2,
                                close: c2,
                                selfc: s2,
                                ..
                            } = &toks[k]
                            {
                                if *n2 == name {
                                    if *c2 {
                                        depth -= 1;
                                    } else if !s2 {
                                        depth += 1;
                                    }
                                }
                                e = *te;
                            } else if let Tok::Text(_, z) | Tok::Other(_, z) = &toks[k] {
                                e = *z;
                            }
                            k += 1;
                        }
                        flow.push(Item::Tag(vec![Piece::Fixed(s[start..e].to_string())]));
                        continue;
                    }
                    flush(&mut b, &mut flow, &ctx);
                    b.fixed(raw);
                    skip.push(name);
                    continue;
                }
                if !close && PROTECT.contains(&name.as_str()) && !selfc {
                    let mut depth = 1;
                    let mut e = end;
                    while k < toks.len() && depth > 0 {
                        match &toks[k] {
                            Tok::Tag {
                                end: te,
                                name: n2,
                                close: c2,
                                selfc: s2,
                                ..
                            } => {
                                if *n2 == name {
                                    if *c2 {
                                        depth -= 1;
                                    } else if !s2 {
                                        depth += 1;
                                    }
                                }
                                e = *te;
                            }
                            Tok::Text(_, z) | Tok::Other(_, z) => e = *z,
                        }
                        k += 1;
                    }
                    flow.push(Item::Tag(vec![Piece::Fixed(s[start..e].to_string())]));
                    continue;
                }
                if INLINE.contains(&name.as_str()) {
                    let p = if close {
                        vec![Piece::Fixed(raw.to_string())]
                    } else {
                        tag_pieces(&mut b, raw, &name)
                    };
                    flow.push(Item::Tag(p));
                    continue;
                }
                flush(&mut b, &mut flow, &ctx);
                if close {
                    b.fixed(raw);
                } else {
                    let p = tag_pieces(&mut b, raw, &name);
                    b.pieces(p);
                    ctx = name;
                }
            }
        }
    }
    flush(&mut b, &mut flow, &ctx);
    b
}

#[cfg(test)]
mod tests {
    use crate::formats::{extract as ex, rebuild, roundtrip, Format, State, Target};

    const DOC: &str = "<!DOCTYPE html>\n<html lang=\"en\">\n<head><title>Test page</title>\n<meta name=\"description\" content=\"A short description.\">\n<style>p { color: red; }</style>\n<script>var s = \"Do not translate\";</script></head>\n<body>\n<!-- comment text -->\n<h1 title=\"Main title\">Welcome &amp; hello</h1>\n<p>Click <a href=\"/x?a=1&amp;b=2\">this <b>link</b></a> now. Use <code>ls -la</code> to list&hellip;</p>\n<p translate=\"no\">Brand Name</p>\n<pre>keep   this</pre>\n<img src=\"a.png\" alt=\"A diagram\">\n<p>Unknown &foo; entity.</p>\n</body>\n</html>\n";

    #[test]
    fn html_units_and_rebuild() {
        roundtrip(Format::Html, DOC);
        let d = ex(Format::Html, DOC.as_bytes()).unwrap();
        let texts: Vec<&str> = d.units.iter().map(|u| u.text.as_str()).collect();
        assert!(texts.contains(&"Test page"));
        assert!(texts.contains(&"A short description."));
        assert!(texts.contains(&"Main title"));
        assert!(texts.contains(&"Welcome & hello"));
        assert!(
            texts.contains(&"Click ⟦1⟧this ⟦2⟧link⟦3⟧⟦4⟧ now. Use ⟦5⟧ to list…"),
            "{texts:?}"
        );
        assert!(texts.contains(&"A diagram"));
        assert!(texts.contains(&"Unknown ⟦1⟧ entity."));
        assert!(!texts.iter().any(|t| t.contains("Do not translate")
            || t.contains("Brand Name")
            || t.contains("keep")
            || t.contains("color")
            || t.contains("comment")));
        let mut tg: Vec<Option<super::super::Target>> = vec![None; d.units.len()];
        let i = texts.iter().position(|t| t.starts_with("Click")).unwrap();
        tg[i] = Some(Target {
            text: "Klicken Sie ⟦1⟧diesen ⟦2⟧Link⟦3⟧⟦4⟧ jetzt. Nutzen Sie ⟦5⟧ für <Liste> & mehr"
                .into(),
            state: State::Translated,
        });
        let j = texts.iter().position(|t| *t == "Main title").unwrap();
        tg[j] = Some(Target {
            text: "Haupt \"Titel\"".into(),
            state: State::Translated,
        });
        let w = texts.iter().position(|t| *t == "Welcome & hello").unwrap();
        tg[w] = Some(Target {
            text: "Willkommen & hallo".into(),
            state: State::Translated,
        });
        let out =
            String::from_utf8(rebuild(Format::Html, DOC.as_bytes(), &tg, "de").unwrap()).unwrap();
        assert!(out.contains("<p>Klicken Sie <a href=\"/x?a=1&amp;b=2\">diesen <b>Link</b></a> jetzt. Nutzen Sie <code>ls -la</code> für &lt;Liste&gt; &amp; mehr</p>"), "{out}");
        assert!(
            out.contains("<h1 title=\"Haupt &quot;Titel&quot;\">Willkommen &amp; hallo</h1>"),
            "{out}"
        );
        assert!(out.contains("<script>var s = \"Do not translate\";</script>"));
    }
}
