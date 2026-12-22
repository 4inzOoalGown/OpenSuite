use crate::analysis::{loc, Ctx};
use crate::blocks::{graphic_box, symbol_box};
use crate::geom::{self, FRAME_X0, FRAME_X1, FRAME_Y0, FRAME_Y1, RULER_H, TITLE_H};
use crate::library::{library, Role};
use crate::model::*;
use crate::render::{tr, Align, Item, Layer, Out};
use crate::reports::natural;
use crate::text::text_width;
use crate::{render, Error, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const MAX_REVISIONS: usize = 200;
pub const MAX_INDEX: usize = 10;
pub const MAX_NAME: usize = 60;
pub const MAX_NOTE: usize = 500;
const MAX_CELL: usize = 600;

fn hash_bytes(h: &mut u64, b: &[u8]) {
    for x in b {
        *h ^= *x as u64;
        *h = h.wrapping_mul(0x0100_0000_01b3);
    }
}

fn hash_value(h: &mut u64, v: &Value) {
    match v {
        Value::Null => hash_bytes(h, b"n;"),
        Value::Bool(b) => hash_bytes(h, if *b { b"t;" } else { b"f;" }),
        Value::Number(n) => hash_bytes(h, format!("{:.6};", n.as_f64().unwrap_or(0.0)).as_bytes()),
        Value::String(s) => {
            hash_bytes(h, format!("s{}:", s.len()).as_bytes());
            hash_bytes(h, s.as_bytes());
        }
        Value::Array(a) => {
            hash_bytes(h, b"[");
            a.iter().for_each(|x| hash_value(h, x));
            hash_bytes(h, b"]");
        }
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            hash_bytes(h, b"{");
            for k in keys {
                hash_bytes(h, format!("k{}:{k}", k.len()).as_bytes());
                hash_value(h, &o[k]);
            }
            hash_bytes(h, b"}");
        }
    }
}

pub fn checksum(r: &Revision) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325;
    hash_value(&mut h, &json!([r.index, r.date, r.name, r.note, r.state]));
    format!("{h:016x}")
}

pub fn altered(p: &Project) -> Vec<String> {
    p.revisions
        .iter()
        .filter(|r| !r.stripped && checksum(r) != r.checksum)
        .map(|r| r.index.clone())
        .collect()
}

pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        b[r.clone()]
            .iter()
            .all(|c| c.is_ascii_digit())
            .then(|| s[r].parse().ok())
            .flatten()
    };
    let (Some(y), Some(m), Some(d)) = (digits(0..4), digits(5..7), digits(8..10)) else {
        return false;
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    y >= 1900 && (1..=days).contains(&d)
}

pub fn date_text(s: &str, lang: &str) -> String {
    if !valid_date(s) {
        return s.to_string();
    }
    let sep = if lang == "de" { "." } else { "/" };
    format!("{}{sep}{}{sep}{}", &s[8..10], &s[5..7], &s[0..4])
}

pub fn freeze(p: &Project, index: &str, date: &str, name: &str, note: &str) -> Result<Revision> {
    let (index, name, note) = (index.trim(), name.trim(), note.trim());
    let plain = |s: &str, max: usize| s.chars().count() <= max && !s.chars().any(char::is_control);
    if index.is_empty() {
        return Err(Error::required("index"));
    }
    if !plain(index, MAX_INDEX) {
        return Err(Error::invalid("index", "revision index"));
    }
    if !valid_date(date) {
        return Err(Error::invalid("date", "revision date"));
    }
    if !plain(name, MAX_NAME) {
        return Err(Error::invalid("name", "revision name"));
    }
    if note.chars().count() > MAX_NOTE {
        return Err(Error::invalid("note", "revision note"));
    }
    if p.revisions.len() >= MAX_REVISIONS {
        return Err(Error::new("too_many_revisions", "too many frozen states")
            .with("max", MAX_REVISIONS as u64));
    }
    if p.revisions
        .iter()
        .any(|r| r.index.to_lowercase() == index.to_lowercase())
    {
        return Err(
            Error::new("revision_exists", format!("state {index} exists")).with("index", index),
        );
    }
    let mut n = 1;
    while p.revisions.iter().any(|r| r.id == format!("r{n}")) {
        n += 1;
    }
    let mut state = Project {
        revisions: vec![],
        ..p.clone()
    };
    if let Some(f) = state.fields.iter_mut().find(|f| f.key == "revision") {
        f.value = index.into();
    }
    state.version = state.needed_version();
    let mut r = Revision {
        id: format!("r{n}"),
        index: index.into(),
        date: date.into(),
        name: name.into(),
        note: note.into(),
        checksum: String::new(),
        stripped: false,
        state: Some(Box::new(state)),
    };
    r.checksum = checksum(&r);
    Ok(r)
}

