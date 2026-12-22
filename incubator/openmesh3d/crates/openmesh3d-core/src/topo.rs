use crate::mesh::Mesh;

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub a: u32,
    pub b: u32,
    pub start: u32,
    pub count: u32,
}

pub struct Topo {
    pub edges: Vec<Edge>,
    pub ef: Vec<(u32, bool)>,
    pub fe: Vec<[u32; 3]>,
}

impl Topo {
    pub fn build(m: &Mesh) -> Topo {
        let nf = m.f.len();
        let mut keys: Vec<(u64, u32)> = Vec::with_capacity(nf * 3);
        for (fi, t) in m.f.iter().enumerate() {
            for k in 0..3 {
                let a = t[k];
                let b = t[(k + 1) % 3];
                if a == b {
                    continue;
                }
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                let key = ((lo as u64) << 32) | hi as u64;
                keys.push((key, ((fi as u32) << 2) | k as u32));
            }
        }
        keys.sort_unstable();
        let mut edges = Vec::new();
        let mut ef = Vec::with_capacity(keys.len());
        let mut fe = vec![[u32::MAX; 3]; nf];
        let mut i = 0;
        while i < keys.len() {
            let key = keys[i].0;
            let start = ef.len() as u32;
            let ei = edges.len() as u32;
            let mut j = i;
            while j < keys.len() && keys[j].0 == key {
                let fi = keys[j].1 >> 2;
                let k = (keys[j].1 & 3) as usize;
                let t = m.f[fi as usize];
                let fwd = t[k] < t[(k + 1) % 3];
                ef.push((fi, fwd));
                fe[fi as usize][k] = ei;
                j += 1;
            }
            edges.push(Edge {
                a: (key >> 32) as u32,
                b: key as u32,
                start,
                count: (j - i) as u32,
            });
            i = j;
        }
        Topo { edges, ef, fe }
    }

    pub fn faces(&self, e: usize) -> &[(u32, bool)] {
        let x = &self.edges[e];
        &self.ef[x.start as usize..(x.start + x.count) as usize]
    }

    pub fn is_boundary(&self, e: usize) -> bool {
        self.edges[e].count == 1
    }

    pub fn is_manifold(&self, e: usize) -> bool {
        self.edges[e].count == 2
    }

    pub fn is_consistent(&self, e: usize) -> bool {
        let f = self.faces(e);
        f.len() != 2 || f[0].1 != f[1].1
    }

    pub fn neighbor(&self, e: usize, f: u32) -> Option<u32> {
        let fs = self.faces(e);
        if fs.len() != 2 {
            return None;
        }
        Some(if fs[0].0 == f { fs[1].0 } else { fs[0].0 })
    }

    pub fn boundary_edges(&self) -> Vec<usize> {
        (0..self.edges.len())
            .filter(|&e| self.is_boundary(e))
            .collect()
    }

    pub fn nonmanifold_edges(&self) -> Vec<usize> {
        (0..self.edges.len())
            .filter(|&e| self.edges[e].count > 2)
            .collect()
    }

    pub fn inconsistent_edges(&self) -> Vec<usize> {
        (0..self.edges.len())
            .filter(|&e| !self.is_consistent(e))
            .collect()
    }

    pub fn shells(&self, m: &Mesh) -> (Vec<u32>, usize) {
        let nf = m.f.len();
        let mut uf = UnionFind::new(nf);
        for e in 0..self.edges.len() {
            let fs = self.faces(e);
            for w in fs.windows(2) {
                uf.union(w[0].0 as usize, w[1].0 as usize);
            }
        }
        let mut id = vec![u32::MAX; nf];
        let mut map = std::collections::HashMap::new();
        for (f, slot) in id.iter_mut().enumerate() {
            let r = uf.find(f);
            let n = map.len() as u32;
            *slot = *map.entry(r).or_insert(n);
        }
        (id, map.len())
    }

    pub fn vertex_faces(m: &Mesh) -> (Vec<u32>, Vec<u32>) {
        let nv = m.v.len();
        let mut cnt = vec![0u32; nv + 1];
        for t in &m.f {
            for &i in t {
                cnt[i as usize + 1] += 1;
            }
        }
        for i in 0..nv {
            cnt[i + 1] += cnt[i];
        }
        let mut pos = cnt.clone();
        let mut list = vec![0u32; cnt[nv] as usize];
        for (fi, t) in m.f.iter().enumerate() {
            for &i in t {
                let p = &mut pos[i as usize];
                list[*p as usize] = fi as u32;
                *p += 1;
            }
        }
        (cnt, list)
    }

    fn fan_labels(&self, m: &Mesh, v: usize, fs: &[u32], uf: &mut UnionFind) {
        uf.reset(fs.len());
        for (i, &f) in fs.iter().enumerate() {
            let t = m.f[f as usize];
            for k in 0..3 {
                if t[k] as usize != v && t[(k + 1) % 3] as usize != v {
                    continue;
                }
                let e = self.fe[f as usize][k];
                if e == u32::MAX || !self.is_manifold(e as usize) {
                    continue;
                }
                if let Some(g) = self.neighbor(e as usize, f) {
                    if let Some(j) = fs.iter().position(|&x| x == g) {
                        uf.union(i, j);
                    }
                }
            }
        }
    }

