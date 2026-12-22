use flate2::{write::ZlibEncoder, Compression};
use std::fmt::Write as _;
use std::io::Write as _;

pub const MM: f64 = 72.0 / 25.4;
pub const A4: (f64, f64) = (210.0 * MM, 297.0 * MM);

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

pub fn winansi(c: char) -> Option<u8> {
    match c as u32 {
        0x20..=0x7e | 0xa0..=0xff => Some(c as u32 as u8),
        _ => SPECIAL.iter().find(|(x, _)| *x == c).map(|(_, b)| *b),
    }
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
        'À'..='Å' => 'A',
        'à'..='å' => 'a',
        'È'..='Ë' => 'E',
        'è'..='ë' => 'e',
        'Ì'..='Ï' => 'I',
        'ì'..='ï' => 'i',
        'Ò'..='Ö' | 'Ø' => 'O',
        'ò'..='ö' | 'ø' => 'o',
        'Ù'..='Ü' => 'U',
        'ù'..='ü' => 'u',
        'Ç' => 'C',
        'ç' => 'c',
        'Ñ' => 'N',
        'ñ' => 'n',
        _ => c,
    }
}

fn char_width(c: char) -> f64 {
    let c = base(c);
    let w = match c {
        ' '..='~' => HELV[c as usize - 32],
        '’' | '‘' => 222,
        '…' | '—' | 'Æ' | 'Œ' | '™' | '‰' => 1000,
        '·' | '\u{a0}' => 278,
        _ => 611,
    };
    f64::from(w) / 1000.0
}

pub fn text_width(s: &str, size: f64, bold: bool) -> f64 {
    s.chars().map(char_width).sum::<f64>() * size * if bold { 1.1 } else { 1.0 }
}

pub fn fit(s: &str, width: f64, size: f64, bold: bool) -> Option<String> {
    if text_width(s, size, bold) <= width {
        return None;
    }
    let mut out = String::new();
    let mut w = text_width("…", size, bold);
    for c in s.chars() {
        w += text_width(c.encode_utf8(&mut [0; 4]), size, bold);
        if w > width {
            break;
        }
        out.push(c);
    }
    Some(format!("{}…", out.trim_end()))
}

fn wrap(s: &str, width: f64, size: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut w = 0.0;
    let mut space = None;
    for c in s.chars() {
        let cw = char_width(c) * size;
        if w + cw > width && !line.is_empty() {
            let rest = match space {
                Some(i) => line.split_off(i),
                None => String::new(),
            };
            lines.push(std::mem::take(&mut line).trim_end().to_string());
            line = rest.trim_start().to_string();
            w = text_width(&line, size, false);
            space = None;
        }
        line.push(c);
        w += cw;
        if c == ' ' || c == '-' || c == '/' {
            space = Some(line.len());
        }
    }
    lines.push(line.trim_end().to_string());
    lines
}

pub fn number(v: f64, digits: usize, lang: &str) -> String {
    let s = format!("{:.digits$}", v.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::new();
    if v < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push('-');
    }
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(if lang == "de" { '’' } else { ',' });
        }
        out.push(c);
    }
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

fn f(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

#[derive(Default)]
pub struct Page {
    body: String,
    pub replaced: usize,
}

impl Page {
    pub fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, s: &str) {
        let font = if bold { "F2" } else { "F1" };
        let _ = write!(
            self.body,
            "BT /{font} {} Tf {} {} Td (",
            f(size),
            f(x),
            f(y)
        );
        for c in s.chars() {
            let b = winansi(c).unwrap_or_else(|| {
                self.replaced += 1;
                b'?'
            });
            match b {
                b'(' | b')' | b'\\' => {
                    self.body.push('\\');
                    self.body.push(b as char);
                }
                0x20..=0x7e => self.body.push(b as char),
                _ => {
                    let _ = write!(self.body, "\\{b:03o}");
                }
            }
        }
        self.body.push_str(") Tj ET\n");
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, grey: f64) {
        let _ = writeln!(
            self.body,
            "{} G 0.4 w {} {} m {} {} l S",
            f(grey),
            f(x1),
            f(y1),
            f(x2),
            f(y2)
        );
    }

    pub fn frame(&mut self, x: f64, y: f64, w: f64, h: f64, grey: f64) {
        let _ = writeln!(
            self.body,
            "{} G 0.3 w {} {} {} {} re S",
            f(grey),
            f(x),
            f(y),
            f(w),
            f(h)
        );
    }

    pub fn modules(&mut self, x: f64, y: f64, size: f64, cells: &str) {
        let s = format!("{size:.5}");
        let _ = writeln!(self.body, "q {s} 0 0 {s} {} {} cm\n{cells}f\nQ", f(x), f(y));
    }
}

