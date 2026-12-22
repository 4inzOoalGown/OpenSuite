use std::collections::HashMap;

pub type P2 = [f64; 2];

fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn d2(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

pub fn loop_area(pts: &[P2], l: &[u32]) -> f64 {
    let o = pts[l[0] as usize];
    let mut s = 0.0;
    for i in 0..l.len() {
        let a = pts[l[i] as usize];
        let b = pts[l[(i + 1) % l.len()] as usize];
        s += (a[0] - o[0]) * (b[1] - o[1]) - (b[0] - o[0]) * (a[1] - o[1]);
    }
    s * 0.5
}

fn inside(pts: &[P2], l: &[u32], p: P2) -> bool {
    let mut c = false;
    for i in 0..l.len() {
        let a = pts[l[i] as usize];
        let b = pts[l[(i + 1) % l.len()] as usize];
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// Closed loops with the filled side on the left
pub fn trace_loops(pts: &[P2], edges: &[[u32; 2]]) -> Result<Vec<Vec<u32>>, &'static str> {
    let mut out: HashMap<u32, Vec<usize>> = HashMap::with_capacity(edges.len());
    for (i, e) in edges.iter().enumerate() {
        out.entry(e[0]).or_default().push(i);
    }
    let mut used = vec![false; edges.len()];
    let mut loops = vec![];
    for s in 0..edges.len() {
        if used[s] {
            continue;
        }
        let mut l = vec![];
        let mut cur = s;
        loop {
            used[cur] = true;
            l.push(edges[cur][0]);
            let v = edges[cur][1];
            let next = out.get(&v).map(Vec::as_slice).unwrap_or(&[]);
            let mut best: Option<(f64, usize)> = None;
            for &j in next {
                if used[j] && j != s {
                    continue;
                }
                let turn = if next.len() == 1 {
                    0.0
                } else {
                    let o = pts[v as usize];
                    let a = pts[edges[cur][0] as usize];
                    let b = pts[edges[j][1] as usize];
                    let x = (a[1] - o[1]).atan2(a[0] - o[0]);
                    let y = (b[1] - o[1]).atan2(b[0] - o[0]);
                    let t = (x - y).rem_euclid(std::f64::consts::TAU);
                    if t == 0.0 {
                        std::f64::consts::TAU
                    } else {
                        t
                    }
                };
                if best.map(|b| turn < b.0).unwrap_or(true) {
                    best = Some((turn, j));
                }
            }
            let Some((_, j)) = best else {
                return Err("the outline of the cut does not close");
            };
            if j == s {
                break;
            }
            cur = j;
        }
        loops.push(l);
    }
    Ok(loops)
}

fn in_wedge(prev: P2, p: P2, next: P2, q: P2) -> bool {
    if orient(prev, p, next) > 0.0 {
        orient(p, next, q) > 0.0 && orient(prev, p, q) > 0.0
    } else {
        !(orient(p, next, q) <= 0.0 && orient(prev, p, q) <= 0.0)
    }
}

fn blocks(pts: &[P2], h: u32, p: u32, a: u32, b: u32) -> bool {
    let (ph, pp, pa, pb) = (
        pts[h as usize],
        pts[p as usize],
        pts[a as usize],
        pts[b as usize],
    );
    if pa[0].max(pb[0]) < ph[0].min(pp[0])
        || pa[0].min(pb[0]) > ph[0].max(pp[0])
        || pa[1].max(pb[1]) < ph[1].min(pp[1])
        || pa[1].min(pb[1]) > ph[1].max(pp[1])
    {
        return false;
    }
    let on = |q: u32, x: P2| {
        q != h
            && q != p
            && orient(ph, pp, x) == 0.0
            && (x[0] - ph[0]) * (pp[0] - ph[0]) + (x[1] - ph[1]) * (pp[1] - ph[1]) > 0.0
            && d2(ph, x) < d2(ph, pp)
    };
    if on(a, pa) || on(b, pb) {
        return true;
    }
    if a == h || a == p || b == h || b == p {
        return false;
    }
    (orient(ph, pp, pa) > 0.0) != (orient(ph, pp, pb) > 0.0)
        && (orient(pa, pb, ph) > 0.0) != (orient(pa, pb, pp) > 0.0)
}

fn bridge(pts: &[P2], outer: Vec<u32>, mut holes: Vec<Vec<u32>>) -> Option<Vec<u32>> {
    let maxx = |l: &Vec<u32>| {
        l.iter()
            .map(|&i| pts[i as usize][0])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    holes.sort_by(|a, b| maxx(b).total_cmp(&maxx(a)));
    let mut poly = outer;
    for hi in 0..holes.len() {
        let hole = &holes[hi];
        let k = (0..hole.len())
            .max_by(|&a, &b| pts[hole[a] as usize][0].total_cmp(&pts[hole[b] as usize][0]))?;
        let h = hole[k];
        let ph = pts[h as usize];
        let mut order: Vec<(f64, usize)> = poly
            .iter()
            .enumerate()
            .map(|(i, &q)| (d2(ph, pts[q as usize]), i))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = poly.len();
        let found = order.iter().map(|x| x.1).find(|&i| {
            let p = poly[i];
            let (prev, next) = (poly[(i + n - 1) % n], poly[(i + 1) % n]);
            if !in_wedge(pts[prev as usize], pts[p as usize], pts[next as usize], ph) {
                return false;
            }
            let hit =
                |l: &Vec<u32>| (0..l.len()).any(|j| blocks(pts, h, p, l[j], l[(j + 1) % l.len()]));
            !hit(&poly) && !holes[hi..].iter().any(hit)
        })?;
        let mut np = Vec::with_capacity(n + hole.len() + 2);
        np.extend_from_slice(&poly[..=found]);
        np.extend((0..=hole.len()).map(|j| hole[(k + j) % hole.len()]));
        np.extend_from_slice(&poly[found..]);
        poly = np;
    }
    Some(poly)
}

struct Grid {
    min: P2,
    cell: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<u32>>,
}

impl Grid {
    fn new(pts: &[P2], poly: &[u32]) -> Grid {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for &i in poly {
            for k in 0..2 {
                min[k] = min[k].min(pts[i as usize][k]);
                max[k] = max[k].max(pts[i as usize][k]);
            }
        }
        let s = [max[0] - min[0], max[1] - min[1]];
        let cell = (s[0].max(s[1]) / (poly.len() as f64).sqrt().clamp(1.0, 512.0)).max(1e-300);
        let nx = (s[0] / cell) as usize + 1;
        let ny = (s[1] / cell) as usize + 1;
        let mut g = Grid {
            min,
            cell,
            nx,
            ny,
            cells: vec![vec![]; nx * ny],
        };
        for (i, &q) in poly.iter().enumerate() {
            let (x, y) = g.at(pts[q as usize]);
            g.cells[y * nx + x].push(i as u32);
        }
        g
    }
    fn at(&self, p: P2) -> (usize, usize) {
        (
            (((p[0] - self.min[0]) / self.cell).max(0.0) as usize).min(self.nx - 1),
            (((p[1] - self.min[1]) / self.cell).max(0.0) as usize).min(self.ny - 1),
        )
    }
    fn any(&self, lo: P2, hi: P2, mut f: impl FnMut(u32) -> bool) -> bool {
        let (x0, y0) = self.at(lo);
        let (x1, y1) = self.at(hi);
        (y0..=y1).any(|y| (x0..=x1).any(|x| self.cells[y * self.nx + x].iter().any(|&i| f(i))))
    }
}

fn clip_ears(pts: &[P2], poly: &[u32], tol: f64) -> Option<Vec<[u32; 3]>> {
    let n = poly.len();
    let grid = Grid::new(pts, poly);
    let mut prev: Vec<usize> = (0..n).map(|i| (i + n - 1) % n).collect();
    let mut next: Vec<usize> = (0..n).map(|i| (i + 1) % n).collect();
    let mut alive = vec![true; n];
    let mut out = Vec::with_capacity(n);
    let mut left = n;
    let mut cur = 0;
    let mut stalled = 0;
    let mut relaxed = false;
    let p = |i: usize| pts[poly[i] as usize];
    while left > 3 {
        let (a, c) = (prev[cur], next[cur]);
        let (pa, pb, pc) = (p(a), p(cur), p(c));
        let area = orient(pa, pb, pc);
        let ok = if relaxed {
            area > -tol
        } else {
            area > tol * 1e-6 && poly[a] != poly[c]
        };
        let ear = ok && {
            let lo = [pa[0].min(pb[0]).min(pc[0]), pa[1].min(pb[1]).min(pc[1])];
            let hi = [pa[0].max(pb[0]).max(pc[0]), pa[1].max(pb[1]).max(pc[1])];
            !grid.any(lo, hi, |q| {
                let q = q as usize;
                if !alive[q] || poly[q] == poly[a] || poly[q] == poly[cur] || poly[q] == poly[c] {
                    return false;
                }
                let x = p(q);
                let s = [orient(pa, pb, x), orient(pb, pc, x), orient(pc, pa, x)];
                if relaxed {
                    s.iter().all(|&v| v > tol)
                } else {
                    s.iter().all(|&v| v >= 0.0)
                }
            })
        };
        if ear {
            out.push([poly[a], poly[cur], poly[c]]);
            next[a] = c;
            prev[c] = a;
            alive[cur] = false;
            left -= 1;
            stalled = 0;
            relaxed = false;
            cur = next[c];
        } else {
            cur = c;
            stalled += 1;
            if stalled > left {
                if relaxed {
                    return None;
                }
                relaxed = true;
                stalled = 0;
            }
        }
    }
    out.push([poly[prev[cur]], poly[cur], poly[next[cur]]]);
    Some(out)
}

fn in_circle(a: P2, b: P2, c: P2, d: P2) -> f64 {
    let m = |p: P2| {
        let (x, y) = (p[0] - d[0], p[1] - d[1]);
        [x, y, x * x + y * y]
    };
    let (a, b, c) = (m(a), m(b), m(c));
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}

fn improve(pts: &[P2], t: &mut [[u32; 3]], scale: f64) {
    let mut of: HashMap<[u32; 2], usize> = HashMap::with_capacity(t.len() * 3);
    let mut queue = vec![];
    let mut double = std::collections::HashSet::new();
    for (i, f) in t.iter().enumerate() {
        for k in 0..3 {
            let e = [f[k], f[(k + 1) % 3]];
            if of.insert(e, i).is_some() {
                double.insert(e);
            }
            queue.push(e);
        }
    }
    let p = |i: u32| pts[i as usize];
    let eps = 1e-12 * scale * scale;
    let mut budget = t.len() * 40 + 100;
    while let Some([a, b]) = queue.pop() {
        budget -= 1;
        if budget == 0 {
            return;
        }
        let (Some(&i), Some(&j)) = (of.get(&[a, b]), of.get(&[b, a])) else {
            continue;
        };
        if double.contains(&[a, b]) || double.contains(&[b, a]) {
            continue;
        }
        let far = |f: [u32; 3]| f.into_iter().find(|x| *x != a && *x != b);
        let (Some(c), Some(d)) = (far(t[i]), far(t[j])) else {
            continue;
        };
        if c == d || of.contains_key(&[c, d]) || of.contains_key(&[d, c]) {
            continue;
        }
        if orient(p(a), p(d), p(c)) <= eps || orient(p(d), p(b), p(c)) <= eps {
            continue;
        }
        let bad = in_circle(p(a), p(b), p(c), p(d)) > 1e-12 * scale.powi(4)
            || orient(p(a), p(b), p(c)) <= eps
            || orient(p(b), p(a), p(d)) <= eps;
        if !bad {
            continue;
        }
        of.remove(&[a, b]);
        of.remove(&[b, a]);
        t[i] = [a, d, c];
        t[j] = [d, b, c];
        for f in [i, j] {
            for k in 0..3 {
                of.insert([t[f][k], t[f][(k + 1) % 3]], f);
            }
        }
        queue.extend([[a, d], [d, b], [b, c], [c, a]]);
    }
}

/// Triangles for outer loops (counter-clockwise) and holes (clockwise)
pub fn triangulate(pts: &[P2], loops: Vec<Vec<u32>>) -> Result<Vec<[u32; 3]>, &'static str> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for &i in loops.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(pts[i as usize][k]);
            hi[k] = hi[k].max(pts[i as usize][k]);
        }
    }
    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let tol = 1e-7 * scale * scale;
    let mut outer: Vec<(f64, Vec<u32>, Vec<Vec<u32>>)> = vec![];
    let mut holes = vec![];
    let mut want = 0.0;
    for l in loops {
        if l.len() < 3 {
            return Err("the outline of the cut is degenerate");
        }
        let a = loop_area(pts, &l);
        want += a;
        if a > 0.0 {
            outer.push((a, l, vec![]));
        } else {
            holes.push(l);
        }
    }
    outer.sort_by(|a, b| a.0.total_cmp(&b.0));
    for h in holes {
        let probe = |l: &[u32]| {
            let hits = (0..h.len().min(9))
                .filter(|&s| {
                    let i = s * h.len() / h.len().min(9);
                    let (a, b) = (pts[h[i] as usize], pts[h[(i + 1) % h.len()] as usize]);
                    inside(pts, l, [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5])
                })
                .count();
            hits * 2 > h.len().min(9)
        };
        match outer.iter_mut().find(|o| probe(&o.1)) {
            Some(o) => o.2.push(h),
            None if loop_area(pts, &h).abs() <= tol => outer.push((0.0, h, vec![])),
            None => return Err("the outline of the cut crosses itself"),
        }
    }
    let mut out = vec![];
    for (_, l, hs) in outer {
        let poly = bridge(pts, l, hs).ok_or("the outline of the cut crosses itself")?;
        out.extend(clip_ears(pts, &poly, tol).ok_or("the outline of the cut crosses itself")?);
    }
    improve(pts, &mut out, scale);
    let abs: f64 = out
        .iter()
        .map(|t| 0.5 * orient(pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]).abs())
        .sum();
    if (abs - want).abs() > 1e-6 * scale * scale {
        return Err("the outline of the cut crosses itself");
    }
    Ok(out)
}
