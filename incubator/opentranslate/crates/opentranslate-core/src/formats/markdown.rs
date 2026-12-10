use super::{Builder, Enc, Unit};
use crate::text::ph;

fn is_fence(t: &str) -> Option<(char, usize)> {
    let lead = t.len() - t.trim_start_matches(' ').len();
    if lead > 3 {
        return None;
    }
    let r = &t[lead..];
    let c = r.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = r.chars().take_while(|x| *x == c).count();
    (n >= 3).then_some((c, n))
}

fn is_break(t: &str) -> bool {
    let s: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    s.len() >= 3
        && (s.chars().all(|c| c == '-')
            || s.chars().all(|c| c == '*')
            || s.chars().all(|c| c == '_'))
}

fn is_setext(t: &str) -> bool {
    let s = t.trim();
    !s.is_empty() && (s.chars().all(|c| c == '=') || s.chars().all(|c| c == '-'))
}

fn is_ref_def(t: &str) -> bool {
    let s = t.trim_start();
    if !s.starts_with('[') || t.len() - s.len() > 3 {
        return false;
    }
    s.find("]:").is_some_and(|i| i > 1)
}

fn is_html_block(t: &str) -> bool {
    let s = t.trim_start();
    let mut c = s.chars();
    c.next() == Some('<')
        && c.next()
            .is_some_and(|x| x.is_ascii_alphabetic() || x == '/' || x == '!')
}

fn is_table_sep(t: &str) -> bool {
    t.contains('|')
        && t.contains('-')
        && t.chars().all(|c| matches!(c, '|' | ':' | '-' | ' ' | '\t'))
}

fn prefix_len(t: &str) -> usize {
    let b = t.as_bytes();
    let mut i = 0;
    loop {
        let start = i;
        while i < b.len() && b[i] == b' ' && i - start < 4 {
            i += 1;
        }
        if i < b.len() && b[i] == b'>' {
            i += 1;
            if i < b.len() && b[i] == b' ' {
                i += 1;
            }
            continue;
        }
        if i + 1 < b.len() && matches!(b[i], b'-' | b'*' | b'+') && b[i + 1] == b' ' {
            i += 2;
            if t[i..].starts_with("[ ] ")
                || t[i..].starts_with("[x] ")
                || t[i..].starts_with("[X] ")
            {
                i += 4;
            }
            continue;
        }
        let d = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        if d > 0
            && d <= 9
            && i + d + 1 < b.len()
            && matches!(b[i + d], b'.' | b')')
            && b[i + d + 1] == b' '
        {
            i += d + 2;
            continue;
        }
        return start;
    }
}

fn heading(t: &str) -> Option<(usize, usize)> {
    let lead = t.len() - t.trim_start_matches(' ').len();
    if lead > 3 {
        return None;
    }
    let r = &t[lead..];
    let n = r.chars().take_while(|c| *c == '#').count();
    if n == 0 || n > 6 || !(r.len() == n || r[n..].starts_with(' ')) {
        return None;
    }
    let start = (lead + n + 1).min(t.len());
    let body = t[start..].trim_end();
    let closing = body.trim_end_matches('#');
    let end = if closing.len() < body.len() && (closing.is_empty() || closing.ends_with(' ')) {
        start + closing.trim_end().len()
    } else {
        start + body.len()
    };
    Some((start, end))
}