fn utf16(s: &str) -> String {
    let mut out = String::from("<FEFF");
    for u in s.encode_utf16() {
        let _ = write!(out, "{u:04X}");
    }
    out.push('>');
    out
}

pub fn write(pages: &[Page], size: (f64, f64), title: &str, lang: &str) -> Vec<u8> {
    let first = 6;
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", first + 2 * i))
        .collect();
    let font = |b: &str| {
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{b} /Encoding /WinAnsiEncoding >>")
            .into_bytes()
    };
    let mut objs: Vec<Vec<u8>> = vec![
        format!(
            "<< /Type /Catalog /Pages 2 0 R /Lang ({}) >>",
            if lang == "de" { "de-CH" } else { "en-GB" }
        )
        .into_bytes(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        )
        .into_bytes(),
        font("Helvetica"),
        font("Helvetica-Bold"),
        format!(
            "<< /Title {} /Creator (OpenCable) /Producer (OpenCable {}) >>",
            utf16(title),
            env!("CARGO_PKG_VERSION")
        )
        .into_bytes(),
    ];
    for (i, p) in pages.iter().enumerate() {
        objs.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
                f(size.0),
                f(size.1),
                first + 2 * i + 1
            )
            .into_bytes(),
        );
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        let packed = z
            .write_all(p.body.as_bytes())
            .and_then(|()| z.finish())
            .ok();
        let (data, filter) = match &packed {
            Some(d) => (d.as_slice(), " /Filter /FlateDecode"),
            None => (p.body.as_bytes(), ""),
        };
        let mut s = format!("<< /Length {}{filter} >>\nstream\n", data.len()).into_bytes();
        s.extend_from_slice(data);
        s.extend_from_slice(b"\nendstream");
        objs.push(s);
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut xref = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for (i, o) in objs.iter().enumerate() {
        let _ = writeln!(xref, "{:010} 00000 n ", out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let at = out.len();
    out.extend_from_slice(xref.as_bytes());
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{at}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

const LEFT: f64 = 34.0;
const WIDTH: f64 = 527.0;
const TOP: f64 = 800.0;
const BOTTOM: f64 = 45.0;
const SIZE: f64 = 8.0;
const LEAD: f64 = 10.0;

pub type Column = (String, f64, bool);

pub struct Report {
    pages: Vec<Page>,
    y: f64,
    title: String,
    lang: String,
}

impl Report {
    pub fn new(title: &str, lang: &str) -> Report {
        let mut r = Report {
            pages: vec![Page::default()],
            y: TOP,
            title: title.into(),
            lang: lang.into(),
        };
        for l in wrap(title, WIDTH / 1.1, 14.0) {
            let y = r.y;
            r.page().text(LEFT, y, 14.0, true, &l);
            r.y -= 18.0;
        }
        r
    }

    fn page(&mut self) -> &mut Page {
        if self.pages.is_empty() {
            self.pages.push(Page::default());
        }
        let i = self.pages.len() - 1;
        &mut self.pages[i]
    }

    fn need(&mut self, h: f64) -> bool {
        if self.y - h >= BOTTOM {
            return false;
        }
        self.pages.push(Page::default());
        self.y = TOP;
        true
    }

    pub fn text(&mut self, s: &str) {
        for l in wrap(s, WIDTH, SIZE + 1.0) {
            self.need(12.0);
            let y = self.y;
            self.page().text(LEFT, y, SIZE + 1.0, false, &l);
            self.y -= 12.0;
        }
    }

    pub fn heading(&mut self, s: &str) {
        self.need(60.0);
        self.y -= 10.0;
        for l in wrap(s, WIDTH / 1.1, 10.5) {
            let y = self.y;
            self.page().text(LEFT, y, 10.5, true, &l);
            self.y -= 14.0;
        }
    }

    fn row(&mut self, cols: &[Column], cells: &[Vec<String>], bold: bool) {
        let n = cells.iter().map(Vec::len).max().unwrap_or(1);
        for i in 0..n {
            let mut x = LEFT;
            let y = self.y;
            for ((_, w, right), lines) in cols.iter().zip(cells) {
                if let Some(l) = lines.get(i) {
                    let dx = if *right {
                        w - 4.0 - text_width(l, SIZE, bold)
                    } else {
                        0.0
                    };
                    self.page().text(x + dx, y, SIZE, bold, l);
                }
                x += w;
            }
            self.y -= LEAD;
        }
        let y = self.y + LEAD - 3.0;
        let end = LEFT + cols.iter().map(|c| c.1).sum::<f64>();
        self.page()
            .line(LEFT, y, end, y, if bold { 0.3 } else { 0.85 });
        self.y -= 2.0;
    }

    pub fn table(&mut self, cols: &[Column], rows: impl Iterator<Item = Vec<String>>) {
        let cell = |s: &str, w: f64, k: f64| wrap(s, w / k - 4.0, SIZE);
        let head: Vec<Vec<String>> = cols.iter().map(|c| cell(&c.0, c.1, 1.1)).collect();
        let height =
            |r: &[Vec<String>]| r.iter().map(Vec::len).max().unwrap_or(1) as f64 * LEAD + 2.0;
        self.need(height(&head) + 24.0);
        self.row(cols, &head, true);
        for r in rows {
            let r: Vec<Vec<String>> = cols
                .iter()
                .zip(&r)
                .map(|(c, s)| cell(s, c.1, 1.0))
                .collect();
            if self.need(height(&r)) {
                self.row(cols, &head, true);
            }
            self.row(cols, &r, false);
        }
        self.y -= 4.0;
    }

    pub fn finish(mut self) -> (Vec<u8>, usize) {
        let n = self.pages.len();
        for (i, p) in self.pages.iter_mut().enumerate() {
            let s = format!("{} / {n}", i + 1);
            p.text(
                LEFT + WIDTH - text_width(&s, SIZE, false),
                28.0,
                SIZE,
                false,
                &s,
            );
        }
        let replaced = self.pages.iter().map(|p| p.replaced).sum();
        (write(&self.pages, A4, &self.title, &self.lang), replaced)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_wrapping() {
        assert_eq!(number(1234567.5, 2, "de"), "1’234’567.50");
        assert_eq!(number(-999.0, 0, "en"), "-999");
        assert_eq!(number(-0.001, 2, "en"), "0.00");
        let long = "=HV01-VERY-LONG-TAG/WITH PARTS AND WORDS";
        let lines = wrap(long, 60.0, 8.0);
        assert!(lines.len() > 2, "{lines:?}");
        assert!(lines.iter().all(|l| text_width(l, 8.0, false) <= 60.0));
        assert_eq!(
            lines.concat().replace(' ', ""),
            long.replace(' ', ""),
            "nothing is cut"
        );
        assert_eq!(wrap("", 60.0, 8.0), vec![""]);
        assert_eq!(fit("short", 100.0, 8.0, false), None);
        assert!(fit("abcdefghijklmnop", 30.0, 10.0, false)
            .unwrap()
            .ends_with('…'));
    }
}
