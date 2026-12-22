const BLOCK: &[&str] = &[
    "p",
    "div",
    "br",
    "li",
    "ul",
    "ol",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "tr",
    "table",
    "section",
    "article",
    "header",
    "footer",
    "blockquote",
    "pre",
    "hr",
    "dt",
    "dd",
    "nav",
    "main",
    "aside",
    "figure",
    "figcaption",
    "address",
];
const SKIP: &[&str] = &["script", "style", "noscript", "template", "svg", "head"];

fn named(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "auml" => "ä",
        "ouml" => "ö",
        "uuml" => "ü",
        "Auml" => "Ä",
        "Ouml" => "Ö",
        "Uuml" => "Ü",
        "szlig" => "ß",
        "eacute" => "é",
        "egrave" => "è",
        "agrave" => "à",
        "ccedil" => "ç",
        "euro" => "€",
        "copy" => "©",
        "reg" => "®",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "…",
        "laquo" => "«",
        "raquo" => "»",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "middot" => "·",
        _ => return None,
    })
}

pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..]
            .find(|c: char| c == ';' || c == '&' || c.is_whitespace())
            .map(|e| e + 1);
        if let Some(e) = end.filter(|&e| rest.as_bytes().get(e) == Some(&b';') && e <= 12) {
            let name = &rest[1..e];
            let rep = if let Some(num) = name.strip_prefix('#') {
                let v = if let Some(h) = num.strip_prefix(['x', 'X']) {
                    u32::from_str_radix(h, 16).ok()
                } else {
                    num.parse().ok()
                };
                v.and_then(char::from_u32).map(String::from)
            } else {
                named(name).map(String::from)
            };
            if let Some(r) = rep {
                out.push_str(&r);
                rest = &rest[e + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

pub fn to_text(src: &str) -> (Option<String>, String) {
    let mut out = String::with_capacity(src.len() / 2);
    let mut title = String::new();
    let mut in_title = false;
    let mut skip: Option<String> = None;
    let mut rest = src;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            if skip.is_none() {
                out.push_str(&decode_entities(rest));
            }
            break;
        };
        let text = &rest[..lt];
        if in_title {
            title.push_str(text);
        } else if skip.is_none() {
            out.push_str(&decode_entities(text));
        }
        rest = &rest[lt..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
            continue;
        }
        let Some(gt) = rest.find('>') else {
            break;
        };
        let tag = &rest[1..gt];
        rest = &rest[gt + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if name == "title" {
            in_title = !closing && !tag.ends_with('/');
            continue;
        }
        if let Some(s) = &skip {
            if closing && *s == name {
                skip = None;
            }
            continue;
        }
        if !closing && SKIP.contains(&name.as_str()) && !tag.ends_with('/') {
            skip = Some(name);
            continue;
        }
        if BLOCK.contains(&name.as_str()) {
            out.push('\n');
        } else if name == "td" || name == "th" {
            out.push('\t');
        }
    }
    let title = decode_entities(title.trim());
    let lines: Vec<String> = out
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    ((!title.is_empty()).then_some(title), lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_text_title_and_entities() {
        let (t, s) = to_text("<html><head><title>Ma &amp; Pa</title><style>p{x}</style></head><body><h1>Hallo</h1><p>Gr&uuml;&szlig;e &#8364; &#x41;<script>alert(1)</script> &unknown; ok</p><!-- c --><td>a</td><td>b</td></body>");
        assert_eq!(t.as_deref(), Some("Ma & Pa"));
        assert_eq!(s.trim(), "Hallo\n\nGrüße € A &unknown; ok\na b");
    }

    #[test]
    fn an_empty_title_element_does_not_swallow_the_body() {
        let (t, s) = to_text("<html><head><title/></head><body><p>Kept</p></body></html>");
        assert_eq!(t, None);
        assert_eq!(s.trim(), "Kept");
    }
}
