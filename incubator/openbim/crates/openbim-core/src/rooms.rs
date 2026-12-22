use crate::geom::{cross, sub, Tri, P3};
use crate::ifc::{body_shape, element_props, element_quantities, space_mesh, Model};
use crate::quantities::{inexact, l, pick, plain, solid, text};
use crate::sheet::{round6, Cell, Table};
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

const AREA: &[&str] = &[
    "netfloorarea",
    "nettogrundfläche",
    "nettobodenfläche",
    "nettoraumfläche",
    "netarea",
    "nettofläche",
    "surfacenette",
    "areanetta",
    "grossfloorarea",
    "bruttogrundfläche",
    "bruttobodenfläche",
    "grossarea",
    "bruttofläche",
    "surfacebrute",
    "arealorda",
    "floorarea",
    "bodenfläche",
    "grundfläche",
    "raumfläche",
    "area",
    "fläche",
    "flaeche",
    "surface",
    "superficie",
    "oppervlakte",
    "gsabimarea",
];
const HEIGHT: &[&str] = &[
    "finishceilingheight",
    "clearheight",
    "netheight",
    "lichtehöhe",
    "lichteraumhöhe",
    "height",
    "höhe",
    "hoehe",
    "raumhöhe",
    "hauteur",
    "altezza",
    "altura",
    "hoogte",
];
const VOLUME: &[&str] = &[
    "netvolume",
    "nettovolumen",
    "volumenet",
    "volumenetto",
    "grossvolume",
    "bruttovolumen",
    "volumebrut",
    "volumelordo",
    "volume",
    "volumen",
    "inhalt",
];

