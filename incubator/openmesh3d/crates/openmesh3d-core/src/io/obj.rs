use super::{Limits, Warning, Warnings};
use crate::error::{parse_err, Error, Result};
use crate::geom::*;
use crate::mesh::{Mesh, Part};

fn idx(tok: &str, n: usize, ln: usize) -> Result<u32> {
    let s = tok.split('/').next().unwrap_or("");
    let i: i64 = s.parse().map_err(|_| {
        parse_err("obj", format!("line {ln}: invalid face index '{s}'")).with("line", ln)
    })?;
    let r = if i > 0 {
        i - 1
    } else if i < 0 {
        n as i64 + i
    } else {
        -1
    };
    if r < 0 || r >= n as i64 {
        return Err(Error::new(
            "index_out_of_range",
            format!("line {ln}: face index {i} is outside the {n} vertices read so far"),
        )
        .with("line", ln)
        .with("format", "obj"));
    }
    Ok(r as u32)
}

pub fn read(b: &[u8], lim: &Limits) -> Result<(Mesh, Vec<Warning>)> {
    let text = String::from_utf8_lossy(b);
    let mut w = Warnings::default();
    let mut m = Mesh::default();
    m.parts.clear();
    let mut group = String::new();
    let mut material: Option<String> = None;
    let mut part: Option<u32> = None;
    let mut polys = 0;
    let mut ignored = 0;
    let mut normals = 0;
    let mut texcoords = 0;
    let mut joined = String::new();
    let mut ln = 0;
    let mut start_ln = 0;
    for raw in text.lines() {
        ln += 1;
        if joined.is_empty() {
            start_ln = ln;
        }
        if let Some(stripped) = raw.strip_suffix('\\') {
            joined.push_str(stripped);
            joined.push(' ');
            continue;
        }
        joined.push_str(raw);
        let line = std::mem::take(&mut joined);
        let line = line.split('#').next().unwrap_or("");
        let mut it = line.split_whitespace();
        let Some(kw) = it.next() else { continue };
        match kw {
            "v" => {
                let v: Vec<f64> = it
                    .take(3)
                    .map(|x| x.parse::<f64>())
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|_| {
                        parse_err("obj", format!("line {start_ln}: invalid vertex"))
                            .with("line", start_ln)
                    })?;
                if v.len() < 3 {
                    return Err(parse_err(
                        "obj",
                        format!("line {start_ln}: vertex needs three coordinates"),
                    )
                    .with("line", start_ln));
                }
                let p = [v[0], v[1], v[2]];
                if !finite(p) {
                    return Err(parse_err(
                        "obj",
                        format!("line {start_ln}: non-finite coordinate"),
                    )
                    .with("line", start_ln));
                }
                m.v.push(p);
                if m.v.len() > lim.max_vertices {
                    return Err(Error::new("too_many_vertices", "Too many vertices")
                        .with("limit", lim.max_vertices));
                }
            }
            "vn" => normals += 1,
            "vt" => texcoords += 1,
            "f" => {
                let toks: Vec<&str> = it.collect();
                if toks.len() < 3 {
                    return Err(parse_err(
                        "obj",
                        format!("line {start_ln}: face needs at least three vertices"),
                    )
                    .with("line", start_ln));
                }
                let ids: Vec<u32> = toks
                    .iter()
                    .map(|t| idx(t, m.v.len(), start_ln))
                    .collect::<Result<_>>()?;
                let p = match part {
                    Some(p) => p,
                    None => {
                        let p = m.add_part(Part {
                            name: group.clone(),
                            material: material.clone(),
                        });
                        part = Some(p);
                        p
                    }
                };
                if ids.len() > 3 {
                    polys += 1;
                }
                for k in 1..ids.len() - 1 {
                    m.push_face([ids[0], ids[k], ids[k + 1]], p);
                }
                if m.f.len() > lim.max_triangles {
                    return Err(Error::new("too_many_triangles", "Too many triangles")
                        .with("limit", lim.max_triangles));
                }
            }
            "g" | "o" => {
                group = it.collect::<Vec<_>>().join(" ");
                part = None;
            }
            "usemtl" => {
                material = Some(it.collect::<Vec<_>>().join(" "));
                part = None;
            }
            "mtllib" => {
                let l = it.collect::<Vec<_>>().join(" ");
                if !l.is_empty() && !m.mtllibs.contains(&l) {
                    m.mtllibs.push(l);
                }
            }
            "s" | "vp" => {}
            _ => ignored += 1,
        }
    }
    if m.parts.is_empty() {
        m.parts.push(Part::default());
    }
    w.add("polygons_triangulated", polys);
    w.add("lines_ignored", ignored);
    w.add("normals_recomputed", normals);
    w.add("texcoords_ignored", texcoords);
    Ok((m, w.0))
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn write(m: &Mesh) -> Vec<u8> {
    use std::fmt::Write;
    let mut s = String::with_capacity(m.nv() * 40 + m.nf() * 30);
    let _ = writeln!(
        s,
        "# OpenMesh3D OBJ export\n# {} vertices, {} triangles",
        m.nv(),
        m.nf()
    );
    for l in &m.mtllibs {
        let _ = writeln!(s, "mtllib {}", clean(l));
    }
    for p in &m.v {
        let _ = writeln!(s, "v {:?} {:?} {:?}", p[0], p[1], p[2]);
    }
    let mut order: Vec<usize> = (0..m.nf()).collect();
    order.sort_by_key(|&i| m.fpart[i]);
    let mut cur = u32::MAX;
    for i in order {
        let pi = m.fpart[i];
        if pi != cur {
            cur = pi;
            if let Some(p) = m.parts.get(pi as usize) {
                if !p.name.is_empty() {
                    let _ = writeln!(s, "g {}", clean(&p.name));
                }
                if let Some(mt) = &p.material {
                    let _ = writeln!(s, "usemtl {}", clean(mt));
                }
            }
        }
        let t = m.f[i];
        let _ = writeln!(s, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1);
    }
    s.into_bytes()
}
