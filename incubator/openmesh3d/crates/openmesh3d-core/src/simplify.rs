use crate::geom::*;
use crate::mesh::Mesh;
use crate::repair::Change;
use crate::topo::Topo;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

type Q = [f64; 10];

fn plane_q(n: V3, d: f64, w: f64) -> Q {
    let [a, b, c] = n;
    [
        a * a * w,
        a * b * w,
        a * c * w,
        a * d * w,
        b * b * w,
        b * c * w,
        b * d * w,
        c * c * w,
        c * d * w,
        d * d * w,
    ]
}

fn qadd(a: &Q, b: &Q) -> Q {
    let mut r = [0.0; 10];
    for i in 0..10 {
        r[i] = a[i] + b[i];
    }
    r
}

fn qeval(q: &Q, p: V3) -> f64 {
    let [x, y, z] = p;
    q[0] * x * x
        + 2.0 * q[1] * x * y
        + 2.0 * q[2] * x * z
        + 2.0 * q[3] * x
        + q[4] * y * y
        + 2.0 * q[5] * y * z
        + 2.0 * q[6] * y
        + q[7] * z * z
        + 2.0 * q[8] * z
        + q[9]
}

#[derive(Clone, Copy, Debug)]
pub struct SimplifyOpts {
    pub target_faces: usize,
    pub max_error: f64,
}

