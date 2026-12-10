use crate::align::{self, TransformSpec};
use crate::analysis::{analyze, AnalyzeOpts, Flags, Report};
use crate::boolean::{boolean, Op};
use crate::bvh::Bvh;
use crate::error::{Error, Result};
use crate::geom::*;
use crate::io::{self, ExportOpts, Format, Limits, Warning};
use crate::measure;
use crate::mesh::Mesh;
use crate::prim;
use crate::printability::{self, PrintOpts};
use crate::remesh::{remesh, taubin, RemeshOpts};
use crate::repair::{self, AutoOpts, Change};
use crate::simplify::{simplify, SimplifyOpts};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNDO_DEPTH: usize = 30;
const UNDO_BYTES: usize = 768 << 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistItem {
    pub label: String,
    pub change: Change,
    pub at: u64,
    pub ms: f64,
}

struct Snap {
    mesh: Mesh,
    label: String,
}

pub struct Object {
    pub id: u32,
    pub name: String,
    pub source: Option<String>,
    pub format: Option<String>,
    pub unit: String,
    pub visible: bool,
    pub mesh: Mesh,
    pub warnings: Vec<Warning>,
    pub rev: u64,
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    history: Vec<HistItem>,
    analysis: Option<(u64, Report, Flags)>,
    overlays: HashMap<String, (u64, Vec<u32>)>,
    bvh: Option<(u64, Arc<Bvh>)>,
}

fn mesh_bytes(m: &Mesh) -> usize {
    m.v.len() * 24 + m.f.len() * 16
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Object {
    fn new(id: u32, name: String, mesh: Mesh, unit: String) -> Object {
        Object {
            id,
            name,
            source: None,
            format: None,
            unit,
            visible: true,
            mesh,
            warnings: vec![],
            rev: 1,
            undo: vec![],
            redo: vec![],
            history: vec![],
            analysis: None,
            overlays: HashMap::new(),
            bvh: None,
        }
    }

    fn unit_mm(&self) -> f64 {
        io::unit_mm(&self.unit).unwrap_or(1.0)
    }

    fn edit<T>(&mut self, label: &str, f: impl FnOnce(&mut Mesh) -> (Change, T)) -> (Change, T) {
        let before = self.mesh.clone();
        let t0 = Instant::now();
        let (c, extra) = f(&mut self.mesh);
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let changed = c.changed() || self.mesh.v != before.v || self.mesh.f != before.f;
        if changed {
            self.undo.push(Snap {
                mesh: before,
                label: label.into(),
            });
            self.redo.clear();
            let mut total: usize = self.undo.iter().map(|s| mesh_bytes(&s.mesh)).sum();
            while self.undo.len() > UNDO_DEPTH || (total > UNDO_BYTES && self.undo.len() > 1) {
                total -= mesh_bytes(&self.undo[0].mesh);
                self.undo.remove(0);
            }
            self.rev += 1;
        }
        self.history.push(HistItem {
            label: label.into(),
            change: c.clone(),
            at: now_ms(),
            ms,
        });
        if self.history.len() > 200 {
            self.history.remove(0);
        }
        (c, extra)
    }

    fn bvh(&mut self) -> Arc<Bvh> {
        if let Some((r, b)) = &self.bvh {
            if *r == self.rev {
                return b.clone();
            }
        }
        let b = Arc::new(Bvh::build(&self.mesh));
        self.bvh = Some((self.rev, b.clone()));
        b
    }

    fn analysis(&mut self, o: &AnalyzeOpts) -> (&Report, &Flags) {
        let fresh = matches!(&self.analysis, Some((r, _, _)) if *r == self.rev);
        if !fresh {
            let (rep, flags) = analyze(&self.mesh, o);
            self.analysis = Some((self.rev, rep, flags));
        }
        let (_, r, f) = self.analysis.as_ref().unwrap();
        (r, f)
    }

    fn summary(&self) -> Value {
        let b = self.mesh.bbox();
        json!({
            "id": self.id,
            "name": self.name,
            "source": self.source,
            "format": self.format,
            "unit": self.unit,
            "visible": self.visible,
            "vertices": self.mesh.nv(),
            "faces": self.mesh.nf(),
            "bbox": crate::analysis::box_info(&b),
            "parts": self.mesh.parts,
            "mtllibs": self.mesh.mtllibs,
            "rev": self.rev,
            "can_undo": self.undo.last().map(|s| s.label.clone()),
            "can_redo": self.redo.last().map(|s| s.label.clone()),
            "warnings": self.warnings,
            "analyzed": matches!(&self.analysis, Some((r, _, _)) if *r == self.rev),
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub print: PrintOpts,
    pub weld_tolerance: f64,
    pub default_unit: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            print: PrintOpts::default(),
            weld_tolerance: 1e-6,
            default_unit: "millimeter".into(),
        }
    }
}

#[derive(Default)]
struct Workspace {
    objects: Vec<Object>,
    next: u32,
}

impl Workspace {
    fn get(&mut self, id: u32) -> Result<&mut Object> {
        self.objects.iter_mut().find(|o| o.id == id).ok_or_else(|| {
            Error::new("no_object", format!("No object with id {id}")).with("id", id)
        })
    }
    fn add(&mut self, name: String, mesh: Mesh, unit: String) -> &mut Object {
        self.next += 1;
        let o = Object::new(self.next, name, mesh, unit);
        self.objects.push(o);
        self.objects.last_mut().unwrap()
    }
}

#[derive(Clone)]
pub struct Host {
    ws: Arc<Mutex<Workspace>>,
    pub data: PathBuf,
    pub limits: Limits,
}

fn arg<T: for<'de> Deserialize<'de>>(a: &Value, k: &str) -> Result<T> {
    let v = a.get(k).cloned().unwrap_or(Value::Null);
    serde_json::from_value(v)
        .map_err(|e| Error::new("bad_args", format!("argument '{k}': {e}")).with("arg", k))
}

fn opt<T: for<'de> Deserialize<'de>>(a: &Value, k: &str) -> Result<Option<T>> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::new("bad_args", format!("argument '{k}': {e}")).with("arg", k)),
    }
}

