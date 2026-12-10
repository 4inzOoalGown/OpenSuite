use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str, TextStr};

pub const MM: f32 = 72.0 / 25.4;
const SPECIAL: &[(char, u8)] = &[
    ('€', 0x80),
    ('‚', 0x82),
    ('ƒ', 0x83),
    ('„', 0x84),
    ('…', 0x85),
    ('†', 0x86),
    ('‡', 0x87),
    ('ˆ', 0x88),
    ('‰', 0x89),
    ('Š', 0x8a),
    ('‹', 0x8b),
    ('Œ', 0x8c),
    ('Ž', 0x8e),
    ('‘', 0x91),
    ('’', 0x92),
    ('“', 0x93),
    ('”', 0x94),
    ('•', 0x95),
    ('–', 0x96),
    ('—', 0x97),
    ('˜', 0x98),
    ('™', 0x99),
    ('š', 0x9a),
    ('›', 0x9b),
    ('œ', 0x9c),
    ('ž', 0x9e),
    ('Ÿ', 0x9f),
];

pub fn winansi(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c as u32 {
            0x20..=0x7e | 0xa0..=0xff => c as u8,
            _ => SPECIAL
                .iter()
                .find(|(x, _)| *x == c)
                .map_or(b'?', |(_, b)| *b),
        })
        .collect()
}

pub fn winansi_decode(b: &[u8]) -> String {
    b.iter()
        .map(|&x| match x {
            0x80..=0x9f => SPECIAL
                .iter()
                .find(|(_, b)| *b == x)
                .map_or('?', |(c, _)| *c),
            _ => x as char,
        })
        .collect()
}

const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn base(c: char) -> char {
    match c {
        'ä' | 'à' | 'á' | 'â' => 'a',
        'Ä' | 'À' | 'Á' | 'Â' => 'A',
        'ö' | 'ó' | 'ò' | 'ô' => 'o',
        'Ö' | 'Ó' | 'Ò' | 'Ô' => 'O',
        'ü' | 'ú' | 'ù' | 'û' => 'u',
        'Ü' | 'Ú' | 'Ù' | 'Û' => 'U',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' => 'E',
        'ç' => 'c',
        'ï' | 'î' | 'í' | 'ì' => 'i',
        _ => c,
    }
}

fn char_width(c: char) -> f32 {
    let c = base(c);
    let w = match c {
        ' '..='~' => HELV[c as usize - 32],
        '’' | '‘' => 222,
        '…' => 1000,
        '·' | '\u{a0}' => 278,
        '°' => 400,
        'ß' => 611,
        _ => 556,
    };
    f32::from(w) / 1000.0
}

pub fn text_width(s: &str, size: f32, bold: bool) -> f32 {
    let w: f32 = s.chars().map(char_width).sum();
    w * size * if bold { 1.06 } else { 1.0 }
}

pub fn fit(s: &str, width: f32, size: f32, bold: bool) -> String {
    if text_width(s, size, bold) <= width {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        let next = format!("{out}{c}…");
        if text_width(&next, size, bold) > width {
            break;
        }
        out.push(c);
    }
    format!("{}…", out.trim_end())
}

pub struct Page {
    pub w: f32,
    pub h: f32,
    pub content: Content,
}

impl Page {
    pub fn new(w: f32, h: f32) -> Page {
        Page {
            w,
            h,
            content: Content::new(),
        }
    }
    pub fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, s: &str) {
        self.content.set_fill_rgb(0.0, 0.0, 0.0);
        self.content.begin_text();
        self.content
            .set_font(Name(if bold { b"F2" } else { b"F1" }), size);
        self.content.next_line(x, y);
        self.content.show(Str(&winansi(s)));
        self.content.end_text();
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, gray: f32) {
        self.content.set_fill_rgb(gray, gray, gray);
        self.content.rect(x, y, w, h);
        self.content.fill_nonzero();
    }
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, gray: f32, width: f32) {
        self.content.set_stroke_rgb(gray, gray, gray);
        self.content.set_line_width(width);
        self.content.move_to(x1, y1);
        self.content.line_to(x2, y2);
        self.content.stroke();
    }
}

pub fn finish(pages: Vec<Page>, title: &str, lang: &str) -> Vec<u8> {
    let n = pages.len();
    let mut pdf = Pdf::new();
    let mut next = 1;
    let mut alloc = || {
        next += 1;
        Ref::new(next - 1)
    };
    let catalog = alloc();
    let tree = alloc();
    let f1 = alloc();
    let f2 = alloc();
    let info = alloc();
    let ids: Vec<(Ref, Ref)> = (0..n).map(|_| (alloc(), alloc())).collect();
    pdf.catalog(catalog)
        .pages(tree)
        .lang(TextStr(if lang == "de" { "de-CH" } else { "en-GB" }));
    pdf.pages(tree)
        .kids(ids.iter().map(|i| i.0))
        .count(n as i32);
    pdf.type1_font(f1)
        .base_font(Name(b"Helvetica"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.type1_font(f2)
        .base_font(Name(b"Helvetica-Bold"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    {
        let mut di = pdf.document_info(info);
        di.title(TextStr(title));
        di.creator(TextStr("OpenParts"));
        di.producer(TextStr(concat!("OpenParts ", env!("CARGO_PKG_VERSION"))));
        di.finish();
    }
    for (p, (page_id, content_id)) in pages.into_iter().zip(ids) {
        pdf.stream(content_id, &p.content.finish());
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, p.w, p.h))
            .parent(tree)
            .contents(content_id);
        page.resources()
            .fonts()
            .pair(Name(b"F1"), f1)
            .pair(Name(b"F2"), f2);
        page.finish();
    }
    pdf.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winansi_round_trip_and_widths() {
        let s = "Zähler 1’234.50 € – Öl";
        assert_eq!(winansi_decode(&winansi(s)), s);
        assert!(text_width("WWW", 10.0, false) > text_width("iii", 10.0, false));
        assert_eq!(
            fit("abcdefghijklmnop", 30.0, 10.0, false).chars().last(),
            Some('…')
        );
    }
}