pub fn simplify(m: &mut Mesh, o: SimplifyOpts) -> (Change, f64) {
    let mut ch = Change::start("simplify", m);
    let nv = m.nv();
    let topo = Topo::build(m);
    let mut q = vec![[0.0; 10]; nv];
    for i in 0..m.nf() {
        let [a, b, c] = m.tri(i);
        let cr = tri_cross(a, b, c);
        let ar = len(cr) * 0.5;
        if ar <= 0.0 {
            continue;
        }
        let n = mul(cr, 1.0 / (2.0 * ar));
        let k = plane_q(n, -dot(n, a), ar);
        for &v in &m.f[i] {
            q[v as usize] = qadd(&q[v as usize], &k);
        }
    }
    let mut boundary = vec![false; nv];
    let mut locked = vec![false; nv];
    for e in 0..topo.edges.len() {
        let ed = topo.edges[e];
        if ed.count == 1 {
            boundary[ed.a as usize] = true;
            boundary[ed.b as usize] = true;
            let f = topo.faces(e)[0].0 as usize;
            let fnrm = m.face_normal(f);
            let pa = m.v[ed.a as usize];
            let pb = m.v[ed.b as usize];
            let en = norm(cross(sub(pb, pa), fnrm));
            if len(en) > 0.0 {
                let l2 = dist2(pa, pb);
                let k = plane_q(en, -dot(en, pa), 1000.0 * l2.max(1e-300));
                q[ed.a as usize] = qadd(&q[ed.a as usize], &k);
                q[ed.b as usize] = qadd(&q[ed.b as usize], &k);
            }
        } else if ed.count > 2 || !topo.is_consistent(e) {
            locked[ed.a as usize] = true;
            locked[ed.b as usize] = true;
        }
    }
    let mut boundary_edge = std::collections::HashSet::new();
    for e in topo.boundary_edges() {
        boundary_edge.insert((topo.edges[e].a, topo.edges[e].b));
    }
    drop(topo);
    let mut vf: Vec<Vec<u32>> = vec![Vec::new(); nv];
    for (i, t) in m.f.iter().enumerate() {
        for &v in t {
            vf[v as usize].push(i as u32);
        }
    }
    let mut alive = vec![true; m.nf()];
    let mut valive = vec![true; nv];
    let mut ver = vec![0u32; nv];
    let mut heap: BinaryHeap<Reverse<(u64, u32, u32, u32, u32)>> = BinaryHeap::new();
    let cand = |u: usize, v: usize, q: &Vec<Q>, pos: &Vec<V3>, boundary: &Vec<bool>| -> (f64, V3) {
        let qq = qadd(&q[u], &q[v]);
        let a = [
            [qq[0], qq[1], qq[2]],
            [qq[1], qq[4], qq[5]],
            [qq[2], qq[5], qq[7]],
        ];
        let mut best = (f64::INFINITY, pos[u]);
        let mut opts = vec![];
        if boundary[u] && !boundary[v] {
            opts.push(pos[u]);
        } else if boundary[v] && !boundary[u] {
            opts.push(pos[v]);
        } else {
            if let Some(p) = solve3(a, [-qq[3], -qq[6], -qq[8]]) {
                if finite(p)
                    && dist(p, lerp(pos[u], pos[v], 0.5)) <= 2.0 * dist(pos[u], pos[v]) + 1e-12
                {
                    opts.push(p);
                }
            }
            opts.push(lerp(pos[u], pos[v], 0.5));
            opts.push(pos[u]);
            opts.push(pos[v]);
        }
        for p in opts {
            let c = qeval(&qq, p).max(0.0);
            if c < best.0 {
                best = (c, p);
            }
        }
        best
    };
    let push = |heap: &mut BinaryHeap<Reverse<(u64, u32, u32, u32, u32)>>,
                u: usize,
                v: usize,
                q: &Vec<Q>,
                pos: &Vec<V3>,
                ver: &Vec<u32>,
                boundary: &Vec<bool>,
                locked: &Vec<bool>| {
        if locked[u] || locked[v] {
            return;
        }
        let (c, _) = cand(u, v, q, pos, boundary);
        heap.push(Reverse((c.to_bits(), u as u32, v as u32, ver[u], ver[v])));
    };
    for t in &m.f {
        for k in 0..3 {
            let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
            if a < b {
                push(&mut heap, a, b, &q, &m.v, &ver, &boundary, &locked);
            } else if boundary_edge.contains(&(b as u32, a as u32)) {
                push(&mut heap, b, a, &q, &m.v, &ver, &boundary, &locked);
            }
        }
    }
    let mut faces = m.nf();
    let target = o.target_faces.max(4);
    let max_cost = if o.max_error > 0.0 {
        o.max_error * o.max_error
    } else {
        f64::INFINITY
    };
    let mut max_seen = 0.0f64;
    let mut moved = 0;
    while faces > target {
        let Some(Reverse((cb, u, v, vu, vv))) = heap.pop() else {
            break;
        };
        let (u, v) = (u as usize, v as usize);
        if !valive[u] || !valive[v] || ver[u] != vu || ver[v] != vv {
            continue;
        }
        let cost = f64::from_bits(cb);
        if cost > max_cost {
            break;
        }
        let (_, p) = cand(u, v, &q, &m.v, &boundary);
        let fu: Vec<u32> = vf[u]
            .iter()
            .copied()
            .filter(|&f| alive[f as usize])
            .collect();
        let fv: Vec<u32> = vf[v]
            .iter()
            .copied()
            .filter(|&f| alive[f as usize])
            .collect();
        let shared: Vec<u32> = fu.iter().copied().filter(|f| fv.contains(f)).collect();
        if shared.is_empty() || shared.len() > 2 {
            continue;
        }
        let ring = |fs: &[u32], me: usize, m: &Mesh| -> Vec<u32> {
            let mut r: Vec<u32> = fs
                .iter()
                .flat_map(|&f| m.f[f as usize])
                .filter(|&x| x as usize != me)
                .collect();
            r.sort_unstable();
            r.dedup();
            r
        };
        let ru = ring(&fu, u, m);
        let rv = ring(&fv, v, m);
        let common = ru
            .iter()
            .filter(|x| rv.binary_search(x).is_ok() && **x as usize != v)
            .count();
        if common != shared.len() {
            continue;
        }
        let mut ok = true;
        for &f in fu.iter().chain(fv.iter()) {
            if shared.contains(&f) {
                continue;
            }
            let t = m.f[f as usize];
            let pts = t.map(|x| {
                if x as usize == u || x as usize == v {
                    p
                } else {
                    m.v[x as usize]
                }
            });
            let old = m.tri(f as usize);
            let n0 = tri_cross(old[0], old[1], old[2]);
            let n1 = tri_cross(pts[0], pts[1], pts[2]);
            if dot(n0, n1) <= 0.2 * len(n0) * len(n1) || len(n1) <= 1e-14 * len(n0).max(1e-300) {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        for &f in &shared {
            alive[f as usize] = false;
            faces -= 1;
        }
        for &f in &fv {
            if !alive[f as usize] {
                continue;
            }
            for x in m.f[f as usize].iter_mut() {
                if *x as usize == v {
                    *x = u as u32;
                }
            }
            vf[u].push(f);
        }
        vf[u].retain(|&f| alive[f as usize]);
        vf[v].clear();
        valive[v] = false;
        m.v[u] = p;
        q[u] = qadd(&q[u], &q[v]);
        boundary[u] = boundary[u] || boundary[v];
        ver[u] += 1;
        moved += 1;
        max_seen = max_seen.max(cost);
        let nb = ring(&vf[u], u, m);
        for w in nb {
            push(&mut heap, u, w as usize, &q, &m.v, &ver, &boundary, &locked);
        }
    }
    m.retain_faces(&alive);
    ch.removed_vertices = m.compact();
    ch.removed_faces = ch.faces_before - m.nf();
    ch.moved_vertices = moved;
    if m.nf() > target {
        ch.notes.push("target_not_reached".into());
    }
    (ch.finish(m), max_seen.sqrt())
}
