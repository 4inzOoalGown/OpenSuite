use super::{remap, render_text, utf8, Doc, Enc, Format, Piece, State, Target, Unit};
use crate::text::ph;
use crate::xml::{self, local, Kind, Tok};
use crate::{Error, Result};

pub fn version(bytes: &[u8]) -> Result<Format> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).into_owned();
    let tag = head
        .find("<xliff")
        .and_then(|i| head[i..].find('>').map(|e| head[i..i + e + 1].to_string()))
        .ok_or_else(|| Error::bad_file("xliff", "no <xliff> element found"))?;
    match xml::attr(&tag, "version").as_deref() {
        Some("1.0") | Some("1.1") | Some("1.2") => Ok(Format::Xliff12),
        Some(v) if v.starts_with("2.") => Ok(Format::Xliff20),
        v => Err(Error::new(
            "unsupported_format",
            format!("XLIFF version {} is not supported", v.unwrap_or("?")),
        )
        .with("ext", format!("xliff {}", v.unwrap_or("?")))),
    }
}

struct XUnit {
    unit: Unit,
    source_end: usize,
    indent: String,
    target_name: String,
    target: Option<(usize, usize, String, bool)>,
    seg_tag: Option<(usize, usize)>,
}

struct Parsed {
    v2: bool,
    units: Vec<XUnit>,
    roots: Vec<(usize, usize)>,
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

fn inline(s: &str, toks: &[Tok], a: usize, b: usize, v2: bool) -> (String, Vec<String>) {
    let mut text = String::new();
    let mut tags = Vec::new();
    let mut i = a;
    while i < b {
        let t = &toks[i];
        match t.kind {
            Kind::Text => text.push_str(&xml::decode(t.raw(s))),
            Kind::Start if !v2 && matches!(local(&t.name), "ph" | "bpt" | "ept" | "it") => {
                let e = matching(toks, i).min(b.saturating_sub(1)).max(i);
                tags.push(s[t.start..toks[e].end].to_string());
                text.push_str(&ph(tags.len()));
                i = e + 1;
                continue;
            }
            _ => {
                tags.push(t.raw(s).to_string());
                text.push_str(&ph(tags.len()));
            }
        }
        i += 1;
    }
    (text, tags)
}

fn existing_state(v2: bool, raw: &str) -> Option<String> {
    let st = xml::attr(raw, "state").unwrap_or_default();
    Some(
        match (v2, st.as_str()) {
            (_, "final") | (_, "signed-off") | (true, "reviewed") => "approved",
            (false, s) if s.starts_with("needs-") || s == "new" => "draft",
            (true, "initial") => "draft",
            _ => "translated",
        }
        .into(),
    )
}

fn parse(s: &str) -> Result<Parsed> {
    let toks = xml::tokens(s).map_err(|e| Error::bad_file("xliff", e))?;
    let root = toks
        .iter()
        .find(|t| t.kind == Kind::Start && local(&t.name) == "xliff")
        .ok_or_else(|| Error::bad_file("xliff", "no <xliff> element found"))?;
    let v2 = xml::attr(root.raw(s), "version").is_some_and(|v| v.starts_with('2'));
    let mut p = Parsed {
        v2,
        units: Vec::new(),
        roots: Vec::new(),
    };
    if v2 {
        p.roots.push((root.start, root.end));
    }
    let unit_name = if v2 { "unit" } else { "trans-unit" };
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        if t.kind == Kind::Start && !v2 && local(&t.name) == "file" {
            p.roots.push((t.start, t.end));
        }
        if !(t.kind == Kind::Start && local(&t.name) == unit_name) {
            i += 1;
            continue;
        }
        let end = matching(&toks, i);
        let raw = t.raw(s);
        if xml::attr(raw, "translate").is_some_and(|v| v == "no") {
            i = end + 1;
            continue;
        }
        let id = xml::attr(raw, "id").unwrap_or_default();
        let ctx = match xml::attr(raw, "resname").or_else(|| xml::attr(raw, "name")) {
            Some(r) if r != id => format!("{id} · {r}"),
            _ => id,
        };
        let mut notes = Vec::new();
        let mut seg: Option<(usize, usize)> = None;
        let mut cur: Option<XUnit> = None;
        let mut k = i + 1;
        let flush = |cur: &mut Option<XUnit>, p: &mut Parsed| {
            if let Some(x) = cur.take() {
                p.units.push(x);
            }
        };
        while k < end {
            let u = &toks[k];
            let ln = local(&u.name);
            match (u.kind, ln) {
                (Kind::Start, "note") => {
                    let e = matching(&toks, k);
                    notes.push(
                        (k + 1..e)
                            .map(|j| xml::decode(toks[j].raw(s)))
                            .collect::<String>(),
                    );
                    k = e;
                }
                (Kind::Start, "segment") if v2 => {
                    flush(&mut cur, &mut p);
                    seg = Some((u.start, u.end));
                }
                (Kind::Start, "ignorable") if v2 => {
                    flush(&mut cur, &mut p);
                    k = matching(&toks, k);
                    seg = None;
                }
                (Kind::Start, "source") if !v2 || seg.is_some() => {
                    flush(&mut cur, &mut p);
                    let e = matching(&toks, k);
                    let (text, tags) = inline(s, &toks, k + 1, e, v2);
                    let indent = if k > 0
                        && toks[k - 1].kind == Kind::Text
                        && toks[k - 1].raw(s).trim().is_empty()
                    {
                        toks[k - 1].raw(s).to_string()
                    } else {
                        String::new()
                    };
                    let target_name = match u.name.rsplit_once(':') {
                        Some((pfx, _)) => format!("{pfx}:target"),
                        None => "target".into(),
                    };
                    let mut unit = Unit::new(text, tags, Enc::Xml, false).with_context(ctx.clone());
                    unit.note = notes.join("\n");
                    cur = Some(XUnit {
                        unit,
                        source_end: toks[e].end,
                        indent,
                        target_name,
                        target: None,
                        seg_tag: seg.filter(|_| v2),
                    });
                    k = e;
                }
                (Kind::Start | Kind::Empty, "target") if cur.is_some() => {
                    let x = cur.as_mut().unwrap();
                    let (e, inner_end) = if u.kind == Kind::Start {
                        let e = matching(&toks, k);
                        (e, e)
                    } else {
                        (k, k + 1)
                    };
                    if u.kind == Kind::Start {
                        let (text, tags) = inline(s, &toks, k + 1, inner_end, v2);
                        let src_tags: Vec<String> = x
                            .unit
                            .tags
                            .iter()
                            .map(|p| match p.first() {
                                Some(Piece::Fixed(f)) => f.clone(),
                                _ => String::new(),
                            })
                            .collect();
                        if crate::text::has_words(&text) {
                            if let Some(r) = remap(&text, &tags, &src_tags) {
                                x.unit.existing = Some(r);
                                let st_raw = if v2 {
                                    seg.map(|(a, b)| s[a..b].to_string()).unwrap_or_default()
                                } else {
                                    u.raw(s).to_string()
                                };
                                x.unit.existing_state = existing_state(v2, &st_raw);
                            }
                        }
                    }
                    x.target = Some((
                        u.start,
                        toks[e].end,
                        u.raw(s).to_string(),
                        u.kind == Kind::Empty,
                    ));
                    k = e;
                }
                (Kind::End, "segment") if v2 => {
                    flush(&mut cur, &mut p);
                    seg = None;
                }
                _ => {}
            }
            k += 1;
        }
        flush(&mut cur, &mut p);
        for x in p
            .units
            .iter_mut()
            .rev()
            .take_while(|x| x.unit.context == ctx)
        {
            if x.unit.note.is_empty() {
                x.unit.note = notes.join("\n");
            }
        }
        i = end + 1;
    }
    Ok(p)
}