fn find_close(b: &[u8], from: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'`' => {
                let n = b[i..].iter().take_while(|c| **c == b'`').count();
                if let Some(e) = code_end(b, i, n) {
                    i = e - 1;
                }
            }
            c if c == open => depth += 1,
            c if c == close => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn code_end(b: &[u8], i: usize, n: usize) -> Option<usize> {
    let mut j = i + n;
    while j < b.len() {
        if b[j] == b'`' {
            let m = b[j..].iter().take_while(|c| **c == b'`').count();
            if m == n {
                return Some(j + n);
            }
            j += m;
        } else {
            j += 1;
        }
    }
    None
}

pub fn inline(s: &str) -> (String, Vec<String>) {
    let b = s.as_bytes();
    let mut out = String::new();
    let mut tags: Vec<String> = Vec::new();
    let mut closes: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    let mut last = 0;
    let tag = |out: &mut String, tags: &mut Vec<String>, raw: &str| {
        tags.push(raw.to_string());
        out.push_str(&ph(tags.len()));
    };
    while i < b.len() {
        if let Some(&(c, e)) = closes.last() {
            if i == c {
                out.push_str(&s[last..i]);
                tag(&mut out, &mut tags, &s[c..e]);
                closes.pop();
                i = e;
                last = e;
                continue;
            }
        }
        let c = b[i];
        let mut span: Option<usize> = None;
        let mut open: Option<(usize, usize)> = None;
        match c {
            b'\\' => {
                i += 2;
                continue;
            }
            b'`' => {
                let n = b[i..].iter().take_while(|x| **x == b'`').count();
                match code_end(b, i, n) {
                    Some(e) => span = Some(e),
                    None => {
                        i += n;
                        continue;
                    }
                }
            }
            b'!' if b.get(i + 1) == Some(&b'[') => {
                if let Some(cb) = find_close(b, i + 2, b'[', b']') {
                    if b.get(cb + 1) == Some(&b'(') {
                        if let Some(cp) = find_close(b, cb + 2, b'(', b')') {
                            span = Some(cp + 1);
                        }
                    }
                }
            }
            b'[' => {
                if b.get(i + 1) == Some(&b'^') {
                    if let Some(cb) = find_close(b, i + 1, b'[', b']') {
                        span = Some(cb + 1);
                    }
                } else if let Some(cb) = find_close(b, i + 1, b'[', b']') {
                    if b.get(cb + 1) == Some(&b'(') {
                        if let Some(cp) = find_close(b, cb + 2, b'(', b')') {
                            open = Some((cb, cp + 1));
                        }
                    } else if b.get(cb + 1) == Some(&b'[') {
                        if let Some(cr) = find_close(b, cb + 2, b'[', b']') {
                            open = Some((cb, cr + 1));
                        }
                    }
                }
            }
            b'<' => {
                let n = b.get(i + 1).copied().unwrap_or(0);
                if n.is_ascii_alphabetic() || n == b'/' {
                    if let Some(e) = s[i..].find('>') {
                        if !s[i..i + e].contains('\n') {
                            span = Some(i + e + 1);
                        }
                    }
                }
            }
            b'h' if (i == 0 || !b[i - 1].is_ascii_alphanumeric())
                && (s[i..].starts_with("http://") || s[i..].starts_with("https://")) =>
            {
                let mut e = i;
                while e < b.len()
                    && !b[e].is_ascii_whitespace()
                    && !matches!(b[e], b'<' | b'>' | b')' | b']' | b'"')
                {
                    e += 1;
                }
                while e > i && matches!(b[e - 1], b'.' | b',' | b';' | b':' | b'!' | b'?') {
                    e -= 1;
                }
                span = Some(e);
            }
            _ => {}
        }
        if let Some(e) = span {
            out.push_str(&s[last..i]);
            tag(&mut out, &mut tags, &s[i..e]);
            i = e;
            last = e;
        } else if let Some(cl) = open {
            out.push_str(&s[last..i]);
            tag(&mut out, &mut tags, "[");
            closes.push(cl);
            i += 1;
            last = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&s[last..]);
    (out, tags)
}

fn unit_for(b: &mut Builder, s: &str, start: usize, end: usize, ctx: &str) {
    let raw = &s[start..end];
    let lead = raw.len() - raw.trim_start().len();
    let trail = raw.trim_end().len();
    b.fixed(&raw[..lead]);
    let body = &raw[lead..trail.max(lead)];
    let (t, tags) = inline(body);
    b.text_or_fixed(Unit::new(t, tags, Enc::Raw, true).with_context(ctx), body);
    b.fixed(&raw[trail.max(lead)..]);
}

fn table_row(b: &mut Builder, line: &str) {
    let bytes = line.as_bytes();
    let mut cells = Vec::new();
    let mut i = 0;
    let mut start = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'`' => {
                let n = bytes[i..].iter().take_while(|c| **c == b'`').count();
                if let Some(e) = code_end(bytes, i, n) {
                    i = e - 1;
                }
            }
            b'|' => {
                cells.push((start, i));
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    cells.push((start, line.len()));
    for (k, (s, e)) in cells.iter().enumerate() {
        if k > 0 {
            b.fixed("|");
        }
        unit_for(b, line, *s, *e, "table");
    }
}

pub fn extract(s: &str) -> Builder {
    let mut b = Builder::new();
    let lines: Vec<(usize, &str)> = {
        let mut v = Vec::new();
        let mut pos = 0;
        for l in s.split_inclusive('\n') {
            v.push((pos, l));
            pos += l.len();
        }
        v
    };
    let mut i = 0;
    if lines.first().is_some_and(|(_, l)| l.trim_end() == "---") {
        if let Some(k) = lines
            .iter()
            .skip(1)
            .position(|(_, l)| matches!(l.trim_end(), "---" | "..."))
        {
            for (_, l) in &lines[..k + 2] {
                b.fixed(l);
            }
            i = k + 2;
        }
    }
    let mut fence: Option<(char, usize)> = None;
    let mut para: Option<(usize, usize)> = None;
    let mut prev_blank = true;
    let mut in_table = false;
    let flush = |b: &mut Builder, para: &mut Option<(usize, usize)>| {
        if let Some((ps, pe)) = para.take() {
            let (t, tags) = inline(&s[ps..pe]);
            b.text_or_fixed(
                Unit::new(t, tags, Enc::Raw, true).with_context("p"),
                &s[ps..pe],
            );
        }
    };
    while i < lines.len() {
        let (pos, line) = lines[i];
        i += 1;
        let body = line.strip_suffix('\n').unwrap_or(line);
        let nl = &line[body.len()..];
        if let Some((c, n)) = fence {
            if is_fence(body).is_some_and(|(c2, n2)| c2 == c && n2 >= n)
                && body.trim().chars().all(|x| x == c)
            {
                fence = None;
            }
            b.fixed(line);
            continue;
        }
        let blank = body.trim().is_empty();
        let paragraph_open = para.is_some();
        if blank {
            if let Some((_, pe)) = para {
                flush(&mut b, &mut para);
                b.fixed(&s[pe..pos]);
            }
            b.fixed(line);
            prev_blank = true;
            in_table = false;
            continue;
        }
        let code_indent =
            (body.starts_with("    ") || body.starts_with('\t')) && !paragraph_open && prev_blank;
        let special = if let Some(f) = is_fence(body) {
            fence = Some(f);
            true
        } else {
            code_indent
                || is_html_block(body)
                || is_ref_def(body)
                || (paragraph_open && is_setext(body))
                || is_break(body)
                || is_table_sep(body)
        };
        if special {
            if let Some((_, pe)) = para {
                flush(&mut b, &mut para);
                b.fixed(&s[pe..pos]);
            }
            b.fixed(line);
            prev_blank = code_indent && prev_blank;
            if is_table_sep(body) {
                in_table = true;
            }
            continue;
        }
        prev_blank = false;
        let table =
            in_table || (body.trim_start().starts_with('|') && body.trim_end().ends_with('|'));
        let h = heading(body);
        let pl = prefix_len(body);
        if table || h.is_some() || pl > 0 {
            if let Some((_, pe)) = para {
                flush(&mut b, &mut para);
                b.fixed(&s[pe..pos]);
            }
            if table {
                in_table = true;
                table_row(&mut b, body);
            } else if let Some((hs, he)) = h {
                b.fixed(&body[..hs]);
                unit_for(&mut b, body, hs, he, "h");
                b.fixed(&body[he..]);
            } else {
                b.fixed(&body[..pl]);
                unit_for(&mut b, body, pl, body.len(), "li");
            }
            b.fixed(nl);
            continue;
        }
        let end = pos + body.len();
        para = Some(match para {
            Some((ps, _)) => (ps, end),
            None => {
                let lead = body.len() - body.trim_start().len();
                b.fixed(&body[..lead]);
                (pos + lead, end)
            }
        });
    }
    if let Some((_, pe)) = para {
        flush(&mut b, &mut para);
        b.fixed(&s[pe..]);
    }
    b
}

#[cfg(test)]
mod tests {
    use crate::formats::{extract as ex, rebuild, roundtrip, Format, State, Target};

    const DOC: &str = "---\ntitle: Test\n---\n# Install the `tool`\n\nRead the [manual](https://example.org/a_b) first. Then run it.\nSecond line with ![logo](img.png).\n\n```sh\nmake install # not translated\n```\n\n- Item one\n- [ ] Task with <kbd>Ctrl</kbd>\n1. Numbered https://example.org/x.\n> Quote text\n\n| Name | Value |\n|------|-------|\n| Cell `x` | Two |\n\n    indented code\n\n[ref]: https://example.org\n***\nSee [docs][ref] and [^1].\n";

    #[test]
    fn markdown_units_and_roundtrip() {
        roundtrip(Format::Markdown, DOC);
        let d = ex(Format::Markdown, DOC.as_bytes()).unwrap();
        let texts: Vec<&str> = d.units.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(texts[0], "Install the ⟦1⟧");
        assert_eq!(d.units[0].tags.len(), 1);
        assert!(
            texts[1].starts_with("Read the ⟦1⟧manual⟦2⟧ first."),
            "{}",
            texts[1]
        );
        assert!(texts.iter().all(|t| !t.contains("make install")));
        assert!(texts.iter().all(|t| !t.contains("indented code")));
        assert!(texts.iter().all(|t| !t.contains("example.org")));
        assert!(texts.contains(&"Item one"));
        assert!(texts.contains(&"Task with ⟦1⟧Ctrl⟦2⟧"));
        assert!(texts.contains(&"Numbered ⟦1⟧."));
        assert!(texts.contains(&"Quote text"));
        assert!(texts.contains(&"Name") && texts.contains(&"Cell ⟦1⟧") && texts.contains(&"Two"));
        assert!(texts.contains(&"See ⟦1⟧docs⟦2⟧ and ⟦3⟧."));
        assert!(!texts.iter().any(|t| t.contains("title: Test")));
        let mut tg: Vec<Option<Target>> = vec![None; d.units.len()];
        tg[1] = Some(Target {
            text: "Lies zuerst das ⟦1⟧Handbuch⟦2⟧. Dann starte es.\nZweite Zeile mit ⟦3⟧.".into(),
            state: State::Translated,
        });
        let out = String::from_utf8(rebuild(Format::Markdown, DOC.as_bytes(), &tg, "de").unwrap())
            .unwrap();
        assert!(out.contains("Lies zuerst das [Handbuch](https://example.org/a_b). Dann starte es.\nZweite Zeile mit ![logo](img.png).\n"), "{out}");
        assert!(out.contains("make install # not translated"));
    }
}
