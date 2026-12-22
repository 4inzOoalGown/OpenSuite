use crate::bvh::Bvh;
use crate::geom::*;
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pick {
    pub face: u32,
    pub point: V3,
    pub normal: V3,
    pub distance: f64,
    pub edge: [u32; 2],
    pub edge_points: [V3; 2],
    pub edge_length: f64,
    pub vertex: u32,
    pub vertex_point: V3,
}

pub fn pick(m: &Mesh, bvh: &Bvh, o: V3, d: V3) -> Option<Pick> {
    let d = norm(d);
    if len(d) == 0.0 {
        return None;
    }
    let h = bvh.ray(m, o, d, f64::INFINITY, |_, _| true)?;
    let t = m.f[h.face as usize];
    let p = m.tri(h.face as usize);
    let mut best = (0usize, f64::INFINITY);
    for k in 0..3 {
        let a = p[k];
        let b = p[(k + 1) % 3];
        let ab = sub(b, a);
        let s = (dot(sub(h.point, a), ab) / dot(ab, ab).max(1e-300)).clamp(0.0, 1.0);
        let dd = dist(h.point, add(a, mul(ab, s)));
        if dd < best.1 {
            best = (k, dd);
        }
    }
    let k = best.0;
    let vk = (0..3)
        .min_by(|&a, &b| {
            dist(p[a], h.point)
                .partial_cmp(&dist(p[b], h.point))
                .unwrap()
        })
        .unwrap_or(0);
    Some(Pick {
        face: h.face,
        point: h.point,
        normal: tri_normal(p[0], p[1], p[2]),
        distance: h.t,
        edge: [t[k], t[(k + 1) % 3]],
        edge_points: [p[k], p[(k + 1) % 3]],
        edge_length: dist(p[k], p[(k + 1) % 3]),
        vertex: t[vk],
        vertex_point: p[vk],
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Thickness {
    pub thickness: Option<f64>,
    pub from: V3,
    pub to: Option<V3>,
    pub face: Option<u32>,
}

pub fn thickness_at(m: &Mesh, bvh: &Bvh, point: V3, face: usize, outward_sign: f64) -> Thickness {
    let n = m.face_normal(face);
    let d = mul(n, -outward_sign);
    let o = add(point, mul(d, 1e-9 * m.bbox().diag().max(1e-300)));
    let fi = face as u32;
    match bvh.ray(m, o, d, f64::INFINITY, |j, _| j != fi) {
        Some(h) => Thickness {
            thickness: Some(dist(point, h.point)),
            from: point,
            to: Some(h.point),
            face: Some(h.face),
        },
        None => Thickness {
            thickness: None,
            from: point,
            to: None,
            face: None,
        },
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SectionLoop {
    pub points: Vec<V3>,
    pub closed: bool,
    pub area: f64,
    pub length: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Section {
    pub origin: V3,
    pub normal: V3,
    pub loops: Vec<SectionLoop>,
    pub area: f64,
    pub perimeter: f64,
    pub open_chains: usize,
    pub segments: usize,
}

pub fn section(m: &Mesh, origin: V3, normal: V3) -> Section {
    let n = norm(normal);
    let (u, v) = plane_basis(n);
    let ek = |a: u32, b: u32| ((a.min(b) as u64) << 32) | a.max(b) as u64;
    let mut segs: Vec<(u64, u64, V3, V3)> = vec![];
    for i in 0..m.nf() {
        let t = m.f[i];
        let p = m.tri(i);
        let d: Vec<f64> = p
            .iter()
            .map(|x| {
                let s = dot(n, sub(*x, origin));
                if s == 0.0 {
                    1e-300
                } else {
                    s
                }
            })
            .collect();
        let mut start = None;
        let mut end = None;
        for k in 0..3 {
            let j = (k + 1) % 3;
            if (d[k] > 0.0) != (d[j] > 0.0) {
                let s = d[k] / (d[k] - d[j]);
                let x = (ek(t[k], t[j]), lerp(p[k], p[j], s));
                if d[k] > 0.0 {
                    start = Some(x);
                } else {
                    end = Some(x);
                }
            }
        }
        let (Some(a), Some(b)) = (start, end) else {
            continue;
        };
        segs.push((a.0, b.0, a.1, b.1));
    }
    let mut by_start: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        by_start.entry(s.0).or_default().push(i);
    }
    let mut used = vec![false; segs.len()];
    let mut loops = vec![];
    let mut has_pred = vec![false; segs.len()];
    for s in &segs {
        if let Some(l) = by_start.get(&s.1) {
            for &j in l {
                has_pred[j] = true;
            }
        }
    }
    let order: Vec<usize> = (0..segs.len())
        .filter(|&i| !has_pred[i])
        .chain(0..segs.len())
        .collect();
    for start in order {
        if used[start] {
            continue;
        }
        let mut pts = vec![segs[start].2];
        let mut cur = start;
        let mut closed = false;
        loop {
            used[cur] = true;
            pts.push(segs[cur].3);
            let end = segs[cur].1;
            if end == segs[start].0 {
                closed = true;
                pts.pop();
                break;
            }
            let Some(nx) = by_start
                .get(&end)
                .and_then(|l| l.iter().copied().find(|&j| !used[j]))
            else {
                break;
            };
            cur = nx;
        }
        let q: Vec<[f64; 2]> = pts
            .iter()
            .map(|p| {
                let r = sub(*p, origin);
                [dot(r, u), dot(r, v)]
            })
            .collect();
        let mut area = 0.0;
        let mut length = 0.0;
        let k = pts.len();
        for i in 0..k {
            if !closed && i + 1 == k {
                break;
            }
            let j = (i + 1) % k;
            area += q[i][0] * q[j][1] - q[j][0] * q[i][1];
            length += dist(pts[i], pts[j]);
        }
        loops.push(SectionLoop {
            points: pts,
            closed,
            area: if closed { area * 0.5 } else { 0.0 },
            length,
        });
    }
    let area = loops.iter().map(|l| l.area).sum::<f64>().abs();
    let perimeter = loops.iter().map(|l| l.length).sum();
    let open_chains = loops.iter().filter(|l| !l.closed).count();
    Section {
        origin,
        normal: n,
        loops,
        area,
        perimeter,
        open_chains,
        segments: segs.len(),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Overhang {
    pub angle_deg: f64,
    pub faces: usize,
    pub area: f64,
    pub total_area: f64,
    pub bed_faces: usize,
}

pub fn overhang(m: &Mesh, angle_deg: f64) -> (Overhang, Vec<u32>) {
    let b = m.bbox();
    let tol = 1e-6 * b.diag().max(1e-300);
    let s = angle_deg.to_radians().sin();
    let mut out = vec![];
    let mut area = 0.0;
    let mut bed = 0;
    for i in 0..m.nf() {
        let p = m.tri(i);
        let n = tri_normal(p[0], p[1], p[2]);
        if -n[2] <= s {
            continue;
        }
        if p.iter().all(|x| x[2] <= b.min[2] + tol) {
            bed += 1;
            continue;
        }
        out.push(i as u32);
        area += tri_area(p[0], p[1], p[2]);
    }
    (
        Overhang {
            angle_deg,
            faces: out.len(),
            area,
            total_area: m.area(),
            bed_faces: bed,
        },
        out,
    )
}

pub fn angle_deg(a: V3, b: V3, c: V3) -> Option<f64> {
    let u = norm(sub(a, b));
    let v = norm(sub(c, b));
    if len(u) == 0.0 || len(v) == 0.0 {
        return None;
    }
    Some(dot(u, v).clamp(-1.0, 1.0).acos().to_degrees())
}
