use crate::analysis::{pin_label, Ctx};
use crate::geom::{
    self, rotate, COLUMNS, FRAME_X0, FRAME_X1, FRAME_Y0, FRAME_Y1, RULER_H, TITLE_H,
};
use crate::library::{Role, SymbolDef};
use crate::model::{Graphic, Page, PageType, Sym};
use crate::{reports, revisions};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Frame,
    Title,
    Symbols,
    Wires,
    Text,
    Xref,
    Cables,
    Graphics,
    MarkAdded,
    MarkRemoved,
    MarkChanged,
}

impl Layer {
    pub const ALL: [Layer; 8] = [
        Layer::Frame,
        Layer::Title,
        Layer::Symbols,
        Layer::Wires,
        Layer::Text,
        Layer::Xref,
        Layer::Cables,
        Layer::Graphics,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Layer::Frame => "FRAME",
            Layer::Title => "TITLEBLOCK",
            Layer::Symbols => "SYMBOLS",
            Layer::Wires => "WIRES",
            Layer::Text => "TEXT",
            Layer::Xref => "XREF",
            Layer::Cables => "CABLES",
            Layer::Graphics => "GRAPHICS",
            Layer::MarkAdded => "ADDED",
            Layer::MarkRemoved => "REMOVED",
            Layer::MarkChanged => "CHANGED",
        }
    }
    pub fn colour(self) -> i32 {
        match self {
            Layer::Frame | Layer::Title => 8,
            Layer::Symbols => 7,
            Layer::Wires => 5,
            Layer::Text => 7,
            Layer::Xref => 3,
            Layer::Cables => 6,
            Layer::Graphics => 4,
            Layer::MarkAdded => 3,
            Layer::MarkRemoved => 1,
            Layer::MarkChanged => 30,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Align {
    L,
    C,
    R,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Item {
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        layer: Layer,
        w: f64,
    },
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
        layer: Layer,
        fill: bool,
    },
    Arc {
        cx: f64,
        cy: f64,
        r: f64,
        a0: f64,
        a1: f64,
        layer: Layer,
    },
    Text {
        x: f64,
        y: f64,
        h: f64,
        s: String,
        al: Align,
        layer: Layer,
        #[serde(skip_serializing_if = "is_zero")]
        rot: i32,
    },
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}

pub struct Out(pub Vec<Item>);

impl Out {
    pub(crate) fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, layer: Layer) {
        self.0.push(Item::Line {
            x1,
            y1,
            x2,
            y2,
            layer,
            w: 0.25,
        });
    }
    pub(crate) fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, layer: Layer) {
        self.line(x, y, x + w, y, layer);
        self.line(x + w, y, x + w, y + h, layer);
        self.line(x + w, y + h, x, y + h, layer);
        self.line(x, y + h, x, y, layer);
    }
    pub(crate) fn text(
        &mut self,
        x: f64,
        y: f64,
        h: f64,
        s: impl Into<String>,
        al: Align,
        layer: Layer,
    ) {
        let s = s.into();
        if !s.is_empty() {
            self.0.push(Item::Text {
                x,
                y,
                h,
                s,
                al,
                layer,
                rot: 0,
            });
        }
    }
}

fn dashes(o: &mut Out, a: (f64, f64), b: (f64, f64), layer: Layer) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-6 {
        return;
    }
    let (ux, uy) = (dx / len, dy / len);
    let mut t = 0.0;
    while t < len {
        let e = (t + 2.0).min(len);
        o.line(
            a.0 + ux * t,
            a.1 + uy * t,
            a.0 + ux * e,
            a.1 + uy * e,
            layer,
        );
        t += 3.5;
    }
}

pub const MAX_TEXT_LINES: usize = 200;

fn mm(v: f64) -> f64 {
    v.clamp(-geom::PAGE_W, 2.0 * geom::PAGE_W)
}

pub fn text_size(v: f64) -> f64 {
    v.clamp(1.0, 50.0)
}

