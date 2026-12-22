use crate::boolean::{boolean, closed_manifold, Op};
use crate::bvh::Bvh;
use crate::cap::{loop_area, trace_loops, triangulate, P2};
use crate::error::{Error, Result};
use crate::geom::*;
use crate::measure;
use crate::mesh::Mesh;
use crate::prim;
use crate::repair::make_manifold;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const VOLUME_TOLERANCE: f64 = 1e-6;
pub const MAX_PARTS: usize = 64;
const PLANE_BAND: f64 = 1e-7;
const PIN_SEGMENTS: u32 = 48;

#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub origin: V3,
    pub normal: V3,
}

fn failed(msg: &str) -> Error {
    Error::new("split_failed", msg)
}

pub fn check_input(m: &Mesh) -> Result<f64> {
    if !closed_manifold(m) {
        return Err(Error::new(
            "split_needs_closed",
            "Splitting needs a closed, manifold, consistently oriented mesh",
        ));
    }
    let v = m.signed_volume();
    if v <= 0.0 {
        return Err(Error::new(
            "split_needs_outward",
            "Normals must point outward (positive volume)",
        ));
    }
    Ok(v)
}

struct Side {
    f: Vec<[u32; 3]>,
    part: Vec<u32>,
    rim: HashMap<[u32; 2], u32>,
}

impl Side {
    fn polygon(&mut self, v: &[V3], on: &[bool], poly: &[u32], part: u32) {
        let mut push = |t: [u32; 3]| {
            self.f.push(t);
            self.part.push(part);
        };
        let p = |i: usize| v[poly[i] as usize];
        match poly.len() {
            3 => push([poly[0], poly[1], poly[2]]),
            4 if dist2(p(0), p(2)) <= dist2(p(1), p(3)) => {
                push([poly[0], poly[1], poly[2]]);
                push([poly[0], poly[2], poly[3]]);
            }
            4 => {
                push([poly[0], poly[1], poly[3]]);
                push([poly[1], poly[2], poly[3]]);
            }
            _ => {}
        }
        for k in 0..poly.len() {
            let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
            if on[a as usize] && on[b as usize] && self.rim.remove(&[b, a]).is_none() {
                self.rim.insert([a, b], part);
            }
        }
    }

    fn close(mut self, v: &[V3], src: &Mesh, plane: &Plane, up: bool) -> Result<(Mesh, f64)> {
        let (a, b) = plane_basis(plane.normal);
        let (a, b) = if up { (b, a) } else { (a, b) };
        let mut ids: HashMap<u32, u32> = HashMap::with_capacity(self.rim.len());
        let mut back = vec![];
        let mut pts: Vec<P2> = vec![];
        let mut rim: Vec<([u32; 2], u32)> = self.rim.iter().map(|(e, p)| (*e, *p)).collect();
        rim.sort_unstable();
        let edges: Vec<[u32; 2]> = rim
            .iter()
            .map(|(e, _)| {
                [e[1], e[0]].map(|i| {
                    *ids.entry(i).or_insert_with(|| {
                        let r = sub(v[i as usize], plane.origin);
                        pts.push([dot(r, a), dot(r, b)]);
                        back.push(i);
                        pts.len() as u32 - 1
                    })
                })
            })
            .collect();
        let mut starts = vec![0u8; pts.len()];
        for e in &edges {
            starts[e[0] as usize] = starts[e[0] as usize].saturating_add(1);
        }
        let pinched = starts.iter().any(|&n| n != 1);
        let loops = trace_loops(&pts, &edges).map_err(failed)?;
        let mut part_of = vec![0u32; pts.len()];
        for (e, (_, p)) in edges.iter().zip(&rim) {
            part_of[e[0] as usize] = *p;
        }
        let area = loops.iter().map(|l| loop_area(&pts, l)).sum::<f64>().abs();
        for t in triangulate(&pts, loops).map_err(failed)? {
            self.part.push(part_of[t[0] as usize]);
            self.f.push(t.map(|i| back[i as usize]));
        }
        let mut m = Mesh {
            v: v.to_vec(),
            f: self.f,
            fpart: self.part,
            parts: src.parts.clone(),
            normals: None,
            mtllibs: src.mtllibs.clone(),
        };
        m.compact();
        if pinched {
            make_manifold(&mut m);
        }
        if !closed_manifold(&m) {
            return Err(failed("one part would not be closed"));
        }
        Ok((m, area))
    }
}

