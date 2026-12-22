use crate::analysis::natural_cmp;
use crate::model::*;
use crate::pdf::{self, Page, MM};
use crate::reports::{label, n, t, Table};
use crate::{Error, Result};
use qrcode::{Color, EcLevel, QrCode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write as _;

const QUIET: f64 = 4.0;
const MIN_TEXT: f64 = 5.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LabelOrder {
    Cable,
    Walk,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sheet {
    pub page_width_mm: f64,
    pub page_height_mm: f64,
    pub cols: u32,
    pub rows: u32,
    pub top_mm: f64,
    pub right_mm: f64,
    pub bottom_mm: f64,
    pub left_mm: f64,
    pub gap_x_mm: f64,
    pub gap_y_mm: f64,
    pub start: u32,
    pub order: LabelOrder,
    pub qr: bool,
    pub frame: bool,
    pub system: Option<String>,
    pub status: Option<Status>,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet {
            page_width_mm: 210.0,
            page_height_mm: 297.0,
            cols: 3,
            rows: 10,
            top_mm: 12.0,
            right_mm: 6.0,
            bottom_mm: 12.0,
            left_mm: 6.0,
            gap_x_mm: 0.0,
            gap_y_mm: 0.0,
            start: 1,
            order: LabelOrder::Cable,
            qr: true,
            frame: false,
            system: None,
            status: None,
        }
    }
}

impl Sheet {
    pub fn cell_mm(&self) -> Result<(f64, f64)> {
        for (k, v) in [
            ("page_width_mm", self.page_width_mm),
            ("page_height_mm", self.page_height_mm),
        ] {
            if !(20.0..=2000.0).contains(&v) {
                return Err(Error::invalid(k, "20 to 2000 mm"));
            }
        }
        for (k, v, max) in [("cols", self.cols, 50), ("rows", self.rows, 200)] {
            if !(1..=max).contains(&v) {
                return Err(Error::invalid(k, format!("1 to {max}")));
            }
        }
        for (k, v) in [
            ("top_mm", self.top_mm),
            ("right_mm", self.right_mm),
            ("bottom_mm", self.bottom_mm),
            ("left_mm", self.left_mm),
            ("gap_x_mm", self.gap_x_mm),
            ("gap_y_mm", self.gap_y_mm),
        ] {
            if !(0.0..=2000.0).contains(&v) {
                return Err(Error::invalid(k, "0 to 2000 mm"));
            }
        }
        let (c, r) = (self.cols as f64, self.rows as f64);
        let w = (self.page_width_mm - self.left_mm - self.right_mm - self.gap_x_mm * (c - 1.0)) / c;
        let h =
            (self.page_height_mm - self.top_mm - self.bottom_mm - self.gap_y_mm * (r - 1.0)) / r;
        if w < 12.0 || h < 5.0 {
            return Err(Error::new(
                "labels_too_small",
                format!("a label would be {w:.1} x {h:.1} mm; at least 12 x 5 mm are needed"),
            )
            .with("width", w)
            .with("height", h));
        }
        if self.start < 1 || self.start > self.cols * self.rows {
            return Err(Error::invalid(
                "start",
                "start position is not on the sheet",
            ));
        }
        Ok((w, h))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CableLabel {
    pub cable: String,
    pub tag: String,
    pub end: char,
    pub from: String,
    pub to: String,
    pub type_name: String,
    pub at: String,
    pub location: String,
    pub system: String,
}

// Nearest neighbour from the first tag
fn walk(p: &Project) -> HashMap<&str, usize> {
    let mut open: Vec<&Equipment> = p.equipment.iter().collect();
    open.sort_by(|a, b| natural_cmp(&a.tag, &b.tag));
    let mut out = HashMap::new();
    let mut at = open.first().map(|e| e.p()).unwrap_or_default();
    while !open.is_empty() {
        let mut min = (f64::INFINITY, 0);
        for (i, e) in open.iter().enumerate() {
            let d = dist3(at, e.p());
            if d < min.0 {
                min = (d, i);
            }
        }
        let e = open.remove(min.1);
        at = e.p();
        out.insert(e.id.as_str(), out.len());
    }
    out
}

pub fn build(p: &Project, s: &Sheet) -> Vec<CableLabel> {
    let types: HashMap<&str, &str> = p
        .cable_types
        .iter()
        .map(|t| (t.id.as_str(), t.name.as_str()))
        .collect();
    let equip: HashMap<&str, &Equipment> = p.equipment.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut cables: Vec<&Cable> = p
        .cables
        .iter()
        .filter(|c| s.system.as_ref().is_none_or(|x| *x == c.system))
        .filter(|c| s.status.is_none_or(|x| x == c.status))
        .collect();
    cables.sort_by(|a, b| natural_cmp(&a.tag, &b.tag));
    let name = |id: &str| {
        equip
            .get(id)
            .map(|e| e.tag.clone())
            .unwrap_or_else(|| id.to_string())
    };
    let mut ends: Vec<(&str, CableLabel)> = Vec::with_capacity(cables.len() * 2);
    for c in cables {
        for (end, at) in [('A', c.from.as_str()), ('B', c.to.as_str())] {
            ends.push((
                at,
                CableLabel {
                    cable: c.id.clone(),
                    tag: c.tag.clone(),
                    end,
                    from: name(&c.from),
                    to: name(&c.to),
                    type_name: types
                        .get(c.type_id.as_str())
                        .copied()
                        .unwrap_or_default()
                        .to_string(),
                    at: name(at),
                    location: equip
                        .get(at)
                        .map(|e| e.location.clone())
                        .unwrap_or_default(),
                    system: c.system.clone(),
                },
            ));
        }
    }
    if s.order == LabelOrder::Walk {
        let order = walk(p);
        ends.sort_by_key(|(at, _)| order.get(at).copied().unwrap_or(usize::MAX));
    }
    ends.into_iter().map(|(_, l)| l).collect()
}

pub fn table(labels: &[CableLabel], lang: &str) -> Table {
    let l = |k| label(lang, k);
    Table {
        name: l("labels"),
        headers: [
            "number", "tag", "end", "from", "to", "type", "at", "location", "system",
        ]
        .iter()
        .map(|k| l(k))
        .collect(),
        rows: labels
            .iter()
            .enumerate()
            .map(|(i, x)| {
                vec![
                    n(i as f64 + 1.0, 0),
                    t(&x.tag),
                    t(x.end),
                    t(&x.from),
                    t(&x.to),
                    t(&x.type_name),
                    t(&x.at),
                    t(&x.location),
                    t(&x.system),
                ]
            })
            .collect(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub text: String,
    pub bold: bool,
}

fn lines(x: &CableLabel, room: usize, lang: &str) -> Vec<Line> {
    let line = |text: String, bold: bool| Line { text, bold };
    let from = line(format!("{}: {}", label(lang, "from"), x.from), x.end == 'A');
    let to = line(format!("{}: {}", label(lang, "to"), x.to), x.end == 'B');
    let ty = line(x.type_name.clone(), false);
    let both = line(format!("{} / {}", x.from, x.to), false);
    match room {
        0 => vec![],
        1 => vec![both],
        2 => vec![both, ty],
        _ => vec![from, to, ty],
    }
}

struct Layout {
    w: f64,
    h: f64,
    pad: f64,
    qr: f64,
    text_w: f64,
    tag: f64,
    small: f64,
    room: usize,
}

fn layout(s: &Sheet) -> Result<Layout> {
    let (w, h) = s.cell_mm()?;
    let (w, h) = (w * MM, h * MM);
    let pad = (1.5 * MM).min(h * 0.08);
    let inner = h - 2.0 * pad;
    let qr = if s.qr {
        inner.min((w - 2.0 * pad) * 0.45)
    } else {
        0.0
    };
    let tag = (inner * 0.34).clamp(inner.min(8.0) * 0.8, 16.0);
    let left = inner - tag * 1.15;
    let room = ((left / (MIN_TEXT * 1.2)) as usize).min(3);
    let small = if room == 0 {
        0.0
    } else {
        (left / (room as f64 * 1.2)).min(tag * 0.75).min(10.0)
    };
    Ok(Layout {
        w,
        h,
        pad,
        qr,
        text_w: w - 2.0 * pad - if qr > 0.0 { qr + 0.5 * MM } else { 0.0 },
        tag,
        small,
        room,
    })
}

fn qr_cells(tag: &str) -> Option<(usize, String)> {
    let code = QrCode::with_error_correction_level(tag.as_bytes(), EcLevel::M).ok()?;
    let w = code.width();
    let mut out = String::new();
    for y in 0..w {
        let mut x = 0;
        while x < w {
            if code[(x, y)] != Color::Dark {
                x += 1;
                continue;
            }
            let from = x;
            while x < w && code[(x, y)] == Color::Dark {
                x += 1;
            }
            let _ = writeln!(out, "{from} {} {} 1 re", w - 1 - y, x - from);
        }
    }
    Some((w, out))
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Printed {
    pub labels: usize,
    pub pages: usize,
    pub shortened: usize,
    pub replaced: usize,
}

pub fn pdf(p: &Project, s: &Sheet, lang: &str) -> Result<(Vec<u8>, Printed)> {
    let l = layout(s)?;
    let list = build(p, s);
    if list.is_empty() {
        return Err(Error::new("no_labels", "no cable matches the selection"));
    }
    let per = (s.cols * s.rows) as usize;
    let skip = s.start as usize - 1;
    let mut done = Printed {
        labels: list.len(),
        pages: (skip + list.len()).div_ceil(per),
        ..Printed::default()
    };
    let mut pages: Vec<Page> = Vec::with_capacity(done.pages);
    let mut codes: HashMap<&str, Option<(usize, String)>> = HashMap::new();
    let top = s.page_height_mm * MM - s.top_mm * MM;
    for (i, x) in list.iter().enumerate() {
        let pos = skip + i;
        while pages.len() <= pos / per {
            pages.push(Page::default());
        }
        let page = &mut pages[pos / per];
        let (col, row) = (pos % per % s.cols as usize, pos % per / s.cols as usize);
        let left = s.left_mm * MM + col as f64 * (l.w + s.gap_x_mm * MM);
        let bottom = top - row as f64 * (l.h + s.gap_y_mm * MM) - l.h;
        if s.frame {
            page.frame(left, bottom, l.w, l.h, 0.6);
        }
        let before = page.replaced;
        let mut short = false;
        let mut size = l.tag;
        while size > MIN_TEXT && pdf::text_width(&x.tag, size, true) > l.text_w {
            size -= 0.25;
        }
        let mut put = |page: &mut Page, y: f64, size: f64, bold: bool, s: &str| {
            let cut = pdf::fit(s, l.text_w, size, bold);
            short |= cut.is_some();
            page.text(left + l.pad, y, size, bold, cut.as_deref().unwrap_or(s));
        };
        let mut y = bottom + l.h - l.pad - l.tag * 0.85;
        put(page, y, size, true, &x.tag);
        y -= l.tag * 0.3;
        for line in lines(x, l.room, lang) {
            y -= l.small;
            put(page, y, l.small, line.bold, &line.text);
            y -= l.small * 0.2;
        }
        if s.qr {
            if let Some((n, cells)) = codes
                .entry(x.tag.as_str())
                .or_insert_with(|| qr_cells(&x.tag))
            {
                let m = l.qr / (*n as f64 + 2.0 * QUIET);
                page.modules(
                    left + l.w - l.pad - l.qr + QUIET * m,
                    bottom + (l.h - l.qr) / 2.0 + QUIET * m,
                    m,
                    cells,
                );
            }
        }
        done.shortened += usize::from(short);
        done.replaced += usize::from(page.replaced > before);
    }
    let size = (s.page_width_mm * MM, s.page_height_mm * MM);
    let title = format!("{}: {}", label(lang, "labels"), p.name);
    Ok((pdf::write(&pages, size, &title, lang), done))
}

#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    pub tag: String,
    pub end: char,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub labels: usize,
    pub pages: usize,
    pub width_mm: f64,
    pub height_mm: f64,
    pub qr_mm: f64,
    pub tag_pt: f64,
    pub small_pt: f64,
    pub first: Vec<Shown>,
}

pub fn preview(p: &Project, s: &Sheet, lang: &str) -> Result<Preview> {
    let l = layout(s)?;
    let list = build(p, s);
    let per = (s.cols * s.rows) as usize;
    let skip = s.start as usize - 1;
    Ok(Preview {
        labels: list.len(),
        pages: if list.is_empty() {
            0
        } else {
            (skip + list.len()).div_ceil(per)
        },
        width_mm: l.w / MM,
        height_mm: l.h / MM,
        qr_mm: l.qr / MM,
        tag_pt: l.tag,
        small_pt: l.small,
        first: list
            .iter()
            .take((per - skip).min(500))
            .map(|x| Shown {
                tag: x.tag.clone(),
                end: x.end,
                lines: lines(x, l.room, lang),
            })
            .collect(),
    })
}
