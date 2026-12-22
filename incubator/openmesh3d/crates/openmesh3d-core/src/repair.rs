use crate::analysis::{degenerate_faces, duplicate_faces};
use crate::geom::*;
use crate::mesh::Mesh;
use crate::topo::{Loop, Topo, UnionFind};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Unfilled {
    pub edges: usize,
    pub reason: String,
    pub center: V3,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub op: String,
    pub vertices_before: usize,
    pub vertices_after: usize,
    pub faces_before: usize,
    pub faces_after: usize,
    pub merged_vertices: usize,
    pub removed_vertices: usize,
    pub split_vertices: usize,
    pub removed_faces: usize,
    pub added_faces: usize,
    pub flipped_faces: usize,
    pub moved_vertices: usize,
    pub holes_filled: usize,
    pub unfilled: Vec<Unfilled>,
    pub shells_removed: usize,
    pub conflicts: usize,
    pub notes: Vec<String>,
}

impl Change {
    pub fn start(op: &str, m: &Mesh) -> Change {
        Change {
            op: op.into(),
            vertices_before: m.nv(),
            faces_before: m.nf(),
            ..Default::default()
        }
    }
    pub fn finish(mut self, m: &Mesh) -> Change {
        self.vertices_after = m.nv();
        self.faces_after = m.nf();
        self
    }
    pub fn changed(&self) -> bool {
        self.vertices_before != self.vertices_after
            || self.faces_before != self.faces_after
            || self.merged_vertices
                + self.removed_faces
                + self.added_faces
                + self.flipped_faces
                + self.moved_vertices
                + self.split_vertices
                > 0
    }
    pub fn absorb(&mut self, o: &Change) {
        self.merged_vertices += o.merged_vertices;
        self.removed_vertices += o.removed_vertices;
        self.split_vertices += o.split_vertices;
        self.removed_faces += o.removed_faces;
        self.added_faces += o.added_faces;
        self.flipped_faces += o.flipped_faces;
        self.moved_vertices += o.moved_vertices;
        self.holes_filled += o.holes_filled;
        self.unfilled.extend(o.unfilled.iter().cloned());
        self.shells_removed += o.shells_removed;
        self.conflicts += o.conflicts;
        self.notes.extend(o.notes.iter().cloned());
    }
}

pub struct WeldMap {
    pub map: Vec<u32>,
    pub merged: usize,
}

pub fn weld_map(m: &Mesh, tol: f64) -> WeldMap {
    let n = m.nv();
    let mut map: Vec<u32> = (0..n as u32).collect();
    let mut merged = 0;
    if tol <= 0.0 {
        let mut seen: HashMap<[u64; 3], u32> = HashMap::with_capacity(n);
        for (i, p) in m.v.iter().enumerate() {
            let k = [
                (p[0] + 0.0).to_bits(),
                (p[1] + 0.0).to_bits(),
                (p[2] + 0.0).to_bits(),
            ];
            let r = *seen.entry(k).or_insert(i as u32);
            if r != i as u32 {
                map[i] = r;
                merged += 1;
            }
        }
        return WeldMap { map, merged };
    }
    let cell = |p: V3| -> [i64; 3] {
        [
            (p[0] / tol).floor() as i64,
            (p[1] / tol).floor() as i64,
            (p[2] / tol).floor() as i64,
        ]
    };
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::with_capacity(n);
    let t2 = tol * tol;
    for i in 0..n {
        let p = m.v[i];
        let c = cell(p);
        let mut found = None;
        'outer: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(l) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        for &r in l {
                            if dist2(m.v[r as usize], p) <= t2 {
                                found = Some(r);
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }
        match found {
            Some(r) => {
                map[i] = r;
                merged += 1;
            }
            None => grid.entry(c).or_default().push(i as u32),
        }
    }
    WeldMap { map, merged }
}

