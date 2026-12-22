use crate::geom::{cross, dot, len, norm, sub, Tri, P3};
use crate::ifc::{
    body_shape, element_placement, element_props, element_quantities, materials, Element,
    FileQuantity, GeomInfo, Model,
};
use crate::sheet::{round6, Cell, Table};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const MEASURES: [&str; 3] = ["length", "area", "volume"];
pub const REASONS: &[&str] = &[
    "no_geometry",
    "not_exact",
    "curved",
    "boolean",
    "open_mesh",
    "overlap",
    "shape",
    "not_defined",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Value {
    pub value: f64,
    pub calculated: bool,
    pub basis: String,
    pub openings: bool,
}

pub type Measured = Result<Value, &'static str>;

#[derive(Debug, Clone)]
pub struct ElementQuantity {
    pub values: [Measured; 3],
    pub conflict: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Key {
    Model,
    Storey,
    Category,
    Type,
    Material,
    Discipline,
    Property { set: String, name: String },
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Part {
    pub n: usize,
    pub sum: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Sum {
    pub n: usize,
    pub sum: f64,
    pub openings: usize,
    pub basis: BTreeMap<String, Part>,
}

impl Sum {
    fn add(&mut self, v: &Value) {
        self.n += 1;
        self.sum += v.value;
        self.openings += v.openings as usize;
        let p = self.basis.entry(v.basis.clone()).or_default();
        p.n += 1;
        p.sum += v.value;
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Totals {
    pub file: Sum,
    pub calculated: Sum,
    pub missing: BTreeMap<&'static str, usize>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Row {
    pub key: Vec<Option<String>>,
    pub count: usize,
    pub conflicts: usize,
    pub measures: [Totals; 3],
    pub items: BTreeMap<String, Vec<u32>>,
}

impl Row {
    fn add(&mut self, q: &ElementQuantity) {
        self.count += 1;
        self.conflicts += q.conflict as usize;
        for (t, v) in self.measures.iter_mut().zip(&q.values) {
            match v {
                Ok(v) if v.calculated => t.calculated.add(v),
                Ok(v) => t.file.add(v),
                Err(r) => *t.missing.entry(r).or_default() += 1,
            }
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Quantities {
    pub rows: Vec<Row>,
    pub total: Row,
    pub assemblies: usize,
    pub ms: f64,
}

pub struct Source<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub discipline: &'a str,
    pub model: &'a Model,
    pub values: &'a [ElementQuantity],
}

const LENGTH: &[&str] = &[
    "length",
    "netlength",
    "grosslength",
    "länge",
    "laenge",
    "longueur",
    "lunghezza",
    "longitud",
    "lengte",
    "comprimento",
    "długość",
    "längd",
    "længde",
    "lengde",
    "pituus",
];
const SIDE: &[&str] = &[
    "netsidearea",
    "nettoseitenfläche",
    "grosssidearea",
    "bruttoseitenfläche",
];
const SURFACE: &[&str] = &[
    "outersurfacearea",
    "netsurfacearea",
    "grosssurfacearea",
    "totalsurfacearea",
    "oberfläche",
    "mantelfläche",
];
const AREA: &[&str] = &[
    "netarea",
    "nettofläche",
    "surfacenette",
    "areanetta",
    "netfloorarea",
    "grossarea",
    "bruttofläche",
    "surfacebrute",
    "arealorda",
    "grossfloorarea",
    "area",
    "fläche",
    "flaeche",
    "surface",
    "superficie",
    "área",
    "oppervlakte",
    "netfootprintarea",
    "grossfootprintarea",
];
const VOLUME: &[&str] = &[
    "netvolume",
    "nettovolumen",
    "volumenet",
    "volumenetto",
    "volumenneto",
    "nettovolume",
    "grossvolume",
    "bruttovolumen",
    "volumebrut",
    "volumelordo",
    "volumenbruto",
    "brutovolume",
    "volume",
    "volumen",
    "inhalt",
];
const LINEAR: &[&str] = &[
    "IFCBEAM",
    "IFCCOLUMN",
    "IFCMEMBER",
    "IFCPILE",
    "IFCPIPESEGMENT",
    "IFCDUCTSEGMENT",
    "IFCCABLESEGMENT",
    "IFCCABLECARRIERSEGMENT",
    "IFCFLOWSEGMENT",
];
const PANEL: &[&str] = &["IFCSLAB", "IFCROOF", "IFCPLATE", "IFCCOVERING"];

pub(crate) fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_gross(name: &str) -> bool {
    let n = plain(name);
    ["gross", "brut", "lord"].iter().any(|g| n.contains(g))
}

fn standard_set(s: &str) -> bool {
    let n = s.to_ascii_lowercase();
    n.starts_with("qto_") || n.contains("basequantities")
}

fn known_names(kind: usize, category: &str) -> Vec<&'static str> {
    match kind {
        0 => LENGTH.to_vec(),
        1 if category == "IFCWALL" || category == "IFCCURTAINWALL" => {
            [SIDE, AREA, SURFACE].concat()
        }
        1 if LINEAR.contains(&category) => [SURFACE, AREA, SIDE].concat(),
        1 => [AREA, SIDE, SURFACE].concat(),
        _ => VOLUME.to_vec(),
    }
}

pub(crate) fn pick<'a>(
    all: &'a [FileQuantity],
    kind: &str,
    names: &[&str],
) -> Option<(&'a FileQuantity, f64, bool)> {
    let list: Vec<_> = all
        .iter()
        .filter(|q| q.kind == kind)
        .filter_map(|q| {
            q.value
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| (q, v))
        })
        .collect();
    let (_, q, v) = list
        .iter()
        .filter_map(|(q, v)| {
            let n = plain(&q.name);
            let rank = names.iter().position(|x| *x == n)?;
            Some(((q.from_type, rank, !standard_set(&q.set)), *q, *v))
        })
        .min_by(|a, b| a.0.cmp(&b.0).then(a.2.total_cmp(&b.2)))?;
    let conflict = list.iter().any(|(o, w)| {
        o.from_type == q.from_type
            && plain(&o.name) == plain(&q.name)
            && (w - v).abs() > 0.005 * v.abs().max(w.abs()) + 1e-6
    });
    Some((q, v, conflict))
}

fn from_file(m: &Model, e: &Element, openings: bool) -> ([Option<Value>; 3], bool) {
    let all = element_quantities(m, e.id);
    let mut out = [None, None, None];
    let mut conflict = false;
    if all.is_empty() {
        return (out, conflict);
    }
    for (k, slot) in out.iter_mut().enumerate() {
        let hit = match pick(&all, MEASURES[k], &known_names(k, &e.category)) {
            Some((q, v, differs)) => {
                conflict |= differs;
                Some((q, v))
            }
            None if k == 2 => {
                let mut volumes = all
                    .iter()
                    .filter(|q| q.kind == MEASURES[k])
                    .filter_map(|q| {
                        q.value
                            .filter(|v| v.is_finite() && *v >= 0.0)
                            .map(|v| (q, v))
                    });
                volumes.next().filter(|_| volumes.next().is_none())
            }
            None => None,
        };
        *slot = hit.map(|(q, v)| Value {
            value: v,
            calculated: false,
            basis: q.name.clone(),
            openings: openings && k > 0 && is_gross(&q.name),
        });
    }
    (out, conflict)
}

fn local_axes(m: &Model, e: &Element) -> [P3; 3] {
    let p = element_placement(m, e.id);
    let ax = |v: P3| norm(p.apply_dir(v)).unwrap_or(v);
    [ax([1., 0., 0.]), ax([0., 1., 0.]), ax([0., 0., 1.])]
}

fn extents(t: &Tri, axes: &[P3; 3]) -> P3 {
    let o = t.pos.first().copied().unwrap_or_default();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for i in &t.idx {
        let p = sub(t.pos[*i as usize], o);
        for k in 0..3 {
            let d = dot(p, axes[k]);
            lo[k] = lo[k].min(d);
            hi[k] = hi[k].max(d);
        }
    }
    [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
}

fn welded(t: &Tri) -> Vec<u32> {
    let o = t.pos.first().copied().unwrap_or_default();
    let mut keys: Vec<([i64; 3], u32)> = t
        .pos
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let d = sub(*p, o);
            (d.map(|x| (x * 1e5).round() as i64), i as u32)
        })
        .collect();
    keys.sort_unstable();
    let mut ids = vec![0u32; t.pos.len()];
    let mut cur = 0;
    for w in 0..keys.len() {
        if w == 0 || keys[w].0 != keys[w - 1].0 {
            cur = keys[w].1;
        }
        ids[keys[w].1 as usize] = cur;
    }
    ids
}

fn parts_overlap(t: &Tri, ids: &[u32], axes: &[P3; 3]) -> bool {
    let mut parent: Vec<u32> = (0..t.pos.len() as u32).collect();
    fn root(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    for c in t.idx.as_chunks::<3>().0 {
        let a = root(&mut parent, ids[c[0] as usize]);
        for v in &c[1..] {
            let b = root(&mut parent, ids[*v as usize]);
            parent[b as usize] = a;
        }
    }
    let mut boxes: HashMap<u32, [[f64; 2]; 3]> = HashMap::new();
    let o = t.pos.first().copied().unwrap_or_default();
    for i in &t.idx {
        let r = root(&mut parent, ids[*i as usize]);
        let p = sub(t.pos[*i as usize], o);
        let b = boxes
            .entry(r)
            .or_insert([[f64::INFINITY, f64::NEG_INFINITY]; 3]);
        for k in 0..3 {
            let d = dot(p, axes[k]);
            b[k] = [b[k][0].min(d), b[k][1].max(d)];
        }
    }
    let list: Vec<_> = boxes.into_values().collect();
    list.len() > 256
        || list.iter().enumerate().any(|(i, a)| {
            list[i + 1..]
                .iter()
                .any(|b| (0..3).all(|k| a[k][1].min(b[k][1]) - a[k][0].max(b[k][0]) > 1e-5))
        })
}

pub(crate) fn solid(t: &Tri, items: usize, axes: &[P3; 3]) -> Result<(f64, f64), &'static str> {
    if !t.closed || t.idx.is_empty() {
        return Err("open_mesh");
    }
    let ids = welded(t);
    let o = t.pos[t.idx[0] as usize];
    let mut edges: Vec<(u32, u32, i32)> = Vec::with_capacity(t.idx.len());
    let (mut volume, mut surface) = (0.0, 0.0);
    for c in t.idx.as_chunks::<3>().0 {
        let v = c.map(|i| ids[i as usize]);
        if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            continue;
        }
        for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
            edges.push(if a < b { (a, b, 1) } else { (b, a, -1) });
        }
        let [a, b, c] = c.map(|i| sub(t.pos[i as usize], o));
        volume += dot(a, cross(b, c)) / 6.0;
        surface += len(cross(sub(b, a), sub(c, a))) / 2.0;
    }
    edges.sort_unstable();
    if edges
        .chunk_by(|a, b| (a.0, a.1) == (b.0, b.1))
        .any(|g| g.iter().map(|e| e.2).sum::<i32>() != 0)
    {
        return Err("open_mesh");
    }
    if items != 1 && parts_overlap(t, &ids, axes) {
        return Err("overlap");
    }
    let volume = volume.abs();
    if !volume.is_finite() || !surface.is_finite() || volume < 1e-12 {
        return Err("open_mesh");
    }
    Ok((volume, surface))
}

pub(crate) fn inexact(g: &GeomInfo, tolerated: &[&str]) -> Option<&'static str> {
    match g.kind.as_str() {
        "mesh" => {}
        "none" => return Some("no_geometry"),
        _ => return Some("not_exact"),
    }
    g.notes
        .iter()
        .filter(|n| n.as_str() != "openings_not_subtracted" && !tolerated.contains(&n.as_str()))
        .map(|n| match n.as_str() {
            "arc_tessellated" => "curved",
            n if n.starts_with("boolean_") => "boolean",
            _ => "not_exact",
        })
        .next()
}

fn calculate(m: &Model, i: usize, openings: bool, need: [bool; 3]) -> [Measured; 3] {
    let e = &m.elements[i];
    let t = &m.meshes[i];
    let calc = |value: f64, basis: &str, openings: bool| -> Measured {
        if value.is_finite() && value > 0.0 {
            Ok(Value {
                value,
                calculated: true,
                basis: basis.into(),
                openings,
            })
        } else {
            Err("shape")
        }
    };
    let cat = e.category.as_str();
    let linear = LINEAR.contains(&cat);
    let panel = PANEL.contains(&cat);
    let wall = cat == "IFCWALL";
    if e.geom.kind != "mesh" {
        let r = inexact(&e.geom, &[]).unwrap_or("not_exact");
        return [Err(r), Err(r), Err(r)];
    }
    let axes = local_axes(m, e);
    let shape = body_shape(m, e.id);
    let body = match inexact(&e.geom, &[]) {
        Some(r) => Err(r),
        None if need[1] || need[2] || wall => solid(t, shape.items, &axes),
        None => Err("shape"),
    };
    let size = extents(t, &axes);
    let block = body.is_ok_and(|(v, _)| {
        let b = size[0] * size[1] * size[2];
        (b - v).abs() <= 1e-6 * b
    });
    let across = |v: P3| {
        let (x, y, z) = crate::geom::frame(Some(v), None);
        let s = extents(t, &[x, y, z]);
        s[0].min(s[1]).max(0.0)..=s[0].max(s[1])
    };
    let length = if !need[0] {
        Err("not_defined")
    } else if linear {
        let loose = [
            "arc_tessellated",
            "fillet_ignored",
            "profile_triangulation_fallback",
        ];
        match (
            inexact(&e.geom, &loose),
            shape.extrusion,
            shape.sweep_length,
        ) {
            (Some(r), ..) => Err(r),
            (_, Some(v), _) if len(v) >= *across(v).end() => calc(len(v), "axis", false),
            (_, _, Some(l)) => calc(l, "axis", false),
            _ => Err("shape"),
        }
    } else if wall {
        match body {
            Err(r) => Err(r),
            Ok(_) if block => calc(size[0].max(size[1]), "wall", false),
            Ok(_) => Err("shape"),
        }
    } else {
        Err("not_defined")
    };
    let area = match body {
        _ if !(linear || panel || wall) => Err("not_defined"),
        Err(r) => Err(r),
        Ok(_) if wall && block => calc(size[0].max(size[1]) * size[2], "side", openings),
        Ok((_, s)) if linear => calc(s, "surface", openings),
        Ok((v, _)) if panel => match shape.extrusion {
            Some(d) if len(d) <= *across(d).start() => calc(v / len(d), "base", openings),
            _ if block => calc(v / size[0].min(size[1]).min(size[2]), "base", openings),
            _ => Err("shape"),
        },
        Ok(_) => Err("shape"),
    };
    let volume = body.and_then(|(v, _)| calc(v, "mesh", openings));
    [length, area, volume]
}

pub fn measure(m: &Model) -> Vec<ElementQuantity> {
    let open: HashSet<usize> = m
        .elements
        .iter()
        .enumerate()
        .filter(|(_, e)| e.geom.notes.iter().any(|n| n == "openings_not_subtracted"))
        .map(|(i, _)| i)
        .collect();
    m.elements
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let openings = open.contains(&i);
            let (file, conflict) = from_file(m, e, openings);
            let need = [0, 1, 2].map(|k| file[k].is_none());
            let calc = if need.contains(&true) {
                calculate(m, i, openings, need)
            } else {
                [Err("not_defined"), Err("not_defined"), Err("not_defined")]
            };
            let mut calc = calc.into_iter();
            ElementQuantity {
                values: file.map(|f| {
                    let c = calc.next().unwrap_or(Err("not_defined"));
                    f.map(Ok).unwrap_or(c)
                }),
                conflict,
            }
        })
        .collect()
}

