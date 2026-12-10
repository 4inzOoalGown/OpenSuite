use serde::{Deserialize, Serialize};

pub type P3 = [f64; 3];
pub type P2 = [f64; 2];

pub fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
pub fn norm(a: P3) -> Option<P3> {
    let l = len(a);
    (l > 1e-12).then(|| scale(a, 1.0 / l))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Mat4(pub [f64; 16]);

impl Default for Mat4 {
    fn default() -> Self {
        Mat4::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ]);
    pub fn from_axes(x: P3, y: P3, z: P3, o: P3) -> Mat4 {
        Mat4([
            x[0], x[1], x[2], 0., y[0], y[1], y[2], 0., z[0], z[1], z[2], 0., o[0], o[1], o[2], 1.,
        ])
    }
    pub fn translation(t: P3) -> Mat4 {
        Mat4::from_axes([1., 0., 0.], [0., 1., 0.], [0., 0., 1.], t)
    }
    pub fn rot_z(rad: f64) -> Mat4 {
        let (s, c) = rad.sin_cos();
        Mat4::from_axes([c, s, 0.], [-s, c, 0.], [0., 0., 1.], [0., 0., 0.])
    }
    pub fn scaling(s: P3) -> Mat4 {
        Mat4::from_axes([s[0], 0., 0.], [0., s[1], 0.], [0., 0., s[2]], [0., 0., 0.])
    }
    pub fn mul(&self, o: &Mat4) -> Mat4 {
        let a = &self.0;
        let b = &o.0;
        let mut r = [0.0; 16];
        for c in 0..4 {
            for row in 0..4 {
                r[c * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[c * 4 + k]).sum();
            }
        }
        Mat4(r)
    }
    pub fn apply(&self, p: P3) -> P3 {
        let m = &self.0;
        [
            m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
            m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
            m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
        ]
    }
    pub fn apply_dir(&self, p: P3) -> P3 {
        let m = &self.0;
        [
            m[0] * p[0] + m[4] * p[1] + m[8] * p[2],
            m[1] * p[0] + m[5] * p[1] + m[9] * p[2],
            m[2] * p[0] + m[6] * p[1] + m[10] * p[2],
        ]
    }
    pub fn origin(&self) -> P3 {
        [self.0[12], self.0[13], self.0[14]]
    }
    pub fn det3(&self) -> f64 {
        let m = &self.0;
        m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2])
            + m[8] * (m[1] * m[6] - m[5] * m[2])
    }
}

pub fn frame(z: Option<P3>, xref: Option<P3>) -> (P3, P3, P3) {
    let z = z.and_then(norm).unwrap_or([0., 0., 1.]);
    let mut x = xref.and_then(norm).unwrap_or([1., 0., 0.]);
    x = sub(x, scale(z, dot(x, z)));
    let x = match norm(x) {
        Some(x) => x,
        None => {
            let alt = if z[0].abs() < 0.9 {
                [1., 0., 0.]
            } else {
                [0., 1., 0.]
            };
            norm(sub(alt, scale(z, dot(alt, z)))).unwrap_or([1., 0., 0.])
        }
    };
    let y = cross(z, x);
    (x, y, z)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: P3,
    pub max: P3,
}

