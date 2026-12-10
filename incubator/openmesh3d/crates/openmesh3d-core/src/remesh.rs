use crate::bvh::Bvh;
use crate::geom::*;
use crate::mesh::Mesh;
use crate::repair::Change;
use crate::topo::Topo;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug)]
pub struct RemeshOpts {
    pub edge_length: f64,
    pub iterations: u32,
    pub feature_angle_deg: f64,
}

fn edge_len(m: &Mesh, a: u32, b: u32) -> f64 {
    dist(m.v[a as usize], m.v[b as usize])
}

fn mark_features(m: &Mesh, topo: &Topo, angle: f64, feat: &mut Vec<u8>) {
    feat.resize(m.nv(), 0);
    let cos = angle.to_radians().cos();
    for e in 0..topo.edges.len() {
        let ed = topo.edges[e];
        let lock = if ed.count != 2 || !topo.is_consistent(e) {
            2
        } else {
            let fs = topo.faces(e);
            let n0 = m.face_normal(fs[0].0 as usize);
            let n1 = m.face_normal(fs[1].0 as usize);
            if dot(n0, n1) < cos {
                1
            } else {
                0
            }
        };
        if lock > 0 {
            feat[ed.a as usize] = feat[ed.a as usize].max(lock);
            feat[ed.b as usize] = feat[ed.b as usize].max(lock);
        }
    }
}

fn is_feature_edge(m: &Mesh, topo: &Topo, e: usize, cos: f64) -> bool {
    let ed = topo.edges[e];
    if ed.count != 2 || !topo.is_consistent(e) {
        return true;
    }
    let fs = topo.faces(e);
    dot(
        m.face_normal(fs[0].0 as usize),
        m.face_normal(fs[1].0 as usize),
    ) < cos
}

fn split_pass(m: &mut Mesh, hi: f64, cos: f64, feat: &mut Vec<u8>) -> usize {
    let topo = Topo::build(m);
    let mut long: Vec<(f64, usize)> = (0..topo.edges.len())
        .filter(|&e| topo.edges[e].count <= 2)
        .map(|e| (edge_len(m, topo.edges[e].a, topo.edges[e].b), e))
        .filter(|x| x.0 > hi)
        .collect();
    long.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let mut touched = vec![false; m.nf()];
    let mut n = 0;
    for (_, e) in long {
        let fs: Vec<u32> = topo.faces(e).iter().map(|x| x.0).collect();
        if fs.iter().any(|&f| touched[f as usize]) {
            continue;
        }
        let ed = topo.edges[e];
        let featured = is_feature_edge(m, &topo, e, cos);
        let w = m.v.len() as u32;
        m.v.push(lerp(m.v[ed.a as usize], m.v[ed.b as usize], 0.5));
        feat.push(if topo.edges[e].count != 2 {
            2
        } else if featured {
            1
        } else {
            0
        });
        for f in fs {
            touched[f as usize] = true;
            let t = m.f[f as usize];
            let k = (0..3).find(|&k| {
                let (x, y) = (t[k], t[(k + 1) % 3]);
                (x == ed.a && y == ed.b) || (x == ed.b && y == ed.a)
            });
            let Some(k) = k else { continue };
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            m.f[f as usize] = [a, w, c];
            let part = m.fpart[f as usize];
            m.push_face([w, b, c], part);
            touched.push(true);
        }
        n += 1;
    }
    n
}

