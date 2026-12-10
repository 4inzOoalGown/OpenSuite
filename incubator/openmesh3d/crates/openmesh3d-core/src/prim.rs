use crate::geom::*;
use crate::mesh::Mesh;
use std::collections::HashMap;
use std::f64::consts::PI;

pub fn cube(min: V3, size: f64) -> Mesh {
    boxm(min, [size; 3])
}

pub fn boxm(min: V3, s: V3) -> Mesh {
    let mut v = Vec::with_capacity(8);
    for i in 0..8 {
        v.push([
            min[0] + if i & 1 != 0 { s[0] } else { 0.0 },
            min[1] + if i & 2 != 0 { s[1] } else { 0.0 },
            min[2] + if i & 4 != 0 { s[2] } else { 0.0 },
        ]);
    }
    let f = vec![
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    Mesh::new(v, f)
}

pub fn icosphere(center: V3, r: f64, subdiv: u32) -> Mesh {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut v: Vec<V3> = [
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ]
    .iter()
    .map(|p| norm(*p))
    .collect();
    let mut f: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..subdiv {
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        let mut nf = Vec::with_capacity(f.len() * 4);
        let mut m = |a: u32, b: u32, v: &mut Vec<V3>| -> u32 {
            let k = (a.min(b), a.max(b));
            *mid.entry(k).or_insert_with(|| {
                v.push(norm(lerp(v[a as usize], v[b as usize], 0.5)));
                (v.len() - 1) as u32
            })
        };
        for [a, b, c] in f {
            let ab = m(a, b, &mut v);
            let bc = m(b, c, &mut v);
            let ca = m(c, a, &mut v);
            nf.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        f = nf;
    }
    let v = v.into_iter().map(|p| add(center, mul(p, r))).collect();
    Mesh::new(v, f)
}

pub fn cylinder(center: V3, r: f64, h: f64, seg: u32) -> Mesh {
    let seg = seg.max(3);
    let mut v = vec![add(center, [0.0, 0.0, 0.0]), add(center, [0.0, 0.0, h])];
    for i in 0..seg {
        let a = 2.0 * PI * i as f64 / seg as f64;
        v.push(add(center, [r * a.cos(), r * a.sin(), 0.0]));
        v.push(add(center, [r * a.cos(), r * a.sin(), h]));
    }
    let mut f = vec![];
    for i in 0..seg {
        let j = (i + 1) % seg;
        let (b0, t0, b1, t1) = (2 + 2 * i, 3 + 2 * i, 2 + 2 * j, 3 + 2 * j);
        f.push([0, b1, b0]);
        f.push([1, t0, t1]);
        f.push([b0, b1, t1]);
        f.push([b0, t1, t0]);
    }
    Mesh::new(v, f)
}

pub fn torus(big: f64, small: f64, n: u32, m: u32) -> Mesh {
    let mut v = Vec::with_capacity((n * m) as usize);
    for i in 0..n {
        let u = 2.0 * PI * i as f64 / n as f64;
        for j in 0..m {
            let w = 2.0 * PI * j as f64 / m as f64;
            let rr = big + small * w.cos();
            v.push([rr * u.cos(), rr * u.sin(), small * w.sin()]);
        }
    }
    let mut f = Vec::with_capacity((2 * n * m) as usize);
    for i in 0..n {
        let i1 = (i + 1) % n;
        for j in 0..m {
            let j1 = (j + 1) % m;
            let a = i * m + j;
            let b = i1 * m + j;
            let c = i1 * m + j1;
            let d = i * m + j1;
            f.push([a, b, c]);
            f.push([a, c, d]);
        }
    }
    Mesh::new(v, f)
}

pub fn grid_plane(n: u32, size: f64) -> Mesh {
    let mut v = vec![];
    for j in 0..=n {
        for i in 0..=n {
            v.push([size * i as f64 / n as f64, size * j as f64 / n as f64, 0.0]);
        }
    }
    let mut f = vec![];
    let w = n + 1;
    for j in 0..n {
        for i in 0..n {
            let a = j * w + i;
            f.push([a, a + 1, a + w + 1]);
            f.push([a, a + w + 1, a + w]);
        }
    }
    Mesh::new(v, f)
}

pub fn cube_with_hole() -> Mesh {
    let mut m = cube([0.0; 3], 1.0);
    m.retain_faces(&[
        true, true, false, false, true, true, true, true, true, true, true, true,
    ]);
    m.compact();
    m
}

pub fn two_cubes_sharing_edge() -> Mesh {
    let mut m = cube([0.0; 3], 1.0);
    m.append(&cube([1.0, 1.0, 0.0], 1.0));
    let mut w = crate::repair::weld_map(&m, 1e-9);
    w.apply(&mut m);
    m
}

pub fn flipped_faces() -> Mesh {
    let mut m = cube([0.0; 3], 1.0);
    m.flip(2);
    m.flip(3);
    m
}

pub fn with_degenerate_faces() -> Mesh {
    let mut m = cube([0.0; 3], 1.0);
    m.v.push([0.5, 0.0, 0.0]);
    let k = (m.v.len() - 1) as u32;
    m.push_face([0, 1, k], 0);
    m.push_face([2, 2, 3], 0);
    m
}

pub fn intersecting_boxes() -> Mesh {
    let mut m = cube([0.0; 3], 1.0);
    m.append(&cube([0.5, 0.5, 0.5], 1.0));
    m
}