pub fn graphic_items(o: &mut Out, g: &Graphic) {
    match g {
        Graphic::Text {
            x,
            y,
            text,
            size,
            rot,
            ..
        } => {
            let h = text_size(*size);
            let rot = geom::norm_rot(*rot);
            for (i, line) in text.lines().take(MAX_TEXT_LINES).enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let (dx, dy) = rotate(0.0, i as f64 * h * LINE_STEP, rot);
                o.0.push(Item::Text {
                    x: geom::round(mm(*x) + dx),
                    y: geom::round(mm(*y) + dy),
                    h,
                    s: line.replace('\t', "    "),
                    al: Align::L,
                    layer: Layer::Graphics,
                    rot,
                });
            }
        }
        Graphic::Line {
            x,
            y,
            x2,
            y2,
            dashed,
            ..
        } => {
            let (a, b) = ((mm(*x), mm(*y)), (mm(*x2), mm(*y2)));
            if *dashed {
                dashes(o, a, b, Layer::Graphics);
            } else {
                o.line(a.0, a.1, b.0, b.1, Layer::Graphics);
            }
        }
        Graphic::Frame {
            x, y, w, h, title, ..
        } => {
            let (x0, y0, x1, y1) = (mm(*x), mm(*y), mm(*x + *w), mm(*y + *h));
            for (a, b) in [
                ((x0, y0), (x1, y0)),
                ((x1, y0), (x1, y1)),
                ((x1, y1), (x0, y1)),
                ((x0, y1), (x0, y0)),
            ] {
                dashes(o, a, b, Layer::Graphics);
            }
            let title = title.lines().next().unwrap_or("");
            o.text(
                x0.min(x1) + 1.0,
                y0.min(y1) - 1.2,
                2.5,
                title,
                Align::L,
                Layer::Graphics,
            );
        }
    }
}

pub const LINE_STEP: f64 = 1.7;

pub fn symbol_items(o: &mut Out, s: &Sym, d: &SymbolDef) {
    let pt = |x: f64, y: f64| geom::place(s, x, y);
    for g in &d.g {
        let p = &g.p;
        match g.t.as_str() {
            "l" => {
                let (a, b) = (pt(p[0], p[1]), pt(p[2], p[3]));
                if g.d {
                    dashes(o, a, b, Layer::Symbols);
                } else {
                    o.0.push(Item::Line {
                        x1: a.0,
                        y1: a.1,
                        x2: b.0,
                        y2: b.1,
                        layer: Layer::Symbols,
                        w: g.w.unwrap_or(0.25),
                    });
                }
            }
            "r" => {
                let c = [
                    pt(p[0], p[1]),
                    pt(p[0] + p[2], p[1]),
                    pt(p[0] + p[2], p[1] + p[3]),
                    pt(p[0], p[1] + p[3]),
                ];
                for i in 0..4 {
                    let (a, b) = (c[i], c[(i + 1) % 4]);
                    o.line(a.0, a.1, b.0, b.1, Layer::Symbols);
                }
            }
            "pl" => {
                for w in p.chunks(2).collect::<Vec<_>>().windows(2) {
                    let (a, b) = (pt(w[0][0], w[0][1]), pt(w[1][0], w[1][1]));
                    o.line(a.0, a.1, b.0, b.1, Layer::Symbols);
                }
            }
            "c" => {
                let c = pt(p[0], p[1]);
                o.0.push(Item::Circle {
                    cx: c.0,
                    cy: c.1,
                    r: p[2],
                    layer: Layer::Symbols,
                    fill: g.f,
                });
            }
            "a" => {
                let c = pt(p[0], p[1]);
                let r = geom::norm_rot(s.rot) as f64;
                o.0.push(Item::Arc {
                    cx: c.0,
                    cy: c.1,
                    r: p[2],
                    a0: p[3] + r,
                    a1: p[4] + r,
                    layer: Layer::Symbols,
                });
            }
            "t" => {
                let c = pt(p[0], p[1]);
                let al = match g.al.as_deref() {
                    Some("c") => Align::C,
                    Some("r") => Align::R,
                    _ => Align::L,
                };
                o.text(
                    c.0,
                    c.1,
                    g.h.unwrap_or(2.5),
                    g.s.clone().unwrap_or_default(),
                    al,
                    Layer::Symbols,
                );
            }
            _ => {}
        }
    }
}

fn pin_texts(o: &mut Out, s: &Sym, d: &SymbolDef) {
    if !matches!(d.role, Role::Main | Role::Secondary) {
        return;
    }
    for pin in &d.pins {
        let lab = pin_label(s, d, &pin.n);
        let dy = if pin.y < 0.0 { 3.2 } else { -1.6 };
        let (x, y) = geom::place(s, pin.x + 0.8, pin.y + dy);
        o.text(x, y, 1.6, lab, Align::L, Layer::Text);
    }
}

