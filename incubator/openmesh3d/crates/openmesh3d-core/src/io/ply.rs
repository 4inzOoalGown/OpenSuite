use super::{Limits, Warning, Warnings};
use crate::error::{parse_err, Error, Result};
use crate::geom::*;
use crate::mesh::Mesh;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Ty {
    fn parse(s: &str) -> Option<Ty> {
        Some(match s {
            "char" | "int8" => Ty::I8,
            "uchar" | "uint8" => Ty::U8,
            "short" | "int16" => Ty::I16,
            "ushort" | "uint16" => Ty::U16,
            "int" | "int32" => Ty::I32,
            "uint" | "uint32" => Ty::U32,
            "float" | "float32" => Ty::F32,
            "double" | "float64" => Ty::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Ty::I8 | Ty::U8 => 1,
            Ty::I16 | Ty::U16 => 2,
            Ty::I32 | Ty::U32 | Ty::F32 => 4,
            Ty::F64 => 8,
        }
    }
}

#[derive(Clone, Debug)]
struct Prop {
    name: String,
    ty: Ty,
    list: Option<Ty>,
}

#[derive(Clone, Debug)]
struct Element {
    name: String,
    count: usize,
    props: Vec<Prop>,
}

#[derive(Clone, Copy, PartialEq)]
enum Enc {
    Ascii,
    Le,
    Be,
}

struct Bin<'a> {
    b: &'a [u8],
    pos: usize,
    be: bool,
}

impl Bin<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        if self.pos + n > self.b.len() {
            return Err(parse_err("ply", "Binary data ends early (truncated file)"));
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn read(&mut self, t: Ty) -> Result<f64> {
        let be = self.be;
        let s = self.take(t.size())?;
        macro_rules! g {
            ($ty:ty, $n:expr) => {{
                let mut a = [0u8; $n];
                a.copy_from_slice(s);
                if be {
                    <$ty>::from_be_bytes(a) as f64
                } else {
                    <$ty>::from_le_bytes(a) as f64
                }
            }};
        }
        Ok(match t {
            Ty::I8 => s[0] as i8 as f64,
            Ty::U8 => s[0] as f64,
            Ty::I16 => g!(i16, 2),
            Ty::U16 => g!(u16, 2),
            Ty::I32 => g!(i32, 4),
            Ty::U32 => g!(u32, 4),
            Ty::F32 => g!(f32, 4),
            Ty::F64 => g!(f64, 8),
        })
    }
}

struct Ascii<'a> {
    it: std::str::SplitAsciiWhitespace<'a>,
}

impl Ascii<'_> {
    fn read(&mut self) -> Result<f64> {
        let t = self
            .it
            .next()
            .ok_or_else(|| parse_err("ply", "ASCII data ends early (truncated file)"))?;
        t.parse::<f64>().map_err(|_| {
            parse_err(
                "ply",
                format!(
                    "invalid number '{}'",
                    t.chars().take(20).collect::<String>()
                ),
            )
        })
    }
}

