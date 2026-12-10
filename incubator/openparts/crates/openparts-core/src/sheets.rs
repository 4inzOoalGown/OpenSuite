use crate::catalog::{get_article, text, Article};
use crate::{code128, ean, fmt_money, labels, pdf, Error, Result};
use qrcode::Color;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value;

pub const A4: (f64, f64) = (210.0, 297.0);
pub const FIELDS: [&str; 8] = [
    "number",
    "name",
    "location",
    "category",
    "manufacturer",
    "gtin",
    "supplier_number",
    "price",
];
pub const CODES: [&str; 4] = ["qr", "code128", "ean", "none"];
pub const DPIS: [i64; 3] = [203, 300, 600];
pub const MAX_LABELS: usize = 2000;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub code: String,
    pub fields: Vec<String>,
    pub sheet: String,
    pub cols: i64,
    pub rows: i64,
    pub margin_top: f64,
    pub margin_left: f64,
    pub gap_x: f64,
    pub gap_y: f64,
    pub dpi: i64,
}

impl Template {
    pub fn page(&self) -> (f64, f64) {
        if self.sheet == "a4" {
            A4
        } else {
            (self.width, self.height)
        }
    }
    pub fn per_page(&self) -> usize {
        if self.sheet == "a4" {
            (self.cols * self.rows) as usize
        } else {
            1
        }
    }
    pub fn dot(&self) -> f64 {
        25.4 / self.dpi as f64
    }
}

const SELECT: &str = "SELECT id, name, width, height, code, fields, sheet, cols, rows, margin_top, margin_left, gap_x, gap_y, dpi FROM label_templates";

fn row(r: &Row) -> rusqlite::Result<Template> {
    let fields: String = r.get(5)?;
    Ok(Template {
        id: r.get(0)?,
        name: r.get(1)?,
        width: r.get(2)?,
        height: r.get(3)?,
        code: r.get(4)?,
        fields: fields
            .split(',')
            .filter(|f| !f.is_empty())
            .map(str::to_string)
            .collect(),
        sheet: r.get(6)?,
        cols: r.get(7)?,
        rows: r.get(8)?,
        margin_top: r.get(9)?,
        margin_left: r.get(10)?,
        gap_x: r.get(11)?,
        gap_y: r.get(12)?,
        dpi: r.get(13)?,
    })
}