impl WeldMap {
    pub fn apply(&mut self, m: &mut Mesh) -> (usize, usize) {
        for t in m.f.iter_mut() {
            for i in t.iter_mut() {
                *i = self.map[*i as usize];
            }
        }
        let keep: Vec<bool> =
            m.f.iter()
                .map(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
                .collect();
        let removed = m.retain_faces(&keep);
        let rv = m.compact();
        (removed, rv)
    }
}

pub fn weld(m: &mut Mesh, tol: f64) -> Change {
    let mut c = Change::start("weld", m);
    let mut w = weld_map(m, tol);
    c.merged_vertices = w.merged;
    let (rf, rv) = w.apply(m);
    c.removed_faces = rf;
    c.removed_vertices = rv;
    c.finish(m)
}

pub fn remove_degenerate(m: &mut Mesh, rel: f64) -> Change {
    let mut c = Change::start("remove_degenerate", m);
    let diag = m.bbox().diag().max(1e-300);
    let ltol = 1e-6 * diag;
    for _round in 0..10 {
        let deg = degenerate_faces(m, rel);
        if deg.is_empty() {
            break;
        }
        let topo = Topo::build(m);
        let mut remove = vec![false; m.nf()];
        let mut touched = HashSet::new();
        let mut uf = UnionFind::new(m.nv());
        let mut new_faces = vec![];
        let mut progress = false;
        for &fi in &deg {
            let f = fi as usize;
            let t = m.f[f];
            if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
                remove[f] = true;
                progress = true;
                continue;
            }
            if touched.contains(&fi) {
                continue;
            }
            let p = m.tri(f);
            let el = [dist(p[0], p[1]), dist(p[1], p[2]), dist(p[2], p[0])];
            let (kmin, _) =
                el.iter()
                    .enumerate()
                    .fold((0, f64::MAX), |a, (i, &x)| if x < a.1 { (i, x) } else { a });
            if el[kmin] <= ltol {
                uf.union(t[kmin] as usize, t[(kmin + 1) % 3] as usize);
                remove[f] = true;
                touched.insert(fi);
                progress = true;
                continue;
            }
            let (kmax, _) = el
                .iter()
                .enumerate()
                .fold((0, -1.0), |a, (i, &x)| if x > a.1 { (i, x) } else { a });
            let a = t[kmax];
            let b = t[(kmax + 1) % 3];
            let cv = t[(kmax + 2) % 3];
            let e = topo.fe[f][kmax];
            let nb = if e != u32::MAX
                && topo.is_manifold(e as usize)
                && topo.is_consistent(e as usize)
            {
                topo.neighbor(e as usize, fi)
            } else {
                None
            };
            match nb {
                Some(g) if !touched.contains(&g) && !remove[g as usize] => {
                    let tg = m.f[g as usize];
                    let d = *tg.iter().find(|&&x| x != a && x != b).unwrap_or(&tg[0]);
                    remove[f] = true;
                    remove[g as usize] = true;
                    touched.insert(fi);
                    touched.insert(g);
                    let part = m.fpart[g as usize];
                    new_faces.push(([b, cv, d], part));
                    new_faces.push(([cv, a, d], part));
                    progress = true;
                }
                _ => {}
            }
        }
        let had_new = new_faces.len();
        let removed_now = remove.iter().filter(|x| **x).count();
        m.retain_faces(&remove.iter().map(|x| !x).collect::<Vec<_>>());
        for (f, p) in new_faces {
            m.push_face(f, p);
        }
        let mut map: Vec<u32> = (0..m.nv()).map(|i| uf.find(i) as u32).collect();
        let mut merged = 0;
        for (i, r) in map.iter().enumerate() {
            if *r as usize != i {
                merged += 1;
            }
        }
        c.merged_vertices += merged;
        let mut w = WeldMap {
            map: std::mem::take(&mut map),
            merged,
        };
        let (rf, rv) = w.apply(m);
        c.removed_faces += removed_now + rf;
        c.added_faces += had_new;
        c.removed_vertices += rv;
        if !progress {
            let deg = degenerate_faces(m, rel);
            let mut keep = vec![true; m.nf()];
            for d in &deg {
                keep[*d as usize] = false;
            }
            c.removed_faces += m.retain_faces(&keep);
            c.removed_vertices += m.compact();
            if !deg.is_empty() {
                c.notes.push("degenerate_removed_without_neighbor".into());
            }
            break;
        }
    }
    c.finish(m)
}

pub fn remove_duplicates(m: &mut Mesh) -> Change {
    let mut c = Change::start("remove_duplicates", m);
    let d = duplicate_faces(m);
    let mut keep = vec![true; m.nf()];
    for i in d {
        keep[i as usize] = false;
    }
    c.removed_faces = m.retain_faces(&keep);
    c.removed_vertices = m.compact();
    c.finish(m)
}

