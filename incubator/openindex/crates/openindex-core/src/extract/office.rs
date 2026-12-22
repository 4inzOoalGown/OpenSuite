use super::xml::{walk, X};
use super::{Extracted, Format, Outcome, Problem, SegKind, Segment, Unit, MAX_PART};
use std::collections::HashMap;
use std::io::{Cursor, Read};

type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

pub(super) fn open(bytes: &[u8]) -> Result<Zip<'_>, Problem> {
    zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| {
        if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            Problem::new(
                "encrypted",
                "the file is password protected or a legacy binary file",
            )
        } else {
            Problem::error(format!("not a valid zip container: {e}"))
        }
    })
}

fn part(z: &mut Zip<'_>, name: &str) -> Result<Option<String>, Problem> {
    let mut left = u64::MAX;
    part_within(z, name, &mut left)
}

pub(super) fn part_within(
    z: &mut Zip<'_>,
    name: &str,
    left: &mut u64,
) -> Result<Option<String>, Problem> {
    let max = MAX_PART.min(*left);
    let f = match z.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(Problem::error(format!("{name}: {e}"))),
    };
    if f.size() > max {
        return Err(Problem::new(
            "too_large",
            format!("{name} is larger than {} MiB when unpacked", max >> 20),
        ));
    }
    let mut buf = Vec::with_capacity(f.size() as usize);
    f.take(max + 1)
        .read_to_end(&mut buf)
        .map_err(|e| Problem::error(format!("{name}: {e}")))?;
    if buf.len() as u64 > max {
        return Err(Problem::new("too_large", format!("{name} is too large")));
    }
    *left -= buf.len() as u64;
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

pub(super) fn need(z: &mut Zip<'_>, name: &str) -> Result<String, Problem> {
    part(z, name)?.ok_or_else(|| Problem::error(format!("{name} is missing")))
}

pub(super) fn xml_err(name: &str) -> impl Fn(String) -> Problem + '_ {
    move |e| Problem::error(format!("{name}: {e}"))
}

pub(super) fn title_from(xml: Option<String>) -> Option<String> {
    let xml = xml?;
    let mut inside = false;
    let mut t = String::new();
    walk(&xml, |e| match e {
        X::Open("title", _) => inside = true,
        X::Close("title") => inside = false,
        X::Text(s) if inside => t.push_str(s),
        _ => {}
    })
    .ok()?;
    let t = t.trim().to_string();
    (!t.is_empty()).then_some(t)
}

fn rels(z: &mut Zip<'_>, name: &str, base: &str) -> Result<HashMap<String, String>, Problem> {
    let mut map = HashMap::new();
    if let Some(x) = part(z, name)? {
        walk(&x, |e| {
            if let X::Open("Relationship", a) = e {
                if let (Some(id), Some(t)) = (a.exact("Id"), a.exact("Target")) {
                    let p = match t.strip_prefix('/') {
                        Some(abs) => abs.to_string(),
                        None => format!("{base}{t}"),
                    };
                    map.insert(id.to_string(), p);
                }
            }
        })
        .map_err(xml_err(name))?;
    }
    Ok(map)
}

pub(super) struct Pages {
    segs: Vec<Segment>,
    lines: Vec<String>,
    base: u32,
    para: u32,
    breaks: bool,
}

impl Pages {
    pub(super) fn new() -> Pages {
        Pages {
            segs: Vec::new(),
            lines: Vec::new(),
            base: 1,
            para: 0,
            breaks: false,
        }
    }
    pub(super) fn line(&mut self, s: &str, continued: bool) {
        let s = s.trim();
        if s.is_empty() {
            return;
        }
        if !continued {
            self.para += 1;
        }
        if self.lines.is_empty() {
            self.base = self.para.max(1);
        }
        self.lines.push(s.to_string());
    }
    pub(super) fn page_break(&mut self) {
        self.breaks = true;
        let n = self.segs.len() as u32 + 1;
        self.segs.push(Segment {
            kind: SegKind::Page,
            n,
            label: n.to_string(),
            text: self.lines.join("\n"),
            unit: Some(Unit::Paragraph),
            base: self.base,
        });
        self.lines.clear();
        self.base = self.para + 1;
    }
    pub(super) fn finish(mut self, title: Option<String>) -> Extracted {
        if self.breaks {
            self.page_break();
            while self.segs.len() > 1 && self.segs.last().is_some_and(|s| s.text.is_empty()) {
                self.segs.pop();
            }
        } else {
            self.segs.push(Segment {
                kind: SegKind::Section,
                n: 1,
                label: String::new(),
                text: self.lines.join("\n"),
                unit: Some(Unit::Paragraph),
                base: 1,
            });
        }
        let pages = self.segs.len() as u32;
        let empty_pages = self.segs.iter().filter(|s| s.text.is_empty()).count() as u32;
        Extracted {
            title,
            segments: self.segs,
            pages,
            empty_pages,
            note: None,
        }
    }
}

