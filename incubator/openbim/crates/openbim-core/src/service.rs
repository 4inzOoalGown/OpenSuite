use crate::bcf::{self, Camera, Comment, Issue, Viewpoint};
use crate::clash::{self, Item, Kind, Settings};
use crate::geom::*;
use crate::ifc::{self, Model};
use crate::project::*;
use crate::quantities::{self, ElementQuantity};
use crate::rooms::{self, Room};
use crate::sheet;
use base64::Engine;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CIRCLE_SEGMENTS: usize = 24;

#[derive(Debug, Clone, Serialize)]
pub struct Error {
    pub code: String,
    pub message: String,
    pub params: Value,
}

impl Error {
    pub fn new(code: &str, message: impl Into<String>, params: Value) -> Error {
        Error {
            code: code.into(),
            message: message.into(),
            params,
        }
    }
    pub fn required(key: &str) -> Error {
        Error::new(
            "required",
            format!("{key} is required"),
            json!({ "key": key }),
        )
    }
    pub fn invalid(key: &str, m: impl Into<String>) -> Error {
        Error::new("invalid", m, json!({ "key": key }))
    }
    pub fn io(path: &Path, e: impl std::fmt::Display) -> Error {
        Error::new(
            "io",
            format!("{}: {e}", path.display()),
            json!({ "path": path.display().to_string(), "error": e.to_string() }),
        )
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| self.message.clone())
    }
}

type Result<T> = std::result::Result<T, Error>;

pub struct Loaded {
    pub stamp: (u64, u128),
    pub model: Model,
    pub parse_ms: f64,
    pub mesh_ms: f64,
    pub bytes: u64,
    quantities: OnceLock<Vec<ElementQuantity>>,
    rooms: OnceLock<Vec<Room>>,
}

