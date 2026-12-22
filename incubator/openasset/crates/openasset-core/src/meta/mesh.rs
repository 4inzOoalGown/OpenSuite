use super::Extracted;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub type Tri = [[f32; 3]; 3];

pub const RENDER_TRIANGLE_LIMIT: usize = 5_000_000;

#[derive(Debug, Clone)]
struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl Bounds {
    fn new() -> Bounds {
        Bounds {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        }
    }
    fn add(&mut self, p: [f32; 3]) {
        for (i, v) in p.into_iter().enumerate() {
            self.min[i] = self.min[i].min(v);
            self.max[i] = self.max[i].max(v);
        }
    }
    fn valid(&self) -> bool {
        self.min
            .iter()
            .chain(self.max.iter())
            .all(|v| v.is_finite())
    }
    fn json(&self) -> Value {
        if !self.valid() {
            return Value::Null;
        }
        let size: Vec<f32> = (0..3).map(|i| self.max[i] - self.min[i]).collect();
        json!({ "min": self.min, "max": self.max, "size": size })
    }
}

pub fn safe_rel(base: &Path, uri: &str) -> Option<PathBuf> {
    let b = uri.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(x) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).ok()?, 16) {
                v.push(x);
                i += 3;
                continue;
            }
        }
        v.push(b[i]);
        i += 1;
    }
    let s = String::from_utf8(v).ok()?;
    if s.is_empty() || s.contains(':') || s.starts_with('/') || s.starts_with('\\') {
        return None;
    }
    let mut out = base.to_path_buf();
    for part in s.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            p => out.push(p),
        }
    }
    Some(out)
}

fn texture_ref(base: &Path, uri: &str) -> Value {
    let exists = safe_rel(base, uri).map(|p| p.is_file());
    json!({ "uri": uri, "exists": exists })
}

fn num(t: Option<&str>, line: usize, what: &str) -> Result<f32, String> {
    let v: f32 = t
        .ok_or_else(|| format!("line {line}: {what} has too few values"))?
        .parse()
        .map_err(|_| format!("line {line}: {what} has an invalid number"))?;
    if !v.is_finite() {
        return Err(format!("line {line}: {what} is not finite"));
    }
    Ok(v)
}

struct Obj {
    verts: Vec<[f32; 3]>,
    faces: Vec<Vec<usize>>,
    materials: Vec<String>,
    mtllibs: Vec<String>,
    objects: usize,
}

fn parse_obj(bytes: &[u8]) -> Result<Obj, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut o = Obj {
        verts: Vec::new(),
        faces: Vec::new(),
        materials: Vec::new(),
        mtllibs: Vec::new(),
        objects: 0,
    };
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let l = raw.split('#').next().unwrap_or("").trim();
        let mut it = l.split_whitespace();
        match it.next() {
            Some("v") => {
                let p = [
                    num(it.next(), line, "vertex")?,
                    num(it.next(), line, "vertex")?,
                    num(it.next(), line, "vertex")?,
                ];
                o.verts.push(p);
            }
            Some("f") => {
                let mut f = Vec::new();
                for t in it {
                    let idx: i64 = t
                        .split('/')
                        .next()
                        .unwrap_or("")
                        .parse()
                        .map_err(|_| format!("line {line}: invalid face index {t}"))?;
                    let n = o.verts.len() as i64;
                    let r = if idx < 0 { n + idx } else { idx - 1 };
                    if r < 0 || r >= n {
                        return Err(format!("line {line}: face index {idx} out of range"));
                    }
                    f.push(r as usize);
                }
                if f.len() < 3 {
                    return Err(format!("line {line}: face with fewer than 3 vertices"));
                }
                o.faces.push(f);
            }
            Some("usemtl") => {
                let n = it.collect::<Vec<_>>().join(" ");
                if !n.is_empty() && !o.materials.contains(&n) {
                    o.materials.push(n);
                }
            }
            Some("mtllib") => o.mtllibs.extend(it.map(str::to_string)),
            Some("o") | Some("g") => o.objects += 1,
            _ => {}
        }
    }
    if o.verts.is_empty() {
        return Err("no vertices".into());
    }
    Ok(o)
}

