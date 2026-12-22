use crate::lang;
use crate::store::Term;
use crate::text::find_term;
use crate::xml::{self, Kind};
use crate::{Error, Result};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TermHit {
    pub id: i64,
    pub source: String,
    pub target: String,
    pub note: String,
    pub start: usize,
    pub end: usize,
    pub in_target: bool,
}

pub fn hits(source: &str, target: &str, terms: &[Term]) -> Vec<TermHit> {
    let mut out: Vec<TermHit> = Vec::new();
    let mut sorted: Vec<&Term> = terms.iter().collect();
    sorted.sort_by_key(|t| std::cmp::Reverse(t.source.chars().count()));
    for t in sorted {
        for (s, e) in find_term(source, &t.source, t.case_sensitive) {
            if out
                .iter()
                .any(|h| h.start < e && s < h.end && h.source != t.source)
            {
                continue;
            }
            let in_target = !target.trim().is_empty()
                && !find_term(target, &t.target, t.case_sensitive).is_empty();
            out.push(TermHit {
                id: t.id,
                source: t.source.clone(),
                target: t.target.clone(),
                note: t.note.clone(),
                start: s,
                end: e,
                in_target,
            });
        }
    }
    out.sort_by_key(|h| (h.start, h.id));
    out
}

pub fn missing(source: &str, target: &str, terms: &[Term]) -> Vec<TermHit> {
    let all = hits(source, target, terms);
    let mut out: Vec<TermHit> = Vec::new();
    for h in &all {
        if h.in_target
            || all
                .iter()
                .any(|x| x.start == h.start && x.end == h.end && x.in_target)
            || out.iter().any(|x| x.source.eq_ignore_ascii_case(&h.source))
        {
            continue;
        }
        out.push(h.clone());
    }
    out
}

pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let delim = [',', ';', '\t']
        .into_iter()
        .max_by_key(|d| first.matches(*d).count())
        .unwrap_or(',');
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => {
                quoted = true;
                any = true;
            }
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                if any || row.iter().any(|f| !f.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
                any = false;
            }
            c if c == delim => {
                row.push(std::mem::take(&mut field));
                any = true;
            }
            c => {
                field.push(c);
                any = true;
            }
        }
    }
    if any || !field.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r', ';', '\t']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv_line(fields: &[&str]) -> String {
    let mut s = fields
        .iter()
        .map(|f| csv_field(f))
        .collect::<Vec<_>>()
        .join(",");
    s.push_str("\r\n");
    s
}

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Parsed {
    pub terms: Vec<Term>,
    pub skipped: Vec<(usize, String)>,
}

fn truthy(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "ja" | "x"
    )
}