pub fn title_block(o: &mut Out, ctx: &Ctx, pi: usize, lang: &str) {
    let p = ctx.p;
    let page = &p.pages[pi];
    let y0 = FRAME_Y1 - TITLE_H;
    o.line(FRAME_X0, y0, FRAME_X1, y0, Layer::Title);
    let field = |i: usize| -> (String, String) {
        match p.fields.get(i) {
            Some(f) => (
                f.label.clone(),
                page.fields
                    .get(&f.key)
                    .cloned()
                    .unwrap_or_else(|| f.value.clone()),
            ),
            None => (String::new(), String::new()),
        }
    };
    let cells: [(f64, f64, f64, f64, usize); 7] = [
        (10.0, y0, 80.0, 25.0, 0),
        (90.0, y0, 80.0, 12.5, 1),
        (90.0, y0 + 12.5, 80.0, 12.5, 2),
        (170.0, y0, 50.0, 12.5, 3),
        (170.0, y0 + 12.5, 50.0, 12.5, 4),
        (220.0, y0, 45.0, 12.5, 5),
        (220.0, y0 + 12.5, 45.0, 12.5, 6),
    ];
    for (x, y, w, h, i) in cells {
        o.rect(x, y, w, h, Layer::Title);
        let (label, value) = field(i);
        o.text(x + 1.2, y + 3.0, 1.6, label, Align::L, Layer::Title);
        let vh = if h > 20.0 { 4.0 } else { 2.5 };
        o.text(x + 1.2, y + h - 3.0, vh, value, Align::L, Layer::Title);
    }
    o.rect(265.0, y0, 95.0, 25.0, Layer::Title);
    o.text(
        267.0,
        y0 + 3.0,
        1.6,
        tr(lang, "Page title", "Seitentitel"),
        Align::L,
        Layer::Title,
    );
    o.text(
        267.0,
        y0 + 11.0,
        3.5,
        page.title.clone(),
        Align::L,
        Layer::Title,
    );
    o.text(
        267.0,
        y0 + 21.5,
        2.2,
        page_kind_label(page.kind, lang),
        Align::L,
        Layer::Title,
    );
    o.rect(360.0, y0, 50.0, 12.5, Layer::Title);
    o.text(
        361.2,
        y0 + 3.0,
        1.6,
        tr(lang, "Structure", "Struktur"),
        Align::L,
        Layer::Title,
    );
    let mut st = String::new();
    if !page.function.is_empty() {
        st.push_str(&format!("={}", page.function));
    }
    if !page.location.is_empty() {
        st.push_str(&format!(" +{}", page.location));
    }
    o.text(
        361.2,
        y0 + 9.5,
        2.5,
        st.trim().to_string(),
        Align::L,
        Layer::Title,
    );
    o.rect(360.0, y0 + 12.5, 50.0, 12.5, Layer::Title);
    o.text(
        361.2,
        y0 + 15.5,
        1.6,
        tr(lang, "Page", "Seite"),
        Align::L,
        Layer::Title,
    );
    o.text(
        361.2,
        y0 + 22.5,
        3.0,
        format!("{}  ({} / {})", page.number, pi + 1, p.pages.len()),
        Align::L,
        Layer::Title,
    );
}

pub fn page_kind_label(k: PageType, lang: &str) -> &'static str {
    match k {
        PageType::Circuit => tr(lang, "Circuit diagram", "Stromlaufplan"),
        PageType::SingleLine => tr(lang, "Single-line diagram", "Übersichtsschaltplan"),
        PageType::Distribution => tr(lang, "Distribution diagram", "Verteilerplan"),
        PageType::Principle => tr(lang, "Principle diagram", "Prinzipschaltbild"),
        PageType::Terminal => tr(lang, "Terminal diagram", "Klemmenplan"),
        PageType::Revisions => tr(lang, "Revision table", "Änderungstabelle"),
    }
}

pub fn frame(o: &mut Out) {
    o.rect(
        FRAME_X0,
        FRAME_Y0,
        FRAME_X1 - FRAME_X0,
        FRAME_Y1 - FRAME_Y0,
        Layer::Frame,
    );
    let yr = FRAME_Y0 + RULER_H;
    o.line(FRAME_X0, yr, FRAME_X1, yr, Layer::Frame);
    let w = (FRAME_X1 - FRAME_X0) / COLUMNS as f64;
    for c in 0..COLUMNS {
        let x = FRAME_X0 + w * c as f64;
        if c > 0 {
            o.line(x, FRAME_Y0, x, yr, Layer::Frame);
        }
        o.text(
            x + w / 2.0,
            FRAME_Y0 + 3.8,
            2.5,
            (c + 1).to_string(),
            Align::C,
            Layer::Frame,
        );
    }
}