const MTL_MAPS: &[&str] = &[
    "map_kd", "map_ka", "map_ks", "map_ns", "map_d", "map_bump", "bump", "disp", "decal", "norm",
    "map_pr", "map_pm", "map_ke", "refl",
];

fn mtl_textures(base: &Path, libs: &[String], out: &mut Vec<Value>, missing_libs: &mut Vec<Value>) {
    let mut seen = HashSet::new();
    for lib in libs {
        let Some(p) = safe_rel(base, lib) else {
            missing_libs.push(json!({ "uri": lib, "exists": Value::Null }));
            continue;
        };
        let Ok(meta) = std::fs::metadata(&p) else {
            missing_libs.push(json!({ "uri": lib, "exists": false }));
            continue;
        };
        if meta.len() > 4 * 1024 * 1024 {
            continue;
        }
        let Ok(text) = std::fs::read(&p) else {
            continue;
        };
        let dir = p.parent().unwrap_or(base).to_path_buf();
        for l in String::from_utf8_lossy(&text).lines() {
            let mut it = l.split_whitespace();
            let Some(k) = it.next() else { continue };
            if MTL_MAPS.contains(&k.to_ascii_lowercase().as_str()) {
                if let Some(file) = l.split_whitespace().last().filter(|f| *f != k) {
                    if seen.insert(file.to_string()) {
                        out.push(texture_ref(&dir, file));
                    }
                }
            }
        }
    }
}

fn stl_binary_len(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 84 {
        return None;
    }
    let n = u32::from_le_bytes(bytes[80..84].try_into().ok()?) as usize;
    (bytes.len() == 84 + n * 50).then_some(n)
}

struct Stl {
    tris: Vec<Tri>,
    binary: bool,
    name: String,
}

fn parse_stl(bytes: &[u8]) -> Result<Stl, String> {
    if let Some(n) = stl_binary_len(bytes) {
        let mut tris = Vec::with_capacity(n);
        for i in 0..n {
            let o = 84 + i * 50 + 12;
            let mut t = [[0f32; 3]; 3];
            for (v, tv) in t.iter_mut().enumerate() {
                for (c, tc) in tv.iter_mut().enumerate() {
                    let at = o + v * 12 + c * 4;
                    *tc = f32::from_le_bytes(bytes[at..at + 4].try_into().map_err(|_| "short")?);
                    if !tc.is_finite() {
                        return Err(format!("triangle {i}: coordinate is not finite"));
                    }
                }
            }
            tris.push(t);
        }
        let name = String::from_utf8_lossy(&bytes[..80])
            .trim_matches(char::from(0))
            .trim()
            .to_string();
        return Ok(Stl {
            tris,
            binary: true,
            name,
        });
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "not an ASCII STL and the size does not match a binary STL".to_string())?;
    let t = text.trim_start();
    if !t.starts_with("solid") {
        return Err("not an STL file: neither binary layout nor 'solid' header".into());
    }
    let name = t
        .lines()
        .next()
        .unwrap_or("")
        .trim_start_matches("solid")
        .trim()
        .to_string();
    let mut tris = Vec::new();
    let mut cur: Vec<[f32; 3]> = Vec::new();
    let mut in_facet = false;
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let mut it = raw.split_whitespace();
        match it.next() {
            Some("facet") => {
                in_facet = true;
                cur.clear();
            }
            Some("vertex") => {
                if !in_facet {
                    return Err(format!("line {line}: vertex outside a facet"));
                }
                cur.push([
                    num(it.next(), line, "vertex")?,
                    num(it.next(), line, "vertex")?,
                    num(it.next(), line, "vertex")?,
                ]);
            }
            Some("endfacet") => {
                if cur.len() != 3 {
                    return Err(format!("line {line}: facet with {} vertices", cur.len()));
                }
                tris.push([cur[0], cur[1], cur[2]]);
                in_facet = false;
            }
            _ => {}
        }
    }
    if in_facet {
        return Err("file ends inside a facet (truncated)".into());
    }
    if tris.is_empty() {
        return Err("no facets".into());
    }
    Ok(Stl {
        tris,
        binary: false,
        name,
    })
}