pub fn list(c: &Connection) -> Result<Vec<Template>> {
    let mut st = c.prepare(&format!("{SELECT} ORDER BY name COLLATE NOCASE"))?;
    let rows = st.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn get(c: &Connection, id: i64) -> Result<Template> {
    c.query_row(&format!("{SELECT} WHERE id = ?1"), [id], row)
        .optional()?
        .ok_or_else(|| Error::not_found("template", id))
}

fn num(v: &Value, key: &str, default: f64, min: f64, max: f64) -> Result<f64> {
    let x = match v.get(key) {
        None | Some(Value::Null) => default,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) if s.trim().is_empty() => default,
        Some(Value::String(s)) => s.trim().replace(',', ".").parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    if !x.is_finite() || x < min || x > max {
        return Err(Error::new(
            "out_of_range",
            format!("{key} must be between {min} and {max}"),
        )
        .with("field", key)
        .with("min", min)
        .with("max", max));
    }
    Ok((x * 100.0).round() / 100.0)
}

pub fn from_json(v: &Value) -> Result<Template> {
    let name = text(v, "name", 100)?;
    if name.is_empty() {
        return Err(Error::required("name"));
    }
    let code = text(v, "code", 16)?;
    if !CODES.contains(&code.as_str()) {
        return Err(Error::invalid("code", format!("unknown code {code}")));
    }
    let sheet = text(v, "sheet", 16)?;
    if sheet != "single" && sheet != "a4" {
        return Err(Error::invalid("sheet", format!("unknown sheet {sheet}")));
    }
    let fields: Vec<String> = match v.get("fields") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str())
            .map(str::to_string)
            .collect(),
        Some(Value::String(s)) => s
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        _ => vec!["number".into(), "name".into()],
    };
    for f in &fields {
        if !FIELDS.contains(&f.as_str()) {
            return Err(Error::invalid("fields", format!("unknown field {f}")));
        }
    }
    let dpi = num(v, "dpi", 300.0, 0.0, 10000.0)? as i64;
    if !DPIS.contains(&dpi) {
        return Err(Error::invalid("dpi", "dpi must be 203, 300 or 600"));
    }
    let a4 = sheet == "a4";
    let t = Template {
        id: v.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
        name,
        width: num(v, "width", 62.0, 10.0, 200.0)?,
        height: num(v, "height", 29.0, 10.0, 200.0)?,
        code,
        fields,
        cols: if a4 {
            num(v, "cols", 1.0, 1.0, 20.0)? as i64
        } else {
            1
        },
        rows: if a4 {
            num(v, "rows", 1.0, 1.0, 40.0)? as i64
        } else {
            1
        },
        margin_top: if a4 {
            num(v, "margin_top", 0.0, 0.0, 100.0)?
        } else {
            0.0
        },
        margin_left: if a4 {
            num(v, "margin_left", 0.0, 0.0, 100.0)?
        } else {
            0.0
        },
        gap_x: if a4 {
            num(v, "gap_x", 0.0, 0.0, 50.0)?
        } else {
            0.0
        },
        gap_y: if a4 {
            num(v, "gap_y", 0.0, 0.0, 50.0)?
        } else {
            0.0
        },
        sheet,
        dpi,
    };
    if a4 {
        let need_w = t.margin_left + t.cols as f64 * t.width + (t.cols - 1) as f64 * t.gap_x;
        let need_h = t.margin_top + t.rows as f64 * t.height + (t.rows - 1) as f64 * t.gap_y;
        if need_w > A4.0 + 1e-6 || need_h > A4.1 + 1e-6 {
            return Err(Error::new(
                "template_too_big",
                format!(
                    "the labels need {need_w:.1} × {need_h:.1} mm but an A4 sheet is 210 × 297 mm"
                ),
            )
            .with("w", (need_w * 10.0).round() / 10.0)
            .with("h", (need_h * 10.0).round() / 10.0));
        }
    }
    Ok(t)
}

pub fn save(c: &Connection, v: &Value) -> Result<Template> {
    let t = from_json(v)?;
    let id = v.get("id").and_then(|x| x.as_i64());
    let other: Option<i64> = c
        .query_row(
            "SELECT id FROM label_templates WHERE name = ?1 AND id IS NOT ?2",
            params![t.name, id],
            |r| r.get(0),
        )
        .optional()?;
    if other.is_some() {
        return Err(
            Error::new("duplicate", format!("template {} already exists", t.name))
                .with("field", "name")
                .with("value", t.name.clone()),
        );
    }
    let f = t.fields.join(",");
    let id = match id {
        Some(id) => {
            if c.execute(
                "UPDATE label_templates SET name = ?1, width = ?2, height = ?3, code = ?4, fields = ?5, sheet = ?6, cols = ?7, rows = ?8,
                 margin_top = ?9, margin_left = ?10, gap_x = ?11, gap_y = ?12, dpi = ?13 WHERE id = ?14",
                params![t.name, t.width, t.height, t.code, f, t.sheet, t.cols, t.rows, t.margin_top, t.margin_left, t.gap_x, t.gap_y, t.dpi, id],
            )? == 0
            {
                return Err(Error::not_found("template", id));
            }
            id
        }
        None => {
            c.execute(
                "INSERT INTO label_templates (name, width, height, code, fields, sheet, cols, rows, margin_top, margin_left, gap_x, gap_y, dpi)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![t.name, t.width, t.height, t.code, f, t.sheet, t.cols, t.rows, t.margin_top, t.margin_left, t.gap_x, t.gap_y, t.dpi],
            )?;
            c.last_insert_rowid()
        }
    };
    get(c, id)
}