impl Aabb {
    pub const EMPTY: Aabb = Aabb {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };
    pub fn add(&mut self, p: P3) {
        for (i, v) in p.into_iter().enumerate() {
            self.min[i] = self.min[i].min(v);
            self.max[i] = self.max[i].max(v);
        }
    }
    pub fn union(&mut self, o: &Aabb) {
        if o.is_empty() {
            return;
        }
        self.add(o.min);
        self.add(o.max);
    }
    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0]
    }
    pub fn overlaps(&self, o: &Aabb, margin: f64) -> bool {
        (0..3).all(|i| self.min[i] <= o.max[i] + margin && o.min[i] <= self.max[i] + margin)
    }
    pub fn intersection(&self, o: &Aabb) -> Aabb {
        let mut r = Aabb::EMPTY;
        for i in 0..3 {
            r.min[i] = self.min[i].max(o.min[i]);
            r.max[i] = self.max[i].min(o.max[i]);
        }
        r
    }
    pub fn expand(&self, m: f64) -> Aabb {
        Aabb {
            min: [self.min[0] - m, self.min[1] - m, self.min[2] - m],
            max: [self.max[0] + m, self.max[1] + m, self.max[2] + m],
        }
    }
    pub fn center(&self) -> P3 {
        scale(add(self.min, self.max), 0.5)
    }
    pub fn size(&self) -> P3 {
        sub(self.max, self.min)
    }
    pub fn contains(&self, o: &Aabb, margin: f64) -> bool {
        (0..3).all(|i| o.min[i] >= self.min[i] - margin && o.max[i] <= self.max[i] + margin)
    }
    pub fn corners(&self) -> [P3; 8] {
        let (a, b) = (self.min, self.max);
        [
            [a[0], a[1], a[2]],
            [b[0], a[1], a[2]],
            [b[0], b[1], a[2]],
            [a[0], b[1], a[2]],
            [a[0], a[1], b[2]],
            [b[0], a[1], b[2]],
            [b[0], b[1], b[2]],
            [a[0], b[1], b[2]],
        ]
    }
}

#[derive(Debug, Clone, Default)]
pub struct Tri {
    pub pos: Vec<P3>,
    pub idx: Vec<u32>,
    pub closed: bool,
}

impl Tri {
    pub fn append(&mut self, o: &Tri, m: &Mat4) {
        let base = self.pos.len() as u32;
        let flip = m.det3() < 0.0;
        self.pos.extend(o.pos.iter().map(|p| m.apply(*p)));
        for t in o.idx.as_chunks::<3>().0 {
            if flip {
                self.idx.extend([base + t[0], base + t[2], base + t[1]]);
            } else {
                self.idx.extend([base + t[0], base + t[1], base + t[2]]);
            }
        }
    }
    pub fn aabb(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        for p in &self.pos {
            b.add(*p);
        }
        b
    }
    pub fn tri_count(&self) -> usize {
        self.idx.len() / 3
    }
    pub fn box_mesh(b: &Aabb) -> Tri {
        let pos = b.corners().to_vec();
        let idx = vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7,
            6, 3, 0, 4, 3, 4, 7,
        ];
        Tri {
            pos,
            idx,
            closed: true,
        }
    }
}

pub fn area2(poly: &[P2]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let a = poly[i];
            let b = poly[(i + 1) % n];
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        * 0.5
}

pub fn clean(poly: &[P2], eps: f64) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::with_capacity(poly.len());
    for p in poly {
        if out
            .last()
            .map(|q| (q[0] - p[0]).abs() < eps && (q[1] - p[1]).abs() < eps)
            .unwrap_or(false)
        {
            continue;
        }
        out.push(*p);
    }
    while out.len() > 1 {
        let (f, l) = (out[0], out[out.len() - 1]);
        if (f[0] - l[0]).abs() < eps && (f[1] - l[1]).abs() < eps {
            out.pop();
        } else {
            break;
        }
    }
    out
}

fn cross2(o: P2, a: P2, b: P2) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn in_tri(p: P2, a: P2, b: P2, c: P2) -> bool {
    cross2(a, b, p) >= -1e-12 && cross2(b, c, p) >= -1e-12 && cross2(c, a, p) >= -1e-12
}

pub struct Triangulation {
    pub tris: Vec<[usize; 3]>,
    pub fallback: bool,
}