type M4 = [[f32; 4]; 4];

fn mul(a: &M4, b: &M4) -> M4 {
    let mut r = [[0f32; 4]; 4];
    for (c, rc) in r.iter_mut().enumerate() {
        for (row, v) in rc.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[k][row] * b[c][k]).sum();
        }
    }
    r
}

fn apply(m: &M4, p: [f32; 3]) -> [f32; 3] {
    let mut o = [0f32; 3];
    for (r, v) in o.iter_mut().enumerate() {
        *v = m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r];
    }
    o
}

const IDENT: M4 = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn instances(doc: &gltf::Document) -> Vec<(gltf::Mesh<'_>, M4)> {
    fn walk<'a>(n: gltf::Node<'a>, parent: &M4, out: &mut Vec<(gltf::Mesh<'a>, M4)>, depth: usize) {
        if depth > 64 {
            return;
        }
        let m = mul(parent, &n.transform().matrix());
        if let Some(mesh) = n.mesh() {
            out.push((mesh, m));
        }
        for c in n.children() {
            walk(c, &m, out, depth + 1);
        }
    }
    let mut out = Vec::new();
    match doc.default_scene().or_else(|| doc.scenes().next()) {
        Some(s) => {
            for n in s.nodes() {
                walk(n, &IDENT, &mut out, 0);
            }
        }
        None => out.extend(doc.meshes().map(|m| (m, IDENT))),
    }
    out
}

fn prim_triangles(p: &gltf::Primitive<'_>) -> u64 {
    let n = p
        .indices()
        .map(|a| a.count())
        .or_else(|| p.get(&gltf::Semantic::Positions).map(|a| a.count()))
        .unwrap_or(0) as u64;
    match p.mode() {
        gltf::mesh::Mode::Triangles => n / 3,
        gltf::mesh::Mode::TriangleStrip | gltf::mesh::Mode::TriangleFan => n.saturating_sub(2),
        _ => 0,
    }
}

fn gltf_extract(path: &Path, bytes: &[u8]) -> Result<Extracted, String> {
    let g = gltf::Gltf::from_slice(bytes).map_err(|e| format!("invalid glTF: {e}"))?;
    let doc = &g.document;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut x = Extracted::default();
    let mut verts = 0u64;
    let mut tris = 0u64;
    let mut b = Bounds::new();
    for (mesh, m) in instances(doc) {
        for p in mesh.primitives() {
            verts += p
                .get(&gltf::Semantic::Positions)
                .map(|a| a.count() as u64)
                .unwrap_or(0);
            tris += prim_triangles(&p);
            let bb = p.bounding_box();
            for i in 0..8 {
                let c = [
                    if i & 1 == 0 { bb.min[0] } else { bb.max[0] },
                    if i & 2 == 0 { bb.min[1] } else { bb.max[1] },
                    if i & 4 == 0 { bb.min[2] } else { bb.max[2] },
                ];
                b.add(apply(&m, c));
            }
        }
    }
    x.vertices = Some(verts);
    x.triangles = Some(tris);
    let materials: Vec<String> = doc
        .materials()
        .enumerate()
        .map(|(i, m)| {
            m.name()
                .map(str::to_string)
                .unwrap_or(format!("material {i}"))
        })
        .collect();
    let mut textures = Vec::new();
    for (i, img) in doc.images().enumerate() {
        textures.push(match img.source() {
            gltf::image::Source::Uri { uri, .. } if uri.starts_with("data:") => {
                json!({ "uri": format!("image {i} (data URI)"), "exists": true, "embedded": true })
            }
            gltf::image::Source::Uri { uri, .. } => texture_ref(base, uri),
            gltf::image::Source::View { mime_type, .. } => {
                json!({ "uri": format!("image {i} ({mime_type}, embedded)"), "exists": true, "embedded": true })
            }
        });
    }
    let buffers: Vec<Value> = doc
        .buffers()
        .filter_map(|bf| match bf.source() {
            gltf::buffer::Source::Uri(u) if !u.starts_with("data:") => Some(texture_ref(base, u)),
            _ => None,
        })
        .collect();
    x.fields.extend(materials.iter().cloned());
    x.fields
        .extend(doc.meshes().filter_map(|m| m.name().map(str::to_string)));
    x.meta.insert("bbox".into(), b.json());
    x.meta.insert("materials".into(), json!(materials));
    x.meta.insert("textures".into(), Value::Array(textures));
    if !buffers.is_empty() {
        x.meta.insert("buffers".into(), Value::Array(buffers));
    }
    x.meta.insert("meshes".into(), json!(doc.meshes().count()));
    x.meta.insert("nodes".into(), json!(doc.nodes().count()));
    x.meta.insert("binary".into(), json!(g.blob.is_some()));
    if let Some(gen) = doc.as_json().asset.generator.as_ref() {
        x.meta.insert("generator".into(), json!(gen));
    }
    Ok(x)
}