pub fn docx(bytes: &[u8]) -> Outcome {
    let mut z = open(bytes)?;
    let doc = need(&mut z, "word/document.xml")?;
    let title = title_from(part(&mut z, "docProps/core.xml")?);
    let mut pages = Pages::new();
    let mut cur = String::new();
    let mut continued = false;
    let mut in_t = false;
    let mut skip = 0u32;
    walk(&doc, |e| match e {
        X::Open("p", _) => {
            cur.clear();
            continued = false;
        }
        X::Close("p") => {
            pages.line(&cur, continued);
            cur.clear();
        }
        X::Open("t", _) => in_t = true,
        X::Close("t") => in_t = false,
        X::Open("delText" | "instrText" | "footnoteReference", _) => skip += 1,
        X::Close("delText" | "instrText" | "footnoteReference") => skip = skip.saturating_sub(1),
        X::Open("tab", _) if skip == 0 => cur.push('\t'),
        X::Open("cr", _) => cur.push(' '),
        X::Open("br", a) => {
            if a.get("type") == Some("page") {
                let had = !cur.trim().is_empty();
                pages.line(&cur, continued);
                cur.clear();
                continued = continued || had;
                pages.page_break();
            } else {
                cur.push(' ');
            }
        }
        X::Open("lastRenderedPageBreak", _) => {
            let had = !cur.trim().is_empty();
            pages.line(&cur, continued);
            cur.clear();
            continued = continued || had;
            pages.page_break();
        }
        X::Close("tc") => {}
        X::Text(s) if in_t && skip == 0 => cur.push_str(s),
        _ => {}
    })
    .map_err(xml_err("word/document.xml"))?;
    Ok(pages.finish(title))
}

const MAX_ROWS_PER_SEG: u32 = 2000;

struct Sheets {
    segs: Vec<Segment>,
}

impl Sheets {
    fn push(&mut self, name: &str, rows: &[(u32, String)]) {
        let mut start = 0;
        while start < rows.len() {
            let base = rows[start].0;
            let mut end = start;
            while end + 1 < rows.len()
                && rows[end + 1].0 - base < MAX_ROWS_PER_SEG
                && rows[end + 1].0 - rows[end].0 <= 200
            {
                end += 1;
            }
            let mut text = String::new();
            let mut at = base;
            for (r, line) in &rows[start..=end] {
                while at < *r {
                    text.push('\n');
                    at += 1;
                }
                text.push_str(line);
            }
            self.segs.push(Segment {
                kind: SegKind::Sheet,
                n: self.segs.len() as u32 + 1,
                label: name.to_string(),
                text,
                unit: Some(Unit::Row),
                base,
            });
            start = end + 1;
        }
    }
    fn finish(self, title: Option<String>, sheets: u32) -> Extracted {
        Extracted {
            title,
            segments: self.segs,
            pages: sheets,
            empty_pages: 0,
            note: None,
        }
    }
}