/// Parts below and above the plane; the input must have passed check_input
pub fn cut(m: &Mesh, plane: &Plane, volume: f64) -> Result<Option<(Mesh, Mesh)>> {
    let n = norm(plane.normal);
    if len(n) == 0.0 || !finite(n) || !finite(plane.origin) {
        return Err(Error::new("bad_args", "Plane normal must not be zero"));
    }
    let plane = Plane {
        origin: plane.origin,
        normal: n,
    };
    let diag = m.bbox().diag();
    let band = PLANE_BAND * diag;
    let d: Vec<f64> =
        m.v.iter()
            .map(|p| {
                let x = dot(n, sub(*p, plane.origin));
                if x.abs() <= band {
                    0.0
                } else {
                    x
                }
            })
            .collect();
    let used = |f: &dyn Fn(f64) -> bool| m.f.iter().flatten().any(|&i| f(d[i as usize]));
    if !used(&|x| x > 0.0) || !used(&|x| x < 0.0) {
        return Ok(None);
    }
    let mut v = m.v.clone();
    let mut on: Vec<bool> = d.iter().map(|x| *x == 0.0).collect();
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    let side = || Side {
        f: Vec::with_capacity(m.nf() / 2),
        part: Vec::with_capacity(m.nf() / 2),
        rim: HashMap::new(),
    };
    let (mut low, mut high) = (side(), side());
    for (t, &part) in m.f.iter().zip(&m.fpart) {
        let s = t.map(|i| d[i as usize]);
        if s.iter().all(|x| *x == 0.0) {
            continue;
        }
        if s.iter().all(|x| *x >= 0.0) {
            high.polygon(&v, &on, t, part);
            continue;
        }
        if s.iter().all(|x| *x <= 0.0) {
            low.polygon(&v, &on, t, part);
            continue;
        }
        let (mut lp, mut hp) = (vec![], vec![]);
        for k in 0..3 {
            let j = (k + 1) % 3;
            if s[k] <= 0.0 {
                lp.push(t[k]);
            }
            if s[k] >= 0.0 {
                hp.push(t[k]);
            }
            if s[k] * s[j] < 0.0 {
                let (a, b) = (t[k].min(t[j]), t[k].max(t[j]));
                let c = *mid.entry((a, b)).or_insert_with(|| {
                    let (x, y) = (d[a as usize], d[b as usize]);
                    v.push(lerp(v[a as usize], v[b as usize], x / (x - y)));
                    on.push(true);
                    v.len() as u32 - 1
                });
                lp.push(c);
                hp.push(c);
            }
        }
        low.polygon(&v, &on, &lp, part);
        high.polygon(&v, &on, &hp, part);
    }
    let (low, al) = low.close(&v, m, &plane, false)?;
    let (high, ah) = high.close(&v, m, &plane, true)?;
    let (vl, vh) = (low.signed_volume(), high.signed_volume());
    let tol = VOLUME_TOLERANCE * volume + 2.0 * band * (al + ah);
    if vl <= 0.0 || vh <= 0.0 || (vl + vh - volume).abs() > tol {
        return Err(failed(
            "the volumes of the parts do not add up to the original",
        ));
    }
    Ok(Some((low, high)))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PinOpts {
    pub count: usize,
    pub diameter_mm: f64,
    pub length_mm: f64,
    pub clearance_mm: f64,
}

impl Default for PinOpts {
    fn default() -> Self {
        PinOpts {
            count: 2,
            diameter_mm: 5.0,
            length_mm: 8.0,
            clearance_mm: 0.2,
        }
    }
}

impl PinOpts {
    pub fn check(&self) -> Result<()> {
        let ok = (1..=20).contains(&self.count)
            && self.diameter_mm > 0.0
            && self.diameter_mm <= 1000.0
            && self.length_mm > 0.0
            && self.length_mm <= 1000.0
            && self.clearance_mm >= 0.0
            && self.clearance_mm <= 10.0;
        if ok {
            Ok(())
        } else {
            Err(Error::new("bad_pins", "Pin values are out of range"))
        }
    }
}

struct Pin {
    r: f64,
    len: f64,
    gap: f64,
    wall: f64,
}

impl Pin {
    fn new(o: &PinOpts, unit_mm: f64, wall_mm: f64) -> Pin {
        Pin {
            r: o.diameter_mm / 2.0 / unit_mm,
            len: o.length_mm / unit_mm,
            gap: o.clearance_mm / unit_mm,
            wall: wall_mm.max(0.2) / unit_mm,
        }
    }
    fn embed(&self) -> f64 {
        0.2 * self.r
    }
    fn reach(&self) -> f64 {
        self.r + self.gap + self.wall
    }
    fn depth(&self) -> f64 {
        self.len + self.gap
    }
}

struct Bound {
    normal: V3,
    at: f64,
    keep: f64,
}

struct Outline {
    segs: Vec<[P2; 2]>,
    min: P2,
    max: P2,
}

impl Outline {
    fn new(m: &Mesh, plane: &Plane) -> Outline {
        let (u, w) = plane_basis(plane.normal);
        let mut o = Outline {
            segs: vec![],
            min: [f64::INFINITY; 2],
            max: [f64::NEG_INFINITY; 2],
        };
        for l in measure::section(m, plane.origin, plane.normal).loops {
            let p: Vec<P2> = l
                .points
                .iter()
                .map(|p| {
                    let r = sub(*p, plane.origin);
                    [dot(r, u), dot(r, w)]
                })
                .collect();
            for i in 0..p.len() {
                for k in 0..2 {
                    o.min[k] = o.min[k].min(p[i][k]);
                    o.max[k] = o.max[k].max(p[i][k]);
                }
                o.segs.push([p[i], p[(i + 1) % p.len()]]);
            }
        }
        o
    }

    fn clearance(&self, p: P2, need: f64) -> Option<f64> {
        let mut inside = false;
        let mut best = f64::INFINITY;
        for [a, b] in &self.segs {
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
            let ab = [b[0] - a[0], b[1] - a[1]];
            let ap = [p[0] - a[0], p[1] - a[1]];
            let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-300))
                .clamp(0.0, 1.0);
            best = best.min((ap[0] - ab[0] * t).hypot(ap[1] - ab[1] * t));
            if best < need {
                return None;
            }
        }
        inside.then_some(best)
    }
}

