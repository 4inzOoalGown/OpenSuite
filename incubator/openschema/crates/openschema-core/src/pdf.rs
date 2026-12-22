use crate::geom::{rotate, PAGE_H, PAGE_W};
use crate::render::{Align, Item, Layer};
use crate::text::{cp1252, text_width, EM_PER_CAP};
use std::fmt::Write as _;

const MM: f64 = 72.0 / 25.4;

fn f(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s.into()
    }
}

pub fn pdf_string(s: &str) -> String {
    let mut out = String::from("(");
    for c in s.chars() {
        let b = cp1252(c).unwrap_or(b'?');
        match b {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(b as char);
            }
            0x20..=0x7e => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{:03o}", b);
            }
        }
    }
    out.push(')');
    out
}

fn arc_path(c: &mut String, cx: f64, cy: f64, r: f64, a0: f64, a1: f64, start: bool) {
    let (mut t0, t1) = (a0.to_radians(), a1.to_radians());
    let segs = ((t1 - t0).abs() / std::f64::consts::FRAC_PI_2)
        .ceil()
        .max(1.0) as usize;
    let step = (t1 - t0) / segs as f64;
    if start {
        let _ = writeln!(c, "{} {} m", f(cx + r * t0.cos()), f(cy + r * t0.sin()));
    }
    for _ in 0..segs {
        let t = t0 + step;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        let (x0, y0) = (t0.cos(), t0.sin());
        let (x3, y3) = (t.cos(), t.sin());
        let _ = writeln!(
            c,
            "{} {} {} {} {} {} c",
            f(cx + r * (x0 - k * y0)),
            f(cy + r * (y0 + k * x0)),
            f(cx + r * (x3 + k * y3)),
            f(cy + r * (y3 - k * x3)),
            f(cx + r * x3),
            f(cy + r * y3)
        );
        t0 = t;
    }
}

fn grey(l: Layer) -> &'static str {
    match l {
        Layer::Frame | Layer::Title => "0.35 0.35 0.35",
        Layer::Xref => "0.05 0.35 0.1",
        Layer::Cables => "0.45 0.1 0.45",
        Layer::Wires => "0.05 0.15 0.45",
        Layer::MarkAdded => "0.05 0.5 0.15",
        Layer::MarkRemoved => "0.8 0.1 0.1",
        Layer::MarkChanged => "0.8 0.4 0",
        _ => "0 0 0",
    }
}

pub fn content(items: &[Item]) -> String {
    let mut c = String::with_capacity(items.len() * 40);
    let _ = writeln!(
        c,
        "q\n{} 0 0 {} 0 {} cm\n1 J 1 j",
        f(MM),
        f(-MM),
        f(PAGE_H * MM)
    );
    let mut width = -1.0;
    let mut colour = "";
    let mut set = |c: &mut String, l: Layer, w: f64| {
        let g = grey(l);
        if g != colour {
            let _ = writeln!(c, "{g} RG {g} rg");
            colour = g;
        }
        if (w - width).abs() > 1e-9 {
            let _ = writeln!(c, "{} w", f(w));
            width = w;
        }
    };
    for it in items {
        match it {
            Item::Line {
                x1,
                y1,
                x2,
                y2,
                layer,
                w,
            } => {
                set(&mut c, *layer, *w);
                let _ = writeln!(c, "{} {} m {} {} l S", f(*x1), f(*y1), f(*x2), f(*y2));
            }
            Item::Circle {
                cx,
                cy,
                r,
                layer,
                fill,
            } => {
                set(&mut c, *layer, 0.25);
                arc_path(&mut c, *cx, *cy, *r, 0.0, 360.0, true);
                c.push_str(if *fill { "h f\n" } else { "h S\n" });
            }
            Item::Arc {
                cx,
                cy,
                r,
                a0,
                a1,
                layer,
            } => {
                set(&mut c, *layer, 0.25);
                arc_path(&mut c, *cx, *cy, *r, *a0, *a1, true);
                c.push_str("S\n");
            }
            Item::Text {
                x,
                y,
                h,
                s,
                al,
                layer,
                rot,
            } => {
                set(&mut c, *layer, 0.25);
                let size = h * EM_PER_CAP;
                let dx = match al {
                    Align::L => 0.0,
                    Align::C => -text_width(s, *h) / 2.0,
                    Align::R => -text_width(s, *h),
                };
                let (ux, uy) = rotate(1.0, 0.0, *rot);
                let (vx, vy) = rotate(0.0, -1.0, *rot);
                let _ = writeln!(
                    c,
                    "BT /F1 {} Tf {} {} {} {} {} {} Tm {} Tj ET",
                    f(size),
                    f(ux),
                    f(uy),
                    f(vx),
                    f(vy),
                    f(x + dx * ux),
                    f(y + dx * uy),
                    pdf_string(s)
                );
            }
        }
    }
    c.push_str("Q\n");
    c
}

