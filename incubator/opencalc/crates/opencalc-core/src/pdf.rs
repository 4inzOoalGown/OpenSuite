use crate::calc::{evaluate, Outcome, Request};
use crate::project::{Comparison, Entry, Project};
use crate::study::{self, CmpRow};
use crate::text::{tr, trf};
use crate::{calcs, date, Lang};
use allsorts::binary::read::ReadScope;
use allsorts::font_data::FontData;
use allsorts::subset::{subset, CmapTarget, SubsetProfile};
use printpdf::{
    Color, Greyscale, Line, LinePoint, Mm, Op, ParsedFont, PdfDocument, PdfFontHandle, PdfPage,
    PdfSaveOptions, Point, Pt, TextItem,
};
use std::collections::BTreeSet;
use std::sync::OnceLock;

static REGULAR: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");
static BOLD: &[u8] = include_bytes!("../fonts/DejaVuSans-Bold.ttf");

const PAGE_W: f32 = 210.0;
const PAGE_H: f32 = 297.0;
const ML: f32 = 20.0;
const MR: f32 = 20.0;
const TOP: f32 = 24.0;
const BOTTOM: f32 = 264.0;
const PT_MM: f32 = 0.352_778;
const SUB: f32 = 0.7;

fn font(bold: bool) -> &'static ParsedFont {
    static R: OnceLock<ParsedFont> = OnceLock::new();
    static B: OnceLock<ParsedFont> = OnceLock::new();
    let (cell, bytes) = if bold { (&B, BOLD) } else { (&R, REGULAR) };
    cell.get_or_init(|| ParsedFont::from_bytes(bytes, 0, &mut Vec::new()).expect("embedded font"))
}

pub fn has_glyph(c: char) -> bool {
    font(false)
        .lookup_glyph_index(c as u32)
        .is_some_and(|g| g != 0)
        && font(true)
            .lookup_glyph_index(c as u32)
            .is_some_and(|g| g != 0)
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\t' => ' ',
            c if c.is_control() => ' ',
            c if has_glyph(c) => c,
            _ => '?',
        })
        .collect()
}

fn text_width(s: &str, size: f32, bold: bool) -> f32 {
    let f = font(bold);
    let units: u32 = s
        .chars()
        .map(|c| {
            let g = f
                .lookup_glyph_index(c as u32)
                .or_else(|| f.lookup_glyph_index('?' as u32))
                .unwrap_or(0);
            f.get_glyph_width(g).unwrap_or(0) as u32
        })
        .sum();
    units as f32 / f.units_per_em as f32 * size * PT_MM
}

#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub text: String,
    pub sub: bool,
}

pub fn segments(s: &str, markup: bool) -> Vec<Seg> {
    if !markup {
        return vec![Seg {
            text: s.to_string(),
            sub: false,
        }];
    }
    let mut out: Vec<Seg> = vec![];
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' && chars.peek().is_some_and(|n| n.is_alphanumeric()) {
            if !cur.is_empty() {
                out.push(Seg {
                    text: std::mem::take(&mut cur),
                    sub: false,
                });
            }
            let mut sub = String::new();
            while let Some(&n) = chars.peek() {
                if n.is_alphanumeric() {
                    sub.push(n);
                    chars.next();
                } else {
                    break;
                }
            }
            out.push(Seg {
                text: sub,
                sub: true,
            });
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(Seg {
            text: cur,
            sub: false,
        });
    }
    out
}

pub fn plain(s: &str) -> String {
    segments(s, true).into_iter().map(|s| s.text).collect()
}

fn segs_width(segs: &[Seg], size: f32, bold: bool) -> f32 {
    segs.iter()
        .map(|s| text_width(&s.text, if s.sub { size * SUB } else { size }, bold))
        .sum()
}

enum Item {
    Text {
        x: f32,
        y: f32,
        size: f32,
        bold: bool,
        gray: f32,
        text: String,
    },
    Rule {
        x1: f32,
        x2: f32,
        y: f32,
        w: f32,
        gray: f32,
    },
}

struct Style {
    size: f32,
    bold: bool,
    gray: f32,
    markup: bool,
}

