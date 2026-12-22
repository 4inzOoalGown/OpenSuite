use super::{Limits, Warning, Warnings};
use crate::error::{parse_err, Error, Result};
use crate::geom::*;
use crate::mesh::{Mesh, Part};

fn is_ascii_stl(b: &[u8]) -> bool {
    let head = &b[..b.len().min(512)];
    let s = String::from_utf8_lossy(head);
    let t = s.trim_start();
    t.len() >= 5
        && t.as_bytes()[..5].eq_ignore_ascii_case(b"solid")
        && (s.contains("facet") || s.contains("endsolid") || b.len() < 84)
}

pub fn read(b: &[u8], lim: &Limits) -> Result<(Mesh, Vec<Warning>)> {
    let mut w = Warnings::default();
    if b.len() >= 84 {
        let n = u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as u64;
        let exact = 84 + 50 * n == b.len() as u64;
        if exact && !(is_ascii_stl(b) && n == 0) {
            return read_binary(b, n as usize, lim, w);
        }
        if is_ascii_stl(b) {
            return read_ascii(b, lim);
        }
        if 84 + 50 * n < b.len() as u64 {
            w.add("trailing_bytes", b.len() - (84 + 50 * n as usize));
            return read_binary(b, n as usize, lim, w);
        }
        return Err(parse_err(
            "stl",
            "Binary STL is truncated: the header announces more triangles than the file holds",
        )
        .with("announced", n));
    }
    if is_ascii_stl(b) {
        return read_ascii(b, lim);
    }
    Err(parse_err("stl", "File is too short to be an STL file"))
}

fn f32le(b: &[u8], o: usize) -> f64 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as f64
}

fn read_binary(b: &[u8], n: usize, lim: &Limits, mut w: Warnings) -> Result<(Mesh, Vec<Warning>)> {
    if n > lim.max_triangles {
        return Err(
            Error::new("too_many_triangles", "Too many triangles").with("limit", lim.max_triangles)
        );
    }
    let mut tris = Vec::with_capacity(n);
    let mut bad_normals = 0;
    let mut nonfinite = 0;
    for i in 0..n {
        let o = 84 + 50 * i;
        let nrm = [f32le(b, o), f32le(b, o + 4), f32le(b, o + 8)];
        let t = [
            [f32le(b, o + 12), f32le(b, o + 16), f32le(b, o + 20)],
            [f32le(b, o + 24), f32le(b, o + 28), f32le(b, o + 32)],
            [f32le(b, o + 36), f32le(b, o + 40), f32le(b, o + 44)],
        ];
        if !t.iter().all(|p| finite(*p)) {
            nonfinite += 1;
            continue;
        }
        if finite(nrm) && len(nrm) > 0.0 && dot(nrm, tri_cross(t[0], t[1], t[2])) < 0.0 {
            bad_normals += 1;
        }
        tris.push(t);
    }
    w.add("non_finite_skipped", nonfinite);
    w.add("stored_normal_disagrees", bad_normals);
    Ok((Mesh::from_soup(&tris), w.0))
}