impl Loaded {
    pub fn quantities(&self) -> &[ElementQuantity] {
        self.quantities
            .get_or_init(|| quantities::measure(&self.model))
    }
    pub fn rooms(&self) -> &[Room] {
        self.rooms.get_or_init(|| rooms::list(&self.model))
    }
}

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    cache: Arc<Mutex<HashMap<String, Arc<Loaded>>>>,
    lock: Arc<Mutex<()>>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn new_guid() -> String {
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut parts = [0u64; 2];
    for (i, p) in parts.iter_mut().enumerate() {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(n);
        h.write_u64(i as u64);
        h.write_u128(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        h.write_u32(std::process::id());
        *p = h.finish();
    }
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&parts[0].to_le_bytes());
    b[8..].copy_from_slice(&parts[1].to_le_bytes());
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn path_arg(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = need(args, key)?;
    let p = p.trim();
    if p.is_empty() {
        return Err(Error::required(key));
    }
    Ok(PathBuf::from(p))
}

fn stamp(p: &Path) -> Result<(u64, u128)> {
    let m = std::fs::metadata(p).map_err(|e| Error::io(p, e))?;
    let t = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok((m.len(), t))
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

fn f32_b64(v: &[f32]) -> String {
    let mut b = Vec::with_capacity(v.len() * 4);
    for x in v {
        b.extend_from_slice(&x.to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(b)
}

fn u32_b64(v: &[u32]) -> String {
    let mut b = Vec::with_capacity(v.len() * 4);
    for x in v {
        b.extend_from_slice(&x.to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(b)
}

pub fn model_aabb(m: &Model) -> Aabb {
    let mut b = Aabb::EMPTY;
    for t in &m.meshes {
        for p in &t.pos {
            b.add(*p);
        }
    }
    b
}

fn origin_of(m: &Model) -> P3 {
    let b = model_aabb(m);
    if b.is_empty() {
        return [0.0; 3];
    }
    let c = b.center();
    [c[0].round(), c[1].round(), c[2].round()]
}

pub fn mesh_json(m: &Model) -> Value {
    let o = origin_of(m);
    let total_v: usize = m.meshes.iter().map(|t| t.pos.len()).sum();
    let total_i: usize = m.meshes.iter().map(|t| t.idx.len()).sum();
    let mut pos: Vec<f32> = Vec::with_capacity(total_v * 3);
    let mut idx: Vec<u32> = Vec::with_capacity(total_i);
    let mut ranges: Vec<u32> = Vec::with_capacity(m.meshes.len() * 4);
    let mut boxes: Vec<f32> = Vec::with_capacity(m.meshes.len() * 6);
    for t in &m.meshes {
        let vs = (pos.len() / 3) as u32;
        let is = idx.len() as u32;
        let mut b = Aabb::EMPTY;
        for p in &t.pos {
            pos.extend([
                (p[0] - o[0]) as f32,
                (p[1] - o[1]) as f32,
                (p[2] - o[2]) as f32,
            ]);
            b.add(*p);
        }
        idx.extend(t.idx.iter().map(|i| i + vs));
        ranges.extend([vs, t.pos.len() as u32, is, t.idx.len() as u32]);
        if b.is_empty() {
            boxes.extend([0.0f32; 6]);
        } else {
            boxes.extend([
                (b.min[0] - o[0]) as f32,
                (b.min[1] - o[1]) as f32,
                (b.min[2] - o[2]) as f32,
                (b.max[0] - o[0]) as f32,
                (b.max[1] - o[1]) as f32,
                (b.max[2] - o[2]) as f32,
            ]);
        }
    }
    json!({
        "origin": o,
        "elements": m.meshes.len(),
        "vertices": total_v,
        "triangles": total_i / 3,
        "positions": f32_b64(&pos),
        "indices": u32_b64(&idx),
        "ranges": u32_b64(&ranges),
        "boxes": f32_b64(&boxes),
    })
}

pub fn summary_json(id: &str, l: &Loaded) -> Value {
    let m = &l.model;
    let mut kinds: HashMap<&str, usize> = HashMap::new();
    let mut unsupported: HashMap<&str, usize> = HashMap::new();
    let mut notes: HashMap<&str, usize> = HashMap::new();
    let mut cats: HashMap<&str, usize> = HashMap::new();
    for e in &m.elements {
        *kinds.entry(e.geom.kind.as_str()).or_default() += 1;
        for u in &e.geom.unsupported {
            *unsupported.entry(u.as_str()).or_default() += 1;
        }
        for n in &e.geom.notes {
            *notes.entry(n.as_str()).or_default() += 1;
        }
        *cats.entry(e.category.as_str()).or_default() += 1;
    }
    let mut disc: HashMap<&str, usize> = HashMap::new();
    for e in &m.elements {
        *disc.entry(e.discipline.as_str()).or_default() += 1;
    }
    let elements: Vec<Value> = m
        .elements
        .iter()
        .map(|e| {
            json!([
                e.guid,
                e.category,
                e.name,
                e.storey.map(|x| x as i64).unwrap_or(-1),
                e.spatial.map(|x| x as i64).unwrap_or(-1),
                e.geom.kind,
                e.ty
            ])
        })
        .collect();
    let b = model_aabb(m);
    let h = &m.file.header;
    json!({
        "id": id,
        "schema": m.schema,
        "schema_supported": ifc::SUPPORTED_SCHEMAS.contains(&m.schema.as_str()),
        "header": { "name": h.name, "time_stamp": h.time_stamp, "author": h.author, "organization": h.organization, "preprocessor": h.preprocessor, "originating_system": h.originating_system, "description": h.description },
        "unit": m.unit,
        "crs": m.crs,
        "spatial": m.spatial,
        "elements": elements,
        "entities": m.file.entities.len(),
        "bytes": l.bytes,
        "parse_ms": l.parse_ms,
        "mesh_ms": l.mesh_ms,
        "bbox": if b.is_empty() { Value::Null } else { json!(b) },
        "geometry": { "kinds": kinds, "unsupported": unsupported, "notes": notes },
        "categories": cats,
        "disciplines": disc,
        "openings": m.openings.len(),
        "warnings": m.warnings,
    })
}

pub fn guess_discipline(m: &Model) -> String {
    let mut c: HashMap<&str, usize> = HashMap::new();
    for e in &m.elements {
        *c.entry(e.discipline.as_str()).or_default() += 1;
    }
    let mut v: Vec<(&str, usize)> = c.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    v.first()
        .map(|x| x.0.to_string())
        .unwrap_or_else(|| "architectural".into())
}

pub const DISCIPLINES: &[&str] = &[
    "architectural",
    "structural",
    "mep_hvac",
    "electrical",
    "plumbing",
    "other",
];
pub const STATUSES: &[&str] = &["new", "active", "reviewed", "approved", "resolved"];

pub fn georef_transform(
    m: &Model,
    r: &Model,
    pivot: P3,
) -> std::result::Result<(Transform, Vec<String>), String> {
    let mm = m
        .crs
        .map_conversion
        .as_ref()
        .ok_or("model has no IfcMapConversion")?;
    let rm = r
        .crs
        .map_conversion
        .as_ref()
        .ok_or("reference model has no IfcMapConversion")?;
    let mut notes = Vec::new();
    if let (Some(a), Some(b)) = (m.crs.projected_crs.as_ref(), r.crs.projected_crs.as_ref()) {
        if a.name != b.name {
            notes.push(format!("different CRS: {} / {}", a.name, b.name));
        }
    }
    if mm.scale.unwrap_or(1.0) != 1.0 || rm.scale.unwrap_or(1.0) != 1.0 {
        notes.push("map conversion scale ignored".into());
    }
    let mu = |c: &ifc::Crs, model: &Model| {
        c.projected_crs
            .as_ref()
            .and_then(|p| p.map_unit_scale)
            .unwrap_or(model.unit.scale)
    };
    let (sm, sr) = (mu(&m.crs, m), mu(&r.crs, r));
    let de = mm.eastings * sm - rm.eastings * sr;
    let dn = mm.northings * sm - rm.northings * sr;
    let dh = mm.orthogonal_height * sm - rm.orthogonal_height * sr;
    let tr = rm.rotation_deg.to_radians();
    let (s, c) = tr.sin_cos();
    let lx = c * de + s * dn;
    let ly = -s * de + c * dn;
    let rz = mm.rotation_deg - rm.rotation_deg;
    let rot = Mat4::rot_z(rz.to_radians());
    let rp = rot.apply(pivot);
    let t = Transform {
        tx: lx - pivot[0] + rp[0],
        ty: ly - pivot[1] + rp[1],
        tz: dh,
        rz_deg: rz,
        pivot,
    };
    Ok((t, notes))
}

fn clash_id(a: &str, b: &str) -> String {
    let (x, y) = if a <= b { (a, b) } else { (b, a) };
    let mut h = FNV0;
    fnv(&mut h, x.as_bytes());
    fnv(&mut h, b"|");
    fnv(&mut h, y.as_bytes());
    format!("{h:016x}")
}

pub fn clash_viewpoint(row: &ClashRow) -> Viewpoint {
    let s = row.region.size();
    let r = (s[0].max(s[1]).max(s[2])).max(1.0) * 2.5 + 2.0;
    let d = norm([-1.0, 1.0, -0.8]).unwrap_or([0., 0., -1.]);
    let pos = sub(row.point, scale(d, r));
    let up = norm(sub([0., 0., 1.], scale(d, dot([0., 0., 1.], d)))).unwrap_or([0., 0., 1.]);
    Viewpoint {
        guid: new_guid(),
        camera: Some(Camera {
            position: pos,
            direction: d,
            up,
            fov: 60.0,
            aspect: None,
        }),
        selection: vec![row.a.guid.clone(), row.b.guid.clone()],
        default_visibility: true,
        exceptions: vec![],
        coloring: vec![
            ("FFFF3B30".into(), vec![row.a.guid.clone()]),
            ("FF007AFF".into(), vec![row.b.guid.clone()]),
        ],
        clipping: vec![],
        snapshot: None,
    }
}

impl Host {
    pub fn new(data: PathBuf) -> Host {
        Host {
            data,
            cache: Arc::new(Mutex::new(HashMap::new())),
            lock: Arc::new(Mutex::new(())),
        }
    }

    fn project_file(&self) -> PathBuf {
        self.data.join("project.json")
    }
    fn issues_file(&self) -> PathBuf {
        self.data.join("issues.json")
    }
    fn snap_dir(&self) -> PathBuf {
        self.data.join("snapshots")
    }

    pub fn project(&self) -> Result<Project> {
        let p = self.project_file();
        match std::fs::read(&p) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| {
                Error::new(
                    "corrupt",
                    format!("{}: {e}", p.display()),
                    json!({ "path": p.display().to_string() }),
                )
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Project {
                name: "Coordination".into(),
                ..Default::default()
            }),
            Err(e) => Err(Error::io(&p, e)),
        }
    }
    fn save_project(&self, p: &Project) -> Result<()> {
        write_atomic(
            &self.project_file(),
            &serde_json::to_vec_pretty(p).unwrap_or_default(),
        )
    }
    pub fn issues(&self) -> Result<Vec<Issue>> {
        let p = self.issues_file();
        match std::fs::read(&p) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| {
                Error::new(
                    "corrupt",
                    format!("{}: {e}", p.display()),
                    json!({ "path": p.display().to_string() }),
                )
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(Error::io(&p, e)),
        }
    }
    fn save_issues(&self, v: &[Issue]) -> Result<()> {
        write_atomic(
            &self.issues_file(),
            &serde_json::to_vec_pretty(v).unwrap_or_default(),
        )
    }

    pub fn load_path(&self, path: &Path, progress: &dyn Fn(&str, f64)) -> Result<Arc<Loaded>> {
        let key = path.display().to_string();
        let st = stamp(path)?;
        if let Some(l) = self
            .cache
            .lock()
            .map_err(|_| Error::new("internal", "cache lock", Value::Null))?
            .get(&key)
        {
            if l.stamp == st {
                return Ok(l.clone());
            }
        }
        progress("parse", 0.0);
        let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        let t0 = std::time::Instant::now();
        let f = crate::step::parse(&bytes).map_err(|e| {
            Error::new(
                "parse",
                format!("{}: {e}", path.display()),
                json!({ "path": key, "line": e.line, "message": e.message }),
            )
        })?;
        let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;
        progress("mesh", 0.5);
        let t1 = std::time::Instant::now();
        let model = ifc::build(f, CIRCLE_SEGMENTS);
        let mesh_ms = t1.elapsed().as_secs_f64() * 1000.0;
        progress("done", 1.0);
        let l = Arc::new(Loaded {
            stamp: st,
            model,
            parse_ms,
            mesh_ms,
            bytes: bytes.len() as u64,
            quantities: OnceLock::new(),
            rooms: OnceLock::new(),
        });
        if let Ok(mut c) = self.cache.lock() {
            c.insert(key, l.clone());
        }
        Ok(l)
    }

    fn entry(&self, p: &Project, id: &str) -> Result<ModelEntry> {
        p.models
            .iter()
            .find(|m| m.id == id)
            .cloned()
            .ok_or_else(|| {
                Error::new(
                    "no_model",
                    format!("model {id} not in project"),
                    json!({ "id": id }),
                )
            })
    }

    fn loaded(
        &self,
        p: &Project,
        id: &str,
        progress: &dyn Fn(&str, f64),
    ) -> Result<(ModelEntry, Arc<Loaded>)> {
        let e = self.entry(p, id)?;
        let l = self.load_path(Path::new(&e.path), progress)?;
        Ok((e, l))
    }

    fn chosen(
        &self,
        args: &Value,
        progress: &dyn Fn(&str, f64),
    ) -> Result<Vec<(ModelEntry, Arc<Loaded>)>> {
        let ids: Vec<String> = need(args, "models")?;
        let p = self.project()?;
        let mut seen = HashSet::new();
        ids.iter()
            .filter(|i| seen.insert(i.as_str()))
            .map(|i| self.loaded(&p, i, progress))
            .collect()
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.dispatch_with(cmd, args, &|_, _| {})
    }

    pub fn dispatch_with(
        &self,
        cmd: &str,
        args: &Value,
        progress: &dyn Fn(&str, f64),
    ) -> std::result::Result<Value, String> {
        self.run(cmd, args, progress).map_err(|e| e.to_json())
    }

    fn run(&self, cmd: &str, args: &Value, progress: &dyn Fn(&str, f64)) -> Result<Value> {
        let _g = if matches!(
            cmd,
            "info"
                | "model"
                | "mesh"
                | "element"
                | "issues"
                | "project"
                | "compare"
                | "export_compare"
                | "quantities"
                | "quantity_props"
                | "export_quantities"
                | "rooms"
                | "room_mesh"
                | "export_rooms"
        ) {
            None
        } else {
            Some(
                self.lock
                    .lock()
                    .map_err(|_| Error::new("internal", "lock", Value::Null))?,
            )
        };
        match cmd {
            "info" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "data": self.data.display().to_string(),
                "project_file": self.project_file().display().to_string(),
                "os": std::env::consts::OS,
                "schemas": ifc::SUPPORTED_SCHEMAS,
                "disciplines": DISCIPLINES,
                "statuses": STATUSES,
            })),
            "project" => {
                let p = self.project()?;
                let mut models = Vec::new();
                for m in &p.models {
                    let st = match self.load_path(Path::new(&m.path), progress) {
                        Ok(l) => {
                            json!({ "ok": true, "schema": l.model.schema, "elements": l.model.elements.len(), "has_map_conversion": l.model.crs.map_conversion.is_some() })
                        }
                        Err(e) => json!({ "ok": false, "error": e }),
                    };
                    models.push(json!({ "entry": m, "state": st }));
                }
                let issues = self.issues()?;
                Ok(
                    json!({ "name": p.name, "author": p.author, "models": models, "clash_tests": p.clash_tests, "issues": issues.len() }),
                )
            }
            "set_project" => {
                let mut p = self.project()?;
                if let Some(n) = arg::<String>(args, "name")? {
                    p.name = n.trim().to_string();
                }
                if let Some(a) = arg::<String>(args, "author")? {
                    p.author = a.trim().to_string();
                }
                self.save_project(&p)?;
                Ok(json!({ "name": p.name, "author": p.author }))
            }
            "add_model" => {
                let path = path_arg(args, "path")?;
                let path = canon(&path);
                let mut p = self.project()?;
                if p.models.iter().any(|m| Path::new(&m.path) == path) {
                    return Err(Error::new(
                        "duplicate",
                        format!("{} is already loaded", path.display()),
                        json!({ "path": path.display().to_string() }),
                    ));
                }
                let l = self.load_path(&path, progress)?;
                let disc = match arg::<String>(args, "discipline")? {
                    Some(d) if DISCIPLINES.contains(&d.as_str()) => d,
                    Some(d) => {
                        return Err(Error::invalid(
                            "discipline",
                            format!("unknown discipline {d}"),
                        ))
                    }
                    None => guess_discipline(&l.model),
                };
                let id = format!("m{}", now_ms() % 1_000_000_000 + p.models.len() as i64);
                let id = if p.models.iter().any(|m| m.id == id) {
                    new_guid()[..8].to_string()
                } else {
                    id
                };
                let pivot = origin_of(&l.model);
                let entry = ModelEntry {
                    id: id.clone(),
                    name: path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| id.clone()),
                    path: path.display().to_string(),
                    discipline: disc,
                    visible: true,
                    transform: Transform {
                        pivot,
                        ..Default::default()
                    },
                    added_at: now_ms(),
                };
                p.models.push(entry.clone());
                self.save_project(&p)?;
                Ok(json!({ "entry": entry, "summary": summary_json(&id, &l) }))
            }
            "remove_model" => {
                let id: String = need(args, "id")?;
                let mut p = self.project()?;
                let n = p.models.len();
                p.models.retain(|m| m.id != id);
                if n == p.models.len() {
                    return Err(Error::new(
                        "no_model",
                        format!("model {id} not in project"),
                        json!({ "id": id }),
                    ));
                }
                self.save_project(&p)?;
                Ok(json!({ "removed": id }))
            }
            "update_model" => {
                let id: String = need(args, "id")?;
                let mut p = self.project()?;
                let m = p.models.iter_mut().find(|m| m.id == id).ok_or_else(|| {
                    Error::new(
                        "no_model",
                        format!("model {id} not in project"),
                        json!({ "id": id }),
                    )
                })?;
                if let Some(v) = arg::<bool>(args, "visible")? {
                    m.visible = v;
                }
                if let Some(d) = arg::<String>(args, "discipline")? {
                    if !DISCIPLINES.contains(&d.as_str()) {
                        return Err(Error::invalid(
                            "discipline",
                            format!("unknown discipline {d}"),
                        ));
                    }
                    m.discipline = d;
                }
                if let Some(n) = arg::<String>(args, "name")? {
                    if n.trim().is_empty() {
                        return Err(Error::required("name"));
                    }
                    m.name = n.trim().to_string();
                }
                if let Some(t) = arg::<Transform>(args, "transform")? {
                    for v in [t.tx, t.ty, t.tz, t.rz_deg] {
                        if !v.is_finite() || v.abs() > 1e8 {
                            return Err(Error::invalid(
                                "transform",
                                "transform values must be finite numbers",
                            ));
                        }
                    }
                    let pivot = m.transform.pivot;
                    m.transform = Transform { pivot, ..t };
                }
                let out = m.clone();
                self.save_project(&p)?;
                Ok(json!(out))
            }
            "model" => {
                let p = self.project()?;
                let id: String = need(args, "id")?;
                let (_, l) = self.loaded(&p, &id, progress)?;
                Ok(summary_json(&id, &l))
            }
            "mesh" => {
                let p = self.project()?;
                let id: String = need(args, "id")?;
                let (_, l) = self.loaded(&p, &id, progress)?;
                Ok(mesh_json(&l.model))
            }
            "element" => {
                let p = self.project()?;
                let id: String = need(args, "id")?;
                let index: usize = need(args, "index")?;
                let (entry, l) = self.loaded(&p, &id, progress)?;
                let m = &l.model;
                let e = m
                    .elements
                    .get(index)
                    .ok_or_else(|| Error::invalid("index", format!("no element {index}")))?;
                let mut path = Vec::new();
                let mut cur = e.spatial;
                while let Some(s) = cur {
                    path.push(
                        json!({ "ty": m.spatial[s].ty, "name": m.spatial[s].name, "index": s }),
                    );
                    cur = m.spatial[s].parent;
                    if path.len() > 16 {
                        break;
                    }
                }
                path.reverse();
                let mat = entry.transform.matrix();
                let wb = clash::world_aabb(&m.meshes[index], &mat);
                let place = m
                    .file
                    .get(e.id)
                    .and_then(|x| x.args.get(5))
                    .and_then(|v| v.as_ref())
                    .and_then(|r| m.placements.get(&r))
                    .map(|p| p.origin());
                Ok(json!({
                    "model": id,
                    "index": index,
                    "express_id": e.id,
                    "element": e,
                    "props": ifc::element_props(m, e.id),
                    "materials": ifc::materials(m, e.id),
                    "path": path,
                    "placement": place,
                    "world_bbox": if wb.is_empty() { Value::Null } else { json!(wb) },
                    "host": e.host.map(|h| json!({ "index": h, "name": m.elements[h as usize].name, "guid": m.elements[h as usize].guid })),
                }))
            }
            "align_georef" => {
                let id: String = need(args, "id")?;
                let rid: String = need(args, "reference")?;
                let mut p = self.project()?;
                let (e, l) = self.loaded(&p, &id, progress)?;
                let (_, r) = self.loaded(&p, &rid, progress)?;
                let (t, notes) =
                    georef_transform(&l.model, &r.model, e.transform.pivot).map_err(|m| {
                        Error::new("no_georef", m, json!({ "id": id, "reference": rid }))
                    })?;
                if let Some(m) = p.models.iter_mut().find(|m| m.id == id) {
                    m.transform = t;
                }
                self.save_project(&p)?;
                Ok(json!({ "transform": t, "notes": notes }))
            }
            "save_clash_test" => {
                let mut t: ClashTest = need(args, "test")?;
                if t.name.trim().is_empty() {
                    return Err(Error::required("name"));
                }
                if !(t.tolerance >= 0.0 && t.tolerance < 10.0)
                    || !(t.clearance >= 0.0 && t.clearance < 10.0)
                {
                    return Err(Error::invalid(
                        "tolerance",
                        "tolerance and clearance must be between 0 and 10 m",
                    ));
                }
                let mut p = self.project()?;
                if t.id.is_empty() {
                    t.id = new_guid()[..8].to_string();
                }
                match p.clash_tests.iter_mut().find(|x| x.id == t.id) {
                    Some(x) => {
                        let last = x.last.take();
                        *x = ClashTest { last, ..t.clone() };
                    }
                    None => p.clash_tests.push(t.clone()),
                }
                self.save_project(&p)?;
                Ok(json!(p.clash_tests.iter().find(|x| x.id == t.id)))
            }
            "delete_clash_test" => {
                let id: String = need(args, "id")?;
                let mut p = self.project()?;
                p.clash_tests.retain(|t| t.id != id);
                self.save_project(&p)?;
                Ok(json!({ "deleted": id }))
            }
            "run_clash" => {
                let id: String = need(args, "id")?;
                let mut p = self.project()?;
                let test = p
                    .clash_tests
                    .iter()
                    .find(|t| t.id == id)
                    .cloned()
                    .ok_or_else(|| {
                        Error::new(
                            "no_test",
                            format!("clash test {id} not found"),
                            json!({ "id": id }),
                        )
                    })?;
                let res = self.run_clash(&p, &test, progress)?;
                let t = p
                    .clash_tests
                    .iter_mut()
                    .find(|t| t.id == id)
                    .ok_or_else(|| Error::new("no_test", "clash test vanished", Value::Null))?;
                t.last = Some(res);
                let out = t.clone();
                self.save_project(&p)?;
                Ok(json!(out))
            }
            "clash_status" => {
                let tid: String = need(args, "test")?;
                let ids: Vec<String> = need(args, "clashes")?;
                let status: String = need(args, "status")?;
                if !STATUSES.contains(&status.as_str()) {
                    return Err(Error::invalid("status", format!("unknown status {status}")));
                }
                let mut p = self.project()?;
                let t = p
                    .clash_tests
                    .iter_mut()
                    .find(|t| t.id == tid)
                    .ok_or_else(|| {
                        Error::new(
                            "no_test",
                            format!("clash test {tid} not found"),
                            json!({ "id": tid }),
                        )
                    })?;
                let mut n = 0;
                if let Some(r) = t.last.as_mut() {
                    for c in r.clashes.iter_mut().filter(|c| ids.contains(&c.id)) {
                        c.status = status.clone();
                        n += 1;
                    }
                }
                self.save_project(&p)?;
                Ok(json!({ "updated": n }))
            }
            "compare" => {
                let p = self.project()?;
                let old: String = need(args, "old")?;
                let new: String = need(args, "new")?;
                let (_, a) = self.loaded(&p, &old, progress)?;
                let (_, b) = self.loaded(&p, &new, progress)?;
                let tol = tolerance(args)?;
                Ok(json!(crate::compare::diff_with(&a.model, &b.model, &tol)))
            }
            "export_compare" => {
                let p = self.project()?;
                let old: String = need(args, "old")?;
                let new: String = need(args, "new")?;
                let path = path_arg(args, "path")?;
                let only: Option<HashSet<String>> = arg(args, "guids")?;
                let (_, a) = self.loaded(&p, &old, progress)?;
                let (_, b) = self.loaded(&p, &new, progress)?;
                let tol = tolerance(args)?;
                let de = german(args)?;
                let d = crate::compare::diff_with(&a.model, &b.model, &tol);
                let t = crate::compare::table(&d, only.as_ref(), de);
                let path = sheet::with_extension(&path, "csv");
                sheet::write_new(&path, sheet::csv(&t, delimiter(de)).as_bytes())?;
                Ok(json!({ "path": path.display().to_string(), "rows": t.rows.len() }))
            }
            "quantities" => {
                let by = group_keys(args)?;
                let models = self.chosen(args, progress)?;
                Ok(json!(quantities::group(&sources(&models), &by)))
            }
            "rooms" => {
                let models = self.chosen(args, progress)?;
                Ok(json!(all_rooms(&models)))
            }
            "room_mesh" => {
                let p = self.project()?;
                let id: String = need(args, "id")?;
                let index: usize = need(args, "index")?;
                let (_, l) = self.loaded(&p, &id, progress)?;
                let node = l
                    .model
                    .spatial
                    .get(index)
                    .filter(|n| n.ty == "IFCSPACE")
                    .ok_or_else(|| Error::invalid("index", "not a room"))?;
                let (t, _) = ifc::space_mesh(&l.model, node.id);
                let pos: Vec<P3> = t.idx.iter().map(|i| t.pos[*i as usize]).collect();
                Ok(json!({ "pos": pos }))
            }
            "export_rooms" => {
                let path = path_arg(args, "path")?;
                let format: String = need(args, "format")?;
                let only: Option<HashSet<(String, usize)>> = arg(args, "only")?;
                let de = german(args)?;
                let models = self.chosen(args, progress)?;
                let names: HashMap<String, String> = models
                    .iter()
                    .map(|(e, _)| (e.id.clone(), e.name.clone()))
                    .collect();
                let mut list = all_rooms(&models).rooms;
                if let Some(only) = &only {
                    list.retain(|r| only.contains(&(r.model.clone(), r.index)));
                }
                let t = rooms::table(&list, &names, de);
                let bytes = match format.as_str() {
                    "csv" => sheet::csv(&t, delimiter(de)).into_bytes(),
                    "xlsx" => sheet::xlsx(&[t, rooms::storey_table(&list, de)])?,
                    _ => return Err(Error::invalid("format", format!("unknown format {format}"))),
                };
                let path = sheet::with_extension(&path, &format);
                sheet::write_new(&path, &bytes)?;
                Ok(json!({ "path": path.display().to_string(), "rows": list.len() }))
            }
            "quantity_props" => {
                let models = self.chosen(args, progress)?;
                let list: Vec<&Model> = models.iter().map(|(_, l)| &l.model).collect();
                Ok(json!(quantities::property_names(&list)))
            }
            "export_quantities" => {
                let by = group_keys(args)?;
                let path = path_arg(args, "path")?;
                let format: String = need(args, "format")?;
                let de = german(args)?;
                let models = self.chosen(args, progress)?;
                let src = sources(&models);
                let t = quantities::table(&quantities::group(&src, &by), &by, de);
                let rows = t.rows.len();
                let bytes = match format.as_str() {
                    "csv" => sheet::csv(&t, delimiter(de)).into_bytes(),
                    "xlsx" => sheet::xlsx(&[t, quantities::element_table(&src, de)])?,
                    _ => return Err(Error::invalid("format", format!("unknown format {format}"))),
                };
                let path = sheet::with_extension(&path, &format);
                sheet::write_new(&path, &bytes)?;
                Ok(json!({ "path": path.display().to_string(), "rows": rows }))
            }
            "issues" => Ok(json!(self.issues()?)),
            "save_issue" => {
                let mut i: Issue = need(args, "issue")?;
                if i.title.trim().is_empty() {
                    return Err(Error::required("title"));
                }
                let p = self.project()?;
                let author = if p.author.is_empty() {
                    "OpenBIM user".to_string()
                } else {
                    p.author.clone()
                };
                let mut all = self.issues()?;
                let now = iso(now_ms());
                if i.guid.is_empty() {
                    i.guid = new_guid();
                    i.creation_date = now.clone();
                    i.creation_author = author.clone();
                    if i.status.is_empty() {
                        i.status = "Open".into();
                    }
                    if i.topic_type.is_empty() {
                        i.topic_type = "Issue".into();
                    }
                    for v in i.viewpoints.iter_mut() {
                        if v.guid.is_empty() {
                            v.guid = new_guid();
                        }
                    }
                    all.push(i.clone());
                } else {
                    let ex = all.iter_mut().find(|x| x.guid == i.guid).ok_or_else(|| {
                        Error::new(
                            "no_issue",
                            format!("issue {} not found", i.guid),
                            json!({ "guid": i.guid }),
                        )
                    })?;
                    i.creation_date = ex.creation_date.clone();
                    i.creation_author = ex.creation_author.clone();
                    i.modified_date = Some(now);
                    i.modified_author = Some(author);
                    for v in i.viewpoints.iter_mut() {
                        if v.guid.is_empty() {
                            v.guid = new_guid();
                        }
                    }
                    *ex = i.clone();
                }
                self.save_issues(&all)?;
                Ok(json!(i))
            }
            "delete_issue" => {
                let guid: String = need(args, "guid")?;
                let mut all = self.issues()?;
                all.retain(|i| i.guid != guid);
                self.save_issues(&all)?;
                Ok(json!({ "deleted": guid }))
            }
            "add_comment" => {
                let guid: String = need(args, "guid")?;
                let text: String = need(args, "text")?;
                if text.trim().is_empty() {
                    return Err(Error::required("text"));
                }
                let p = self.project()?;
                let mut all = self.issues()?;
                let i = all.iter_mut().find(|x| x.guid == guid).ok_or_else(|| {
                    Error::new(
                        "no_issue",
                        format!("issue {guid} not found"),
                        json!({ "guid": guid }),
                    )
                })?;
                let c = Comment {
                    guid: new_guid(),
                    date: iso(now_ms()),
                    author: if p.author.is_empty() {
                        "OpenBIM user".into()
                    } else {
                        p.author
                    },
                    text: text.trim().to_string(),
                    viewpoint: arg(args, "viewpoint")?,
                    ..Default::default()
                };
                i.comments.push(c.clone());
                self.save_issues(&all)?;
                Ok(json!(c))
            }
            "save_snapshot" => {
                let data: String = need(args, "png")?;
                let raw = data.split(',').next_back().unwrap_or("");
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(raw)
                    .map_err(|e| Error::invalid("png", e.to_string()))?;
                if !bytes.starts_with(b"\x89PNG") {
                    return Err(Error::invalid("png", "not a PNG image"));
                }
                let name = format!("{}.png", new_guid());
                write_atomic(&self.snap_dir().join(&name), &bytes)?;
                Ok(json!({ "snapshot": name, "bytes": bytes.len() }))
            }
            "snapshot" => {
                let name: String = need(args, "name")?;
                if name.contains('/') || name.contains('\\') || name.contains("..") {
                    return Err(Error::invalid("name", "bad snapshot name"));
                }
                let p = self.snap_dir().join(&name);
                let b = std::fs::read(&p).map_err(|e| Error::io(&p, e))?;
                Ok(json!(format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(b)
                )))
            }
            "issue_from_clash" => {
                let tid: String = need(args, "test")?;
                let cid: String = need(args, "clash")?;
                let mut p = self.project()?;
                let author = if p.author.is_empty() {
                    "OpenBIM user".to_string()
                } else {
                    p.author.clone()
                };
                let files: Vec<String> = p
                    .models
                    .iter()
                    .map(|m| {
                        Path::new(&m.path)
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_default()
                    })
                    .collect();
                let t = p
                    .clash_tests
                    .iter_mut()
                    .find(|t| t.id == tid)
                    .ok_or_else(|| {
                        Error::new(
                            "no_test",
                            format!("clash test {tid} not found"),
                            json!({ "id": tid }),
                        )
                    })?;
                let tname = t.name.clone();
                let row = t
                    .last
                    .as_mut()
                    .and_then(|r| r.clashes.iter_mut().find(|c| c.id == cid))
                    .ok_or_else(|| {
                        Error::new(
                            "no_clash",
                            format!("clash {cid} not found"),
                            json!({ "id": cid }),
                        )
                    })?;
                if let Some(g) = &row.issue {
                    if self.issues()?.iter().any(|i| &i.guid == g) {
                        return Err(Error::new(
                            "exists",
                            "this clash already has an issue",
                            json!({ "guid": g }),
                        ));
                    }
                }
                let mut vp: Viewpoint = match arg::<Viewpoint>(args, "viewpoint")? {
                    Some(v) => v,
                    None => clash_viewpoint(row),
                };
                if vp.guid.is_empty() {
                    vp.guid = new_guid();
                }
                let kind = match row.kind {
                    Kind::Hard => "hard",
                    Kind::Clearance => "clearance",
                };
                let issue = Issue {
                    guid: new_guid(),
                    title: format!(
                        "{}: {} × {}",
                        tname,
                        if row.a.name.is_empty() {
                            &row.a.category
                        } else {
                            &row.a.name
                        },
                        if row.b.name.is_empty() {
                            &row.b.category
                        } else {
                            &row.b.name
                        }
                    ),
                    description: format!(
                        "{kind} clash {:.3} m at ({:.3}, {:.3}, {:.3}); storey {}; {} {} / {} {}",
                        row.value,
                        row.point[0],
                        row.point[1],
                        row.point[2],
                        row.storey,
                        row.a.category,
                        row.a.guid,
                        row.b.category,
                        row.b.guid
                    ),
                    topic_type: "Clash".into(),
                    status: "Open".into(),
                    priority: "Normal".into(),
                    labels: vec![row.a.category.clone(), row.b.category.clone()],
                    creation_date: iso(now_ms()),
                    creation_author: author,
                    viewpoints: vec![vp],
                    ifc_files: files,
                    clash: Some(cid.clone()),
                    ..Default::default()
                };
                row.issue = Some(issue.guid.clone());
                if row.status == "new" {
                    row.status = "active".into();
                }
                let mut all = self.issues()?;
                all.push(issue.clone());
                self.save_issues(&all)?;
                self.save_project(&p)?;
                Ok(json!(issue))
            }
            "bcf_export" => {
                let path = path_arg(args, "path")?;
                let version: String = arg(args, "version")?.unwrap_or_else(|| "2.1".into());
                let only: Option<Vec<String>> = arg(args, "guids")?;
                let p = self.project()?;
                let mut all = self.issues()?;
                if let Some(o) = only {
                    all.retain(|i| o.contains(&i.guid));
                }
                let sd = self.snap_dir();
                let n = bcf::export(
                    &all,
                    &version,
                    &p.name,
                    &|name| std::fs::read(sd.join(name)).ok(),
                    &path,
                )
                .map_err(|e| Error::new("bcf", e, json!({ "path": path.display().to_string() })))?;
                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                Ok(
                    json!({ "path": path.display().to_string(), "topics": n, "version": version, "bytes": size }),
                )
            }
            "bcf_import" => {
                let path = path_arg(args, "path")?;
                let sd = self.snap_dir();
                let mut store = |_: &str, png: &[u8]| -> Option<String> {
                    let name = format!("{}.png", new_guid());
                    write_atomic(&sd.join(&name), png).ok()?;
                    Some(name)
                };
                let (imported, rep) = bcf::import(&path, &mut store).map_err(|e| {
                    Error::new("bcf", e, json!({ "path": path.display().to_string() }))
                })?;
                let mut all = self.issues()?;
                let (mut added, mut updated) = (0, 0);
                for i in imported {
                    match all.iter_mut().find(|x| x.guid == i.guid) {
                        Some(x) => {
                            let clash = x.clash.clone();
                            *x = Issue { clash, ..i };
                            updated += 1;
                        }
                        None => {
                            all.push(i);
                            added += 1;
                        }
                    }
                }
                self.save_issues(&all)?;
                Ok(json!({ "added": added, "updated": updated, "report": rep }))
            }
            "report" => {
                let dir = path_arg(args, "dir")?;
                let compare: Option<(String, String)> =
                    match (arg::<String>(args, "old")?, arg::<String>(args, "new")?) {
                        (Some(a), Some(b)) => Some((a, b)),
                        _ => None,
                    };
                let lang: String = arg(args, "lang")?.unwrap_or_else(|| "en".into());
                let r = crate::report::build(self, compare, progress)?;
                let files = crate::report::write(&r, &dir, &lang)?;
                Ok(
                    json!({ "files": files, "models": r.models.len(), "clashes": r.clash_total, "issues": r.issues.len() }),
                )
            }
            "export_copy" => {
                let id: String = need(args, "id")?;
                let out = path_arg(args, "path")?;
                let p = self.project()?;
                let (e, l) = self.loaded(&p, &id, progress)?;
                if Path::new(&e.path) == out || canon(&out) == Path::new(&e.path) {
                    return Err(Error::new(
                        "same_file",
                        "the copy must not overwrite the source IFC file",
                        json!({ "path": out.display().to_string() }),
                    ));
                }
                let src = std::fs::read(&e.path).map_err(|x| Error::io(Path::new(&e.path), x))?;
                let (text, n) = crate::export::transformed_copy(&src, &l.model, &e.transform);
                write_atomic(&out, text.as_bytes())?;
                Ok(
                    json!({ "path": out.display().to_string(), "placements": n, "bytes": text.len() }),
                )
            }
            _ => Err(Error::new(
                "unknown_command",
                format!("unknown command {cmd}"),
                json!({ "cmd": cmd }),
            )),
        }
    }

    pub fn run_clash(
        &self,
        p: &Project,
        test: &ClashTest,
        progress: &dyn Fn(&str, f64),
    ) -> Result<RunResult> {
        let t0 = std::time::Instant::now();
        let all_ids: Vec<String> = p.models.iter().map(|m| m.id.clone()).collect();
        let sel = |s: &SetSpec| {
            if s.models.is_empty() {
                all_ids.clone()
            } else {
                s.models.clone()
            }
        };
        let (am, bm) = (sel(&test.a), sel(&test.b));
        let mut ids: Vec<String> = am.iter().chain(bm.iter()).cloned().collect();
        ids.sort();
        ids.dedup();
        let mut models: Vec<(ModelEntry, Arc<Loaded>)> = Vec::new();
        let mut missing = Vec::new();
        for id in &ids {
            match self.loaded(p, id, progress) {
                Ok(x) => models.push(x),
                Err(_) => missing.push(id.clone()),
            }
        }
        let cat_ok =
            |s: &SetSpec, c: &str| s.categories.is_empty() || s.categories.iter().any(|x| x == c);
        let mut items: Vec<Item> = Vec::new();
        let mats: Vec<Mat4> = models.iter().map(|(e, _)| e.transform.matrix()).collect();
        for (mi, (e, l)) in models.iter().enumerate() {
            let in_am = am.contains(&e.id);
            let in_bm = bm.contains(&e.id);
            for (i, el) in l.model.elements.iter().enumerate() {
                let mesh = &l.model.meshes[i];
                if mesh.idx.is_empty() {
                    continue;
                }
                let in_a = in_am && cat_ok(&test.a, &el.category);
                let in_b = in_bm && cat_ok(&test.b, &el.category);
                if !in_a && !in_b {
                    continue;
                }
                items.push(Item {
                    key: (mi, i as u32),
                    mesh,
                    m: mats[mi],
                    aabb: clash::world_aabb(mesh, &mats[mi]),
                    in_a,
                    in_b,
                });
            }
        }
        let skipped = std::sync::atomic::AtomicUsize::new(0);
        let skip = |a: &Item, b: &Item| {
            if a.key.0 == b.key.0 {
                let (x, y) = (a.key.1.min(b.key.1), a.key.1.max(b.key.1));
                if models[a.key.0].1.model.fills.contains(&(x, y)) {
                    skipped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return true;
                }
            }
            false
        };
        let settings = Settings {
            tolerance: test.tolerance,
            clearance: test.clearance,
        };
        let (hits, stats) = clash::run(&items, &settings, &skip, &|f| progress("clash", f));
        let prev: HashMap<String, ClashRow> = test
            .last
            .as_ref()
            .map(|r| {
                r.clashes
                    .iter()
                    .map(|c| (c.id.clone(), c.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let mut openings: HashMap<(usize, u32), Vec<Aabb>> = HashMap::new();
        for (mi, (_, l)) in models.iter().enumerate() {
            for (h, b) in &l.model.openings {
                let mut wb = Aabb::EMPTY;
                for c in b.corners() {
                    wb.add(mats[mi].apply(c));
                }
                openings.entry((mi, *h)).or_default().push(wb);
            }
        }
        let mut suppressed = 0;
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        let now = now_ms();
        let eref = |k: (usize, u32)| {
            let (e, l) = &models[k.0];
            let el = &l.model.elements[k.1 as usize];
            ERef {
                model: e.id.clone(),
                index: k.1,
                guid: el.guid.clone(),
                name: el.name.clone(),
                category: el.category.clone(),
            }
        };
        for h in hits {
            let in_opening = [h.a, h.b].iter().any(|k| {
                openings
                    .get(k)
                    .map(|v| v.iter().any(|o| o.contains(&h.region, 0.01)))
                    .unwrap_or(false)
            });
            if in_opening {
                suppressed += 1;
                continue;
            }
            let (a, b) = (eref(h.a), eref(h.b));
            let id = clash_id(&a.guid, &b.guid);
            if !seen.insert(id.clone()) {
                continue;
            }
            let (ma, el) = (
                &models[h.a.0].1.model,
                &models[h.a.0].1.model.elements[h.a.1 as usize],
            );
            let storey = el
                .storey
                .map(|s| ma.spatial[s].name.clone())
                .unwrap_or_default();
            let old = prev.get(&id);
            let status = match old.map(|o| o.status.as_str()) {
                None => "new".to_string(),
                Some("resolved") => "active".to_string(),
                Some(s) => s.to_string(),
            };
            rows.push(ClashRow {
                group: format!("{} × {}", a.category, b.category),
                id,
                kind: h.kind,
                value: h.value,
                point: h.point,
                region: h.region,
                contained: h.contained,
                a,
                b,
                status,
                storey,
                issue: old.and_then(|o| o.issue.clone()),
                first_seen: old.map(|o| o.first_seen).unwrap_or(now),
            });
        }
        for (id, o) in prev {
            if !seen.contains(&id) && o.status != "resolved" {
                rows.push(ClashRow {
                    status: "resolved".into(),
                    ..o
                });
            }
        }
        rows.sort_by(|x, y| {
            x.group.cmp(&y.group).then(
                y.value
                    .partial_cmp(&x.value)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
        });
        Ok(RunResult {
            at: now,
            ms: t0.elapsed().as_secs_f64() * 1000.0,
            stats,
            clashes: rows,
            suppressed_openings: suppressed,
            skipped_hosted: skipped.into_inner(),
            missing_models: missing,
        })
    }
}

fn sources(models: &[(ModelEntry, Arc<Loaded>)]) -> Vec<quantities::Source<'_>> {
    models
        .iter()
        .map(|(e, l)| quantities::Source {
            id: &e.id,
            name: &e.name,
            discipline: &e.discipline,
            model: &l.model,
            values: l.quantities(),
        })
        .collect()
}

fn all_rooms(models: &[(ModelEntry, Arc<Loaded>)]) -> rooms::Rooms {
    let list: Vec<(&str, &[Room])> = models
        .iter()
        .map(|(e, l)| (e.id.as_str(), l.rooms()))
        .collect();
    rooms::collect(&list)
}

fn group_keys(args: &Value) -> Result<Vec<quantities::Key>> {
    let by: Vec<quantities::Key> = need(args, "by")?;
    if by.is_empty() || by.len() > 3 {
        return Err(Error::invalid("by", "one to three groupings are needed"));
    }
    Ok(by)
}

fn tolerance(args: &Value) -> Result<crate::compare::Tolerance> {
    let t: crate::compare::Tolerance = arg(args, "tolerance")?.unwrap_or_default();
    if !(t.length >= 0.0 && t.length <= 1.0) || !(t.number >= 0.0 && t.number <= 1.0) {
        return Err(Error::invalid(
            "tolerance",
            "tolerances must be between 0 and 1",
        ));
    }
    Ok(t)
}

fn german(args: &Value) -> Result<bool> {
    Ok(arg::<String>(args, "lang")?.is_some_and(|l| l == "de"))
}

fn delimiter(de: bool) -> char {
    if de {
        ';'
    } else {
        ','
    }
}

fn canon(p: &Path) -> PathBuf {
    match std::fs::canonicalize(p) {
        Ok(c) => {
            let s = c.display().to_string();
            match s.strip_prefix(r"\\?\") {
                Some(r) if !r.starts_with("UNC\\") => PathBuf::from(r),
                _ => c,
            }
        }
        Err(_) => p.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_796_904_000_000), "2026-12-10T12:00:00Z");
    }

    #[test]
    fn guids_are_v4_and_unique() {
        let a = new_guid();
        let b = new_guid();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
    }
}