pub fn write(pages: &[Vec<Item>], title: &str) -> Vec<u8> {
    let mut objs: Vec<Vec<u8>> = vec![];
    let n = pages.len();
    let first_page = 5;
    let kids: Vec<String> = (0..n)
        .map(|i| format!("{} 0 R", first_page + 2 * i))
        .collect();
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), n).into_bytes());
    objs.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    objs.push(
        format!(
            "<< /Title {} /Producer (OpenSchema {}) /Creator (OpenSchema) >>",
            pdf_string(title),
            env!("CARGO_PKG_VERSION")
        )
        .into_bytes(),
    );
    for (i, items) in pages.iter().enumerate() {
        let body = content(items);
        objs.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                f(PAGE_W * MM),
                f(PAGE_H * MM),
                first_page + 2 * i + 1
            )
            .into_bytes(),
        );
        let mut s = format!("<< /Length {} >>\nstream\n", body.len()).into_bytes();
        s.extend_from_slice(body.as_bytes());
        s.extend_from_slice(b"\nendstream");
        objs.push(s);
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for o in &offsets {
        let _ = writeln!(x, "{:010} 00000 n ", o);
    }
    let _ = write!(
        x,
        "trailer\n<< /Size {} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{}\n%%EOF\n",
        objs.len() + 1,
        xref
    );
    out.extend_from_slice(x.as_bytes());
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inspected {
    pub objects: usize,
    pub pages: usize,
    pub texts: Vec<String>,
    pub lines: usize,
}

fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if from >= h.len() {
        return None;
    }
    h[from..]
        .windows(n.len())
        .position(|w| w == n)
        .map(|p| p + from)
}

fn rfind(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).rposition(|w| w == n)
}

fn decode(raw: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < raw.len() {
        let b = raw[i];
        if b == b'\\' && i + 1 < raw.len() {
            let n = raw[i + 1];
            if n.is_ascii_digit() {
                let end = (i + 4).min(raw.len());
                let v =
                    u8::from_str_radix(std::str::from_utf8(&raw[i + 1..end]).unwrap_or("077"), 8)
                        .unwrap_or(b'?');
                out.push(from_1252(v));
                i = end;
                continue;
            }
            out.push(n as char);
            i += 2;
            continue;
        }
        out.push(from_1252(b));
        i += 1;
    }
    out
}

fn from_1252(b: u8) -> char {
    match b {
        0x80 => '€',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        _ => b as char,
    }
}

pub fn inspect(b: &[u8]) -> Result<Inspected, String> {
    if !b.starts_with(b"%PDF-1.") {
        return Err("missing %PDF header".into());
    }
    let sx = rfind(b, b"startxref").ok_or("no startxref")?;
    let tail = std::str::from_utf8(&b[sx + 9..]).map_err(|_| "bad trailer")?;
    let xref: usize = tail
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or("bad startxref")?;
    if !b[xref..].starts_with(b"xref") {
        return Err("startxref does not point to xref".into());
    }
    let table = std::str::from_utf8(&b[xref..]).map_err(|_| "bad xref")?;
    let mut lines = table.lines();
    lines.next();
    let head: Vec<usize> = lines
        .next()
        .ok_or("no xref header")?
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    let count = *head.get(1).ok_or("bad xref header")?;
    let mut objects = 0;
    for (i, l) in lines.take(count).enumerate() {
        let parts: Vec<&str> = l.split_whitespace().collect();
        if parts.len() != 3 {
            return Err(format!("bad xref line {i}"));
        }
        if parts[2] == "n" {
            let off: usize = parts[0].parse().map_err(|_| "bad offset")?;
            let want = format!("{i} 0 obj");
            if !b[off..].starts_with(want.as_bytes()) {
                return Err(format!("object {i} not at offset {off}"));
            }
            objects += 1;
        }
    }
    let mut pages = 0;
    let mut pos = 0;
    while let Some(p) = find(b, b"/Type /Page", pos) {
        if b.get(p + 11) != Some(&b's') {
            pages += 1;
        }
        pos = p + 11;
    }
    let mut texts = vec![];
    let mut nlines = 0;
    let mut pos = 0;
    while let Some(s) = find(b, b"stream\n", pos) {
        let e = find(b, b"\nendstream", s).ok_or("unterminated stream")?;
        let body = &b[s + 7..e];
        nlines += body.windows(4).filter(|w| w == b" l S").count();
        let mut q = 0;
        while let Some(o) = find(body, b"Tm (", q) {
            let start = o + 4;
            let mut i = start;
            while i < body.len() && !(body[i] == b')' && body[i - 1] != b'\\') {
                i += 1;
            }
            texts.push(decode(&body[start..i]));
            q = i;
        }
        pos = e + 10;
    }
    Ok(Inspected {
        objects,
        pages,
        texts,
        lines: nlines,
    })
}