pub fn read(b: &[u8], lim: &Limits) -> Result<(Mesh, Vec<Warning>)> {
    let mut w = Warnings::default();
    let end = find(b, b"end_header").ok_or_else(|| parse_err("ply", "No 'end_header' found"))?;
    let mut body = end + b"end_header".len();
    if b.get(body) == Some(&b'\r') {
        body += 1;
    }
    if b.get(body) == Some(&b'\n') {
        body += 1;
    }
    let header = String::from_utf8_lossy(&b[..end]);
    let mut lines = header.lines();
    if lines.next().map(|l| l.trim()) != Some("ply") {
        return Err(parse_err("ply", "Missing 'ply' magic"));
    }
    let mut enc = None;
    let mut elems: Vec<Element> = vec![];
    for (i, l) in lines.enumerate() {
        let t: Vec<&str> = l.split_whitespace().collect();
        let err = |m: &str| parse_err("ply", format!("header line {}: {m}", i + 2));
        match t.first().copied() {
            Some("format") => {
                enc = Some(match t.get(1).copied() {
                    Some("ascii") => Enc::Ascii,
                    Some("binary_little_endian") => Enc::Le,
                    Some("binary_big_endian") => Enc::Be,
                    _ => return Err(err("unknown format")),
                })
            }
            Some("element") => {
                let name = t
                    .get(1)
                    .ok_or_else(|| err("element without name"))?
                    .to_string();
                let count: usize = t
                    .get(2)
                    .and_then(|c| c.parse().ok())
                    .ok_or_else(|| err("invalid element count"))?;
                elems.push(Element {
                    name,
                    count,
                    props: vec![],
                });
            }
            Some("property") => {
                let e = elems
                    .last_mut()
                    .ok_or_else(|| err("property before element"))?;
                if t.get(1) == Some(&"list") {
                    let ct = t
                        .get(2)
                        .and_then(|x| Ty::parse(x))
                        .ok_or_else(|| err("invalid list count type"))?;
                    let it = t
                        .get(3)
                        .and_then(|x| Ty::parse(x))
                        .ok_or_else(|| err("invalid list item type"))?;
                    let name = t
                        .get(4)
                        .ok_or_else(|| err("property without name"))?
                        .to_string();
                    e.props.push(Prop {
                        name,
                        ty: it,
                        list: Some(ct),
                    });
                } else {
                    let ty = t
                        .get(1)
                        .and_then(|x| Ty::parse(x))
                        .ok_or_else(|| err("invalid property type"))?;
                    let name = t
                        .get(2)
                        .ok_or_else(|| err("property without name"))?
                        .to_string();
                    e.props.push(Prop {
                        name,
                        ty,
                        list: None,
                    });
                }
            }
            Some("comment") | Some("obj_info") | None => {}
            Some(_) => return Err(err("unknown header keyword")),
        }
    }
    let enc = enc.ok_or_else(|| parse_err("ply", "Missing 'format' line"))?;
    let data = &b[body..];
    for e in &elems {
        let min: usize = e
            .props
            .iter()
            .map(|p| {
                if let Some(c) = p.list {
                    c.size()
                } else {
                    p.ty.size()
                }
            })
            .sum();
        let min = if enc == Enc::Ascii {
            e.props.len() * 2
        } else {
            min
        };
        if e.count.saturating_mul(min.max(1)) > data.len() + 1 && e.count > 0 {
            return Err(parse_err(
                "ply",
                format!(
                    "element '{}' announces {} entries but the file is too short",
                    e.name, e.count
                ),
            ));
        }
    }
    let ve = elems
        .iter()
        .find(|e| e.name == "vertex")
        .ok_or_else(|| parse_err("ply", "No vertex element"))?;
    if ve.count > lim.max_vertices {
        return Err(
            Error::new("too_many_vertices", "Too many vertices").with("limit", lim.max_vertices)
        );
    }
    let px = ["x", "y", "z"].map(|n| {
        ve.props
            .iter()
            .position(|p| p.name == n && p.list.is_none())
    });
    if px.iter().any(|p| p.is_none()) {
        return Err(parse_err(
            "ply",
            "Vertex element needs x, y and z properties",
        ));
    }
    let pn = ["nx", "ny", "nz"].map(|n| {
        ve.props
            .iter()
            .position(|p| p.name == n && p.list.is_none())
    });
    let text;
    let mut asc = None;
    let mut bin = None;
    if enc == Enc::Ascii {
        text = String::from_utf8_lossy(data);
        asc = Some(Ascii {
            it: text.split_ascii_whitespace(),
        });
    } else {
        bin = Some(Bin {
            b: data,
            pos: 0,
            be: enc == Enc::Be,
        });
    }
    let mut rd = |t: Ty| -> Result<f64> {
        match (&mut asc, &mut bin) {
            (Some(a), _) => a.read(),
            (_, Some(b)) => b.read(t),
            _ => unreachable!(),
        }
    };
    let mut m = Mesh::default();
    let mut nrm = vec![];
    let mut polys = 0;
    let mut bad_faces = 0;
    let mut skipped_elems = 0;
    let mut have_faces = false;
    for e in &elems {
        let is_v = e.name == "vertex";
        let is_f = e.name == "face"
            && e.props.iter().any(|p| {
                p.list.is_some() && (p.name == "vertex_indices" || p.name == "vertex_index")
            });
        if !is_v && !is_f {
            skipped_elems += e.count;
        }
        if is_f {
            have_faces = true;
            if e.count > lim.max_triangles {
                return Err(Error::new("too_many_triangles", "Too many triangles")
                    .with("limit", lim.max_triangles));
            }
        }
        let mut vals = vec![0.0; e.props.len()];
        for _ in 0..e.count {
            let mut list: Vec<u32> = vec![];
            for (pi, p) in e.props.iter().enumerate() {
                match p.list {
                    Some(ct) => {
                        let n = rd(ct)?;
                        if !(0.0..=1_000_000.0).contains(&n) || n.fract() != 0.0 {
                            return Err(parse_err("ply", "invalid list length"));
                        }
                        let n = n as usize;
                        let take = is_f && (p.name == "vertex_indices" || p.name == "vertex_index");
                        for _ in 0..n {
                            let x = rd(p.ty)?;
                            if take {
                                if x < 0.0
                                    || x.fract() != 0.0
                                    || x >= m.v.len().max(ve.count) as f64
                                {
                                    return Err(Error::new(
                                        "index_out_of_range",
                                        "Face refers to a vertex that does not exist",
                                    )
                                    .with("format", "ply"));
                                }
                                list.push(x as u32);
                            }
                        }
                    }
                    None => vals[pi] = rd(p.ty)?,
                }
            }
            if is_v {
                let p = [
                    vals[px[0].unwrap()],
                    vals[px[1].unwrap()],
                    vals[px[2].unwrap()],
                ];
                if !finite(p) {
                    return Err(parse_err("ply", "non-finite vertex coordinate"));
                }
                m.v.push(p);
                if let [Some(a), Some(b), Some(c)] = pn {
                    nrm.push([vals[a], vals[b], vals[c]]);
                }
            } else if is_f {
                if list.len() < 3 {
                    bad_faces += 1;
                    continue;
                }
                if list.len() > 3 {
                    polys += 1;
                }
                for k in 1..list.len() - 1 {
                    m.push_face([list[0], list[k], list[k + 1]], 0);
                }
                if m.f.len() > lim.max_triangles {
                    return Err(Error::new("too_many_triangles", "Too many triangles")
                        .with("limit", lim.max_triangles));
                }
            }
        }
    }
    if !have_faces {
        w.add("no_faces", 1);
    }
    if nrm.len() == m.v.len() && !nrm.is_empty() {
        m.normals = Some(nrm);
    }
    if let Some(i) =
        m.f.iter()
            .position(|t| t.iter().any(|&x| x as usize >= m.v.len()))
    {
        return Err(Error::new(
            "index_out_of_range",
            "Face refers to a vertex that does not exist",
        )
        .with("format", "ply")
        .with("face", i));
    }
    w.add("polygons_triangulated", polys);
    w.add("faces_with_fewer_than_3_vertices", bad_faces);
    w.add("other_elements_skipped", skipped_elems);
    Ok((m, w.0))
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

pub fn write(m: &Mesh, ascii: bool) -> Vec<u8> {
    use std::fmt::Write;
    let mut h = String::new();
    let _ = write!(
        h,
        "ply\nformat {} 1.0\ncomment OpenMesh3D export\nelement vertex {}\n",
        if ascii {
            "ascii"
        } else {
            "binary_little_endian"
        },
        m.nv()
    );
    let ty = if ascii { "double" } else { "float" };
    let _ = write!(h, "property {ty} x\nproperty {ty} y\nproperty {ty} z\n");
    if m.normals.is_some() {
        let _ = write!(
            h,
            "property float nx\nproperty float ny\nproperty float nz\n"
        );
    }
    let _ = write!(
        h,
        "element face {}\nproperty list uchar int vertex_indices\nend_header\n",
        m.nf()
    );
    let mut out = h.into_bytes();
    if ascii {
        let mut s = String::new();
        for (i, p) in m.v.iter().enumerate() {
            let _ = write!(s, "{:?} {:?} {:?}", p[0], p[1], p[2]);
            if let Some(n) = &m.normals {
                let _ = write!(
                    s,
                    " {:?} {:?} {:?}",
                    n[i][0] as f32, n[i][1] as f32, n[i][2] as f32
                );
            }
            s.push('\n');
        }
        for t in &m.f {
            let _ = writeln!(s, "3 {} {} {}", t[0], t[1], t[2]);
        }
        out.extend_from_slice(s.as_bytes());
    } else {
        for (i, p) in m.v.iter().enumerate() {
            for x in p {
                out.extend_from_slice(&(*x as f32).to_le_bytes());
            }
            if let Some(n) = &m.normals {
                for x in n[i] {
                    out.extend_from_slice(&(x as f32).to_le_bytes());
                }
            }
        }
        for t in &m.f {
            out.push(3);
            for x in t {
                out.extend_from_slice(&(*x as i32).to_le_bytes());
            }
        }
    }
    out
}
