use super::{remap, render_text, utf8, Doc, Enc, Format, Piece, State, Target, Unit};
use crate::text::protect_formats;
use crate::{Error, Result};

#[derive(Debug, Default)]
struct Entry {
    lines: Vec<String>,
    msgctxt: Option<String>,
    msgid: Option<String>,
    plural: Option<String>,
    msgstr: Vec<String>,
    msgstr_line: Option<usize>,
    flags_line: Option<usize>,
    obsolete: bool,
    notes: Vec<String>,
}

fn unquote(s: &str) -> Option<String> {
    let s = s.trim();
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'a' => out.push('\u{7}'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'v' => out.push('\u{b}'),
                o => {
                    out.push('\\');
                    out.push(o);
                }
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

fn escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            c => o.push(c),
        }
    }
    o
}

fn po_lines(kw: &str, s: &str) -> String {
    if s.trim_end_matches('\n').contains('\n') {
        let mut out = format!("{kw} \"\"\n");
        let mut rest = s;
        while !rest.is_empty() {
            let cut = rest.find('\n').map_or(rest.len(), |i| i + 1);
            out.push_str(&format!("\"{}\"\n", escape(&rest[..cut])));
            rest = &rest[cut..];
        }
        out
    } else {
        format!("{kw} \"{}\"\n", escape(s))
    }
}

fn parse(s: &str) -> Result<Vec<(bool, Entry)>> {
    let mut blocks: Vec<(bool, Entry)> = Vec::new();
    let mut cur: Option<Entry> = None;
    let mut blank = String::new();
    for (no, line) in s.split_inclusive('\n').enumerate() {
        let body = line.strip_suffix('\n').unwrap_or(line);
        if body.trim().is_empty() {
            if let Some(e) = cur.take() {
                blocks.push((true, e));
            }
            blank.push_str(line);
            continue;
        }
        if !blank.is_empty() {
            blocks.push((
                false,
                Entry {
                    lines: vec![std::mem::take(&mut blank)],
                    ..Default::default()
                },
            ));
        }
        let e = cur.get_or_insert_with(Entry::default);
        let idx = e.lines.len();
        e.lines.push(line.to_string());
        let t = body.trim_start();
        let bad =
            |m: &str| Error::bad_file("po", format!("line {}: {m}", no + 1)).with("line", no + 1);
        if t.starts_with("#~") {
            e.obsolete = true;
        } else if t.starts_with("#,") {
            e.flags_line = Some(idx);
        } else if let Some(c) = t.strip_prefix("#.").or_else(|| t.strip_prefix("#:")) {
            e.notes.push(c.trim().to_string());
        } else if t.starts_with('#') {
        } else if t.starts_with('"') {
            let v = unquote(t).ok_or_else(|| bad("unterminated string"))?;
            if e.msgstr_line.is_some() {
                if let Some(last) = e.msgstr.last_mut() {
                    last.push_str(&v);
                }
            } else if let Some(p) = e.plural.as_mut() {
                p.push_str(&v);
            } else if let Some(m) = e.msgid.as_mut() {
                m.push_str(&v);
            } else if let Some(c) = e.msgctxt.as_mut() {
                c.push_str(&v);
            } else {
                return Err(bad("string without keyword"));
            }
        } else {
            let (kw, rest) = t
                .split_once(char::is_whitespace)
                .ok_or_else(|| bad("missing string"))?;
            let v = unquote(rest).ok_or_else(|| bad("unterminated string"))?;
            if e.msgstr_line.is_some() && !kw.starts_with("msgstr") {
                return Err(bad("msgstr must be the last keyword of an entry"));
            }
            match kw {
                "msgctxt" => e.msgctxt = Some(v),
                "msgid" => e.msgid = Some(v),
                "msgid_plural" => e.plural = Some(v),
                k if k == "msgstr" || k.starts_with("msgstr[") => {
                    if e.msgstr_line.is_none() {
                        e.msgstr_line = Some(idx);
                    }
                    e.msgstr.push(v);
                }
                _ => return Err(bad("unknown keyword")),
            }
        }
    }
    if let Some(e) = cur.take() {
        blocks.push((true, e));
    }
    if !blank.is_empty() {
        blocks.push((
            false,
            Entry {
                lines: vec![blank],
                ..Default::default()
            },
        ));
    }
    Ok(blocks)
}

