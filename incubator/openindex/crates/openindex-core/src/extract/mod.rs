mod epub;
mod html;
mod mail;
mod office;
mod pdf;
mod rtf;
mod xml;

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Text,
    Markdown,
    Csv,
    Html,
    Pdf,
    Docx,
    Xlsx,
    Pptx,
    Odt,
    Ods,
    Odp,
    Rtf,
    Eml,
    Msg,
    Epub,
    Legacy,
}

impl Format {
    pub fn of(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "txt" | "text" | "log" | "rst" | "org" | "tex" => Format::Text,
            "md" | "markdown" => Format::Markdown,
            "csv" | "tsv" => Format::Csv,
            "html" | "htm" | "xhtml" => Format::Html,
            "pdf" => Format::Pdf,
            "docx" | "docm" | "dotx" => Format::Docx,
            "xlsx" | "xlsm" => Format::Xlsx,
            "pptx" | "pptm" => Format::Pptx,
            "odt" | "ott" => Format::Odt,
            "ods" | "ots" => Format::Ods,
            "odp" | "otp" => Format::Odp,
            "rtf" => Format::Rtf,
            "eml" => Format::Eml,
            "msg" => Format::Msg,
            "epub" => Format::Epub,
            "doc" | "xls" | "ppt" | "wpd" | "pages" | "numbers" | "key" => Format::Legacy,
            _ => return None,
        })
    }
    pub fn group(self) -> &'static str {
        match self {
            Format::Text | Format::Markdown => "text",
            Format::Csv | Format::Xlsx | Format::Ods => "sheet",
            Format::Html => "html",
            Format::Pdf => "pdf",
            Format::Docx | Format::Odt | Format::Rtf | Format::Epub => "word",
            Format::Pptx | Format::Odp => "slides",
            Format::Eml | Format::Msg => "mail",
            Format::Legacy => "other",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Format::Text => "text",
            Format::Markdown => "markdown",
            Format::Csv => "csv",
            Format::Html => "html",
            Format::Pdf => "pdf",
            Format::Docx => "docx",
            Format::Xlsx => "xlsx",
            Format::Pptx => "pptx",
            Format::Odt => "odt",
            Format::Ods => "ods",
            Format::Odp => "odp",
            Format::Rtf => "rtf",
            Format::Eml => "eml",
            Format::Msg => "msg",
            Format::Epub => "epub",
            Format::Legacy => "legacy",
        }
    }
    pub fn version(self) -> i64 {
        match self {
            Format::Html | Format::Pptx | Format::Rtf => 2,
            _ => 1,
        }
    }
}

pub const GROUPS: &[&str] = &["pdf", "word", "sheet", "slides", "mail", "text", "html"];