fn unify_flags(m: &Mesh, topo: &Topo) -> (Vec<bool>, usize) {
    let nf = m.nf();
    let mut flip = vec![false; nf];
    let mut seen = vec![false; nf];
    let mut conflicts = 0;
    for s in 0..nf {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let mut comp = vec![s as u32];
        let mut q = std::collections::VecDeque::from([s as u32]);
        while let Some(f) = q.pop_front() {
            for k in 0..3 {
                let e = topo.fe[f as usize][k];
                if e == u32::MAX || !topo.is_manifold(e as usize) {
                    continue;
                }
                let fs = topo.faces(e as usize);
                let (mine, other) = if fs[0].0 == f {
                    (fs[0], fs[1])
                } else {
                    (fs[1], fs[0])
                };
                let eff_f = mine.1 ^ flip[f as usize];
                let g = other.0 as usize;
                if !seen[g] {
                    seen[g] = true;
                    flip[g] = eff_f == other.1;
                    comp.push(g as u32);
                    q.push_back(g as u32);
                } else if (other.1 ^ flip[g]) == eff_f {
                    conflicts += 1;
                }
            }
        }
        let flipped = comp.iter().filter(|&&f| flip[f as usize]).count();
        if flipped * 2 > comp.len() {
            for f in comp {
                flip[f as usize] = !flip[f as usize];
            }
        }
    }
    (flip, conflicts / 2)
}

pub fn unify_winding(m: &mut Mesh) -> Change {
    let mut c = Change::start("unify_winding", m);
    let topo = Topo::build(m);
    let (flip, conflicts) = unify_flags(m, &topo);
    for (i, f) in flip.iter().enumerate() {
        if *f {
            m.flip(i);
            c.flipped_faces += 1;
        }
    }
    c.conflicts = conflicts;
    if conflicts > 0 {
        c.notes.push("non_orientable".into());
    }
    c.finish(m)
}

pub fn orient_outward(m: &mut Mesh) -> Change {
    let mut c = Change::start("orient_outward", m);
    let u = unify_winding(m);
    c.flipped_faces += u.flipped_faces;
    c.conflicts = u.conflicts;
    c.notes.extend(u.notes);
    let topo = Topo::build(m);
    let (shell, n) = topo.shells(m);
    let vol = crate::analysis::shell_signs(m, &shell, n);
    let mut open = vec![false; n];
    for e in 0..topo.edges.len() {
        if topo.edges[e].count != 2 {
            open[shell[topo.faces(e)[0].0 as usize] as usize] = true;
        }
    }
    let skipped = open.iter().filter(|x| **x).count();
    let mut net = [0usize; 2];
    for i in 0..m.nf() {
        let s = shell[i] as usize;
        if !open[s] && vol[s] < 0.0 {
            m.flip(i);
            net[0] += 1;
        }
    }
    c.flipped_faces += net[0];
    if skipped > 0 {
        c.notes.push(format!("open_shells_skipped:{skipped}"));
    }
    c.finish(m)
}

