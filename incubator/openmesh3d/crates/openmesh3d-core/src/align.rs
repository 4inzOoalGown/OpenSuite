use crate::bvh::Bvh;
use crate::geom::*;
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};

pub fn place_on_bed(m: &mut Mesh) -> V3 {
    let b = m.bbox();
    if b.is_empty() {
        return [0.0; 3];
    }
    let t = [0.0, 0.0, -b.min[2]];
    m.transform(&translation(t));
    t
}

pub fn center_xy(m: &mut Mesh, at: [f64; 2]) -> V3 {
    let b = m.bbox();
    if b.is_empty() {
        return [0.0; 3];
    }
    let c = b.center();
    let t = [at[0] - c[0], at[1] - c[1], 0.0];
    m.transform(&translation(t));
    t
}

pub fn face_to_bed(m: &mut Mesh, face: usize) -> Option<M4> {
    if face >= m.nf() {
        return None;
    }
    let n = m.face_normal(face);
    if len(n) == 0.0 {
        return None;
    }
    let c = m.bbox().center();
    let r = rotation_between(n, [0.0, 0.0, -1.0]);
    let mt = mat_mul(&translation(c), &mat_mul(&r, &translation(mul(c, -1.0))));
    m.transform(&mt);
    let t = place_on_bed(m);
    Some(mat_mul(&translation(t), &mt))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TransformSpec {
    pub translate: V3,
    pub rotate_deg: V3,
    pub scale: Option<V3>,
    pub about_center: Option<bool>,
}

pub fn transform_matrix(m: &Mesh, s: &TransformSpec) -> M4 {
    let c = if s.about_center.unwrap_or(true) {
        m.bbox().center()
    } else {
        [0.0; 3]
    };
    let c = if finite(c) { c } else { [0.0; 3] };
    let sc = s.scale.unwrap_or([1.0; 3]);
    let local = mat_mul(&rotation_xyz_deg(s.rotate_deg), &scaling(sc));
    let around = mat_mul(
        &translation(c),
        &mat_mul(&local, &translation(mul(c, -1.0))),
    );
    mat_mul(&translation(s.translate), &around)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IcpResult {
    pub iterations: u32,
    pub rms_before: f64,
    pub rms_after: f64,
    pub samples: usize,
    pub matrix: M4,
    pub converged: bool,
}

fn best_rigid(src: &[V3], dst: &[V3]) -> M4 {
    let n = src.len() as f64;
    let cs = mul(src.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / n);
    let cd = mul(dst.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / n);
    let mut s = [[0.0; 3]; 3];
    for (p, q) in src.iter().zip(dst) {
        let a = sub(*p, cs);
        let b = sub(*q, cd);
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += a[i] * b[j];
            }
        }
    }
    let [[sxx, sxy, sxz], [syx, syy, syz], [szx, szy, szz]] = s;
    let nm = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let (vals, vecs) = jacobi_eigen4(nm);
    let k = (0..4)
        .max_by(|a, b| vals[*a].partial_cmp(&vals[*b]).unwrap())
        .unwrap_or(0);
    let (w, x, y, z) = (vecs[0][k], vecs[1][k], vecs[2][k], vecs[3][k]);
    let r = [
        [
            w * w + x * x - y * y - z * z,
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
            0.0,
        ],
        [
            2.0 * (x * y + w * z),
            w * w - x * x + y * y - z * z,
            2.0 * (y * z - w * x),
            0.0,
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            w * w - x * x - y * y + z * z,
            0.0,
        ],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let t = sub(cd, apply(&r, cs));
    mat_mul(&translation(t), &r)
}

pub fn icp(
    src: &Mesh,
    dst: &Mesh,
    max_iter: u32,
    samples: usize,
    init_centroid: bool,
) -> Option<IcpResult> {
    if src.nv() == 0 || dst.nf() == 0 {
        return None;
    }
    let bvh = Bvh::build(dst);
    let stride = src.nv().div_ceil(samples.max(1)).max(1);
    let pts: Vec<V3> = src.v.iter().step_by(stride).copied().collect();
    let big = f64::INFINITY;
    let rms = |mt: &M4| -> (f64, Vec<V3>, Vec<V3>) {
        let mut s = 0.0;
        let mut a = Vec::with_capacity(pts.len());
        let mut b = Vec::with_capacity(pts.len());
        for p in &pts {
            let q = apply(mt, *p);
            if let Some((_, c, d2)) = bvh.closest(dst, q, big) {
                s += d2;
                a.push(q);
                b.push(c);
            }
        }
        ((s / a.len().max(1) as f64).sqrt(), a, b)
    };
    let mut mt = identity();
    let (rms0, _, _) = rms(&mt);
    if init_centroid {
        let cs = src.bbox().center();
        let cd = dst.bbox().center();
        let t = translation(sub(cd, cs));
        if rms(&t).0 < rms0 {
            mt = t;
        }
    }
    let mut last = f64::INFINITY;
    let mut it = 0;
    let mut converged = false;
    while it < max_iter {
        it += 1;
        let (e, a, b) = rms(&mt);
        if a.len() < 3 {
            break;
        }
        let step = best_rigid(&a, &b);
        mt = mat_mul(&step, &mt);
        if (last - e).abs() <= 1e-12 * (1.0 + e) {
            converged = true;
            break;
        }
        last = e;
    }
    let (rms1, _, _) = rms(&mt);
    Some(IcpResult {
        iterations: it,
        rms_before: rms0,
        rms_after: rms1,
        samples: pts.len(),
        matrix: mt,
        converged,
    })
}