fn wrap(s: &str, w: f64, h: f64) -> Vec<String> {
    let s: String = s.chars().take(MAX_CELL).collect();
    let mut out = vec![];
    for para in s.lines() {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let next = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            if text_width(&next, h) <= w {
                cur = next;
                continue;
            }
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            for c in word.chars() {
                if !cur.is_empty() && text_width(&format!("{cur}{c}"), h) > w {
                    out.push(std::mem::take(&mut cur));
                }
                cur.push(c);
            }
        }
        out.push(cur);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

const TEXT_H: f64 = 2.2;
const LINE_H: f64 = 3.8;
const HEAD_H: f64 = 6.0;

struct Row {
    cells: Vec<Vec<String>>,
    layer: Layer,
}

impl Row {
    fn new(cells: &[String], widths: &[f64], layer: Layer) -> Row {
        Row {
            cells: cells
                .iter()
                .zip(widths)
                .map(|(c, w)| wrap(c, w - 2.0, TEXT_H))
                .collect(),
            layer,
        }
    }
    fn height(&self) -> f64 {
        let n = self.cells.iter().map(|c| c.len()).max().unwrap_or(1);
        n as f64 * LINE_H + 2.2
    }
}

fn draw_head(o: &mut Out, x0: f64, y: f64, heads: &[&str], widths: &[f64]) {
    o.rect(x0, y, widths.iter().sum(), HEAD_H, Layer::Text);
    let mut x = x0;
    for (t, w) in heads.iter().zip(widths) {
        if x > x0 {
            o.line(x, y, x, y + HEAD_H, Layer::Text);
        }
        o.text(x + 1.0, y + 4.2, 2.0, *t, Align::L, Layer::Text);
        x += w;
    }
}

fn draw_row(o: &mut Out, x0: f64, y: f64, row: &Row, widths: &[f64]) {
    let h = row.height();
    o.rect(x0, y, widths.iter().sum(), h, Layer::Text);
    let mut x = x0;
    for (i, (lines, w)) in row.cells.iter().zip(widths).enumerate() {
        if x > x0 {
            o.line(x, y, x, y + h, Layer::Text);
        }
        for (k, l) in lines.iter().enumerate() {
            o.text(
                x + 1.0,
                y + 4.0 + k as f64 * LINE_H,
                TEXT_H,
                l.clone(),
                Align::L,
                if i == 0 { row.layer } else { Layer::Text },
            );
        }
        x += w;
    }
}

pub fn table_items(o: &mut Out, revisions: &[Revision], lang: &str) {
    let x0 = 20.0;
    let mut y = FRAME_Y0 + RULER_H + 12.0;
    o.text(
        x0,
        y,
        3.5,
        tr(lang, "Revisions", "Änderungsstände"),
        Align::L,
        Layer::Text,
    );
    y += 6.0;
    if revisions.is_empty() {
        o.text(
            x0,
            y + 5.0,
            TEXT_H,
            tr(
                lang,
                "No state has been frozen yet",
                "Noch kein Stand eingefroren",
            ),
            Align::L,
            Layer::Text,
        );
        return;
    }
    let widths = [25.0, 30.0, 65.0, 260.0];
    draw_head(
        o,
        x0,
        y,
        &[
            "Index",
            tr(lang, "Date", "Datum"),
            "Name",
            tr(lang, "Note", "Bemerkung"),
        ],
        &widths,
    );
    y += HEAD_H;
    let rows: Vec<Row> = revisions
        .iter()
        .map(|r| {
            Row::new(
                &[
                    r.index.clone(),
                    date_text(&r.date, lang),
                    r.name.clone(),
                    r.note.clone(),
                ],
                &widths,
                Layer::Text,
            )
        })
        .collect();
    let space = FRAME_Y1 - TITLE_H - 10.0 - y;
    let mut first = rows.len();
    let mut used = 0.0;
    while first > 0 && used + rows[first - 1].height() <= space {
        first -= 1;
        used += rows[first].height();
    }
    for r in &rows[first..] {
        draw_row(o, x0, y, r, &widths);
        y += r.height();
    }
    if first > 0 {
        o.text(
            x0,
            y + 5.0,
            TEXT_H,
            format!("+{first} {}", tr(lang, "older states", "ältere Stände")),
            Align::L,
            Layer::Text,
        );
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detail {
    pub field: &'static str,
    pub label: String,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mark {
    pub page: String,
    pub change: &'static str,
    pub pts: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub kind: &'static str,
    pub kind_label: &'static str,
    pub change: &'static str,
    pub change_label: &'static str,
    pub id: String,
    pub label: String,
    pub page: Option<String>,
    pub at: String,
    pub target: &'static str,
    pub x: f64,
    pub y: f64,
    pub details: Vec<Detail>,
    pub marks: Vec<Mark>,
    #[serde(skip)]
    order: usize,
}

pub fn change_label(c: &str, lang: &str) -> &'static str {
    match c {
        "added" => tr(lang, "Added", "Neu"),
        "removed" => tr(lang, "Removed", "Entfernt"),
        _ => tr(lang, "Changed", "Geändert"),
    }
}

fn kind_label(k: &str, lang: &str) -> &'static str {
    match k {
        "project" => tr(lang, "Project", "Projekt"),
        "page" => tr(lang, "Page", "Seite"),
        "device" => tr(lang, "Device", "Betriebsmittel"),
        "wire" => tr(lang, "Wire", "Draht"),
        "cable" => tr(lang, "Cable", "Kabel"),
        "symbol" => tr(lang, "Symbol", "Symbol"),
        "text" => tr(lang, "Text", "Text"),
        "line" => tr(lang, "Line", "Linie"),
        _ => tr(lang, "Frame", "Rahmen"),
    }
}

fn field_label(f: &str, lang: &str) -> &'static str {
    match f {
        "tag" => tr(lang, "Identifier", "Kennzeichen"),
        "component" => tr(lang, "Component", "Bauteil"),
        "description" => tr(lang, "Description", "Beschreibung"),
        "place" => tr(lang, "Place", "Ort"),
        "rotation" => tr(lang, "Rotation", "Drehung"),
        "name" => tr(lang, "Name", "Name"),
        "pins" => tr(lang, "Connection labels", "Anschlussbezeichnungen"),
        "from" => tr(lang, "From", "Von"),
        "to" => tr(lang, "To", "Nach"),
        "number" => tr(lang, "Number", "Nummer"),
        "locked" => tr(lang, "Locked", "Gesperrt"),
        "cross_section" => tr(lang, "Cross-section", "Querschnitt"),
        "colour" => tr(lang, "Colour", "Farbe"),
        "core" => tr(lang, "Core", "Ader"),
        "route" => tr(lang, "Route", "Verlauf"),
        "cores" => tr(lang, "Cores", "Adern"),
        "length" => tr(lang, "Length (m)", "Länge (m)"),
        "title" => tr(lang, "Title", "Titel"),
        "type" => tr(lang, "Page type", "Seitentyp"),
        "function" => tr(lang, "Function", "Funktion"),
        "location" => tr(lang, "Location", "Ort (+)"),
        "strip" => tr(lang, "Terminal strip", "Klemmleiste"),
        "field" => tr(lang, "Title block", "Schriftfeld"),
        "numbering" => tr(lang, "Numbering", "Nummerierung"),
        "text" => tr(lang, "Text", "Text"),
        "style" => tr(lang, "Style", "Art"),
        _ => tr(lang, "Size", "Grösse"),
    }
}

struct Diff {
    lang: String,
    d: Vec<Detail>,
}

impl Diff {
    fn new(lang: &str) -> Diff {
        Diff {
            lang: lang.into(),
            d: vec![],
        }
    }
    fn push(&mut self, field: &'static str, old: String, new: String) {
        self.d.push(Detail {
            field,
            label: field_label(field, &self.lang).into(),
            old,
            new,
        });
    }
    fn cmp(&mut self, field: &'static str, old: impl Into<String>, new: impl Into<String>) {
        let (old, new) = (old.into(), new.into());
        if old != new {
            self.push(field, old, new);
        }
    }
}

fn num(v: f64) -> String {
    format!("{}", geom::round(v))
}

type At = (usize, usize);

struct Pair<'a, 'b> {
    a: &'b Ctx<'a>,
    b: &'b Ctx<'a>,
    lang: &'b str,
    pages: HashMap<&'a str, usize>,
    syms: HashMap<&'a str, &'a str>,
    old_at: HashMap<&'a str, At>,
    new_at: HashMap<&'a str, At>,
    out: Vec<Change>,
}

fn rect(b: (f64, f64, f64, f64)) -> Vec<(f64, f64)> {
    let r = geom::round;
    let (x0, y0, x1, y1) = (r(b.0), r(b.1), r(b.2), r(b.3));
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
}

fn places(p: &Project) -> HashMap<&str, At> {
    let mut m = HashMap::new();
    for (pi, pg) in p.pages.iter().enumerate() {
        for (si, s) in pg.symbols.iter().enumerate() {
            m.entry(s.id.as_str()).or_insert((pi, si));
        }
    }
    m
}

fn match_by<'a, T>(
    old: &'a [T],
    new: &'a [T],
    id: impl Fn(&'a T) -> &'a str,
    key: impl Fn(&T) -> String,
) -> Vec<(Option<&'a T>, Option<&'a T>)> {
    let by_id: HashMap<&str, &T> = new.iter().map(|n| (id(n), n)).collect();
    let mut taken: HashSet<&str> = HashSet::new();
    let mut hit: Vec<Option<&T>> = old
        .iter()
        .map(|o| by_id.get(id(o)).copied().filter(|n| taken.insert(id(n))))
        .collect();
    let mut by_key: HashMap<String, Vec<&T>> = HashMap::new();
    for n in new.iter().rev().filter(|n| !taken.contains(id(n))) {
        by_key.entry(key(n)).or_default().push(n);
    }
    for (o, h) in old.iter().zip(hit.iter_mut()) {
        if h.is_none() {
            *h = by_key.get_mut(&key(o)).and_then(|v| v.pop());
            if let Some(n) = h {
                taken.insert(id(n));
            }
        }
    }
    let mut out: Vec<_> = old.iter().zip(hit).map(|(o, h)| (Some(o), h)).collect();
    out.extend(
        new.iter()
            .filter(|n| !taken.contains(id(n)))
            .map(|n| (None, Some(n))),
    );
    out
}

impl<'a> Pair<'a, '_> {
    fn sym(&self, old: bool, at: At) -> &'a Sym {
        let c = if old { self.a } else { self.b };
        &c.p.pages[at.0].symbols[at.1]
    }
    fn place(&self, old: bool, at: At) -> String {
        let c = if old { self.a } else { self.b };
        let s = self.sym(old, at);
        format!(
            "{} ({} / {} mm)",
            loc(&c.p.pages[at.0], s.x),
            num(s.x),
            num(s.y)
        )
    }
    fn sym_mark(&self, old: bool, at: At, change: &'static str) -> Option<Mark> {
        let c = if old { self.a } else { self.b };
        let page = c.p.pages[at.0].id.as_str();
        self.pages.contains_key(page).then(|| Mark {
            page: page.into(),
            change,
            pts: rect(symbol_box(self.sym(old, at), c.defs[at.0][at.1])),
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        kind: &'static str,
        change: &'static str,
        id: &str,
        label: String,
        spot: Option<(bool, usize, f64, f64)>,
        target: &'static str,
        details: Vec<Detail>,
        marks: Vec<Mark>,
    ) {
        let (mut page, mut at, mut order, mut x, mut y) = (None, String::new(), 0, 0.0, 0.0);
        if let Some((old, pi, px, py)) = spot {
            let c = if old { self.a } else { self.b };
            let pg = &c.p.pages[pi];
            at = if kind == "page" {
                format!("/{}", pg.number)
            } else {
                loc(pg, px)
            };
            page = self.pages.get(pg.id.as_str()).map(|_| pg.id.clone());
            order = self.pages.get(pg.id.as_str()).copied().unwrap_or(pi) + 1;
            (x, y) = (geom::round(px), geom::round(py));
        }
        self.out.push(Change {
            kind,
            kind_label: kind_label(kind, self.lang),
            change,
            change_label: change_label(change, self.lang),
            id: id.into(),
            label,
            page,
            at,
            target,
            x,
            y,
            details,
            marks,
            order,
        });
    }

    fn match_symbols(&mut self) {
        let key = |pg: &str, s: &Sym| format!("{pg}|{}|{}|{}", s.symbol, num(s.x), num(s.y));
        let mut taken: HashSet<&str> = HashSet::new();
        for (id, at) in &self.old_at {
            if let Some(n) = self.new_at.get_key_value(id) {
                if self.sym(false, *n.1).symbol == self.sym(true, *at).symbol {
                    self.syms.insert(id, n.0);
                    taken.insert(n.0);
                }
            }
        }
        let mut free: HashMap<String, &str> = HashMap::new();
        for (id, at) in &self.new_at {
            if !taken.contains(id) {
                let pg = &self.b.p.pages[at.0].id;
                free.insert(key(pg, self.sym(false, *at)), id);
            }
        }
        for (id, at) in &self.old_at {
            if !self.syms.contains_key(id) {
                let pg = &self.a.p.pages[at.0].id;
                if let Some(n) = free.remove(&key(pg, self.sym(true, *at))) {
                    self.syms.insert(id, n);
                }
            }
        }
    }

    fn sym_diff(&self, d: &mut Diff, o: At, n: At) {
        let (s, t) = (self.sym(true, o), self.sym(false, n));
        if (s.x, s.y) != (t.x, t.y) || self.a.p.pages[o.0].id != self.b.p.pages[n.0].id {
            d.push("place", self.place(true, o), self.place(false, n));
        }
        d.cmp(
            "rotation",
            format!("{}°", geom::norm_rot(s.rot)),
            format!("{}°", geom::norm_rot(t.rot)),
        );
        d.cmp("name", s.name.as_str(), t.name.as_str());
        d.cmp("pins", s.pin_labels.join(", "), t.pin_labels.join(", "));
    }

    fn devices(&mut self) {
        let (a, b) = (self.a, self.b);
        let group = |p: &'a Project, at: &HashMap<&'a str, At>| {
            let mut m: HashMap<&'a str, Vec<At>> = HashMap::new();
            for v in at.values() {
                if let Some(d) = p.pages[v.0].symbols[v.1].device.as_deref() {
                    m.entry(d).or_default().push(*v);
                }
            }
            m.values_mut().for_each(|v| v.sort());
            m
        };
        let first = |c: &Ctx, v: &[At]| {
            v.iter()
                .find(|v| c.defs[v.0][v.1].is_some_and(|d| d.role == Role::Main))
                .or(v.first())
                .copied()
        };
        let (old_syms, new_syms) = (group(a.p, &self.old_at), group(b.p, &self.new_at));
        let back: HashMap<&str, &str> = self.syms.iter().map(|(o, n)| (*n, *o)).collect();
        let pairs = match_by(
            &a.p.devices,
            &b.p.devices,
            |d| d.id.as_str(),
            |d| d.tag.full(),
        );
        for (o, n) in pairs {
            let os = o
                .and_then(|o| old_syms.get(o.id.as_str()))
                .cloned()
                .unwrap_or_default();
            let ns = n
                .and_then(|n| new_syms.get(n.id.as_str()))
                .cloned()
                .unwrap_or_default();
            let mut d = Diff::new(self.lang);
            let mut marks = vec![];
            if let (Some(o), Some(n)) = (o, n) {
                d.cmp("tag", o.tag.full(), n.tag.full());
                d.cmp("component", o.component.as_str(), n.component.as_str());
                d.cmp(
                    "description",
                    o.description.as_str(),
                    n.description.as_str(),
                );
                let whole = !d.d.is_empty();
                for at in &os {
                    let to = self
                        .syms
                        .get(self.sym(true, *at).id.as_str())
                        .map(|id| self.new_at[id])
                        .filter(|t| ns.contains(t));
                    match to {
                        Some(t) => {
                            let before = d.d.len();
                            self.sym_diff(&mut d, *at, t);
                            if whole || d.d.len() > before {
                                marks.extend(self.sym_mark(false, t, "changed"));
                            }
                        }
                        None => {
                            d.push("place", self.place(true, *at), String::new());
                            marks.extend(self.sym_mark(true, *at, "removed"));
                        }
                    }
                }
                for at in &ns {
                    let kept = back
                        .get(self.sym(false, *at).id.as_str())
                        .is_some_and(|o| os.contains(&self.old_at[o]));
                    if !kept {
                        d.push("place", String::new(), self.place(false, *at));
                        marks.extend(self.sym_mark(false, *at, "added"));
                    }
                }
                if d.d.is_empty() {
                    continue;
                }
                let spot = match (first(b, &ns), first(a, &os)) {
                    (Some(v), _) => Some((false, v)),
                    (None, v) => v.map(|v| (true, v)),
                }
                .map(|(old, v)| {
                    let s = self.sym(old, v);
                    (old, v.0, s.x, s.y)
                });
                let id = first(b, &ns).map(|v| self.sym(false, v).id.clone());
                self.add(
                    "device",
                    "changed",
                    &id.unwrap_or_default(),
                    n.tag.full(),
                    spot,
                    "sym",
                    d.d,
                    marks,
                );
                continue;
            }
            let (old, dev, list, change) = match (o, n) {
                (Some(o), _) => (true, o, os, "removed"),
                (_, Some(n)) => (false, n, ns, "added"),
                _ => continue,
            };
            for at in &list {
                marks.extend(self.sym_mark(old, *at, change));
            }
            let c = if old { a } else { b };
            let head = first(c, &list);
            let spot = head.map(|v| {
                let s = self.sym(old, v);
                (old, v.0, s.x, s.y)
            });
            let id = head
                .map(|v| self.sym(old, v).id.clone())
                .unwrap_or_default();
            self.add(
                "device",
                change,
                &id,
                dev.tag.full(),
                spot,
                "sym",
                vec![],
                marks,
            );
        }
    }

    fn loose_symbols(&mut self) {
        let (a, b) = (self.a, self.b);
        let loose =
            |c: &Ctx, s: &Sym| !s.device.as_deref().is_some_and(|d| c.p.device(d).is_some());
        let label = |c: &Ctx, at: At, lang: &str| {
            let i = &c.info[at.0][at.1];
            let s = &c.p.pages[at.0].symbols[at.1];
            let name = library()
                .symbol(&s.symbol)
                .and_then(|d| d.name.get(lang))
                .cloned()
                .unwrap_or_else(|| s.symbol.clone());
            format!("{name} {}", i.tag).trim().to_string()
        };
        let mut old: Vec<At> = self.old_at.values().copied().collect();
        old.sort();
        for at in old {
            let s = self.sym(true, at);
            if !loose(a, s) {
                continue;
            }
            match self.syms.get(s.id.as_str()).map(|id| self.new_at[id]) {
                Some(n) => {
                    let t = self.sym(false, n);
                    let mut d = Diff::new(self.lang);
                    self.sym_diff(&mut d, at, n);
                    if d.d.is_empty() || !loose(b, t) {
                        continue;
                    }
                    let marks = self.sym_mark(false, n, "changed").into_iter().collect();
                    self.add(
                        "symbol",
                        "changed",
                        &t.id,
                        label(b, n, self.lang),
                        Some((false, n.0, t.x, t.y)),
                        "sym",
                        d.d,
                        marks,
                    );
                }
                None => {
                    let marks = self.sym_mark(true, at, "removed").into_iter().collect();
                    self.add(
                        "symbol",
                        "removed",
                        &s.id,
                        label(a, at, self.lang),
                        Some((true, at.0, s.x, s.y)),
                        "sym",
                        vec![],
                        marks,
                    );
                }
            }
        }
        let known: HashSet<&str> = self.syms.values().copied().collect();
        let mut new: Vec<At> = self.new_at.values().copied().collect();
        new.sort();
        for at in new {
            let s = self.sym(false, at);
            if loose(b, s) && !known.contains(s.id.as_str()) {
                let marks = self.sym_mark(false, at, "added").into_iter().collect();
                self.add(
                    "symbol",
                    "added",
                    &s.id,
                    label(b, at, self.lang),
                    Some((false, at.0, s.x, s.y)),
                    "sym",
                    vec![],
                    marks,
                );
            }
        }
    }

    fn cable_map(&self) -> Vec<(Option<&'a Cable>, Option<&'a Cable>)> {
        match_by(
            &self.a.p.cables,
            &self.b.p.cables,
            |c| c.id.as_str(),
            |c| c.tag.full(),
        )
    }

    fn wires(&mut self) {
        let (a, b, lang) = (self.a, self.b, self.lang);
        let cables: HashMap<&str, &str> = self
            .cable_map()
            .into_iter()
            .filter_map(|(o, n)| Some((o?.id.as_str(), n?.id.as_str())))
            .collect();
        let core = |c: &Ctx, w: &Wire| {
            w.core
                .as_ref()
                .map(|r| {
                    let tag =
                        c.p.cable(&r.cable)
                            .map(|c| c.tag.full())
                            .unwrap_or_default();
                    format!("{tag} {}", r.core).trim().to_string()
                })
                .unwrap_or_default()
        };
        let yes = |v: bool| if v { tr(lang, "yes", "ja") } else { "–" };
        let bend = |v: bool| {
            if v {
                tr(lang, "horizontal first", "zuerst waagrecht")
            } else {
                tr(lang, "vertical first", "zuerst senkrecht")
            }
        };
        let label = |c: &Ctx, pi: usize, wi: usize| {
            let ends = format!("{} → {}", c.end_desc(pi, wi, 0), c.end_desc(pi, wi, 1));
            match c.p.pages[pi].wires[wi].number.as_deref() {
                Some(n) if !n.is_empty() => format!("{n}: {ends}"),
                _ => ends,
            }
        };
        let end_key = |e: &End, old: bool, syms: &HashMap<&str, &str>| match e {
            End::Pin { sym, pin } if old => match syms.get(sym.as_str()) {
                Some(n) => format!("{n}|{pin}"),
                None => format!("?{sym}|{pin}"),
            },
            End::Pin { sym, pin } => format!("{sym}|{pin}"),
            End::Free { x, y } => format!("{}/{}", num(*x), num(*y)),
        };
        let end_text = |c: &Ctx, pi: usize, wi: usize, k: usize| {
            let w = &c.p.pages[pi].wires[wi];
            match if k == 0 { &w.a } else { &w.b } {
                End::Free { x, y } => format!("– ({} / {} mm)", num(*x), num(*y)),
                _ => c.end_desc(pi, wi, k),
            }
        };
        let line = |s: &Self, c: &Ctx, pi: usize, wi: usize, change: &'static str| {
            let page = &c.p.pages[pi].id;
            let pts = c.wire_pts[pi][wi].clone()?;
            s.pages.contains_key(page.as_str()).then(|| Mark {
                page: page.clone(),
                change,
                pts,
            })
        };
        let empty: Vec<Wire> = vec![];
        let old_pages: HashMap<&str, usize> =
            a.p.pages
                .iter()
                .enumerate()
                .map(|(i, p)| (p.id.as_str(), i))
                .collect();
        let mut ids: Vec<&str> = a.p.pages.iter().map(|p| p.id.as_str()).collect();
        ids.extend(
            b.p.pages
                .iter()
                .map(|p| p.id.as_str())
                .filter(|id| !old_pages.contains_key(id)),
        );
        for id in ids {
            let (op, np) = (old_pages.get(id).copied(), self.pages.get(id).copied());
            let ow = op.map(|i| &a.p.pages[i].wires).unwrap_or(&empty);
            let nw = np.map(|i| &b.p.pages[i].wires).unwrap_or(&empty);
            let old_index: HashMap<&str, usize> = ow
                .iter()
                .enumerate()
                .map(|(i, w)| (w.id.as_str(), i))
                .collect();
            let new_index: HashMap<&str, usize> = nw
                .iter()
                .enumerate()
                .map(|(i, w)| (w.id.as_str(), i))
                .collect();
            let old_ptrs: HashSet<*const Wire> = ow.iter().map(|w| w as *const Wire).collect();
            let syms = self.syms.clone();
            let pairs = match_by(
                ow,
                nw,
                |w| w.id.as_str(),
                |w| {
                    let old = old_ptrs.contains(&(w as *const Wire));
                    let mut e = [end_key(&w.a, old, &syms), end_key(&w.b, old, &syms)];
                    e.sort();
                    e.join("–")
                },
            );
            for (o, n) in pairs {
                let oi = o.and_then(|w| Some((op?, *old_index.get(w.id.as_str())?)));
                let ni = n.and_then(|w| Some((np?, *new_index.get(w.id.as_str())?)));
                match (o.zip(oi), n.zip(ni)) {
                    (Some((o, (op, oi))), Some((n, (np, ni)))) => {
                        let mut d = Diff::new(lang);
                        let ko = [end_key(&o.a, true, &syms), end_key(&o.b, true, &syms)];
                        let kn = [end_key(&n.a, false, &syms), end_key(&n.b, false, &syms)];
                        if ko != kn && !(ko[0] == kn[1] && ko[1] == kn[0]) {
                            for (k, f) in ["from", "to"].into_iter().enumerate() {
                                if ko[k] != kn[k] {
                                    d.push(f, end_text(a, op, oi, k), end_text(b, np, ni, k));
                                }
                            }
                        }
                        d.cmp(
                            "number",
                            o.number.as_deref().unwrap_or(""),
                            n.number.as_deref().unwrap_or(""),
                        );
                        d.cmp("locked", yes(o.locked), yes(n.locked));
                        d.cmp(
                            "cross_section",
                            o.cross_section.as_str(),
                            n.cross_section.as_str(),
                        );
                        d.cmp("colour", o.colour.as_str(), n.colour.as_str());
                        let same_core = match (&o.core, &n.core) {
                            (None, None) => true,
                            (Some(x), Some(y)) => {
                                x.core == y.core
                                    && cables.get(x.cable.as_str()) == Some(&y.cable.as_str())
                            }
                            _ => false,
                        };
                        if !same_core {
                            d.push("core", core(a, o), core(b, n));
                        }
                        d.cmp("route", bend(o.bend_h), bend(n.bend_h));
                        if d.d.is_empty() {
                            continue;
                        }
                        let p = b.wire_label(np, ni).unwrap_or((0.0, 0.0, true));
                        let marks = line(self, b, np, ni, "changed").into_iter().collect();
                        self.add(
                            "wire",
                            "changed",
                            &n.id,
                            label(b, np, ni),
                            Some((false, np, p.0, p.1)),
                            "wire",
                            d.d,
                            marks,
                        );
                    }
                    (Some((w, (pi, wi))), None) | (None, Some((w, (pi, wi)))) => {
                        let old = o.is_some();
                        let c = if old { a } else { b };
                        let change = if old { "removed" } else { "added" };
                        let p = c.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                        let marks = line(self, c, pi, wi, change).into_iter().collect();
                        self.add(
                            "wire",
                            change,
                            &w.id,
                            label(c, pi, wi),
                            Some((old, pi, p.0, p.1)),
                            "wire",
                            vec![],
                            marks,
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    fn cables(&mut self) {
        let uses = |c: &Ctx, id: &str| {
            let mut v = vec![];
            for (pi, pg) in c.p.pages.iter().enumerate() {
                for (wi, w) in pg.wires.iter().enumerate() {
                    if w.core.as_ref().is_some_and(|r| r.cable == id) {
                        v.push((pi, wi));
                    }
                }
            }
            v
        };
        let len = |c: &Cable| c.length_m.map(num).unwrap_or_default();
        for (o, n) in self.cable_map() {
            let mut d = Diff::new(self.lang);
            let (old, c, change) = match (o, n) {
                (Some(o), Some(n)) => {
                    d.cmp("tag", o.tag.full(), n.tag.full());
                    d.cmp("component", o.component.as_str(), n.component.as_str());
                    d.cmp("cores", o.cores.join(", "), n.cores.join(", "));
                    d.cmp("length", len(o), len(n));
                    if d.d.is_empty() {
                        continue;
                    }
                    (false, n, "changed")
                }
                (Some(o), None) => (true, o, "removed"),
                (None, Some(n)) => (false, n, "added"),
                _ => continue,
            };
            let ctx = if old { self.a } else { self.b };
            let list = uses(ctx, &c.id);
            let mut marks = vec![];
            for (pi, wi) in &list {
                let page = &ctx.p.pages[*pi].id;
                if let Some(pts) = &ctx.wire_pts[*pi][*wi] {
                    if self.pages.contains_key(page.as_str()) {
                        marks.push(Mark {
                            page: page.clone(),
                            change,
                            pts: pts.clone(),
                        });
                    }
                }
            }
            let first = list.first().copied();
            let spot = first.map(|(pi, wi)| {
                let p = ctx.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                (old, pi, p.0, p.1)
            });
            let id = first
                .map(|(pi, wi)| ctx.p.pages[pi].wires[wi].id.clone())
                .unwrap_or_default();
            self.add("cable", change, &id, c.tag.full(), spot, "wire", d.d, marks);
        }
    }

    fn pages(&mut self) {
        let (a, b, lang) = (self.a, self.b, self.lang);
        let strip = |c: &Ctx, id: &str| c.p.device(id).map(|d| d.tag.full()).unwrap_or_default();
        let index = |p: &Project, id: &str| p.pages.iter().position(|x| x.id == id).unwrap_or(0);
        let fields = |m: &BTreeMap<String, String>| {
            m.iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let title = |p: &Page| format!("{} {}", p.number, p.title).trim().to_string();
        for (o, n) in match_by(&a.p.pages, &b.p.pages, |p| p.id.as_str(), |p| p.id.clone()) {
            let mut d = Diff::new(lang);
            let (old, p, change) = match (o, n) {
                (Some(o), Some(n)) => {
                    d.cmp("number", o.number.as_str(), n.number.as_str());
                    d.cmp("title", o.title.as_str(), n.title.as_str());
                    d.cmp(
                        "type",
                        render::page_kind_label(o.kind, lang),
                        render::page_kind_label(n.kind, lang),
                    );
                    d.cmp("function", o.function.as_str(), n.function.as_str());
                    d.cmp("location", o.location.as_str(), n.location.as_str());
                    d.cmp("strip", strip(a, &o.strip), strip(b, &n.strip));
                    d.cmp("field", fields(&o.fields), fields(&n.fields));
                    if d.d.is_empty() {
                        continue;
                    }
                    (false, n, "changed")
                }
                (Some(o), None) => (true, o, "removed"),
                (None, Some(n)) => (false, n, "added"),
                _ => continue,
            };
            let pi = index(if old { a.p } else { b.p }, &p.id);
            self.add(
                "page",
                change,
                &p.id,
                title(p),
                Some((old, pi, 0.0, 0.0)),
                "page",
                d.d,
                vec![],
            );
        }
    }

    fn graphics(&mut self) {
        let (a, b, lang) = (self.a, self.b, self.lang);
        let style = |g: &Graphic| match g {
            Graphic::Line { dashed: true, .. } => tr(lang, "dashed", "gestrichelt"),
            _ => tr(lang, "solid", "durchgezogen"),
        };
        let size = |g: &Graphic| match g {
            Graphic::Text { size, .. } => format!("{} mm", num(*size)),
            Graphic::Line { x, y, x2, y2, .. } => format!("{} / {} mm", num(x2 - x), num(y2 - y)),
            Graphic::Frame { w, h, .. } => format!("{} × {} mm", num(*w), num(*h)),
        };
        let rot = |g: &Graphic| match g {
            Graphic::Text { rot, .. } => format!("{}°", geom::norm_rot(*rot)),
            _ => String::new(),
        };
        let label = |g: &Graphic| {
            let s: String = g
                .text()
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(60)
                .collect();
            if s.is_empty() {
                kind_label(g.kind(), lang).to_string()
            } else {
                s
            }
        };
        let flat = |p: &'a Project| -> Vec<(usize, &'a Graphic)> {
            p.pages
                .iter()
                .enumerate()
                .flat_map(|(i, pg)| pg.graphics.iter().map(move |g| (i, g)))
                .collect()
        };
        let (old, new) = (flat(a.p), flat(b.p));
        let pairs = match_by(&old, &new, |g| g.1.id(), |g| g.1.id().to_string());
        for (o, n) in pairs {
            let mut list = vec![];
            match (o, n) {
                (Some(o), Some(n)) if o.1.kind() == n.1.kind() => {
                    let mut d = Diff::new(lang);
                    d.cmp("text", o.1.text(), n.1.text());
                    let at = |c: &Ctx, g: &(usize, &Graphic)| {
                        let (x, y) = g.1.at();
                        format!("{} ({} / {} mm)", loc(&c.p.pages[g.0], x), num(x), num(y))
                    };
                    if o.1.at() != n.1.at() || a.p.pages[o.0].id != b.p.pages[n.0].id {
                        d.push("place", at(a, o), at(b, n));
                    }
                    d.cmp("size", size(o.1), size(n.1));
                    d.cmp("rotation", rot(o.1), rot(n.1));
                    d.cmp("style", style(o.1), style(n.1));
                    if !d.d.is_empty() {
                        list.push((false, *n, "changed", d.d));
                    }
                }
                (o, n) => {
                    list.extend(o.map(|o| (true, *o, "removed", vec![])));
                    list.extend(n.map(|n| (false, *n, "added", vec![])));
                }
            }
            for (old, (pi, g), change, d) in list {
                let page = &(if old { a } else { b }).p.pages[pi].id;
                let marks = if self.pages.contains_key(page.as_str()) {
                    let q = graphic_box(g);
                    vec![Mark {
                        page: page.clone(),
                        change,
                        pts: rect((q.0 - 0.8, q.1 - 0.8, q.2 + 0.8, q.3 + 0.8)),
                    }]
                } else {
                    vec![]
                };
                let (x, y) = g.at();
                self.add(
                    g.kind(),
                    change,
                    g.id(),
                    label(g),
                    Some((old, pi, x, y)),
                    "gfx",
                    d,
                    marks,
                );
            }
        }
    }

    fn project(&mut self) {
        let (o, n) = (self.a.p, self.b.p);
        let mut d = Diff::new(self.lang);
        d.cmp("name", o.name.as_str(), n.name.as_str());
        let mut keys: Vec<&str> = o.fields.iter().map(|f| f.key.as_str()).collect();
        for f in &n.fields {
            if !keys.contains(&f.key.as_str()) {
                keys.push(&f.key);
            }
        }
        let field = |p: &Project, k: &str| {
            p.fields
                .iter()
                .find(|f| f.key == k)
                .map(|f| format!("{}: {}", f.label, f.value))
                .unwrap_or_default()
        };
        for k in keys {
            d.cmp("field", field(o, k), field(n, k));
        }
        let numbering = |p: &Project| {
            let c = &p.numbering;
            format!(
                "{} {}{:0w$}",
                serde_json::to_value(&c.scheme)
                    .ok()
                    .and_then(|v| v.as_str().map(String::from))
                    .unwrap_or_default(),
                c.prefix,
                c.start,
                w = c.digits.min(9) as usize
            )
        };
        if o.numbering != n.numbering {
            d.push("numbering", numbering(o), numbering(n));
        }
        if !d.d.is_empty() {
            self.add(
                "project",
                "changed",
                "",
                n.name.clone(),
                None,
                "page",
                d.d,
                vec![],
            );
        }
    }
}

pub fn compare(a: &Ctx, b: &Ctx, lang: &str) -> Vec<Change> {
    let mut p = Pair {
        a,
        b,
        lang: if lang == "de" { "de" } else { "en" },
        pages: b
            .p
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.as_str(), i))
            .collect(),
        syms: HashMap::new(),
        old_at: places(a.p),
        new_at: places(b.p),
        out: vec![],
    };
    p.match_symbols();
    p.project();
    p.pages();
    p.devices();
    p.wires();
    p.cables();
    p.loose_symbols();
    p.graphics();
    let rank = |k: &str| {
        [
            "project", "page", "device", "wire", "cable", "symbol", "frame", "text", "line",
        ]
        .iter()
        .position(|x| *x == k)
    };
    p.out.sort_by(|x, y| {
        (rank(x.kind), x.order)
            .cmp(&(rank(y.kind), y.order))
            .then_with(|| natural(&x.label, &y.label))
            .then(x.y.total_cmp(&y.y))
            .then(x.x.total_cmp(&y.x))
            .then(x.id.cmp(&y.id))
    });
    p.out
}

pub fn summary(c: &[Change]) -> Value {
    let n = |k: &str| c.iter().filter(|x| x.change == k).count();
    json!({ "added": n("added"), "removed": n("removed"), "changed": n("changed") })
}

fn mark_layer(c: &str) -> (Layer, &'static str) {
    match c {
        "added" => (Layer::MarkAdded, "+"),
        "removed" => (Layer::MarkRemoved, "–"),
        _ => (Layer::MarkChanged, "~"),
    }
}

pub fn mark_items(o: &mut Out, changes: &[Change], page: &str) {
    for m in changes
        .iter()
        .flat_map(|c| &c.marks)
        .filter(|m| m.page == page)
    {
        let (layer, sign) = mark_layer(m.change);
        for w in m.pts.windows(2) {
            o.0.push(Item::Line {
                x1: w[0].0,
                y1: w[0].1,
                x2: w[1].0,
                y2: w[1].1,
                layer,
                w: 0.6,
            });
        }
        if let Some(p) = m.pts.first() {
            o.text(p.0 - 0.6, p.1 - 0.6, 3.0, sign, Align::R, layer);
        }
    }
}

pub fn list_pages(changes: &[Change], head: &str, lang: &str) -> Vec<Vec<Item>> {
    let widths = [22.0, 32.0, 90.0, 20.0, 216.0];
    let heads = [
        tr(lang, "Change", "Änderung"),
        tr(lang, "Kind", "Art"),
        tr(lang, "Object", "Objekt"),
        tr(lang, "Place", "Ort"),
        tr(lang, "Details", "Einzelheiten"),
    ];
    let mut pages = vec![];
    let mut o = Out(vec![]);
    let mut y = 0.0;
    let start = |o: &mut Out| -> f64 {
        o.rect(
            FRAME_X0,
            FRAME_Y0,
            FRAME_X1 - FRAME_X0,
            FRAME_Y1 - FRAME_Y0,
            Layer::Frame,
        );
        let mut y = 19.0;
        for l in wrap(head, 380.0, 3.5).into_iter().take(3) {
            o.text(20.0, y, 3.5, l, Align::L, Layer::Text);
            y += 6.0;
        }
        y -= 2.0;
        draw_head(o, 20.0, y, &heads, &widths);
        y + HEAD_H
    };
    let bottom = FRAME_Y1 - 10.0;
    for c in changes {
        let mut details: Vec<String> = c
            .details
            .iter()
            .take(60)
            .map(|d| {
                let short = |s: &str| {
                    let s = s.replace('\n', " / ");
                    if s.is_empty() {
                        "–".to_string()
                    } else {
                        s.chars().take(80).collect()
                    }
                };
                format!("{}: {} » {}", d.label, short(&d.old), short(&d.new))
            })
            .collect();
        if c.details.len() > 60 {
            details.push(format!("+{}", c.details.len() - 60));
        }
        let mut rest: Vec<String> = details
            .iter()
            .flat_map(|d| wrap(d, widths[4] - 2.0, TEXT_H))
            .collect();
        let mut first = true;
        while first || !rest.is_empty() {
            let part: Vec<String> = rest.drain(..rest.len().min(40)).collect();
            let cells = if first {
                [
                    c.change_label.to_string(),
                    c.kind_label.to_string(),
                    c.label.replace('→', "»"),
                    c.at.clone(),
                    String::new(),
                ]
            } else {
                Default::default()
            };
            first = false;
            let mut row = Row::new(&cells, &widths, mark_layer(c.change).0);
            row.cells[4] = part;
            if o.0.is_empty() {
                y = start(&mut o);
            } else if y + row.height() > bottom {
                pages.push(std::mem::take(&mut o.0));
                y = start(&mut o);
            }
            draw_row(&mut o, 20.0, y, &row, &widths);
            y += row.height();
        }
    }
    if changes.is_empty() {
        y = start(&mut o);
        o.text(
            20.0,
            y + 5.0,
            TEXT_H,
            tr(lang, "No differences", "Keine Unterschiede"),
            Align::L,
            Layer::Text,
        );
    }
    pages.push(o.0);
    let n = pages.len();
    for (i, p) in pages.iter_mut().enumerate() {
        let mut f = Out(std::mem::take(p));
        f.text(
            FRAME_X1 - 3.0,
            FRAME_Y1 - 3.0,
            2.2,
            format!("{} / {n}", i + 1),
            Align::R,
            Layer::Frame,
        );
        *p = f.0;
    }
    pages
}

pub fn compare_pages(a: &Ctx, b: &Ctx, rev: &Revision, lang: &str, marks: bool) -> Vec<Vec<Item>> {
    let changes = compare(a, b, lang);
    let mut from = format!(
        "{} {} ({}",
        tr(lang, "State", "Stand"),
        rev.index,
        date_text(&rev.date, lang)
    );
    if !rev.name.is_empty() {
        from.push_str(&format!(", {}", rev.name));
    }
    let head = format!(
        "{}: {}: {from}) » {}",
        b.p.name,
        tr(lang, "changes", "Änderungen"),
        tr(lang, "current project", "aktuelles Projekt")
    );
    let mut pages = list_pages(&changes, &head, lang);
    if marks {
        let marked: HashSet<&str> = changes
            .iter()
            .flat_map(|c| &c.marks)
            .map(|m| m.page.as_str())
            .collect();
        for (i, p) in b.p.pages.iter().enumerate() {
            if marked.contains(p.id.as_str()) {
                let mut o = Out(render::page_items(b, i, lang));
                mark_items(&mut o, &changes, &p.id);
                pages.push(o.0);
            }
        }
    }
    pages
}