const BODY: Style = Style {
    size: 9.5,
    bold: false,
    gray: 0.0,
    markup: false,
};
const MATH: Style = Style {
    size: 9.5,
    bold: false,
    gray: 0.0,
    markup: true,
};
const SMALL: Style = Style {
    size: 8.0,
    bold: false,
    gray: 0.35,
    markup: false,
};
const H1: Style = Style {
    size: 15.0,
    bold: true,
    gray: 0.0,
    markup: false,
};
const H2: Style = Style {
    size: 11.0,
    bold: true,
    gray: 0.0,
    markup: false,
};

struct Layout {
    pages: Vec<Vec<Item>>,
    y: f32,
    cont: Option<String>,
}

fn lead(size: f32) -> f32 {
    size * 1.38 * PT_MM
}

impl Layout {
    fn new() -> Layout {
        Layout {
            pages: vec![vec![]],
            y: TOP,
            cont: None,
        }
    }

    fn page(&mut self) {
        self.pages.push(vec![]);
        self.y = TOP;
    }

    fn need(&mut self, h: f32) {
        if self.y + h > BOTTOM && self.y > TOP + 0.1 {
            self.page();
            self.continued();
        }
    }

    fn continued(&mut self) {
        let Some(title) = self.cont.clone() else {
            return;
        };
        for l in Self::lines(&title, CONTENT_W, &H2) {
            let y = self.y + H2.size * PT_MM;
            self.draw_line(&l, ML, y, &H2);
            self.y += lead(H2.size);
        }
        self.y += 0.3;
        self.rule(0.75);
        self.gap(1.0);
    }

    fn push(&mut self, it: Item) {
        self.pages.last_mut().expect("page").push(it);
    }

    fn lines(text: &str, w: f32, st: &Style) -> Vec<Vec<Seg>> {
        let mut out = vec![];
        for para in sanitize_keep_newlines(text).split('\n') {
            let mut line: Vec<Seg> = vec![];
            let mut lw = 0.0;
            let space = text_width(" ", st.size, st.bold);
            for word in para.split(' ') {
                let segs = segments(word, st.markup);
                let ww = segs_width(&segs, st.size, st.bold);
                if !line.is_empty() && lw + space + ww > w {
                    out.push(std::mem::take(&mut line));
                    lw = 0.0;
                }
                if !line.is_empty() {
                    line.push(Seg {
                        text: " ".into(),
                        sub: false,
                    });
                    lw += space;
                }
                if ww > w && !st.markup {
                    let mut chunk = String::new();
                    for c in word.chars() {
                        let t = format!("{chunk}{c}");
                        if lw + text_width(&t, st.size, st.bold) > w && !chunk.is_empty() {
                            line.push(Seg {
                                text: std::mem::take(&mut chunk),
                                sub: false,
                            });
                            out.push(std::mem::take(&mut line));
                            lw = 0.0;
                        }
                        chunk.push(c);
                    }
                    lw += text_width(&chunk, st.size, st.bold);
                    line.push(Seg {
                        text: chunk,
                        sub: false,
                    });
                } else {
                    line.extend(segs);
                    lw += ww;
                }
            }
            out.push(line);
        }
        out
    }

    fn draw_line(&mut self, segs: &[Seg], x: f32, y: f32, st: &Style) {
        let mut cx = x;
        for s in segs {
            let size = if s.sub { st.size * SUB } else { st.size };
            let dy = if s.sub { st.size * 0.22 * PT_MM } else { 0.0 };
            if !s.text.trim().is_empty() {
                self.push(Item::Text {
                    x: cx,
                    y: y + dy,
                    size,
                    bold: st.bold,
                    gray: st.gray,
                    text: s.text.clone(),
                });
            }
            cx += text_width(&s.text, size, st.bold);
        }
    }

    fn block(&mut self, text: &str, x: f32, w: f32, st: &Style) -> f32 {
        let lines = Self::lines(text, w, st);
        let h = lines.len() as f32 * lead(st.size);
        self.need(h.min(lead(st.size) * 3.0));
        for l in lines {
            self.need(lead(st.size));
            let y = self.y + st.size * PT_MM;
            self.draw_line(&l, x, y, st);
            self.y += lead(st.size);
        }
        h
    }