pub fn extract(bytes: &[u8]) -> Result<Doc> {
    let (s, crlf, bom) = utf8(Format::Xliff12, bytes)?;
    let p = parse(&s)?;
    let format = if p.v2 {
        Format::Xliff20
    } else {
        Format::Xliff12
    };
    let units: Vec<Unit> = p
        .units
        .into_iter()
        .filter(|x| crate::text::has_words(&x.unit.text))
        .map(|x| x.unit)
        .collect();
    let skeleton = (0..units.len()).map(Piece::Unit).collect();
    Ok(Doc {
        format,
        units,
        skeleton,
        crlf: false,
        bom,
    })
    .map(|mut d| {
        d.crlf = crlf;
        d
    })
}

pub fn rebuild(bytes: &[u8], targets: &[Option<Target>], tgt: &str) -> Result<Vec<u8>> {
    let raw = std::str::from_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).map_err(
        |_| Error::bad_file("xliff", "the file is not valid UTF-8").with("reason", "not_utf8"),
    )?;
    let p = parse(raw)?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let lang_attr = if p.v2 { "trgLang" } else { "target-language" };
    for (a, b) in &p.roots {
        let tag = &raw[*a..*b];
        if xml::attr(tag, lang_attr).is_none() {
            edits.push((*a, *b, xml::set_attr(tag, lang_attr, tgt)));
        }
    }
    let units: Vec<&XUnit> = p
        .units
        .iter()
        .filter(|x| crate::text::has_words(&x.unit.text))
        .collect();
    for (i, x) in units.iter().enumerate() {
        let Some(Some(t)) = targets.get(i) else {
            continue;
        };
        let content = render_text(&[], &x.unit, &t.text, &[], 0);
        let state = match (p.v2, t.state) {
            (false, State::Draft) => "needs-review-translation",
            (_, State::Approved) => "final",
            _ => "translated",
        };
        let open = |base: &str| {
            if p.v2 {
                base.to_string()
            } else {
                xml::set_attr(base, "state", state)
            }
        };
        match &x.target {
            Some((a, b, start_tag, empty)) => {
                let st = if *empty {
                    format!("{}>", start_tag.trim_end_matches("/>").trim_end())
                } else {
                    start_tag.clone()
                };
                edits.push((
                    *a,
                    *b,
                    format!("{}{content}</{}>", open(&st), x.target_name),
                ));
            }
            None => {
                let st = format!("<{}>", x.target_name);
                edits.push((
                    x.source_end,
                    x.source_end,
                    format!("{}{}{content}</{}>", x.indent, open(&st), x.target_name),
                ));
            }
        }
        if let Some((a, b)) = x.seg_tag {
            let mut tag = xml::set_attr(&raw[a..b], "state", state);
            if t.state == State::Draft {
                tag = xml::set_attr(&tag, "subState", "opentranslate:draft");
            }
            edits.push((a, b, tag));
        }
    }
    edits.sort_by_key(|e| (e.0, e.1));
    let mut out = String::with_capacity(raw.len() + 1024);
    let mut last = 0;
    for (a, b, r) in edits {
        if a < last {
            continue;
        }
        out.push_str(&raw[last..a]);
        out.push_str(&r);
        last = b;
    }
    out.push_str(&raw[last..]);
    let mut v = Vec::new();
    if bytes.starts_with(b"\xEF\xBB\xBF") {
        v.extend_from_slice(b"\xEF\xBB\xBF");
    }
    v.extend_from_slice(out.as_bytes());
    Ok(v)
}

