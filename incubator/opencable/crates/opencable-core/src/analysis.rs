use crate::model::{dist3, Project, RuleKind, Status, Step, StoredRoute};
use crate::round;
use serde::Serialize;
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RouteState {
    Routed,
    Locked,
    NoRoute,
    Invalid,
    Unconnected,
}

#[derive(Debug, Clone, Serialize)]
pub struct CableRoute {
    pub cable: String,
    pub state: RouteState,
    pub nodes: Vec<String>,
    pub steps: Vec<Step>,
    pub path_m: f64,
    pub drop_from_m: f64,
    pub drop_to_m: f64,
    pub reserve_m: f64,
    pub length_m: f64,
    pub over_capacity: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FillState {
    Empty,
    Ok,
    Warn,
    Over,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompLoad {
    pub name: String,
    pub area_mm2: f64,
    pub used_mm2: f64,
    pub fill_percent: f64,
    pub reserve_mm2: f64,
    pub cables: usize,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SegmentLoad {
    pub segment: String,
    pub length_m: f64,
    pub area_mm2: f64,
    pub used_mm2: f64,
    pub fill_percent: f64,
    pub max_percent: f64,
    pub reserve_mm2: f64,
    pub cables: usize,
    pub compartments: Vec<CompLoad>,
    pub state: FillState,
    pub conflict: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub kind: &'static str,
    pub severity: &'static str,
    pub segment: Option<String>,
    pub cables: Vec<String>,
    pub params: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Totals {
    pub cables: usize,
    pub routed: usize,
    pub locked: usize,
    pub no_route: usize,
    pub invalid: usize,
    pub unconnected: usize,
    pub over_capacity: usize,
    pub segments: usize,
    pub segments_over: usize,
    pub segments_warn: usize,
    pub separation: usize,
    pub cable_length_m: f64,
    pub tray_length_m: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Analysis {
    pub routes: Vec<CableRoute>,
    pub segments: Vec<SegmentLoad>,
    pub issues: Vec<Issue>,
    pub totals: Totals,
    pub ms: f64,
}

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.as_bytes(), b.as_bytes());
    loop {
        match (x.first(), y.first()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let nx = x.iter().take_while(|c| c.is_ascii_digit()).count();
                let ny = y.iter().take_while(|c| c.is_ascii_digit()).count();
                let sx = std::str::from_utf8(&x[..nx])
                    .unwrap_or("0")
                    .trim_start_matches('0');
                let sy = std::str::from_utf8(&y[..ny])
                    .unwrap_or("0")
                    .trim_start_matches('0');
                let o = sx.len().cmp(&sy.len()).then_with(|| sx.cmp(sy));
                if o != Ordering::Equal {
                    return o;
                }
                x = &x[nx..];
                y = &y[ny..];
            }
            (Some(c), Some(d)) => {
                let o = c.to_ascii_lowercase().cmp(&d.to_ascii_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x = &x[1..];
                y = &y[1..];
            }
        }
    }
}

struct Comp {
    area: f64,
    allowed: u64,
    used: f64,
    mask: u64,
    cables: Vec<u32>,
}

struct Seg {
    a: usize,
    b: usize,
    len: f64,
    allowed: u64,
    max: f64,
    comps: Vec<Comp>,
}

impl Seg {
    fn mask(&self) -> u64 {
        self.comps.iter().fold(0, |m, c| m | c.mask)
    }
}

#[derive(Clone, Copy)]
struct Want {
    cat: usize,
    area: f64,
}

struct Net {
    pos: Vec<(f64, f64, f64)>,
    adj: Vec<Vec<(u32, u32)>>,
    segs: Vec<Seg>,
    conflict_comp: Vec<u64>,
    conflict_seg: Vec<u64>,
    g: Vec<f64>,
    prev: Vec<u32>,
    stamp: Vec<u32>,
    closed: Vec<u32>,
    gen: u32,
}

#[derive(PartialEq)]
struct Item(f64, u32);
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then_with(|| o.1.cmp(&self.1))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Strict,
    Loose,
    Free,
}

impl Net {
    fn pick(&self, s: usize, w: Want, mode: Mode) -> Option<usize> {
        let seg = &self.segs[s];
        if mode == Mode::Free {
            return Some(0);
        }
        let bit = 1u64 << w.cat;
        if seg.allowed != 0 && seg.allowed & bit == 0 {
            return None;
        }
        if seg.mask() & self.conflict_seg[w.cat] != 0 {
            return None;
        }
        let mut best: Option<(usize, f64)> = None;
        for (i, c) in seg.comps.iter().enumerate() {
            if c.allowed != 0 && c.allowed & bit == 0 {
                continue;
            }
            if c.mask & self.conflict_comp[w.cat] != 0 {
                continue;
            }
            let free = c.area * seg.max - c.used;
            if mode == Mode::Strict && free + 1e-9 < w.area {
                continue;
            }
            if best.map(|(_, f)| free > f).unwrap_or(true) {
                best = Some((i, free));
            }
        }
        best.map(|b| b.0)
    }

    fn search(&mut self, from: usize, to: usize, w: Want, mode: Mode) -> Option<Vec<u32>> {
        if from == to {
            return Some(Vec::new());
        }
        self.gen = self.gen.wrapping_add(1);
        if self.gen == 0 {
            self.stamp.iter_mut().for_each(|s| *s = 0);
            self.closed.iter_mut().for_each(|s| *s = 0);
            self.gen = 1;
        }
        let gen = self.gen;
        let goal = self.pos[to];
        let h = |p: (f64, f64, f64)| dist3(p, goal);
        let mut heap = BinaryHeap::new();
        self.g[from] = 0.0;
        self.stamp[from] = gen;
        self.prev[from] = u32::MAX;
        heap.push(Item(h(self.pos[from]), from as u32));
        while let Some(Item(_, n)) = heap.pop() {
            let n = n as usize;
            if self.closed[n] == gen {
                continue;
            }
            self.closed[n] = gen;
            if n == to {
                let mut path = Vec::new();
                let mut cur = to;
                while cur != from {
                    let s = self.prev[cur];
                    path.push(s);
                    let seg = &self.segs[s as usize];
                    cur = if seg.a == cur { seg.b } else { seg.a };
                }
                path.reverse();
                return Some(path);
            }
            let gn = self.g[n];
            for i in 0..self.adj[n].len() {
                let (s, m) = self.adj[n][i];
                let m = m as usize;
                if self.closed[m] == gen {
                    continue;
                }
                if self.pick(s as usize, w, mode).is_none() {
                    continue;
                }
                let ng = gn + self.segs[s as usize].len;
                if self.stamp[m] != gen || ng < self.g[m] - 1e-12 {
                    self.stamp[m] = gen;
                    self.g[m] = ng;
                    self.prev[m] = s;
                    heap.push(Item(ng + h(self.pos[m]), m as u32));
                }
            }
        }
        None
    }

    fn apply(&mut self, s: usize, comp: usize, w: Want, cable: u32) {
        let c = &mut self.segs[s].comps[comp];
        c.used += w.area;
        c.mask |= 1u64 << w.cat;
        c.cables.push(cable);
    }
}

struct Grid {
    cell: f64,
    map: HashMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    fn new(pos: &[(f64, f64, f64)]) -> Grid {
        let mut g = Grid {
            cell: 5.0,
            map: HashMap::new(),
        };
        for (i, p) in pos.iter().enumerate() {
            g.map.entry(g.key(p.0, p.1)).or_default().push(i);
        }
        g
    }
    fn key(&self, x: f64, y: f64) -> (i64, i64) {
        (
            (x / self.cell).floor() as i64,
            (y / self.cell).floor() as i64,
        )
    }
    fn nearest(&self, pos: &[(f64, f64, f64)], p: (f64, f64, f64)) -> Option<usize> {
        if pos.is_empty() {
            return None;
        }
        let (cx, cy) = self.key(p.0, p.1);
        let mut best: Option<(usize, f64)> = None;
        let max_ring = 1 + self.map.len() as i64;
        for r in 0..max_ring {
            for dx in -r..=r {
                for dy in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    if let Some(v) = self.map.get(&(cx + dx, cy + dy)) {
                        for &i in v {
                            let d = dist3(pos[i], p);
                            if best
                                .map(|b| d < b.1 || (d == b.1 && i < b.0))
                                .unwrap_or(true)
                            {
                                best = Some((i, d));
                            }
                        }
                    }
                }
            }
            if let Some((_, d)) = best {
                if d <= r as f64 * self.cell {
                    break;
                }
            }
        }
        best.map(|b| b.0)
    }
}

fn above(i: usize) -> u64 {
    if i >= 63 {
        0
    } else {
        !((1u64 << (i + 1)) - 1)
    }
}

fn drop_len(e: (f64, f64, f64), n: (f64, f64, f64)) -> f64 {
    ((e.0 - n.0).powi(2) + (e.1 - n.1).powi(2)).sqrt() + (e.2 - n.2).abs()
}

fn issue(kind: &'static str, severity: &'static str) -> Issue {
    Issue {
        kind,
        severity,
        segment: None,
        cables: Vec::new(),
        params: Map::new(),
    }
}

impl Issue {
    fn seg(mut self, s: &str) -> Issue {
        self.segment = Some(s.to_string());
        self
    }
    fn cable(mut self, c: &str) -> Issue {
        self.cables.push(c.to_string());
        self
    }
    fn p(mut self, k: &str, v: impl Into<Value>) -> Issue {
        self.params.insert(k.into(), v.into());
        self
    }
}

pub fn category_index(p: &Project) -> HashMap<String, usize> {
    let mut idx: HashMap<String, usize> = HashMap::new();
    for c in &p.categories {
        let n = idx.len();
        idx.entry(c.id.clone()).or_insert(n);
    }
    for t in &p.cable_types {
        let n = idx.len();
        idx.entry(t.category.clone()).or_insert(n);
    }
    idx
}

pub fn attach_nodes(p: &Project) -> HashMap<String, Option<String>> {
    let pos: Vec<_> = p.nodes.iter().map(|n| n.p()).collect();
    let grid = Grid::new(&pos);
    p.equipment
        .iter()
        .map(|e| {
            let n = match &e.node {
                Some(id) if p.node(id).is_some() => Some(id.clone()),
                _ => grid.nearest(&pos, e.p()).map(|i| p.nodes[i].id.clone()),
            };
            (e.id.clone(), n)
        })
        .collect()
}

pub fn analyse(p: &Project) -> Analysis {
    let t0 = std::time::Instant::now();
    let cat_idx = category_index(p);
    let ncat = cat_idx.len().min(64);
    let cat_names: Vec<String> = {
        let mut v = vec![String::new(); cat_idx.len()];
        for (k, &i) in &cat_idx {
            v[i] = k.clone();
        }
        v
    };
    let bit = |c: &str| {
        cat_idx
            .get(c)
            .filter(|&&i| i < 64)
            .map(|&i| 1u64 << i)
            .unwrap_or(0)
    };
    let mut conflict_comp = vec![0u64; ncat.max(1)];
    let mut conflict_seg = vec![0u64; ncat.max(1)];
    for r in &p.rules {
        let (Some(&a), Some(&b)) = (cat_idx.get(&r.a), cat_idx.get(&r.b)) else {
            continue;
        };
        if a >= 64 || b >= 64 {
            continue;
        }
        conflict_comp[a] |= 1 << b;
        conflict_comp[b] |= 1 << a;
        if r.kind == RuleKind::SeparateSegment {
            conflict_seg[a] |= 1 << b;
            conflict_seg[b] |= 1 << a;
        }
    }
    let node_idx: HashMap<&str, usize> = p
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let seg_idx: HashMap<&str, usize> = p
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect();
    let pos: Vec<_> = p.nodes.iter().map(|n| n.p()).collect();
    let mut adj = vec![Vec::new(); p.nodes.len()];
    let mut segs = Vec::with_capacity(p.segments.len());
    let max_default = p.settings.max_fill_percent / 100.0;
    for (i, s) in p.segments.iter().enumerate() {
        let a = node_idx.get(s.from.as_str()).copied();
        let b = node_idx.get(s.to.as_str()).copied();
        let comps = s
            .comps()
            .iter()
            .map(|c| Comp {
                area: s.comp_area_mm2(c),
                allowed: c.allowed.iter().fold(0, |m, x| m | bit(x)),
                used: 0.0,
                mask: 0,
                cables: Vec::new(),
            })
            .collect();
        let (a, b) = match (a, b) {
            (Some(a), Some(b)) => (a, b),
            _ => (usize::MAX, usize::MAX),
        };
        let len = if a != usize::MAX {
            dist3(pos[a], pos[b])
        } else {
            0.0
        };
        if a != usize::MAX && a != b {
            adj[a].push((i as u32, b as u32));
            adj[b].push((i as u32, a as u32));
        }
        segs.push(Seg {
            a,
            b,
            len,
            allowed: s.allowed.iter().fold(0, |m, x| m | bit(x)),
            max: s.max_fill_percent.map(|m| m / 100.0).unwrap_or(max_default),
            comps,
        });
    }
    let n = p.nodes.len();
    let mut net = Net {
        pos: pos.clone(),
        adj,
        segs,
        conflict_comp,
        conflict_seg,
        g: vec![0.0; n],
        prev: vec![0; n],
        stamp: vec![0; n],
        closed: vec![0; n],
        gen: 0,
    };
    let attach = attach_nodes(p);
    let equip: HashMap<&str, usize> = p
        .equipment
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.as_str(), i))
        .collect();
    let types: HashMap<&str, usize> = p
        .cable_types
        .iter()
        .enumerate()
        .map(|(i, t)| (t.id.as_str(), i))
        .collect();
    let reserve_end = p.settings.reserve_per_end_m;
    let mut issues = Vec::new();
    let mut routes: Vec<Option<CableRoute>> = vec![None; p.cables.len()];

    let blank = |id: &str, state: RouteState, reason: &str| CableRoute {
        cable: id.to_string(),
        state,
        nodes: Vec::new(),
        steps: Vec::new(),
        path_m: 0.0,
        drop_from_m: 0.0,
        drop_to_m: 0.0,
        reserve_m: 0.0,
        length_m: 0.0,
        over_capacity: false,
        reason: Some(reason.to_string()),
    };

    struct Prep {
        want: Want,
        from: usize,
        to: usize,
        drop_from: f64,
        drop_to: f64,
        reserve: f64,
    }
    let mut prep: Vec<Option<Prep>> = Vec::with_capacity(p.cables.len());
    for c in &p.cables {
        let t = types.get(c.type_id.as_str()).map(|&i| &p.cable_types[i]);
        let ef = equip.get(c.from.as_str()).map(|&i| &p.equipment[i]);
        let et = equip.get(c.to.as_str()).map(|&i| &p.equipment[i]);
        let (Some(t), Some(ef), Some(et)) = (t, ef, et) else {
            prep.push(None);
            continue;
        };
        let nf = attach.get(&ef.id).cloned().flatten();
        let nt = attach.get(&et.id).cloned().flatten();
        let (Some(nf), Some(nt)) = (nf, nt) else {
            prep.push(None);
            continue;
        };
        let (from, to) = (node_idx[nf.as_str()], node_idx[nt.as_str()]);
        prep.push(Some(Prep {
            want: Want {
                cat: cat_idx.get(&t.category).copied().unwrap_or(0).min(63),
                area: t.area_mm2(p.settings.area_method),
            },
            from,
            to,
            drop_from: drop_len(ef.p(), pos[from]),
            drop_to: drop_len(et.p(), pos[to]),
            reserve: 2.0 * reserve_end + c.extra_reserve_m,
        }));
    }

    for (ci, c) in p.cables.iter().enumerate() {
        if prep[ci].is_none() {
            let reason = if p.cable_type(&c.type_id).is_none() {
                "unknown_type"
            } else if p.equip(&c.from).is_none() || p.equip(&c.to).is_none() {
                "unknown_equipment"
            } else {
                "no_nodes"
            };
            routes[ci] = Some(blank(&c.id, RouteState::Unconnected, reason));
            issues.push(
                issue("unconnected", "error")
                    .cable(&c.id)
                    .p("reason", reason),
            );
        }
    }

    for (ci, c) in p.cables.iter().enumerate() {
        if c.status == Status::Planned || c.route.is_none() {
            continue;
        }
        let Some(pr) = &prep[ci] else { continue };
        let r = c.route.as_ref().unwrap();
        let mut ok =
            r.nodes.len() == r.steps.len() + 1 || (r.steps.is_empty() && r.nodes.len() <= 1);
        let mut idxs = Vec::new();
        if ok {
            for (k, st) in r.steps.iter().enumerate() {
                match seg_idx.get(st.segment.as_str()) {
                    Some(&si) => {
                        let s = &p.segments[si];
                        let (x, y) = (&r.nodes[k], &r.nodes[k + 1]);
                        if !((s.from == *x && s.to == *y) || (s.from == *y && s.to == *x)) {
                            ok = false;
                            break;
                        }
                        idxs.push((si, st.compartment.min(net.segs[si].comps.len() - 1)));
                    }
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
        }
        if !ok {
            routes[ci] = Some(blank(&c.id, RouteState::Invalid, "network_changed"));
            issues.push(issue("route_invalid", "error").cable(&c.id));
            continue;
        }
        let mut path = 0.0;
        for &(si, comp) in &idxs {
            let w = pr.want;
            let bitc = 1u64 << w.cat;
            let seg = &net.segs[si];
            if (seg.allowed != 0 && seg.allowed & bitc == 0)
                || (seg.comps[comp].allowed != 0 && seg.comps[comp].allowed & bitc == 0)
            {
                issues.push(
                    issue("not_allowed", "error")
                        .seg(&p.segments[si].id)
                        .cable(&c.id)
                        .p(
                            "category",
                            cat_names.get(w.cat).cloned().unwrap_or_default(),
                        ),
                );
            }
            net.apply(si, comp, w, ci as u32);
            path += net.segs[si].len;
        }
        let (df, dt) = match (r.nodes.first(), r.nodes.last()) {
            (Some(a), Some(b)) => {
                let ef = p.equip(&c.from).unwrap().p();
                let et = p.equip(&c.to).unwrap().p();
                (
                    drop_len(
                        ef,
                        pos[node_idx.get(a.as_str()).copied().unwrap_or(pr.from)],
                    ),
                    drop_len(et, pos[node_idx.get(b.as_str()).copied().unwrap_or(pr.to)]),
                )
            }
            _ => (pr.drop_from, pr.drop_to),
        };
        routes[ci] = Some(CableRoute {
            cable: c.id.clone(),
            state: RouteState::Locked,
            nodes: r.nodes.clone(),
            steps: r.steps.clone(),
            path_m: path,
            drop_from_m: df,
            drop_to_m: dt,
            reserve_m: pr.reserve,
            length_m: path + df + dt + pr.reserve,
            over_capacity: false,
            reason: None,
        });
    }

    let mut order: Vec<usize> = (0..p.cables.len())
        .filter(|&i| routes[i].is_none() && prep[i].is_some())
        .collect();
    order.sort_by(|&a, &b| natural_cmp(&p.cables[a].tag, &p.cables[b].tag).then(a.cmp(&b)));
    for ci in order {
        let c = &p.cables[ci];
        let pr = prep[ci].as_ref().unwrap();
        let mut stops = vec![pr.from];
        for w in &c.waypoints {
            if let Some(&i) = node_idx.get(w.as_str()) {
                stops.push(i);
            }
        }
        stops.push(pr.to);
        let modes: &[Mode] = if p.settings.capacity_routing {
            &[Mode::Strict, Mode::Loose]
        } else {
            &[Mode::Loose]
        };
        let mut found = None;
        for &mode in modes {
            let mut all = Vec::new();
            let mut ok = true;
            for k in 0..stops.len() - 1 {
                match net.search(stops[k], stops[k + 1], pr.want, mode) {
                    Some(v) => all.extend(v),
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                found = Some((all, mode));
                break;
            }
        }
        let Some((path, mode)) = found else {
            let mut free_ok = true;
            for k in 0..stops.len() - 1 {
                if net
                    .search(stops[k], stops[k + 1], pr.want, Mode::Free)
                    .is_none()
                {
                    free_ok = false;
                    break;
                }
            }
            let reason = if free_ok { "constraints" } else { "no_path" };
            routes[ci] = Some(blank(&c.id, RouteState::NoRoute, reason));
            issues.push(issue("no_route", "error").cable(&c.id).p("reason", reason));
            continue;
        };
        let over = p.settings.capacity_routing && mode == Mode::Loose;
        let mut steps = Vec::with_capacity(path.len());
        let mut nodes = vec![p.nodes[pr.from].id.clone()];
        let mut cur = pr.from;
        let mut len = 0.0;
        for &s in &path {
            let s = s as usize;
            let comp = net
                .pick(s, pr.want, Mode::Strict)
                .or_else(|| net.pick(s, pr.want, Mode::Loose))
                .unwrap_or(0);
            net.apply(s, comp, pr.want, ci as u32);
            let seg = &net.segs[s];
            cur = if seg.a == cur { seg.b } else { seg.a };
            len += seg.len;
            nodes.push(p.nodes[cur].id.clone());
            steps.push(Step {
                segment: p.segments[s].id.clone(),
                compartment: comp,
            });
        }
        if path.is_empty() {
            nodes = vec![p.nodes[pr.from].id.clone()];
        }
        if over {
            issues.push(issue("over_capacity", "warning").cable(&c.id));
        }
        routes[ci] = Some(CableRoute {
            cable: c.id.clone(),
            state: RouteState::Routed,
            nodes,
            steps,
            path_m: len,
            drop_from_m: pr.drop_from,
            drop_to_m: pr.drop_to,
            reserve_m: pr.reserve,
            length_m: len + pr.drop_from + pr.drop_to + pr.reserve,
            over_capacity: over,
            reason: None,
        });
    }

    let warn_default = p.settings.warn_fill_percent / 100.0;
    let mut loads = Vec::with_capacity(p.segments.len());
    let mut totals = Totals {
        cables: p.cables.len(),
        segments: p.segments.len(),
        ..Totals::default()
    };
    let cat_list = |m: u64| -> Vec<String> {
        (0..64)
            .filter(|i| m & (1u64 << i) != 0)
            .filter_map(|i| cat_names.get(i).cloned())
            .collect()
    };
    for (si, s) in p.segments.iter().enumerate() {
        let seg = &net.segs[si];
        let warn = warn_default.min(seg.max);
        let comps_src = s.comps();
        let mut comps = Vec::new();
        let mut state = FillState::Empty;
        let mut conflict = false;
        let mut area = 0.0;
        let mut used = 0.0;
        let mut count = 0;
        for (k, c) in seg.comps.iter().enumerate() {
            let fill = if c.area > 0.0 { c.used / c.area } else { 0.0 };
            if !c.cables.is_empty() {
                let st = if fill > seg.max + 1e-9 {
                    FillState::Over
                } else if fill > warn + 1e-9 {
                    FillState::Warn
                } else {
                    FillState::Ok
                };
                state = match (state, st) {
                    (FillState::Over, _) | (_, FillState::Over) => FillState::Over,
                    (FillState::Warn, _) | (_, FillState::Warn) => FillState::Warn,
                    _ => FillState::Ok,
                };
            }
            for i in 0..ncat {
                if c.mask & (1 << i) == 0 {
                    continue;
                }
                let clash = c.mask & net.conflict_comp[i] & above(i);
                for j in 0..ncat {
                    if clash & (1 << j) != 0 {
                        conflict = true;
                        let involved: Vec<String> = c
                            .cables
                            .iter()
                            .filter(|&&x| {
                                prep[x as usize]
                                    .as_ref()
                                    .map(|q| q.want.cat == i || q.want.cat == j)
                                    .unwrap_or(false)
                            })
                            .map(|&x| p.cables[x as usize].id.clone())
                            .collect();
                        let mut is = issue("separation", "error")
                            .seg(&s.id)
                            .p(
                                "compartment",
                                comps_src.get(k).map(|c| c.name.clone()).unwrap_or_default(),
                            )
                            .p("a", cat_names[i].clone())
                            .p("b", cat_names[j].clone());
                        is.cables = involved;
                        issues.push(is);
                    }
                }
            }
            area += c.area;
            used += c.used;
            count += c.cables.len();
            comps.push(CompLoad {
                name: comps_src.get(k).map(|c| c.name.clone()).unwrap_or_default(),
                area_mm2: round(c.area, 1),
                used_mm2: round(c.used, 1),
                fill_percent: round(fill * 100.0, 2),
                reserve_mm2: round(c.area * seg.max - c.used, 1),
                cables: c.cables.len(),
                categories: cat_list(c.mask),
            });
        }
        let segmask = seg.mask();
        for i in 0..ncat {
            if segmask & (1 << i) == 0 {
                continue;
            }
            let clash = segmask & net.conflict_seg[i] & above(i);
            for j in 0..ncat {
                if clash & (1 << j) != 0
                    && !seg
                        .comps
                        .iter()
                        .any(|c| c.mask & (1 << i) != 0 && c.mask & (1 << j) != 0)
                {
                    conflict = true;
                    issues.push(
                        issue("separation_segment", "error")
                            .seg(&s.id)
                            .p("a", cat_names[i].clone())
                            .p("b", cat_names[j].clone()),
                    );
                }
            }
        }
        if state == FillState::Over {
            let worst = comps.iter().map(|c| c.fill_percent).fold(0.0, f64::max);
            issues.push(
                issue("overfill", "warning")
                    .seg(&s.id)
                    .p("fill", worst)
                    .p("max", round(seg.max * 100.0, 2)),
            );
            totals.segments_over += 1;
        } else if state == FillState::Warn {
            totals.segments_warn += 1;
        }
        if conflict {
            totals.separation += 1;
        }
        totals.tray_length_m += seg.len;
        loads.push(SegmentLoad {
            segment: s.id.clone(),
            length_m: round(seg.len, 3),
            area_mm2: round(area, 1),
            used_mm2: round(used, 1),
            fill_percent: if area > 0.0 {
                round(used / area * 100.0, 2)
            } else {
                0.0
            },
            max_percent: round(seg.max * 100.0, 2),
            reserve_mm2: round(area * seg.max - used, 1),
            cables: count,
            compartments: comps,
            state,
            conflict,
        });
    }
    let routes: Vec<CableRoute> = routes
        .into_iter()
        .zip(p.cables.iter())
        .map(|(r, c)| r.unwrap_or_else(|| blank(&c.id, RouteState::Unconnected, "unknown")))
        .map(|mut r| {
            r.path_m = round(r.path_m, 3);
            r.drop_from_m = round(r.drop_from_m, 3);
            r.drop_to_m = round(r.drop_to_m, 3);
            r.reserve_m = round(r.reserve_m, 3);
            r.length_m = round(r.length_m, 3);
            r
        })
        .collect();
    for r in &routes {
        match r.state {
            RouteState::Routed => totals.routed += 1,
            RouteState::Locked => totals.locked += 1,
            RouteState::NoRoute => totals.no_route += 1,
            RouteState::Invalid => totals.invalid += 1,
            RouteState::Unconnected => totals.unconnected += 1,
        }
        if r.over_capacity {
            totals.over_capacity += 1;
        }
        totals.cable_length_m += r.length_m;
    }
    totals.cable_length_m = round(totals.cable_length_m, 3);
    totals.tray_length_m = round(totals.tray_length_m, 3);
    Analysis {
        routes,
        segments: loads,
        issues,
        totals,
        ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

pub fn route_all(p: &mut Project) -> (Analysis, Vec<String>) {
    let a = analyse(p);
    let mut affected = Vec::new();
    for (c, r) in p.cables.iter_mut().zip(a.routes.iter()) {
        match r.state {
            RouteState::Routed => {
                let new = StoredRoute {
                    nodes: r.nodes.clone(),
                    steps: r.steps.clone(),
                    length_m: r.length_m,
                    invalid: false,
                };
                if c.route.as_ref() != Some(&new) {
                    if c.route.is_some() {
                        affected.push(c.id.clone());
                    }
                    c.route = Some(new);
                }
            }
            RouteState::Locked => {
                if let Some(s) = &mut c.route {
                    if (s.length_m - r.length_m).abs() > 0.0005 || s.invalid {
                        affected.push(c.id.clone());
                        s.length_m = r.length_m;
                        s.invalid = false;
                    }
                }
            }
            RouteState::Invalid => {
                if let Some(s) = &mut c.route {
                    if !s.invalid {
                        s.invalid = true;
                        affected.push(c.id.clone());
                    }
                }
            }
            RouteState::NoRoute | RouteState::Unconnected => {
                if c.status == Status::Planned && c.route.take().is_some() {
                    affected.push(c.id.clone());
                }
            }
        }
    }
    (a, affected)
}
