use crate::error::{Error, Result};
use crate::geom::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    pub material: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub v: Vec<V3>,
    pub f: Vec<[u32; 3]>,
    pub fpart: Vec<u32>,
    pub parts: Vec<Part>,
    pub normals: Option<Vec<V3>>,
    pub mtllibs: Vec<String>,
}

impl Mesh {
    pub fn new(v: Vec<V3>, f: Vec<[u32; 3]>) -> Mesh {
        let n = f.len();
        Mesh {
            v,
            f,
            fpart: vec![0; n],
            parts: vec![Part::default()],
            normals: None,
            mtllibs: vec![],
        }
    }

    pub fn from_soup(tris: &[[V3; 3]]) -> Mesh {
        let mut map: HashMap<[u64; 3], u32> = HashMap::with_capacity(tris.len() / 2 + 8);
        let mut v = Vec::with_capacity(tris.len() / 2 + 8);
        let mut f = Vec::with_capacity(tris.len());
        for t in tris {
            let mut idx = [0u32; 3];
            for (k, p) in t.iter().enumerate() {
                let key = [
                    norm_zero(p[0]).to_bits(),
                    norm_zero(p[1]).to_bits(),
                    norm_zero(p[2]).to_bits(),
                ];
                idx[k] = *map.entry(key).or_insert_with(|| {
                    v.push(*p);
                    (v.len() - 1) as u32
                });
            }
            f.push(idx);
        }
        Mesh::new(v, f)
    }

    pub fn nv(&self) -> usize {
        self.v.len()
    }
    pub fn nf(&self) -> usize {
        self.f.len()
    }

    pub fn tri(&self, i: usize) -> [V3; 3] {
        let t = self.f[i];
        [
            self.v[t[0] as usize],
            self.v[t[1] as usize],
            self.v[t[2] as usize],
        ]
    }

    pub fn face_area(&self, i: usize) -> f64 {
        let [a, b, c] = self.tri(i);
        tri_area(a, b, c)
    }

    pub fn face_normal(&self, i: usize) -> V3 {
        let [a, b, c] = self.tri(i);
        tri_normal(a, b, c)
    }

    pub fn bbox(&self) -> Aabb {
        let mut b = Aabb::empty();
        for t in &self.f {
            for &i in t {
                b.grow(self.v[i as usize]);
            }
        }
        if b.is_empty() {
            for p in &self.v {
                b.grow(*p);
            }
        }
        b
    }

    pub fn area(&self) -> f64 {
        (0..self.nf()).map(|i| self.face_area(i)).sum()
    }

    pub fn signed_volume(&self) -> f64 {
        let c = self.bbox().center();
        let c = if c[0].is_finite() { c } else { [0.0; 3] };
        let mut s = 0.0;
        for i in 0..self.nf() {
            let [a, b, d] = self.tri(i);
            s += dot(sub(a, c), cross(sub(b, c), sub(d, c)));
        }
        s / 6.0
    }

    pub fn add_part(&mut self, p: Part) -> u32 {
        if let Some(i) = self.parts.iter().position(|x| *x == p) {
            return i as u32;
        }
        self.parts.push(p);
        (self.parts.len() - 1) as u32
    }

    pub fn push_face(&mut self, f: [u32; 3], part: u32) {
        self.f.push(f);
        self.fpart.push(part);
    }

    pub fn retain_faces(&mut self, keep: &[bool]) -> usize {
        let before = self.f.len();
        let mut j = 0;
        for i in 0..before {
            if keep[i] {
                self.f[j] = self.f[i];
                self.fpart[j] = self.fpart[i];
                j += 1;
            }
        }
        self.f.truncate(j);
        self.fpart.truncate(j);
        before - j
    }

    pub fn compact(&mut self) -> usize {
        let mut used = vec![u32::MAX; self.v.len()];
        let mut nv = Vec::new();
        let mut nn = Vec::new();
        for t in self.f.iter_mut() {
            for i in t.iter_mut() {
                let o = *i as usize;
                if used[o] == u32::MAX {
                    used[o] = nv.len() as u32;
                    nv.push(self.v[o]);
                    if let Some(n) = &self.normals {
                        nn.push(n[o]);
                    }
                }
                *i = used[o];
            }
        }
        let removed = self.v.len() - nv.len();
        self.v = nv;
        if self.normals.is_some() {
            self.normals = Some(nn);
        }
        removed
    }

    pub fn flip(&mut self, i: usize) {
        self.f[i].swap(1, 2);
    }

    pub fn transform(&mut self, m: &M4) {
        for p in self.v.iter_mut() {
            *p = apply(m, *p);
        }
        if let Some(ns) = &mut self.normals {
            for n in ns.iter_mut() {
                *n = norm(apply_dir(m, *n));
            }
        }
        if det3(m) < 0.0 {
            for t in self.f.iter_mut() {
                t.swap(1, 2);
            }
            if let Some(ns) = &mut self.normals {
                for n in ns.iter_mut() {
                    *n = mul(*n, -1.0);
                }
            }
        }
    }

    pub fn append(&mut self, o: &Mesh) {
        let base = self.v.len() as u32;
        if self.normals.is_some() || o.normals.is_some() {
            let mut a = self
                .normals
                .take()
                .unwrap_or_else(|| vec![[0.0; 3]; self.v.len()]);
            a.extend(
                o.normals
                    .clone()
                    .unwrap_or_else(|| vec![[0.0; 3]; o.v.len()]),
            );
            self.normals = Some(a);
        }
        self.v.extend_from_slice(&o.v);
        let map: Vec<u32> = o.parts.iter().map(|p| self.add_part(p.clone())).collect();
        for (i, t) in o.f.iter().enumerate() {
            self.push_face(
                [t[0] + base, t[1] + base, t[2] + base],
                map[o.fpart[i] as usize],
            );
        }
        for l in &o.mtllibs {
            if !self.mtllibs.contains(l) {
                self.mtllibs.push(l.clone());
            }
        }
    }

    pub fn validate(&self) -> Result<()> {
        let n = self.v.len() as u32;
        if let Some(i) = self.f.iter().position(|t| t.iter().any(|&x| x >= n)) {
            return Err(Error::new(
                "index_out_of_range",
                format!("face {i} refers to a vertex that does not exist"),
            )
            .with("face", i));
        }
        if let Some(i) = self.v.iter().position(|p| !finite(*p)) {
            return Err(Error::new(
                "non_finite",
                format!("vertex {i} has a non-finite coordinate"),
            )
            .with("vertex", i));
        }
        if self.fpart.len() != self.f.len() {
            return Err(Error::new("internal", "face part list out of sync"));
        }
        Ok(())
    }

    pub fn vertex_normals(&self) -> Vec<V3> {
        let mut n = vec![[0.0; 3]; self.v.len()];
        for i in 0..self.nf() {
            let [a, b, c] = self.tri(i);
            let w = tri_cross(a, b, c);
            for &k in &self.f[i] {
                n[k as usize] = add(n[k as usize], w);
            }
        }
        n.into_iter().map(norm).collect()
    }

    pub fn subset(&self, faces: &[usize]) -> Mesh {
        let mut m = Mesh {
            v: self.v.clone(),
            f: faces.iter().map(|&i| self.f[i]).collect(),
            fpart: faces.iter().map(|&i| self.fpart[i]).collect(),
            parts: self.parts.clone(),
            normals: self.normals.clone(),
            mtllibs: self.mtllibs.clone(),
        };
        m.compact();
        m
    }
}

fn norm_zero(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        x
    }
}