pub(crate) fn text(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub fn set_name(s: &str) -> &str {
    match s.strip_prefix('#') {
        Some(d) if !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()) => "",
        _ => s,
    }
}

fn key_of(s: &Source, e: &Element, by: &Key) -> Option<String> {
    match by {
        Key::Model => text(s.name),
        Key::Storey => e.storey.and_then(|i| text(&s.model.spatial[i].name)),
        Key::Category => text(&e.category),
        Key::Type => e
            .type_name
            .as_deref()
            .or(e.object_type.as_deref())
            .and_then(text),
        Key::Material => text(&materials(s.model, e.id).join(", ")),
        Key::Discipline => text(s.discipline),
        Key::Property { set, name } => element_props(s.model, e.id)
            .into_iter()
            .find(|p| p.name == *name && set_name(&p.set) == set)
            .and_then(|p| text(&p.value)),
    }
}

pub fn group(sources: &[Source], by: &[Key]) -> Quantities {
    let t0 = std::time::Instant::now();
    let mut out = Quantities::default();
    let mut rows: HashMap<Vec<Option<String>>, Row> = HashMap::new();
    let mut elevation: HashMap<String, f64> = HashMap::new();
    for s in sources {
        for n in &s.model.spatial {
            if let Some(z) = n.elevation {
                let e = elevation.entry(n.name.trim().to_string()).or_insert(z);
                *e = e.min(z);
            }
        }
        let parents: HashSet<u64> = s
            .model
            .file
            .of_type("IFCRELAGGREGATES")
            .filter_map(|r| r.args.get(4)?.as_ref())
            .collect();
        out.assemblies += s
            .model
            .elements
            .iter()
            .filter(|e| parents.contains(&e.id))
            .count();
        for (i, e) in s.model.elements.iter().enumerate() {
            let q = &s.values[i];
            let key: Vec<_> = by.iter().map(|k| key_of(s, e, k)).collect();
            let r = rows.entry(key).or_default();
            r.add(q);
            r.items.entry(s.id.to_string()).or_default().push(i as u32);
            out.total.add(q);
        }
    }
    out.rows = rows.into_iter().map(|(key, r)| Row { key, ..r }).collect();
    out.rows.sort_by(|a, b| {
        for (i, k) in by.iter().enumerate() {
            let (x, y) = (&a.key[i], &b.key[i]);
            let o = match (x, y) {
                (Some(x), Some(y)) if *k == Key::Storey => {
                    let z = |n: &str| elevation.get(n).copied().unwrap_or(f64::MAX);
                    z(x).total_cmp(&z(y)).then_with(|| x.cmp(y))
                }
                (Some(x), Some(y)) => match (x.parse::<f64>(), y.parse::<f64>()) {
                    (Ok(p), Ok(q)) => p.total_cmp(&q).then_with(|| x.cmp(y)),
                    _ => x.cmp(y),
                },
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                _ => std::cmp::Ordering::Equal,
            };
            if o.is_ne() {
                return o;
            }
        }
        std::cmp::Ordering::Equal
    });
    out.ms = t0.elapsed().as_secs_f64() * 1000.0;
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct PropName {
    pub set: String,
    pub name: String,
    pub n: usize,
}

pub const MAX_PROP_NAMES: usize = 5000;

pub fn property_names(models: &[&Model]) -> Vec<PropName> {
    let mut names: BTreeMap<(String, String), usize> = BTreeMap::new();
    for m in models {
        for e in &m.elements {
            let mut seen = HashSet::new();
            for p in element_props(m, e.id) {
                let k = (set_name(&p.set).to_string(), p.name);
                if p.kind.starts_with("quantity_") || k.1.is_empty() || !seen.insert(k.clone()) {
                    continue;
                }
                if names.len() < MAX_PROP_NAMES || names.contains_key(&k) {
                    *names.entry(k).or_default() += 1;
                }
            }
        }
    }
    names
        .into_iter()
        .map(|((set, name), n)| PropName { set, name, n })
        .collect()
}

pub(crate) fn l(de: bool, en: &str, d: &str) -> String {
    if de { d } else { en }.to_string()
}

fn key_title(k: &Key, de: bool) -> String {
    match k {
        Key::Model => l(de, "Model", "Modell"),
        Key::Storey => l(de, "Storey", "Geschoss"),
        Key::Category => l(de, "Category", "Kategorie"),
        Key::Type => l(de, "Type", "Typ"),
        Key::Material => "Material".into(),
        Key::Discipline => l(de, "Discipline", "Fachbereich"),
        Key::Property { set, name } if set.is_empty() => name.clone(),
        Key::Property { set, name } => format!("{set}.{name}"),
    }
}

fn discipline_title(d: &str, de: bool) -> String {
    match d {
        "architectural" => l(de, "Architecture", "Architektur"),
        "structural" => l(de, "Structure", "Tragwerk"),
        "mep_hvac" => l(de, "HVAC", "HLK"),
        "electrical" => l(de, "Electrical", "Elektro"),
        "plumbing" => l(de, "Plumbing", "Sanitär"),
        _ => l(de, "Other", "Andere"),
    }
}

fn key_value(k: &Key, v: &Option<String>, de: bool) -> String {
    match (k, v) {
        (_, None) => l(de, "(not set)", "(nicht gesetzt)"),
        (Key::Category, Some(c)) => crate::report::category(c, de),
        (Key::Discipline, Some(d)) => discipline_title(d, de),
        (_, Some(v)) => v.clone(),
    }
}

pub fn basis_title(b: &str, de: bool) -> String {
    match b {
        "axis" => l(de, "length along the axis", "Länge entlang der Achse"),
        "wall" => l(de, "wall length", "Wandlänge"),
        "side" => l(de, "one wall side", "eine Wandseite"),
        "base" => l(de, "base area", "Grundfläche"),
        "surface" => l(de, "whole surface", "ganze Oberfläche"),
        _ => l(de, "volume of the mesh", "Volumen des Netzes"),
    }
}

fn measure_title(k: usize, de: bool) -> (String, &'static str) {
    match k {
        0 => (l(de, "Length", "Länge"), "m"),
        1 => (l(de, "Area", "Fläche"), "m2"),
        _ => (l(de, "Volume", "Volumen"), "m3"),
    }
}

fn basis_text(s: &Sum, calculated: bool, de: bool) -> String {
    s.basis
        .iter()
        .map(|(b, p)| {
            let name = if calculated {
                basis_title(b, de)
            } else {
                b.clone()
            };
            format!("{name} ({})", p.n)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn table(q: &Quantities, by: &[Key], de: bool) -> Table {
    let mut t = Table {
        name: l(de, "Quantities", "Mengen"),
        headers: by.iter().map(|k| key_title(k, de)).collect(),
        rows: Vec::with_capacity(q.rows.len() + 1),
    };
    t.headers.push(l(de, "Number", "Anzahl"));
    for k in 0..3 {
        let (m, u) = measure_title(k, de);
        let file = l(de, "from the file", "aus der Datei");
        let calc = l(de, "calculated", "berechnet");
        let n = l(de, "elements", "Bauteile");
        let basis = l(de, "basis", "Grundlage");
        t.headers.extend([
            format!("{m} {file} [{u}]"),
            format!("{m} {file}: {n}"),
            format!("{m} {file}: {basis}"),
            format!("{m} {calc} [{u}]"),
            format!("{m} {calc}: {n}"),
            format!("{m} {calc}: {basis}"),
            format!("{m}: {}", l(de, "without a value", "ohne Wert")),
        ]);
        if k > 0 {
            t.headers.push(format!(
                "{m}: {}",
                l(de, "openings not deducted", "Öffnungen nicht abgezogen")
            ));
        }
    }
    let line = |r: &Row, keys: Vec<Cell>| {
        let mut c = keys;
        c.push(r.count.into());
        for (k, m) in r.measures.iter().enumerate() {
            for (s, calculated) in [(&m.file, false), (&m.calculated, true)] {
                c.push(if s.n > 0 {
                    Cell::Num(round6(s.sum))
                } else {
                    "".into()
                });
                c.push(s.n.into());
                c.push(basis_text(s, calculated, de).into());
            }
            c.push(m.missing.values().sum::<usize>().into());
            if k > 0 {
                c.push((m.file.openings + m.calculated.openings).into());
            }
        }
        c
    };
    for r in &q.rows {
        let keys = by
            .iter()
            .zip(&r.key)
            .map(|(k, v)| key_value(k, v, de).into())
            .collect();
        t.rows.push(line(r, keys));
    }
    let mut keys: Vec<Cell> = by.iter().map(|_| "".into()).collect();
    if let Some(k) = keys.first_mut() {
        *k = "Total".into();
    }
    t.rows.push(line(&q.total, keys));
    t
}

pub fn element_table(sources: &[Source], de: bool) -> Table {
    let mut t = Table {
        name: l(de, "Elements", "Bauteile"),
        headers: vec![
            "GlobalId".into(),
            "Name".into(),
            l(de, "Category", "Kategorie"),
            l(de, "Type", "Typ"),
            l(de, "Storey", "Geschoss"),
            l(de, "Model", "Modell"),
        ],
        rows: Vec::new(),
    };
    for k in 0..3 {
        let (m, u) = measure_title(k, de);
        t.headers.extend([
            format!("{m} [{u}]"),
            format!("{m}: {}", l(de, "source", "Herkunft")),
            format!("{m}: {}", l(de, "basis", "Grundlage")),
        ]);
    }
    t.headers
        .push(l(de, "Openings not deducted", "Öffnungen nicht abgezogen"));
    for s in sources {
        for (e, q) in s.model.elements.iter().zip(s.values) {
            let mut r: Vec<Cell> = vec![
                e.guid.clone().into(),
                e.name.clone().into(),
                crate::report::category(&e.category, de).into(),
                key_of(s, e, &Key::Type).unwrap_or_default().into(),
                key_of(s, e, &Key::Storey).unwrap_or_default().into(),
                s.name.into(),
            ];
            let mut open = false;
            for v in &q.values {
                match v {
                    Ok(v) => {
                        open |= v.openings;
                        r.push(Cell::Num(round6(v.value)));
                        if v.calculated {
                            r.push(l(de, "calculated", "berechnet").into());
                            r.push(basis_title(&v.basis, de).into());
                        } else {
                            r.push(l(de, "from the file", "aus der Datei").into());
                            r.push(v.basis.clone().into());
                        }
                    }
                    Err(_) => r.extend(["".into(), "".into(), "".into()]),
                }
            }
            r.push(if open {
                l(de, "yes", "ja").into()
            } else {
                "".into()
            });
            t.rows.push(r);
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{extrude, Mat4, Profile};

    const AXES: [P3; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

    fn ell(hole: bool) -> Tri {
        let p = Profile {
            outer: vec![[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 3.], [0., 3.]],
            holes: if hole {
                vec![vec![[2., 0.25], [3., 0.25], [3., 0.75], [2., 0.75]]]
            } else {
                vec![]
            },
        };
        let mut t = Tri {
            closed: true,
            ..Default::default()
        };
        t.append(
            &extrude(&p, [0., 0., 1.], 2.0).0,
            &Mat4::translation([2_600_000.0, 1_200_000.0, 400.0]).mul(&Mat4::rot_z(0.4)),
        );
        t
    }

    #[test]
    fn volume_and_surface_far_from_the_origin() {
        let (v, s) = solid(&ell(false), 1, &AXES).unwrap();
        assert!(
            (v - 12.0).abs() < 1e-6 && (s - 40.0).abs() < 1e-6,
            "{v} {s}"
        );
        let (v, s) = solid(&ell(true), 1, &AXES).unwrap();
        assert!(
            (v - 11.0).abs() < 1e-6 && (s - 45.0).abs() < 1e-6,
            "{v} {s}"
        );
    }

    #[test]
    fn open_and_overlapping_meshes_have_no_volume() {
        let mut t = ell(false);
        t.idx.truncate(t.idx.len() - 3);
        assert_eq!(solid(&t, 1, &AXES), Err("open_mesh"));
        let mut two = ell(false);
        two.append(&ell(false), &Mat4::translation([0.5, 0.0, 0.0]));
        assert_eq!(solid(&two, 2, &AXES), Err("overlap"));
        let mut apart = ell(false);
        apart.append(&ell(false), &Mat4::translation([0.0, 0.0, 2.0]));
        assert!((solid(&apart, 2, &AXES).unwrap().0 - 24.0).abs() < 1e-6);
    }

    #[test]
    fn quantity_names_in_several_languages() {
        assert_eq!(plain("Netto-Volumen"), "nettovolumen");
        assert!(is_gross("Volume brut") && is_gross("GrossVolume") && !is_gross("NetVolume"));
        assert!(standard_set("Qto_WallBaseQuantities") && standard_set("BaseQuantities"));
        assert_eq!(set_name("#123"), "");
        assert_eq!(set_name("#1a"), "#1a");
    }
}