pub fn terminal_table(o: &mut Out, ctx: &Ctx, pi: usize, lang: &str) {
    let page = &ctx.p.pages[pi];
    let x0 = 20.0;
    let mut y = FRAME_Y0 + RULER_H + 12.0;
    let strip = ctx.p.device(&page.strip);
    let Some(strip) = strip else {
        o.text(
            x0,
            y,
            3.0,
            tr(
                lang,
                "No terminal strip selected",
                "Keine Klemmleiste gewählt",
            ),
            Align::L,
            Layer::Text,
        );
        return;
    };
    o.text(
        x0,
        y,
        3.5,
        format!(
            "{} {}",
            tr(lang, "Terminal strip", "Klemmleiste"),
            strip.tag.full()
        ),
        Align::L,
        Layer::Text,
    );
    y += 6.0;
    let cols: [(&str, f64); 8] = [
        (tr(lang, "Target (upper)", "Ziel (oben)"), 70.0),
        (tr(lang, "Wire", "Draht"), 25.0),
        (tr(lang, "Cable", "Kabel"), 35.0),
        (tr(lang, "Core", "Ader"), 20.0),
        (tr(lang, "Terminal", "Klemme"), 30.0),
        (tr(lang, "Target (lower)", "Ziel (unten)"), 70.0),
        (tr(lang, "Wire", "Draht"), 25.0),
        (tr(lang, "Cable, core", "Kabel, Ader"), 50.0),
    ];
    let total: f64 = cols.iter().map(|c| c.1).sum();
    let row_h = 6.0;
    o.rect(x0, y, total, row_h, Layer::Text);
    let mut x = x0;
    for (h, w) in cols {
        o.line(x, y, x, y + row_h, Layer::Text);
        o.text(x + 1.0, y + 4.2, 2.0, h, Align::L, Layer::Text);
        x += w;
    }
    y += row_h;
    let rows = reports::terminal_rows(ctx, &strip.id);
    let max_rows = ((FRAME_Y1 - TITLE_H - 8.0 - y) / row_h).floor() as usize;
    for r in rows.iter().take(max_rows) {
        let cells = [
            r.upper.target.clone(),
            r.upper.wire.clone(),
            r.upper.cable.clone(),
            r.upper.core.clone(),
            r.terminal.clone(),
            r.lower.target.clone(),
            r.lower.wire.clone(),
            [r.lower.cable.clone(), r.lower.core.clone()]
                .iter()
                .filter(|s| !s.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(" "),
        ];
        o.rect(x0, y, total, row_h, Layer::Text);
        let mut x = x0;
        for (i, (_, w)) in cols.iter().enumerate() {
            o.line(x, y, x, y + row_h, Layer::Text);
            o.text(
                x + 1.0,
                y + 4.2,
                2.2,
                cells[i].clone(),
                Align::L,
                Layer::Text,
            );
            x += w;
        }
        y += row_h;
    }
    if rows.len() > max_rows {
        o.text(
            x0,
            y + 5.0,
            2.2,
            format!(
                "+{} {}",
                rows.len() - max_rows,
                tr(
                    lang,
                    "more terminals: see the terminal list export",
                    "weitere Klemmen: siehe Klemmenliste"
                )
            ),
            Align::L,
            Layer::Text,
        );
    }
    if rows.is_empty() {
        o.text(
            x0,
            y + 5.0,
            2.2,
            tr(
                lang,
                "No terminals of this strip are placed",
                "Keine Klemmen dieser Leiste platziert",
            ),
            Align::L,
            Layer::Text,
        );
    }
}

pub fn page_items(ctx: &Ctx, pi: usize, lang: &str) -> Vec<Item> {
    page_items_opt(ctx, pi, lang, true)
}

pub fn page_items_opt(ctx: &Ctx, pi: usize, lang: &str, full: bool) -> Vec<Item> {
    let mut o = Out(Vec::with_capacity(512));
    let page = &ctx.p.pages[pi];
    frame(&mut o);
    title_block(&mut o, ctx, pi, lang);
    if full {
        for g in &page.graphics {
            graphic_items(&mut o, g);
        }
    }
    if page.kind == PageType::Revisions {
        revisions::table_items(&mut o, &ctx.p.revisions, lang);
        return o.0;
    }
    if page.kind == PageType::Terminal {
        terminal_table(&mut o, ctx, pi, lang);
        return o.0;
    }
    content(&mut o, ctx, pi, page, full);
    o.0
}

fn content(o: &mut Out, ctx: &Ctx, pi: usize, page: &Page, full: bool) {
    let mut cable_seen: Vec<&str> = vec![];
    for (si, s) in page.symbols.iter().enumerate() {
        let Some(d) = ctx.defs[pi][si] else {
            o.rect(s.x - 5.0, s.y - 5.0, 10.0, 10.0, Layer::Symbols);
            o.text(s.x, s.y + 1.0, 2.0, "?", Align::C, Layer::Symbols);
            continue;
        };
        if full {
            symbol_items(o, s, d);
        }
        pin_texts(o, s, d);
        let info = &ctx.info[pi][si];
        let (lx, ly) = d.label.map(|l| (l[0], l[1])).unwrap_or((4.0, 0.0));
        let (rx, ry) = match d.role {
            Role::Link => (
                3.0,
                if geom::norm_rot(s.rot) == 180 {
                    -4.0
                } else {
                    5.5
                },
            ),
            Role::Potential => (lx, ly),
            _ => rotate(lx, ly, s.rot),
        };
        let (x, mut y) = (s.x + rx, s.y + ry);
        let al = if d.role == Role::Potential && lx == 0.0 {
            Align::C
        } else {
            Align::L
        };
        let th = if d.role == Role::Terminal { 1.8 } else { 2.5 };
        if !info.tag.is_empty() {
            o.text(x, y, th, info.tag.clone(), al, Layer::Text);
            y += th + 0.7;
        }
        for r in &info.refs {
            o.text(x, y, 2.0, r.text.clone(), al, Layer::Xref);
            y += 2.8;
        }
        if !info.mirror.is_empty() {
            y += 0.5;
            for m in &info.mirror {
                o.text(
                    x,
                    y,
                    1.8,
                    format!("{} {}", m.pins, m.at.text),
                    Align::L,
                    Layer::Xref,
                );
                y += 2.5;
            }
        }
    }
    for (wi, w) in page.wires.iter().enumerate() {
        let Some(pts) = &ctx.wire_pts[pi][wi] else {
            continue;
        };
        if full {
            for seg in pts.windows(2) {
                o.line(seg[0].0, seg[0].1, seg[1].0, seg[1].1, Layer::Wires);
            }
        }
        let (x, y, vertical) = geom::label_point(pts);
        if let Some(n) = w.number.as_deref().filter(|n| !n.is_empty()) {
            if vertical {
                o.text(x + 1.0, y - 0.8, 2.0, n, Align::L, Layer::Text);
            } else {
                o.text(x, y - 1.0, 2.0, n, Align::C, Layer::Text);
            }
        }
        if let Some(cr) = &w.core {
            let tag = ctx
                .p
                .cable(&cr.cable)
                .map(|c| c.tag.full())
                .unwrap_or_else(|| "?".into());
            let ly = y + 4.0;
            o.line(x - 1.5, ly + 1.5, x + 1.5, ly - 1.5, Layer::Cables);
            o.text(
                x + 1.0,
                ly + 3.0,
                1.8,
                cr.core.clone(),
                Align::L,
                Layer::Cables,
            );
            if !cable_seen.contains(&cr.cable.as_str()) {
                cable_seen.push(cr.cable.as_str());
                o.text(x - 2.0, ly + 0.8, 2.0, tag, Align::R, Layer::Cables);
            }
        }
        if !full {
            continue;
        }
        for (k, e) in [&w.a, &w.b].into_iter().enumerate() {
            if let crate::model::End::Free { .. } = e {
                let p = if k == 0 { pts[0] } else { pts[pts.len() - 1] };
                o.0.push(Item::Circle {
                    cx: p.0,
                    cy: p.1,
                    r: 0.6,
                    layer: Layer::Wires,
                    fill: false,
                });
            }
        }
    }
}

pub fn tr(lang: &str, en: &'static str, de: &'static str) -> &'static str {
    if lang == "de" {
        de
    } else {
        en
    }
}
