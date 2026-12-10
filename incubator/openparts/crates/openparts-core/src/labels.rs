use crate::catalog::Article;
use crate::code128::{self, Code};
use crate::{Error, Result};
use qrcode::{Color, EcLevel, QrCode};

pub const QUIET: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub id: &'static str,
    pub w: f64,
    pub h: f64,
}

pub const SIZES: [Size; 3] = [
    Size {
        id: "50x25",
        w: 50.0,
        h: 25.0,
    },
    Size {
        id: "62x29",
        w: 62.0,
        h: 29.0,
    },
    Size {
        id: "100x50",
        w: 100.0,
        h: 50.0,
    },
];

pub fn size(id: &str) -> Result<Size> {
    SIZES
        .iter()
        .copied()
        .find(|s| s.id == id)
        .ok_or_else(|| Error::invalid("size", format!("unknown label size {id}")))
}

pub fn qr(content: &str) -> Result<QrCode> {
    QrCode::with_error_correction_level(content.as_bytes(), EcLevel::M)
        .map_err(|e| Error::new("qr", format!("cannot encode {content} as QR code: {e}")))
}

pub fn payload(a: &Article) -> String {
    a.number.clone()
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if c.is_control() => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

fn modules_path(code: &QrCode) -> String {
    let w = code.width();
    let colors = code.to_colors();
    let mut d = String::new();
    for y in 0..w {
        let mut x = 0;
        while x < w {
            if colors[y * w + x] == Color::Dark {
                let start = x;
                while x < w && colors[y * w + x] == Color::Dark {
                    x += 1;
                }
                d += &format!(
                    "M{} {}h{}v1h-{}z",
                    start + QUIET,
                    y + QUIET,
                    x - start,
                    x - start
                );
            } else {
                x += 1;
            }
        }
    }
    d
}

fn wrap(s: &str, max: usize, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let cand = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if cand.chars().count() <= max {
            cur = cand;
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        cur = word.to_string();
        while cur.chars().count() > max {
            let head: String = cur.chars().take(max).collect();
            out.push(head);
            cur = cur.chars().skip(max).collect();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    if out.len() > lines {
        out.truncate(lines);
        let last = out.last_mut().expect("non-empty");
        let mut t: String = last.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        *last = t;
    }
    out
}

pub fn bars_height(s: Size) -> f64 {
    s.h * 0.26
}

pub fn module_mm(s: Size, code: &Code) -> f64 {
    let pad = (s.h * 0.06).max(1.0);
    (s.w - 2.0 * pad) / (code.modules.len() + 2 * code128::QUIET) as f64
}

fn bars_path(code: &Code) -> String {
    let mut d = String::new();
    let m = &code.modules;
    let mut x = 0;
    while x < m.len() {
        if m[x] {
            let start = x;
            while x < m.len() && m[x] {
                x += 1;
            }
            d += &format!("M{} 0h{}v1h-{}z", start, x - start, x - start);
        } else {
            x += 1;
        }
    }
    d
}

pub fn svg(a: &Article, s: Size, bars: Option<&Code>) -> Result<String> {
    let code = qr(&payload(a))?;
    let n = code.width() + 2 * QUIET;
    let pad = (s.h * 0.06).max(1.0);
    let (hh, bars_svg) = match bars {
        Some(b) => {
            let bh = bars_height(s);
            let m = module_mm(s, b);
            let x0 = pad + code128::QUIET as f64 * m;
            let y0 = s.h - pad - bh;
            (
                s.h - bh - pad * 0.5,
                format!(
                    r##"<g transform="translate({x0:.3} {y0:.3}) scale({m:.5} {bh:.3})"><path fill="#000" d="{}"/></g>"##,
                    bars_path(b)
                ),
            )
        }
        None => (s.h, String::new()),
    };
    let side = hh - 2.0 * pad;
    let scale = side / n as f64;
    let tx = pad + side + pad * 0.6;
    let tw = s.w - tx - pad;
    let big = hh * 0.17;
    let mid = hh * 0.115;
    let small = hh * 0.095;
    let chars = |fs: f64| ((tw / (fs * 0.56)).floor() as usize).max(4);
    let mut text = String::new();
    let mut y = pad + big * 0.95;
    for line in wrap(&a.number, chars(big), 1) {
        text += &format!(
            r#"<text x="{tx:.2}" y="{y:.2}" font-size="{big:.2}" font-weight="700">{}</text>"#,
            esc(&line)
        );
        y += big * 1.15;
    }
    for line in wrap(&a.name, chars(mid), if hh >= 40.0 { 3 } else { 2 }) {
        text += &format!(
            r#"<text x="{tx:.2}" y="{y:.2}" font-size="{mid:.2}">{}</text>"#,
            esc(&line)
        );
        y += mid * 1.2;
    }
    let place = [a.location.clone().unwrap_or_default(), a.bin.clone()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
    if !place.is_empty() {
        let py = hh - pad;
        for line in wrap(&place, chars(small), 1) {
            text += &format!(
                r#"<text x="{tx:.2}" y="{py:.2}" font-size="{small:.2}">{}</text>"#,
                esc(&line)
            );
        }
    }
    Ok(format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}" role="img" aria-label="{label}">"##,
            r##"<rect width="{w}" height="{h}" fill="#fff"/>"##,
            r##"<g transform="translate({pad:.3} {pad:.3}) scale({scale:.5})"><path fill="#000" shape-rendering="crispEdges" d="{d}"/></g>{bars}"##,
            r##"<g font-family="DejaVu Sans, Arial, Helvetica, sans-serif" fill="#000">{text}</g></svg>"##
        ),
        w = s.w,
        h = s.h,
        label = esc(&format!("{} {}", a.number, a.name)),
        pad = pad,
        scale = scale,
        d = modules_path(&code),
        bars = bars_svg,
        text = text
    ))
}

pub fn qr_pixels(content: &str, module_px: usize) -> Result<(usize, Vec<u8>)> {
    let code = qr(content)?;
    let w = code.width();
    let colors = code.to_colors();
    let px = module_px.clamp(1, 64);
    let side = (w + 2 * QUIET) * px;
    let mut buf = vec![255u8; side * side];
    for y in 0..w {
        for x in 0..w {
            if colors[y * w + x] == Color::Dark {
                for dy in 0..px {
                    let row = ((y + QUIET) * px + dy) * side;
                    let start = row + (x + QUIET) * px;
                    buf[start..start + px].fill(0);
                }
            }
        }
    }
    Ok((side, buf))
}

pub fn png(content: &str, module_px: usize) -> Result<Vec<u8>> {
    let (side, buf) = qr_pixels(content, module_px)?;
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, side as u32, side as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_pixel_dims(Some(png::PixelDimensions {
            xppu: 11811,
            yppu: 11811,
            unit: png::Unit::Meter,
        }));
        let mut w = enc
            .write_header()
            .map_err(|e| Error::new("png", e.to_string()))?;
        w.write_image_data(&buf)
            .map_err(|e| Error::new("png", e.to_string()))?;
    }
    Ok(out)
}