    pub fn vertex_fans(&self, m: &Mesh) -> Vec<Vec<Vec<u32>>> {
        let (off, list) = Topo::vertex_faces(m);
        let nv = m.v.len();
        let mut out = vec![Vec::new(); nv];
        let mut uf = UnionFind::new(0);
        for (v, slot) in out.iter_mut().enumerate() {
            let fs = &list[off[v] as usize..off[v + 1] as usize];
            if fs.is_empty() {
                continue;
            }
            self.fan_labels(m, v, fs, &mut uf);
            let mut groups: Vec<(usize, Vec<u32>)> = Vec::new();
            for (i, &f) in fs.iter().enumerate() {
                let r = uf.find(i);
                match groups.iter_mut().find(|g| g.0 == r) {
                    Some(g) => g.1.push(f),
                    None => groups.push((r, vec![f])),
                }
            }
            *slot = groups.into_iter().map(|g| g.1).collect();
        }
        out
    }

    pub fn fan_counts(&self, m: &Mesh) -> Vec<u32> {
        let (off, list) = Topo::vertex_faces(m);
        let nv = m.v.len();
        let mut out = vec![0u32; nv];
        let mut uf = UnionFind::new(0);
        for (v, slot) in out.iter_mut().enumerate() {
            let fs = &list[off[v] as usize..off[v + 1] as usize];
            if fs.is_empty() {
                continue;
            }
            self.fan_labels(m, v, fs, &mut uf);
            *slot = (0..fs.len()).filter(|&i| uf.find(i) == i).count() as u32;
        }
        out
    }

    pub fn nonmanifold_vertices(&self, m: &Mesh) -> Vec<u32> {
        let fans = self.fan_counts(m);
        let mut on_nm_edge = vec![false; m.v.len()];
        for e in self.nonmanifold_edges() {
            on_nm_edge[self.edges[e].a as usize] = true;
            on_nm_edge[self.edges[e].b as usize] = true;
        }
        fans.iter()
            .enumerate()
            .filter(|(v, f)| **f > 1 || on_nm_edge[*v])
            .map(|(v, _)| v as u32)
            .collect()
    }

    pub fn boundary_loops(&self, m: &Mesh) -> Vec<Loop> {
        let mut out_edges: std::collections::HashMap<u32, Vec<(u32, usize)>> =
            std::collections::HashMap::new();
        for e in self.boundary_edges() {
            let (f, _) = self.faces(e)[0];
            let t = m.f[f as usize];
            let ed = self.edges[e];
            let k = (0..3).find(|&k| {
                let (x, y) = (t[k], t[(k + 1) % 3]);
                (x == ed.a && y == ed.b) || (x == ed.b && y == ed.a)
            });
            let Some(k) = k else { continue };
            let (x, y) = (t[k], t[(k + 1) % 3]);
            out_edges.entry(y).or_default().push((x, e));
        }
        let mut used = std::collections::HashSet::new();
        let mut loops = Vec::new();
        let mut starts: Vec<u32> = out_edges.keys().copied().collect();
        starts.sort_unstable();
        for s in starts {
            while let Some(first) = out_edges
                .get(&s)
                .and_then(|l| l.iter().find(|x| !used.contains(&x.1)).copied())
            {
                let mut verts = vec![s];
                let mut edges = vec![first.1];
                used.insert(first.1);
                let mut cur = first.0;
                let mut closed = false;
                let mut complex = out_edges.get(&s).map(|l| l.len() > 1).unwrap_or(false);
                while verts.len() <= self.edges.len() {
                    if cur == s {
                        closed = true;
                        break;
                    }
                    verts.push(cur);
                    let Some(l) = out_edges.get(&cur) else { break };
                    if l.len() > 1 {
                        complex = true;
                    }
                    let Some(nx) = l.iter().find(|x| !used.contains(&x.1)).copied() else {
                        break;
                    };
                    used.insert(nx.1);
                    edges.push(nx.1);
                    cur = nx.0;
                }
                let mut seen = std::collections::HashSet::new();
                if verts.iter().any(|v| !seen.insert(*v)) {
                    complex = true;
                }
                loops.push(Loop {
                    verts,
                    edges,
                    closed,
                    complex,
                });
            }
        }
        loops
    }
}

#[derive(Clone, Debug)]
pub struct Loop {
    pub verts: Vec<u32>,
    pub edges: Vec<usize>,
    pub closed: bool,
    pub complex: bool,
}

pub struct UnionFind {
    p: Vec<u32>,
}

impl UnionFind {
    pub fn new(n: usize) -> UnionFind {
        UnionFind {
            p: (0..n as u32).collect(),
        }
    }
    pub fn reset(&mut self, n: usize) {
        self.p.clear();
        self.p.extend(0..n as u32);
    }
    pub fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.p[r] as usize != r {
            r = self.p[r] as usize;
        }
        let mut c = x;
        while self.p[c] as usize != r {
            let n = self.p[c] as usize;
            self.p[c] = r as u32;
            c = n;
        }
        r
    }
    pub fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.p[ra.max(rb)] = ra.min(rb) as u32;
        }
    }
}