pub const SUPPORTED_EXT: &[&str] = &[
    "txt", "text", "log", "rst", "org", "tex", "md", "markdown", "csv", "tsv", "html", "htm",
    "xhtml", "pdf", "docx", "docm", "dotx", "xlsx", "xlsm", "pptx", "pptm", "odt", "ott", "ods",
    "ots", "odp", "otp", "rtf", "eml", "msg", "epub", "doc", "xls", "ppt", "wpd", "pages",
    "numbers", "key",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SegKind {
    Page,
    Sheet,
    Slide,
    Section,
    Chapter,
    Notes,
    Attachment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Line,
    Row,
    Paragraph,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Segment {
    pub kind: SegKind,
    pub n: u32,
    pub label: String,
    pub text: String,
    pub unit: Option<Unit>,
    pub base: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Extracted {
    pub title: Option<String>,
    pub segments: Vec<Segment>,
    pub pages: u32,
    pub empty_pages: u32,
    pub note: Option<String>,
}

impl Extracted {
    pub fn chars(&self) -> usize {
        self.segments.iter().map(|s| s.text.len()).sum()
    }
    pub fn has_text(&self) -> bool {
        self.segments
            .iter()
            .any(|s| s.text.chars().any(char::is_alphanumeric))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub status: &'static str,
    pub detail: String,
}

impl Problem {
    pub fn new(status: &'static str, detail: impl Into<String>) -> Problem {
        Problem {
            status,
            detail: detail.into(),
        }
    }
    fn error(detail: impl Into<String>) -> Problem {
        Problem::new("error", detail)
    }
}

pub type Outcome = std::result::Result<Extracted, Problem>;

pub const MAX_PART: u64 = 64 * 1024 * 1024;

pub fn extract(format: Format, name: &str, bytes: &[u8]) -> Outcome {
    let out = match format {
        Format::Text => plain(bytes, Unit::Line),
        Format::Markdown => {
            let mut e = plain(bytes, Unit::Line)?;
            e.title = e.segments.first().and_then(|s| {
                s.text
                    .lines()
                    .find_map(|l| l.strip_prefix("# ").map(|t| t.trim().to_string()))
            });
            Ok(e)
        }
        Format::Csv => {
            let text = decode(bytes);
            let sep = if name.to_ascii_lowercase().ends_with(".tsv") {
                '\t'
            } else {
                ','
            };
            let rows: Vec<String> = text.lines().map(|l| csv_line(l, sep)).collect();
            Ok(Extracted {
                title: None,
                segments: vec![Segment {
                    kind: SegKind::Sheet,
                    n: 1,
                    label: String::new(),
                    text: rows.join("\n"),
                    unit: Some(Unit::Row),
                    base: 1,
                }],
                pages: 1,
                empty_pages: 0,
                note: None,
            })
        }
        Format::Html => {
            let (title, text) = html::to_text(&decode(bytes));
            let mut e = split_lines(&crate::text::clean(&text), Unit::Line);
            e.title = title;
            Ok(e)
        }
        Format::Pdf => pdf::extract(bytes),
        Format::Docx => office::docx(bytes),
        Format::Xlsx => office::xlsx(bytes),
        Format::Pptx => office::pptx(bytes),
        Format::Odt | Format::Ods | Format::Odp => office::odf(format, bytes),
        Format::Rtf => rtf::extract(bytes),
        Format::Eml => mail::eml(bytes),
        Format::Msg => mail::msg(bytes),
        Format::Epub => epub::extract(bytes),
        Format::Legacy => Err(Problem::new(
            "unsupported",
            "legacy binary or proprietary format is not supported",
        )),
    }?;
    if !out.has_text() {
        if format == Format::Pdf {
            return Err(Problem::new("no_text", "no text layer, OCR not done"));
        }
        return Err(Problem::new("no_text", "no text found"));
    }
    Ok(out)
}

fn plain(bytes: &[u8], unit: Unit) -> Outcome {
    Ok(split_lines(&decode(bytes), unit))
}

const LINES_PER_SECTION: usize = 400;

fn split_lines(text: &str, unit: Unit) -> Extracted {
    let lines: Vec<&str> = text.lines().collect();
    let mut segments = Vec::new();
    for (i, part) in lines.chunks(LINES_PER_SECTION).enumerate() {
        let first = i * LINES_PER_SECTION + 1;
        segments.push(Segment {
            kind: SegKind::Section,
            n: i as u32 + 1,
            label: format!("{}-{}", first, first + part.len() - 1),
            text: part.join("\n"),
            unit: Some(unit),
            base: first as u32,
        });
    }
    if segments.is_empty() {
        segments.push(Segment {
            kind: SegKind::Section,
            n: 1,
            label: String::new(),
            text: String::new(),
            unit: Some(unit),
            base: 1,
        });
    }
    let pages = segments.len() as u32;
    Extracted {
        title: None,
        segments,
        pages,
        empty_pages: 0,
        note: None,
    }
}

fn csv_line(line: &str, sep: char) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                out.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push('\t'),
            c => out.push(c),
        }
    }
    out
}

const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

pub fn decode(bytes: &[u8]) -> String {
    if let Some(b) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(b).into_owned();
    }
    if bytes.len() >= 2 && (bytes[..2] == [0xFF, 0xFE] || bytes[..2] == [0xFE, 0xFF]) {
        let le = bytes[0] == 0xFF;
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| {
                if le {
                    u16::from_le_bytes(*c)
                } else {
                    u16::from_be_bytes(*c)
                }
            })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9F => CP1252[(b - 0x80) as usize],
                _ => b as char,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_bom_utf16_and_cp1252() {
        assert_eq!(decode(b"\xEF\xBB\xBFabc"), "abc");
        assert_eq!(decode(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
        assert_eq!(decode(b"Gr\xFC\xDFe \x80 \x93x\x94"), "Grüße € “x”");
    }

    #[test]
    fn csv_cells_become_tabs() {
        assert_eq!(
            csv_line("a,\"b, c\",\"say \"\"hi\"\"\"", ','),
            "a\tb, c\tsay \"hi\""
        );
    }

    #[test]
    fn long_text_is_split_into_line_sections() {
        let t: String = (1..=900).map(|i| format!("line {i}\n")).collect();
        let e = extract(Format::Text, "a.txt", t.as_bytes()).unwrap();
        assert_eq!(e.segments.len(), 3);
        assert_eq!(e.segments[1].base, 401);
        assert_eq!(e.segments[2].label, "801-900");
    }

    #[test]
    fn legacy_is_unsupported() {
        assert_eq!(
            extract(Format::Legacy, "a.doc", b"\xD0\xCF")
                .unwrap_err()
                .status,
            "unsupported"
        );
        assert_eq!(Format::of(Path::new("X.DOCX")), Some(Format::Docx));
        assert_eq!(Format::of(Path::new("x.exe")), None);
    }
}
