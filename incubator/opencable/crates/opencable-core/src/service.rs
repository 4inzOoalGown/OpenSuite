use crate::analysis::{analyse, route_all, Analysis};
use crate::model::*;
use crate::{
    drums, ifc, install, iso, labels, now_ms, numbering, reports, sample, store, write_atomic,
    xlsx, Error, Result,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub const UNDO_DEPTH: usize = 50;

pub struct Session {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub undo: Vec<(Project, String)>,
    pub redo: Vec<(Project, String)>,
    pub analysis: Analysis,
    pub revision: u64,
    pub affected: Vec<String>,
}

impl Session {
    fn fresh(mut project: Project, path: Option<PathBuf>) -> Session {
        let (analysis, _) = route_all(&mut project);
        Session {
            project,
            path,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            analysis,
            revision: 1,
            affected: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    session: Arc<Mutex<Session>>,
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn req<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn path_arg(args: &Value, key: &str) -> Result<PathBuf> {
    let s: String = req(args, key)?;
    if s.trim().is_empty() {
        return Err(Error::required(key));
    }
    Ok(PathBuf::from(s))
}

fn new_project(name: &str) -> Project {
    let mut p = Project::new(name);
    p.categories = sample::categories();
    p.rules = sample::rules();
    p.cable_types = sample::cable_types();
    p.next_id = 100;
    p
}

fn same_routing(a: &Project, b: &Project) -> bool {
    a.cables.len() == b.cables.len()
        && a.cables.iter().zip(&b.cables).all(|(x, y)| {
            x.id == y.id
                && x.tag == y.tag
                && x.type_id == y.type_id
                && x.from == y.from
                && x.to == y.to
                && (x.status == Status::Planned) == (y.status == Status::Planned)
                && x.extra_reserve_m == y.extra_reserve_m
                && x.waypoints == y.waypoints
        })
        && a.settings == b.settings
        && a.categories == b.categories
        && a.rules == b.rules
        && a.cable_types == b.cable_types
        && a.equipment == b.equipment
        && a.nodes == b.nodes
        && a.segments == b.segments
}

fn relabel(p: &mut Project, old: &[String], new: &[String]) -> Result<()> {
    let at: HashMap<String, usize> = old
        .iter()
        .enumerate()
        .map(|(i, l)| (l.to_lowercase(), i))
        .collect();
    let mut kept = 0;
    for c in p.cables.iter_mut() {
        let Some(&i) = at.get(&c.drum.trim().to_lowercase()) else {
            continue;
        };
        if let Some(l) = new.get(i) {
            if !c.drum.trim().eq_ignore_ascii_case(l) {
                c.drum = l.clone();
            }
        } else if c.drum_auto && c.status == Status::Planned {
            c.drum.clear();
            c.drum_auto = false;
        } else {
            kept += 1;
        }
    }
    if kept > 0 {
        return Err(
            Error::new("drum_in_use", format!("the drum is used by {kept} cables"))
                .with("count", kept as u64),
        );
    }
    Ok(())
}

pub fn to_value<T: serde::Serialize>(v: &T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::new("encode", e.to_string()))
}

impl Host {
    pub fn new(data: PathBuf) -> Host {
        Host {
            data,
            session: Arc::new(Mutex::new(Session::fresh(new_project("Untitled"), None))),
        }
    }

    fn s(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn project(&self) -> Project {
        self.s().project.clone()
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    fn recent_file(&self) -> PathBuf {
        self.data.join("recent.json")
    }

    fn recent(&self) -> Vec<String> {
        std::fs::read(self.recent_file())
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
            .unwrap_or_default()
    }

    fn remember(&self, path: &Path) {
        let p = std::path::absolute(path)
            .unwrap_or_else(|_| path.to_path_buf())
            .display()
            .to_string();
        let mut r = self.recent();
        r.retain(|x| *x != p);
        r.insert(0, p);
        r.truncate(10);
        if let Ok(b) = serde_json::to_vec_pretty(&r) {
            let _ = write_atomic(&self.recent_file(), &b);
        }
    }

    pub fn open_path(&self, path: &Path) -> Result<()> {
        let p = store::load(path)?;
        *self.s() = Session::fresh(p, Some(path.to_path_buf()));
        self.remember(path);
        Ok(())
    }

    fn mutate<F>(&self, label: &str, f: F) -> Result<Value>
    where
        F: FnOnce(&mut Project) -> Result<Value>,
    {
        self.change(label, |p, _| f(p))
    }

    fn change<F>(&self, label: &str, f: F) -> Result<Value>
    where
        F: FnOnce(&mut Project, &Analysis) -> Result<Value>,
    {
        let mut s = self.s();
        let mut next = s.project.clone();
        let out = f(&mut next, &s.analysis)?;
        let (analysis, affected) = if same_routing(&s.project, &next) {
            (None, Vec::new())
        } else {
            let (a, v) = route_all(&mut next);
            (Some(a), v)
        };
        let prev = std::mem::replace(&mut s.project, next);
        s.undo.push((prev, label.to_string()));
        if s.undo.len() > UNDO_DEPTH {
            s.undo.remove(0);
        }
        s.redo.clear();
        if let Some(a) = analysis {
            s.analysis = a;
        }
        s.dirty = true;
        s.revision += 1;
        s.affected = affected.clone();
        Ok(json!({ "revision": s.revision, "affected": affected, "result": out }))
    }

    fn guard_dirty(&self, args: &Value) -> Result<()> {
        if self.s().dirty && !arg::<bool>(args, "force")?.unwrap_or(false) {
            return Err(Error::new(
                "unsaved_changes",
                "the project has unsaved changes",
            ));
        }
        Ok(())
    }

    fn snapshot(&self) -> Result<Value> {
        let s = self.s();
        Ok(json!({
            "revision": s.revision,
            "path": s.path.as_ref().map(|p| p.display().to_string()),
            "dirty": s.dirty,
            "undo": s.undo.last().map(|u| u.1.clone()),
            "redo": s.redo.last().map(|u| u.1.clone()),
            "affected": s.affected,
            "project": to_value(&s.project)?,
            "analysis": to_value(&s.analysis)?,
        }))
    }

    fn export(&self, args: &Value) -> Result<Value> {
        let kind: String = req(args, "kind")?;
        let path = path_arg(args, "path")?;
        let lang: String = arg(args, "lang")?.unwrap_or_else(|| "en".into());
        let delim: String = arg(args, "delimiter")?.unwrap_or_else(|| ",".into());
        let delim = match delim.as_str() {
            "," => ',',
            ";" => ';',
            "\t" | "tab" => '\t',
            _ => {
                return Err(Error::invalid(
                    "delimiter",
                    "delimiter must be comma, semicolon or tab",
                ))
            }
        };
        let s = self.s();
        if s.path.as_deref() == Some(path.as_path()) {
            return Err(Error::new(
                "would_overwrite_project",
                "the export would overwrite the project file",
            ));
        }
        let (p, a) = (&s.project, &s.analysis);
        let generated = iso(now_ms());
        let sheet: labels::Sheet = arg(args, "sheet")?.unwrap_or_default();
        let mut printed = labels::Printed::default();
        let bytes: Vec<u8> = match kind.as_str() {
            "csv_cables" => reports::csv(&reports::cables(p, a, &lang), delim).into_bytes(),
            "csv_pulling" => reports::csv(&reports::pulling_table(p, a, &lang), delim).into_bytes(),
            "csv_segments" => {
                reports::csv(&reports::segments_table(p, a, &lang), delim).into_bytes()
            }
            "csv_materials" => {
                reports::csv(&reports::materials_table(p, a, &lang), delim).into_bytes()
            }
            "csv_issues" => reports::csv(&reports::issues_table(p, a, &lang), delim).into_bytes(),
            "csv_progress" => {
                reports::csv(&install::progress_table(p, a, &lang), delim).into_bytes()
            }
            "csv_cutting" => {
                reports::csv(&drums::tables(&drums::plan(p, a), &lang)[0], delim).into_bytes()
            }
            "xlsx_cutting" => xlsx::write(&drums::tables(&drums::plan(p, a), &lang))?,
            "pdf_cutting" => {
                let (b, replaced) =
                    drums::cutting_pdf(p, &drums::plan(p, a), &lang, &generated[..10]);
                printed.replaced = replaced;
                b
            }
            "csv_labels" => {
                sheet.cell_mm()?;
                let exact = arg::<bool>(args, "exact")?.unwrap_or(false);
                let list = labels::build(p, &sheet);
                reports::csv_text(&labels::table(&list, &lang), delim, exact).into_bytes()
            }
            "pdf_labels" => {
                let (b, r) = labels::pdf(p, &sheet, &lang)?;
                printed = r;
                b
            }
            "xlsx" => xlsx::write(&reports::all_tables(p, a, &lang))?,
            "html" => reports::html(p, a, &lang, &generated).into_bytes(),
            "md" => reports::markdown(p, a, &lang, &generated).into_bytes(),
            "ifc" => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                ifc::export(p, a, &name, &generated[..19]).into_bytes()
            }
            _ => {
                return Err(Error::invalid(
                    "kind",
                    format!("unknown export kind {kind}"),
                ))
            }
        };
        write_atomic(&path, &bytes)?;
        Ok(
            json!({ "path": path.display().to_string(), "bytes": bytes.len(), "kind": kind, "shortened": printed.shortened, "replaced": printed.replaced }),
        )
    }

    fn read_ifc(path: &Path) -> Result<ifc::IfcData> {
        let meta = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
        if !meta.is_file() {
            return Err(
                Error::new("not_a_file", format!("not a file: {}", path.display()))
                    .with("path", path.display().to_string()),
            );
        }
        if meta.len() > ifc::MAX_BYTES {
            return Err(Error::new("too_large", "IFC file too large")
                .with("max", ifc::MAX_BYTES / 1024 / 1024));
        }
        let b = std::fs::read(path).map_err(|e| Error::io(path, &e))?;
        ifc::read(&String::from_utf8_lossy(&b))
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        match cmd {
            "info" => {
                let s = self.s();
                Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "data": self.data.display().to_string(),
                    "path": s.path.as_ref().map(|p| p.display().to_string()),
                    "recent": self.recent(),
                }))
            }
            "snapshot" => self.snapshot(),
            "new" => {
                self.guard_dirty(args)?;
                let name: String = arg(args, "name")?.unwrap_or_else(|| "Untitled".into());
                let p = if arg::<bool>(args, "sample")?.unwrap_or(false) {
                    sample::demo()
                } else {
                    new_project(name.trim())
                };
                *self.s() = Session::fresh(p, None);
                self.snapshot()
            }
            "open" => {
                self.guard_dirty(args)?;
                let path = path_arg(args, "path")?;
                self.open_path(&path)?;
                self.snapshot()
            }
            "save" => {
                let mut s = self.s();
                let path = match arg::<String>(args, "path")? {
                    Some(p) if !p.trim().is_empty() => PathBuf::from(p),
                    _ => s.path.clone().ok_or_else(|| Error::required("path"))?,
                };
                s.project.version = s.project.needed_version();
                let backup = store::save(&path, &s.project)?;
                s.path = Some(path.clone());
                s.dirty = false;
                drop(s);
                self.remember(&path);
                Ok(
                    json!({ "path": path.display().to_string(), "backup": backup.map(|b| b.display().to_string()) }),
                )
            }
            "undo" | "redo" => {
                let mut s = self.s();
                let (from, to) = if cmd == "undo" {
                    (&mut s.undo, "redo")
                } else {
                    (&mut s.redo, "undo")
                };
                let Some((prev, label)) = from.pop() else {
                    return Err(Error::new("nothing_to_undo", format!("nothing to {cmd}")));
                };
                let cur = std::mem::replace(&mut s.project, prev);
                if to == "redo" {
                    s.redo.push((cur, label.clone()));
                } else {
                    s.undo.push((cur, label.clone()));
                }
                s.analysis = analyse(&s.project);
                s.dirty = true;
                s.revision += 1;
                s.affected.clear();
                Ok(json!({ "revision": s.revision, "label": label }))
            }
            "set_settings" => {
                let st: Settings = req(args, "settings")?;
                Project::validate_settings(&st)?;
                self.mutate("settings", |p| {
                    p.settings = st;
                    Ok(Value::Null)
                })
            }
            "set_name" => {
                let name: String = req(args, "name")?;
                if name.trim().is_empty() || name.chars().count() > 120 {
                    return Err(Error::invalid("name", "1 to 120 characters"));
                }
                self.mutate("name", |p| {
                    p.name = name.trim().to_string();
                    Ok(Value::Null)
                })
            }
            "set_categories" => {
                let cats: Vec<Category> = req(args, "categories")?;
                let mut rules: Vec<SeparationRule> = req(args, "rules")?;
                Project::validate_categories(&cats, &rules)?;
                self.mutate("categories", |p| {
                    let ids: HashSet<&str> = cats.iter().map(|c| c.id.as_str()).collect();
                    if let Some(t) = p
                        .cable_types
                        .iter()
                        .find(|t| !ids.contains(t.category.as_str()))
                    {
                        return Err(Error::new(
                            "in_use",
                            format!("category {} is used by {}", t.category, t.name),
                        )
                        .with("key", t.category.clone()));
                    }
                    for s in &p.segments {
                        for c in s
                            .allowed
                            .iter()
                            .chain(s.compartments.iter().flat_map(|c| c.allowed.iter()))
                        {
                            if !ids.contains(c.as_str()) {
                                return Err(Error::new(
                                    "in_use",
                                    format!("category {c} is used by segment {}", s.id),
                                )
                                .with("key", c.clone()));
                            }
                        }
                    }
                    for r in rules.iter_mut() {
                        if r.id.is_empty() {
                            r.id = p.new_id("R");
                        }
                    }
                    p.categories = cats;
                    p.rules = rules;
                    Ok(Value::Null)
                })
            }
            "upsert_type" => {
                let mut t: CableType = req(args, "type")?;
                self.mutate("cable type", |p| {
                    if t.id.is_empty() {
                        t.id = p.new_id("T");
                    }
                    p.validate_type(&t)?;
                    match p.cable_types.iter_mut().find(|x| x.id == t.id) {
                        Some(x) => *x = t.clone(),
                        None => p.cable_types.push(t.clone()),
                    }
                    Ok(json!(t.id))
                })
            }
            "delete_type" => {
                let id: String = req(args, "id")?;
                self.mutate("delete cable type", |p| {
                    let n = p.cables.iter().filter(|c| c.type_id == id).count()
                        + p.drums.iter().filter(|d| d.type_id == id).count();
                    if n > 0 {
                        return Err(Error::new(
                            "in_use",
                            format!("cable type is used by {n} cables or drums"),
                        )
                        .with("count", n as u64));
                    }
                    let before = p.cable_types.len();
                    p.cable_types.retain(|t| t.id != id);
                    if before == p.cable_types.len() {
                        return Err(Error::not_found("cable type", &id));
                    }
                    Ok(Value::Null)
                })
            }
            "upsert_equipment" => {
                let mut e: Equipment = req(args, "equipment")?;
                self.mutate("equipment", |p| {
                    if e.id.is_empty() {
                        e.id = p.new_id("E");
                    }
                    e.tag = e.tag.trim().to_string();
                    p.validate_equipment(&e)?;
                    match p.equipment.iter_mut().find(|x| x.id == e.id) {
                        Some(x) => {
                            let guid = x.ifc_guid.clone();
                            *x = e.clone();
                            if x.ifc_guid.is_none() {
                                x.ifc_guid = guid;
                            }
                        }
                        None => p.equipment.push(e.clone()),
                    }
                    Ok(json!(e.id))
                })
            }
            "delete_equipment" => {
                let id: String = req(args, "id")?;
                self.mutate("delete equipment", |p| {
                    let n = p
                        .cables
                        .iter()
                        .filter(|c| c.from == id || c.to == id)
                        .count();
                    if n > 0 {
                        return Err(Error::new(
                            "in_use",
                            format!("equipment is used by {n} cables"),
                        )
                        .with("count", n as u64));
                    }
                    let before = p.equipment.len();
                    p.equipment.retain(|t| t.id != id);
                    if before == p.equipment.len() {
                        return Err(Error::not_found("equipment", &id));
                    }
                    Ok(Value::Null)
                })
            }
            "upsert_node" => {
                let mut n: Node = req(args, "node")?;
                self.mutate("node", |p| {
                    if n.id.is_empty() {
                        n.id = p.new_id("N");
                    }
                    p.validate_node(&n)?;
                    match p.nodes.iter_mut().find(|x| x.id == n.id) {
                        Some(x) => {
                            let src = x.source.clone();
                            *x = n.clone();
                            x.source = src;
                        }
                        None => p.nodes.push(n.clone()),
                    }
                    Ok(json!(n.id))
                })
            }
            "delete_node" => {
                let id: String = req(args, "id")?;
                let cascade = arg::<bool>(args, "cascade")?.unwrap_or(false);
                self.mutate("delete node", |p| {
                    if p.node(&id).is_none() {
                        return Err(Error::not_found("node", &id));
                    }
                    let attached = p
                        .segments
                        .iter()
                        .filter(|s| s.from == id || s.to == id)
                        .count();
                    if attached > 0 && !cascade {
                        return Err(
                            Error::new("in_use", format!("node has {attached} segments"))
                                .with("count", attached as u64),
                        );
                    }
                    p.segments.retain(|s| s.from != id && s.to != id);
                    p.nodes.retain(|n| n.id != id);
                    for e in p.equipment.iter_mut() {
                        if e.node.as_deref() == Some(id.as_str()) {
                            e.node = None;
                        }
                    }
                    for c in p.cables.iter_mut() {
                        c.waypoints.retain(|w| *w != id);
                    }
                    Ok(json!(attached))
                })
            }
            "upsert_segment" => {
                let mut sg: Segment = req(args, "segment")?;
                self.mutate("segment", |p| {
                    if sg.id.is_empty() {
                        sg.id = p.new_id("S");
                    }
                    if sg.round() {
                        sg.height_mm = 0.0;
                    }
                    p.validate_segment(&sg)?;
                    match p.segments.iter_mut().find(|x| x.id == sg.id) {
                        Some(x) => {
                            let guid = x.ifc_guid.clone();
                            *x = sg.clone();
                            x.ifc_guid = guid;
                        }
                        None => p.segments.push(sg.clone()),
                    }
                    Ok(json!(sg.id))
                })
            }
            "delete_segment" => {
                let id: String = req(args, "id")?;
                self.mutate("delete segment", |p| {
                    let before = p.segments.len();
                    p.segments.retain(|s| s.id != id);
                    if before == p.segments.len() {
                        return Err(Error::not_found("segment", &id));
                    }
                    Ok(Value::Null)
                })
            }
            "upsert_cable" => {
                let mut c: Cable = req(args, "cable")?;
                self.mutate("cable", |p| {
                    if c.id.is_empty() {
                        c.id = p.new_id("W");
                    }
                    c.tag = c.tag.trim().to_string();
                    let existing = p.cables.iter().find(|x| x.id == c.id).cloned();
                    c.route = existing.as_ref().and_then(|x| x.route.clone());
                    c.drum_auto = existing
                        .as_ref()
                        .is_some_and(|x| x.drum_auto && x.drum == c.drum);
                    c.install = None;
                    if let Some(x) = &existing {
                        let status = std::mem::replace(&mut c.status, x.status);
                        c.install = x.install.clone();
                        c.set_status(status);
                    }
                    if c.tag.is_empty() {
                        if p.cable_type(&c.type_id).is_none() {
                            return Err(
                                Error::not_found("cable type", &c.type_id).with("field", "type_id")
                            );
                        }
                        c.tag = numbering::next_tag(p, &c);
                    }
                    p.validate_cable(&c)?;
                    match p.cables.iter_mut().find(|x| x.id == c.id) {
                        Some(x) => *x = c.clone(),
                        None => p.cables.push(c.clone()),
                    }
                    Ok(json!({ "id": c.id, "tag": c.tag }))
                })
            }
            "duplicate_cable" => {
                let id: String = req(args, "id")?;
                self.mutate("duplicate cable", |p| {
                    let mut c = p
                        .cable(&id)
                        .cloned()
                        .ok_or_else(|| Error::not_found("cable", &id))?;
                    c.id = p.new_id("W");
                    c.route = None;
                    c.status = Status::Planned;
                    c.install = None;
                    c.drum_auto = false;
                    c.tag = numbering::next_tag(p, &c);
                    p.cables.push(c.clone());
                    Ok(json!({ "id": c.id, "tag": c.tag }))
                })
            }
            "delete_cables" => {
                let ids: Vec<String> = req(args, "ids")?;
                self.mutate("delete cables", |p| {
                    let set: HashSet<&String> = ids.iter().collect();
                    let before = p.cables.len();
                    p.cables.retain(|c| !set.contains(&c.id));
                    Ok(json!(before - p.cables.len()))
                })
            }
            "set_cable_field" => {
                let ids: Vec<String> = req(args, "ids")?;
                let field: String = req(args, "field")?;
                let value: Value = req(args, "value")?;
                self.mutate("edit cables", |p| {
                    let set: HashSet<&String> = ids.iter().collect();
                    let mut changed = 0;
                    let targets: Vec<usize> = (0..p.cables.len())
                        .filter(|&i| set.contains(&p.cables[i].id))
                        .collect();
                    for i in targets {
                        let mut c = p.cables[i].clone();
                        match field.as_str() {
                            "status" => c.set_status(
                                serde_json::from_value(value.clone())
                                    .map_err(|e| Error::invalid("status", e.to_string()))?,
                            ),
                            "drum" => {
                                c.drum = value.as_str().unwrap_or("").to_string();
                                c.drum_auto = false;
                            }
                            "system" => c.system = value.as_str().unwrap_or("").to_string(),
                            "type_id" => c.type_id = value.as_str().unwrap_or("").to_string(),
                            "extra_reserve_m" => {
                                c.extra_reserve_m = value.as_f64().ok_or_else(|| {
                                    Error::invalid("extra_reserve_m", "number expected")
                                })?
                            }
                            "waypoints" => {
                                c.waypoints = serde_json::from_value(value.clone())
                                    .map_err(|e| Error::invalid("waypoints", e.to_string()))?
                            }
                            _ => {
                                return Err(Error::invalid(
                                    "field",
                                    format!("field {field} cannot be set in bulk"),
                                ))
                            }
                        }
                        p.validate_cable(&c)?;
                        p.cables[i] = c;
                        changed += 1;
                    }
                    Ok(json!(changed))
                })
            }
            "renumber" => {
                let ids: Option<Vec<String>> = arg(args, "ids")?;
                self.mutate("renumber", |p| {
                    let ids = ids.unwrap_or_else(|| {
                        p.cables
                            .iter()
                            .filter(|c| c.status == Status::Planned)
                            .map(|c| c.id.clone())
                            .collect()
                    });
                    let changes = numbering::renumber(p, &ids);
                    Ok(json!(changes
                        .iter()
                        .map(|(id, a, b)| json!({ "id": id, "from": a, "to": b }))
                        .collect::<Vec<_>>()))
                })
            }
            "progress" => {
                let s = self.s();
                to_value(&install::progress(&s.project, &s.analysis))
            }
            "set_step" => {
                let ids: Vec<String> = req(args, "ids")?;
                let step: install::StepKind = req(args, "step")?;
                let done = if req::<bool>(args, "done")? {
                    let date: String = arg(args, "date")?.unwrap_or_default();
                    let by: String = arg(args, "by")?.unwrap_or_default();
                    Some(install::check_done(&date, &by)?)
                } else {
                    None
                };
                self.mutate("installation progress", |p| {
                    let set: HashSet<&String> = ids.iter().collect();
                    let mut n = 0;
                    for c in p.cables.iter_mut().filter(|c| set.contains(&c.id)) {
                        c.set_step(step, done.clone());
                        n += 1;
                    }
                    Ok(json!(n))
                })
            }
            "set_actual" => {
                let id: String = req(args, "id")?;
                let v: Option<f64> = arg(args, "length_m")?;
                self.mutate("measured length", |p| {
                    let c = p
                        .cables
                        .iter_mut()
                        .find(|c| c.id == id)
                        .ok_or_else(|| Error::not_found("cable", &id))?;
                    c.set_actual(v)?;
                    Ok(Value::Null)
                })
            }
            "drum_plan" => {
                let s = self.s();
                to_value(&drums::plan(&s.project, &s.analysis))
            }
            "upsert_drum" => {
                let mut d: Drum = req(args, "drum")?;
                d.name = d.name.trim().to_string();
                self.mutate("drum", |p| {
                    if d.id.is_empty() {
                        d.id = p.new_id("D");
                    }
                    if p.cable_type(&d.type_id).is_none() {
                        return Err(
                            Error::not_found("cable type", &d.type_id).with("field", "type_id")
                        );
                    }
                    let i = p.drums.iter().position(|x| x.id == d.id);
                    let old = i.map(|i| p.drums[i].labels()).unwrap_or_default();
                    match i {
                        Some(i) => p.drums[i] = d.clone(),
                        None => p.drums.push(d.clone()),
                    }
                    p.validate_drums()?;
                    relabel(p, &old, &d.labels())?;
                    Ok(json!(d.id))
                })
            }
            "delete_drum" => {
                let id: String = req(args, "id")?;
                self.mutate("delete drum", |p| {
                    let i = p
                        .drums
                        .iter()
                        .position(|d| d.id == id)
                        .ok_or_else(|| Error::not_found("drum", &id))?;
                    let old = p.drums.remove(i).labels();
                    relabel(p, &old, &[])?;
                    Ok(Value::Null)
                })
            }
            "assign_drums" => {
                let clear = arg::<bool>(args, "clear")?.unwrap_or(false);
                self.change("assign drums", |p, a| {
                    if clear {
                        return Ok(json!({ "changed": drums::clear(p) }));
                    }
                    to_value(&drums::assign(p, a))
                })
            }
            "fix_drum" => {
                let ids: Vec<String> = req(args, "ids")?;
                let fixed: bool = req(args, "fixed")?;
                self.mutate("fix drum", |p| {
                    let set: HashSet<&String> = ids.iter().collect();
                    for c in p.cables.iter_mut().filter(|c| set.contains(&c.id)) {
                        c.drum_auto =
                            !fixed && c.status == Status::Planned && !c.drum.trim().is_empty();
                    }
                    Ok(Value::Null)
                })
            }
            "labels" => {
                let sheet: labels::Sheet = arg(args, "sheet")?.unwrap_or_default();
                let lang: String = arg(args, "lang")?.unwrap_or_else(|| "en".into());
                to_value(&labels::preview(&self.s().project, &sheet, &lang)?)
            }
            "preview_tag" => {
                let pattern: String = req(args, "pattern")?;
                let s = self.s();
                let ctx = match s.project.cables.first() {
                    Some(c) => numbering::Ctx::of(&s.project, c),
                    None => numbering::Ctx {
                        sys: "P".into(),
                        cat: "power".into(),
                        from: "=A1".into(),
                        to: "=B1".into(),
                        ty: "T".into(),
                    },
                };
                Ok(json!(numbering::render(
                    &pattern,
                    &ctx,
                    Some(s.project.settings.numbering.start)
                )))
            }
            "pulling" => {
                let s = self.s();
                to_value(&reports::pulling(&s.project, &s.analysis))
            }
            "materials" => {
                let s = self.s();
                to_value(&reports::materials(&s.project, &s.analysis))
            }
            "export" => self.export(args),
            "ifc_preview" => {
                let path = path_arg(args, "path")?;
                let d = Self::read_ifc(&path)?;
                to_value(&d)
            }
            "ifc_import" => {
                let path = path_arg(args, "path")?;
                let d = Self::read_ifc(&path)?;
                let tol: Option<f64> = arg(args, "tolerance")?;
                self.mutate("IFC import", |p| {
                    let tol = tol.unwrap_or(p.settings.merge_tolerance_m);
                    if !tol.is_finite() || !(0.0..=5.0).contains(&tol) {
                        return Err(Error::invalid("tolerance", "tolerance between 0 and 5 m"));
                    }
                    to_value(&ifc::apply(p, &d, tol))
                })
            }
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd),
            ),
        }
    }
}