fn translatable(e: &Entry) -> bool {
    !e.obsolete && e.msgstr_line.is_some() && e.msgid.as_deref().is_some_and(|m| !m.is_empty())
}

fn fuzzy(e: &Entry) -> bool {
    e.flags_line.is_some_and(|i| e.lines[i].contains("fuzzy"))
}

fn units_of(e: &Entry) -> Vec<Unit> {
    let mut out = Vec::new();
    let mk = |src: &str, existing: Option<&String>| {
        let (t, tags) = protect_formats(src);
        let mut u = Unit::new(t, tags.clone(), Enc::Raw, false)
            .with_context(e.msgctxt.clone().unwrap_or_default());
        u.note = e.notes.join("\n");
        if let Some(x) = existing.filter(|x| !x.is_empty()) {
            let (et, etags) = protect_formats(x);
            if let Some(r) = remap(&et, &etags, &tags) {
                u.existing = Some(r);
                u.existing_state = Some(if fuzzy(e) { "draft" } else { "translated" }.into());
            }
        }
        u
    };
    out.push(mk(e.msgid.as_deref().unwrap_or(""), e.msgstr.first()));
    if let Some(p) = &e.plural {
        out.push(mk(p, e.msgstr.get(1)));
    }
    out
}

pub fn extract(bytes: &[u8]) -> Result<Doc> {
    let (s, crlf, bom) = utf8(Format::Po, bytes)?;
    let mut units = Vec::new();
    let mut skeleton = Vec::new();
    for (_, e) in parse(&s)? {
        if translatable(&e) {
            for u in units_of(&e) {
                units.push(u);
                skeleton.push(Piece::Unit(units.len() - 1));
            }
        }
    }
    Ok(Doc {
        format: Format::Po,
        units,
        skeleton,
        crlf,
        bom,
    })
}

