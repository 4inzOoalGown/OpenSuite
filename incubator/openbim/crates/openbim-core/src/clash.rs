use crate::geom::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub struct Item<'a> {
    pub key: (usize, u32),
    pub mesh: &'a Tri,
    pub m: Mat4,
    pub aabb: Aabb,
    pub in_a: bool,
    pub in_b: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub tolerance: f64,
    pub clearance: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Hard,
    Clearance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hit {
    pub a: (usize, u32),
    pub b: (usize, u32),
    pub kind: Kind,
    pub value: f64,
    pub point: P3,
    pub region: Aabb,
    pub contained: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stats {
    pub items_a: usize,
    pub items_b: usize,
    pub candidates: usize,
    pub narrow_tests: u64,
    pub below_tolerance: usize,
    pub broad_ms: f64,
    pub narrow_ms: f64,
}

pub fn world_aabb(mesh: &Tri, m: &Mat4) -> Aabb {
    let local = mesh.aabb();
    let mut b = Aabb::EMPTY;
    if local.is_empty() {
        return b;
    }
    for c in local.corners() {
        b.add(m.apply(c));
    }
    b
}

struct World {
    pos: Vec<P3>,
    tris: Vec<[u32; 3]>,
    boxes: Vec<Aabb>,
    closed: bool,
}

fn world(it: &Item) -> World {
    let pos: Vec<P3> = it.mesh.pos.iter().map(|p| it.m.apply(*p)).collect();
    let tris: Vec<[u32; 3]> = it.mesh.idx.as_chunks::<3>().0.to_vec();
    let boxes = tris
        .iter()
        .map(|t| {
            let mut b = Aabb::EMPTY;
            for &i in t {
                b.add(pos[i as usize]);
            }
            b
        })
        .collect();
    World {
        pos,
        tris,
        boxes,
        closed: it.mesh.closed,
    }
}

pub fn run(
    items: &[Item],
    s: &Settings,
    skip: &dyn Fn(&Item, &Item) -> bool,
    progress: &dyn Fn(f64),
) -> (Vec<Hit>, Stats) {
    let t0 = std::time::Instant::now();
    let margin = s.clearance.max(0.0);
    let mut order: Vec<usize> = (0..items.len())
        .filter(|&i| !items[i].aabb.is_empty())
        .collect();
    order.sort_by(|&a, &b| {
        items[a].aabb.min[0]
            .partial_cmp(&items[b].aabb.min[0])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (k, &i) in order.iter().enumerate() {
        let bi = &items[i].aabb;
        for &j in &order[k + 1..] {
            let bj = &items[j].aabb;
            if bj.min[0] > bi.max[0] + margin {
                break;
            }
            if !bi.overlaps(bj, margin) {
                continue;
            }
            let (x, y) = (&items[i], &items[j]);
            let (a, b) = if x.in_a && y.in_b {
                (i, j)
            } else if y.in_a && x.in_b {
                (j, i)
            } else {
                continue;
            };
            if items[a].key == items[b].key || skip(&items[a], &items[b]) {
                continue;
            }
            pairs.push((a, b));
        }
    }
    let mut stats = Stats {
        items_a: items.iter().filter(|i| i.in_a).count(),
        items_b: items.iter().filter(|i| i.in_b).count(),
        candidates: pairs.len(),
        broad_ms: t0.elapsed().as_secs_f64() * 1000.0,
        ..Default::default()
    };
    let t1 = std::time::Instant::now();
    let mut cache: HashMap<usize, World> = HashMap::new();
    let mut hits = Vec::new();
    let total = pairs.len().max(1);
    for (n, (a, b)) in pairs.iter().copied().enumerate() {
        if n % 256 == 0 {
            progress(n as f64 / total as f64);
        }
        cache.entry(a).or_insert_with(|| world(&items[a]));
        cache.entry(b).or_insert_with(|| world(&items[b]));
        let (wa, wb) = (&cache[&a], &cache[&b]);
        let mut tests = 0u64;
        let r = narrow(wa, wb, &items[a].aabb, &items[b].aabb, s, &mut tests);
        stats.narrow_tests += tests;
        match r {
            Narrow::Hit(kind, value, region, contained) => hits.push(Hit {
                a: items[a].key,
                b: items[b].key,
                kind,
                value,
                point: region.center(),
                region,
                contained,
            }),
            Narrow::Below => stats.below_tolerance += 1,
            Narrow::None => {}
        }
        if cache.len() > 4096 {
            cache.clear();
        }
    }
    stats.narrow_ms = t1.elapsed().as_secs_f64() * 1000.0;
    progress(1.0);
    (hits, stats)
}

enum Narrow {
    Hit(Kind, f64, Aabb, bool),
    Below,
    None,
}

fn tri(w: &World, i: usize) -> [P3; 3] {
    let t = w.tris[i];
    [
        w.pos[t[0] as usize],
        w.pos[t[1] as usize],
        w.pos[t[2] as usize],
    ]
}

fn narrow(wa: &World, wb: &World, ba: &Aabb, bb: &Aabb, s: &Settings, tests: &mut u64) -> Narrow {
    let margin = s.clearance.max(0.0) + 1e-6;
    let region = ba.intersection(bb).expand(margin);
    let ta: Vec<usize> = (0..wa.tris.len())
        .filter(|&i| wa.boxes[i].overlaps(&region, 0.0))
        .collect();
    let tb: Vec<usize> = (0..wb.tris.len())
        .filter(|&i| wb.boxes[i].overlaps(&region, 0.0))
        .collect();
    let mut pts: Vec<P3> = Vec::new();
    for &i in &ta {
        for &j in &tb {
            if !wa.boxes[i].overlaps(&wb.boxes[j], 1e-9) {
                continue;
            }
            *tests += 1;
            tri_tri(tri(wa, i), tri(wb, j), &mut pts);
        }
    }
    let inner = ba.intersection(bb).expand(1e-6);
    if !pts.is_empty() {
        let mut reg = Aabb::EMPTY;
        for p in &pts {
            reg.add(*p);
        }
        if wb.closed {
            for p in wa.pos.iter().filter(|p| in_box(p, &inner)).take(512) {
                if inside(p, wb) {
                    reg.add(*p);
                }
            }
        }
        if wa.closed {
            for p in wb.pos.iter().filter(|p| in_box(p, &inner)).take(512) {
                if inside(p, wa) {
                    reg.add(*p);
                }
            }
        }
        let sz = reg.size();
        let pen = sz[0].min(sz[1]).min(sz[2]);
        if pen > s.tolerance {
            return Narrow::Hit(Kind::Hard, pen, reg, false);
        }
        if s.clearance > 0.0 {
            return Narrow::Hit(Kind::Clearance, 0.0, reg, false);
        }
        return Narrow::Below;
    }
    if wb.closed {
        if let Some(p) = wa.pos.first() {
            if in_box(p, bb) && inside(p, wb) {
                let sz = ba.size();
                let pen = sz[0].min(sz[1]).min(sz[2]);
                return if pen > s.tolerance {
                    Narrow::Hit(Kind::Hard, pen, ba.intersection(bb), true)
                } else {
                    Narrow::Below
                };
            }
        }
    }
    if wa.closed {
        if let Some(p) = wb.pos.first() {
            if in_box(p, ba) && inside(p, wa) {
                let sz = bb.size();
                let pen = sz[0].min(sz[1]).min(sz[2]);
                return if pen > s.tolerance {
                    Narrow::Hit(Kind::Hard, pen, ba.intersection(bb), true)
                } else {
                    Narrow::Below
                };
            }
        }
    }
    if s.clearance > 0.0 {
        let mut best = f64::INFINITY;
        let mut bp = ([0.0; 3], [0.0; 3]);
        for &i in &ta {
            for &j in &tb {
                if !wa.boxes[i].overlaps(&wb.boxes[j], s.clearance) {
                    continue;
                }
                *tests += 1;
                let (d, p, q) = tri_dist(tri(wa, i), tri(wb, j));
                if d < best {
                    best = d;
                    bp = (p, q);
                }
            }
        }
        if best < s.clearance {
            let mut reg = Aabb::EMPTY;
            reg.add(bp.0);
            reg.add(bp.1);
            return Narrow::Hit(Kind::Clearance, best, reg, false);
        }
    }
    Narrow::None
}

fn in_box(p: &P3, b: &Aabb) -> bool {
    (0..3).all(|i| p[i] >= b.min[i] && p[i] <= b.max[i])
}

const EPS: f64 = 1e-7;

fn plane_points(t: &[P3; 3], d: [f64; 3]) -> Vec<P3> {
    let mut out: Vec<P3> = Vec::with_capacity(3);
    for i in 0..3 {
        if d[i].abs() <= EPS {
            out.push(t[i]);
        }
    }
    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
        if (d[i] > EPS && d[j] < -EPS) || (d[i] < -EPS && d[j] > EPS) {
            let k = d[i] / (d[i] - d[j]);
            out.push(add(t[i], scale(sub(t[j], t[i]), k)));
        }
    }
    out
}

pub fn tri_tri(a: [P3; 3], b: [P3; 3], out: &mut Vec<P3>) -> bool {
    let Some(nb) = norm(cross(sub(b[1], b[0]), sub(b[2], b[0]))) else {
        return false;
    };
    let da = [
        dot(nb, sub(a[0], b[0])),
        dot(nb, sub(a[1], b[0])),
        dot(nb, sub(a[2], b[0])),
    ];
    if da.iter().all(|&x| x > EPS) || da.iter().all(|&x| x < -EPS) {
        return false;
    }
    let Some(na) = norm(cross(sub(a[1], a[0]), sub(a[2], a[0]))) else {
        return false;
    };
    let db = [
        dot(na, sub(b[0], a[0])),
        dot(na, sub(b[1], a[0])),
        dot(na, sub(b[2], a[0])),
    ];
    if db.iter().all(|&x| x > EPS) || db.iter().all(|&x| x < -EPS) {
        return false;
    }
    if da.iter().all(|x| x.abs() <= EPS) {
        return coplanar(a, b, na, out);
    }
    let sa = plane_points(&a, da);
    let sb = plane_points(&b, db);
    if sa.is_empty() || sb.is_empty() {
        return false;
    }
    let Some(l) = norm(cross(na, nb)) else {
        return false;
    };
    let proj = |v: &Vec<P3>| {
        let mut lo = (f64::INFINITY, v[0]);
        let mut hi = (f64::NEG_INFINITY, v[0]);
        for p in v {
            let t = dot(*p, l);
            if t < lo.0 {
                lo = (t, *p);
            }
            if t > hi.0 {
                hi = (t, *p);
            }
        }
        (lo, hi)
    };
    let (alo, ahi) = proj(&sa);
    let (blo, bhi) = proj(&sb);
    let lo = if alo.0 > blo.0 { alo } else { blo };
    let hi = if ahi.0 < bhi.0 { ahi } else { bhi };
    if lo.0 > hi.0 + EPS {
        return false;
    }
    out.push(lo.1);
    out.push(hi.1);
    true
}

fn coplanar(a: [P3; 3], b: [P3; 3], n: P3, out: &mut Vec<P3>) -> bool {
    let ax = if n[0].abs() > n[1].abs() && n[0].abs() > n[2].abs() {
        (1, 2)
    } else if n[1].abs() > n[2].abs() {
        (0, 2)
    } else {
        (0, 1)
    };
    let p2 = |p: P3| [p[ax.0], p[ax.1]];
    let a2 = a.map(p2);
    let b2 = b.map(p2);
    let mut any = false;
    for i in 0..3 {
        for j in 0..3 {
            if let Some(t) = seg_seg2(a2[i], a2[(i + 1) % 3], b2[j], b2[(j + 1) % 3]) {
                out.push(add(a[i], scale(sub(a[(i + 1) % 3], a[i]), t)));
                any = true;
            }
        }
    }
    for i in 0..3 {
        if pt_in_tri2(a2[i], &b2) {
            out.push(a[i]);
            any = true;
        }
        if pt_in_tri2(b2[i], &a2) {
            out.push(b[i]);
            any = true;
        }
    }
    any
}

fn seg_seg2(p: P2, p2: P2, q: P2, q2: P2) -> Option<f64> {
    let r = [p2[0] - p[0], p2[1] - p[1]];
    let s = [q2[0] - q[0], q2[1] - q[1]];
    let den = r[0] * s[1] - r[1] * s[0];
    if den.abs() < 1e-18 {
        return None;
    }
    let qp = [q[0] - p[0], q[1] - p[1]];
    let t = (qp[0] * s[1] - qp[1] * s[0]) / den;
    let u = (qp[0] * r[1] - qp[1] * r[0]) / den;
    ((-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u)).then_some(t)
}

fn pt_in_tri2(p: P2, t: &[P2; 3]) -> bool {
    let c = |a: P2, b: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let (d1, d2, d3) = (c(t[0], t[1]), c(t[1], t[2]), c(t[2], t[0]));
    let neg = d1 < -1e-12 || d2 < -1e-12 || d3 < -1e-12;
    let pos = d1 > 1e-12 || d2 > 1e-12 || d3 > 1e-12;
    !(neg && pos)
}

fn ray_hits(o: P3, d: P3, w: &World) -> usize {
    let mut n = 0;
    for t in &w.tris {
        let (v0, v1, v2) = (
            w.pos[t[0] as usize],
            w.pos[t[1] as usize],
            w.pos[t[2] as usize],
        );
        let e1 = sub(v1, v0);
        let e2 = sub(v2, v0);
        let p = cross(d, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-14 {
            continue;
        }
        let inv = 1.0 / det;
        let s = sub(o, v0);
        let u = dot(s, p) * inv;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = cross(s, e1);
        let v = dot(d, q) * inv;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        if dot(e2, q) * inv > 1e-9 {
            n += 1;
        }
    }
    n
}

fn inside(p: &P3, w: &World) -> bool {
    let dirs = [
        [0.8017, 0.4493, 0.3943],
        [-0.3311, 0.8712, -0.3626],
        [0.1931, -0.5129, 0.8365],
    ];
    dirs.iter()
        .filter(|d| ray_hits(*p, **d, w) % 2 == 1)
        .count()
        >= 2
}

fn closest_on_tri(p: P3, t: &[P3; 3]) -> P3 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, scale(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, scale(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return add(b, scale(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let den = 1.0 / (va + vb + vc);
    add(a, add(scale(ab, vb * den), scale(ac, vc * den)))
}

fn seg_seg(p1: P3, q1: P3, p2: P3, q2: P3) -> (P3, P3) {
    let d1 = sub(q1, p1);
    let d2 = sub(q2, p2);
    let r = sub(p1, p2);
    let a = dot(d1, d1);
    let e = dot(d2, d2);
    let f = dot(d2, r);
    let (s, t);
    if a <= 1e-18 && e <= 1e-18 {
        return (p1, p2);
    }
    if a <= 1e-18 {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = dot(d1, r);
        if e <= 1e-18 {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = dot(d1, d2);
            let den = a * e - b * b;
            let mut s0 = if den > 1e-18 {
                ((b * f - c * e) / den).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((b - c) / a).clamp(0.0, 1.0);
            }
            s = s0;
            t = t0;
        }
    }
    (add(p1, scale(d1, s)), add(p2, scale(d2, t)))
}

pub fn tri_dist(a: [P3; 3], b: [P3; 3]) -> (f64, P3, P3) {
    let mut best = (f64::INFINITY, a[0], b[0]);
    let mut consider = |p: P3, q: P3| {
        let d = len(sub(p, q));
        if d < best.0 {
            best = (d, p, q);
        }
    };
    for p in a {
        consider(p, closest_on_tri(p, &b));
    }
    for q in b {
        consider(closest_on_tri(q, &a), q);
    }
    for i in 0..3 {
        for j in 0..3 {
            let (p, q) = seg_seg(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]);
            consider(p, q);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxi(min: P3, max: P3) -> Tri {
        Tri::box_mesh(&Aabb { min, max })
    }

    fn items<'a>(meshes: &'a [Tri], split: usize) -> Vec<Item<'a>> {
        meshes
            .iter()
            .enumerate()
            .map(|(i, m)| Item {
                key: (if i < split { 0 } else { 1 }, i as u32),
                mesh: m,
                m: Mat4::IDENTITY,
                aabb: world_aabb(m, &Mat4::IDENTITY),
                in_a: i < split,
                in_b: i >= split,
            })
            .collect()
    }

    #[test]
    fn triangles_intersect_and_separate() {
        let mut pts = vec![];
        assert!(tri_tri(
            [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]],
            [[0.5, 0.5, -1.], [0.5, 0.5, 1.], [1.5, 0.5, 0.]],
            &mut pts
        ));
        assert_eq!(pts.len(), 2);
        pts.clear();
        assert!(!tri_tri(
            [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]],
            [[0., 0., 1.], [2., 0., 1.], [0., 2., 1.]],
            &mut pts
        ));
        let (d, _, _) = tri_dist(
            [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]],
            [[0., 0., 1.], [2., 0., 1.], [0., 2., 1.]],
        );
        assert!((d - 1.0).abs() < 1e-12);
    }

    #[test]
    fn hard_clash_penetration() {
        let meshes = vec![
            boxi([0., 0., 0.], [4., 0.2, 3.]),
            boxi([1., -1., 1.], [1.3, 1., 1.3]),
        ];
        let it = items(&meshes, 1);
        let (h, st) = run(
            &it,
            &Settings {
                tolerance: 0.01,
                clearance: 0.0,
            },
            &|_, _| false,
            &|_| {},
        );
        assert_eq!(st.candidates, 1);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].kind, Kind::Hard);
        assert!((h[0].value - 0.2).abs() < 1e-6, "{}", h[0].value);
    }

    #[test]
    fn touching_is_below_tolerance_and_clearance_reports_distance() {
        let meshes = vec![
            boxi([0., 0., 0.], [1., 1., 1.]),
            boxi([0., 0., 1.], [1., 1., 2.]),
            boxi([0., 0., -0.53], [1., 1., -0.03]),
        ];
        let it = items(&meshes, 1);
        let (h, st) = run(
            &it,
            &Settings {
                tolerance: 0.001,
                clearance: 0.0,
            },
            &|_, _| false,
            &|_| {},
        );
        assert!(h.is_empty());
        assert_eq!(st.below_tolerance, 1);
        let (h, _) = run(
            &it,
            &Settings {
                tolerance: 0.001,
                clearance: 0.05,
            },
            &|_, _| false,
            &|_| {},
        );
        assert_eq!(h.len(), 2);
        let c = h.iter().find(|x| x.b.1 == 2).unwrap();
        assert_eq!(c.kind, Kind::Clearance);
        assert!((c.value - 0.03).abs() < 1e-9);
    }

    #[test]
    fn containment_is_found() {
        let meshes = vec![
            boxi([0.4, 0.4, 0.4], [0.6, 0.6, 0.6]),
            boxi([0., 0., 0.], [1., 1., 1.]),
        ];
        let it = items(&meshes, 1);
        let (h, _) = run(
            &it,
            &Settings {
                tolerance: 0.001,
                clearance: 0.0,
            },
            &|_, _| false,
            &|_| {},
        );
        assert_eq!(h.len(), 1);
        assert!(h[0].contained);
    }

    #[test]
    fn many_boxes_sweep_and_prune() {
        let mut meshes = Vec::new();
        for i in 0..200 {
            let x = i as f64;
            meshes.push(boxi([x, 0., 0.], [x + 0.9, 1., 1.]));
        }
        for i in 0..200 {
            let x = i as f64 + 0.8;
            meshes.push(boxi([x, 0.4, 0.4], [x + 0.3, 0.6, 0.6]));
        }
        let it = items(&meshes, 200);
        let (h, st) = run(
            &it,
            &Settings {
                tolerance: 0.0,
                clearance: 0.0,
            },
            &|_, _| false,
            &|_| {},
        );
        assert_eq!(h.len(), 400 - 1);
        assert!(st.candidates < 1000);
    }
}