pub fn code128_png(code: &Code, module_px: usize) -> Result<Vec<u8>> {
    let px = module_px.clamp(1, 64);
    let (w, h, buf) = code128::pixels(code, px, 40 * px);
    gray_png(w, h, &buf)
}

pub fn ean_png(e: &crate::ean::Ean, module_px: usize) -> Result<Vec<u8>> {
    let px = module_px.clamp(1, 64);
    let (w, h, buf) = crate::ean::pixels(e, px, 60 * px);
    gray_png(w, h, &buf)
}

pub fn gray_png(w: usize, h: usize, buf: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_pixel_dims(Some(png::PixelDimensions {
            xppu: 11811,
            yppu: 11811,
            unit: png::Unit::Meter,
        }));
        let mut wr = enc
            .write_header()
            .map_err(|e| Error::new("png", e.to_string()))?;
        wr.write_image_data(buf)
            .map_err(|e| Error::new("png", e.to_string()))?;
    }
    Ok(out)
}

pub fn file_stem(a: &Article) -> String {
    let s: String = a
        .number
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("label-{}", s.trim_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn wraps_and_truncates() {
        assert_eq!(
            wrap("Hex bolt M8 x 40 zinc plated", 12, 2),
            vec!["Hex bolt M8", "x 40 zinc…"]
        );
        assert_eq!(
            wrap("ABCDEFGHIJKLMNOP", 6, 3),
            vec!["ABCDEF", "GHIJKL", "MNOP"]
        );
        assert_eq!(wrap("", 6, 3), Vec::<String>::new());
    }
}