pub fn triangulate(outer: &[P2], holes: &[Vec<P2>]) -> Triangulation {
    let mut pts: Vec<P2> = outer.to_vec();
    let mut ring: Vec<usize> = (0..outer.len()).collect();
    if area2(outer) < 0.0 {
        ring.reverse();
    }
    let mut hs: Vec<Vec<usize>> = Vec::new();
    for h in holes {
        if h.len() < 3 {
            continue;
        }
        let base = pts.len();
        pts.extend_from_slice(h);
        let mut r: Vec<usize> = (base..base + h.len()).collect();
        if area2(h) > 0.0 {
            r.reverse();
        }
        hs.push(r);
    }
    hs.sort_by(|a, b| {
        let ma = a
            .iter()
            .map(|&i| pts[i][0])
            .fold(f64::NEG_INFINITY, f64::max);
        let mb = b
            .iter()
            .map(|&i| pts[i][0])
            .fold(f64::NEG_INFINITY, f64::max);
        mb.partial_cmp(&ma).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut fallback = false;
    for h in hs {
        if !bridge(&pts, &mut ring, &h) {
            fallback = true;
        }
    }
    let (tris, ok) = ear_clip(&pts, ring);
    Triangulation {
        tris,
        fallback: fallback || !ok,
    }
}

fn bridge(pts: &[P2], ring: &mut Vec<usize>, hole: &[usize]) -> bool {
    let (hi, &m) = match hole.iter().enumerate().max_by(|a, b| {
        pts[*a.1][0]
            .partial_cmp(&pts[*b.1][0])
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        Some(x) => x,
        None => return false,
    };
    let mp = pts[m];
    let n = ring.len();
    let mut best: Option<(f64, usize)> = None;
    for i in 0..n {
        let a = pts[ring[i]];
        let b = pts[ring[(i + 1) % n]];
        if (a[1] - mp[1]) * (b[1] - mp[1]) > 0.0 || (a[1] - b[1]).abs() < 1e-15 {
            continue;
        }
        let t = (mp[1] - a[1]) / (b[1] - a[1]);
        let x = a[0] + t * (b[0] - a[0]);
        if x < mp[0] - 1e-12 {
            continue;
        }
        let cand = if a[0] > b[0] { i } else { (i + 1) % n };
        if best.map(|(bx, _)| x < bx).unwrap_or(true) {
            best = Some((x, cand));
        }
    }
    let Some((x, mut vi)) = best else {
        return false;
    };
    let ip = [x, mp[1]];
    let pv = pts[ring[vi]];
    let mut best_ang = f64::INFINITY;
    for (j, &r) in ring.iter().enumerate() {
        let q = pts[r];
        if j == vi || q[0] < mp[0] {
            continue;
        }
        let inside = in_tri(q, mp, ip, pv) || in_tri(q, mp, pv, ip);
        if inside {
            let prev = pts[ring[(j + n - 1) % n]];
            let next = pts[ring[(j + 1) % n]];
            if cross2(prev, q, next) <= 0.0 {
                let ang = ((q[1] - mp[1]).abs()).atan2(q[0] - mp[0]);
                if ang < best_ang {
                    best_ang = ang;
                    vi = j;
                }
            }
        }
    }
    let mut ins: Vec<usize> = Vec::with_capacity(hole.len() + 2);
    for k in 0..=hole.len() {
        ins.push(hole[(hi + k) % hole.len()]);
    }
    ins.push(ring[vi]);
    let tail = ring.split_off(vi + 1);
    ring.extend(ins);
    ring.extend(tail);
    true
}

fn ear_clip(pts: &[P2], mut ring: Vec<usize>) -> (Vec<[usize; 3]>, bool) {
    let mut out = Vec::with_capacity(ring.len().saturating_sub(2));
    let mut guard = 0;
    while ring.len() > 3 {
        let n = ring.len();
        let mut found = false;
        for i in 0..n {
            let (ia, ib, ic) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let cr = cross2(a, b, c);
            if cr <= 1e-14 {
                if cr.abs() <= 1e-14
                    && (a == c
                        || ((b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1])) > 0.0)
                {
                    ring.remove(i);
                    found = true;
                    break;
                }
                continue;
            }
            let blocked = ring.iter().any(|&j| {
                j != ia
                    && j != ib
                    && j != ic
                    && pts[j] != a
                    && pts[j] != b
                    && pts[j] != c
                    && in_tri(pts[j], a, b, c)
            });
            if !blocked {
                out.push([ia, ib, ic]);
                ring.remove(i);
                found = true;
                break;
            }
        }
        if !found {
            guard += 1;
            let n = ring.len();
            for i in 1..n - 1 {
                out.push([ring[0], ring[i], ring[i + 1]]);
            }
            return (out, guard == 0);
        }
    }
    if ring.len() == 3 && cross2(pts[ring[0]], pts[ring[1]], pts[ring[2]]).abs() > 1e-14 {
        out.push([ring[0], ring[1], ring[2]]);
    }
    (out, true)
}

pub fn circle(r: f64, n: usize) -> Vec<P2> {
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct Profile {
    pub outer: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
}

pub fn extrude(p: &Profile, dir: P3, depth: f64) -> (Tri, bool) {
    let outer = clean(&p.outer, 1e-9);
    if outer.len() < 3 || depth.abs() < 1e-12 {
        return (Tri::default(), true);
    }
    let holes: Vec<Vec<P2>> = p
        .holes
        .iter()
        .map(|h| clean(h, 1e-9))
        .filter(|h| h.len() >= 3)
        .collect();
    let tr = triangulate(&outer, &holes);
    let mut loops: Vec<Vec<P2>> = vec![outer.clone()];
    loops.extend(holes.iter().cloned());
    let all: Vec<P2> = loops.iter().flatten().copied().collect();
    let n = all.len() as u32;
    let d = scale(dir, depth);
    let mut pos: Vec<P3> = all.iter().map(|q| [q[0], q[1], 0.0]).collect();
    pos.extend(all.iter().map(|q| [q[0] + d[0], q[1] + d[1], d[2]]));
    let up = d[2] >= 0.0;
    let mut idx = Vec::with_capacity(tr.tris.len() * 6 + all.len() * 6);
    for t in &tr.tris {
        let (a, b, c) = (t[0] as u32, t[1] as u32, t[2] as u32);
        if up {
            idx.extend([a, c, b, a + n, b + n, c + n]);
        } else {
            idx.extend([a, b, c, a + n, c + n, b + n]);
        }
    }
    let mut base = 0u32;
    for (li, l) in loops.iter().enumerate() {
        let m = l.len() as u32;
        let ccw = area2(l) > 0.0;
        let outward = (li == 0) == ccw;
        for i in 0..m {
            let a = base + i;
            let b = base + (i + 1) % m;
            if outward == up {
                idx.extend([a, b, b + n, a, b + n, a + n]);
            } else {
                idx.extend([a, b + n, b, a, a + n, b + n]);
            }
        }
        base += m;
    }
    (
        Tri {
            pos,
            idx,
            closed: true,
        },
        tr.fallback,
    )
}

pub fn newell(poly: &[P3]) -> P3 {
    let mut n = [0.0; 3];
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

pub fn face(out: &mut Tri, outer: &[P3], holes: &[Vec<P3>]) -> bool {
    if outer.len() < 3 {
        return false;
    }
    let Some(nrm) = norm(newell(outer)) else {
        return false;
    };
    let (u, v, _) = frame(Some(nrm), None);
    let proj = |p: &P3| [dot(*p, u), dot(*p, v)];
    let o2: Vec<P2> = outer.iter().map(proj).collect();
    let h2: Vec<Vec<P2>> = holes.iter().map(|h| h.iter().map(proj).collect()).collect();
    let base = out.pos.len() as u32;
    out.pos.extend_from_slice(outer);
    for h in holes {
        out.pos.extend_from_slice(h);
    }
    if outer.len() == 3 && holes.is_empty() {
        out.idx.extend([base, base + 1, base + 2]);
        return true;
    }
    let tr = triangulate(&o2, &h2);
    for t in tr.tris {
        out.idx
            .extend([base + t[0] as u32, base + t[1] as u32, base + t[2] as u32]);
    }
    !tr.fallback
}

pub fn sweep_disk(path: &[P3], r: f64, inner: Option<f64>, segs: usize) -> Tri {
    let mut t = Tri {
        closed: true,
        ..Default::default()
    };
    for w in path.windows(2) {
        let Some(dir) = norm(sub(w[1], w[0])) else {
            continue;
        };
        let (x, y, _) = frame(Some(dir), None);
        let m = Mat4::from_axes(x, y, dir, w[0]);
        let mut prof = Profile {
            outer: circle(r, segs),
            holes: vec![],
        };
        if let Some(ir) = inner.filter(|ir| *ir > 0.0 && *ir < r) {
            prof.holes.push(circle(ir, segs));
        }
        let (seg, _) = extrude(&prof, [0., 0., 1.], len(sub(w[1], w[0])));
        t.append(&seg, &m);
    }
    t
}

pub fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= *b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

pub const FNV0: u64 = 0xcbf29ce484222325;

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(t: &Tri) -> f64 {
        t.idx
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| {
                dot(
                    t.pos[c[0] as usize],
                    cross(t.pos[c[1] as usize], t.pos[c[2] as usize]),
                ) / 6.0
            })
            .sum()
    }

    #[test]
    fn rectangle_extrusion_is_closed_with_positive_volume() {
        let p = Profile {
            outer: vec![[0., 0.], [2., 0.], [2., 3.], [0., 3.]],
            holes: vec![],
        };
        let (t, fb) = extrude(&p, [0., 0., 1.], 4.0);
        assert!(!fb);
        assert_eq!(t.tri_count(), 12);
        assert!((volume(&t) - 24.0).abs() < 1e-9);
        let (t2, _) = extrude(
            &Profile {
                outer: p.outer.iter().rev().copied().collect(),
                holes: vec![],
            },
            [0., 0., -1.],
            4.0,
        );
        assert!((volume(&t2) - 24.0).abs() < 1e-9);
    }

    #[test]
    fn hollow_profile_volume() {
        let p = Profile {
            outer: vec![[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]],
            holes: vec![vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]],
        };
        let (t, fb) = extrude(&p, [0., 0., 1.], 2.0);
        assert!(!fb);
        assert!(
            (volume(&t) - (4.0 - 1.0) * 2.0).abs() < 1e-9,
            "{}",
            volume(&t)
        );
    }

    #[test]
    fn concave_polygon_triangulates() {
        let l = vec![[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 3.], [0., 3.]];
        let tr = triangulate(&l, &[]);
        assert!(!tr.fallback);
        let a: f64 = tr
            .tris
            .iter()
            .map(|t| area2(&[l[t[0]], l[t[1]], l[t[2]]]).abs())
            .sum();
        assert!((a - 5.0).abs() < 1e-9);
    }

    #[test]
    fn matrices_compose() {
        let m = Mat4::translation([1., 2., 3.]).mul(&Mat4::rot_z(std::f64::consts::FRAC_PI_2));
        let p = m.apply([1., 0., 0.]);
        assert!(
            (p[0] - 1.0).abs() < 1e-12 && (p[1] - 3.0).abs() < 1e-12 && (p[2] - 3.0).abs() < 1e-12
        );
    }

    #[test]
    fn swept_disk_has_volume() {
        let t = sweep_disk(&[[0., 0., 0.], [10., 0., 0.]], 0.1, None, 32);
        let v = volume(&t);
        assert!((v - std::f64::consts::PI * 0.01 * 10.0).abs() < 0.01, "{v}");
    }
}