fn collapse_pass(m: &mut Mesh, lo: f64, hi: f64, cos: f64, feat: &[u8]) -> usize {
    let topo = Topo::build(m);
    let (off, list) = Topo::vertex_faces(m);
    let mut short: Vec<(f64, usize)> = (0..topo.edges.len())
        .filter(|&e| topo.edges[e].count == 2 && topo.is_consistent(e))
        .map(|e| (edge_len(m, topo.edges[e].a, topo.edges[e].b), e))
        .filter(|x| x.0 < lo)
        .collect();
    short.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut dirty = vec![false; m.nv()];
    let mut dead = vec![false; m.nf()];
    let mut n = 0;
    for (_, e) in short {
        let ed = topo.edges[e];
        let (a, b) = (ed.a as usize, ed.b as usize);
        if dirty[a] || dirty[b] {
            continue;
        }
        let fe = is_feature_edge(m, &topo, e, cos);
        let (keep, gone, p) = match (feat[a], feat[b]) {
            (0, 0) => (a, b, lerp(m.v[a], m.v[b], 0.5)),
            (x, 0) if x < 2 => (a, b, m.v[a]),
            (0, y) if y < 2 => (b, a, m.v[b]),
            (1, 1) if fe => (a, b, m.v[a]),
            _ => continue,
        };
        let fk = &list[off[keep] as usize..off[keep + 1] as usize];
        let fg = &list[off[gone] as usize..off[gone + 1] as usize];
        if fk.iter().chain(fg.iter()).any(|&f| dead[f as usize]) {
            continue;
        }
        let shared: Vec<u32> = fk.iter().copied().filter(|f| fg.contains(f)).collect();
        if shared.len() != 2 {
            continue;
        }
        let ring = |fs: &[u32], me: usize| -> Vec<u32> {
            let mut r: Vec<u32> = fs
                .iter()
                .flat_map(|&f| m.f[f as usize])
                .filter(|&x| x as usize != me)
                .collect();
            r.sort_unstable();
            r.dedup();
            r
        };
        let rk = ring(fk, keep);
        let rg = ring(fg, gone);
        if rk.iter().filter(|x| rg.binary_search(x).is_ok()).count() != 2 {
            continue;
        }
        if rg
            .iter()
            .chain(rk.iter())
            .any(|&x| x as usize != keep && x as usize != gone && dist(m.v[x as usize], p) > hi)
        {
            continue;
        }
        let mut ok = true;
        for &f in fk.iter().chain(fg.iter()) {
            if shared.contains(&f) {
                continue;
            }
            let t = m.f[f as usize];
            let old = m.tri(f as usize);
            let np = t.map(|x| {
                if x as usize == keep || x as usize == gone {
                    p
                } else {
                    m.v[x as usize]
                }
            });
            let n0 = tri_cross(old[0], old[1], old[2]);
            let n1 = tri_cross(np[0], np[1], np[2]);
            if dot(n0, n1) <= 0.5 * len(n0) * len(n1) {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        for &f in &shared {
            dead[f as usize] = true;
        }
        for &f in fg {
            for x in m.f[f as usize].iter_mut() {
                if *x as usize == gone {
                    *x = keep as u32;
                }
            }
        }
        m.v[keep] = p;
        for x in rk.iter().chain(rg.iter()) {
            dirty[*x as usize] = true;
        }
        dirty[keep] = true;
        dirty[gone] = true;
        n += 1;
    }
    m.retain_faces(&dead.iter().map(|d| !d).collect::<Vec<_>>());
    n
}

fn flip_pass(m: &mut Mesh, cos: f64) -> usize {
    let topo = Topo::build(m);
    let mut val = vec![0i32; m.nv()];
    let mut bnd = vec![false; m.nv()];
    for ed in &topo.edges {
        val[ed.a as usize] += 1;
        val[ed.b as usize] += 1;
        if ed.count != 2 {
            bnd[ed.a as usize] = true;
            bnd[ed.b as usize] = true;
        }
    }
    let target = |v: usize| if bnd[v] { 4 } else { 6 };
    let edges: HashSet<(u32, u32)> = topo.edges.iter().map(|e| (e.a, e.b)).collect();
    let mut added: HashSet<(u32, u32)> = HashSet::new();
    let mut touched = vec![false; m.nf()];
    let mut n = 0;
    for e in 0..topo.edges.len() {
        if topo.edges[e].count != 2 || !topo.is_consistent(e) || is_feature_edge(m, &topo, e, cos) {
            continue;
        }
        let fs = topo.faces(e);
        let (f1, f2) = (fs[0].0 as usize, fs[1].0 as usize);
        if touched[f1] || touched[f2] {
            continue;
        }
        let ed = topo.edges[e];
        let t1 = m.f[f1];
        let k1 = (0..3).find(|&k| t1[k] != ed.a && t1[k] != ed.b).unwrap();
        let (a, b, c) = (t1[(k1 + 1) % 3], t1[(k1 + 2) % 3], t1[k1]);
        let t2 = m.f[f2];
        let Some(d) = t2.iter().copied().find(|&x| x != a && x != b) else {
            continue;
        };
        if c == d {
            continue;
        }
        let key = (c.min(d), c.max(d));
        if edges.contains(&key) || added.contains(&key) {
            continue;
        }
        let (au, bu, cu, du) = (a as usize, b as usize, c as usize, d as usize);
        let dev = |x: usize, dv: i32| ((val[x] + dv - target(x)) as f64).powi(2);
        let before = dev(au, 0) + dev(bu, 0) + dev(cu, 0) + dev(du, 0);
        let after = dev(au, -1) + dev(bu, -1) + dev(cu, 1) + dev(du, 1);
        if after >= before {
            continue;
        }
        let n1 = tri_cross(m.v[au], m.v[du], m.v[cu]);
        let n2 = tri_cross(m.v[du], m.v[bu], m.v[cu]);
        let o1 = tri_cross(m.v[au], m.v[bu], m.v[cu]);
        let o2 = tri_cross(m.v[bu], m.v[au], m.v[du]);
        let on = add(o1, o2);
        if dot(n1, on) <= 0.0 || dot(n2, on) <= 0.0 || dot(norm(n1), norm(n2)) < cos {
            continue;
        }
        m.f[f1] = [a, d, c];
        m.f[f2] = [d, b, c];
        touched[f1] = true;
        touched[f2] = true;
        added.insert(key);
        val[au] -= 1;
        val[bu] -= 1;
        val[cu] += 1;
        val[du] += 1;
        n += 1;
    }
    n
}

fn relax(m: &mut Mesh, feat: &[u8], reference: &Mesh, bvh: &Bvh) {
    let topo = Topo::build(m);
    let nv = m.nv();
    let mut sum = vec![[0.0; 3]; nv];
    let mut cnt = vec![0u32; nv];
    for ed in &topo.edges {
        let (a, b) = (ed.a as usize, ed.b as usize);
        sum[a] = add(sum[a], m.v[b]);
        sum[b] = add(sum[b], m.v[a]);
        cnt[a] += 1;
        cnt[b] += 1;
    }
    let normals = m.vertex_normals();
    let big = reference.bbox().diag().powi(2) * 4.0;
    let mut np = m.v.clone();
    for i in 0..nv {
        if feat.get(i).copied().unwrap_or(2) > 0 || cnt[i] == 0 {
            continue;
        }
        let c = mul(sum[i], 1.0 / cnt[i] as f64);
        let d = sub(c, m.v[i]);
        let n = normals[i];
        let t = sub(d, mul(n, dot(n, d)));
        let p = add(m.v[i], mul(t, 0.5));
        np[i] = match bvh.closest(reference, p, big) {
            Some((_, q, _)) => q,
            None => p,
        };
    }
    m.v = np;
}

pub fn remesh(m: &mut Mesh, o: RemeshOpts) -> Change {
    let mut ch = Change::start("remesh", m);
    let l = o.edge_length;
    if l.is_nan() || l <= 0.0 || m.nf() == 0 {
        ch.notes.push("invalid_edge_length".into());
        return ch.finish(m);
    }
    let reference = m.clone();
    let bvh = Bvh::build(&reference);
    let cos = o.feature_angle_deg.to_radians().cos();
    let (hi, lo) = (4.0 / 3.0 * l, 4.0 / 5.0 * l);
    let limit = 20_000_000usize;
    let mut splits = 0;
    let mut collapses = 0;
    let mut flips = 0;
    for _ in 0..o.iterations.max(1) {
        let mut feat = vec![];
        mark_features(m, &Topo::build(m), o.feature_angle_deg, &mut feat);
        for _ in 0..12 {
            let s = split_pass(m, hi, cos, &mut feat);
            splits += s;
            if s == 0 || m.nf() > limit {
                break;
            }
        }
        if m.nf() > limit {
            ch.notes.push("face_limit_reached".into());
            break;
        }
        for _ in 0..12 {
            let mut feat2 = vec![];
            mark_features(m, &Topo::build(m), o.feature_angle_deg, &mut feat2);
            let c = collapse_pass(m, lo, hi, cos, &feat2);
            collapses += c;
            if c == 0 {
                break;
            }
        }
        m.compact();
        for _ in 0..3 {
            flips += flip_pass(m, cos);
        }
        let mut feat4 = vec![];
        mark_features(m, &Topo::build(m), o.feature_angle_deg, &mut feat4);
        relax(m, &feat4, &reference, &bvh);
    }
    m.compact();
    m.normals = None;
    ch.added_faces = splits * 2;
    ch.removed_faces = collapses * 2;
    ch.moved_vertices = m.nv();
    ch.notes.push(format!("splits:{splits}"));
    ch.notes.push(format!("collapses:{collapses}"));
    ch.notes.push(format!("flips:{flips}"));
    ch.finish(m)
}

pub fn taubin(m: &mut Mesh, iterations: u32, lambda: f64, mu: f64, keep_boundary: bool) -> Change {
    let mut ch = Change::start("smooth", m);
    let topo = Topo::build(m);
    let nv = m.nv();
    let mut nb: Vec<Vec<u32>> = vec![Vec::new(); nv];
    let mut fixed = vec![false; nv];
    for ed in &topo.edges {
        nb[ed.a as usize].push(ed.b);
        nb[ed.b as usize].push(ed.a);
        if keep_boundary && ed.count != 2 {
            fixed[ed.a as usize] = true;
            fixed[ed.b as usize] = true;
        }
    }
    for _ in 0..iterations {
        for f in [lambda, mu] {
            let old = m.v.clone();
            for i in 0..nv {
                if fixed[i] || nb[i].is_empty() {
                    continue;
                }
                let mut c = [0.0; 3];
                for &j in &nb[i] {
                    c = add(c, old[j as usize]);
                }
                let c = mul(c, 1.0 / nb[i].len() as f64);
                m.v[i] = add(old[i], mul(sub(c, old[i]), f));
            }
        }
    }
    m.normals = None;
    ch.moved_vertices = (0..nv).filter(|&i| !fixed[i] && !nb[i].is_empty()).count();
    ch.finish(m)
}