const WORLD: [P3; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Amount {
    pub value: Option<f64>,
    pub calculated: bool,
    pub basis: String,
    pub missing: Option<&'static str>,
}

impl Amount {
    fn none(why: &'static str) -> Amount {
        Amount {
            missing: Some(why),
            ..Default::default()
        }
    }
    fn calc(value: f64) -> Amount {
        Amount {
            value: Some(value),
            calculated: true,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Room {
    pub model: String,
    pub index: usize,
    pub guid: String,
    pub number: String,
    pub name: String,
    pub usage: String,
    pub storey: String,
    #[serde(skip)]
    pub elevation: Option<f64>,
    pub area: Amount,
    pub height: Amount,
    pub volume: Amount,
    pub conflict: bool,
    pub whole: bool,
    pub elements: Vec<u32>,
}

// Vertical walls, level floor and ceiling: volume equals floor area times height
fn prism(t: &Tri, volume: f64) -> Option<(f64, f64)> {
    let o = t.pos[*t.idx.first()? as usize];
    let (mut lo, mut hi, mut down) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
    for c in t.idx.as_chunks::<3>().0 {
        let [a, b, c] = c.map(|i| sub(t.pos[i as usize], o));
        for p in [a, b, c] {
            lo = lo.min(p[2]);
            hi = hi.max(p[2]);
        }
        down += cross(sub(b, a), sub(c, a))[2].abs() / 4.0;
    }
    let h = hi - lo;
    (h > 1e-6 && (down * h - volume).abs() <= 1e-5 * volume).then_some((down, h))
}

fn measured(m: &Model, id: u64) -> [Amount; 3] {
    let (t, info) = space_mesh(m, id);
    let body = match inexact(&info, &[]) {
        Some(r) => Err(r),
        None => solid(&t, body_shape(m, id).items, &WORLD),
    };
    match body {
        Err(r) => [Amount::none(r), Amount::none(r), Amount::none(r)],
        Ok((v, _)) => match prism(&t, v) {
            Some((a, h)) => [Amount::calc(a), Amount::calc(h), Amount::calc(v)],
            None => [
                Amount::none("shape"),
                Amount::none("shape"),
                Amount::calc(v),
            ],
        },
    }
}

pub fn list(m: &Model) -> Vec<Room> {
    m.spatial
        .iter()
        .enumerate()
        .filter(|(_, n)| n.ty == "IFCSPACE")
        .map(|(index, n)| {
            let all: Vec<_> = element_quantities(m, n.id)
                .into_iter()
                .filter(|q| q.value.is_some_and(|v| v > 0.0))
                .collect();
            let mut conflict = false;
            let mut calc: Option<[Amount; 3]> = None;
            let [area, height, volume] = [("area", AREA), ("length", HEIGHT), ("volume", VOLUME)]
                .map(|(kind, names)| {
                    pick(&all, kind, names).map(|(q, v, differs)| {
                        conflict |= differs;
                        Amount {
                            value: Some(v),
                            basis: q.name.clone(),
                            ..Default::default()
                        }
                    })
                });
            let mut or = |a: Option<Amount>, k: usize| {
                a.unwrap_or_else(|| calc.get_or_insert_with(|| measured(m, n.id))[k].clone())
            };
            let (area, height, volume) = (or(area, 0), or(height, 1), or(volume, 2));
            let mut storey = n.parent;
            for _ in 0..16 {
                match storey {
                    Some(s) if m.spatial[s].ty != "IFCBUILDINGSTOREY" => {
                        storey = m.spatial[s].parent
                    }
                    _ => break,
                }
            }
            let storey = storey
                .map(|s| &m.spatial[s])
                .filter(|s| s.ty == "IFCBUILDINGSTOREY");
            let usage = m
                .file
                .get(n.id)
                .and_then(|e| crate::ifc::s(e.args.get(4)))
                .or_else(|| {
                    element_props(m, n.id)
                        .into_iter()
                        .find(|p| plain(&p.name) == "occupancytype")
                        .and_then(|p| text(&p.value))
                });
            Room {
                model: String::new(),
                index,
                guid: n.guid.clone(),
                number: n.name.trim().to_string(),
                name: n.long_name.as_deref().and_then(text).unwrap_or_default(),
                usage: usage.unwrap_or_default(),
                storey: storey.and_then(|s| text(&s.name)).unwrap_or_default(),
                elevation: storey.and_then(|s| s.elevation),
                area,
                height,
                volume,
                conflict,
                whole: n.children.iter().any(|c| m.spatial[*c].ty == "IFCSPACE"),
                elements: n.elements.clone(),
            }
        })
        .collect()
}

fn natural(a: &str, b: &str) -> Ordering {
    let parts = |s: &str| {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.to_lowercase().chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((x, t)) if *x == d => t.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    };
    let (x, y) = (parts(a), parts(b));
    for (p, q) in x.iter().zip(&y) {
        let o = if p.0 && q.0 {
            let (m, n) = (p.1.trim_start_matches('0'), q.1.trim_start_matches('0'));
            m.len().cmp(&n.len()).then_with(|| m.cmp(n))
        } else {
            p.1.cmp(&q.1)
        };
        if o.is_ne() {
            return o;
        }
    }
    x.len().cmp(&y.len()).then_with(|| a.cmp(b))
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Rooms {
    pub rooms: Vec<Room>,
    pub twice: usize,
}

pub fn collect(sources: &[(&str, &[Room])]) -> Rooms {
    let mut rooms: Vec<Room> = sources
        .iter()
        .flat_map(|(id, l)| {
            l.iter().map(|r| Room {
                model: id.to_string(),
                ..r.clone()
            })
        })
        .collect();
    let mut levels: HashMap<String, f64> = HashMap::new();
    for r in &rooms {
        if let Some(z) = r.elevation {
            let e = levels.entry(r.storey.clone()).or_insert(z);
            *e = e.min(z);
        }
    }
    let level = |r: &Room| levels.get(&r.storey).copied().unwrap_or(f64::MAX);
    rooms.sort_by(|a, b| {
        level(a)
            .total_cmp(&level(b))
            .then_with(|| a.storey.cmp(&b.storey))
            .then_with(|| natural(&a.number, &b.number))
            .then_with(|| natural(&a.name, &b.name))
            .then_with(|| a.guid.cmp(&b.guid))
    });
    let mut seen: HashMap<&str, &str> = HashMap::new();
    let mut twice: HashSet<&str> = HashSet::new();
    for r in &rooms {
        if let Some(m) = seen.insert(&r.guid, &r.model) {
            if m != r.model {
                twice.insert(&r.guid);
            }
        }
    }
    let twice = twice.len();
    Rooms { rooms, twice }
}

fn source(a: &Amount, de: bool) -> String {
    match a.value {
        None => String::new(),
        Some(_) if a.calculated => l(de, "calculated", "berechnet"),
        Some(_) => format!("{}: {}", l(de, "from the file", "aus der Datei"), a.basis),
    }
}

fn number(v: Option<f64>) -> Cell {
    v.map_or_else(|| "".into(), |v| Cell::Num(round6(v)))
}

pub fn table(r: &[Room], models: &HashMap<String, String>, de: bool) -> Table {
    let from = |t: String| format!("{t}: {}", l(de, "source", "Herkunft"));
    let (area, height) = (l(de, "Area", "Fläche"), l(de, "Height", "Höhe"));
    let volume = l(de, "Volume", "Volumen");
    Table {
        name: l(de, "Rooms", "Räume"),
        headers: vec![
            l(de, "Storey", "Geschoss"),
            l(de, "Number", "Nummer"),
            "Name".into(),
            l(de, "Usage", "Nutzung"),
            format!("{area} [m2]"),
            from(area),
            format!("{height} [m]"),
            from(height),
            format!("{volume} [m3]"),
            from(volume),
            l(de, "Elements", "Bauteile"),
            l(de, "Model", "Modell"),
            "GlobalId".into(),
        ],
        rows: r
            .iter()
            .map(|r| {
                vec![
                    r.storey.clone().into(),
                    r.number.clone().into(),
                    r.name.clone().into(),
                    r.usage.clone().into(),
                    number(r.area.value),
                    source(&r.area, de).into(),
                    number(r.height.value),
                    source(&r.height, de).into(),
                    number(r.volume.value),
                    source(&r.volume, de).into(),
                    r.elements.len().into(),
                    models.get(&r.model).cloned().unwrap_or_default().into(),
                    r.guid.clone().into(),
                ]
            })
            .collect(),
    }
}

pub fn storey_table(r: &[Room], de: bool) -> Table {
    let mut t = Table {
        name: l(de, "Storeys", "Geschosse"),
        headers: vec![l(de, "Storey", "Geschoss"), l(de, "Rooms", "Räume")],
        rows: Vec::new(),
    };
    for (m, u) in [
        (l(de, "Area", "Fläche"), "m2"),
        (l(de, "Volume", "Volumen"), "m3"),
    ] {
        t.headers.extend([
            format!("{m} {} [{u}]", l(de, "from the file", "aus der Datei")),
            format!("{m} {} [{u}]", l(de, "calculated", "berechnet")),
            format!("{m}: {}", l(de, "without a value", "ohne Wert")),
        ]);
    }
    let line = |name: String, r: &[Room]| {
        let mut c: Vec<Cell> = vec![name.into(), r.len().into()];
        for get in [|r: &Room| r.area.clone(), |r: &Room| r.volume.clone()] {
            for calculated in [false, true] {
                let v: Vec<f64> = r
                    .iter()
                    .map(get)
                    .filter(|a| a.calculated == calculated)
                    .filter_map(|a| a.value)
                    .collect();
                c.push(number((!v.is_empty()).then(|| v.iter().sum())));
            }
            c.push(r.iter().filter(|r| get(r).value.is_none()).count().into());
        }
        c
    };
    for g in r.chunk_by(|a, b| a.storey == b.storey) {
        let name = match g[0].storey.as_str() {
            "" => l(de, "(not set)", "(nicht gesetzt)"),
            s => s.into(),
        };
        t.rows.push(line(name, g));
    }
    t.rows.push(line("Total".into(), r));
    t
}