    fn row(&mut self, cells: &[(&str, f32, f32, &Style)]) {
        let laid: Vec<Vec<Vec<Seg>>> = cells
            .iter()
            .map(|(t, _, w, st)| Self::lines(t, *w, st))
            .collect();
        let h = cells
            .iter()
            .zip(&laid)
            .map(|((_, _, _, st), l)| l.len() as f32 * lead(st.size))
            .fold(0.0, f32::max);
        self.need(h);
        let top = self.y;
        for ((_, x, _, st), lines) in cells.iter().zip(laid) {
            let mut y = top;
            for l in lines {
                self.draw_line(&l, *x, y + st.size * PT_MM, st);
                y += lead(st.size);
            }
        }
        self.y = top + h + 0.8;
    }

    fn rule(&mut self, gray: f32) {
        let y = self.y;
        self.push(Item::Rule {
            x1: ML,
            x2: PAGE_W - MR,
            y,
            w: 0.4,
            gray,
        });
        self.y += 1.5;
    }

    fn gap(&mut self, mm: f32) {
        self.y += mm;
    }

    fn heading(&mut self, text: &str) {
        self.need(14.0);
        self.gap(2.5);
        self.block(text, ML, PAGE_W - ML - MR, &H2);
        self.y += 0.3;
        self.rule(0.75);
    }
}

fn sanitize_keep_newlines(s: &str) -> String {
    s.split('\n')
        .map(|l| sanitize(l.trim_end_matches('\r')))
        .collect::<Vec<_>>()
        .join("\n")
}

const CONTENT_W: f32 = PAGE_W - ML - MR;

fn outcome(e: &Entry, lang: Lang, digits: u32) -> Option<Outcome> {
    let def = calcs::find(&e.calc)?;
    let req = Request {
        calc: e.calc.clone(),
        mode: e.mode.clone(),
        inputs: e.inputs.clone(),
    };
    Some(evaluate(def, &req, lang, digits))
}

fn continued(lang: Lang, name: &str) -> String {
    trf(lang, "pdf.continued", &[("name", name.to_string())])
}

fn render_entry(l: &mut Layout, e: &Entry, lang: Lang, digits: u32) {
    l.cont = None;
    l.block(&e.name, ML, CONTENT_W, &H1);
    l.cont = Some(continued(lang, &e.name));
    let Some(o) = outcome(e, lang, digits) else {
        l.block(
            &format!("unknown calculation {}", e.calc),
            ML,
            CONTENT_W,
            &BODY,
        );
        return;
    };
    let mut sub = o.title.clone();
    if !o.mode_label.is_empty() {
        sub = format!("{sub} · {}: {}", tr(lang, "pdf.variant"), o.mode_label);
    }
    l.block(&sub, ML, CONTENT_W, &SMALL);
    l.gap(1.0);
    if !o.ok {
        l.heading(tr(lang, "sec.given"));
        l.block(tr(lang, "pdf.errors"), ML, CONTENT_W, &BODY);
        for er in &o.errors {
            l.block(
                &format!("• {}", er.message),
                ML + 4.0,
                CONTENT_W - 4.0,
                &BODY,
            );
        }
    } else {
        render_outcome(l, &o, lang);
    }
    if !e.notes.trim().is_empty() {
        l.heading(tr(lang, "sec.notes"));
        l.block(&e.notes, ML, CONTENT_W, &BODY);
    }
}

