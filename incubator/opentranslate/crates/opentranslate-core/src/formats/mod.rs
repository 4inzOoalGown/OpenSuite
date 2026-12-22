pub mod docx;
pub mod html;
pub mod markdown;
pub mod odt;
pub mod package;
pub mod po;
pub mod pptx;
pub mod runs;
pub mod subtitle;
pub mod xliff;
pub mod xlsx;

use crate::text::{self, Part};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Text,
    Markdown,
    Html,
    Srt,
    Vtt,
    Po,
    Xliff12,
    Xliff20,
    Docx,
    Xlsx,
    Pptx,
    Odt,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Text => "text",
            Format::Markdown => "markdown",
            Format::Html => "html",
            Format::Srt => "srt",
            Format::Vtt => "vtt",
            Format::Po => "po",
            Format::Xliff12 => "xliff12",
            Format::Xliff20 => "xliff20",
            Format::Docx => "docx",
            Format::Xlsx => "xlsx",
            Format::Pptx => "pptx",
            Format::Odt => "odt",
        }
    }
    pub fn parse(s: &str) -> Option<Format> {
        ALL.iter().copied().find(|f| f.as_str() == s)
    }
}

pub const ALL: [Format; 12] = [
    Format::Text,
    Format::Markdown,
    Format::Html,
    Format::Srt,
    Format::Vtt,
    Format::Po,
    Format::Xliff12,
    Format::Xliff20,
    Format::Docx,
    Format::Xlsx,
    Format::Pptx,
    Format::Odt,
];

pub fn table() -> Value {
    let row = |f: Format, ext: &[&str], keeps: &[&str], not: &[&str]| json!({ "format": f.as_str(), "extensions": ext, "keeps": keeps, "not": not });
    json!([
        row(
            Format::Text,
            &["txt"],
            &["line_endings", "blank_lines", "whitespace"],
            &["encodings"]
        ),
        row(
            Format::Markdown,
            &["md", "markdown"],
            &[
                "code_blocks",
                "inline_code",
                "link_urls",
                "images",
                "front_matter",
                "html_blocks",
                "tables",
                "list_markers"
            ],
            &["image_alt", "html_block_text"]
        ),
        row(
            Format::Html,
            &["html", "htm", "xhtml"],
            &[
                "tags",
                "attributes",
                "scripts_styles",
                "code_pre",
                "translate_no",
                "comments"
            ],
            &["css_content", "js_strings"]
        ),
        row(
            Format::Srt,
            &["srt"],
            &["timings", "numbering", "inline_tags"],
            &["reflow"]
        ),
        row(
            Format::Vtt,
            &["vtt"],
            &["timings", "cue_settings", "notes_styles", "inline_tags"],
            &["reflow"]
        ),
        row(
            Format::Po,
            &["po", "pot"],
            &[
                "comments",
                "context",
                "placeholders",
                "plural_forms",
                "fuzzy_flag"
            ],
            &["plural_count"]
        ),
        row(
            Format::Xliff12,
            &["xlf", "xliff"],
            &["inline_elements", "state", "other_elements"],
            &["seg_source", "alt_trans"]
        ),
        row(
            Format::Xliff20,
            &["xlf", "xliff"],
            &["inline_elements", "state", "other_elements"],
            &["modules"]
        ),
        row(
            Format::Docx,
            &["docx"],
            &[
                "runs",
                "styles",
                "tabs_breaks",
                "fields",
                "headers_footers",
                "footnotes",
                "images"
            ],
            &["comments", "text_boxes_order", "tracked_changes"]
        ),
        row(
            Format::Xlsx,
            &["xlsx"],
            &[
                "formulas",
                "numbers_dates",
                "runs",
                "cell_styles",
                "sheet_names",
                "images"
            ],
            &["table_headers", "charts", "comments"]
        ),
        row(
            Format::Pptx,
            &["pptx"],
            &[
                "runs",
                "layouts",
                "tabs_breaks",
                "fields",
                "speaker_notes",
                "images"
            ],
            &["charts", "comments"]
        ),
        row(
            Format::Odt,
            &["odt"],
            &[
                "inline_tags",
                "styles",
                "tabs_breaks",
                "fields",
                "headers_footers",
                "footnotes",
                "images"
            ],
            &["comments", "tracked_changes"]
        ),
    ])
}

