use crate::geom::*;

fn plane_dists(t: &[V3; 3], o: V3, n: V3, eps: f64) -> [f64; 3] {
    let mut d = [0.0; 3];
    for i in 0..3 {
        let x = dot(n, sub(t[i], o));
        d[i] = if x.abs() < eps { 0.0 } else { x };
    }
    d
}

fn interval(p: [f64; 3], d: [f64; 3]) -> Option<(f64, f64)> {
    let iso = if d[0] * d[1] > 0.0 {
        2
    } else if d[0] * d[2] > 0.0 {
        1
    } else if d[1] * d[2] > 0.0 || d[0] != 0.0 {
        0
    } else if d[1] != 0.0 {
        1
    } else if d[2] != 0.0 {
        2
    } else {
        return None;
    };
    let j = (iso + 1) % 3;
    let k = (iso + 2) % 3;
    let tj = p[iso] + (p[j] - p[iso]) * d[iso] / (d[iso] - d[j]);
    let tk = p[iso] + (p[k] - p[iso]) * d[iso] / (d[iso] - d[k]);
    let tj = if tj.is_finite() { tj } else { p[j] };
    let tk = if tk.is_finite() { tk } else { p[k] };
    Some((tj.min(tk), tj.max(tk)))
}

pub fn tri_tri(a: &[V3; 3], b: &[V3; 3], eps: f64) -> bool {
    let nb = tri_normal(b[0], b[1], b[2]);
    let na = tri_normal(a[0], a[1], a[2]);
    if len(na) == 0.0 || len(nb) == 0.0 {
        return false;
    }
    let da = plane_dists(a, b[0], nb, eps);
    if (da[0] > 0.0 && da[1] > 0.0 && da[2] > 0.0) || (da[0] < 0.0 && da[1] < 0.0 && da[2] < 0.0) {
        return false;
    }
    if da == [0.0; 3] {
        return coplanar(a, b, nb, eps);
    }
    if !(da.iter().any(|x| *x > 0.0) && da.iter().any(|x| *x < 0.0)) {
        return false;
    }
    let db = plane_dists(b, a[0], na, eps);
    if (db[0] > 0.0 && db[1] > 0.0 && db[2] > 0.0) || (db[0] < 0.0 && db[1] < 0.0 && db[2] < 0.0) {
        return false;
    }
    if db == [0.0; 3] {
        return coplanar(a, b, nb, eps);
    }
    if !(db.iter().any(|x| *x > 0.0) && db.iter().any(|x| *x < 0.0)) {
        return false;
    }
    let dir = norm(cross(na, nb));
    if len(dir) < 1e-12 {
        return coplanar(a, b, nb, eps);
    }
    let pa = [dot(dir, a[0]), dot(dir, a[1]), dot(dir, a[2])];
    let pb = [dot(dir, b[0]), dot(dir, b[1]), dot(dir, b[2])];
    let (Some(ia), Some(ib)) = (interval(pa, da), interval(pb, db)) else {
        return false;
    };
    ia.1.min(ib.1) - ia.0.max(ib.0) > eps
}

fn proj(n: V3) -> (usize, usize) {
    let ax = [n[0].abs(), n[1].abs(), n[2].abs()];
    if ax[0] >= ax[1] && ax[0] >= ax[2] {
        (1, 2)
    } else if ax[1] >= ax[2] {
        (0, 2)
    } else {
        (0, 1)
    }
}

fn orient2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn strictly_inside(p: [f64; 2], t: &[[f64; 2]; 3], eps2: f64) -> bool {
    let s = orient2(t[0], t[1], t[2]).signum();
    (0..3).all(|i| orient2(t[i], t[(i + 1) % 3], p) * s > eps2)
}

fn coplanar(a: &[V3; 3], b: &[V3; 3], n: V3, eps: f64) -> bool {
    let (x, y) = proj(n);
    let a2 = [[a[0][x], a[0][y]], [a[1][x], a[1][y]], [a[2][x], a[2][y]]];
    let b2 = [[b[0][x], b[0][y]], [b[1][x], b[1][y]], [b[2][x], b[2][y]]];
    let scale = a
        .iter()
        .chain(b.iter())
        .map(|p| len(*p))
        .fold(1e-300, f64::max)
        .max(eps);
    let e2 = eps * scale;
    for i in 0..3 {
        let (p, q) = (a2[i], a2[(i + 1) % 3]);
        for j in 0..3 {
            let (r, s) = (b2[j], b2[(j + 1) % 3]);
            let d1 = orient2(p, q, r);
            let d2 = orient2(p, q, s);
            let d3 = orient2(r, s, p);
            let d4 = orient2(r, s, q);
            if ((d1 > e2 && d2 < -e2) || (d1 < -e2 && d2 > e2))
                && ((d3 > e2 && d4 < -e2) || (d3 < -e2 && d4 > e2))
            {
                return true;
            }
        }
    }
    let ca = [
        (a2[0][0] + a2[1][0] + a2[2][0]) / 3.0,
        (a2[0][1] + a2[1][1] + a2[2][1]) / 3.0,
    ];
    let cb = [
        (b2[0][0] + b2[1][0] + b2[2][0]) / 3.0,
        (b2[0][1] + b2[1][1] + b2[2][1]) / 3.0,
    ];
    a2.iter()
        .chain(std::iter::once(&ca))
        .any(|p| strictly_inside(*p, &b2, e2))
        || b2
            .iter()
            .chain(std::iter::once(&cb))
            .any(|p| strictly_inside(*p, &a2, e2))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_and_separate() {
        let a = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        let b = [[0.5, 0.5, -1.0], [0.5, 0.5, 1.0], [1.5, 0.2, 0.0]];
        assert!(tri_tri(&a, &b, 1e-9));
        let c = [[0.5, 0.5, 1.0], [0.5, 0.5, 2.0], [1.5, 0.2, 1.5]];
        assert!(!tri_tri(&a, &c, 1e-9));
        let touch = [[0.0, 0.0, 0.0], [-1.0, 0.0, 1.0], [-1.0, 1.0, 1.0]];
        assert!(!tri_tri(&a, &touch, 1e-9));
        let cop = [[0.2, 0.2, 0.0], [3.0, 0.2, 0.0], [0.2, 3.0, 0.0]];
        assert!(tri_tri(&a, &cop, 1e-9));
        let cop_apart = [[5.0, 5.0, 0.0], [6.0, 5.0, 0.0], [5.0, 6.0, 0.0]];
        assert!(!tri_tri(&a, &cop_apart, 1e-9));
    }
}
