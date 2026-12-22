use crate::analysis::sym_name;
use crate::geom;
use crate::library::{library, Role, SymbolDef};
use crate::model::*;
use crate::numbering::{number, Mode};
use crate::reports::natural;
use crate::{render, store, text, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const FORMAT: &str = "openschema-block";
pub const VERSION: u32 = 1;
pub const EXT: &str = "osblock";
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_ITEMS: usize = 5000;
pub const MAX_FILES: usize = 500;
pub const MAX_NAME: usize = 80;
pub const MAX_DESCRIPTION: usize = 500;
const MAX_TEXT: usize = 20_000;
const BUILTIN: &str = "builtin-";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub name: String,
    pub description: String,
    pub example: bool,
    pub w: f64,
    pub h: f64,
    pub symbols: Vec<Sym>,
    pub wires: Vec<Wire>,
    pub graphics: Vec<Graphic>,
    pub devices: Vec<Device>,
    pub cables: Vec<Cable>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Selection {
    pub symbols: Vec<String>,
    pub wires: Vec<String>,
    pub graphics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Renamed {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Inserted {
    pub symbols: Vec<String>,
    pub wires: Vec<String>,
    pub graphics: Vec<String>,
    pub renamed: Vec<Renamed>,
    pub potentials: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Listing {
    pub blocks: Vec<Block>,
    pub skipped: Vec<String>,
}

#[derive(Clone, Copy)]
struct Bounds(f64, f64, f64, f64);

impl Bounds {
    fn new() -> Bounds {
        Bounds(f64::MAX, f64::MAX, f64::MIN, f64::MIN)
    }
    fn add(&mut self, p: (f64, f64)) {
        self.0 = self.0.min(p.0);
        self.1 = self.1.min(p.1);
        self.2 = self.2.max(p.0);
        self.3 = self.3.max(p.1);
    }
}

pub fn symbol_box(s: &Sym, d: Option<&SymbolDef>) -> (f64, f64, f64, f64) {
    let Some(d) = d else {
        return (s.x - 5.0, s.y - 5.0, s.x + 5.0, s.y + 5.0);
    };
    let mut b = Bounds::new();
    b.add(geom::place(s, 0.0, 0.0));
    for p in &d.pins {
        b.add(geom::place(s, p.x, p.y));
    }
    for g in &d.g {
        let p = &g.p;
        match g.t.as_str() {
            "c" | "a" => {
                b.add(geom::place(s, p[0] - p[2], p[1] - p[2]));
                b.add(geom::place(s, p[0] + p[2], p[1] + p[2]));
            }
            "r" => {
                b.add(geom::place(s, p[0], p[1]));
                b.add(geom::place(s, p[0] + p[2], p[1] + p[3]));
            }
            "t" => {}
            _ => {
                for c in p.as_chunks::<2>().0 {
                    b.add(geom::place(s, c[0], c[1]));
                }
            }
        }
    }
    (b.0 - 1.0, b.1 - 1.0, b.2 + 1.0, b.3 + 1.0)
}

pub fn graphic_box(g: &Graphic) -> (f64, f64, f64, f64) {
    let mut b = Bounds::new();
    match g {
        Graphic::Text {
            x,
            y,
            text: s,
            size,
            rot,
            ..
        } => {
            let h = render::text_size(*size);
            let lines = s.lines().take(render::MAX_TEXT_LINES);
            let (mut w, mut n) = (h, 0);
            for l in lines {
                w = f64::max(w, text::text_width(l, h));
                n += 1;
            }
            let last = (n.max(1) - 1) as f64 * h * render::LINE_STEP + h * 0.3;
            for (px, py) in [(0.0, -h), (w, last)] {
                let (rx, ry) = geom::rotate(px, py, *rot);
                b.add((x + rx, y + ry));
            }
        }
        Graphic::Line { x, y, x2, y2, .. } => {
            b.add((*x, *y));
            b.add((*x2, *y2));
        }
        Graphic::Frame { x, y, w, h, .. } => {
            b.add((*x, *y));
            b.add((x + w, y + h));
        }
    }
    (b.0, b.1, b.2, b.3)
}

fn move_end(e: &mut End, dx: f64, dy: f64) {
    if let End::Free { x, y } = e {
        *x = geom::round(*x + dx);
        *y = geom::round(*y + dy);
    }
}

fn relative(tag: &Tag, page: &Page) -> Tag {
    let rel = |v: &str, of: &str| if v == of { String::new() } else { v.into() };
    Tag {
        function: rel(&tag.function, &page.function),
        location: rel(&tag.location, &page.location),
        product: tag.product.clone(),
    }
}

pub fn make(p: &Project, page_id: &str, sel: &Selection) -> Result<Block> {
    let page = p
        .pages
        .iter()
        .find(|pg| pg.id == page_id)
        .ok_or_else(|| Error::not_found("page", page_id))?;
    let lib = library();
    let want: HashSet<&str> = sel.symbols.iter().map(|s| s.as_str()).collect();
    let want_wires: HashSet<&str> = sel.wires.iter().map(|s| s.as_str()).collect();
    let want_graphics: HashSet<&str> = sel.graphics.iter().map(|s| s.as_str()).collect();
    let mut b = Block {
        format: FORMAT.into(),
        version: VERSION,
        ..Default::default()
    };
    let mut syms: HashMap<&str, String> = HashMap::new();
    let mut devs: HashMap<&str, String> = HashMap::new();
    let mut cables: HashMap<&str, String> = HashMap::new();
    let mut bounds = Bounds::new();
    for s in page.symbols.iter().filter(|s| want.contains(s.id.as_str())) {
        let id = format!("s{}", b.symbols.len() + 1);
        syms.insert(&s.id, id.clone());
        let mut n = s.clone();
        n.id = id;
        n.device = None;
        if let Some(d) = s.device.as_deref().and_then(|d| p.device(d)) {
            let next = format!("d{}", b.devices.len() + 1);
            let did = devs.entry(&d.id).or_insert_with(|| {
                b.devices.push(Device {
                    id: next.clone(),
                    tag: relative(&d.tag, page),
                    ..d.clone()
                });
                next
            });
            n.device = Some(did.clone());
        }
        let q = symbol_box(s, lib.symbol(&s.symbol));
        bounds.add((q.0 + 1.0, q.1 + 1.0));
        bounds.add((q.2 - 1.0, q.3 - 1.0));
        b.symbols.push(n);
    }
    for w in &page.wires {
        let inside = |e: &End| matches!(e, End::Pin { sym, .. } if syms.contains_key(sym.as_str()));
        if !want_wires.contains(w.id.as_str()) && !(inside(&w.a) && inside(&w.b)) {
            continue;
        }
        let Some(pts) = geom::wire_points(page, w) else {
            continue;
        };
        let end = |e: &End| match e {
            End::Pin { sym, pin } => match syms.get(sym.as_str()) {
                Some(id) => Some(End::pin(id, pin)),
                None => geom::end_pos(page, e).map(|(x, y)| End::Free { x, y }),
            },
            free => Some(free.clone()),
        };
        let (Some(a), Some(z)) = (end(&w.a), end(&w.b)) else {
            continue;
        };
        let core = w.core.as_ref().and_then(|c| {
            let cable = p.cable(&c.cable)?;
            let next = format!("c{}", b.cables.len() + 1);
            let id = cables.entry(&cable.id).or_insert_with(|| {
                b.cables.push(Cable {
                    id: next.clone(),
                    tag: relative(&cable.tag, page),
                    ..cable.clone()
                });
                next
            });
            Some(CoreRef {
                cable: id.clone(),
                core: c.core.clone(),
            })
        });
        pts.into_iter().for_each(|q| bounds.add(q));
        b.wires.push(Wire {
            id: format!("w{}", b.wires.len() + 1),
            a,
            b: z,
            number: None,
            locked: false,
            core,
            ..w.clone()
        });
    }
    for g in page
        .graphics
        .iter()
        .filter(|g| want_graphics.contains(g.id()))
    {
        let q = graphic_box(g);
        bounds.add((q.0, q.1));
        bounds.add((q.2, q.3));
        let mut g = g.clone();
        g.set_id(format!("g{}", b.graphics.len() + 1));
        b.graphics.push(g);
    }
    if b.symbols.is_empty() && b.wires.is_empty() && b.graphics.is_empty() {
        return Err(Error::new("nothing_selected", "nothing is selected"));
    }
    let snap = |v: f64| (v / 5.0).floor() * 5.0;
    let (ox, oy) = (snap(bounds.0), snap(bounds.1));
    shift(&mut b.symbols, &mut b.wires, &mut b.graphics, -ox, -oy);
    b.w = geom::round(bounds.2 - ox);
    b.h = geom::round(bounds.3 - oy);
    Ok(b)
}

fn shift(syms: &mut [Sym], wires: &mut [Wire], graphics: &mut [Graphic], dx: f64, dy: f64) {
    for s in syms {
        s.x = geom::round(s.x + dx);
        s.y = geom::round(s.y + dy);
    }
    for w in wires {
        move_end(&mut w.a, dx, dy);
        move_end(&mut w.b, dx, dy);
    }
    for g in graphics {
        g.shift(dx, dy);
    }
}

fn clean(s: &str) -> bool {
    !s.chars().any(|c| c.is_control())
}

fn unique(ids: Vec<&str>) -> Option<HashSet<&str>> {
    let n = ids.len();
    let set: HashSet<&str> = ids.into_iter().collect();
    (set.len() == n).then_some(set)
}

pub fn validate(b: &Block) -> Result<()> {
    let bad = |m: &str| Error::new("invalid_block", m).with("detail", m);
    if b.format != FORMAT {
        return Err(Error::new("wrong_block_format", "not an OpenSchema block"));
    }
    if b.version == 0 || b.version > VERSION {
        return Err(
            Error::new("newer_format", format!("block format {}", b.version))
                .with("version", b.version),
        );
    }
    if b.name.chars().count() > MAX_NAME || !clean(&b.name) {
        return Err(Error::invalid("name", "block name"));
    }
    if b.description.chars().count() > MAX_DESCRIPTION {
        return Err(Error::invalid("description", "block description"));
    }
    let n = b.symbols.len() + b.wires.len() + b.graphics.len() + b.devices.len() + b.cables.len();
    if n > MAX_ITEMS {
        return Err(bad("too many objects"));
    }
    if b.symbols.is_empty() && b.wires.is_empty() && b.graphics.is_empty() {
        return Err(bad("empty block"));
    }
    let near = |v: f64| v.is_finite() && v.abs() <= 2.0 * geom::PAGE_W;
    let twice = || bad("an object id appears twice");
    let syms = unique(b.symbols.iter().map(|s| s.id.as_str()).collect()).ok_or_else(twice)?;
    let devs = unique(b.devices.iter().map(|s| s.id.as_str()).collect()).ok_or_else(twice)?;
    let cables = unique(b.cables.iter().map(|s| s.id.as_str()).collect()).ok_or_else(twice)?;
    unique(b.wires.iter().map(|s| s.id.as_str()).collect()).ok_or_else(twice)?;
    for s in &b.symbols {
        if library().symbol(&s.symbol).is_none() {
            return Err(bad(&format!(
                "unknown symbol {}",
                s.symbol.chars().take(40).collect::<String>()
            )));
        }
        if !near(s.x) || !near(s.y) {
            return Err(bad("position outside the page"));
        }
        if s.device.as_deref().is_some_and(|d| !devs.contains(d)) {
            return Err(bad("missing device"));
        }
    }
    for w in &b.wires {
        for e in [&w.a, &w.b] {
            let ok = match e {
                End::Pin { sym, pin } => {
                    syms.contains(sym.as_str())
                        && b.symbols
                            .iter()
                            .find(|s| &s.id == sym)
                            .and_then(|s| library().symbol(&s.symbol))
                            .is_some_and(|d| d.pin(pin).is_some())
                }
                End::Free { x, y } => near(*x) && near(*y),
            };
            if !ok {
                return Err(bad("wire with a missing connection point"));
            }
        }
        if w.core
            .as_ref()
            .is_some_and(|c| !cables.contains(c.cable.as_str()))
        {
            return Err(bad("missing cable"));
        }
    }
    for g in &b.graphics {
        let q = graphic_box(g);
        if ![q.0, q.1, q.2, q.3].iter().all(|v| v.is_finite())
            || !near(g.at().0)
            || !near(g.at().1)
            || g.text().len() > MAX_TEXT
        {
            return Err(bad("text or line outside the page"));
        }
    }
    Ok(())
}

pub fn split_product(s: &str) -> (&str, Option<u64>) {
    let head = s.trim_end_matches(|c: char| c.is_ascii_digit());
    (head, s[head.len()..].parse().ok())
}

fn next_product(old: &str, used: &mut HashSet<String>) -> String {
    let old = if old.trim().is_empty() { "A1" } else { old };
    let (head, num) = split_product(old);
    if num.is_none() && used.insert(old.to_string()) {
        return old.to_string();
    }
    let mut i = 1u64;
    loop {
        let s = format!("{head}{i}");
        if used.insert(s.clone()) {
            return s;
        }
        i += 1;
    }
}

fn absolute(tag: &Tag, page: &Page, product: String) -> Tag {
    let or = |v: &str, d: &str| if v.is_empty() { d.into() } else { v.into() };
    Tag {
        function: or(&tag.function, &page.function),
        location: or(&tag.location, &page.location),
        product,
    }
}

fn sorted<T>(v: &[T], tag: impl Fn(&T) -> &Tag) -> Vec<&T> {
    let mut o: Vec<&T> = v.iter().collect();
    o.sort_by(|a, b| natural(&tag(a).product, &tag(b).product));
    o
}

pub fn insert(p: &mut Project, page_id: &str, b: &Block, x: f64, y: f64) -> Result<Inserted> {
    validate(b)?;
    let near = |v: f64| v.is_finite() && v.abs() <= 2.0 * geom::PAGE_W;
    if !near(x) || !near(y) {
        return Err(Error::invalid("position", "position outside the page"));
    }
    let pi = p
        .pages
        .iter()
        .position(|pg| pg.id == page_id)
        .ok_or_else(|| Error::not_found("page", page_id))?;
    if p.pages[pi].kind.generated() {
        return Err(Error::new("generated_page", "this page is generated"));
    }
    let mut ids: HashSet<String> = HashSet::new();
    for pg in &p.pages {
        ids.insert(pg.id.clone());
        ids.extend(pg.symbols.iter().map(|s| s.id.clone()));
        ids.extend(pg.wires.iter().map(|s| s.id.clone()));
        ids.extend(pg.graphics.iter().map(|s| s.id().to_string()));
    }
    ids.extend(p.devices.iter().map(|d| d.id.clone()));
    ids.extend(p.cables.iter().map(|d| d.id.clone()));
    let mut fresh = |p: &mut Project, prefix: &str| loop {
        let id = p.next_id(prefix);
        if ids.insert(id.clone()) {
            return id;
        }
    };
    let mut used: HashSet<String> = p
        .devices
        .iter()
        .map(|d| d.tag.product.clone())
        .chain(p.cables.iter().map(|c| c.tag.product.clone()))
        .collect();
    let page = Page {
        symbols: vec![],
        wires: vec![],
        graphics: vec![],
        ..p.pages[pi].clone()
    };
    let mut out = Inserted::default();
    let mut devs: HashMap<&str, String> = HashMap::new();
    let mut cables: HashMap<&str, String> = HashMap::new();
    for d in sorted(&b.devices, |d| &d.tag) {
        let id = fresh(p, "d");
        let tag = absolute(&d.tag, &page, next_product(&d.tag.product, &mut used));
        out.renamed.push(Renamed {
            from: format!("-{}", d.tag.product),
            to: tag.full(),
        });
        p.devices.push(Device {
            id: id.clone(),
            tag,
            ..d.clone()
        });
        devs.insert(&d.id, id);
    }
    for c in sorted(&b.cables, |c| &c.tag) {
        let id = fresh(p, "c");
        let tag = absolute(&c.tag, &page, next_product(&c.tag.product, &mut used));
        out.renamed.push(Renamed {
            from: format!("-{}", c.tag.product),
            to: tag.full(),
        });
        p.cables.push(Cable {
            id: id.clone(),
            tag,
            ..c.clone()
        });
        cables.insert(&c.id, id);
    }
    let mut syms: HashMap<&str, String> = HashMap::new();
    let mut new_syms = b.symbols.clone();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for (s, old) in new_syms.iter_mut().zip(&b.symbols) {
        s.id = fresh(p, "s");
        s.rot = geom::norm_rot(s.rot);
        s.device = old.device.as_deref().and_then(|d| devs.get(d)).cloned();
        syms.insert(&old.id, s.id.clone());
        let d = library().symbol(&old.symbol);
        if d.is_some_and(|d| matches!(d.role, Role::Link | Role::Potential)) {
            names.insert(sym_name(old, d).trim().to_string());
        }
    }
    names.remove("");
    out.potentials = names.into_iter().collect();
    let end = |e: &End| match e {
        End::Pin { sym, pin } => End::pin(&syms[sym.as_str()], pin),
        free => free.clone(),
    };
    let mut new_wires = vec![];
    for w in &b.wires {
        new_wires.push(Wire {
            id: fresh(p, "w"),
            a: end(&w.a),
            b: end(&w.b),
            number: None,
            locked: false,
            core: w.core.as_ref().map(|c| CoreRef {
                cable: cables[c.cable.as_str()].clone(),
                core: c.core.clone(),
            }),
            ..w.clone()
        });
    }
    let mut new_graphics = b.graphics.clone();
    for g in &mut new_graphics {
        g.set_id(fresh(p, "g"));
    }
    shift(&mut new_syms, &mut new_wires, &mut new_graphics, x, y);
    out.symbols = new_syms.iter().map(|s| s.id.clone()).collect();
    out.wires = new_wires.iter().map(|s| s.id.clone()).collect();
    out.graphics = new_graphics.iter().map(|s| s.id().to_string()).collect();
    let first_wire = p.pages[pi].wires.len();
    p.pages[pi].symbols.extend(new_syms);
    p.pages[pi].wires.extend(new_wires);
    p.pages[pi].graphics.extend(new_graphics);
    if p.pages[pi].kind.electrical() {
        let mut n = Project {
            revisions: vec![],
            ..p.clone()
        };
        number(&mut n, Mode::New);
        for (w, q) in p.pages[pi].wires[first_wire..]
            .iter_mut()
            .zip(&n.pages[pi].wires[first_wire..])
        {
            w.number = q.number.clone();
        }
    }
    Ok(out)
}

static DATA: OnceLock<PathBuf> = OnceLock::new();

pub fn set_data_dir(p: PathBuf) {
    let _ = DATA.set(p);
}

pub fn dir() -> PathBuf {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    env("OPENSCHEMA_DATA")
        .or_else(|| DATA.get().cloned())
        .unwrap_or_else(|| {
            env("LOCALAPPDATA")
                .or_else(|| env("XDG_DATA_HOME"))
                .or_else(|| env("HOME").map(|h| h.join(".local/share")))
                .unwrap_or_else(std::env::temp_dir)
                .join("org.openecosystem.openschema")
        })
        .join("blocks")
}

pub fn read(path: &Path) -> Result<Block> {
    store::absolute(path)?;
    let meta = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
    if !meta.is_file() {
        return Err(Error::new("not_a_file", path.display().to_string())
            .with("path", path.display().to_string()));
    }
    if meta.len() > MAX_BYTES {
        return Err(
            Error::new("too_large", "block file too large").with("max", MAX_BYTES / 1024 / 1024)
        );
    }
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, &e))?;
    let v: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| Error::new("not_json", e.to_string()))?;
    if v.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(Error::new("wrong_block_format", "not an OpenSchema block"));
    }
    let b: Block = serde_json::from_value(v)
        .map_err(|e| Error::new("invalid_block", e.to_string()).with("detail", e.to_string()))?;
    validate(&b)?;
    Ok(b)
}

