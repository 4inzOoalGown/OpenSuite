use crate::geom::*;
use crate::mesh::Mesh;

#[derive(Clone, Copy)]
struct Node {
    b: Aabb,
    left: u32,
    start: u32,
    count: u32,
}

pub struct Bvh {
    nodes: Vec<Node>,
    pub order: Vec<u32>,
    pub boxes: Vec<Aabb>,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub face: u32,
    pub t: f64,
    pub point: V3,
}

const LEAF: usize = 4;

impl Bvh {
    pub fn build(m: &Mesh) -> Bvh {
        let n = m.f.len();
        let mut boxes = Vec::with_capacity(n);
        let mut cent = Vec::with_capacity(n);
        for i in 0..n {
            let [a, b, c] = m.tri(i);
            let mut bx = Aabb::empty();
            bx.grow(a);
            bx.grow(b);
            bx.grow(c);
            cent.push(bx.center());
            boxes.push(bx);
        }
        let mut order: Vec<u32> = (0..n as u32).collect();
        let mut nodes = Vec::with_capacity(2 * n / LEAF + 2);
        if n > 0 {
            nodes.push(Node {
                b: Aabb::empty(),
                left: 0,
                start: 0,
                count: 0,
            });
            let mut stack = vec![(0usize, 0usize, n)];
            while let Some((ni, s, e)) = stack.pop() {
                let mut b = Aabb::empty();
                let mut cb = Aabb::empty();
                for &i in &order[s..e] {
                    b.merge(&boxes[i as usize]);
                    cb.grow(cent[i as usize]);
                }
                nodes[ni].b = b;
                if e - s <= LEAF {
                    nodes[ni].start = s as u32;
                    nodes[ni].count = (e - s) as u32;
                    continue;
                }
                let sz = cb.size();
                let axis = if sz[0] >= sz[1] && sz[0] >= sz[2] {
                    0
                } else if sz[1] >= sz[2] {
                    1
                } else {
                    2
                };
                let mid = (s + e) / 2;
                order[s..e].select_nth_unstable_by(mid - s, |a, b| {
                    cent[*a as usize][axis]
                        .partial_cmp(&cent[*b as usize][axis])
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let l = nodes.len();
                nodes.push(Node {
                    b: Aabb::empty(),
                    left: 0,
                    start: 0,
                    count: 0,
                });
                nodes.push(Node {
                    b: Aabb::empty(),
                    left: 0,
                    start: 0,
                    count: 0,
                });
                nodes[ni].left = l as u32;
                stack.push((l, s, mid));
                stack.push((l + 1, mid, e));
            }
        }
        Bvh {
            nodes,
            order,
            boxes,
        }
    }

    pub fn query_box(&self, q: &Aabb, mut f: impl FnMut(u32)) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let n = &self.nodes[ni];
            if !n.b.overlaps(q) {
                continue;
            }
            if n.count > 0 {
                for &i in &self.order[n.start as usize..(n.start + n.count) as usize] {
                    if self.boxes[i as usize].overlaps(q) {
                        f(i);
                    }
                }
            } else {
                stack.push(n.left as usize);
                stack.push(n.left as usize + 1);
            }
        }
    }

    pub fn ray(
        &self,
        m: &Mesh,
        o: V3,
        d: V3,
        tmax: f64,
        mut accept: impl FnMut(u32, f64) -> bool,
    ) -> Option<Hit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut best: Option<Hit> = None;
        let mut tbest = tmax;
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let n = &self.nodes[ni];
            if n.b.ray(o, inv, tbest).is_none() {
                continue;
            }
            if n.count > 0 {
                for &i in &self.order[n.start as usize..(n.start + n.count) as usize] {
                    let [a, b, c] = m.tri(i as usize);
                    if let Some(t) = ray_tri(o, d, a, b, c) {
                        if t < tbest && accept(i, t) {
                            tbest = t;
                            best = Some(Hit {
                                face: i,
                                t,
                                point: add(o, mul(d, t)),
                            });
                        }
                    }
                }
            } else {
                let l = n.left as usize;
                let tl = self.nodes[l].b.ray(o, inv, tbest);
                let tr = self.nodes[l + 1].b.ray(o, inv, tbest);
                match (tl, tr) {
                    (Some(x), Some(y)) => {
                        if x < y {
                            stack.push(l + 1);
                            stack.push(l);
                        } else {
                            stack.push(l);
                            stack.push(l + 1);
                        }
                    }
                    (Some(_), None) => stack.push(l),
                    (None, Some(_)) => stack.push(l + 1),
                    _ => {}
                }
            }
        }
        best
    }

    pub fn closest(&self, m: &Mesh, p: V3, max_d2: f64) -> Option<(u32, V3, f64)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best: Option<(u32, V3, f64)> = None;
        let mut bd = max_d2;
        let mut stack = vec![(0usize, self.nodes[0].b.dist2(p))];
        while let Some((ni, d)) = stack.pop() {
            if d > bd {
                continue;
            }
            let n = &self.nodes[ni];
            if n.count > 0 {
                for &i in &self.order[n.start as usize..(n.start + n.count) as usize] {
                    if self.boxes[i as usize].dist2(p) > bd {
                        continue;
                    }
                    let [a, b, c] = m.tri(i as usize);
                    let q = closest_on_tri(p, a, b, c);
                    let dd = dist2(p, q);
                    if dd < bd {
                        bd = dd;
                        best = Some((i, q, dd));
                    }
                }
            } else {
                let l = n.left as usize;
                let dl = self.nodes[l].b.dist2(p);
                let dr = self.nodes[l + 1].b.dist2(p);
                if dl < dr {
                    stack.push((l + 1, dr));
                    stack.push((l, dl));
                } else {
                    stack.push((l, dl));
                    stack.push((l + 1, dr));
                }
            }
        }
        best
    }
}