fn place_pins(
    m: &Mesh,
    bvh: &Bvh,
    outline: &Outline,
    plane: &Plane,
    pin: &Pin,
    bounds: &[Bound],
    count: usize,
) -> Vec<V3> {
    if outline.segs.is_empty() {
        return vec![];
    }
    let n = norm(plane.normal);
    let (u, w) = plane_basis(n);
    let need = pin.reach();
    let size = [
        outline.max[0] - outline.min[0],
        outline.max[1] - outline.min[1],
    ];
    let res = ((1.5e8 / outline.segs.len() as f64).sqrt() as usize).clamp(16, 96);
    let step = size[0].max(size[1]) / res as f64;
    let mut cand: Vec<(f64, V3)> = vec![];
    let steps = size.map(|s| (s / step).ceil().max(1.0) as usize);
    for j in 0..=steps[1] {
        for i in 0..=steps[0] {
            let q = [
                outline.min[0] + size[0] * i as f64 / steps[0] as f64,
                outline.min[1] + size[1] * j as f64 / steps[1] as f64,
            ];
            let p = add(plane.origin, add(mul(u, q[0]), mul(w, q[1])));
            if bounds.iter().any(|b| dot(b.normal, p) - b.at < b.keep) {
                continue;
            }
            if let Some(c) = outline.clearance(q, need) {
                cand.push((c, p));
            }
        }
    }
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    let free = |p: V3| {
        let clear = |o: V3, d: V3, l: f64| bvh.ray(m, o, d, l, |_, _| true).is_none();
        let ring = pin.r + pin.gap + 0.5 * pin.wall;
        (0..9).all(|k| {
            let o = if k == 8 {
                p
            } else {
                let a = std::f64::consts::TAU * k as f64 / 8.0;
                add(p, add(mul(u, ring * a.cos()), mul(w, ring * a.sin())))
            };
            clear(o, n, pin.depth() + pin.wall) && clear(o, mul(n, -1.0), pin.embed() * 2.0)
        })
    };
    cand.retain(|c| free(c.1));
    if count == 1 || cand.is_empty() {
        return cand.first().map(|c| c.1).into_iter().collect();
    }
    let inner = cand.partition_point(|c| c.0 >= 0.4 * cand[0].0);
    let out = spread(&cand[..inner], pin, count);
    if out.len() == count {
        out
    } else {
        let all = spread(&cand, pin, count);
        if all.len() > out.len() {
            all
        } else {
            out
        }
    }
}