pub fn list(dir: &Path) -> Result<Listing> {
    let mut out = Listing::default();
    if !dir.exists() {
        return Ok(out);
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| Error::io(dir, &e))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == EXT))
        .collect();
    files.sort();
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    for f in files.iter().skip(MAX_FILES) {
        out.skipped.push(name(f));
    }
    for f in files.iter().take(MAX_FILES) {
        let id = f
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        match read(f) {
            Ok(mut b) if valid_id(&id) => {
                b.id = id;
                out.blocks.push(b);
            }
            _ => out.skipped.push(name(f)),
        }
    }
    out.blocks.sort_by(|a, b| {
        natural(&a.name.to_lowercase(), &b.name.to_lowercase()).then(a.id.cmp(&b.id))
    });
    Ok(out)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && !id.starts_with(BUILTIN)
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn to_bytes(b: &Block) -> Result<Vec<u8>> {
    let mut v = serde_json::to_vec_pretty(b).expect("block serialises");
    v.push(b'\n');
    if v.len() as u64 > MAX_BYTES {
        return Err(Error::new("too_large", "block too large").with("max", MAX_BYTES / 1024 / 1024));
    }
    Ok(v)
}

pub fn save(dir: &Path, b: &Block, overwrite: bool) -> Result<Block> {
    let mut b = b.clone();
    b.name = b.name.trim().to_string();
    if b.name.is_empty() {
        return Err(Error::required("name"));
    }
    validate(&b)?;
    let all = list(dir)?;
    let lower = b.name.to_lowercase();
    let same = all.blocks.iter().find(|x| x.name.to_lowercase() == lower);
    if let Some(x) = same {
        if !overwrite {
            return Err(Error::new("block_exists", format!("{} exists", x.name))
                .with("name", x.name.clone()));
        }
        b.id = x.id.clone();
    } else {
        if all.blocks.len() + all.skipped.len() >= MAX_FILES {
            return Err(Error::new("library_full", "the block library is full")
                .with("max", MAX_FILES as u64));
        }
        let slug: String = lower
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .take(40)
            .collect();
        let slug = slug.trim_matches('-');
        let slug = if slug.is_empty() { "x" } else { slug };
        let mut n = 1;
        b.id = loop {
            let id = format!("block-{slug}-{n}");
            if !dir.join(format!("{id}.{EXT}")).exists() {
                break id;
            }
            n += 1;
        };
    }
    let data = to_bytes(&b)?;
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, &e))?;
    store::write_atomic(&dir.join(format!("{}.{EXT}", b.id)), &data, false)?;
    Ok(b)
}

pub fn delete(dir: &Path, id: &str) -> Result<()> {
    if !valid_id(id) {
        return Err(Error::not_found("block", id));
    }
    let f = dir.join(format!("{id}.{EXT}"));
    if !f.is_file() {
        return Err(Error::not_found("block", id));
    }
    std::fs::remove_file(&f).map_err(|e| Error::io(&f, &e))
}

pub fn export(path: &Path, b: &Block, overwrite: bool) -> Result<()> {
    validate(b)?;
    store::write_export(path, &to_bytes(b)?, overwrite)
}