pub fn detect(path: &Path, bytes: &[u8]) -> Result<Format> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    Ok(match ext.as_str() {
        "txt" | "text" => Format::Text,
        "md" | "markdown" => Format::Markdown,
        "html" | "htm" | "xhtml" => Format::Html,
        "srt" => Format::Srt,
        "vtt" => Format::Vtt,
        "po" | "pot" => Format::Po,
        "xlf" | "xliff" => xliff::version(bytes)?,
        "docx" => Format::Docx,
        "xlsx" => Format::Xlsx,
        "pptx" => Format::Pptx,
        "odt" => Format::Odt,
        _ => {
            return Err(Error::new(
                "unsupported_format",
                format!("files of type .{ext} are not supported"),
            )
            .with("ext", ext)
            .with("path", path.display().to_string()))
        }
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Fixed(String),
    Unit(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enc {
    Raw,
    Html,
    HtmlAttr,
    Xml,
    Odf,
}

impl Enc {
    pub fn escape(self, s: &str) -> String {
        match self {
            Enc::Raw => s.to_string(),
            Enc::Xml => crate::xml::escape_text(s),
            Enc::Odf => odt::escape(s),
            Enc::Html | Enc::HtmlAttr => {
                let mut o = String::with_capacity(s.len());
                for c in s.chars() {
                    match c {
                        '&' => o.push_str("&amp;"),
                        '<' => o.push_str("&lt;"),
                        '>' => o.push_str("&gt;"),
                        '\u{a0}' => o.push_str("&nbsp;"),
                        '"' if self == Enc::HtmlAttr => o.push_str("&quot;"),
                        c => o.push(c),
                    }
                }
                o
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Unit {
    pub text: String,
    pub tags: Vec<Vec<Piece>>,
    pub enc: Enc,
    pub split: bool,
    pub existing: Option<String>,
    pub existing_state: Option<String>,
    pub context: String,
    pub note: String,
    pub raw: Option<String>,
    pub raw_pieces: Option<Vec<Piece>>,
}

impl Unit {
    pub fn new(text: String, tags: Vec<String>, enc: Enc, split: bool) -> Unit {
        Unit {
            text,
            tags: tags.into_iter().map(|t| vec![Piece::Fixed(t)]).collect(),
            enc,
            split,
            existing: None,
            existing_state: None,
            context: String::new(),
            note: String::new(),
            raw: None,
            raw_pieces: None,
        }
    }
    pub fn with_context(mut self, c: impl Into<String>) -> Unit {
        self.context = c.into();
        self
    }
}

#[derive(Debug, Clone)]
pub struct Doc {
    pub format: Format,
    pub units: Vec<Unit>,
    pub skeleton: Vec<Piece>,
    pub crlf: bool,
    pub bom: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Draft,
    Translated,
    Approved,
}

#[derive(Debug, Clone)]
pub struct Target {
    pub text: String,
    pub state: State,
}

pub fn utf8(format: Format, bytes: &[u8]) -> Result<(String, bool, bool)> {
    let (bom, body) = match bytes.strip_prefix(b"\xEF\xBB\xBF") {
        Some(b) => (true, b),
        None => (false, bytes),
    };
    if body.starts_with(b"\xFF\xFE") || body.starts_with(b"\xFE\xFF") {
        return Err(Error::bad_file(
            format.as_str(),
            "UTF-16 files are not supported; save the file as UTF-8",
        )
        .with("reason", "utf16"));
    }
    let s = std::str::from_utf8(body).map_err(|_| {
        Error::bad_file(format.as_str(), "the file is not valid UTF-8").with("reason", "not_utf8")
    })?;
    let crlf = s.contains("\r\n");
    Ok((
        if crlf {
            s.replace("\r\n", "\n")
        } else {
            s.to_string()
        },
        crlf,
        bom,
    ))
}

pub struct Builder {
    pub units: Vec<Unit>,
    pub skeleton: Vec<Piece>,
}

impl Builder {
    pub fn new() -> Builder {
        Builder {
            units: Vec::new(),
            skeleton: Vec::new(),
        }
    }
    pub fn fixed(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        if let Some(Piece::Fixed(last)) = self.skeleton.last_mut() {
            last.push_str(s);
        } else {
            self.skeleton.push(Piece::Fixed(s.to_string()));
        }
    }
    pub fn add(&mut self, u: Unit) -> usize {
        self.units.push(u);
        self.units.len() - 1
    }
    pub fn unit(&mut self, u: Unit) {
        let i = self.add(u);
        self.skeleton.push(Piece::Unit(i));
    }
    pub fn pieces(&mut self, p: Vec<Piece>) {
        for x in p {
            match x {
                Piece::Fixed(s) => self.fixed(&s),
                u => self.skeleton.push(u),
            }
        }
    }
    pub fn text_or_fixed(&mut self, u: Unit, raw: &str) {
        if text::has_words(&u.text) {
            self.unit(u);
        } else {
            self.fixed(raw);
        }
    }
    pub fn finish(self, format: Format, crlf: bool, bom: bool) -> Doc {
        Doc {
            format,
            units: self.units,
            skeleton: self.skeleton,
            crlf,
            bom,
        }
    }
}

impl Default for Builder {
    fn default() -> Self {
        Builder::new()
    }
}

pub fn render_unit(units: &[Unit], i: usize, targets: &[Option<Target>], depth: usize) -> String {
    let u = &units[i];
    match targets.get(i).and_then(|t| t.as_ref()) {
        Some(t) => render_text(units, u, &t.text, targets, depth),
        None => match (&u.raw, &u.raw_pieces) {
            (Some(r), _) => r.clone(),
            (_, Some(p)) => render_pieces(units, p, targets, depth + 1),
            _ => render_text(units, u, &u.text, targets, depth),
        },
    }
}

pub fn render_text(
    units: &[Unit],
    u: &Unit,
    text: &str,
    targets: &[Option<Target>],
    depth: usize,
) -> String {
    let mut out = String::new();
    for p in text::parts(text) {
        match p {
            Part::Text(t) => out.push_str(&u.enc.escape(t)),
            Part::Ph(n) => match u.tags.get(n.wrapping_sub(1)) {
                Some(pieces) => out.push_str(&render_pieces(units, pieces, targets, depth + 1)),
                None => out.push_str(&u.enc.escape(&text::ph(n))),
            },
        }
    }
    out
}

pub fn render_pieces(
    units: &[Unit],
    pieces: &[Piece],
    targets: &[Option<Target>],
    depth: usize,
) -> String {
    let mut out = String::new();
    for p in pieces {
        match p {
            Piece::Fixed(s) => out.push_str(s),
            Piece::Unit(j) if depth < 8 => out.push_str(&render_unit(units, *j, targets, depth)),
            Piece::Unit(j) => out.push_str(&units[*j].text),
        }
    }
    out
}

pub fn extract(format: Format, bytes: &[u8]) -> Result<Doc> {
    match format {
        Format::Text => {
            let (s, crlf, bom) = utf8(format, bytes)?;
            Ok(plain(&s).finish(format, crlf, bom))
        }
        Format::Markdown => {
            let (s, crlf, bom) = utf8(format, bytes)?;
            Ok(markdown::extract(&s).finish(format, crlf, bom))
        }
        Format::Html => {
            let (s, crlf, bom) = utf8(format, bytes)?;
            Ok(html::extract(&s).finish(format, crlf, bom))
        }
        Format::Srt | Format::Vtt => {
            let (s, crlf, bom) = utf8(format, bytes)?;
            Ok(subtitle::extract(&s, format == Format::Vtt).finish(format, crlf, bom))
        }
        Format::Po => po::extract(bytes),
        Format::Xliff12 | Format::Xliff20 => xliff::extract(bytes),
        Format::Docx => docx::extract(bytes),
        Format::Xlsx => xlsx::extract(bytes),
        Format::Pptx => pptx::extract(bytes),
        Format::Odt => odt::extract(bytes),
    }
}

pub fn check_tags(units: &[Unit], targets: &[Option<Target>]) -> Vec<usize> {
    let mut bad = Vec::new();
    for (i, u) in units.iter().enumerate() {
        if let Some(Some(t)) = targets.get(i) {
            if text::placeholders(&u.text) != text::placeholders(&t.text) {
                bad.push(i);
            }
        }
    }
    bad
}

pub fn check_order(units: &[Unit], targets: &[Option<Target>]) -> Vec<usize> {
    units
        .iter()
        .zip(targets)
        .enumerate()
        .filter(|(_, (u, t))| {
            u.enc == Enc::Odf && t.as_ref().is_some_and(|t| !odt::order_ok(u, &t.text))
        })
        .map(|(i, _)| i)
        .collect()
}

pub fn rebuild(
    format: Format,
    bytes: &[u8],
    targets: &[Option<Target>],
    tgt: &str,
) -> Result<Vec<u8>> {
    match format {
        Format::Po => po::rebuild(bytes, targets),
        Format::Xliff12 | Format::Xliff20 => xliff::rebuild(bytes, targets, tgt),
        Format::Docx => docx::rebuild(bytes, targets),
        Format::Xlsx => xlsx::rebuild(bytes, targets),
        Format::Pptx => pptx::rebuild(bytes, targets),
        Format::Odt => odt::rebuild(bytes, targets),
        _ => {
            let doc = extract(format, bytes)?;
            if targets.len() != doc.units.len() {
                return Err(Error::new(
                    "changed_source",
                    "the stored source no longer matches its segments",
                ));
            }
            let mut s = render_pieces(&doc.units, &doc.skeleton, targets, 0);
            if doc.crlf {
                s = s.replace('\n', "\r\n");
            }
            let mut out = Vec::with_capacity(s.len() + 3);
            if doc.bom {
                out.extend_from_slice(b"\xEF\xBB\xBF");
            }
            out.extend_from_slice(s.as_bytes());
            Ok(out)
        }
    }
}

pub fn plain(s: &str) -> Builder {
    let mut b = Builder::new();
    let mut pos = 0;
    let mut para: Option<(usize, usize)> = None;
    for line in s.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let body = line.strip_suffix('\n').unwrap_or(line);
        if body.trim().is_empty() {
            if let Some((ps, pe)) = para.take() {
                b.text_or_fixed(
                    Unit::new(s[ps..pe].to_string(), vec![], Enc::Raw, true),
                    &s[ps..pe],
                );
                b.fixed(&s[pe..start]);
            }
            b.fixed(line);
        } else {
            let end = start + body.len();
            para = Some(match para {
                Some((ps, _)) => (ps, end),
                None => (start, end),
            });
        }
    }
    if let Some((ps, pe)) = para {
        b.text_or_fixed(
            Unit::new(s[ps..pe].to_string(), vec![], Enc::Raw, true),
            &s[ps..pe],
        );
        b.fixed(&s[pe..]);
    }
    b
}

pub fn remap(existing: &str, existing_tags: &[String], source_tags: &[String]) -> Option<String> {
    let mut out = String::new();
    for p in text::parts(existing) {
        match p {
            Part::Text(t) => out.push_str(t),
            Part::Ph(n) => {
                let raw = existing_tags.get(n.wrapping_sub(1))?;
                let k = source_tags.iter().position(|s| s == raw)?;
                out.push_str(&text::ph(k + 1));
            }
        }
    }
    Some(out)
}

#[cfg(test)]
pub fn roundtrip(f: Format, src: &str) {
    let d = extract(f, src.as_bytes()).unwrap();
    let none: Vec<Option<Target>> = vec![None; d.units.len()];
    assert_eq!(
        String::from_utf8(rebuild(f, src.as_bytes(), &none, "de").unwrap()).unwrap(),
        src
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text() {
        let s = "Title line\n\nFirst para. Second sentence.\nwrapped line\n\n\n  Indented.\n";
        roundtrip(Format::Text, s);
        let d = extract(Format::Text, s.as_bytes()).unwrap();
        assert_eq!(d.units.len(), 3);
        assert_eq!(
            d.units[1].text,
            "First para. Second sentence.\nwrapped line"
        );
        let t = vec![
            Some(Target {
                text: "Titel".into(),
                state: State::Translated,
            }),
            None,
            Some(Target {
                text: "Eingerückt.".into(),
                state: State::Translated,
            }),
        ];
        let out =
            String::from_utf8(rebuild(Format::Text, s.as_bytes(), &t, "de").unwrap()).unwrap();
        assert_eq!(
            out,
            "Titel\n\nFirst para. Second sentence.\nwrapped line\n\n\nEingerückt.\n"
        );
        let crlf = "A b.\r\n\r\nC d.\r\n";
        roundtrip(Format::Text, crlf);
        let bom = "\u{feff}Hallo Welt";
        roundtrip(Format::Text, bom);
        assert_eq!(
            extract(Format::Text, b"\xff\xfeA\0").unwrap_err().code,
            "bad_file"
        );
    }

    #[test]
    fn detects() {
        assert_eq!(detect(Path::new("a.MD"), b"").unwrap(), Format::Markdown);
        assert_eq!(
            detect(Path::new("a.pdf"), b"").unwrap_err().code,
            "unsupported_format"
        );
        assert_eq!(
            detect(
                Path::new("a.xlf"),
                br#"<xliff version="2.0" srcLang="en"/>"#
            )
            .unwrap(),
            Format::Xliff20
        );
        assert_eq!(
            detect(
                Path::new("a.xlf"),
                br#"<?xml version="1.0"?><xliff version="1.2"/>"#
            )
            .unwrap(),
            Format::Xliff12
        );
    }
}