fn spread(cand: &[(f64, V3)], pin: &Pin, count: usize) -> Vec<V3> {
    let mut out: Vec<V3> = vec![];
    let mid = mul(
        cand.iter().fold([0.0; 3], |a, c| add(a, c.1)),
        1.0 / cand.len() as f64,
    );
    let gap = 2.0 * (pin.r + pin.gap) + pin.wall;
    while out.len() < count {
        let score = |p: V3| {
            if out.is_empty() {
                dist(mid, p)
            } else {
                out.iter().map(|q| dist(*q, p)).fold(f64::MAX, f64::min)
            }
        };
        let best = cand
            .iter()
            .map(|c| (score(c.1), c.1))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((s, p)) if out.is_empty() || s >= gap => out.push(p),
            _ => break,
        }
    }
    out
}

fn rod(at: V3, n: V3, r: f64, from: f64, to: f64) -> Mesh {
    let mut c = prim::cylinder([0.0, 0.0, from], r, to - from, PIN_SEGMENTS);
    c.transform(&mat_mul(
        &translation(at),
        &rotation_between([0.0, 0.0, 1.0], n),
    ));
    c
}

fn rod_volume(r: f64, l: f64) -> f64 {
    let s = PIN_SEGMENTS as f64;
    0.5 * s * (std::f64::consts::TAU / s).sin() * r * r * l
}

#[derive(Default)]
struct Extra {
    pins: Mesh,
    holes: Mesh,
    pin_volume: f64,
    hole_volume: f64,
}

fn empty() -> Mesh {
    Mesh::new(vec![], vec![])
}