pub fn rebuild(bytes: &[u8], targets: &[Option<Target>]) -> Result<Vec<u8>> {
    let (s, crlf, bom) = utf8(Format::Po, bytes)?;
    let mut out = String::new();
    let mut k = 0;
    for (_, e) in parse(&s)? {
        if !translatable(&e) {
            out.push_str(&e.lines.concat());
            continue;
        }
        let us = units_of(&e);
        let mine: Vec<Option<&Target>> = (0..us.len())
            .map(|i| targets.get(k + i).and_then(|t| t.as_ref()))
            .collect();
        k += us.len();
        if mine.iter().all(|t| t.is_none()) {
            out.push_str(&e.lines.concat());
            continue;
        }
        let draft = mine
            .iter()
            .any(|t| t.is_some_and(|t| t.state == State::Draft));
        let text = |u: usize, i: usize| -> String {
            match mine.get(u).copied().flatten() {
                Some(t) => render_text(&us, &us[u], &t.text, &[], 0),
                None => e.msgstr.get(i).cloned().unwrap_or_default(),
            }
        };
        let mut flags: Vec<String> = e
            .flags_line
            .map(|i| {
                e.lines[i]
                    .trim()
                    .trim_start_matches("#,")
                    .split(',')
                    .map(|f| f.trim().to_string())
                    .filter(|f| !f.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        flags.retain(|f| f != "fuzzy");
        if draft {
            flags.insert(0, "fuzzy".into());
        }
        let msgstr_line = e.msgstr_line.unwrap_or(e.lines.len());
        let first_kw = e
            .lines
            .iter()
            .position(|l| l.trim_start().starts_with("msg"))
            .unwrap_or(msgstr_line);
        for (i, l) in e.lines[..msgstr_line].iter().enumerate() {
            if i == first_kw && e.flags_line.is_none() && !flags.is_empty() {
                out.push_str(&format!("#, {}\n", flags.join(", ")));
            }
            if Some(i) == e.flags_line {
                if !flags.is_empty() {
                    out.push_str(&format!("#, {}\n", flags.join(", ")));
                }
                continue;
            }
            if !draft && l.trim_start().starts_with("#|") {
                continue;
            }
            out.push_str(l);
        }
        if e.plural.is_some() {
            let n = e.msgstr.len().max(2);
            for i in 0..n {
                out.push_str(&po_lines(&format!("msgstr[{i}]"), &text(i.min(1), i)));
            }
        } else {
            out.push_str(&po_lines("msgstr", &text(0, 0)));
        }
        let tail = e.lines.concat();
        if !tail.ends_with('\n') && out.ends_with('\n') {
            out.pop();
        }
    }
    let mut res = if crlf { out.replace('\n', "\r\n") } else { out };
    if bom {
        res.insert(0, '\u{feff}');
    }
    Ok(res.into_bytes())
}

#[cfg(test)]
mod tests {
    use crate::formats::{extract as ex, rebuild, roundtrip, Format, State, Target};

    const PO: &str = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n#. Shown on the start page\n#: src/main.c:10\n#, c-format\nmsgid \"Copied %d files to \\\"%s\\\"\"\nmsgstr \"\"\n\n#, fuzzy\n#| msgid \"Old\"\nmsgctxt \"menu\"\nmsgid \"Open\"\nmsgstr \"Offnen\"\n\nmsgid \"One file\"\nmsgid_plural \"%d files\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n\n#~ msgid \"Gone\"\n#~ msgstr \"Weg\"\n";

    #[test]
    fn po_units_and_rebuild() {
        roundtrip(Format::Po, PO);
        let d = ex(Format::Po, PO.as_bytes()).unwrap();
        let texts: Vec<&str> = d.units.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Copied ⟦1⟧ files to \"⟦2⟧\"",
                "Open",
                "One file",
                "⟦1⟧ files"
            ]
        );
        assert_eq!(d.units[0].note, "Shown on the start page\nsrc/main.c:10");
        assert_eq!(d.units[1].context, "menu");
        assert_eq!(d.units[1].existing.as_deref(), Some("Offnen"));
        assert_eq!(d.units[1].existing_state.as_deref(), Some("draft"));
        let t = vec![
            Some(Target {
                text: "⟦1⟧ Dateien nach \"⟦2⟧\" kopiert".into(),
                state: State::Draft,
            }),
            Some(Target {
                text: "Öffnen".into(),
                state: State::Approved,
            }),
            Some(Target {
                text: "Eine Datei".into(),
                state: State::Translated,
            }),
            Some(Target {
                text: "⟦1⟧ Dateien".into(),
                state: State::Translated,
            }),
        ];
        let out = String::from_utf8(rebuild(Format::Po, PO.as_bytes(), &t, "de").unwrap()).unwrap();
        assert!(out.contains("#, fuzzy, c-format\nmsgid \"Copied %d files to \\\"%s\\\"\"\nmsgstr \"%d Dateien nach \\\"%s\\\" kopiert\"\n"), "{out}");
        assert!(
            out.contains("\nmsgctxt \"menu\"\nmsgid \"Open\"\nmsgstr \"Öffnen\"\n"),
            "{out}"
        );
        assert!(!out.contains("#| msgid"));
        assert!(out.contains("msgstr[0] \"Eine Datei\"\nmsgstr[1] \"%d Dateien\"\n"));
        assert!(out.contains("#~ msgid \"Gone\""));
        let multi = vec![
            Some(Target {
                text: "Zeile 1\nZeile 2".into(),
                state: State::Translated,
            }),
            None,
            None,
            None,
        ];
        let out =
            String::from_utf8(rebuild(Format::Po, PO.as_bytes(), &multi, "de").unwrap()).unwrap();
        assert!(
            out.contains("msgstr \"\"\n\"Zeile 1\\n\"\n\"Zeile 2\"\n"),
            "{out}"
        );
        assert_eq!(
            ex(Format::Po, b"msgid \"a\nmsgstr \"\"\n")
                .unwrap_err()
                .code,
            "bad_file"
        );
    }
}
