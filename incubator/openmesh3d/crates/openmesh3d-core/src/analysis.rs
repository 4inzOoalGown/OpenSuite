use crate::bvh::Bvh;
use crate::geom::*;
use crate::mesh::Mesh;
use crate::topo::Topo;
use crate::tritri::tri_tri;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalyzeOpts {
    pub self_intersections: bool,
    pub thin_wall: bool,
    pub thin_wall_samples: usize,
    pub min_wall: f64,
    pub max_pairs: usize,
}

impl Default for AnalyzeOpts {
    fn default() -> Self {
        AnalyzeOpts {
            self_intersections: true,
            thin_wall: true,
            thin_wall_samples: 20_000,
            min_wall: 0.8,
            max_pairs: 100_000,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BoxInfo {
    pub min: V3,
    pub max: V3,
    pub size: V3,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShellInfo {
    pub faces: usize,
    pub area: f64,
    pub volume: f64,
    pub closed: bool,
    pub inward: bool,
    pub bbox: BoxInfo,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HoleInfo {
    pub edges: usize,
    pub perimeter: f64,
    pub complex: bool,
    pub closed: bool,
    pub center: V3,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SelfIx {
    pub faces: usize,
    pub pairs: usize,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThinWall {
    pub samples: usize,
    pub hits: usize,
    pub min: Option<f64>,
    pub p5: Option<f64>,
    pub median: Option<f64>,
    pub below: usize,
    pub threshold: f64,
    pub reliable: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub vertices: usize,
    pub faces: usize,
    pub edges: usize,
    pub unused_vertices: usize,
    pub bbox: Option<BoxInfo>,
    pub area: f64,
    pub volume: f64,
    pub closed: bool,
    pub volume_reliable: bool,
    pub shells: usize,
    pub shell_list: Vec<ShellInfo>,
    pub boundary_edges: usize,
    pub holes: usize,
    pub hole_list: Vec<HoleInfo>,
    pub nonmanifold_edges: usize,
    pub nonmanifold_vertices: usize,
    pub inconsistent_edges: usize,
    pub inward_shells: usize,
    pub degenerate_faces: usize,
    pub duplicate_faces: usize,
    pub self_intersections: Option<SelfIx>,
    pub thin_wall: Option<ThinWall>,
    pub ms: HashMap<String, f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Flags {
    pub boundary: Vec<[u32; 2]>,
    pub nonmanifold: Vec<[u32; 2]>,
    pub inconsistent: Vec<[u32; 2]>,
    pub nm_vertices: Vec<u32>,
    pub degenerate: Vec<u32>,
    pub duplicate: Vec<u32>,
    pub intersecting: Vec<u32>,
    pub thin: Vec<u32>,
    pub inward: Vec<u32>,
}

pub fn box_info(b: &Aabb) -> Option<BoxInfo> {
    if b.is_empty() {
        None
    } else {
        Some(BoxInfo {
            min: b.min,
            max: b.max,
            size: b.size(),
        })
    }
}

pub fn degenerate_faces(m: &Mesh, rel: f64) -> Vec<u32> {
    let d = m.bbox().diag().max(1e-300);
    let tol = rel * d * d;
    (0..m.nf())
        .filter(|&i| {
            let t = m.f[i];
            t[0] == t[1] || t[1] == t[2] || t[0] == t[2] || m.face_area(i) <= tol
        })
        .map(|i| i as u32)
        .collect()
}

pub fn duplicate_faces(m: &Mesh) -> Vec<u32> {
    let mut keys: Vec<([u32; 3], u32)> =
        m.f.iter()
            .enumerate()
            .map(|(i, t)| {
                let mut k = *t;
                k.sort_unstable();
                (k, i as u32)
            })
            .collect();
    keys.sort_unstable();
    let mut out = vec![];
    for w in keys.windows(2) {
        if w[0].0 == w[1].0 && w[0].0[0] != w[0].0[1] && w[0].0[1] != w[0].0[2] {
            out.push(w[1].1);
        }
    }
    out
}

pub fn self_intersections(
    m: &Mesh,
    bvh: &Bvh,
    max_pairs: usize,
) -> (Vec<u32>, Vec<(u32, u32)>, bool) {
    let n = m.nf();
    let eps = 1e-9 * m.bbox().diag().max(1e-300);
    let threads = std::thread::available_parallelism()
        .map(|x| x.get())
        .unwrap_or(1)
        .clamp(1, 4);
    let chunk = n.div_ceil(threads).max(1);
    let results: Vec<Vec<(u32, u32)>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads)
            .map(|k| {
                s.spawn(move || {
                    let mut out = vec![];
                    let lo = k * chunk;
                    let hi = ((k + 1) * chunk).min(n);
                    for i in lo..hi {
                        let ti = m.f[i];
                        if ti[0] == ti[1] || ti[1] == ti[2] || ti[0] == ti[2] {
                            continue;
                        }
                        let a = m.tri(i);
                        let q = bvh.boxes[i].inflate(eps);
                        bvh.query_box(&q, |j| {
                            let j = j as usize;
                            if j <= i || out.len() > max_pairs {
                                return;
                            }
                            let tj = m.f[j];
                            let shared = ti.iter().filter(|x| tj.contains(x)).count();
                            if shared >= 2 || tj[0] == tj[1] || tj[1] == tj[2] || tj[0] == tj[2] {
                                return;
                            }
                            if tri_tri(&a, &m.tri(j), eps) {
                                out.push((i as u32, j as u32));
                            }
                        });
                    }
                    out
                })
            })
            .collect();
        hs.into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let mut pairs: Vec<(u32, u32)> = results.into_iter().flatten().collect();
    let truncated = pairs.len() > max_pairs;
    pairs.truncate(max_pairs);
    let mut flag = vec![false; n];
    for &(a, b) in &pairs {
        flag[a as usize] = true;
        flag[b as usize] = true;
    }
    let faces = (0..n).filter(|&i| flag[i]).map(|i| i as u32).collect();
    (faces, pairs, truncated)
}

pub fn shell_signs(m: &Mesh, shell: &[u32], nshell: usize) -> Vec<f64> {
    let c = m.bbox().center();
    let mut vol = vec![0.0; nshell];
    for i in 0..m.nf() {
        let [a, b, d] = m.tri(i);
        vol[shell[i] as usize] += dot(sub(a, c), cross(sub(b, c), sub(d, c))) / 6.0;
    }
    vol
}

pub fn thin_wall(
    m: &Mesh,
    bvh: &Bvh,
    shell: &[u32],
    shell_vol: &[f64],
    samples: usize,
    threshold: f64,
    reliable: bool,
) -> (ThinWall, Vec<(u32, f64)>) {
    let n = m.nf();
    let stride = n.div_ceil(samples.max(1)).max(1);
    let diag = m.bbox().diag().max(1e-300);
    let mut hits = vec![];
    let mut taken = 0;
    let mut i = 0;
    while i < n {
        taken += 1;
        let [a, b, c] = m.tri(i);
        let nrm = tri_normal(a, b, c);
        if len(nrm) > 0.0 {
            let sign = if shell_vol[shell[i] as usize] < 0.0 {
                -1.0
            } else {
                1.0
            };
            let d = mul(nrm, -sign);
            let o = add(centroid(a, b, c), mul(d, 1e-9 * diag));
            let fi = i as u32;
            let hit = bvh.ray(m, o, d, diag * 2.0, |j, _| j != fi);
            if let Some(h) = hit {
                let hn = m.face_normal(h.face as usize);
                let hs = if shell_vol[shell[h.face as usize] as usize] < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                if dot(mul(hn, hs), d) > 0.0 {
                    hits.push((fi, h.t));
                }
            }
        }
        i += stride;
    }
    let mut v: Vec<f64> = hits.iter().map(|x| x.1).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| {
        if v.is_empty() {
            None
        } else {
            Some(v[((v.len() - 1) as f64 * p).round() as usize])
        }
    };
    let tw = ThinWall {
        samples: taken,
        hits: v.len(),
        min: v.first().copied(),
        p5: q(0.05),
        median: q(0.5),
        below: v.iter().filter(|&&x| x < threshold).count(),
        threshold,
        reliable,
    };
    (tw, hits)
}

pub fn analyze(m: &Mesh, o: &AnalyzeOpts) -> (Report, Flags) {
    let mut ms = HashMap::new();
    let t0 = Instant::now();
    let topo = Topo::build(m);
    ms.insert("topology".into(), t0.elapsed().as_secs_f64() * 1e3);
    let t1 = Instant::now();
    let mut flags = Flags::default();
    let pair = |e: usize| [topo.edges[e].a, topo.edges[e].b];
    flags.boundary = topo.boundary_edges().into_iter().map(pair).collect();
    flags.nonmanifold = topo.nonmanifold_edges().into_iter().map(pair).collect();
    flags.inconsistent = topo.inconsistent_edges().into_iter().map(pair).collect();
    flags.nm_vertices = topo.nonmanifold_vertices(m);
    flags.degenerate = degenerate_faces(m, 1e-12);
    flags.duplicate = duplicate_faces(m);
    let (shell, nshell) = topo.shells(m);
    let svol = shell_signs(m, &shell, nshell);
    let mut used = vec![false; m.nv()];
    for t in &m.f {
        for &i in t {
            used[i as usize] = true;
        }
    }
    let mut sh_faces = vec![0usize; nshell];
    let mut sh_area = vec![0.0; nshell];
    let mut sh_open = vec![false; nshell];
    let mut sh_box = vec![Aabb::empty(); nshell];
    for i in 0..m.nf() {
        let s = shell[i] as usize;
        sh_faces[s] += 1;
        sh_area[s] += m.face_area(i);
        for p in m.tri(i) {
            sh_box[s].grow(p);
        }
    }
    for e in 0..topo.edges.len() {
        if topo.edges[e].count != 2 || !topo.is_consistent(e) {
            let f = topo.faces(e)[0].0;
            sh_open[shell[f as usize] as usize] = true;
        }
    }
    let mut order: Vec<usize> = (0..nshell).collect();
    order.sort_by(|a, b| sh_faces[*b].cmp(&sh_faces[*a]));
    let shell_list = order
        .iter()
        .take(200)
        .map(|&s| ShellInfo {
            faces: sh_faces[s],
            area: sh_area[s],
            volume: svol[s],
            closed: !sh_open[s],
            inward: !sh_open[s] && svol[s] < 0.0,
            bbox: box_info(&sh_box[s]).unwrap_or(BoxInfo {
                min: [0.0; 3],
                max: [0.0; 3],
                size: [0.0; 3],
            }),
        })
        .collect::<Vec<_>>();
    let inward_shells = (0..nshell)
        .filter(|&s| !sh_open[s] && svol[s] < 0.0)
        .count();
    flags.inward = (0..m.nf())
        .filter(|&i| {
            let s = shell[i] as usize;
            !sh_open[s] && svol[s] < 0.0
        })
        .map(|i| i as u32)
        .collect();
    let loops = topo.boundary_loops(m);
    let hole_list = loops
        .iter()
        .take(500)
        .map(|l| {
            let mut per = 0.0;
            let mut c = [0.0; 3];
            for (i, &v) in l.verts.iter().enumerate() {
                let p = m.v[v as usize];
                c = add(c, p);
                if l.closed || i + 1 < l.verts.len() {
                    per += dist(p, m.v[l.verts[(i + 1) % l.verts.len()] as usize]);
                }
            }
            HoleInfo {
                edges: l.edges.len(),
                perimeter: per,
                complex: l.complex,
                closed: l.closed,
                center: mul(c, 1.0 / l.verts.len().max(1) as f64),
            }
        })
        .collect();
    ms.insert("checks".into(), t1.elapsed().as_secs_f64() * 1e3);
    let closed = m.nf() > 0 && flags.boundary.is_empty() && flags.nonmanifold.is_empty();
    let volume_reliable = closed && flags.inconsistent.is_empty();
    let mut bvh = None;
    let self_ix = if o.self_intersections && m.nf() > 0 {
        let t = Instant::now();
        let b = Bvh::build(m);
        ms.insert("bvh".into(), t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let (faces, pairs, truncated) = self_intersections(m, &b, o.max_pairs);
        ms.insert("self_intersections".into(), t.elapsed().as_secs_f64() * 1e3);
        let r = SelfIx {
            faces: faces.len(),
            pairs: pairs.len(),
            truncated,
        };
        flags.intersecting = faces;
        bvh = Some(b);
        Some(r)
    } else {
        None
    };
    let thin = if o.thin_wall && m.nf() > 0 {
        let b = bvh.take().unwrap_or_else(|| Bvh::build(m));
        let t = Instant::now();
        let (tw, hits) = thin_wall(
            m,
            &b,
            &shell,
            &svol,
            o.thin_wall_samples,
            o.min_wall,
            volume_reliable,
        );
        ms.insert("thin_wall".into(), t.elapsed().as_secs_f64() * 1e3);
        flags.thin = hits
            .iter()
            .filter(|h| h.1 < o.min_wall)
            .map(|h| h.0)
            .collect();
        Some(tw)
    } else {
        None
    };
    let rep = Report {
        vertices: m.nv(),
        faces: m.nf(),
        edges: topo.edges.len(),
        unused_vertices: used.iter().filter(|u| !**u).count(),
        bbox: box_info(&m.bbox()),
        area: m.area(),
        volume: m.signed_volume(),
        closed,
        volume_reliable,
        shells: nshell,
        shell_list,
        boundary_edges: flags.boundary.len(),
        holes: loops.len(),
        hole_list,
        nonmanifold_edges: flags.nonmanifold.len(),
        nonmanifold_vertices: flags.nm_vertices.len(),
        inconsistent_edges: flags.inconsistent.len(),
        inward_shells,
        degenerate_faces: flags.degenerate.len(),
        duplicate_faces: flags.duplicate.len(),
        self_intersections: self_ix,
        thin_wall: thin,
        ms,
    };
    (rep, flags)
}
