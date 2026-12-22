use super::ops::{count_tokens, each_op, Arg};
use super::{Guard, Out, MAX_TEXT, TOO_LARGE, TOO_SLOW};
use lopdf::{
    DecompressError, Dictionary, Document, Encoding, Error, LoadOptions, Object, ObjectId, Stream,
};
use std::cell::RefCell;
use std::collections::HashMap;

const MAX_PAGES: usize = 10_000;
const MAX_STREAM: usize = 32 << 20;
const MAX_OBJECTS: usize = 64 << 20;
const MAX_TOKENS: usize = 8_000_000;
const MAX_ARRAY: usize = 500_000;
const MAX_PAGE: usize = 64 << 20;
const MAX_CMAP: usize = 2 << 20;
const MAX_FONTS: usize = 32;
const MAX_WIDTHS: usize = 1 << 20;

struct Load {
    guard: Guard,
    left: usize,
    tokens: usize,
    fail: Option<&'static str>,
}

thread_local! {
    static LOAD: RefCell<Option<Load>> = const { RefCell::new(None) };
}

fn over_limit(e: &Error) -> bool {
    matches!(
        e,
        Error::Decompress(DecompressError::MemoryLimitExceeded { .. })
    )
}

fn repeated_offsets(s: &Stream, data: &[u8]) -> bool {
    let first = s.dict.get(b"First").and_then(Object::as_i64).unwrap_or(0);
    let index = usize::try_from(first).ok().and_then(|n| data.get(..n));
    let mut at: Vec<&[u8]> = index
        .unwrap_or_default()
        .split(u8::is_ascii_whitespace)
        .filter(|w| !w.is_empty())
        .skip(1)
        .step_by(2)
        .collect();
    let n = at.len();
    at.sort_unstable();
    at.dedup();
    at.len() < n
}

impl Load {
    fn keep(&mut self, o: &Object) -> bool {
        if self.fail.is_none() && self.guard.expired() {
            self.fail = Some(TOO_SLOW);
        }
        if self.fail.is_some() {
            return false;
        }
        let s = match o {
            Object::Stream(s) => s,
            Object::Array(a) => return a.len() <= MAX_ARRAY,
            _ => return true,
        };
        if s.dict.has_type(b"ObjStm") {
            match s.get_plain_content_with_limit(self.left.min(MAX_STREAM)) {
                Ok(data) => {
                    self.left -= data.len();
                    self.tokens += count_tokens(&data);
                    if self.tokens > MAX_TOKENS {
                        self.fail = Some(TOO_LARGE);
                        return false;
                    }
                    return !repeated_offsets(s, &data);
                }
                Err(e) if over_limit(&e) => {
                    self.fail = Some(TOO_LARGE);
                    return false;
                }
                Err(_) => return false,
            }
        }
        !matches!(s.dict.get(b"Subtype").and_then(Object::as_name), Ok(n) if n == b"Image")
    }
}

fn filter(id: ObjectId, o: &mut Object) -> Option<(ObjectId, Object)> {
    LOAD.with(|l| {
        let mut l = l.borrow_mut();
        l.as_mut().is_none_or(|l| l.keep(o)).then(|| {
            let copy = match o {
                Object::Stream(_) => Object::Null,
                o => o.clone(),
            };
            (id, copy)
        })
    })
}

fn load(bytes: &[u8], guard: &Guard, force_reconstruct: bool) -> Result<Document, String> {
    let tokens = count_tokens(bytes);
    if tokens > MAX_TOKENS {
        return Err(TOO_LARGE.into());
    }
    LOAD.set(Some(Load {
        guard: guard.clone(),
        left: MAX_OBJECTS,
        tokens,
        fail: None,
    }));
    let doc = Document::load_mem_with_options(
        bytes,
        LoadOptions {
            filter: Some(filter),
            max_decompressed_size: Some(MAX_STREAM),
            force_reconstruct,
            ..Default::default()
        },
    );
    if let Some(f) = LOAD.take().and_then(|l| l.fail) {
        return Err(f.into());
    }
    let doc = doc.map_err(|e| {
        if over_limit(&e) {
            TOO_LARGE.to_string()
        } else {
            format!("not a readable PDF: {e}")
        }
    })?;
    if doc.is_encrypted() {
        return Err("password protected".into());
    }
    Ok(doc)
}

fn num(o: Option<&Object>) -> f32 {
    o.and_then(|o| o.as_float().ok()).unwrap_or(0.0)
}

