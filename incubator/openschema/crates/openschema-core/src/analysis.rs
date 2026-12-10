use crate::geom::{self, column_of};
use crate::library::{library, Component, Role, SymbolDef};
use crate::model::{End, Page, Project, Scheme, Sym};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Issue {
    pub code: &'static str,
    pub severity: &'static str,
    pub page: Option<String>,
    pub target: &'static str,
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub params: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Net {
    pub id: String,
    pub potentials: Vec<String>,
    pub wires: Vec<String>,
    pub pins: usize,
    pub electrical: bool,
    pub pages: Vec<String>,
    #[serde(skip)]
    pub wire_refs: Vec<(usize, usize)>,
    #[serde(skip)]
    pub key: (usize, u32, i64, i64),
}

#[derive(Debug, Clone, Serialize)]
pub struct Ref {
    pub page: String,
    pub sym: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MirrorLine {
    pub kind: String,
    pub pins: String,
    #[serde(flatten)]
    pub at: Ref,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SymInfo {
    pub tag: String,
    pub full: String,
    pub refs: Vec<Ref>,
    pub mirror: Vec<MirrorLine>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeOwner {
    Pin(usize, usize, usize),
    Free(usize, usize, u8),
}

pub type Polyline = Vec<(f64, f64)>;
type Loc = (usize, usize);

pub struct Ctx<'a> {
    pub p: &'a Project,
    pub defs: Vec<Vec<Option<&'static SymbolDef>>>,
    pub sym_index: Vec<HashMap<&'a str, usize>>,
    pub node_base: Vec<Vec<usize>>,
    pub owners: Vec<NodeOwner>,
    pub wire_ends: Vec<Vec<[usize; 2]>>,
    pub wire_pts: Vec<Vec<Option<Polyline>>>,
    pub node_net: Vec<usize>,
    pub node_wires: Vec<u32>,
    pub nets: Vec<Net>,
    pub wire_net: Vec<Vec<usize>>,
    pub issues: Vec<Issue>,
    pub info: Vec<Vec<SymInfo>>,
}

struct Uf(Vec<usize>);
impl Uf {
    fn find(&mut self, mut a: usize) -> usize {
        while self.0[a] != a {
            self.0[a] = self.0[self.0[a]];
            a = self.0[a];
        }
        a
    }
    fn union(&mut self, a: usize, b: usize) {
        let (x, y) = (self.find(a), self.find(b));
        if x != y {
            if x < y {
                self.0[y] = x
            } else {
                self.0[x] = y
            }
        }
    }
}

pub fn loc(page: &Page, x: f64) -> String {
    format!("/{}.{}", page.number, column_of(x))
}

pub fn sym_name<'a>(s: &'a Sym, d: Option<&'a SymbolDef>) -> &'a str {
    if !s.name.is_empty() {
        return &s.name;
    }
    d.and_then(|d| d.default_name.as_deref()).unwrap_or("")
}

pub fn pin_label(s: &Sym, d: &SymbolDef, pin: &str) -> String {
    match d.pin_index(pin) {
        Some(i) => s
            .pin_labels
            .get(i)
            .filter(|l| !l.is_empty())
            .cloned()
            .unwrap_or_else(|| pin.to_string()),
        None => pin.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn mk(
    code: &'static str,
    severity: &'static str,
    page: &Page,
    target: &'static str,
    id: &str,
    x: f64,
    y: f64,
    v: Value,
) -> Issue {
    Issue {
        code,
        severity,
        page: Some(page.id.clone()),
        target,
        id: id.to_string(),
        x,
        y,
        params: params(v),
    }
}

fn params(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

impl<'a> Ctx<'a> {
    pub fn new(p: &'a Project) -> Ctx<'a> {
        let lib = library();
        let mut c = Ctx {
            p,
            defs: vec![],
            sym_index: vec![],
            node_base: vec![],
            owners: vec![],
            wire_ends: vec![],
            wire_pts: vec![],
            node_net: vec![],
            node_wires: vec![],
            nets: vec![],
            wire_net: vec![],
            issues: vec![],
            info: vec![],
        };
        for (pi, page) in p.pages.iter().enumerate() {
            let mut defs = Vec::with_capacity(page.symbols.len());
            let mut idx = HashMap::with_capacity(page.symbols.len());
            let mut base = Vec::with_capacity(page.symbols.len());
            for (si, s) in page.symbols.iter().enumerate() {
                let d = lib.symbol(&s.symbol);
                if d.is_none() {
                    c.issue(
                        "unknown_symbol",
                        "error",
                        page,
                        "sym",
                        &s.id,
                        s.x,
                        s.y,
                        json!({ "symbol": s.symbol }),
                    );
                }
                if idx.insert(s.id.as_str(), si).is_some() {
                    c.issue(
                        "duplicate_id",
                        "error",
                        page,
                        "sym",
                        &s.id,
                        s.x,
                        s.y,
                        json!({ "key": s.id }),
                    );
                }
                base.push(c.owners.len());
                for k in 0..d.map(|d| d.pins.len()).unwrap_or(0) {
                    c.owners.push(NodeOwner::Pin(pi, si, k));
                }
                defs.push(d);
            }
            c.defs.push(defs);
            c.sym_index.push(idx);
            c.node_base.push(base);
        }
        for (pi, page) in p.pages.iter().enumerate() {
            let mut ends = Vec::with_capacity(page.wires.len());
            let mut pts = Vec::with_capacity(page.wires.len());
            for (wi, w) in page.wires.iter().enumerate() {
                let mut pair = [0usize; 2];
                let mut pos = [None, None];
                for (k, e) in [&w.a, &w.b].into_iter().enumerate() {
                    let found = match e {
                        End::Pin { sym, pin } => {
                            c.sym_index[pi].get(sym.as_str()).copied().and_then(|si| {
                                let d = c.defs[pi][si]?;
                                let pk = d.pin_index(pin)?;
                                Some((
                                    c.node_base[pi][si] + pk,
                                    geom::pin_pos(&page.symbols[si], d, pin),
                                ))
                            })
                        }
                        End::Free { x, y } => {
                            c.issue(
                                "dangling_wire",
                                "error",
                                page,
                                "wire",
                                &w.id,
                                *x,
                                *y,
                                json!({ "end": if k == 0 { "a" } else { "b" } }),
                            );
                            None
                        }
                    };
                    match found {
                        Some((n, pp)) => {
                            pair[k] = n;
                            pos[k] = pp;
                        }
                        None => {
                            if let End::Pin { sym, pin } = e {
                                c.issue(
                                    "broken_reference",
                                    "error",
                                    page,
                                    "wire",
                                    &w.id,
                                    0.0,
                                    0.0,
                                    json!({ "sym": sym, "pin": pin }),
                                );
                            } else if let End::Free { x, y } = e {
                                pos[k] = Some((*x, *y));
                            }
                            pair[k] = c.owners.len();
                            c.owners.push(NodeOwner::Free(pi, wi, k as u8));
                        }
                    }
                }
                ends.push(pair);
                pts.push(match (pos[0], pos[1]) {
                    (Some(a), Some(b)) => Some(geom::route(a, b, w.bend_h)),
                    _ => None,
                });
            }
            c.wire_ends.push(ends);
            c.wire_pts.push(pts);
        }
        c.connect();
        c.cross_refs();
        c.checks();
        c
    }

    #[allow(clippy::too_many_arguments)]
    fn issue(
        &mut self,
        code: &'static str,
        severity: &'static str,
        page: &Page,
        target: &'static str,
        id: &str,
        x: f64,
        y: f64,
        v: Value,
    ) {
        self.issues.push(Issue {
            code,
            severity,
            page: Some(page.id.clone()),
            target,
            id: id.to_string(),
            x,
            y,
            params: params(v),
        });
    }

    pub fn wire_label(&self, pi: usize, wi: usize) -> Option<(f64, f64, bool)> {
        self.wire_pts[pi][wi]
            .as_ref()
            .map(|pts| geom::label_point(pts))
    }

    fn connect(&mut self) {
        let n = self.owners.len();
        let mut uf = Uf((0..n).collect());
        self.node_wires = vec![0; n];
        for ends in &self.wire_ends {
            for e in ends {
                uf.union(e[0], e[1]);
                self.node_wires[e[0]] += 1;
                self.node_wires[e[1]] += 1;
            }
        }
        let mut links: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut pots: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (pi, page) in self.p.pages.iter().enumerate() {
            for (si, s) in page.symbols.iter().enumerate() {
                let Some(d) = self.defs[pi][si] else { continue };
                let base = self.node_base[pi][si];
                for b in &d.bridges {
                    let ids: Vec<usize> = b
                        .iter()
                        .filter_map(|x| d.pin_index(x))
                        .map(|k| base + k)
                        .collect();
                    for w in ids.windows(2) {
                        uf.union(w[0], w[1]);
                    }
                }
                if !page.kind.electrical() || d.pins.is_empty() {
                    continue;
                }
                let name = sym_name(s, Some(d)).trim().to_string();
                match d.role {
                    Role::Link if !name.is_empty() => links.entry(name).or_default().push(base),
                    Role::Potential if !name.is_empty() => pots.entry(name).or_default().push(base),
                    _ => {}
                }
            }
        }
        for v in links.values().chain(pots.values()) {
            for w in v.windows(2) {
                uf.union(w[0], w[1]);
            }
        }
        let mut root_net: HashMap<usize, usize> = HashMap::new();
        let mut node_net = vec![0usize; n];
        let mut nets: Vec<Net> = vec![];
        let mut pins = vec![];
        for (i, slot) in node_net.iter_mut().enumerate() {
            let r = uf.find(i);
            let k = *root_net.entry(r).or_insert_with(|| {
                nets.push(Net {
                    id: String::new(),
                    potentials: vec![],
                    wires: vec![],
                    pins: 0,
                    electrical: false,
                    pages: vec![],
                    wire_refs: vec![],
                    key: (usize::MAX, u32::MAX, i64::MAX, i64::MAX),
                });
                pins.push(BTreeSet::new());
                nets.len() - 1
            });
            *slot = k;
            match self.owners[i] {
                NodeOwner::Pin(pi, si, _) => {
                    nets[k].pins += 1;
                    let page = &self.p.pages[pi];
                    if page.kind.electrical() {
                        nets[k].electrical = true;
                    }
                    let s = &page.symbols[si];
                    if let Some(d) = self.defs[pi][si] {
                        if d.role == Role::Potential && page.kind.electrical() {
                            let name = sym_name(s, Some(d)).trim();
                            if !name.is_empty() {
                                pins[k].insert(name.to_string());
                            }
                        }
                    }
                    let key = (
                        pi,
                        geom::column_of(s.x),
                        (s.y * 1000.0) as i64,
                        (s.x * 1000.0) as i64,
                    );
                    if nets[k].wire_refs.is_empty() && key < nets[k].key {
                        nets[k].key = key;
                    }
                }
                NodeOwner::Free(pi, _, _) => {
                    if self.p.pages[pi].kind.electrical() {
                        nets[k].electrical = true;
                    }
                }
            }
        }
        let mut wire_net = vec![];
        for (pi, page) in self.p.pages.iter().enumerate() {
            let mut v = Vec::with_capacity(page.wires.len());
            for wi in 0..page.wires.len() {
                let k = node_net[self.wire_ends[pi][wi][0]];
                let (x, y, _) = self.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                let key = (
                    pi,
                    geom::column_of(x),
                    (y * 1000.0) as i64,
                    (x * 1000.0) as i64,
                );
                let net = &mut nets[k];
                if net.wire_refs.is_empty() || key < net.key {
                    net.key = key;
                }
                net.wire_refs.push((pi, wi));
                v.push(k);
            }
            wire_net.push(v);
        }
        let mut order: Vec<usize> = (0..nets.len()).collect();
        order.sort_by_key(|&k| (nets[k].wire_refs.is_empty(), nets[k].key));
        let mut remap = vec![0usize; nets.len()];
        for (new, &old) in order.iter().enumerate() {
            remap[old] = new;
        }
        let mut sorted: Vec<Net> = Vec::with_capacity(nets.len());
        for &old in &order {
            let mut net = std::mem::replace(
                &mut nets[old],
                Net {
                    id: String::new(),
                    potentials: vec![],
                    wires: vec![],
                    pins: 0,
                    electrical: false,
                    pages: vec![],
                    wire_refs: vec![],
                    key: (0, 0, 0, 0),
                },
            );
            net.potentials = pins[old].iter().cloned().collect();
            net.wire_refs.sort_by_key(|&(pi, wi)| {
                let (x, y, _) = self.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                (
                    pi,
                    geom::column_of(x),
                    (y * 1000.0) as i64,
                    (x * 1000.0) as i64,
                    wi,
                )
            });
            net.wires = net
                .wire_refs
                .iter()
                .map(|&(pi, wi)| self.p.pages[pi].wires[wi].id.clone())
                .collect();
            let mut pages: Vec<usize> = net.wire_refs.iter().map(|r| r.0).collect();
            pages.dedup();
            net.pages = pages
                .iter()
                .map(|&pi| self.p.pages[pi].id.clone())
                .collect();
            net.id = format!("N{}", sorted.len() + 1);
            sorted.push(net);
        }
        for v in node_net.iter_mut() {
            *v = remap[*v];
        }
        for row in wire_net.iter_mut() {
            for v in row.iter_mut() {
                *v = remap[*v];
            }
        }
        self.nets = sorted;
        self.node_net = node_net;
        self.wire_net = wire_net;
    }

    pub fn component_of(&self, device: Option<&String>) -> Option<&'static Component> {
        let d = self.p.device(device?)?;
        library().component(&d.component)
    }

    fn cross_refs(&mut self) {
        let p = self.p;
        let mut info: Vec<Vec<SymInfo>> = p
            .pages
            .iter()
            .map(|pg| vec![SymInfo::default(); pg.symbols.len()])
            .collect();
        let mut mains: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        let mut seconds: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        let mut overviews: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        let mut links: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        let devices: HashMap<&str, &crate::model::Device> =
            p.devices.iter().map(|d| (d.id.as_str(), d)).collect();
        for (pi, page) in p.pages.iter().enumerate() {
            for (si, s) in page.symbols.iter().enumerate() {
                let Some(d) = self.defs[pi][si] else { continue };
                let dev = s.device.as_deref().and_then(|id| devices.get(id));
                let inf = &mut info[pi][si];
                if let Some(dev) = dev {
                    inf.tag = dev.tag.short_on(page);
                    inf.full = dev.tag.full();
                    if d.role == Role::Terminal {
                        inf.tag = format!("{}:{}", inf.tag, s.name);
                        inf.full = format!("{}:{}", inf.full, s.name);
                    }
                } else if matches!(d.role, Role::Link | Role::Potential) {
                    inf.tag = sym_name(s, Some(d)).to_string();
                } else {
                    inf.tag = s.name.clone();
                }
                if let Some(id) = s.device.as_deref() {
                    match d.role {
                        Role::Main => mains.entry(id).or_default().push((pi, si)),
                        Role::Secondary => seconds.entry(id).or_default().push((pi, si)),
                        Role::Overview => overviews.entry(id).or_default().push((pi, si)),
                        _ => {}
                    }
                }
                if d.role == Role::Link && page.kind.electrical() {
                    let n = sym_name(s, Some(d)).trim().to_string();
                    if !n.is_empty() {
                        links.entry(n).or_default().push((pi, si));
                    }
                }
            }
        }
        let r = |pi: usize, si: usize| -> Ref {
            let page = &p.pages[pi];
            let s = &page.symbols[si];
            Ref {
                page: page.id.clone(),
                sym: s.id.clone(),
                text: loc(page, s.x),
            }
        };
        for (dev, ms) in &mains {
            let Some(&(mp, ms0)) = ms.first() else {
                continue;
            };
            for &(pi, si) in seconds.get(dev).into_iter().flatten() {
                info[pi][si].refs.push(r(mp, ms0));
                let s = &p.pages[pi].symbols[si];
                let d = self.defs[pi][si].unwrap();
                let kind = d.contacts.keys().next().cloned().unwrap_or_default();
                let labels: Vec<String> =
                    d.pins.iter().map(|pin| pin_label(s, d, &pin.n)).collect();
                let pins = labels
                    .chunks(2)
                    .map(|c| c.join("-"))
                    .collect::<Vec<_>>()
                    .join(" ");
                info[mp][ms0].mirror.push(MirrorLine {
                    kind,
                    pins,
                    at: r(pi, si),
                });
            }
            for &(pi, si) in overviews.get(dev).into_iter().flatten() {
                info[pi][si].refs.push(r(mp, ms0));
                info[mp][ms0].refs.push(r(pi, si));
            }
            for &(pi, si) in ms.iter().skip(1) {
                info[pi][si].refs.push(r(mp, ms0));
            }
        }
        for v in links.values() {
            for &(pi, si) in v {
                for &(pj, sj) in v {
                    if (pi, si) != (pj, sj) {
                        let x = r(pj, sj);
                        info[pi][si].refs.push(x);
                    }
                }
            }
        }
        for row in info.iter_mut() {
            for i in row.iter_mut() {
                i.mirror.sort_by(|a, b| {
                    (a.kind.as_str(), a.pins.as_str()).cmp(&(b.kind.as_str(), b.pins.as_str()))
                });
            }
        }
        self.info = info;
        let _ = (seconds, overviews);
    }

    fn checks(&mut self) {
        let p = self.p;
        let mut out: Vec<Issue> = vec![];
        macro_rules! push {
            ($($a:expr),* $(,)?) => { out.push(mk($($a),*)) };
        }
        let with_main: BTreeSet<&str> = p
            .pages
            .iter()
            .enumerate()
            .flat_map(|(pi, page)| {
                page.symbols
                    .iter()
                    .enumerate()
                    .map(move |(si, s)| (pi, si, s))
            })
            .filter(|(pi, si, _)| {
                self.defs[*pi][*si]
                    .map(|d| d.role == Role::Main)
                    .unwrap_or(false)
            })
            .filter_map(|(_, _, s)| s.device.as_deref())
            .collect();
        let mut first_rep: HashMap<&str, (usize, usize)> = HashMap::new();
        let mut mains: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
        let mut terms: BTreeMap<(&str, &str), Vec<(usize, usize)>> = BTreeMap::new();
        let mut used: HashMap<&str, BTreeMap<String, Vec<Loc>>> = HashMap::new();
        let mut link_count: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        let devices: HashMap<&str, &crate::model::Device> =
            p.devices.iter().map(|d| (d.id.as_str(), d)).collect();
        for (pi, page) in p.pages.iter().enumerate() {
            for (si, s) in page.symbols.iter().enumerate() {
                let Some(d) = self.defs[pi][si] else { continue };
                if let Some(id) = s.device.as_deref() {
                    if !devices.contains_key(id) {
                        push!(
                            "unknown_device",
                            "error",
                            page,
                            "sym",
                            &s.id,
                            s.x,
                            s.y,
                            json!({ "key": id })
                        );
                    } else {
                        first_rep.entry(id).or_insert((pi, si));
                        for (k, n) in &d.contacts {
                            let e = used.entry(id).or_default().entry(k.clone()).or_default();
                            for _ in 0..*n {
                                e.push((pi, si));
                            }
                        }
                        match d.role {
                            Role::Main => mains.entry(id).or_default().push((pi, si)),
                            Role::Terminal => terms
                                .entry((id, s.name.as_str()))
                                .or_default()
                                .push((pi, si)),
                            _ => {}
                        }
                    }
                }
                let electrical = page.kind.electrical();
                match d.role {
                    Role::Main | Role::Secondary if s.device.is_none() && electrical => {
                        push!(
                            "no_device",
                            "warning",
                            page,
                            "sym",
                            &s.id,
                            s.x,
                            s.y,
                            json!({})
                        )
                    }
                    Role::Terminal if s.device.is_none() => push!(
                        "no_device",
                        "warning",
                        page,
                        "sym",
                        &s.id,
                        s.x,
                        s.y,
                        json!({})
                    ),
                    Role::Terminal if s.name.trim().is_empty() => {
                        push!(
                            "missing_terminal_number",
                            "warning",
                            page,
                            "sym",
                            &s.id,
                            s.x,
                            s.y,
                            json!({})
                        )
                    }
                    Role::Link if electrical => {
                        let n = sym_name(s, Some(d)).trim().to_string();
                        if n.is_empty() {
                            push!(
                                "dangling_link",
                                "warning",
                                page,
                                "sym",
                                &s.id,
                                s.x,
                                s.y,
                                json!({ "name": "" })
                            );
                        } else {
                            link_count.entry(n).or_default().push((pi, si));
                        }
                    }
                    Role::Potential if sym_name(s, Some(d)).trim().is_empty() => {
                        push!(
                            "unnamed_potential",
                            "warning",
                            page,
                            "sym",
                            &s.id,
                            s.x,
                            s.y,
                            json!({})
                        )
                    }
                    _ => {}
                }
                if electrical && d.role != Role::Overview {
                    let base = self.node_base[pi][si];
                    for (k, pin) in d.pins.iter().enumerate() {
                        if self.node_wires[base + k] == 0 {
                            let (x, y) = geom::place(s, pin.x, pin.y);
                            let sev = if d.role == Role::Terminal {
                                "info"
                            } else {
                                "warning"
                            };
                            push!(
                                "unconnected_pin",
                                sev,
                                page,
                                "sym",
                                &s.id,
                                x,
                                y,
                                json!({ "pin": pin_label(s, d, &pin.n), "tag": self.info[pi][si].tag })
                            );
                        }
                    }
                }
                if d.role == Role::Secondary {
                    let ok = s
                        .device
                        .as_deref()
                        .map(|id| with_main.contains(id))
                        .unwrap_or(true);
                    if !ok {
                        push!(
                            "contact_without_main",
                            "error",
                            page,
                            "sym",
                            &s.id,
                            s.x,
                            s.y,
                            json!({ "tag": self.info[pi][si].full })
                        );
                    }
                }
            }
        }
        for (n, v) in &link_count {
            if v.len() == 1 {
                let (pi, si) = v[0];
                let s = &p.pages[pi].symbols[si];
                push!(
                    "dangling_link",
                    "warning",
                    &p.pages[pi],
                    "sym",
                    &s.id,
                    s.x,
                    s.y,
                    json!({ "name": n })
                );
            }
        }
        let mut by_tag: BTreeMap<String, Vec<&crate::model::Device>> = BTreeMap::new();
        for d in &p.devices {
            let t = d.tag.full();
            if !t.is_empty() {
                by_tag.entry(t).or_default().push(d);
            }
        }
        for c in &p.cables {
            let t = c.tag.full();
            if !t.is_empty() && by_tag.contains_key(&t) {
                if let Some(&(pi, si)) =
                    by_tag[&t].iter().find_map(|d| first_rep.get(d.id.as_str()))
                {
                    let s = &p.pages[pi].symbols[si];
                    push!(
                        "duplicate_identifier",
                        "error",
                        &p.pages[pi],
                        "sym",
                        &s.id,
                        s.x,
                        s.y,
                        json!({ "tag": t })
                    );
                }
            }
        }
        let mut cable_tags: BTreeMap<String, usize> = BTreeMap::new();
        for c in &p.cables {
            let t = c.tag.full();
            if !t.is_empty() {
                *cable_tags.entry(t).or_default() += 1;
            }
        }
        for (t, n) in &cable_tags {
            if *n > 1 {
                out.push(Issue {
                    code: "duplicate_cable",
                    severity: "error",
                    page: None,
                    target: "cable",
                    id: t.clone(),
                    x: 0.0,
                    y: 0.0,
                    params: params(json!({ "tag": t })),
                });
            }
        }
        for (t, ds) in &by_tag {
            if ds.len() < 2 {
                continue;
            }
            let mut reported = false;
            for d in ds.iter().skip(1) {
                if let Some(&(pi, si)) = first_rep.get(d.id.as_str()) {
                    let s = &p.pages[pi].symbols[si];
                    push!(
                        "duplicate_identifier",
                        "error",
                        &p.pages[pi],
                        "sym",
                        &s.id,
                        s.x,
                        s.y,
                        json!({ "tag": t })
                    );
                    reported = true;
                }
            }
            if !reported {
                out.push(Issue {
                    code: "duplicate_identifier",
                    severity: "error",
                    page: None,
                    target: "device",
                    id: ds[1].id.clone(),
                    x: 0.0,
                    y: 0.0,
                    params: params(json!({ "tag": t })),
                });
            }
        }
        for (id, v) in &mains {
            if v.len() > 1 {
                for &(pi, si) in v.iter().skip(1) {
                    let s = &p.pages[pi].symbols[si];
                    push!(
                        "multiple_main",
                        "error",
                        &p.pages[pi],
                        "sym",
                        &s.id,
                        s.x,
                        s.y,
                        json!({ "tag": devices[id].tag.full() })
                    );
                }
            }
        }
        for ((id, num), v) in &terms {
            if v.len() > 1 && !num.is_empty() {
                for &(pi, si) in v.iter().skip(1) {
                    let s = &p.pages[pi].symbols[si];
                    push!(
                        "duplicate_terminal",
                        "error",
                        &p.pages[pi],
                        "sym",
                        &s.id,
                        s.x,
                        s.y,
                        json!({ "tag": format!("{}:{}", devices[id].tag.full(), num) })
                    );
                }
            }
        }
        for d in &p.devices {
            let Some(reps) = used.get(d.id.as_str()) else {
                if d.component.is_empty() {
                    continue;
                }
                if library().component(&d.component).is_none() {
                    if let Some(&(pi, si)) = first_rep.get(d.id.as_str()) {
                        let s = &p.pages[pi].symbols[si];
                        push!(
                            "unknown_component",
                            "warning",
                            &p.pages[pi],
                            "sym",
                            &s.id,
                            s.x,
                            s.y,
                            json!({ "component": d.component, "tag": d.tag.full() })
                        );
                    }
                }
                continue;
            };
            match library().component(&d.component) {
                None if d.component.is_empty() => {
                    if let Some(&(pi, si)) = first_rep.get(d.id.as_str()) {
                        let s = &p.pages[pi].symbols[si];
                        push!(
                            "no_component",
                            "info",
                            &p.pages[pi],
                            "sym",
                            &s.id,
                            s.x,
                            s.y,
                            json!({ "tag": d.tag.full() })
                        );
                    }
                }
                None => {
                    if let Some(&(pi, si)) = first_rep.get(d.id.as_str()) {
                        let s = &p.pages[pi].symbols[si];
                        push!(
                            "unknown_component",
                            "warning",
                            &p.pages[pi],
                            "sym",
                            &s.id,
                            s.x,
                            s.y,
                            json!({ "component": d.component, "tag": d.tag.full() })
                        );
                    }
                }
                Some(c) => {
                    for (kind, list) in reps {
                        let allowed = c.contacts.get(kind).copied().unwrap_or(0) as usize;
                        if list.len() > allowed {
                            let (pi, si) = list[allowed];
                            let s = &p.pages[pi].symbols[si];
                            push!(
                                "too_many_contacts",
                                "error",
                                &p.pages[pi],
                                "sym",
                                &s.id,
                                s.x,
                                s.y,
                                json!({ "tag": d.tag.full(), "kind": kind, "used": list.len(), "allowed": allowed })
                            );
                        }
                    }
                }
            }
        }
        for net in &self.nets {
            if net.potentials.len() > 1 && net.electrical {
                let (pi, wi) = net.wire_refs.first().copied().unwrap_or((usize::MAX, 0));
                if pi != usize::MAX {
                    let (x, y, _) = self.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                    let w = &p.pages[pi].wires[wi];
                    push!(
                        "short_circuit",
                        "error",
                        &p.pages[pi],
                        "wire",
                        &w.id,
                        x,
                        y,
                        json!({ "names": net.potentials.join(", "), "net": net.id })
                    );
                }
            }
        }
        let mut cores: BTreeMap<(&str, &str), Vec<(usize, usize)>> = BTreeMap::new();
        let mut numbers: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        let mut locked: HashMap<usize, BTreeSet<&str>> = HashMap::new();
        let mut first_wire: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for (pi, page) in p.pages.iter().enumerate() {
            for (wi, w) in page.wires.iter().enumerate() {
                let (x, y, _) = self.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                if let Some(cr) = &w.core {
                    match p.cable(&cr.cable) {
                        None => push!(
                            "unknown_cable",
                            "error",
                            page,
                            "wire",
                            &w.id,
                            x,
                            y,
                            json!({ "key": cr.cable })
                        ),
                        Some(c) if !c.cores.iter().any(|k| k == &cr.core) => {
                            push!(
                                "unknown_core",
                                "error",
                                page,
                                "wire",
                                &w.id,
                                x,
                                y,
                                json!({ "tag": c.tag.full(), "core": cr.core })
                            )
                        }
                        Some(_) => cores
                            .entry((cr.cable.as_str(), cr.core.as_str()))
                            .or_default()
                            .push((pi, wi)),
                    }
                }
                if !page.kind.electrical() {
                    continue;
                }
                if let Some(n) = w.number.as_deref().filter(|n| !n.is_empty()) {
                    let net = self.wire_net[pi][wi];
                    numbers.entry(n).or_default().insert(net);
                    first_wire.entry(n).or_insert((pi, wi));
                    if w.locked {
                        locked.entry(net).or_default().insert(n);
                    }
                }
            }
        }
        for ((cable, core), v) in &cores {
            if v.len() > 1 {
                let c = p.cable(cable).unwrap();
                for &(pi, wi) in v.iter().skip(1) {
                    let (x, y, _) = self.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                    push!(
                        "core_overuse",
                        "error",
                        &p.pages[pi],
                        "wire",
                        &p.pages[pi].wires[wi].id,
                        x,
                        y,
                        json!({ "tag": c.tag.full(), "core": core, "count": v.len() })
                    );
                }
            }
        }
        let per_wire = p.numbering.scheme == Scheme::Wire;
        for (n, nets) in &numbers {
            if nets.len() > 1 && !per_wire {
                let (pi, wi) = first_wire[n];
                let (x, y, _) = self.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                push!(
                    "duplicate_wire_number",
                    "warning",
                    &p.pages[pi],
                    "wire",
                    &p.pages[pi].wires[wi].id,
                    x,
                    y,
                    json!({ "number": n, "count": nets.len() })
                );
            }
        }
        let mut locked_sorted: Vec<_> = locked.into_iter().filter(|(_, v)| v.len() > 1).collect();
        locked_sorted.sort_by_key(|(k, _)| *k);
        if !per_wire {
            for (net, v) in locked_sorted {
                if let Some(&(pi, wi)) = self.nets[net].wire_refs.first() {
                    let (x, y, _) = self.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                    let names: Vec<&str> = v.into_iter().collect();
                    push!(
                        "locked_number_conflict",
                        "warning",
                        &p.pages[pi],
                        "wire",
                        &p.pages[pi].wires[wi].id,
                        x,
                        y,
                        json!({ "numbers": names.join(", ") })
                    );
                }
            }
        }
        self.issues.extend(out);
        let rank = |s: &str| match s {
            "error" => 0,
            "warning" => 1,
            _ => 2,
        };
        let order: HashMap<&str, usize> = p
            .pages
            .iter()
            .enumerate()
            .map(|(i, pg)| (pg.id.as_str(), i))
            .collect();
        self.issues.sort_by(|a, b| {
            let pa = a
                .page
                .as_deref()
                .and_then(|x| order.get(x))
                .copied()
                .unwrap_or(usize::MAX);
            let pb = b
                .page
                .as_deref()
                .and_then(|x| order.get(x))
                .copied()
                .unwrap_or(usize::MAX);
            (rank(a.severity), pa, a.code)
                .cmp(&(rank(b.severity), pb, b.code))
                .then(a.y.total_cmp(&b.y))
                .then(a.x.total_cmp(&b.x))
        });
    }

    pub fn end_desc(&self, pi: usize, wi: usize, k: usize) -> String {
        let node = self.wire_ends[pi][wi][k];
        match self.owners[node] {
            NodeOwner::Pin(pi, si, pk) => {
                let s = &self.p.pages[pi].symbols[si];
                let d = self.defs[pi][si].unwrap();
                let i = &self.info[pi][si];
                match d.role {
                    Role::Junction => "•".into(),
                    Role::Link | Role::Potential => i.tag.clone(),
                    Role::Terminal => i.full.clone(),
                    _ => {
                        let tag = if i.full.is_empty() {
                            format!("({})", s.symbol)
                        } else {
                            i.full.clone()
                        };
                        format!("{}:{}", tag, pin_label(s, d, &d.pins[pk].n))
                    }
                }
            }
            NodeOwner::Free(..) => "–".into(),
        }
    }

    pub fn summary(&self) -> Value {
        let count = |s: &str| self.issues.iter().filter(|i| i.severity == s).count();
        json!({
            "pages": self.p.pages.len(),
            "symbols": self.p.symbol_count(),
            "wires": self.p.wire_count(),
            "devices": self.p.devices.len(),
            "cables": self.p.cables.len(),
            "nets": self.nets.iter().filter(|n| n.electrical && !n.wire_refs.is_empty()).count(),
            "errors": count("error"),
            "warnings": count("warning"),
            "infos": count("info"),
            "numbered": self.p.pages.iter().filter(|pg| pg.kind.electrical()).flat_map(|pg| &pg.wires).filter(|w| w.number.as_deref().is_some_and(|n| !n.is_empty())).count(),
            "electrical_wires": self.p.pages.iter().filter(|pg| pg.kind.electrical()).map(|pg| pg.wires.len()).sum::<usize>(),
        })
    }

    pub fn to_json(&self, with_nets: bool) -> Value {
        let mut syms = Map::new();
        for (pi, page) in self.p.pages.iter().enumerate() {
            for (si, s) in page.symbols.iter().enumerate() {
                let i = &self.info[pi][si];
                if i.tag.is_empty() && i.refs.is_empty() && i.mirror.is_empty() {
                    continue;
                }
                syms.insert(s.id.clone(), serde_json::to_value(i).unwrap());
            }
        }
        let mut wn = Map::new();
        for (pi, page) in self.p.pages.iter().enumerate() {
            for (wi, w) in page.wires.iter().enumerate() {
                wn.insert(w.id.clone(), json!(self.wire_net[pi][wi]));
            }
        }
        let nets: Vec<Value> = if with_nets {
            self.nets
                .iter()
                .filter(|n| !n.wire_refs.is_empty())
                .map(|n| serde_json::to_value(n).unwrap())
                .collect()
        } else {
            vec![]
        };
        let net_meta: Vec<Value> = self
            .nets
            .iter()
            .map(|n| {
                json!([
                    n.id,
                    n.potentials.first().cloned().unwrap_or_default(),
                    n.potentials.len() > 1
                ])
            })
            .collect();
        json!({
            "stats": self.summary(),
            "symbols": syms,
            "wire_net": wn,
            "net_meta": net_meta,
            "nets": nets,
            "checks": self.issues,
        })
    }
}

pub fn analyze(p: &Project) -> Ctx<'_> {
    Ctx::new(p)
}