fn render_outcome(l: &mut Layout, o: &Outcome, lang: Lang) {
    let c1 = ML;
    let c2 = ML + 24.0;
    let c3 = ML + 104.0;
    l.heading(tr(lang, "sec.given"));
    l.row(&[
        (tr(lang, "col.symbol"), c1, 22.0, &SMALL),
        (tr(lang, "col.quantity"), c2, 78.0, &SMALL),
        (tr(lang, "col.value"), c3, CONTENT_W - 104.0, &SMALL),
    ]);
    for g in &o.given {
        let value = match &g.note {
            Some(n) => format!("{}\n{n}", g.text),
            None => g.text.clone(),
        };
        l.row(&[
            (&g.sym, c1, 22.0, &MATH),
            (&g.label, c2, 78.0, &BODY),
            (&value, c3, CONTENT_W - 104.0, &BODY),
        ]);
    }
    l.heading(tr(lang, "sec.wanted"));
    for w in &o.wanted {
        l.row(&[
            (&w.sym, c1, 22.0, &MATH),
            (&w.label, c2, CONTENT_W - 24.0, &BODY),
        ]);
    }
    if !o.conversions.is_empty() {
        l.heading(tr(lang, "sec.conversions"));
        for c in &o.conversions {
            l.block(c, ML, CONTENT_W, &MATH);
        }
    }
    l.heading(tr(lang, "sec.steps"));
    let lx = ML + 5.0;
    let ex = ML + 30.0;
    let ew = PAGE_W - MR - ex;
    for (i, s) in o.steps.iter().enumerate() {
        l.need(lead(H2.size) + 3.0 * lead(MATH.size));
        l.gap(1.0);
        let title = format!("{}. {}", i + 1, s.label);
        l.block(
            &title,
            ML,
            CONTENT_W,
            &Style {
                size: 9.5,
                bold: true,
                gray: 0.0,
                markup: false,
            },
        );
        for (k, t) in [
            ("step.formula", &s.formula),
            ("step.substituted", &s.substituted),
            ("step.result", &s.result),
        ] {
            l.row(&[(tr(lang, k), lx, ex - lx - 2.0, &SMALL), (t, ex, ew, &MATH)]);
        }
    }
    l.heading(tr(lang, "sec.results"));
    let bold_math = Style {
        size: 10.0,
        bold: true,
        gray: 0.0,
        markup: true,
    };
    for r in &o.results {
        let value = format!("{} {} {}", r.sym, r.sign, r.text);
        l.row(&[
            (&r.label, c1, 62.0, &BODY),
            (&value, ML + 64.0, 54.0, &bold_math),
            (&r.precision, ML + 120.0, CONTENT_W - 120.0, &SMALL),
        ]);
    }
    l.block(&o.precision_note, ML, CONTENT_W, &SMALL);
    l.heading(tr(lang, "sec.assumptions"));
    for a in &o.assumptions {
        l.row(&[("•", ML, 4.0, &BODY), (a, ML + 4.0, CONTENT_W - 4.0, &BODY)]);
    }
}

const CMP_COLUMNS: usize = 4;
const BOLD_BODY: Style = Style {
    size: 9.5,
    bold: true,
    gray: 0.0,
    markup: false,
};

fn render_comparison(l: &mut Layout, c: &Comparison, lang: Lang, digits: u32) {
    l.cont = None;
    l.block(&c.name, ML, CONTENT_W, &H1);
    l.cont = Some(continued(lang, &c.name));
    let Some(def) = calcs::find(&c.calc) else {
        let m = format!("unknown calculation {}", c.calc);
        l.block(&m, ML, CONTENT_W, &BODY);
        return;
    };
    let r = match study::compare(def, &c.mode, &c.variants, lang, digits) {
        Ok(r) => r,
        Err(e) => {
            l.block(&e, ML, CONTENT_W, &BODY);
            return;
        }
    };
    let mut sub = format!("{} · {}", tr(lang, "cmp.title"), r.title);
    if !r.mode_label.is_empty() {
        sub = format!("{sub} · {}", r.mode_label);
    }
    l.block(&sub, ML, CONTENT_W, &SMALL);
    l.gap(1.0);
    let n = r.variants.len();
    let mut start = 1;
    while start < n {
        let end = (start + CMP_COLUMNS - 1).min(n);
        let cols: Vec<usize> = std::iter::once(0).chain(start..end).collect();
        comparison_table(l, &r, &cols, lang);
        start = end;
    }
    l.gap(1.0);
    l.block(&r.note, ML, CONTENT_W, &SMALL);
    l.block(&r.precision_note, ML, CONTENT_W, &SMALL);
    for v in r.variants.iter().filter(|v| !v.ok) {
        l.gap(1.0);
        let head = trf(lang, "cmp.invalid", &[("name", v.name.clone())]);
        l.block(&head, ML, CONTENT_W, &BODY);
        for e in &v.errors {
            let m = format!("• {}", e.message);
            l.block(&m, ML + 4.0, CONTENT_W - 4.0, &BODY);
        }
    }
    if !r.formulas.is_empty() {
        l.heading(tr(lang, "cmp.formulas"));
        for f in &r.formulas {
            l.block(f, ML, CONTENT_W, &MATH);
        }
    }
    if !r.assumptions.is_empty() {
        l.heading(tr(lang, "sec.assumptions"));
        for a in &r.assumptions {
            l.row(&[("•", ML, 4.0, &BODY), (a, ML + 4.0, CONTENT_W - 4.0, &BODY)]);
        }
    }
    if !c.notes.trim().is_empty() {
        l.heading(tr(lang, "sec.notes"));
        l.block(&c.notes, ML, CONTENT_W, &BODY);
    }
}