pub fn xlsx(bytes: &[u8]) -> Outcome {
    let mut z = open(bytes)?;
    let wb = need(&mut z, "xl/workbook.xml")?;
    let title = title_from(part(&mut z, "docProps/core.xml")?);
    let rel = rels(&mut z, "xl/_rels/workbook.xml.rels", "xl/")?;
    let mut sheets: Vec<(String, String)> = Vec::new();
    walk(&wb, |e| {
        if let X::Open("sheet", a) = e {
            if let (Some(n), Some(id)) = (a.exact("name"), a.exact("r:id")) {
                if let Some(t) = rel.get(id) {
                    sheets.push((n.to_string(), t.clone()));
                }
            }
        }
    })
    .map_err(xml_err("xl/workbook.xml"))?;
    let mut shared: Vec<String> = Vec::new();
    if let Some(ss) = part(&mut z, "xl/sharedStrings.xml")? {
        let mut cur = String::new();
        let (mut in_t, mut in_ph) = (false, false);
        walk(&ss, |e| match e {
            X::Open("si", _) => cur.clear(),
            X::Close("si") => shared.push(std::mem::take(&mut cur)),
            X::Open("rPh", _) => in_ph = true,
            X::Close("rPh") => in_ph = false,
            X::Open("t", _) => in_t = true,
            X::Close("t") => in_t = false,
            X::Text(s) if in_t && !in_ph => cur.push_str(s),
            _ => {}
        })
        .map_err(xml_err("xl/sharedStrings.xml"))?;
    }
    let mut out = Sheets { segs: Vec::new() };
    let count = sheets.len() as u32;
    for (name, target) in sheets {
        let Some(x) = part(&mut z, &target)? else {
            continue;
        };
        let mut rows: Vec<(u32, String)> = Vec::new();
        let mut row_n = 0u32;
        let mut cells: Vec<String> = Vec::new();
        let mut ty = String::new();
        let mut val = String::new();
        let (mut in_v, mut in_is_t) = (false, false);
        walk(&x, |e| match e {
            X::Open("row", a) => {
                row_n = a
                    .exact("r")
                    .and_then(|r| r.parse().ok())
                    .unwrap_or(row_n + 1);
                cells.clear();
            }
            X::Close("row") => {
                if !cells.is_empty() {
                    rows.push((row_n, cells.join("\t")));
                }
            }
            X::Open("c", a) => {
                ty = a.exact("t").unwrap_or("n").to_string();
                val.clear();
            }
            X::Close("c") => {
                let v = match ty.as_str() {
                    "s" => val
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| shared.get(i).cloned())
                        .unwrap_or_default(),
                    "b" => if val.trim() == "1" { "TRUE" } else { "FALSE" }.to_string(),
                    _ => val.clone(),
                };
                let v = v.trim();
                if !v.is_empty() {
                    cells.push(v.replace(['\n', '\t'], " "));
                }
            }
            X::Open("v", _) => in_v = true,
            X::Close("v") => in_v = false,
            X::Open("t", _) => in_is_t = true,
            X::Close("t") => in_is_t = false,
            X::Text(s) if in_v || in_is_t => val.push_str(s),
            _ => {}
        })
        .map_err(xml_err(&target))?;
        out.push(&name, &rows);
    }
    Ok(out.finish(title, count))
}

pub fn pptx(bytes: &[u8]) -> Outcome {
    let mut z = open(bytes)?;
    let pres = need(&mut z, "ppt/presentation.xml")?;
    let title = title_from(part(&mut z, "docProps/core.xml")?);
    let rel = rels(&mut z, "ppt/_rels/presentation.xml.rels", "ppt/")?;
    let mut order = Vec::new();
    walk(&pres, |e| {
        if let X::Open("sldId", a) = e {
            if let Some(t) = a.exact("r:id").and_then(|id| rel.get(id)) {
                order.push(t.clone());
            }
        }
    })
    .map_err(xml_err("ppt/presentation.xml"))?;
    let mut segs = Vec::new();
    let mut notes: Vec<(u32, String)> = Vec::new();
    let mut left = MAX_NOTES;
    for (i, target) in order.iter().enumerate() {
        let n = i as u32 + 1;
        let text = match part(&mut z, target)? {
            Some(x) => drawing_text(&x).map_err(xml_err(target))?,
            None => String::new(),
        };
        segs.push(Segment {
            kind: SegKind::Slide,
            n,
            label: n.to_string(),
            text,
            unit: None,
            base: 1,
        });
        if let Some(t) = slide_notes(&mut z, target, &mut left) {
            notes.push((n, t));
        }
    }
    let pages = segs.len() as u32;
    let empty_pages = segs.iter().filter(|s| s.text.is_empty()).count() as u32;
    for (slide, text) in notes {
        segs.push(Segment {
            kind: SegKind::Notes,
            n: segs.len() as u32 + 1,
            label: slide.to_string(),
            text,
            unit: None,
            base: 1,
        });
    }
    Ok(Extracted {
        title,
        segments: segs,
        pages,
        empty_pages,
        note: None,
    })
}

