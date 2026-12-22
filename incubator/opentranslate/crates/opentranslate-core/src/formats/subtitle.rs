use super::{Builder, Enc, Unit};
use crate::text::ph;

fn protect(s: &str, vtt: bool) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut tags = Vec::new();
    let mut i = 0;
    let mut last = 0;
    let b = s.as_bytes();
    while i < b.len() {
        let end = match b[i] {
            b'<' => s[i..].find('>').map(|e| i + e + 1),
            b'{' if !vtt && b.get(i + 1) == Some(&b'\\') => s[i..].find('}').map(|e| i + e + 1),
            b'&' if vtt => {
                let e = s[i..].find(';').filter(|e| *e <= 8);
                e.and_then(|e| {
                    let name = &s[i + 1..i + e];
                    (!matches!(name, "amp" | "lt" | "gt" | "nbsp")).then_some(i + e + 1)
                })
            }
            _ => None,
        };
        match end {
            Some(e) => {
                out.push_str(&s[last..i]);
                tags.push(s[i..e].to_string());
                out.push_str(&ph(tags.len()));
                i = e;
                last = e;
            }
            None => i += 1,
        }
    }
    out.push_str(&s[last..]);
    if vtt {
        out = out
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&nbsp;", "\u{a0}")
            .replace("&amp;", "&");
    }
    (out, tags)
}

pub fn extract(s: &str, vtt: bool) -> Builder {
    let mut b = Builder::new();
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut pos = 0;
    for l in s.split_inclusive('\n') {
        lines.push((pos, l));
        pos += l.len();
    }
    let body = |l: &str| l.strip_suffix('\n').unwrap_or(l).to_string();
    let mut i = 0;
    let mut first_block = true;
    while i < lines.len() {
        if body(lines[i].1).trim().is_empty() {
            b.fixed(lines[i].1);
            i += 1;
            continue;
        }
        let start = i;
        let mut end = i;
        while end < lines.len() && !body(lines[end].1).trim().is_empty() {
            end += 1;
        }
        let head = body(lines[start].1);
        let skip_block = vtt
            && (first_block
                || head.starts_with("NOTE")
                || head.starts_with("STYLE")
                || head.starts_with("REGION")
                || head.starts_with("WEBVTT"));
        first_block = false;
        let timing = (start..end).find(|k| body(lines[*k].1).contains("-->"));
        match timing {
            Some(t) if !skip_block && t + 1 < end => {
                for (_, l) in &lines[start..=t] {
                    b.fixed(l);
                }
                let ts = lines[t + 1].0;
                let last = lines[end - 1];
                let te = last.0 + body(last.1).len();
                let raw = &s[ts..te];
                let (text, tags) = protect(raw, vtt);
                let mut u = Unit::new(text, tags, if vtt { Enc::Html } else { Enc::Raw }, false)
                    .with_context(body(lines[t].1).trim().to_string());
                u.raw = Some(raw.to_string());
                b.text_or_fixed(u, raw);
                b.fixed(&s[te..last.0 + last.1.len()]);
            }
            _ => {
                for (_, l) in &lines[start..end] {
                    b.fixed(l);
                }
            }
        }
        i = end;
    }
    b
}

#[cfg(test)]
mod tests {
    use crate::formats::{extract as ex, rebuild, roundtrip, Format, State, Target};

    #[test]
    fn srt() {
        let s = "1\r\n00:00:01,000 --> 00:00:02,500\r\nHello <i>world</i>!\r\nSecond line.\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\n{\\an8}Top text\r\n\r\n3\r\n00:00:05,000 --> 00:00:06,000\r\n♪\r\n";
        roundtrip(Format::Srt, s);
        let d = ex(Format::Srt, s.as_bytes()).unwrap();
        assert_eq!(d.units.len(), 2);
        assert_eq!(d.units[0].text, "Hello ⟦1⟧world⟦2⟧!\nSecond line.");
        assert_eq!(d.units[0].context, "00:00:01,000 --> 00:00:02,500");
        assert_eq!(d.units[1].text, "⟦1⟧Top text");
        let t = vec![
            Some(Target {
                text: "Hallo ⟦1⟧Welt⟦2⟧!\nZweite Zeile.".into(),
                state: State::Translated,
            }),
            None,
        ];
        let out = String::from_utf8(rebuild(Format::Srt, s.as_bytes(), &t, "de").unwrap()).unwrap();
        assert!(out.starts_with("1\r\n00:00:01,000 --> 00:00:02,500\r\nHallo <i>Welt</i>!\r\nZweite Zeile.\r\n\r\n2\r\n"), "{out:?}");
    }

    #[test]
    fn vtt() {
        let s = "WEBVTT - title\n\nNOTE this is a note\n\nSTYLE\n::cue { color: red }\n\nintro\n00:00.000 --> 00:02.000 align:start\n<v Anna>Hi &amp; welcome</v>\n";
        roundtrip(Format::Vtt, s);
        let d = ex(Format::Vtt, s.as_bytes()).unwrap();
        assert_eq!(d.units.len(), 1);
        assert_eq!(d.units[0].text, "⟦1⟧Hi & welcome⟦2⟧");
        let t = vec![Some(Target {
            text: "⟦1⟧Hallo & willkommen⟦2⟧".into(),
            state: State::Approved,
        })];
        let out = String::from_utf8(rebuild(Format::Vtt, s.as_bytes(), &t, "de").unwrap()).unwrap();
        assert!(
            out.ends_with(
                "00:00.000 --> 00:02.000 align:start\n<v Anna>Hallo &amp; willkommen</v>\n"
            ),
            "{out}"
        );
    }
}