fn comparison_table(l: &mut Layout, r: &study::Compared, cols: &[usize], lang: Lang) {
    let x0 = ML + 56.0;
    let w = (CONTENT_W - 56.0) / cols.len() as f32;
    let head = Style {
        size: 8.5,
        bold: true,
        gray: 0.0,
        markup: false,
    };
    let names: Vec<String> = cols
        .iter()
        .map(|i| {
            let name = r.variants[*i].name.clone();
            if *i == 0 {
                trf(lang, "cmp.reference", &[("name", name)])
            } else {
                name
            }
        })
        .collect();
    let draw = |l: &mut Layout, row: &CmpRow| {
        let texts: Vec<(String, bool)> = cols
            .iter()
            .map(|i| match &row.cells[*i] {
                None => ("–".to_string(), false),
                Some(c) => {
                    let mut t = c.text.clone();
                    if !c.diff.is_empty() {
                        t = format!("{t}\n{}", c.diff);
                    }
                    if !c.percent.is_empty() {
                        t = format!("{t} ({})", c.percent);
                    }
                    (t, c.differs)
                }
            })
            .collect();
        let mut cells: Vec<(&str, f32, f32, &Style)> = vec![
            (&row.sym, ML, 12.0, &MATH),
            (&row.label, ML + 13.0, 41.0, &SMALL),
        ];
        for (k, (t, differs)) in texts.iter().enumerate() {
            let st = if *differs { &BOLD_BODY } else { &BODY };
            cells.push((t, x0 + w * k as f32, w - 2.0, st));
        }
        l.row(&cells);
    };
    for (title, rows) in [("sec.given", &r.inputs), ("sec.results", &r.results)] {
        if rows.is_empty() {
            continue;
        }
        l.heading(tr(lang, title));
        let cells: Vec<(&str, f32, f32, &Style)> = names
            .iter()
            .enumerate()
            .map(|(k, n)| (n.as_str(), x0 + w * k as f32, w - 2.0, &head))
            .collect();
        l.row(&cells);
        for row in rows {
            draw(l, row);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Scope<'a> {
    Project,
    Entry(&'a str),
    Comparison(&'a str),
}

pub struct Rendered {
    pub bytes: Vec<u8>,
    pub pages: usize,
}

pub fn render(
    p: &Project,
    only: Scope,
    lang: Lang,
    digits: u32,
    today: u64,
) -> Result<Rendered, String> {
    let mut l = Layout::new();
    let entries: Vec<&Entry> = match only {
        Scope::Entry(id) => vec![p
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| format!("calculation {id} not found"))?],
        Scope::Comparison(_) => vec![],
        Scope::Project => p.entries.iter().collect(),
    };
    let comparisons: Vec<&Comparison> = match only {
        Scope::Entry(_) => vec![],
        Scope::Comparison(id) => vec![p
            .comparisons
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("comparison {id} not found"))?],
        Scope::Project => p.comparisons.iter().collect(),
    };
    let whole = matches!(only, Scope::Project);
    if whole {
        l.block(
            &format!("{}: {}", tr(lang, "pdf.project"), p.name),
            ML,
            CONTENT_W,
            &H1,
        );
        l.block(
            &format!("{}: {}", tr(lang, "pdf.created"), date(today, lang)),
            ML,
            CONTENT_W,
            &SMALL,
        );
        if !p.notes.trim().is_empty() {
            l.heading(tr(lang, "sec.notes"));
            l.block(&p.notes, ML, CONTENT_W, &BODY);
        }
        l.heading(tr(lang, "pdf.contents"));
        l.cont = Some(continued(lang, tr(lang, "pdf.contents")));
        if entries.is_empty() && comparisons.is_empty() {
            l.block(tr(lang, "pdf.empty"), ML, CONTENT_W, &BODY);
        }
        for (i, e) in entries.iter().enumerate() {
            let title = calcs::find(&e.calc)
                .map(|c| tr(lang, &format!("calc.{}", c.id)))
                .unwrap_or("?");
            l.row(&[
                (&format!("{}.", i + 1), ML, 8.0, &BODY),
                (&e.name, ML + 8.0, 90.0, &BODY),
                (title, ML + 100.0, CONTENT_W - 100.0, &SMALL),
            ]);
        }
        for (i, c) in comparisons.iter().enumerate() {
            let title = calcs::find(&c.calc)
                .map(|d| tr(lang, &format!("calc.{}", d.id)))
                .unwrap_or("?");
            l.row(&[
                (&format!("{}.", entries.len() + i + 1), ML, 8.0, &BODY),
                (&c.name, ML + 8.0, 90.0, &BODY),
                (
                    &format!("{}: {title}", tr(lang, "cmp.title")),
                    ML + 100.0,
                    CONTENT_W - 100.0,
                    &SMALL,
                ),
            ]);
        }
    }
    for (i, e) in entries.iter().enumerate() {
        l.cont = None;
        if whole || i > 0 {
            l.page();
        }
        render_entry(&mut l, e, lang, digits);
    }
    for c in &comparisons {
        l.cont = None;
        if whole {
            l.page();
        }
        render_comparison(&mut l, c, lang, digits);
    }
    l.cont = None;
    let total = l.pages.len();
    let header = format!("OpenCalc · {}", p.name);
    let day = date(today, lang);
    for (i, page) in l.pages.iter_mut().enumerate() {
        let hs = 7.5;
        page.push(Item::Text {
            x: ML,
            y: 13.0,
            size: hs,
            bold: false,
            gray: 0.35,
            text: sanitize(&header),
        });
        let dw = text_width(&day, hs, false);
        page.push(Item::Text {
            x: PAGE_W - MR - dw,
            y: 13.0,
            size: hs,
            bold: false,
            gray: 0.35,
            text: day.clone(),
        });
        page.push(Item::Rule {
            x1: ML,
            x2: PAGE_W - MR,
            y: 15.0,
            w: 0.3,
            gray: 0.7,
        });
        page.push(Item::Rule {
            x1: ML,
            x2: PAGE_W - MR,
            y: 268.0,
            w: 0.3,
            gray: 0.7,
        });
        let fs = Style {
            size: 6.8,
            bold: false,
            gray: 0.35,
            markup: false,
        };
        let pn = trf(
            lang,
            "pdf.page",
            &[("n", (i + 1).to_string()), ("m", total.to_string())],
        );
        let pw = text_width(&pn, fs.size, false);
        let mut y = 271.0 + fs.size * PT_MM;
        let mut tmp = Layout {
            pages: vec![vec![]],
            y: 0.0,
            cont: None,
        };
        for line in Layout::lines(tr(lang, "disclaimer"), CONTENT_W - pw - 6.0, &fs) {
            tmp.draw_line(&line, ML, y, &fs);
            y += lead(fs.size);
        }
        page.append(&mut tmp.pages[0]);
        page.push(Item::Text {
            x: PAGE_W - MR - pw,
            y: 271.0 + fs.size * PT_MM,
            size: fs.size,
            bold: false,
            gray: 0.35,
            text: pn,
        });
    }
    build(&l.pages, &format!("OpenCalc – {}", p.name)).map(|bytes| Rendered {
        bytes,
        pages: total,
    })
}

fn subset_font(bold: bool, chars: &BTreeSet<char>) -> Result<ParsedFont, String> {
    let full = font(bold);
    let mut ids: Vec<u16> = chars
        .iter()
        .filter_map(|c| full.lookup_glyph_index(*c as u32))
        .collect();
    ids.push(0);
    ids.sort_unstable();
    ids.dedup();
    let bytes = if bold { BOLD } else { REGULAR };
    let data = ReadScope::new(bytes)
        .read::<FontData>()
        .map_err(|e| e.to_string())?;
    let prov = data.table_provider(0).map_err(|e| e.to_string())?;
    let sub = subset(&prov, &ids, &SubsetProfile::Minimal, CmapTarget::Unicode)
        .map_err(|e| e.to_string())?;
    ParsedFont::from_bytes(&sub, 0, &mut Vec::new())
        .ok_or_else(|| "font subset could not be parsed".to_string())
}

fn pt(x: f32, y: f32) -> Point {
    Point {
        x: Pt::from(Mm(x)),
        y: Pt::from(Mm(PAGE_H - y)),
    }
}

fn gray(v: f32) -> Color {
    Color::Greyscale(Greyscale {
        percent: v,
        icc_profile: None,
    })
}

fn build(pages: &[Vec<Item>], title: &str) -> Result<Vec<u8>, String> {
    let mut used = [BTreeSet::new(), BTreeSet::new()];
    for p in pages {
        for it in p {
            if let Item::Text { bold, text, .. } = it {
                used[*bold as usize].extend(text.chars());
            }
        }
    }
    let mut doc = PdfDocument::new(title);
    doc.metadata.info.creator = "OpenCalc".into();
    doc.metadata.info.producer = "OpenCalc (printpdf)".into();
    let regular = doc.add_font(&subset_font(false, &used[0])?);
    let bold = doc.add_font(&subset_font(true, &used[1])?);
    let mut out = vec![];
    for p in pages {
        let mut ops = vec![];
        for it in p {
            match it {
                Item::Text {
                    x,
                    y,
                    size,
                    bold: b,
                    gray: g,
                    text,
                } => {
                    ops.push(Op::StartTextSection);
                    ops.push(Op::SetFont {
                        font: PdfFontHandle::External(if *b {
                            bold.clone()
                        } else {
                            regular.clone()
                        }),
                        size: Pt(*size),
                    });
                    ops.push(Op::SetFillColor { col: gray(*g) });
                    ops.push(Op::SetTextCursor { pos: pt(*x, *y) });
                    ops.push(Op::ShowText {
                        items: vec![TextItem::Text(text.clone())],
                    });
                    ops.push(Op::EndTextSection);
                }
                Item::Rule {
                    x1,
                    x2,
                    y,
                    w,
                    gray: g,
                } => {
                    ops.push(Op::SetOutlineColor { col: gray(*g) });
                    ops.push(Op::SetOutlineThickness { pt: Pt(*w) });
                    ops.push(Op::DrawLine {
                        line: Line {
                            points: vec![
                                LinePoint {
                                    p: pt(*x1, *y),
                                    bezier: false,
                                },
                                LinePoint {
                                    p: pt(*x2, *y),
                                    bezier: false,
                                },
                            ],
                            is_closed: false,
                        },
                    });
                }
            }
        }
        out.push(PdfPage::new(Mm(PAGE_W), Mm(PAGE_H), ops));
    }
    let mut warnings = vec![];
    Ok(doc
        .with_pages(out)
        .save(&PdfSaveOptions::default(), &mut warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscript_markup() {
        assert_eq!(
            segments("U_ph = U / √3", true),
            vec![
                Seg {
                    text: "U".into(),
                    sub: false
                },
                Seg {
                    text: "ph".into(),
                    sub: true
                },
                Seg {
                    text: " = U / √3".into(),
                    sub: false
                }
            ]
        );
        assert_eq!(plain("cos φ_1 · I_k3"), "cos φ1 · Ik3");
        assert_eq!(segments("a_b", false).len(), 1);
    }

    #[test]
    fn every_core_text_has_glyphs_in_the_embedded_font() {
        for (k, v) in crate::text::EN.iter().chain(crate::text::DE.iter()) {
            for c in v.chars() {
                assert!(has_glyph(c) || c == ' ', "{k}: {c:?} U+{:04X}", c as u32);
            }
        }
        for c in "0123456789.’,−·√²³⁰¹²³⁴⁵⁶⁷⁸⁹⁻≈πωφθρασΩµ°′ΔY".chars()
        {
            assert!(has_glyph(c), "{c:?}");
        }
        for calc in calcs::CALCS {
            for i in calc.inputs {
                for c in i
                    .sym
                    .chars()
                    .chain(i.dim.units().iter().flat_map(|u| u.sym.chars()))
                {
                    assert!(has_glyph(c) || c == ' ', "{c:?}");
                }
            }
        }
    }
}