struct Widths {
    wide: bool,
    codes: Vec<f32>,
    default: f32,
}

impl Widths {
    fn of(doc: &Document, font: &Dictionary) -> Option<Widths> {
        let resolve = |o| doc.dereference(o).ok().map(|(_, o)| o);
        match font.get(b"Subtype").and_then(Object::as_name).ok()? {
            b"Type3" => None,
            b"Type0" => {
                let encoding = font.get_deref(b"Encoding", doc).ok()?.as_name().ok()?;
                if encoding != b"Identity-H" {
                    return None;
                }
                let list = font.get_deref(b"DescendantFonts", doc).ok()?;
                let cid = resolve(list.as_array().ok()?.first()?)?.as_dict().ok()?;
                let mut w = Widths {
                    wide: true,
                    codes: Vec::new(),
                    default: cid.get_deref(b"DW", doc).map_or(1000.0, |o| num(Some(o))),
                };
                if let Ok(Object::Array(a)) = cid.get_deref(b"W", doc) {
                    w.read_ranges(a, resolve);
                }
                Some(w)
            }
            _ => {
                let list = font.get_deref(b"Widths", doc).ok()?.as_array().ok()?;
                let first = num(font.get_deref(b"FirstChar", doc).ok()).clamp(0.0, 255.0);
                let mut w = Widths {
                    wide: false,
                    codes: Vec::new(),
                    default: 500.0,
                };
                for (i, o) in list.iter().take(256).enumerate() {
                    w.set(first as usize + i, num(resolve(o)));
                }
                Some(w)
            }
        }
    }

    fn set(&mut self, code: usize, width: f32) {
        if code > 0xFFFF {
            return;
        }
        if code >= self.codes.len() {
            self.codes.resize(code + 1, self.default);
        }
        self.codes[code] = width;
    }

    fn read_ranges<'a>(
        &mut self,
        list: &'a [Object],
        resolve: impl Fn(&'a Object) -> Option<&'a Object>,
    ) {
        let mut left = MAX_WIDTHS;
        let mut i = 0;
        while i + 1 < list.len() && left > 0 {
            let first = num(resolve(&list[i])).max(0.0) as usize;
            if let Some(Object::Array(widths)) = resolve(&list[i + 1]) {
                for (k, o) in widths.iter().take(left).enumerate() {
                    self.set(first.saturating_add(k), num(resolve(o)));
                }
                left = left.saturating_sub(widths.len().max(1));
                i += 2;
            } else {
                let last = num(resolve(&list[i + 1])).min(65535.0) as usize;
                let width = num(list.get(i + 2).and_then(&resolve));
                for code in (first..=last).take(left) {
                    self.set(code, width);
                }
                left = left.saturating_sub((last + 1).saturating_sub(first).max(1));
                i += 3;
            }
        }
    }

    fn at(&self, code: usize) -> f32 {
        self.codes.get(code).copied().unwrap_or(self.default) / 1000.0
    }

    fn text(&self, b: &[u8]) -> f32 {
        if self.wide {
            let codes = b.as_chunks::<2>().0.iter();
            codes
                .map(|c| self.at(u16::from_be_bytes(*c) as usize))
                .sum()
        } else {
            b.iter().map(|&c| self.at(c as usize)).sum()
        }
    }
}

struct Font<'a> {
    enc: Encoding<'a>,
    widths: Option<Widths>,
}

struct Layout {
    out: String,
    x: f32,
    y: f32,
    lx: f32,
    ly: f32,
    scale: f32,
    size: f32,
    spacing: f32,
    end: Option<(f32, f32)>,
    last_len: usize,
    moved: bool,
}