pub fn delete(c: &Connection, id: i64) -> Result<()> {
    if c.execute("DELETE FROM label_templates WHERE id = ?1", [id])? == 0 {
        return Err(Error::not_found("template", id));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    Text {
        x: f64,
        y: f64,
        size: f64,
        bold: bool,
        s: String,
        anchor: u8,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Bars {
    pub kind: String,
    pub text: String,
    pub modules: usize,
    pub module_mm: f64,
    pub dots: i64,
    pub min_mm: f64,
    pub narrow: bool,
    pub check: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    pub number: String,
    pub code: String,
    pub message: String,
    pub params: serde_json::Map<String, Value>,
}

pub struct Drawn {
    pub prims: Vec<Prim>,
    pub bars: Option<Bars>,
    pub qr_module_mm: Option<f64>,
}

fn field_text(a: &Article, f: &str, lang: &str) -> String {
    match f {
        "number" => a.number.clone(),
        "name" => a.name.clone(),
        "location" => [a.location.clone().unwrap_or_default(), a.bin.clone()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" / "),
        "category" => a.category.clone(),
        "manufacturer" => [a.manufacturer.clone(), a.manufacturer_number.clone()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        "gtin" => a
            .gtin
            .clone()
            .map(|g| format!("GTIN {g}"))
            .unwrap_or_default(),
        "supplier_number" => a.supplier_number.clone(),
        "price" => a
            .price
            .map(|p| fmt_money(p, &a.currency, lang))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn fit_chars(s: &str, width: f64, size: f64, bold: bool) -> String {
    pdf::fit(
        s,
        (width / 25.4 * 72.0) as f32,
        (size / 25.4 * 72.0) as f32,
        bold,
    )
}

fn snap(x: f64, dot: f64) -> f64 {
    (x / dot).round() * dot
}

type BarSet = (Vec<bool>, Vec<bool>, usize, usize, Bars);

fn bars_of(t: &Template, a: &Article) -> std::result::Result<Option<BarSet>, Error> {
    match t.code.as_str() {
        "code128" => {
            let c = code128::encode(&a.number)?;
            let n = c.modules.len();
            let guard = vec![false; n];
            Ok(Some((
                c.modules,
                guard,
                code128::QUIET,
                code128::QUIET,
                Bars {
                    kind: if c.set == 'C' {
                        "code128c".into()
                    } else {
                        "code128b".into()
                    },
                    text: c.text,
                    modules: n,
                    module_mm: 0.0,
                    dots: 0,
                    min_mm: code128::MIN_MODULE_MM,
                    narrow: false,
                    check: Some(c.check as i64),
                },
            )))
        }
        "ean" => {
            let g = a.gtin.clone().ok_or_else(|| {
                Error::new(
                    "no_gtin",
                    format!("{} has no GTIN for an EAN barcode", a.number),
                )
                .with("number", a.number.clone())
            })?;
            let e = ean::encode(&g)?;
            let (ql, qr) = e.kind.quiet();
            let n = e.modules.len();
            let check = e
                .text
                .chars()
                .last()
                .and_then(|c| c.to_digit(10))
                .map(i64::from);
            Ok(Some((
                e.modules,
                e.guard,
                ql,
                qr,
                Bars {
                    kind: e.kind.id().into(),
                    text: e.text,
                    modules: n,
                    module_mm: 0.0,
                    dots: 0,
                    min_mm: ean::MIN_MODULE_MM,
                    narrow: false,
                    check,
                },
            )))
        }
        _ => Ok(None),
    }
}

pub fn draw(t: &Template, a: &Article, lang: &str) -> (Drawn, Option<Error>) {
    let (w, h) = (t.width, t.height);
    let pad = (h * 0.06).max(1.0);
    let dot = t.dot();
    let mut p = Vec::new();
    let mut bars_info = None;
    let mut qr_module = None;
    let mut err = None;
    let mut text_left = pad;
    let mut text_bottom = h - pad;
    match t.code.as_str() {
        "qr" => match labels::qr(&labels::payload(a)) {
            Ok(q) => {
                let n = q.width() + 2 * labels::QUIET;
                let side = h - 2.0 * pad;
                let m = side / n as f64;
                qr_module = Some((m * 1000.0).round() / 1000.0);
                let colors = q.to_colors();
                let qw = q.width();
                for y in 0..qw {
                    let mut x = 0;
                    while x < qw {
                        if colors[y * qw + x] == Color::Dark {
                            let s = x;
                            while x < qw && colors[y * qw + x] == Color::Dark {
                                x += 1;
                            }
                            p.push(Prim::Rect {
                                x: pad + (s + labels::QUIET) as f64 * m,
                                y: pad + (y + labels::QUIET) as f64 * m,
                                w: (x - s) as f64 * m,
                                h: m,
                            });
                        } else {
                            x += 1;
                        }
                    }
                }
                text_left = pad + side + pad * 0.6;
            }
            Err(e) => err = Some(e),
        },
        "code128" | "ean" => match bars_of(t, a) {
            Ok(Some((modules, guard, ql, qr, mut info))) => {
                let total = modules.len() + ql + qr;
                let raw = (w - 2.0 * pad) / total as f64;
                let dots = (raw / dot).floor().max(1.0);
                let m = dots * dot;
                info.dots = dots as i64;
                info.module_mm = (m * 1000.0).round() / 1000.0;
                info.narrow = m + 1e-9 < info.min_mm;
                let is_ean = t.code == "ean";
                let bh = h * if is_ean { 0.36 } else { 0.3 };
                let digits = if is_ean {
                    (m * 8.0).min(bh * 0.3).max(1.2)
                } else {
                    0.0
                };
                let y0 = h - pad - bh;
                let x0 = snap((w - total as f64 * m) / 2.0 + ql as f64 * m, dot);
                let mut i = 0;
                while i < modules.len() {
                    if modules[i] {
                        let s = i;
                        while i < modules.len() && modules[i] && guard[i] == guard[s] {
                            i += 1;
                        }
                        let long = !is_ean || guard[s];
                        p.push(Prim::Rect {
                            x: x0 + s as f64 * m,
                            y: y0,
                            w: (i - s) as f64 * m,
                            h: if long { bh } else { bh - digits * 1.1 },
                        });
                    } else {
                        i += 1;
                    }
                }
                if is_ean {
                    let ty = h - pad - digits * 0.1;
                    let tx = &info.text;
                    let groups: Vec<(f64, f64, String)> = if tx.len() == 13 {
                        vec![
                            (x0 - 7.0 * m, x0 - 1.0 * m, tx[..1].to_string()),
                            (x0 + 3.0 * m, x0 + 45.0 * m, tx[1..7].to_string()),
                            (x0 + 50.0 * m, x0 + 92.0 * m, tx[7..].to_string()),
                        ]
                    } else {
                        vec![
                            (x0 + 3.0 * m, x0 + 31.0 * m, tx[..4].to_string()),
                            (x0 + 36.0 * m, x0 + 64.0 * m, tx[4..].to_string()),
                        ]
                    };
                    for (l, r, s) in groups {
                        p.push(Prim::Text {
                            x: (l + r) / 2.0,
                            y: ty,
                            size: digits,
                            bold: false,
                            s,
                            anchor: 1,
                        });
                    }
                }
                text_bottom = y0 - pad * 0.5;
                bars_info = Some(info);
            }
            Ok(None) => {}
            Err(e) => {
                err = Some(e);
                text_bottom = h - pad - h * 0.3;
            }
        },
        _ => {}
    }
    let lines: Vec<(String, bool)> = t
        .fields
        .iter()
        .enumerate()
        .map(|(i, f)| (field_text(a, f, lang), i == 0))
        .filter(|(s, _)| !s.is_empty())
        .collect();
    let avail = (text_bottom - pad).max(2.0);
    let tw = w - text_left - pad;
    if !lines.is_empty() && tw > 3.0 {
        let n = lines.len() as f64;
        let small = (avail / (n * 1.25 + 0.3)).min(h * 0.12).min(4.2);
        let big = (small * 1.3).min(avail * 0.45);
        let mut y = pad;
        for (s, first) in lines {
            let size = if first { big } else { small };
            if y + size > text_bottom + 0.01 {
                break;
            }
            y += size * 0.95;
            p.push(Prim::Text {
                x: text_left,
                y,
                size,
                bold: first,
                s: fit_chars(&s, tw, size, first),
                anchor: 0,
            });
            y += size * 0.3;
        }
    }
    let d = Drawn {
        prims: p,
        bars: bars_info,
        qr_module_mm: qr_module,
    };
    (d, err)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn svg_prims(prims: &[Prim], ox: f64, oy: f64) -> String {
    let mut d = String::new();
    let mut texts = String::new();
    for pr in prims {
        match pr {
            Prim::Rect { x, y, w, h } => {
                d += &format!("M{:.4} {:.4}h{:.4}v{:.4}h{:.4}z", ox + x, oy + y, w, h, -w);
            }
            Prim::Text {
                x,
                y,
                size,
                bold,
                s,
                anchor,
            } => {
                texts += &format!(
                    r#"<text x="{:.3}" y="{:.3}" font-size="{size:.3}"{}{}>{}</text>"#,
                    ox + x,
                    oy + y,
                    if *bold { r#" font-weight="700""# } else { "" },
                    if *anchor == 1 {
                        r#" text-anchor="middle""#
                    } else {
                        ""
                    },
                    esc(s)
                );
            }
        }
    }
    format!(
        r##"<path fill="#000" shape-rendering="crispEdges" d="{d}"/><g font-family="Helvetica, Arial, DejaVu Sans, sans-serif" fill="#000">{texts}</g>"##
    )
}

pub struct Item {
    pub article: Article,
    pub copies: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Sheet {
    pub template: Template,
    pub page_mm: (f64, f64),
    pub pages: Vec<String>,
    pub labels: usize,
    pub bars: Option<Bars>,
    pub narrowest: Option<Bars>,
    pub qr_module_mm: Option<f64>,
    pub problems: Vec<Problem>,
}

pub struct Placed {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub drawn: Drawn,
}

pub fn layout(
    t: &Template,
    items: &[Item],
    skip: usize,
    lang: &str,
) -> Result<(Vec<Placed>, usize, Vec<Problem>)> {
    let total: usize = items.iter().map(|i| i.copies).sum();
    if total == 0 {
        return Err(Error::new("no_labels", "choose at least one article"));
    }
    if total > MAX_LABELS {
        return Err(Error::new(
            "too_many_labels",
            format!("at most {MAX_LABELS} labels at once"),
        )
        .with("max", MAX_LABELS));
    }
    let per = t.per_page();
    let skip = if per > 1 { skip.min(per - 1) } else { 0 };
    let dot = t.dot();
    let mut placed = Vec::new();
    let mut problems = Vec::new();
    let mut k = skip;
    for it in items {
        let (drawn, err) = draw(t, &it.article, lang);
        if let Some(e) = err {
            problems.push(Problem {
                number: it.article.number.clone(),
                code: e.code.to_string(),
                message: e.message,
                params: e.params,
            });
        }
        for _ in 0..it.copies {
            let page = k / per;
            let slot = k % per;
            let (col, row) = (slot as i64 % t.cols, slot as i64 / t.cols);
            let (x, y) = if per > 1 {
                (
                    snap(t.margin_left + col as f64 * (t.width + t.gap_x), dot),
                    snap(t.margin_top + row as f64 * (t.height + t.gap_y), dot),
                )
            } else {
                (0.0, 0.0)
            };
            placed.push(Placed {
                page,
                x,
                y,
                drawn: Drawn {
                    prims: drawn.prims.clone(),
                    bars: drawn.bars.clone(),
                    qr_module_mm: drawn.qr_module_mm,
                },
            });
            k += 1;
        }
    }
    let pages = placed.last().map(|p| p.page + 1).unwrap_or(0);
    Ok((placed, pages, problems))
}

pub fn render(
    t: &Template,
    items: &[Item],
    skip: usize,
    lang: &str,
    outline: bool,
) -> Result<Sheet> {
    let (placed, pages, problems) = layout(t, items, skip, lang)?;
    let (pw, ph) = t.page();
    let mut out = Vec::new();
    for pg in 0..pages {
        let mut body = String::new();
        if outline && t.per_page() > 1 {
            for slot in 0..t.per_page() {
                let (col, row) = (slot as i64 % t.cols, slot as i64 / t.cols);
                body += &format!(
                    r##"<rect x="{:.3}" y="{:.3}" width="{}" height="{}" fill="none" stroke="#9aa0a6" stroke-width="0.2" stroke-dasharray="1 1"/>"##,
                    t.margin_left + col as f64 * (t.width + t.gap_x),
                    t.margin_top + row as f64 * (t.height + t.gap_y),
                    t.width,
                    t.height
                );
            }
        }
        for p in placed.iter().filter(|p| p.page == pg) {
            body += &svg_prims(&p.drawn.prims, p.x, p.y);
        }
        out.push(format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{pw}mm" height="{ph}mm" viewBox="0 0 {pw} {ph}"><rect width="{pw}" height="{ph}" fill="#fff"/>{body}</svg>"##
        ));
    }
    let all: Vec<&Bars> = placed
        .iter()
        .filter_map(|p| p.drawn.bars.as_ref())
        .collect();
    let narrowest = all
        .iter()
        .min_by(|a, b| a.module_mm.total_cmp(&b.module_mm))
        .map(|b| (*b).clone());
    Ok(Sheet {
        template: t.clone(),
        page_mm: (pw, ph),
        pages: out,
        labels: placed.len(),
        bars: all.first().map(|b| (*b).clone()),
        narrowest,
        qr_module_mm: placed.iter().filter_map(|p| p.drawn.qr_module_mm).next(),
        problems,
    })
}

pub fn pdf_bytes(
    t: &Template,
    items: &[Item],
    skip: usize,
    lang: &str,
) -> Result<(Vec<u8>, usize, Vec<Problem>)> {
    let (placed, pages, problems) = layout(t, items, skip, lang)?;
    let (pw, ph) = t.page();
    let k = pdf::MM as f64;
    let mut out: Vec<pdf::Page> = (0..pages)
        .map(|_| pdf::Page::new((pw * k) as f32, (ph * k) as f32))
        .collect();
    for p in &placed {
        let page = &mut out[p.page];
        for pr in &p.drawn.prims {
            match pr {
                Prim::Rect { x, y, w, h } => page.rect(
                    ((p.x + x) * k) as f32,
                    ((ph - p.y - y - h) * k) as f32,
                    (w * k) as f32,
                    (h * k) as f32,
                    0.0,
                ),
                Prim::Text {
                    x,
                    y,
                    size,
                    bold,
                    s,
                    anchor,
                } => {
                    let fs = (size * k) as f32;
                    let mut tx = ((p.x + x) * k) as f32;
                    if *anchor == 1 {
                        tx -= pdf::text_width(s, fs, *bold) / 2.0;
                    }
                    page.text(tx, ((ph - p.y - y) * k) as f32, fs, *bold, s);
                }
            }
        }
    }
    let n = placed.len();
    Ok((
        pdf::finish(out, &format!("OpenParts labels – {}", t.name), lang),
        n,
        problems,
    ))
}

pub fn items_from_json(c: &Connection, v: &Value) -> Result<Vec<Item>> {
    let list = v
        .get("items")
        .and_then(|x| x.as_array())
        .ok_or_else(|| Error::required("items"))?;
    let mut out = Vec::new();
    for x in list {
        let id = x
            .get("id")
            .and_then(|i| i.as_i64())
            .ok_or_else(|| Error::required("id"))?;
        let copies = x.get("copies").and_then(|i| i.as_u64()).unwrap_or(1) as usize;
        if copies > MAX_LABELS {
            return Err(Error::new(
                "too_many_labels",
                format!("at most {MAX_LABELS} labels at once"),
            )
            .with("max", MAX_LABELS));
        }
        if copies == 0 {
            continue;
        }
        out.push(Item {
            article: get_article(c, id)?,
            copies,
        });
    }
    Ok(out)
}
