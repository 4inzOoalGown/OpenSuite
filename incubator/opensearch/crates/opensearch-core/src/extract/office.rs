use super::xml::{walk, X};
use super::{Out, MAX_UNPACKED, TOO_LARGE};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use zip::result::ZipError;

struct Pack<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    left: u64,
}

struct Rel {
    kind: String,
    target: String,
}

impl Pack<'_> {
    fn open(bytes: &[u8]) -> Result<Pack<'_>, String> {
        if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            return Err("password protected or an old binary format".into());
        }
        let zip = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("not a valid document: {e}"))?;
        Ok(Pack {
            zip,
            left: MAX_UNPACKED,
        })
    }

    fn part(&mut self, name: &str) -> Result<Option<String>, String> {
        let f = match self.zip.by_name(name) {
            Ok(f) => f,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(e) => return Err(format!("{name}: {e}")),
        };
        if f.size() > self.left {
            return Err(TOO_LARGE.into());
        }
        let mut buf = Vec::new();
        f.take(self.left + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("{name}: {e}"))?;
        self.left = self
            .left
            .checked_sub(buf.len() as u64)
            .ok_or_else(|| TOO_LARGE.to_string())?;
        Ok(Some(match super::utf16(&buf) {
            Some(s) => s,
            None => String::from_utf8(buf)
                .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()),
        }))
    }

    fn need(&mut self, name: &str) -> Result<String, String> {
        self.part(name)?.ok_or_else(|| format!("{name} is missing"))
    }

    fn rels(&mut self, part: &str) -> Result<BTreeMap<String, Rel>, String> {
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let base = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut out = BTreeMap::new();
        if let Some(x) = self.part(&format!("{base}_rels/{file}.rels"))? {
            walk(&x, |e| {
                if let X::Open("Relationship", a) = e {
                    if let (Some(id), Some(t)) = (a.get("Id"), a.get("Target")) {
                        let target = match t.strip_prefix('/') {
                            Some(abs) => abs.to_string(),
                            None => format!("{base}{t}"),
                        };
                        let kind = a.get("Type").unwrap_or_default();
                        out.insert(id, Rel { kind, target });
                    }
                }
            })?;
        }
        Ok(out)
    }

    fn main(&mut self, default: &str) -> Result<String, String> {
        Ok(self
            .rels("")?
            .into_values()
            .find(|r| r.kind.ends_with("/officeDocument"))
            .map(|r| r.target)
            .unwrap_or_else(|| default.to_string()))
    }
}

fn paragraphs(x: &str, out: &mut Out) -> Result<(), String> {
    let mut in_t = false;
    let mut skip = 0u32;
    walk(x, |e| match e {
        X::Open("Fallback", _) => skip += 1,
        X::Close("Fallback") => skip = skip.saturating_sub(1),
        _ if skip > 0 => {}
        X::Open("t", _) => in_t = true,
        X::Close("t") => in_t = false,
        X::Open("tab" | "br" | "cr" | "lastRenderedPageBreak", _) => out.gap(' '),
        X::Close("p") => out.gap('\n'),
        X::Text(s) if in_t => out.push(s),
        _ => {}
    })
}

pub fn docx(bytes: &[u8], out: &mut Out) -> Result<(), String> {
    let mut z = Pack::open(bytes)?;
    let main = z.main("word/document.xml")?;
    let doc = z.need(&main)?;
    paragraphs(&doc, out)?;
    drop(doc);
    for r in z.rels(&main)?.into_values() {
        if r.kind.ends_with("/footnotes") || r.kind.ends_with("/endnotes") {
            if let Some(x) = z.part(&r.target)? {
                paragraphs(&x, out)?;
            }
        }
    }
    Ok(())
}