pub fn extract(path: &Path, format: &str, bytes: &[u8]) -> Result<Extracted, String> {
    let base = path.parent().unwrap_or(Path::new("."));
    match format {
        "obj" => {
            let o = parse_obj(bytes)?;
            let mut b = Bounds::new();
            o.verts.iter().for_each(|p| b.add(*p));
            let mut textures = Vec::new();
            let mut libs = Vec::new();
            mtl_textures(base, &o.mtllibs, &mut textures, &mut libs);
            let mut x = Extracted {
                vertices: Some(o.verts.len() as u64),
                triangles: Some(o.faces.iter().map(|f| (f.len() - 2) as u64).sum()),
                ..Default::default()
            };
            x.fields.extend(o.materials.iter().cloned());
            x.meta.insert("bbox".into(), b.json());
            x.meta.insert("materials".into(), json!(o.materials));
            x.meta.insert("textures".into(), Value::Array(textures));
            x.meta.insert("material_libraries".into(), json!(o.mtllibs));
            if !libs.is_empty() {
                x.meta
                    .insert("missing_libraries".into(), Value::Array(libs));
            }
            x.meta.insert("faces".into(), json!(o.faces.len()));
            x.meta.insert("objects".into(), json!(o.objects));
            Ok(x)
        }
        "stl" => {
            let s = parse_stl(bytes)?;
            let mut b = Bounds::new();
            let mut uniq = HashSet::new();
            for t in &s.tris {
                for p in t {
                    b.add(*p);
                    uniq.insert([p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]);
                }
            }
            let mut x = Extracted {
                vertices: Some(uniq.len() as u64),
                triangles: Some(s.tris.len() as u64),
                ..Default::default()
            };
            x.meta.insert("bbox".into(), b.json());
            x.meta.insert(
                "encoding".into(),
                json!(if s.binary { "binary" } else { "ascii" }),
            );
            if !s.name.is_empty() {
                x.meta.insert("name".into(), json!(s.name));
                x.fields.push(s.name);
            }
            x.meta.insert("materials".into(), json!([]));
            x.meta.insert("textures".into(), json!([]));
            Ok(x)
        }
        _ => gltf_extract(path, bytes),
    }
}

fn gltf_buffers(path: &Path, g: &gltf::Gltf) -> Result<Vec<Vec<u8>>, String> {
    let base = path.parent().unwrap_or(Path::new("."));
    g.document
        .buffers()
        .map(|b| {
            let data = match b.source() {
                gltf::buffer::Source::Bin => g.blob.clone().ok_or("GLB has no binary chunk")?,
                gltf::buffer::Source::Uri(u) if u.starts_with("data:") => {
                    let (_, d) = u.split_once(";base64,").ok_or("unsupported data URI")?;
                    base64::engine::general_purpose::STANDARD
                        .decode(d)
                        .map_err(|e| format!("data URI: {e}"))?
                }
                gltf::buffer::Source::Uri(u) => {
                    let p = safe_rel(base, u)
                        .ok_or_else(|| format!("buffer URI {u} is not a relative path"))?;
                    std::fs::read(&p).map_err(|e| format!("buffer {u}: {e}"))?
                }
            };
            if data.len() < b.length() {
                return Err(format!("buffer {} is shorter than declared", b.index()));
            }
            Ok(data)
        })
        .collect()
}