fn read_ascii(b: &[u8], lim: &Limits) -> Result<(Mesh, Vec<Warning>)> {
    let text = String::from_utf8_lossy(b);
    let mut w = Warnings::default();
    let mut tris: Vec<[V3; 3]> = vec![];
    let mut parts: Vec<u32> = vec![];
    let mut part_names: Vec<String> = vec![];
    let mut cur_part = 0u32;
    let mut poly: Vec<V3> = vec![];
    let mut normal: Option<V3> = None;
    let mut in_loop = false;
    let mut bad_normals = 0;
    let mut polys = 0;
    let mut solids = 0;
    for (ln, line) in text.lines().enumerate() {
        let mut it = line.split_whitespace();
        let Some(kw) = it.next() else { continue };
        let err = |m: &str| parse_err("stl", format!("line {}: {m}", ln + 1)).with("line", ln + 1);
        match kw.to_ascii_lowercase().as_str() {
            "solid" => {
                let name: Vec<&str> = it.collect();
                part_names.push(name.join(" "));
                cur_part = (part_names.len() - 1) as u32;
                solids += 1;
            }
            "facet" => {
                let k = it.next().unwrap_or("");
                if !k.eq_ignore_ascii_case("normal") {
                    return Err(err("expected 'facet normal'"));
                }
                let v: Vec<f64> = it
                    .take(3)
                    .map(|x| x.parse::<f64>())
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|_| err("invalid normal"))?;
                normal = if v.len() == 3 {
                    Some([v[0], v[1], v[2]])
                } else {
                    None
                };
                poly.clear();
            }
            "outer" => {
                in_loop = true;
                poly.clear();
            }
            "vertex" => {
                if !in_loop {
                    return Err(err("vertex outside of 'outer loop'"));
                }
                let v: Vec<f64> = it
                    .take(3)
                    .map(|x| x.parse::<f64>())
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|_| err("invalid vertex coordinate"))?;
                if v.len() != 3 {
                    return Err(err("vertex needs three coordinates"));
                }
                let p = [v[0], v[1], v[2]];
                if !finite(p) {
                    return Err(err("non-finite vertex coordinate"));
                }
                poly.push(p);
            }
            "endloop" => {
                in_loop = false;
                if poly.len() < 3 {
                    return Err(err("facet has fewer than three vertices"));
                }
                if poly.len() > 3 {
                    polys += 1;
                }
                for k in 1..poly.len() - 1 {
                    let t = [poly[0], poly[k], poly[k + 1]];
                    if let Some(n) = normal {
                        if finite(n) && len(n) > 0.0 && dot(n, tri_cross(t[0], t[1], t[2])) < 0.0 {
                            bad_normals += 1;
                        }
                    }
                    tris.push(t);
                    parts.push(cur_part);
                    if tris.len() > lim.max_triangles {
                        return Err(Error::new("too_many_triangles", "Too many triangles")
                            .with("limit", lim.max_triangles));
                    }
                }
                poly.clear();
            }
            "endfacet" | "endsolid" => {}
            _ => return Err(err("unexpected keyword")),
        }
    }
    if in_loop {
        return Err(parse_err("stl", "File ends inside a facet (truncated)"));
    }
    if tris.is_empty() && solids == 0 {
        return Err(parse_err("stl", "No 'solid' found"));
    }
    w.add("stored_normal_disagrees", bad_normals);
    w.add("polygons_triangulated", polys);
    let mut m = Mesh::from_soup(&tris);
    if part_names.len() > 1 || part_names.first().map(|s| !s.is_empty()).unwrap_or(false) {
        m.parts = part_names
            .into_iter()
            .map(|name| Part {
                name,
                material: None,
            })
            .collect();
        m.fpart = parts;
    }
    Ok((m, w.0))
}

pub fn write_binary(m: &Mesh) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + 50 * m.nf());
    let mut head = [0u8; 80];
    let tag = b"OpenMesh3D binary STL";
    head[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&head);
    out.extend_from_slice(&(m.nf() as u32).to_le_bytes());
    for i in 0..m.nf() {
        let p = m.tri(i);
        let n = tri_normal(p[0], p[1], p[2]);
        for x in n.iter().chain(p.iter().flatten()) {
            out.extend_from_slice(&(*x as f32).to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

pub fn write_ascii(m: &Mesh, name: &str) -> Vec<u8> {
    use std::fmt::Write;
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let mut s = String::with_capacity(m.nf() * 200);
    let _ = writeln!(s, "solid {name}");
    for i in 0..m.nf() {
        let p = m.tri(i);
        let n = tri_normal(p[0], p[1], p[2]);
        let _ = writeln!(
            s,
            "  facet normal {:e} {:e} {:e}\n    outer loop",
            n[0], n[1], n[2]
        );
        for q in p {
            let _ = writeln!(s, "      vertex {:?} {:?} {:?}", q[0], q[1], q[2]);
        }
        let _ = writeln!(s, "    endloop\n  endfacet");
    }
    let _ = writeln!(s, "endsolid {name}");
    s.into_bytes()
}