pub fn pptx(bytes: &[u8], out: &mut Out) -> Result<(), String> {
    let mut z = Pack::open(bytes)?;
    let main = z.main("ppt/presentation.xml")?;
    let pres = z.need(&main)?;
    let rels = z.rels(&main)?;
    let mut slides = Vec::new();
    walk(&pres, |e| {
        if let X::Open("sldId", a) = e {
            slides.extend(a.prefixed("id"));
        }
    })?;
    for id in slides {
        if out.full() {
            break;
        }
        let Some(r) = rels.get(&id) else {
            continue;
        };
        if let Some(x) = z.part(&r.target)? {
            paragraphs(&x, out)?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Shared {
    text: String,
    ends: Vec<u32>,
}

impl Shared {
    fn read(x: &str) -> Result<Shared, String> {
        let mut s = Shared::default();
        let (mut in_t, mut phonetic) = (false, false);
        walk(x, |e| match e {
            X::Close("si") => s.ends.push(s.text.len() as u32),
            X::Open("rPh", _) => phonetic = true,
            X::Close("rPh") => phonetic = false,
            X::Open("t", _) => in_t = true,
            X::Close("t") => in_t = false,
            X::Text(t) if in_t && !phonetic => s.text.push_str(t),
            _ => {}
        })?;
        Ok(s)
    }

    fn get(&self, i: usize) -> Option<&str> {
        let end = *self.ends.get(i)? as usize;
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        self.text.get(start..end)
    }
}

pub fn xlsx(bytes: &[u8], out: &mut Out) -> Result<(), String> {
    let mut z = Pack::open(bytes)?;
    let main = z.main("xl/workbook.xml")?;
    let book = z.need(&main)?;
    let rels = z.rels(&main)?;
    let mut sheets = Vec::new();
    walk(&book, |e| {
        if let X::Open("sheet", a) = e {
            if let (Some(name), Some(id)) = (a.get("name"), a.prefixed("id")) {
                sheets.push((name, id));
            }
        }
    })?;
    let shared = match rels.values().find(|r| r.kind.ends_with("/sharedStrings")) {
        Some(r) => z.part(&r.target)?,
        None => z.part("xl/sharedStrings.xml")?,
    };
    let shared = shared
        .map(|x| Shared::read(&x))
        .transpose()?
        .unwrap_or_default();
    for (name, id) in sheets {
        if out.full() {
            break;
        }
        let Some(r) = rels.get(&id) else {
            continue;
        };
        let Some(x) = z.part(&r.target)? else {
            continue;
        };
        out.push(&name);
        out.gap('\n');
        let mut kind = String::new();
        let mut val = String::new();
        let mut in_v = false;
        walk(&x, |e| match e {
            X::Open("c", a) => {
                kind = a.get("t").unwrap_or_default();
                val.clear();
            }
            X::Close("c") => {
                match kind.as_str() {
                    "s" => {
                        let s = val.trim().parse().ok().and_then(|i| shared.get(i));
                        out.push(s.unwrap_or_default());
                    }
                    "b" => {}
                    _ => out.push(&val),
                }
                out.gap(' ');
            }
            X::Close("row") => out.gap('\n'),
            X::Open("v" | "t", _) => in_v = true,
            X::Close("v" | "t") => in_v = false,
            X::Text(s) if in_v => val.push_str(s),
            _ => {}
        })?;
    }
    Ok(())
}

pub fn odf(ext: &str, bytes: &[u8], out: &mut Out) -> Result<(), String> {
    let mut z = Pack::open(bytes)?;
    if let Some(m) = z.part("META-INF/manifest.xml")? {
        if m.contains("encryption-data") {
            return Err("password protected".into());
        }
    }
    let content = z.need("content.xml")?;
    let (mut depth, mut skip, mut cells) = (0u32, 0u32, 0u32);
    walk(&content, |e| match e {
        X::Open("note-citation" | "tracked-changes" | "notes", _) => skip += 1,
        X::Close("note-citation" | "tracked-changes" | "notes") => skip = skip.saturating_sub(1),
        _ if skip > 0 => {}
        X::Open("table", a) if ext == "ods" => {
            out.push(&a.get("name").unwrap_or_default());
            out.gap('\n');
        }
        X::Open("table-cell", _) => cells += 1,
        X::Close("table-cell") => cells = cells.saturating_sub(1),
        X::Close("table-row") => out.gap('\n'),
        X::Open("p" | "h", _) => {
            depth += 1;
            out.gap(' ');
        }
        X::Close("p" | "h") => {
            depth = depth.saturating_sub(1);
            out.gap(if cells > 0 || depth > 0 { ' ' } else { '\n' });
        }
        X::Open("s" | "tab" | "line-break", _) => out.gap(' '),
        X::Text(s) if depth > 0 => out.push(s),
        _ => {}
    })
}