#[cfg(test)]
mod tests {
    use crate::formats::{extract as ex, rebuild, Format, State, Target};

    const X12: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" datatype="plaintext" original="app">
    <body>
      <trans-unit id="1" resname="greeting">
        <source>Hello <g id="b">bold</g> world &amp; more<x id="br"/></source>
        <note>Start screen</note>
      </trans-unit>
      <trans-unit id="2">
        <source>Save <ph id="1">%s</ph></source>
        <target state="needs-review-translation">Speichern <ph id="1">%s</ph></target>
      </trans-unit>
      <trans-unit id="3" translate="no"><source>Brand</source></trans-unit>
    </body>
  </file>
</xliff>
"#;

    const X20: &str = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en">
 <file id="f1">
  <unit id="u1">
   <segment>
    <source>First <pc id="1">part</pc>.</source>
   </segment>
   <ignorable><source> </source></ignorable>
   <segment state="initial">
    <source>Second<ph id="2"/></source>
    <target/>
   </segment>
  </unit>
 </file>
</xliff>
"#;

    #[test]
    fn xliff12() {
        let d = ex(Format::Xliff12, X12.as_bytes()).unwrap();
        assert_eq!(d.format, Format::Xliff12);
        let texts: Vec<&str> = d.units.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(texts, ["Hello ⟦1⟧bold⟦2⟧ world & more⟦3⟧", "Save ⟦1⟧"]);
        assert_eq!(d.units[0].context, "1 · greeting");
        assert_eq!(d.units[0].note, "Start screen");
        assert_eq!(d.units[1].existing.as_deref(), Some("Speichern ⟦1⟧"));
        assert_eq!(d.units[1].existing_state.as_deref(), Some("draft"));
        let none = vec![None, None];
        let same =
            String::from_utf8(rebuild(Format::Xliff12, X12.as_bytes(), &none, "de").unwrap())
                .unwrap();
        assert_eq!(
            same,
            X12.replace(
                "original=\"app\">",
                "original=\"app\" target-language=\"de\">"
            )
        );
        let t = vec![
            Some(Target {
                text: "Hallo ⟦1⟧fette⟦2⟧ Welt & mehr⟦3⟧".into(),
                state: State::Translated,
            }),
            Some(Target {
                text: "⟦1⟧ speichern".into(),
                state: State::Approved,
            }),
        ];
        let out =
            String::from_utf8(rebuild(Format::Xliff12, X12.as_bytes(), &t, "de").unwrap()).unwrap();
        assert!(out.contains("</source>\n        <target state=\"translated\">Hallo <g id=\"b\">fette</g> Welt &amp; mehr<x id=\"br\"/></target>\n        <note>"), "{out}");
        assert!(
            out.contains("<target state=\"final\"><ph id=\"1\">%s</ph> speichern</target>"),
            "{out}"
        );
        assert!(crate::xml::tokens(&out).is_ok());
    }