pub fn glossary_csv(text: &str, src: &str, tgt: &str) -> Parsed {
    let rows = parse_csv(text);
    let mut p = Parsed::default();
    let Some(first) = rows.first() else { return p };
    let lower: Vec<String> = first
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let header = lower
        .iter()
        .any(|h| h == "source" || h == "target" || h == "term");
    let col = |names: &[&str]| lower.iter().position(|h| names.contains(&h.as_str()));
    let (cs, ct, cn, csl, ctl, ccs) = if header {
        (
            col(&["source", "term", "source_term"]).unwrap_or(0),
            col(&["target", "translation", "target_term"]).unwrap_or(1),
            col(&["note", "notes", "comment", "definition"]),
            col(&["src", "source_lang", "source_language"]),
            col(&["tgt", "target_lang", "target_language"]),
            col(&["case_sensitive", "case"]),
        )
    } else {
        (0, 1, Some(2), None, None, None)
    };
    for (i, r) in rows.iter().enumerate().skip(usize::from(header)) {
        let get = |c: Option<usize>| {
            c.and_then(|c| r.get(c))
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        let source = get(Some(cs));
        let target = get(Some(ct));
        if source.is_empty() || target.is_empty() {
            p.skipped.push((i + 1, "empty".into()));
            continue;
        }
        let s = csl
            .map(|c| get(Some(c)))
            .filter(|x| !x.is_empty())
            .unwrap_or_else(|| src.to_string());
        let t = ctl
            .map(|c| get(Some(c)))
            .filter(|x| !x.is_empty())
            .unwrap_or_else(|| tgt.to_string());
        match lang::pair(&s, &t) {
            Ok((s, t)) => p.terms.push(Term {
                id: 0,
                src: s,
                tgt: t,
                source,
                target,
                note: get(cn),
                case_sensitive: ccs.is_some_and(|c| truthy(&get(Some(c)))),
                updated: 0,
            }),
            Err(e) => p.skipped.push((i + 1, e.code.into())),
        }
    }
    p
}

type Entry = (Vec<(String, String)>, String, usize);

pub fn glossary_tbx(text: &str, src: &str, tgt: &str) -> Result<Parsed> {
    let toks = xml::tokens(text).map_err(|e| Error::bad_file("tbx", e))?;
    if !toks
        .iter()
        .any(|t| t.kind == Kind::Start && matches!(xml::local(&t.name), "martif" | "tbx"))
    {
        return Err(Error::bad_file("tbx", "no <martif> or <tbx> root element"));
    }
    let mut p = Parsed::default();
    let mut entry: Option<Entry> = None;
    let mut lang = String::new();
    let mut i = 0;
    let mut n = 0;
    while i < toks.len() {
        let t = &toks[i];
        let ln = xml::local(&t.name);
        match (t.kind, ln) {
            (Kind::Start, "termEntry" | "conceptEntry") => {
                n += 1;
                entry = Some((Vec::new(), String::new(), n));
            }
            (Kind::Start, "langSet" | "langSec") => {
                lang = xml::attr(t.raw(text), "xml:lang").unwrap_or_default();
            }
            (Kind::Start, "term" | "descrip" | "note") => {
                let mut j = i + 1;
                let mut s = String::new();
                while j < toks.len() && !(toks[j].kind == Kind::End && toks[j].name == t.name) {
                    if toks[j].kind == Kind::Text {
                        s.push_str(&xml::decode(toks[j].raw(text)));
                    }
                    j += 1;
                }
                if let Some(e) = entry.as_mut() {
                    if ln == "term" {
                        e.0.push((lang.clone(), s.trim().to_string()));
                    } else if e.1.is_empty() {
                        e.1 = s.trim().to_string();
                    }
                }
                i = j;
            }
            (Kind::End, "termEntry" | "conceptEntry") => {
                if let Some((terms, note, no)) = entry.take() {
                    let ss: Vec<&String> = terms
                        .iter()
                        .filter(|(l, _)| lang::tmx_matches(l, src))
                        .map(|(_, t)| t)
                        .collect();
                    let ts: Vec<&String> = terms
                        .iter()
                        .filter(|(l, _)| lang::tmx_matches(l, tgt))
                        .map(|(_, t)| t)
                        .collect();
                    if ss.is_empty() || ts.is_empty() {
                        p.skipped.push((no, "no_pair".into()));
                    }
                    for s in &ss {
                        for t in &ts {
                            if !s.is_empty() && !t.is_empty() {
                                p.terms.push(Term {
                                    id: 0,
                                    src: src.into(),
                                    tgt: tgt.into(),
                                    source: (*s).clone(),
                                    target: (*t).clone(),
                                    note: note.clone(),
                                    case_sensitive: false,
                                    updated: 0,
                                });
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(p)
}

pub fn to_csv(terms: &[Term]) -> String {
    let mut s = csv_line(&["src", "tgt", "source", "target", "note", "case_sensitive"]);
    for t in terms {
        s.push_str(&csv_line(&[
            &t.src,
            &t.tgt,
            &t.source,
            &t.target,
            &t.note,
            if t.case_sensitive { "1" } else { "0" },
        ]));
    }
    s
}

pub fn to_tbx(terms: &[Term], src: &str) -> String {
    let e = xml::escape_text;
    let a = xml::escape_attr;
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<martif type=\"TBX-Basic\" xml:lang=\"{}\">\n  <martifHeader>\n    <fileDesc><sourceDesc><p>OpenTranslate glossary export</p></sourceDesc></fileDesc>\n  </martifHeader>\n  <text>\n    <body>\n",
        a(src)
    );
    for (i, t) in terms.iter().enumerate() {
        s.push_str(&format!("      <termEntry id=\"t{}\">\n", i + 1));
        if !t.note.is_empty() {
            s.push_str(&format!(
                "        <descrip type=\"definition\">{}</descrip>\n",
                e(&t.note)
            ));
        }
        s.push_str(&format!(
            "        <langSet xml:lang=\"{}\"><tig><term>{}</term></tig></langSet>\n",
            a(&t.src),
            e(&t.source)
        ));
        s.push_str(&format!(
            "        <langSet xml:lang=\"{}\"><tig><term>{}</term></tig></langSet>\n",
            a(&t.tgt),
            e(&t.target)
        ));
        s.push_str("      </termEntry>\n");
    }
    s.push_str("    </body>\n  </text>\n</martif>\n");
    s
}

pub fn dictionary_csv(text: &str) -> (Vec<(String, String)>, usize) {
    let rows = parse_csv(text);
    let header = rows.first().is_some_and(|r| {
        r.first().is_some_and(|h| {
            matches!(
                h.trim().to_ascii_lowercase().as_str(),
                "source" | "term" | "word"
            )
        })
    });
    let mut out = Vec::new();
    let mut skipped = 0;
    for r in rows.iter().skip(usize::from(header)) {
        match (r.first(), r.get(1)) {
            (Some(s), Some(t)) if !s.trim().is_empty() && !t.trim().is_empty() => {
                out.push((s.trim().to_string(), t.trim().to_string()))
            }
            _ => skipped += 1,
        }
    }
    (out, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(s: &str, t: &str) -> Term {
        Term {
            id: 1,
            src: "en".into(),
            tgt: "de".into(),
            source: s.into(),
            target: t.into(),
            note: String::new(),
            case_sensitive: false,
            updated: 0,
        }
    }

    #[test]
    fn hits_and_missing() {
        let terms = vec![
            term("printer", "Drucker"),
            term("laser printer", "Laserdrucker"),
        ];
        let h = hits("The laser printer and the printer.", "", &terms);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].source, "laser printer");
        assert_eq!(h[1].source, "printer");
        let m = missing("The printer is ready.", "Der Drucker ist bereit.", &terms);
        assert!(m.is_empty());
        let m = missing("The printer is ready.", "Das Gerät ist bereit.", &terms);
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn csv_roundtrip() {
        let p = glossary_csv(
            "source;target;note\nprinter;Drucker;\"device; \"\"office\"\"\"\n;empty;\n",
            "en",
            "de",
        );
        assert_eq!(p.terms.len(), 1);
        assert_eq!(p.terms[0].note, "device; \"office\"");
        assert_eq!(p.skipped.len(), 1);
        let csv = to_csv(&p.terms);
        let back = glossary_csv(&csv, "fr", "it");
        assert_eq!(back.terms[0].src, "en");
        assert_eq!(back.terms[0].note, "device; \"office\"");
        let plain = glossary_csv("tray,Fach\nscanner,Scanner,a note\n", "en", "de");
        assert_eq!(plain.terms.len(), 2);
        assert_eq!(plain.terms[1].note, "a note");
    }

    #[test]
    fn tbx_roundtrip() {
        let terms = vec![Term {
            note: "Office <device> & more".into(),
            ..term("printer", "Drucker")
        }];
        let x = to_tbx(&terms, "en");
        let p = glossary_tbx(&x, "en", "de").unwrap();
        assert_eq!(
            p.terms,
            vec![Term {
                id: 0,
                ..terms[0].clone()
            }]
        );
        let v3 = r#"<tbx type="TBX-Basic" style="dca" xml:lang="en" xmlns="urn:iso:std:iso:30042:ed-2"><text><body><conceptEntry id="c1"><langSec xml:lang="en-GB"><termSec><term>tray</term></termSec></langSec><langSec xml:lang="de-CH"><termSec><term>Fach</term></termSec></langSec></conceptEntry><conceptEntry id="c2"><langSec xml:lang="fr"><termSec><term>bac</term></termSec></langSec></conceptEntry></body></text></tbx>"#;
        let p = glossary_tbx(v3, "en", "de").unwrap();
        assert_eq!(p.terms.len(), 1);
        assert_eq!(p.terms[0].target, "Fach");
        assert_eq!(p.skipped.len(), 1);
        assert_eq!(
            glossary_tbx("<a/>", "en", "de").unwrap_err().code,
            "bad_file"
        );
    }
}