fn apply(m: Mesh, x: &Extra) -> Result<Mesh> {
    let mut m = m;
    let names = (m.parts.clone(), m.mtllibs.clone());
    for (tool, op, gain) in [
        (&x.pins, Op::Union, x.pin_volume),
        (&x.holes, Op::Difference, -x.hole_volume),
    ] {
        if tool.nf() == 0 {
            continue;
        }
        let v = m.signed_volume();
        let r = boolean(&m, tool, op)?;
        let got = r.signed_volume() - v;
        if !closed_manifold(&r) || (got - gain).abs() > 0.01 * gain.abs() + VOLUME_TOLERANCE * v {
            return Err(Error::new(
                "pins_failed",
                "The pins or holes did not come out as expected",
            ));
        }
        m = r;
    }
    if names.0.len() == 1 {
        m.parts = names.0;
        m.mtllibs = names.1;
    }
    Ok(m)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PinReport {
    pub wanted: usize,
    pub placed: usize,
    pub joints: usize,
    pub joints_without: usize,
}

pub struct Split {
    pub parts: Vec<Mesh>,
    pub volume: f64,
    pub parts_volume: f64,
    pub pins: Option<PinReport>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxisCut {
    pub axis: usize,
    pub at: f64,
}

struct Joint {
    low: usize,
    high: usize,
    plane: Plane,
    bounds: Vec<Bound>,
}

fn finish(
    m: &Mesh,
    parts: Vec<Mesh>,
    joints: Vec<Joint>,
    pins: Option<(&PinOpts, f64, f64)>,
    volume: f64,
) -> Result<Split> {
    let parts_volume: f64 = parts.iter().map(Mesh::signed_volume).sum();
    let mut out = Split {
        parts,
        volume,
        parts_volume,
        pins: None,
    };
    let Some((o, unit_mm, wall_mm)) = pins else {
        return Ok(out);
    };
    let pin = Pin::new(o, unit_mm, wall_mm);
    let bvh = Bvh::build(m);
    let mut extra: Vec<Extra> = (0..out.parts.len())
        .map(|_| Extra {
            pins: empty(),
            holes: empty(),
            ..Default::default()
        })
        .collect();
    let mut rep = PinReport {
        wanted: o.count * joints.len(),
        joints: joints.len(),
        ..Default::default()
    };
    let mut cache: Vec<(Plane, Outline)> = vec![];
    for j in joints {
        let k = match cache
            .iter()
            .position(|(p, _)| p.origin == j.plane.origin && p.normal == j.plane.normal)
        {
            Some(k) => k,
            None => {
                cache.push((j.plane, Outline::new(m, &j.plane)));
                cache.len() - 1
            }
        };
        let at = place_pins(m, &bvh, &cache[k].1, &j.plane, &pin, &j.bounds, o.count);
        rep.placed += at.len();
        rep.joints_without += at.is_empty() as usize;
        let n = norm(j.plane.normal);
        for p in at {
            let l = &mut extra[j.low];
            l.pins.append(&rod(p, n, pin.r, -pin.embed(), pin.len));
            l.pin_volume += rod_volume(pin.r, pin.len);
            let h = &mut extra[j.high];
            let r = pin.r + pin.gap;
            h.holes.append(&rod(p, n, r, -pin.r, pin.depth()));
            h.hole_volume += rod_volume(r, pin.depth());
        }
    }
    if rep.placed == 0 {
        return Err(Error::new(
            "pins_no_room",
            "No room for a pin of this size at the cut",
        ));
    }
    let parts = std::mem::take(&mut out.parts);
    out.parts = parts
        .into_iter()
        .zip(&extra)
        .map(|(p, x)| apply(p, x))
        .collect::<Result<_>>()?;
    out.pins = Some(rep);
    Ok(out)
}

/// Two parts, below the plane first; pins = options, millimetres per unit, wall in mm
pub fn split(m: &Mesh, plane: &Plane, pins: Option<(&PinOpts, f64, f64)>) -> Result<Split> {
    if let Some((o, _, _)) = pins {
        o.check()?;
    }
    let volume = check_input(m)?;
    let Some((a, b)) = cut(m, plane, volume)? else {
        return Err(Error::new(
            "plane_misses",
            "The plane does not cut the object",
        ));
    };
    let joint = Joint {
        low: 0,
        high: 1,
        plane: *plane,
        bounds: vec![],
    };
    finish(m, vec![a, b], vec![joint], pins, volume)
}

/// Evenly spaced cuts so that every part fits; all lengths in object units
pub fn plan(size: V3, min: V3, build: V3, pin: f64) -> Result<Vec<AxisCut>> {
    let mut cuts = vec![];
    let mut parts = 1usize;
    for a in 0..3 {
        if size[a] <= build[a] * (1.0 + 1e-9) {
            continue;
        }
        let room = build[a] - pin;
        if room <= 0.0 {
            return Err(Error::new(
                "pins_too_long",
                "The pins are longer than the build volume",
            ));
        }
        let n = (size[a] / room - 1e-9).ceil();
        if n * parts as f64 > MAX_PARTS as f64 {
            return Err(
                Error::new("too_many_parts", "Too many parts would be needed")
                    .with("limit", MAX_PARTS),
            );
        }
        parts *= n as usize;
        for i in 1..n as usize {
            cuts.push(AxisCut {
                axis: a,
                at: min[a] + size[a] * i as f64 / n,
            });
        }
    }
    Ok(cuts)
}

pub fn split_cuts(
    m: &Mesh,
    cuts: &[AxisCut],
    pins: Option<(&PinOpts, f64, f64)>,
    progress: &dyn Fn(f64),
) -> Result<Split> {
    if let Some((o, _, _)) = pins {
        o.check()?;
    }
    let volume = check_input(m)?;
    let mut lines: [Vec<f64>; 3] = Default::default();
    for c in cuts {
        lines[c.axis].push(c.at);
    }
    for l in lines.iter_mut() {
        l.sort_by(f64::total_cmp);
    }
    let axis = |a: usize| {
        let mut n = [0.0; 3];
        n[a] = 1.0;
        n
    };
    let mut cells: Vec<([usize; 3], Mesh)> = vec![([0; 3], m.clone())];
    for a in 0..3 {
        for (i, &at) in lines[a].iter().enumerate() {
            let plane = Plane {
                origin: mul(axis(a), at),
                normal: axis(a),
            };
            let mut next = Vec::with_capacity(cells.len() * 2);
            for (c, part) in cells {
                if c[a] != i {
                    next.push((c, part));
                    continue;
                }
                let mut up = c;
                up[a] += 1;
                match cut(&part, &plane, part.signed_volume())? {
                    Some((l, h)) => next.extend([(c, l), (up, h)]),
                    None if part.bbox().center()[a] < at => next.push((c, part)),
                    None => next.push((up, part)),
                }
            }
            cells = next;
            progress(0.5 * (a as f64 + (i + 1) as f64 / lines[a].len() as f64) / 3.0);
        }
    }
    if cells.len() < 2 {
        return Err(Error::new(
            "plane_misses",
            "The plane does not cut the object",
        ));
    }
    cells.sort_by_key(|c| [c.0[2], c.0[1], c.0[0]]);
    let index: HashMap<[usize; 3], usize> =
        cells.iter().enumerate().map(|(i, c)| (c.0, i)).collect();
    let pin = pins.map(|(o, u, w)| Pin::new(o, u, w));
    let mut joints = vec![];
    for (low, (c, _)) in cells.iter().enumerate() {
        let Some(pin) = &pin else { break };
        for a in 0..3 {
            let mut up = *c;
            up[a] += 1;
            let Some(&high) = index.get(&up) else {
                continue;
            };
            let mut bounds = vec![];
            for b in 0..3 {
                let keep = if b > a {
                    pin.reach() + pin.depth()
                } else {
                    pin.reach()
                };
                if b == a {
                    if let Some(&end) = lines[a].get(up[a]) {
                        if end - lines[a][c[a]] < pin.depth() + pin.wall {
                            return Err(Error::new(
                                "pins_too_long",
                                "The pins are longer than the parts",
                            ));
                        }
                    }
                    continue;
                }
                if c[b] > 0 {
                    bounds.push(Bound {
                        normal: axis(b),
                        at: lines[b][c[b] - 1],
                        keep,
                    });
                }
                if let Some(&at) = lines[b].get(c[b]) {
                    bounds.push(Bound {
                        normal: mul(axis(b), -1.0),
                        at: -at,
                        keep,
                    });
                }
            }
            joints.push(Joint {
                low,
                high,
                plane: Plane {
                    origin: mul(axis(a), lines[a][c[a]]),
                    normal: axis(a),
                },
                bounds,
            });
        }
    }
    let parts = cells.into_iter().map(|c| c.1).collect();
    let r = finish(m, parts, joints, pins, volume);
    progress(1.0);
    r
}
