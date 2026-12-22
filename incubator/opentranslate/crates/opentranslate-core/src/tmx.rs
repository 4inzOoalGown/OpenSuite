use crate::lang;
use crate::store::TmEntry;
use crate::xml::{self, Kind};
use crate::{Error, Result};

pub struct Imported {
    pub pairs: Vec<(String, String)>,
    pub units: usize,
    pub skipped: usize,
}

pub fn parse(text: &str, src: &str, tgt: &str) -> Result<Imported> {
    let toks = xml::tokens(text).map_err(|e| Error::bad_file("tmx", e))?;
    if !toks
        .iter()
        .any(|t| t.kind == Kind::Start && xml::local(&t.name) == "tmx")
    {
        return Err(Error::bad_file("tmx", "no <tmx> root element"));
    }
    let mut out = Imported {
        pairs: Vec::new(),
        units: 0,
        skipped: 0,
    };
    let mut tuv: Vec<(String, String)> = Vec::new();
    let mut lang = String::new();
    let mut in_seg = false;
    let mut code_depth = 0usize;
    let mut seg = String::new();
    for t in &toks {
        let ln = xml::local(&t.name);
        match (t.kind, ln) {
            (Kind::Start, "tu") => tuv.clear(),
            (Kind::Start, "tuv") => {
                let raw = t.raw(text);
                lang = xml::attr(raw, "xml:lang")
                    .or_else(|| xml::attr(raw, "lang"))
                    .unwrap_or_default();
            }
            (Kind::Start, "seg") => {
                in_seg = true;
                seg.clear();
            }
            (Kind::Start, "bpt" | "ept" | "ph" | "it" | "ut") if in_seg => code_depth += 1,
            (Kind::End, "bpt" | "ept" | "ph" | "it" | "ut") if in_seg => {
                code_depth = code_depth.saturating_sub(1)
            }
            (Kind::Text, _) if in_seg && code_depth == 0 => seg.push_str(&xml::decode(t.raw(text))),
            (Kind::End, "seg") => {
                in_seg = false;
                tuv.push((lang.clone(), seg.trim().to_string()));
            }
            (Kind::End, "tu") => {
                out.units += 1;
                let s = tuv
                    .iter()
                    .find(|(l, x)| lang::tmx_matches(l, src) && !x.is_empty());
                let g = tuv
                    .iter()
                    .find(|(l, x)| lang::tmx_matches(l, tgt) && !x.is_empty());
                match (s, g) {
                    (Some(s), Some(g)) => out.pairs.push((s.1.clone(), g.1.clone())),
                    _ => out.skipped += 1,
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

pub fn write(entries: &[TmEntry], src: &str, tgt: &str) -> String {
    let e = xml::escape_text;
    let a = xml::escape_attr;
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tmx version=\"1.4\">\n  <header creationtool=\"OpenTranslate\" creationtoolversion=\"{}\" segtype=\"sentence\" o-tmf=\"OpenTranslate\" adminlang=\"en\" srclang=\"{}\" datatype=\"plaintext\"/>\n  <body>\n",
        env!("CARGO_PKG_VERSION"),
        a(src)
    );
    for x in entries {
        s.push_str(&format!(
            "    <tu creationdate=\"{}\"><prop type=\"x-origin\">{}</prop>\n      <tuv xml:lang=\"{}\"><seg>{}</seg></tuv>\n      <tuv xml:lang=\"{}\"><seg>{}</seg></tuv>\n    </tu>\n",
            crate::iso(x.updated),
            e(&x.origin),
            a(src),
            e(&x.source),
            a(tgt),
            e(&x.target)
        ));
    }
    s.push_str("  </body>\n</tmx>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tmx_roundtrip() {
        let e = vec![TmEntry {
            id: 1,
            src: "en".into(),
            tgt: "de".into(),
            source: "Fish & <chips>".into(),
            target: "Fisch & <Pommes>".into(),
            origin: "approved".into(),
            updated: 0,
        }];
        let x = write(&e, "en", "de");
        let p = parse(&x, "en", "de").unwrap();
        assert_eq!(
            p.pairs,
            vec![("Fish & <chips>".to_string(), "Fisch & <Pommes>".to_string())]
        );
        let ext = r#"<tmx version="1.4"><header/><body><tu><tuv xml:lang="EN-US"><seg>Press <bpt i="1">&lt;b&gt;</bpt>OK<ept i="1">&lt;/b&gt;</ept></seg></tuv><tuv xml:lang="de-DE"><seg>Drücken Sie <bpt i="1">&lt;b&gt;</bpt>OK<ept i="1">&lt;/b&gt;</ept></seg></tuv></tu><tu><tuv xml:lang="fr"><seg>Bonjour</seg></tuv></tu></body></tmx>"#;
        let p = parse(ext, "en", "de").unwrap();
        assert_eq!(
            p.pairs,
            vec![("Press OK".to_string(), "Drücken Sie OK".to_string())]
        );
        assert_eq!((p.units, p.skipped), (2, 1));
        assert!(parse("<x/>", "en", "de").is_err());
    }
}