pub type Progress<'a> = &'a dyn Fn(&str, f64);

pub const OVERLAYS: [&str; 10] = [
    "boundary",
    "nonmanifold",
    "inconsistent",
    "nm_vertices",
    "degenerate",
    "duplicate",
    "intersecting",
    "thin",
    "inward",
    "overhang",
];

impl Host {
    pub fn new(data: PathBuf) -> Host {
        Host {
            ws: Arc::new(Mutex::new(Workspace::default())),
            data,
            limits: Limits::default(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Workspace> {
        self.ws.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn settings(&self) -> Settings {
        std::fs::read(self.data.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_settings(&self, s: &Settings) -> Result<()> {
        std::fs::create_dir_all(&self.data)?;
        let tmp = self.data.join("settings.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(s).unwrap_or_default())?;
        std::fs::rename(&tmp, self.data.join("settings.json"))?;
        Ok(())
    }

    pub fn dispatch(&self, cmd: &str, a: &Value, progress: Progress) -> Result<Value> {
        let a = if a.is_null() { &json!({}) } else { a };
        match cmd {
            "info" => Ok(json!({
                "version": VERSION,
                "data": self.data.display().to_string(),
                "formats": ["stl", "obj", "ply", "3mf"],
                "units": io::UNITS,
                "overlays": OVERLAYS,
                "limits": { "max_file_bytes": self.limits.max_file_bytes, "max_triangles": self.limits.max_triangles },
                "os": std::env::consts::OS,
                "boolean_engine": "boolmesh 0.2 (MPL-2.0)",
            })),
            "settings" => Ok(serde_json::to_value(self.settings()).unwrap_or_default()),
            "save_settings" => {
                let mut s = self.settings();
                if let Some(p) = opt::<PrintOpts>(a, "print")? {
                    if p.min_wall_mm < 0.0
                        || p.min_feature_mm < 0.0
                        || !(0.0..=90.0).contains(&p.overhang_deg)
                        || p.build_mm.iter().any(|x| *x <= 0.0)
                    {
                        return Err(Error::new("bad_args", "Thresholds out of range"));
                    }
                    s.print = p;
                }
                if let Some(t) = opt::<f64>(a, "weld_tolerance")? {
                    if !(t >= 0.0 && t.is_finite()) {
                        return Err(Error::new(
                            "bad_args",
                            "Weld tolerance must be zero or positive",
                        ));
                    }
                    s.weld_tolerance = t;
                }
                if let Some(u) = opt::<String>(a, "default_unit")? {
                    if io::unit_mm(&u).is_none() {
                        return Err(Error::new("bad_unit", "Unknown unit").with("unit", u));
                    }
                    s.default_unit = u;
                }
                self.save_settings(&s)?;
                Ok(serde_json::to_value(s).unwrap_or_default())
            }
            "objects" => Ok(Value::Array(
                self.lock().objects.iter().map(|o| o.summary()).collect(),
            )),
            "object" => {
                let id: u32 = arg(a, "id")?;
                let mut w = self.lock();
                let o = w.get(id)?;
                let mut s = o.summary();
                s["history"] = serde_json::to_value(&o.history).unwrap_or_default();
                Ok(s)
            }
            "open" => {
                let path: PathBuf = arg(a, "path")?;
                progress("read", 0.0);
                let t0 = Instant::now();
                let (format, items) = io::import_file(&path, &self.limits)?;
                let ms = t0.elapsed().as_secs_f64() * 1e3;
                progress("read", 1.0);
                let unit_arg: Option<String> = opt(a, "unit")?;
                let default_unit = self.settings().default_unit;
                let mut w = self.lock();
                let mut out = vec![];
                for it in items {
                    let unit = unit_arg
                        .clone()
                        .or(it.unit.clone())
                        .unwrap_or_else(|| default_unit.clone());
                    let o = w.add(it.name, it.mesh, unit);
                    o.source = Some(path.display().to_string());
                    o.format = Some(format.name().into());
                    o.warnings = it.warnings;
                    out.push(o.summary());
                }
                Ok(json!({ "objects": out, "ms": ms }))
            }
            "add_primitive" => {
                let kind: String = arg(a, "kind")?;
                let size: f64 = opt(a, "size")?.unwrap_or(20.0);
                if !(size > 0.0 && size.is_finite()) {
                    return Err(Error::new("bad_args", "Size must be positive"));
                }
                let r = size / 2.0;
                let m = match kind.as_str() {
                    "cube" => prim::cube([-r, -r, 0.0], size),
                    "sphere" => prim::icosphere([0.0, 0.0, r], r, 4),
                    "cylinder" => prim::cylinder([0.0; 3], r, size, 64),
                    "torus" => {
                        let mut t = prim::torus(r * 0.7, r * 0.3, 96, 48);
                        t.transform(&translation([0.0, 0.0, r * 0.3]));
                        t
                    }
                    _ => return Err(Error::new("bad_args", "Unknown primitive").with("kind", kind)),
                };
                let unit = self.settings().default_unit;
                let mut w = self.lock();
                let o = w.add(kind.clone(), m, unit);
                Ok(o.summary())
            }
            "remove" => {
                let id: u32 = arg(a, "id")?;
                let mut w = self.lock();
                w.get(id)?;
                w.objects.retain(|o| o.id != id);
                Ok(json!({ "removed": id }))
            }
            "rename" | "set_unit" | "set_visible" => {
                let id: u32 = arg(a, "id")?;
                let mut w = self.lock();
                let o = w.get(id)?;
                match cmd {
                    "rename" => {
                        let n: String = arg(a, "name")?;
                        let n = n.trim().to_string();
                        if n.is_empty() || n.chars().count() > 200 {
                            return Err(Error::new("bad_name", "Name must be 1 to 200 characters"));
                        }
                        o.name = n;
                    }
                    "set_unit" => {
                        let u: String = arg(a, "unit")?;
                        if io::unit_mm(&u).is_none() {
                            return Err(Error::new("bad_unit", "Unknown unit").with("unit", u));
                        }
                        o.unit = u;
                    }
                    _ => o.visible = arg(a, "visible")?,
                }
                Ok(o.summary())
            }
            "duplicate" => {
                let id: u32 = arg(a, "id")?;
                let mut w = self.lock();
                let o = w.get(id)?;
                let (m, n, u) = (o.mesh.clone(), o.name.clone(), o.unit.clone());
                let c = w.add(format!("{n} (2)"), m, u);
                Ok(c.summary())
            }
            "analyze" => {
                let id: u32 = arg(a, "id")?;
                let mut opts: AnalyzeOpts = opt(a, "options")?.unwrap_or_default();
                let s = self.settings();
                let mut w = self.lock();
                let o = w.get(id)?;
                if a.get("options").and_then(|x| x.get("min_wall")).is_none() {
                    opts.min_wall = s.print.min_wall_mm / o.unit_mm();
                }
                progress("analyze", 0.0);
                o.analysis = None;
                let (r, _) = o.analysis(&opts);
                let r = serde_json::to_value(r).unwrap_or_default();
                progress("analyze", 1.0);
                Ok(json!({ "report": r, "unit": o.unit, "rev": o.rev }))
            }
            "repair" => {
                let id: u32 = arg(a, "id")?;
                let op: String = arg(a, "op")?;
                let p = a.get("params").cloned().unwrap_or(json!({}));
                let st = self.settings();
                let mut w = self.lock();
                let o = w.get(id)?;
                let diag = o.mesh.bbox().diag();
                let (c, steps) = o.edit(&op, |m| match op.as_str() {
                    "weld" => (
                        repair::weld(
                            m,
                            p.get("tolerance")
                                .and_then(Value::as_f64)
                                .unwrap_or(st.weld_tolerance),
                        ),
                        vec![],
                    ),
                    "remove_degenerate" => (repair::remove_degenerate(m, 1e-12), vec![]),
                    "remove_duplicates" => (repair::remove_duplicates(m), vec![]),
                    "unify_winding" => (repair::unify_winding(m), vec![]),
                    "orient_outward" => (repair::orient_outward(m), vec![]),
                    "fill_holes" => (
                        repair::fill_holes(
                            m,
                            p.get("max_edges").and_then(Value::as_u64).unwrap_or(1000) as usize,
                        ),
                        vec![],
                    ),
                    "remove_small_shells" => (
                        repair::remove_small_shells(
                            m,
                            p.get("max_faces").and_then(Value::as_u64).unwrap_or(20) as usize,
                            p.get("keep_largest_only")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                        ),
                        vec![],
                    ),
                    "make_manifold" => (repair::make_manifold(m), vec![]),
                    "recompute_normals" => {
                        let mut c = Change::start("recompute_normals", m);
                        m.normals = Some(m.vertex_normals());
                        c.moved_vertices = 0;
                        c.notes.push("normals_recomputed".into());
                        (c.finish(m), vec![])
                    }
                    "auto" => {
                        let mut ao: AutoOpts =
                            serde_json::from_value(p.clone()).unwrap_or_default();
                        if p.get("weld_tolerance").is_none() {
                            ao.weld_tolerance = st.weld_tolerance.max(1e-9 * diag);
                        }
                        repair::auto_repair(m, &ao)
                    }
                    _ => {
                        let mut c = Change::start(&op, m);
                        c.notes.push("unknown_operation".into());
                        (c.finish(m), vec![])
                    }
                });
                if c.notes.iter().any(|n| n == "unknown_operation") {
                    return Err(Error::new("bad_args", "Unknown repair operation").with("op", op));
                }
                Ok(json!({ "change": c, "steps": steps, "object": o.summary() }))
            }
            "simplify" => {
                let id: u32 = arg(a, "id")?;
                let mut w = self.lock();
                let o = w.get(id)?;
                let ratio: Option<f64> = opt(a, "ratio")?;
                let target: usize = match (opt::<usize>(a, "target_faces")?, ratio) {
                    (Some(t), _) => t,
                    (None, Some(r)) if r > 0.0 && r <= 1.0 => (o.mesh.nf() as f64 * r) as usize,
                    _ => 0,
                };
                let max_error: f64 = opt(a, "max_error")?.unwrap_or(0.0);
                if target == 0 && max_error <= 0.0 {
                    return Err(Error::new(
                        "bad_args",
                        "Give a target face count, a ratio or a maximum error",
                    ));
                }
                let (c, err) = o.edit("simplify", |m| {
                    simplify(
                        m,
                        SimplifyOpts {
                            target_faces: target,
                            max_error,
                        },
                    )
                });
                Ok(json!({ "change": c, "max_error": err, "object": o.summary() }))
            }
            "remesh" => {
                let id: u32 = arg(a, "id")?;
                let l: f64 = arg(a, "edge_length")?;
                let it: u32 = opt(a, "iterations")?.unwrap_or(5);
                let fa: f64 = opt(a, "feature_angle")?.unwrap_or(45.0);
                let mut w = self.lock();
                let o = w.get(id)?;
                let diag = o.mesh.bbox().diag();
                if l.is_nan()
                    || l <= 0.0
                    || (o.mesh.area() / (l * l * 0.433)) > 20_000_000.0
                    || l > diag
                {
                    return Err(Error::new(
                        "bad_edge_length",
                        "Edge length is out of range for this mesh",
                    )
                    .with("min", (o.mesh.area() / (0.433 * 20_000_000.0)).sqrt()));
                }
                let (c, _) = o.edit("remesh", |m| {
                    (
                        remesh(
                            m,
                            RemeshOpts {
                                edge_length: l,
                                iterations: it.clamp(1, 20),
                                feature_angle_deg: fa,
                            },
                        ),
                        (),
                    )
                });
                Ok(json!({ "change": c, "object": o.summary() }))
            }
            "smooth" => {
                let id: u32 = arg(a, "id")?;
                let it: u32 = opt(a, "iterations")?.unwrap_or(10);
                let lambda: f64 = opt(a, "lambda")?.unwrap_or(0.5);
                let mu: f64 = opt(a, "mu")?.unwrap_or(-0.53);
                let kb: bool = opt(a, "keep_boundary")?.unwrap_or(true);
                let mut w = self.lock();
                let o = w.get(id)?;
                let (c, _) = o.edit("smooth", |m| (taubin(m, it.min(500), lambda, mu, kb), ()));
                Ok(json!({ "change": c, "object": o.summary() }))
            }
            "transform" | "place_on_bed" | "center" | "face_to_bed" => {
                let id: u32 = arg(a, "id")?;
                let mut w = self.lock();
                let o = w.get(id)?;
                let face: Option<usize> = opt(a, "face")?;
                let at: [f64; 2] = opt(a, "at")?.unwrap_or([0.0, 0.0]);
                let spec: TransformSpec = serde_json::from_value(a.clone()).unwrap_or_default();
                if cmd == "transform"
                    && spec
                        .scale
                        .map(|s| s.iter().any(|x| *x == 0.0 || !x.is_finite()))
                        .unwrap_or(false)
                {
                    return Err(Error::new("bad_args", "Scale factors must be non-zero"));
                }
                if cmd == "face_to_bed" && face.map(|f| f >= o.mesh.nf()).unwrap_or(true) {
                    return Err(Error::new("bad_args", "Pick a face first"));
                }
                let (c, mt) = o.edit(cmd, |m| {
                    let mut c = Change::start(cmd, m);
                    let mt = match cmd {
                        "transform" => {
                            let mt = align::transform_matrix(m, &spec);
                            m.transform(&mt);
                            mt
                        }
                        "place_on_bed" => translation(align::place_on_bed(m)),
                        "center" => translation(align::center_xy(m, at)),
                        _ => align::face_to_bed(m, face.unwrap_or(0)).unwrap_or_else(identity),
                    };
                    c.moved_vertices = if mt == identity() { 0 } else { m.nv() };
                    (c.finish(m), mt)
                });
                Ok(json!({ "change": c, "matrix": mt, "object": o.summary() }))
            }
            "icp" => {
                let s: u32 = arg(a, "source")?;
                let t: u32 = arg(a, "target")?;
                if s == t {
                    return Err(Error::new("bad_args", "Source and target must differ"));
                }
                let it: u32 = opt(a, "iterations")?.unwrap_or(50);
                let samples: usize = opt(a, "samples")?.unwrap_or(5000);
                let init: bool = opt(a, "init_centroid")?.unwrap_or(true);
                let mut w = self.lock();
                let dst = w.get(t)?.mesh.clone();
                let o = w.get(s)?;
                let r = align::icp(
                    &o.mesh,
                    &dst,
                    it.clamp(1, 500),
                    samples.clamp(10, 200_000),
                    init,
                )
                .ok_or_else(|| {
                    Error::new(
                        "icp_failed",
                        "ICP needs vertices in the source and faces in the target",
                    )
                })?;
                let mt = r.matrix;
                let (c, _) = o.edit("icp", |m| {
                    let mut c = Change::start("icp", m);
                    m.transform(&mt);
                    c.moved_vertices = m.nv();
                    (c.finish(m), ())
                });
                Ok(json!({ "result": r, "change": c, "object": o.summary() }))
            }
            "boolean" => {
                let ia: u32 = arg(a, "a")?;
                let ib: u32 = arg(a, "b")?;
                let op: String = arg(a, "op")?;
                let opv = Op::parse(&op).ok_or_else(|| {
                    Error::new("bad_args", "Unknown boolean operation").with("op", op.clone())
                })?;
                let mut w = self.lock();
                let (ma, na, ua) = {
                    let o = w.get(ia)?;
                    (o.mesh.clone(), o.name.clone(), o.unit.clone())
                };
                let (mb, nb, ub) = {
                    let o = w.get(ib)?;
                    (o.mesh.clone(), o.name.clone(), o.unit.clone())
                };
                let mut mb = mb;
                let f = io::unit_mm(&ub).unwrap_or(1.0) / io::unit_mm(&ua).unwrap_or(1.0);
                if (f - 1.0).abs() > 1e-15 {
                    mb.transform(&scaling([f; 3]));
                }
                let t0 = Instant::now();
                let m = boolean(&ma, &mb, opv)?;
                let ms = t0.elapsed().as_secs_f64() * 1e3;
                let o = w.add(format!("{na} {op} {nb}"), m, ua);
                o.history.push(HistItem {
                    label: format!("boolean_{op}"),
                    change: Change::default(),
                    at: now_ms(),
                    ms,
                });
                Ok(json!({ "object": o.summary(), "ms": ms }))
            }
            "pick" => {
                let origin: V3 = arg(a, "origin")?;
                let dir: V3 = arg(a, "dir")?;
                let only: Option<u32> = opt(a, "id")?;
                let mut w = self.lock();
                let mut best: Option<(u32, measure::Pick)> = None;
                for o in w.objects.iter_mut() {
                    if !o.visible || only.map(|x| x != o.id).unwrap_or(false) {
                        continue;
                    }
                    let b = o.bvh();
                    if let Some(p) = measure::pick(&o.mesh, &b, origin, dir) {
                        if best
                            .as_ref()
                            .map(|x| p.distance < x.1.distance)
                            .unwrap_or(true)
                        {
                            best = Some((o.id, p));
                        }
                    }
                }
                Ok(match best {
                    Some((id, p)) => json!({ "id": id, "hit": p }),
                    None => Value::Null,
                })
            }
            "thickness" => {
                let id: u32 = arg(a, "id")?;
                let face: usize = arg(a, "face")?;
                let point: V3 = arg(a, "point")?;
                let mut w = self.lock();
                let o = w.get(id)?;
                if face >= o.mesh.nf() {
                    return Err(Error::new("bad_args", "Face out of range"));
                }
                let sign = if o.mesh.signed_volume() < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                let b = o.bvh();
                Ok(
                    serde_json::to_value(measure::thickness_at(&o.mesh, &b, point, face, sign))
                        .unwrap_or_default(),
                )
            }
            "section" => {
                let id: u32 = arg(a, "id")?;
                let origin: V3 = arg(a, "origin")?;
                let normal: V3 = arg(a, "normal")?;
                if len(normal) == 0.0 {
                    return Err(Error::new("bad_args", "Plane normal must not be zero"));
                }
                let mut w = self.lock();
                let o = w.get(id)?;
                Ok(
                    serde_json::to_value(measure::section(&o.mesh, origin, normal))
                        .unwrap_or_default(),
                )
            }
            "overhang" => {
                let id: u32 = arg(a, "id")?;
                let angle: f64 = opt(a, "angle")?.unwrap_or(45.0);
                let mut w = self.lock();
                let o = w.get(id)?;
                let (r, faces) = measure::overhang(&o.mesh, angle);
                o.overlays.insert("overhang".into(), (o.rev, faces));
                Ok(serde_json::to_value(r).unwrap_or_default())
            }
            "printability" => {
                let id: u32 = arg(a, "id")?;
                let p: PrintOpts = opt(a, "options")?.unwrap_or_else(|| self.settings().print);
                let mut w = self.lock();
                let o = w.get(id)?;
                let (rep, report, flags, ov) = printability::check(&o.mesh, o.unit_mm(), &p);
                o.overlays.insert("overhang".into(), (o.rev, ov));
                o.analysis = Some((o.rev, report, flags));
                Ok(json!({ "report": rep, "options": p }))
            }
            "export" => {
                let ids: Vec<u32> = arg(a, "ids")?;
                let path: PathBuf = arg(a, "path")?;
                let format = match opt::<String>(a, "format")? {
                    Some(f) => Format::parse(&f)
                        .ok_or_else(|| Error::new("unknown_format", "Unknown export format"))?,
                    None => Format::from_path(&path)
                        .ok_or_else(|| Error::new("unknown_format", "Unknown file extension"))?,
                };
                let ascii: bool = opt(a, "ascii")?.unwrap_or(false);
                let mut w = self.lock();
                let mut list = vec![];
                for id in &ids {
                    w.get(*id)?;
                }
                let unit: String = match opt::<String>(a, "unit")? {
                    Some(u) => u,
                    None => w
                        .objects
                        .iter()
                        .find(|o| Some(&o.id) == ids.first())
                        .map(|o| o.unit.clone())
                        .unwrap_or_else(|| "millimeter".into()),
                };
                let target_mm = io::unit_mm(&unit).ok_or_else(|| {
                    Error::new("bad_unit", "Unknown unit").with("unit", unit.clone())
                })?;
                for id in &ids {
                    let o = w.objects.iter().find(|o| o.id == *id).unwrap();
                    list.push((o.name.as_str(), &o.mesh, o.unit_mm() / target_mm));
                }
                let bytes = io::export_bytes(
                    &list,
                    format,
                    &ExportOpts {
                        ascii,
                        unit: Some(unit.clone()),
                    },
                )?;
                write_atomic(&path, &bytes)?;
                Ok(
                    json!({ "path": path.display().to_string(), "bytes": bytes.len(), "format": format.name(), "unit": unit }),
                )
            }
            "undo" | "redo" => {
                let id: u32 = arg(a, "id")?;
                let mut w = self.lock();
                let o = w.get(id)?;
                let (from, to) = if cmd == "undo" {
                    (&mut o.undo, &mut o.redo)
                } else {
                    (&mut o.redo, &mut o.undo)
                };
                let Some(s) = from.pop() else {
                    return Err(Error::new("nothing_to_undo", "Nothing to undo or redo"));
                };
                let cur = std::mem::replace(&mut o.mesh, s.mesh);
                to.push(Snap {
                    mesh: cur,
                    label: s.label.clone(),
                });
                o.rev += 1;
                Ok(json!({ "label": s.label, "object": o.summary() }))
            }
            _ => Err(
                Error::new("unknown_command", format!("Unknown command '{cmd}'")).with("cmd", cmd),
            ),
        }
    }

    pub fn binary(&self, cmd: &str, a: &Value) -> Result<Vec<u8>> {
        let id: u32 = arg(a, "id")?;
        let mut w = self.lock();
        let o = w.get(id)?;
        match cmd {
            "mesh_buffer" => Ok(mesh_buffer(&o.mesh, o.rev)),
            "overlay" => {
                let kind: String = arg(a, "kind")?;
                let rev = o.rev;
                let (edges, data): (bool, Vec<u32>) = match kind.as_str() {
                    "overhang" => (
                        false,
                        o.overlays
                            .get("overhang")
                            .filter(|x| x.0 == rev)
                            .map(|x| x.1.clone())
                            .unwrap_or_default(),
                    ),
                    k if OVERLAYS.contains(&k) => {
                        let (_, f) = o.analysis(&AnalyzeOpts::default());
                        match k {
                            "boundary" => (true, f.boundary.iter().flatten().copied().collect()),
                            "nonmanifold" => {
                                (true, f.nonmanifold.iter().flatten().copied().collect())
                            }
                            "inconsistent" => {
                                (true, f.inconsistent.iter().flatten().copied().collect())
                            }
                            "nm_vertices" => (false, f.nm_vertices.clone()),
                            "degenerate" => (false, f.degenerate.clone()),
                            "duplicate" => (false, f.duplicate.clone()),
                            "intersecting" => (false, f.intersecting.clone()),
                            "thin" => (false, f.thin.clone()),
                            _ => (false, f.inward.clone()),
                        }
                    }
                    _ => return Err(Error::new("bad_args", "Unknown overlay").with("kind", kind)),
                };
                let mut out = Vec::with_capacity(16 + data.len() * 4);
                out.extend_from_slice(b"OMOV");
                out.extend_from_slice(&(edges as u32).to_le_bytes());
                out.extend_from_slice(&(data.len() as u32).to_le_bytes());
                out.extend_from_slice(&(rev as u32).to_le_bytes());
                for x in data {
                    out.extend_from_slice(&x.to_le_bytes());
                }
                Ok(out)
            }
            _ => Err(
                Error::new("unknown_command", format!("Unknown command '{cmd}'")).with("cmd", cmd),
            ),
        }
    }

    pub fn add_mesh(&self, name: &str, m: Mesh, unit: &str) -> u32 {
        self.lock().add(name.into(), m, unit.into()).id
    }
}

pub fn mesh_buffer(m: &Mesh, rev: u64) -> Vec<u8> {
    let b = m.bbox();
    let origin = if b.is_empty() { [0.0; 3] } else { b.center() };
    let mut out = Vec::with_capacity(48 + m.nv() * 12 + m.nf() * 12);
    out.extend_from_slice(b"OM3D");
    for x in [1u32, m.nv() as u32, m.nf() as u32, rev as u32, 0] {
        out.extend_from_slice(&x.to_le_bytes());
    }
    for x in origin {
        out.extend_from_slice(&x.to_le_bytes());
    }
    for p in &m.v {
        for i in 0..3 {
            out.extend_from_slice(&((p[i] - origin[i]) as f32).to_le_bytes());
        }
    }
    for t in &m.f {
        for x in t {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    out
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !dir.is_dir() {
        return Err(Error::new("no_folder", "Target folder does not exist")
            .with("path", dir.display().to_string()));
    }
    let tmp = dir.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("export")
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}