fn newell(m: &Mesh, l: &[u32]) -> V3 {
    let mut n = [0.0; 3];
    for i in 0..l.len() {
        let a = m.v[l[i] as usize];
        let b = m.v[l[(i + 1) % l.len()] as usize];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

fn ear_clip(pts: &[[f64; 2]], forbidden: &dyn Fn(usize, usize) -> bool) -> Option<Vec<[usize; 3]>> {
    let n = pts.len();
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = vec![];
    let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut guard = 0;
    while idx.len() > 3 {
        guard += 1;
        if guard > n * n + 10 {
            return None;
        }
        let k = idx.len();
        let mut best: Option<(usize, f64)> = None;
        for i in 0..k {
            let (pa, pb, pc) = (idx[(i + k - 1) % k], idx[i], idx[(i + 1) % k]);
            let (a, b, c) = (pts[pa], pts[pb], pts[pc]);
            let cr = cross(a, b, c);
            if cr <= 0.0 || forbidden(pa, pc) {
                continue;
            }
            let inside = idx.iter().any(|&q| {
                if q == pa || q == pb || q == pc {
                    return false;
                }
                let p = pts[q];
                cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0
            });
            if inside {
                continue;
            }
            let quality = {
                let l = |x: [f64; 2], y: [f64; 2]| (x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2);
                cr / (l(a, b) + l(b, c) + l(c, a)).max(1e-300)
            };
            if best.map(|b| quality > b.1).unwrap_or(true) {
                best = Some((i, quality));
            }
        }
        let (i, _) = best?;
        let k = idx.len();
        out.push([idx[(i + k - 1) % k], idx[i], idx[(i + 1) % k]]);
        idx.remove(i);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    Some(out)
}

fn min_area(
    m: &Mesh,
    l: &[u32],
    forbidden: &dyn Fn(usize, usize) -> bool,
) -> Option<Vec<[usize; 3]>> {
    let n = l.len();
    let p = |i: usize| m.v[l[i] as usize];
    let mut w = vec![f64::INFINITY; n * n];
    let mut o = vec![usize::MAX; n * n];
    for i in 0..n - 1 {
        w[i * n + i + 1] = 0.0;
    }
    for gap in 2..n {
        for i in 0..n - gap {
            let k = i + gap;
            if !(i == 0 && k == n - 1) && forbidden(i, k) {
                continue;
            }
            for mid in i + 1..k {
                let a = w[i * n + mid];
                let b = w[mid * n + k];
                if !a.is_finite() || !b.is_finite() {
                    continue;
                }
                let c = a + b + tri_area(p(i), p(mid), p(k));
                if c < w[i * n + k] {
                    w[i * n + k] = c;
                    o[i * n + k] = mid;
                }
            }
        }
    }
    if !w[n - 1].is_finite() {
        return None;
    }
    let mut out = vec![];
    let mut st = vec![(0usize, n - 1)];
    while let Some((i, k)) = st.pop() {
        if k - i < 2 {
            continue;
        }
        let mid = o[i * n + k];
        if mid == usize::MAX {
            return None;
        }
        out.push([i, mid, k]);
        st.push((i, mid));
        st.push((mid, k));
    }
    Some(out)
}

pub fn fill_loop(
    m: &Mesh,
    l: &Loop,
    edges: &HashSet<(u32, u32)>,
    max_edges: usize,
) -> Result<Vec<[u32; 3]>, String> {
    if !l.closed {
        return Err("open_chain".into());
    }
    if l.complex {
        return Err("non_simple_loop".into());
    }
    let n = l.verts.len();
    if n < 3 {
        return Err("too_few_edges".into());
    }
    if n > max_edges {
        return Err("too_large".into());
    }
    if n == 3 {
        return Ok(vec![[l.verts[0], l.verts[1], l.verts[2]]]);
    }
    let lv = &l.verts;
    let has = |a: u32, b: u32| edges.contains(&(a.min(b), a.max(b)));
    let forbidden = |i: usize, k: usize| {
        let d = (i as isize - k as isize).unsigned_abs();
        d != 1 && d != n - 1 && has(lv[i], lv[k])
    };
    let nrm = newell(m, lv);
    let mut planar = false;
    if len(nrm) > 0.0 {
        let nn = norm(nrm);
        let c = mul(
            lv.iter().fold([0.0; 3], |a, &v| add(a, m.v[v as usize])),
            1.0 / n as f64,
        );
        let dev = lv
            .iter()
            .map(|&v| dot(sub(m.v[v as usize], c), nn).abs())
            .fold(0.0, f64::max);
        let size = lv
            .iter()
            .map(|&v| dist(m.v[v as usize], c))
            .fold(0.0, f64::max)
            .max(1e-300);
        planar = dev <= 0.05 * size;
        if planar {
            let (u, v) = plane_basis(nn);
            let pts: Vec<[f64; 2]> = lv
                .iter()
                .map(|&x| {
                    let p = sub(m.v[x as usize], c);
                    [dot(p, u), dot(p, v)]
                })
                .collect();
            if let Some(t) = ear_clip(&pts, &forbidden) {
                return Ok(t
                    .into_iter()
                    .map(|[a, b, c]| [lv[a], lv[b], lv[c]])
                    .collect());
            }
        }
    }
    if n > 400 {
        return Err(if planar {
            "ear_clipping_failed".into()
        } else {
            "too_large".into()
        });
    }
    match min_area(m, lv, &forbidden) {
        Some(t) => Ok(t
            .into_iter()
            .map(|[a, b, c]| [lv[a], lv[b], lv[c]])
            .collect()),
        None => Err("no_valid_triangulation".into()),
    }
}

pub fn fill_holes(m: &mut Mesh, max_edges: usize) -> Change {
    let mut c = Change::start("fill_holes", m);
    let topo = Topo::build(m);
    let loops = topo.boundary_loops(m);
    let mut edges: HashSet<(u32, u32)> = topo.edges.iter().map(|e| (e.a, e.b)).collect();
    for l in &loops {
        let center = mul(
            l.verts
                .iter()
                .fold([0.0; 3], |a, &v| add(a, m.v[v as usize])),
            1.0 / l.verts.len().max(1) as f64,
        );
        match fill_loop(m, l, &edges, max_edges) {
            Ok(tris) => {
                let part = topo.faces(l.edges[0])[0].0;
                let part = m.fpart[part as usize];
                for t in tris {
                    for k in 0..3 {
                        let (a, b) = (t[k], t[(k + 1) % 3]);
                        edges.insert((a.min(b), a.max(b)));
                    }
                    m.push_face(t, part);
                    c.added_faces += 1;
                }
                c.holes_filled += 1;
            }
            Err(reason) => c.unfilled.push(Unfilled {
                edges: l.edges.len(),
                reason,
                center,
            }),
        }
    }
    c.finish(m)
}

pub fn remove_small_shells(m: &mut Mesh, max_faces: usize, keep_largest_only: bool) -> Change {
    let mut c = Change::start("remove_small_shells", m);
    let topo = Topo::build(m);
    let (shell, n) = topo.shells(m);
    let mut cnt = vec![0usize; n];
    for &s in &shell {
        cnt[s as usize] += 1;
    }
    let largest = (0..n).max_by_key(|&s| cnt[s]);
    let drop: Vec<bool> = (0..n)
        .map(|s| {
            if keep_largest_only {
                Some(s) != largest
            } else {
                cnt[s] <= max_faces
            }
        })
        .collect();
    c.shells_removed = drop.iter().filter(|x| **x).count();
    if c.shells_removed == n && n > 0 {
        c.shells_removed = 0;
        c.notes.push("would_remove_everything".into());
        return c.finish(m);
    }
    let keep: Vec<bool> = shell.iter().map(|&s| !drop[s as usize]).collect();
    c.removed_faces = m.retain_faces(&keep);
    c.removed_vertices = m.compact();
    c.finish(m)
}

pub fn make_manifold(m: &mut Mesh) -> Change {
    let mut c = Change::start("make_manifold", m);
    let topo = Topo::build(m);
    let fans = topo.vertex_fans(m);
    let mut had_normals = m.normals.take();
    for (v, groups) in fans.iter().enumerate() {
        for g in groups.iter().skip(1) {
            let nv = m.v.len() as u32;
            m.v.push(m.v[v]);
            if let Some(n) = &mut had_normals {
                n.push(n[v]);
            }
            for &f in g {
                for x in m.f[f as usize].iter_mut() {
                    if *x as usize == v {
                        *x = nv;
                    }
                }
            }
            c.split_vertices += 1;
        }
    }
    m.normals = had_normals;
    let topo = Topo::build(m);
    let nm = topo.nonmanifold_edges();
    if !nm.is_empty() {
        let mut keep = vec![true; m.nf()];
        for e in nm {
            let mut fs: Vec<(u32, bool)> = topo
                .faces(e)
                .iter()
                .copied()
                .filter(|f| keep[f.0 as usize])
                .collect();
            if fs.len() <= 2 {
                continue;
            }
            fs.sort_by(|a, b| {
                m.face_area(b.0 as usize)
                    .partial_cmp(&m.face_area(a.0 as usize))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let first = fs[0];
            let partner = fs
                .iter()
                .skip(1)
                .find(|f| f.1 != first.1)
                .copied()
                .unwrap_or(fs[1]);
            for f in fs {
                if f.0 != first.0 && f.0 != partner.0 {
                    keep[f.0 as usize] = false;
                }
            }
        }
        c.removed_faces = m.retain_faces(&keep);
        c.removed_vertices = m.compact();
        c.notes.push("faces_removed_on_nonmanifold_edges".into());
    }
    c.finish(m)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoOpts {
    pub weld_tolerance: f64,
    pub fill_max_edges: usize,
    pub small_shell_faces: usize,
}

impl Default for AutoOpts {
    fn default() -> Self {
        AutoOpts {
            weld_tolerance: 1e-6,
            fill_max_edges: 1000,
            small_shell_faces: 0,
        }
    }
}

pub fn auto_repair(m: &mut Mesh, o: &AutoOpts) -> (Change, Vec<Change>) {
    let mut c = Change::start("auto", m);
    let mut steps = vec![
        weld(m, o.weld_tolerance),
        remove_degenerate(m, 1e-12),
        remove_duplicates(m),
        make_manifold(m),
    ];
    if o.small_shell_faces > 0 {
        steps.push(remove_small_shells(m, o.small_shell_faces, false));
    }
    steps.push(fill_holes(m, o.fill_max_edges));
    steps.push(orient_outward(m));
    for s in &steps {
        c.absorb(s);
    }
    (c.finish(m), steps)
}