pub fn load_triangles(path: &Path, format: &str, bytes: &[u8]) -> Result<Vec<Tri>, String> {
    let tris = match format {
        "obj" => {
            let o = parse_obj(bytes)?;
            let mut t = Vec::new();
            for f in &o.faces {
                for i in 1..f.len() - 1 {
                    t.push([o.verts[f[0]], o.verts[f[i]], o.verts[f[i + 1]]]);
                    if t.len() > RENDER_TRIANGLE_LIMIT {
                        return Err(format!(
                            "more than {RENDER_TRIANGLE_LIMIT} triangles; no preview"
                        ));
                    }
                }
            }
            t
        }
        "stl" => parse_stl(bytes)?.tris,
        _ => {
            let g = gltf::Gltf::from_slice(bytes).map_err(|e| format!("invalid glTF: {e}"))?;
            let bufs = gltf_buffers(path, &g)?;
            let mut t = Vec::new();
            for (mesh, m) in instances(&g.document) {
                for p in mesh.primitives() {
                    if prim_triangles(&p) as usize + t.len() > RENDER_TRIANGLE_LIMIT {
                        return Err(format!(
                            "more than {RENDER_TRIANGLE_LIMIT} triangles; no preview"
                        ));
                    }
                    let r = p.reader(|b| bufs.get(b.index()).map(|v| v.as_slice()));
                    let pos: Vec<[f32; 3]> = r
                        .read_positions()
                        .ok_or("primitive without positions")?
                        .map(|q| apply(&m, q))
                        .collect();
                    let idx: Vec<usize> = match r.read_indices() {
                        Some(i) => i.into_u32().map(|v| v as usize).collect(),
                        None => (0..pos.len()).collect(),
                    };
                    if idx.iter().any(|&i| i >= pos.len()) {
                        return Err("index out of range".into());
                    }
                    match p.mode() {
                        gltf::mesh::Mode::Triangles => {
                            for c in idx.as_chunks::<3>().0 {
                                t.push([pos[c[0]], pos[c[1]], pos[c[2]]]);
                            }
                        }
                        gltf::mesh::Mode::TriangleStrip => {
                            for i in 2..idx.len() {
                                t.push([pos[idx[i - 2]], pos[idx[i - 1]], pos[idx[i]]]);
                            }
                        }
                        gltf::mesh::Mode::TriangleFan => {
                            for i in 2..idx.len() {
                                t.push([pos[idx[0]], pos[idx[i - 1]], pos[idx[i]]]);
                            }
                        }
                        _ => {}
                    }
                }
            }
            t
        }
    };
    if tris.is_empty() {
        return Err("no triangles to render".into());
    }
    Ok(tris)
}

pub fn inline_gltf(path: &Path, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut root: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid glTF JSON: {e}"))?;
    let base = path.parent().unwrap_or(Path::new("."));
    for key in ["buffers", "images"] {
        if let Some(arr) = root.get_mut(key).and_then(|v| v.as_array_mut()) {
            for item in arr {
                let Some(uri) = item.get("uri").and_then(|u| u.as_str()).map(str::to_string) else {
                    continue;
                };
                if uri.starts_with("data:") {
                    continue;
                }
                let Some(p) = safe_rel(base, &uri) else {
                    continue;
                };
                let Ok(data) = std::fs::read(&p) else {
                    continue;
                };
                let mime = match p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .as_deref()
                {
                    Some("png") => "image/png",
                    Some("jpg") | Some("jpeg") => "image/jpeg",
                    Some("webp") => "image/webp",
                    _ => "application/octet-stream",
                };
                item["uri"] = Value::String(format!(
                    "data:{mime};base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(data)
                ));
            }
        }
    }
    serde_json::to_vec(&root).map_err(|e| e.to_string())
}