impl Layout {
    fn break_before(&mut self, measured: bool) {
        if let Some((end_x, end_y)) = self.end {
            if (end_y - self.y).abs() > 0.5 {
                self.newline();
            } else if self.moved {
                let em = (self.size * self.scale).abs().max(1.0);
                let gap = self.x - end_x;
                if gap > 0.15 * em || gap < -em || (!measured && self.last_len > 2) {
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
    fn text(&mut self, font: &Font, b: &[u8]) {
        let start = self.out.len();
        if let Ok(s) = Document::decode_text(&font.enc, b) {
            self.out.push_str(&s);
        }
        let n = self.out[start..].chars().count();
        self.last_len += n;
        let width = match &font.widths {
            Some(w) => w.text(b),
            None => n as f32 * 0.5,
        };
        self.x += (width * self.size + n as f32 * self.spacing) * self.scale;
    }
    fn show(&mut self, font: &Font, args: &[Arg]) {
        self.break_before(font.widths.is_some());
        self.last_len = 0;
        for a in args {
            match a {
                Arg::Str(b) => self.text(font, b),
                Arg::Num(by) => {
                    if *by < -180.0 {
                        self.space();
                    }
                    self.x -= by / 1000.0 * self.size * self.scale;
                }
                Arg::Name(_) => {}
            }
        }
        self.end = Some((self.x, self.y));
    }
}

type Fonts<'a> = HashMap<*const Dictionary, Option<Font<'a>>>;

fn page_text<'a>(
    doc: &'a Document,
    page: ObjectId,
    known: &mut Fonts<'a>,
) -> Result<String, Error> {
    let fonts = doc.get_page_fonts(page)?;
    let content = doc.get_page_content_with_limit(page, MAX_PAGE)?;
    let mut l = Layout {
        out: String::new(),
        x: 0.0,
        y: 0.0,
        lx: 0.0,
        ly: 0.0,
        scale: 1.0,
        size: 10.0,
        spacing: 0.0,
        end: None,
        last_len: 0,
        moved: false,
    };
    let mut cur: Option<*const Dictionary> = None;
    each_op(&content, |op, a| {
        let n = |i: usize| match a.get(i) {
            Some(Arg::Num(n)) => *n,
            _ => 0.0,
        };
        match op {
            b"BT" => {
                (l.x, l.y, l.lx, l.ly, l.scale) = (0.0, 0.0, 0.0, 0.0, 1.0);
                l.moved = true;
            }
            b"Tf" => {
                let font = match a.first() {
                    Some(Arg::Name(name)) => fonts.get(name.as_ref()),
                    _ => None,
                };
                cur = font.map(|&f| {
                    let key: *const Dictionary = f;
                    if known.len() >= MAX_FONTS && !known.contains_key(&key) {
                        known.clear();
                    }
                    known.entry(key).or_insert_with(|| {
                        Some(Font {
                            enc: f.get_font_encoding_with_limit(doc, MAX_CMAP).ok()?,
                            widths: Widths::of(doc, f),
                        })
                    });
                    key
                });
                l.size = n(1).abs().max(1.0);
            }
            b"Tc" => l.spacing = n(0),
            b"Td" | b"TD" => {
                l.lx += n(0) * l.scale;
                l.ly += n(1) * l.scale;
                (l.x, l.y) = (l.lx, l.ly);
                l.moved = true;
            }
            b"Tm" => {
                l.scale = n(0).abs().max(n(3).abs()).max(0.01);
                (l.lx, l.ly) = (n(4), n(5));
                (l.x, l.y) = (l.lx, l.ly);
                l.moved = true;
            }
            b"T*" => l.newline(),
            b"Tj" | b"TJ" | b"'" | b"\"" => {
                let own_line = matches!(op, b"'" | b"\"");
                if own_line {
                    l.newline();
                }
                if let Some(Some(font)) = cur.and_then(|k| known.get(&k)) {
                    let skip = if own_line {
                        a.len().saturating_sub(1)
                    } else {
                        0
                    };
                    l.show(font, &a[skip..]);
                }
            }
            _ => {}
        }
        l.out.len() < MAX_TEXT
    });
    Ok(l.out)
}

pub fn pdf(bytes: Vec<u8>, guard: &Guard, out: &mut Out) -> Result<(), String> {
    let mut doc = load(&bytes, guard, false)?;
    if doc.page_iter().next().is_none() {
        doc = load(&bytes, guard, true)?;
    }
    drop(bytes);
    let mut known = Fonts::new();
    let mut fail = None;
    for page in doc.page_iter().take(MAX_PAGES) {
        if out.full() {
            break;
        }
        if guard.expired() {
            fail = Some(TOO_SLOW.to_string());
            break;
        }
        match page_text(&doc, page, &mut known) {
            Ok(t) => {
                for line in t.lines() {
                    out.push(line);
                    out.gap('\n');
                }
            }
            Err(e) if over_limit(&e) => fail = Some(TOO_LARGE.to_string()),
            Err(e) => fail = Some(format!("page not readable: {e}")),
        }
    }
    match fail {
        Some(e) if out.empty() => Err(e),
        _ => Ok(()),
    }
}
