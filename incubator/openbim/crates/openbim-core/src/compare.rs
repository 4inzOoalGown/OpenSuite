use crate::geom::{cross, dot, len, sub, Mat4, Tri, P3};
use crate::ifc::{element_placement, element_props, materials, Element, Model};
use crate::quantities::set_name;
use crate::sheet::{Cell, Table};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub field: String,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Changed {
    pub guid: String,
    pub name: String,
    pub category: String,
    pub old_index: u32,
    pub new_index: u32,
    pub geometry: bool,
    pub moved: Option<f64>,
    pub changes: Vec<Change>,
    pub kinds: Vec<String>,
    pub rotated: bool,
    pub storey: String,
    pub old_size: Option<P3>,
    pub new_size: Option<P3>,
    pub old_center: Option<P3>,
    pub new_center: Option<P3>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ref {
    pub guid: String,
    pub name: String,
    pub category: String,
    pub index: u32,
    pub storey: String,
}

pub const KINDS: &[&str] = &["geometry", "position", "storey", "properties"];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Tolerance {
    pub length: f64,
    pub number: f64,
}

impl Default for Tolerance {
    fn default() -> Tolerance {
        Tolerance {
            length: 0.001,
            number: 0.0001,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Diff {
    pub added: Vec<Ref>,
    pub removed: Vec<Ref>,
    pub changed: Vec<Changed>,
    pub unchanged: usize,
    pub duplicate_guids_old: Vec<String>,
    pub duplicate_guids_new: Vec<String>,
    pub not_comparable: usize,
    pub storeys: Vec<Change>,
    pub ms: f64,
}

type Points = Vec<P3>;

fn used_points(t: &Tri) -> Points {
    let mut seen = vec![false; t.pos.len()];
    for i in &t.idx {
        seen[*i as usize] = true;
    }
    t.pos
        .iter()
        .zip(seen)
        .filter(|(_, s)| *s)
        .map(|(p, _)| *p)
        .collect()
}

fn covers(a: &[P3], b: &[P3], tol: f64) -> bool {
    let o = a.first().copied().unwrap_or_default();
    let cell = |p: P3| sub(p, o).map(|x| (x / tol).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<P3>> = HashMap::new();
    for p in a {
        let l = grid.entry(cell(*p)).or_default();
        if !l.contains(p) {
            l.push(*p);
        }
    }
    b.iter().all(|p| {
        let c = cell(*p);
        (-1..=1).any(|x| {
            (-1..=1).any(|y| {
                (-1..=1).any(|z| {
                    let k = [
                        c[0].saturating_add(x),
                        c[1].saturating_add(y),
                        c[2].saturating_add(z),
                    ];
                    grid.get(&k)
                        .is_some_and(|l| l.iter().any(|q| len(sub(*p, *q)) <= tol))
                })
            })
        })
    })
}

fn same_points(a: &[P3], b: &[P3], offset: P3, tol: f64) -> bool {
    let b: Points = b.iter().map(|p| sub(*p, offset)).collect();
    if a.len() == b.len() && a.iter().zip(&b).all(|(p, q)| len(sub(*p, *q)) <= tol) {
        return true;
    }
    covers(a, &b, tol) && covers(&b, a, tol)
}

fn surface(t: &Tri) -> (f64, f64) {
    let (mut area, mut edges) = (0.0, 0.0);
    for c in t.idx.as_chunks::<3>().0 {
        let [a, b, c] = c.map(|i| t.pos[i as usize]);
        let (u, v) = (sub(b, a), sub(c, a));
        area += len(cross(u, v)) / 2.0;
        edges += len(u) + len(v) + len(sub(c, b));
    }
    (area, edges)
}

fn same_surface(a: &Tri, b: &Tri, tol: f64) -> bool {
    if a.idx == b.idx {
        return true;
    }
    let ((x, ex), (y, ey)) = (surface(a), surface(b));
    (x - y).abs() <= tol * ex.max(ey) + 1e-6 * x.max(y)
}

fn local(points: &[P3], m: &Mat4) -> Points {
    let o = m.origin();
    let ax = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|v| m.apply_dir(v));
    points
        .iter()
        .map(|p| {
            let d = sub(*p, o);
            ax.map(|a| dot(d, a))
        })
        .collect()
}

#[derive(Default)]
struct Moved {
    world: bool,
    geometry: bool,
    position: bool,
    rotated: bool,
    distance: Option<f64>,
}

fn compare_mesh(a: &Tri, b: &Tri, pa: &Mat4, pb: &Mat4, tol: f64) -> Moved {
    if a.idx.is_empty() || b.idx.is_empty() {
        let c = a.idx.is_empty() != b.idx.is_empty();
        return Moved {
            world: c,
            geometry: c,
            ..Default::default()
        };
    }
    let (ua, ub) = (used_points(a), used_points(b));
    let surface = same_surface(a, b, tol);
    if surface && same_points(&ua, &ub, [0.0; 3], tol) {
        return Moved::default();
    }
    let d = sub(b.aabb().center(), a.aabb().center());
    let mut out = Moved {
        world: true,
        distance: Some(len(d)),
        ..Default::default()
    };
    if surface && same_points(&ua, &ub, d, tol) {
        out.position = true;
    } else if surface && same_points(&local(&ua, pa), &local(&ub, pb), [0.0; 3], tol) {
        out.position = true;
        out.rotated = true;
    } else {
        out.geometry = true;
        out.position = len(sub(pa.origin(), pb.origin())) > tol;
    }
    out
}

fn number(m: &Model, kind: &str, v: &str) -> Option<f64> {
    let k = match kind {
        "lengthmeasure" | "positivelengthmeasure" | "nonnegativelengthmeasure" => m.unit.scale,
        "areameasure" => m.area_scale,
        "volumemeasure" => m.volume_scale,
        "real" | "quantity_length" | "quantity_area" | "quantity_volume" | "quantity_weight"
        | "quantity_time" => 1.0,
        "countmeasure" | "descriptivemeasure" => return None,
        k if k.ends_with("measure") => 1.0,
        _ => return None,
    };
    v.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .map(|x| x * k)
}

#[derive(Default, PartialEq)]
struct Attr {
    text: String,
    num: Option<f64>,
}

impl Attr {
    fn same(&self, o: &Attr, tol: f64) -> bool {
        match (self.num, o.num) {
            (Some(a), Some(b)) => (a - b).abs() <= tol * a.abs().max(b.abs()) + 1e-6,
            _ => self.text == o.text,
        }
    }
}

fn attrs(m: &Model, e: &Element) -> BTreeMap<String, Attr> {
    let mut a: BTreeMap<String, Vec<(String, Option<f64>)>> = BTreeMap::new();
    for (k, v) in [
        ("Name", e.name.clone()),
        ("Class", e.ty.clone()),
        ("ObjectType", e.object_type.clone().unwrap_or_default()),
        ("PredefinedType", e.predefined.clone().unwrap_or_default()),
        ("Tag", e.tag.clone().unwrap_or_default()),
        ("Type", e.type_name.clone().unwrap_or_default()),
        ("Material", materials(m, e.id).join(", ")),
    ] {
        a.insert(k.into(), vec![(v, None)]);
    }
    for p in element_props(m, e.id) {
        let set = set_name(&p.set);
        let key = if set.is_empty() {
            p.name
        } else {
            format!("{set}.{}", p.name)
        };
        let num = number(m, &p.kind, &p.value);
        a.entry(key).or_default().push((p.value, num));
    }
    a.into_iter()
        .map(|(k, mut v)| {
            v.sort_by(|x, y| x.0.cmp(&y.0));
            v.dedup_by(|x, y| x.0 == y.0);
            let num = if v.len() == 1 { v[0].1 } else { None };
            let text = v.into_iter().map(|x| x.0).collect::<Vec<_>>().join(" | ");
            (k, Attr { text, num })
        })
        .collect()
}

fn storey_name(m: &Model, e: &Element) -> String {
    e.storey
        .map(|s| m.spatial[s].name.trim().to_string())
        .unwrap_or_default()
}

fn storey_changes(old: &Model, new: &Model, tol: f64) -> Vec<Change> {
    let list = |m: &Model| -> BTreeMap<String, (String, Option<f64>)> {
        m.spatial
            .iter()
            .filter(|s| s.ty == "IFCBUILDINGSTOREY" && !s.guid.is_empty())
            .map(|s| (s.guid.clone(), (s.name.trim().to_string(), s.elevation)))
            .collect()
    };
    let n = list(new);
    let mut out = Vec::new();
    for (guid, (name, z)) in list(old) {
        let Some((name2, z2)) = n.get(&guid) else {
            continue;
        };
        if name != *name2 {
            out.push(Change {
                field: "Name".into(),
                old: name,
                new: name2.clone(),
            });
        }
        let (a, b) = (z.unwrap_or(0.0), z2.unwrap_or(0.0));
        if (a - b).abs() > tol {
            out.push(Change {
                field: name2.clone(),
                old: format!("{a:.3} m"),
                new: format!("{b:.3} m"),
            });
        }
    }
    out
}

fn openings(m: &Model) -> HashMap<u32, Points> {
    let mut o: HashMap<u32, Points> = HashMap::new();
    for (i, b) in &m.openings {
        if !b.is_empty() {
            o.entry(*i).or_default().extend([b.min, b.max]);
        }
    }
    o
}

fn opening_text(p: &[P3]) -> String {
    let mut l: Vec<String> = p
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[a, b]| {
            let s = sub(*b, *a);
            format!(
                "{:.3} × {:.3} × {:.3} m ({:.3} / {:.3} / {:.3})",
                s[0],
                s[1],
                s[2],
                (a[0] + b[0]) / 2.0,
                (a[1] + b[1]) / 2.0,
                (a[2] + b[2]) / 2.0
            )
        })
        .collect();
    l.sort();
    if l.is_empty() {
        return "0".into();
    }
    format!("{}: {}", l.len(), l.join("; "))
}

fn exact(e: &Element) -> bool {
    e.geom.kind == "mesh"
        && !e
            .geom
            .notes
            .iter()
            .any(|n| n.starts_with("boolean_") || n == "sweep_parameters_ignored")
}

fn index(m: &Model) -> (HashMap<&str, usize>, Vec<String>) {
    let mut idx = HashMap::new();
    let mut dup = Vec::new();
    for (i, e) in m.elements.iter().enumerate() {
        if idx.insert(e.guid.as_str(), i).is_some() {
            dup.push(e.guid.clone());
        }
    }
    (idx, dup)
}

fn reference(m: &Model, i: usize) -> Ref {
    let e = &m.elements[i];
    Ref {
        guid: e.guid.clone(),
        name: e.name.clone(),
        category: e.category.clone(),
        index: i as u32,
        storey: storey_name(m, e),
    }
}

pub fn diff(old: &Model, new: &Model) -> Diff {
    diff_with(old, new, &Tolerance::default())
}

pub fn diff_with(old: &Model, new: &Model, tol: &Tolerance) -> Diff {
    let t0 = std::time::Instant::now();
    let length = tol.length.max(1e-6);
    let (io, dup_o) = index(old);
    let (inew, dup_n) = index(new);
    let (oo, on) = (openings(old), openings(new));
    let mut d = Diff {
        duplicate_guids_old: dup_o,
        duplicate_guids_new: dup_n,
        storeys: storey_changes(old, new, length),
        ..Default::default()
    };
    for (i, e) in new.elements.iter().enumerate() {
        if !io.contains_key(e.guid.as_str()) {
            d.added.push(reference(new, i));
        }
    }
    for (i, e) in old.elements.iter().enumerate() {
        let Some(&j) = inew.get(e.guid.as_str()) else {
            d.removed.push(reference(old, i));
            continue;
        };
        let n = &new.elements[j];
        let (mo, mn) = (&old.meshes[i], &new.meshes[j]);
        d.not_comparable += !(exact(e) && exact(n)) as usize;
        let mut g = compare_mesh(
            mo,
            mn,
            &element_placement(old, e.id),
            &element_placement(new, n.id),
            length,
        );
        let mut changes = Vec::new();
        let none = Vec::new();
        let (a, b) = (
            oo.get(&(i as u32)).unwrap_or(&none),
            on.get(&(j as u32)).unwrap_or(&none),
        );
        let shift = if g.position && !g.geometry && !g.rotated {
            sub(mn.aabb().center(), mo.aabb().center())
        } else {
            [0.0; 3]
        };
        if a.len() != b.len() || (!g.rotated && !same_points(a, b, shift, length)) {
            g.geometry = true;
            changes.push(Change {
                field: "Openings".into(),
                old: opening_text(a),
                new: opening_text(b),
            });
        }
        let (so, sn) = (storey_name(old, e), storey_name(new, n));
        let same_storey = so == sn
            || matches!((e.storey, n.storey), (Some(x), Some(y))
                if !old.spatial[x].guid.is_empty() && old.spatial[x].guid == new.spatial[y].guid);
        let storey = !same_storey;
        if storey {
            changes.push(Change {
                field: "Storey".into(),
                old: so,
                new: sn.clone(),
            });
        }
        let before = changes.len();
        let (ao, an) = (attrs(old, e), attrs(new, n));
        let empty = Attr::default();
        for k in ao.keys().chain(an.keys().filter(|k| !ao.contains_key(*k))) {
            let (v, w) = (ao.get(k).unwrap_or(&empty), an.get(k).unwrap_or(&empty));
            if !v.same(w, tol.number) {
                changes.push(Change {
                    field: k.clone(),
                    old: v.text.clone(),
                    new: w.text.clone(),
                });
            }
        }
        let flags = [g.geometry, g.position, storey, changes.len() > before];
        if flags.contains(&true) {
            let size = |t: &Tri| (g.world && !t.idx.is_empty()).then(|| t.aabb().size());
            let center = |t: &Tri| (g.world && !t.idx.is_empty()).then(|| t.aabb().center());
            d.changed.push(Changed {
                guid: e.guid.clone(),
                name: n.name.clone(),
                category: n.category.clone(),
                old_index: i as u32,
                new_index: j as u32,
                geometry: g.geometry || g.position,
                moved: g.distance,
                kinds: KINDS
                    .iter()
                    .zip(flags)
                    .filter(|(_, f)| *f)
                    .map(|(k, _)| k.to_string())
                    .collect(),
                rotated: g.rotated,
                storey: sn,
                old_size: size(mo),
                new_size: size(mn),
                old_center: center(mo),
                new_center: center(mn),
                changes,
            });
        } else {
            d.unchanged += 1;
        }
    }
    d.ms = t0.elapsed().as_secs_f64() * 1000.0;
    d
}

fn l(de: bool, en: &str, d: &str) -> String {
    if de { d } else { en }.to_string()
}

fn kind_title(k: &str, de: bool) -> String {
    match k {
        "added" => l(de, "Added", "Neu"),
        "removed" => l(de, "Removed", "Entfernt"),
        "geometry" => l(de, "Geometry", "Geometrie"),
        "position" => l(de, "Position", "Lage"),
        "storey" => l(de, "Storey", "Geschoss"),
        _ => l(de, "Properties", "Eigenschaften"),
    }
}

fn p3(p: &Option<P3>, sep: &str) -> String {
    p.map(|v| v.map(|x| format!("{:.3}", x + 0.0)).join(sep))
        .unwrap_or_default()
}

pub fn table(d: &Diff, only: Option<&std::collections::HashSet<String>>, de: bool) -> Table {
    let mut t = Table {
        name: l(de, "Changes", "Änderungen"),
        headers: vec![
            l(de, "Change", "Änderung"),
            "GlobalId".into(),
            "Name".into(),
            l(de, "Category", "Kategorie"),
            l(de, "Storey", "Geschoss"),
            l(de, "Field", "Feld"),
            l(de, "Old", "Alt"),
            l(de, "New", "Neu"),
        ],
        rows: Vec::new(),
    };
    let take = |g: &str| only.is_none_or(|o| o.contains(g));
    let mut push = |kind: &str, r: [&str; 4], field: String, old: String, new: String| {
        let [guid, name, category, storey] = r;
        t.rows.push(vec![
            Cell::Text(kind_title(kind, de)),
            guid.into(),
            name.into(),
            crate::report::category(category, de).into(),
            storey.into(),
            field.into(),
            old.into(),
            new.into(),
        ]);
    };
    for (k, list) in [("added", &d.added), ("removed", &d.removed)] {
        for x in list.iter().filter(|x| take(&x.guid)) {
            push(
                k,
                [&x.guid, &x.name, &x.category, &x.storey],
                String::new(),
                String::new(),
                String::new(),
            );
        }
    }
    for x in d.changed.iter().filter(|x| take(&x.guid)) {
        let r = [
            x.guid.as_str(),
            x.name.as_str(),
            x.category.as_str(),
            x.storey.as_str(),
        ];
        let has = |k: &str| x.kinds.iter().any(|y| y == k);
        let opening = x.changes.iter().any(|c| c.field == "Openings");
        if has("geometry") && (x.old_size != x.new_size || !opening) {
            push(
                "geometry",
                r,
                l(de, "Bounding box [m]", "Hüllquader [m]"),
                p3(&x.old_size, " × "),
                p3(&x.new_size, " × "),
            );
        }
        if has("position") {
            let mut f = l(de, "Centre X / Y / Z [m]", "Mitte X / Y / Z [m]");
            if x.rotated {
                f.push_str(&l(de, ", rotated", ", gedreht"));
            }
            push(
                "position",
                r,
                f,
                p3(&x.old_center, " / "),
                p3(&x.new_center, " / "),
            );
        }
        for c in &x.changes {
            let (k, f) = match c.field.as_str() {
                "Openings" => ("geometry", l(de, "Openings", "Öffnungen")),
                "Storey" => ("storey", l(de, "Storey", "Geschoss")),
                f => ("properties", f.to_string()),
            };
            push(k, r, f, c.old.clone(), c.new.clone());
        }
    }
    t
}
