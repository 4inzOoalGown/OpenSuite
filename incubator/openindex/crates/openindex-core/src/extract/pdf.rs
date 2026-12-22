use super::{Extracted, Outcome, Problem, SegKind, Segment};
use lopdf::content::Content;
use lopdf::{Document, Encoding, Object, ObjectId};
use std::collections::BTreeMap;

fn text_string(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    b.iter().map(|&c| c as char).collect()
}

fn title(doc: &Document) -> Option<String> {
    let info = doc.trailer.get(b"Info").ok()?;
    let (_, info) = doc.dereference(info).ok()?;
    let t = info.as_dict().ok()?.get(b"Title").ok()?;
    let (_, t) = doc.dereference(t).ok()?;
    match t {
        Object::String(b, _) => {
            let s = text_string(b).trim().to_string();
            (!s.is_empty()).then_some(s)
        }
        _ => None,
    }
}

const MAX_PAGES: usize = 5000;
const MAX_CONTENT: usize = 64 << 20;

fn num(o: Option<&Object>) -> f32 {
    o.and_then(|o| o.as_float().ok()).unwrap_or(0.0)
}

struct Layout {
    out: String,
    x: f32,
    y: f32,
    lx: f32,
    ly: f32,
    scale: f32,
    size: f32,
    end_x: Option<f32>,
    last_y: Option<f32>,
    last_len: usize,
    moved: bool,
}

impl Layout {
    fn break_before(&mut self) {
        if let Some(prev) = self.last_y {
            if (prev - self.y).abs() > 0.5 {
                self.newline();
            } else if self.moved {
                let em = (self.size * self.scale).abs().max(1.0);
                let gap = self.end_x.map(|e| self.x - e).unwrap_or(em);
                if self.last_len > 2 || gap > 0.15 * em {
                    self.space();
                }
            }
        }
        self.moved = false;
    }
    fn newline(&mut self) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }
    fn space(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with(char::is_whitespace) {
            self.out.push(' ');
        }
    }
    fn show(&mut self, enc: &Encoding, ops: &[Object]) {
        self.break_before();
        let start = self.out.chars().count();
        for o in ops {
            match o {
                Object::String(b, _) => {
                    if let Ok(s) = Document::decode_text(enc, b) {
                        self.out.push_str(&s);
                    }
                }
                Object::Array(items) => {
                    for i in items {
                        match i {
                            Object::String(b, _) => {
                                if let Ok(s) = Document::decode_text(enc, b) {
                                    self.out.push_str(&s);
                                }
                            }
                            Object::Integer(_) | Object::Real(_)
                                if i.as_float().unwrap_or(0.0) < -180.0 =>
                            {
                                self.space()
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        let n = self.out.chars().count() - start;
        self.last_len = n;
        self.last_y = Some(self.y);
        self.end_x = Some(self.x + n as f32 * 0.5 * self.size * self.scale);
    }
}

fn page_text(doc: &Document, page: ObjectId) -> Result<String, lopdf::Error> {
    let fonts = doc.get_page_fonts(page)?;
    let enc: BTreeMap<Vec<u8>, Encoding> = fonts
        .into_iter()
        .filter_map(|(n, f)| {
            f.get_font_encoding_with_limit(doc, MAX_CONTENT)
                .ok()
                .map(|e| (n, e))
        })
        .collect();
    let content = Content::decode(&doc.get_page_content_with_limit(page, MAX_CONTENT)?)?;
    let mut l = Layout {
        out: String::new(),
        x: 0.0,
        y: 0.0,
        lx: 0.0,
        ly: 0.0,
        scale: 1.0,
        size: 10.0,
        end_x: None,
        last_y: None,
        last_len: 0,
        moved: false,
    };
    let mut cur: Option<&Encoding> = None;
    for op in &content.operations {
        let a = &op.operands;
        match op.operator.as_str() {
            "BT" => {
                (l.x, l.y, l.lx, l.ly, l.scale) = (0.0, 0.0, 0.0, 0.0, 1.0);
                l.moved = true;
            }
            "Tf" => {
                cur = a
                    .first()
                    .and_then(|o| o.as_name().ok())
                    .and_then(|n| enc.get(n));
                l.size = num(a.get(1)).abs().max(1.0);
            }
            "Td" | "TD" => {
                l.lx += num(a.first()) * l.scale;
                l.ly += num(a.get(1)) * l.scale;
                (l.x, l.y) = (l.lx, l.ly);
                l.moved = true;
            }
            "Tm" => {
                l.scale = num(a.first()).abs().max(num(a.get(3)).abs()).max(0.01);
                (l.lx, l.ly) = (num(a.get(4)), num(a.get(5)));
                (l.x, l.y) = (l.lx, l.ly);
                l.moved = true;
            }
            "T*" => l.newline(),
            "Tj" | "TJ" => {
                if let Some(e) = cur {
                    l.show(e, a);
                }
            }
            "'" | "\"" => {
                l.newline();
                if let Some(e) = cur {
                    l.show(e, &a[a.len().saturating_sub(1)..]);
                }
            }
            _ => {}
        }
    }
    Ok(l.out)
}

pub fn extract(bytes: &[u8]) -> Outcome {
    let doc = Document::load_mem(bytes).map_err(|e| {
        let m = e.to_string();
        if m.to_lowercase().contains("encrypt") || m.to_lowercase().contains("password") {
            Problem::new("encrypted", "the PDF is password protected")
        } else {
            Problem::new("error", format!("PDF could not be read: {m}"))
        }
    })?;
    if doc.is_encrypted() {
        return Err(Problem::new("encrypted", "the PDF is password protected"));
    }
    let pages = doc.get_pages();
    let mut segments = Vec::with_capacity(pages.len());
    let mut empty = 0u32;
    let mut failed = 0usize;
    for &n in pages.keys().take(MAX_PAGES) {
        let text = match page_text(&doc, pages[&n]) {
            Ok(t) => crate::text::clean(&t),
            Err(_) => {
                failed += 1;
                String::new()
            }
        };
        if !text.chars().any(char::is_alphanumeric) {
            empty += 1;
        }
        segments.push(Segment {
            kind: SegKind::Page,
            n,
            label: n.to_string(),
            text,
            unit: None,
            base: 1,
        });
    }
    if failed > 0 && failed == segments.len() {
        return Err(Problem::new("error", "no page could be decoded"));
    }
    Ok(Extracted {
        title: title(&doc),
        pages: pages.len() as u32,
        empty_pages: empty,
        note: None,
        segments,
    })
}