const MAX_NOTES: u64 = 256 * 1024 * 1024;

fn slide_notes(z: &mut Zip<'_>, slide: &str, left: &mut u64) -> Option<String> {
    let (dir, file) = slide.rsplit_once('/')?;
    let x = part_within(z, &format!("{dir}/_rels/{file}.rels"), left).ok()??;
    let mut target = None;
    walk(&x, |e| {
        if let X::Open("Relationship", a) = e {
            if a.exact("Type").is_some_and(|t| t.ends_with("/notesSlide")) {
                target = a.exact("Target").map(|t| super::epub::resolve(slide, t));
            }
        }
    })
    .ok()?;
    let x = part_within(z, &target?, left).ok()??;
    let t = notes_text(&x).ok()?;
    (!t.is_empty()).then_some(t)
}

fn notes_text(x: &str) -> Result<String, String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut in_t = false;
    let mut skip = false;
    walk(x, |e| match e {
        X::Open("sp", _) => skip = false,
        X::Close("sp") => skip = false,
        X::Open("ph", a) => {
            skip = matches!(
                a.exact("type"),
                Some("sldNum" | "hdr" | "ftr" | "dt" | "sldImg")
            )
        }
        X::Open("p", _) => cur.clear(),
        X::Close("p") => {
            let l = cur.trim();
            if !l.is_empty() && !skip {
                lines.push(l.to_string());
            }
            cur.clear();
        }
        X::Open("t", _) => in_t = true,
        X::Close("t") => in_t = false,
        X::Open("br", _) => cur.push(' '),
        X::Text(s) if in_t => cur.push_str(s),
        _ => {}
    })?;
    Ok(lines.join("\n"))
}

fn drawing_text(x: &str) -> Result<String, String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut in_t = false;
    walk(x, |e| match e {
        X::Open("p", _) => cur.clear(),
        X::Close("p") => {
            let l = cur.trim();
            if !l.is_empty() {
                lines.push(l.to_string());
            }
            cur.clear();
        }
        X::Open("t", _) => in_t = true,
        X::Close("t") => in_t = false,
        X::Open("br", _) => cur.push(' '),
        X::Text(s) if in_t => cur.push_str(s),
        _ => {}
    })?;
    Ok(lines.join("\n"))
}

