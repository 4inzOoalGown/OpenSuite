use super::{unit_mm, Imported, Limits, Warnings};
use crate::error::{parse_err, Error, Result};
use crate::geom::*;
use crate::mesh::{Mesh, Part};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

const CORE_NS: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";

#[derive(Default)]
struct Obj {
    name: String,
    mesh: Option<Mesh>,
    components: Vec<(u32, M4)>,
}

fn attr(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == key)
        .and_then(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
}

pub fn parse_transform(s: &str) -> Option<M4> {
    let v: Vec<f64> = s
        .split_whitespace()
        .map(|x| x.parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    if v.len() != 12 || v.iter().any(|x| !x.is_finite()) {
        return None;
    }
    Some([
        [v[0], v[3], v[6], v[9]],
        [v[1], v[4], v[7], v[10]],
        [v[2], v[5], v[8], v[11]],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

fn read_entry(
    z: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
    lim: &Limits,
) -> Result<Option<Vec<u8>>> {
    let idx = (0..z.len()).find(|&i| {
        z.name_for_index(i)
            .and_then(|r| r.ok())
            .map(|n| {
                n.trim_start_matches('/')
                    .eq_ignore_ascii_case(name.trim_start_matches('/'))
            })
            .unwrap_or(false)
    });
    let Some(i) = idx else { return Ok(None) };
    let f = z
        .by_index(i)
        .map_err(|e| parse_err("3mf", format!("zip entry: {e}")))?;
    if f.size() > lim.max_zip_entry_bytes {
        return Err(
            Error::new("too_large", "A 3MF part is larger than the import limit")
                .with("limit", lim.max_zip_entry_bytes),
        );
    }
    let mut out = Vec::with_capacity(f.size().min(64 << 20) as usize);
    f.take(lim.max_zip_entry_bytes + 1)
        .read_to_end(&mut out)
        .map_err(|e| parse_err("3mf", format!("zip data: {e}")))?;
    if out.len() as u64 > lim.max_zip_entry_bytes {
        return Err(
            Error::new("too_large", "A 3MF part is larger than the import limit")
                .with("limit", lim.max_zip_entry_bytes),
        );
    }
    Ok(Some(out))
}

fn model_path(rels: Option<Vec<u8>>) -> String {
    if let Some(r) = rels {
        let mut rd = Reader::from_reader(r.as_slice());
        let mut buf = vec![];
        loop {
            match rd.read_event_into(&mut buf) {
                Ok(Event::Empty(e)) | Ok(Event::Start(e))
                    if e.local_name().as_ref() == "Relationship" =>
                {
                    let ty = attr(&e, "Type").unwrap_or_default();
                    if ty.ends_with("/3dmodel") {
                        if let Some(t) = attr(&e, "Target") {
                            return t.trim_start_matches('/').to_string();
                        }
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
    }
    "3D/3dmodel.model".into()
}

fn num(e: &BytesStart, k: &str) -> Result<f64> {
    let s = attr(e, k).ok_or_else(|| parse_err("3mf", format!("missing attribute {k}")))?;
    let v: f64 = s.trim().parse().map_err(|_| {
        parse_err(
            "3mf",
            format!(
                "invalid number '{}'",
                s.chars().take(20).collect::<String>()
            ),
        )
    })?;
    if !v.is_finite() {
        return Err(parse_err("3mf", "non-finite number"));
    }
    Ok(v)
}

fn flatten(
    id: u32,
    objs: &HashMap<u32, Obj>,
    depth: u32,
    out: &mut Mesh,
    m: &M4,
    lim: &Limits,
) -> Result<()> {
    if depth > 16 {
        return Err(parse_err("3mf", "Component nesting is too deep or cyclic"));
    }
    let o = objs.get(&id).ok_or_else(|| {
        parse_err("3mf", format!("Reference to unknown object {id}")).with("object", id)
    })?;
    if let Some(mesh) = &o.mesh {
        let mut c = mesh.clone();
        c.transform(m);
        if out.nf() + c.nf() > lim.max_triangles {
            return Err(Error::new("too_many_triangles", "Too many triangles")
                .with("limit", lim.max_triangles));
        }
        out.append(&c);
    }
    for (cid, t) in &o.components {
        flatten(*cid, objs, depth + 1, out, &mat_mul(m, t), lim)?;
    }
    Ok(())
}

pub fn read(b: &[u8], name: &str, lim: &Limits) -> Result<Vec<Imported>> {
    let mut z = zip::ZipArchive::new(Cursor::new(b))
        .map_err(|e| parse_err("3mf", format!("not a valid zip container: {e}")))?;
    if z.len() > 10_000 {
        return Err(parse_err("3mf", "Too many entries in the container"));
    }
    let rels = read_entry(&mut z, "_rels/.rels", lim)?;
    let path = model_path(rels);
    let xml = read_entry(&mut z, &path, lim)?
        .ok_or_else(|| parse_err("3mf", format!("model part '{path}' not found")))?;
    let mut rd = Reader::from_reader(xml.as_slice());
    rd.config_mut().trim_text(true);
    let mut buf = vec![];
    let mut unit = "millimeter".to_string();
    let mut objs: HashMap<u32, Obj> = HashMap::new();
    let mut cur: Option<(u32, Obj)> = None;
    let mut items: Vec<(u32, M4)> = vec![];
    let mut w = Warnings::default();
    let mut total_v = 0usize;
    let mut total_f = 0usize;
    let mut saw_model = false;
    loop {
        let ev = rd
            .read_event_into(&mut buf)
            .map_err(|e| parse_err("3mf", format!("XML error: {e}")))?;
        match ev {
            Event::Start(e) | Event::Empty(e) => {
                let ln = e.local_name();
                match ln.as_ref() {
                    "model" => {
                        saw_model = true;
                        if let Some(u) = attr(&e, "unit") {
                            if unit_mm(&u).is_some() {
                                unit = u;
                            } else {
                                w.add("unknown_unit", 1);
                            }
                        }
                        let ns = attr(&e, "xmlns").unwrap_or_default();
                        if ns != CORE_NS {
                            w.add("unexpected_namespace", 1);
                        }
                        if let Some(req) = attr(&e, "requiredextensions") {
                            if !req.trim().is_empty() {
                                w.add(
                                    "required_extensions_ignored",
                                    req.split_whitespace().count(),
                                );
                            }
                        }
                    }
                    "object" => {
                        let id: u32 = attr(&e, "id")
                            .and_then(|x| x.parse().ok())
                            .ok_or_else(|| parse_err("3mf", "object without valid id"))?;
                        let nm = attr(&e, "name").unwrap_or_default();
                        if let Some(t) = attr(&e, "type") {
                            if t != "model" {
                                w.add("non_model_objects", 1);
                            }
                        }
                        cur = Some((
                            id,
                            Obj {
                                name: nm,
                                ..Default::default()
                            },
                        ));
                    }
                    "mesh" => {
                        if let Some((_, o)) = cur.as_mut() {
                            let m = Mesh {
                                parts: vec![Part {
                                    name: o.name.clone(),
                                    material: None,
                                }],
                                ..Default::default()
                            };
                            o.mesh = Some(m);
                        }
                    }
                    "vertex" => {
                        let m = cur
                            .as_mut()
                            .and_then(|c| c.1.mesh.as_mut())
                            .ok_or_else(|| parse_err("3mf", "vertex outside of a mesh"))?;
                        m.v.push([num(&e, "x")?, num(&e, "y")?, num(&e, "z")?]);
                        total_v += 1;
                        if total_v > lim.max_vertices {
                            return Err(Error::new("too_many_vertices", "Too many vertices")
                                .with("limit", lim.max_vertices));
                        }
                    }
                    "triangle" => {
                        let m = cur
                            .as_mut()
                            .and_then(|c| c.1.mesh.as_mut())
                            .ok_or_else(|| parse_err("3mf", "triangle outside of a mesh"))?;
                        let ix = |k: &str| -> Result<u32> {
                            let v = num(&e, k)?;
                            if v < 0.0 || v.fract() != 0.0 || v >= m.v.len() as f64 {
                                return Err(Error::new(
                                    "index_out_of_range",
                                    "Triangle refers to a vertex that does not exist",
                                )
                                .with("format", "3mf"));
                            }
                            Ok(v as u32)
                        };
                        let t = [ix("v1")?, ix("v2")?, ix("v3")?];
                        m.push_face(t, 0);
                        total_f += 1;
                        if total_f > lim.max_triangles {
                            return Err(Error::new("too_many_triangles", "Too many triangles")
                                .with("limit", lim.max_triangles));
                        }
                    }
                    "component" => {
                        let (_, o) = cur
                            .as_mut()
                            .ok_or_else(|| parse_err("3mf", "component outside of an object"))?;
                        let id: u32 = attr(&e, "objectid")
                            .and_then(|x| x.parse().ok())
                            .ok_or_else(|| parse_err("3mf", "component without objectid"))?;
                        let t = match attr(&e, "transform") {
                            Some(s) => parse_transform(&s)
                                .ok_or_else(|| parse_err("3mf", "invalid transform"))?,
                            None => identity(),
                        };
                        o.components.push((id, t));
                    }
                    "item" => {
                        let id: u32 = attr(&e, "objectid")
                            .and_then(|x| x.parse().ok())
                            .ok_or_else(|| parse_err("3mf", "build item without objectid"))?;
                        let t = match attr(&e, "transform") {
                            Some(s) => parse_transform(&s)
                                .ok_or_else(|| parse_err("3mf", "invalid transform"))?,
                            None => identity(),
                        };
                        items.push((id, t));
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                if e.local_name().as_ref() == "object" {
                    if let Some((id, o)) = cur.take() {
                        objs.insert(id, o);
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !saw_model {
        return Err(parse_err("3mf", "No <model> element"));
    }
    if items.is_empty() {
        w.add("no_build_items", 1);
        let mut ids: Vec<u32> = objs
            .iter()
            .filter(|(_, o)| o.mesh.is_some())
            .map(|(k, _)| *k)
            .collect();
        ids.sort_unstable();
        items = ids.into_iter().map(|i| (i, identity())).collect();
    }
    let mut out = vec![];
    for (k, (id, t)) in items.iter().enumerate() {
        let mut m = Mesh::default();
        m.parts.clear();
        flatten(*id, &objs, 0, &mut m, t, lim)?;
        if m.parts.is_empty() {
            m.parts.push(Part::default());
        }
        let oname = objs
            .get(id)
            .map(|o| o.name.clone())
            .filter(|n| !n.is_empty());
        let nm = match (oname, items.len()) {
            (Some(n), _) => n,
            (None, 1) => name.to_string(),
            (None, _) => format!("{name} {}", k + 1),
        };
        out.push(Imported {
            name: nm,
            mesh: m,
            unit: Some(unit.clone()),
            warnings: if k == 0 { w.0.clone() } else { vec![] },
        });
    }
    Ok(out)
}

fn esc(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&apos;".into(),
            c => c.to_string(),
        })
        .collect()
}

pub fn write(objects: &[(&str, &Mesh, f64)], unit: &str) -> Result<Vec<u8>> {
    use std::fmt::Write as _;
    let unit = if unit_mm(unit).is_some() {
        unit
    } else {
        "millimeter"
    };
    let mut x = String::new();
    let _ = write!(x, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"{unit}\" xml:lang=\"en-US\" xmlns=\"{CORE_NS}\">\n <metadata name=\"Application\">OpenMesh3D</metadata>\n <resources>\n");
    for (i, (name, m, scale)) in objects.iter().enumerate() {
        let _ = write!(
            x,
            "  <object id=\"{}\" type=\"model\" name=\"{}\">\n   <mesh>\n    <vertices>\n",
            i + 1,
            esc(name)
        );
        for p in &m.v {
            let _ = writeln!(
                x,
                "     <vertex x=\"{:?}\" y=\"{:?}\" z=\"{:?}\"/>",
                p[0] * scale,
                p[1] * scale,
                p[2] * scale
            );
        }
        x.push_str("    </vertices>\n    <triangles>\n");
        for t in &m.f {
            let _ = writeln!(
                x,
                "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                t[0], t[1], t[2]
            );
        }
        x.push_str("    </triangles>\n   </mesh>\n  </object>\n");
    }
    x.push_str(" </resources>\n <build>\n");
    for i in 0..objects.len() {
        let _ = writeln!(x, "  <item objectid=\"{}\"/>", i + 1);
    }
    x.push_str(" </build>\n</model>\n");
    let ct = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>\n";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>\n";
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut buf);
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let e = |e: zip::result::ZipError| Error::new("io", e.to_string());
        zw.start_file("[Content_Types].xml", opt).map_err(e)?;
        zw.write_all(ct.as_bytes())?;
        zw.start_file("_rels/.rels", opt).map_err(e)?;
        zw.write_all(rels.as_bytes())?;
        zw.start_file("3D/3dmodel.model", opt).map_err(e)?;
        zw.write_all(x.as_bytes())?;
        zw.finish().map_err(e)?;
    }
    Ok(buf.into_inner())
}