    #[test]
    fn xliff20() {
        let d = ex(Format::Xliff20, X20.as_bytes()).unwrap();
        assert_eq!(d.format, Format::Xliff20);
        let texts: Vec<&str> = d.units.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(texts, ["First ⟦1⟧part⟦2⟧.", "Second⟦1⟧"]);
        let t = vec![
            Some(Target {
                text: "Erster ⟦1⟧Teil⟦2⟧.".into(),
                state: State::Draft,
            }),
            Some(Target {
                text: "Zweiter⟦1⟧".into(),
                state: State::Approved,
            }),
        ];
        let out =
            String::from_utf8(rebuild(Format::Xliff20, X20.as_bytes(), &t, "de").unwrap()).unwrap();
        assert!(
            out.contains(r#"version="2.0" srcLang="en" trgLang="de">"#),
            "{out}"
        );
        assert!(out.contains("<segment state=\"translated\" subState=\"opentranslate:draft\">\n    <source>First <pc id=\"1\">part</pc>.</source>\n    <target>Erster <pc id=\"1\">Teil</pc>.</target>"), "{out}");
        assert!(out.contains("<segment state=\"final\">\n    <source>Second<ph id=\"2\"/></source>\n    <target>Zweiter<ph id=\"2\"/></target>"), "{out}");
        assert!(crate::xml::tokens(&out).is_ok());
    }
}