pub fn odf(format: Format, bytes: &[u8]) -> Outcome {
    let mut z = open(bytes)?;
    if let Some(m) = part(&mut z, "META-INF/manifest.xml")? {
        if m.contains("encryption-data") {
            return Err(Problem::new(
                "encrypted",
                "the document is password protected",
            ));
        }
    }
    let content = need(&mut z, "content.xml")?;
    let title = title_from(part(&mut z, "meta.xml")?);
    let err = xml_err("content.xml");
    match format {
        Format::Odt => {
            let mut pages = Pages::new();
            let mut cur = String::new();
            let mut depth = 0u32;
            let mut skip = 0u32;
            let mut continued = false;
            walk(&content, |e| match e {
                X::Open("note-citation" | "note-body" | "tracked-changes" | "annotation", _) => {
                    skip += 1
                }
                X::Close("note-citation" | "note-body" | "tracked-changes" | "annotation") => {
                    skip = skip.saturating_sub(1)
                }
                _ if skip > 0 => {}
                X::Open("p" | "h", _) => {
                    if depth == 0 {
                        cur.clear();
                        continued = false;
                    }
                    depth += 1;
                }
                X::Close("p" | "h") => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        pages.line(&cur, continued);
                        cur.clear();
                    }
                }
                X::Open("s", a) if depth > 0 => {
                    let n: usize = a.get("c").and_then(|c| c.parse().ok()).unwrap_or(1);
                    cur.push_str(&" ".repeat(n.min(64)));
                }
                X::Open("tab", _) if depth > 0 => cur.push('\t'),
                X::Open("line-break", _) if depth > 0 => cur.push(' '),
                X::Open("soft-page-break", _) => {
                    let had = !cur.trim().is_empty();
                    pages.line(&cur, continued);
                    cur.clear();
                    continued = depth > 0 && (continued || had);
                    pages.page_break();
                }
                X::Text(s) if depth > 0 => cur.push_str(s),
                _ => {}
            })
            .map_err(err)?;
            Ok(pages.finish(title))
        }
        Format::Ods => {
            let mut out = Sheets { segs: Vec::new() };
            let mut name = String::new();
            let mut rows: Vec<(u32, String)> = Vec::new();
            let mut row_n = 0u32;
            let mut row_rep = 1u32;
            let mut cells: Vec<String> = Vec::new();
            let mut cell = String::new();
            let mut in_cell = false;
            let mut in_p = 0u32;
            let mut sheets = 0u32;
            walk(&content, |e| match e {
                X::Open("table", a) => {
                    name = a.get("name").unwrap_or("").to_string();
                    rows.clear();
                    row_n = 0;
                    sheets += 1;
                }
                X::Close("table") => out.push(&name, &rows),
                X::Open("table-row", a) => {
                    row_rep = a
                        .get("number-rows-repeated")
                        .and_then(|r| r.parse().ok())
                        .unwrap_or(1);
                    row_n += 1;
                    cells.clear();
                }
                X::Close("table-row") => {
                    if !cells.is_empty() {
                        rows.push((row_n, cells.join("\t")));
                    }
                    row_n += row_rep.saturating_sub(1);
                }
                X::Open("table-cell" | "covered-table-cell", _) => {
                    in_cell = true;
                    cell.clear();
                }
                X::Close("table-cell" | "covered-table-cell") => {
                    in_cell = false;
                    let v = cell.trim();
                    if !v.is_empty() {
                        cells.push(v.replace(['\n', '\t'], " "));
                    }
                }
                X::Open("p", _) if in_cell => {
                    if !cell.is_empty() {
                        cell.push(' ');
                    }
                    in_p += 1;
                }
                X::Close("p") => in_p = in_p.saturating_sub(1),
                X::Open("s", _) if in_p > 0 => cell.push(' '),
                X::Text(s) if in_p > 0 => cell.push_str(s),
                _ => {}
            })
            .map_err(err)?;
            Ok(out.finish(title, sheets))
        }
        _ => {
            let mut segs: Vec<Segment> = Vec::new();
            let mut lines: Vec<String> = Vec::new();
            let mut cur = String::new();
            let mut in_page = false;
            let mut notes = 0u32;
            let mut in_p = 0u32;
            walk(&content, |e| match e {
                X::Open("page", _) => {
                    in_page = true;
                    lines.clear();
                }
                X::Close("page") => {
                    in_page = false;
                    let n = segs.len() as u32 + 1;
                    segs.push(Segment {
                        kind: SegKind::Slide,
                        n,
                        label: n.to_string(),
                        text: lines.join("\n"),
                        unit: None,
                        base: 1,
                    });
                }
                X::Open("notes", _) => notes += 1,
                X::Close("notes") => notes = notes.saturating_sub(1),
                X::Open("p" | "h", _) if in_page && notes == 0 => {
                    if in_p == 0 {
                        cur.clear();
                    }
                    in_p += 1;
                }
                X::Close("p" | "h") if in_p > 0 => {
                    in_p -= 1;
                    if in_p == 0 {
                        let l = cur.trim();
                        if !l.is_empty() {
                            lines.push(l.to_string());
                        }
                    }
                }
                X::Open("s" | "line-break", _) if in_p > 0 => cur.push(' '),
                X::Open("tab", _) if in_p > 0 => cur.push('\t'),
                X::Text(s) if in_p > 0 => cur.push_str(s),
                _ => {}
            })
            .map_err(err)?;
            let pages = segs.len() as u32;
            let empty_pages = segs.iter().filter(|s| s.text.is_empty()).count() as u32;
            Ok(Extracted {
                title,
                segments: segs,
                pages,
                empty_pages,
                note: None,
            })
        }
    }
}
