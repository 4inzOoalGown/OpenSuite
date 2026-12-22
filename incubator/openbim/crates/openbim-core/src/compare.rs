use crate::geom::{fnv, Tri, FNV0};
use crate::ifc::{element_props, materials, Element, Model};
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ref {
    pub guid: String,
    pub name: String,
    pub category: String,
    pub index: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Diff {
    pub added: Vec<Ref>,
    pub removed: Vec<Ref>,
    pub changed: Vec<Changed>,
    pub unchanged: usize,
    pub duplicate_guids_old: Vec<String>,
    pub duplicate_guids_new: Vec<String>,
    pub ms: f64,
}

pub fn geometry_hash(t: &Tri) -> u64 {
    let mut q: Vec<[i64; 3]> = t
        .pos
        .iter()
        .map(|p| {
            [
                (p[0] * 1000.0).round() as i64,
                (p[1] * 1000.0).round() as i64,
                (p[2] * 1000.0).round() as i64,
            ]
        })
        .collect();
    q.sort_unstable();
    q.dedup();
    let mut h = FNV0;
    for p in &q {
        for c in p {
            fnv(&mut h, &c.to_le_bytes());
        }
    }
    fnv(&mut h, &(t.idx.len() as u64).to_le_bytes());
    h
}

fn attrs(m: &Model, e: &Element) -> BTreeMap<String, String> {
    let mut a = BTreeMap::new();
    a.insert("Name".into(), e.name.clone());
    a.insert("Class".into(), e.ty.clone());
    a.insert(
        "ObjectType".into(),
        e.object_type.clone().unwrap_or_default(),
    );
    a.insert("Tag".into(), e.tag.clone().unwrap_or_default());
    a.insert("Type".into(), e.type_name.clone().unwrap_or_default());
    a.insert(
        "Storey".into(),
        e.storey
            .map(|s| m.spatial[s].name.clone())
            .unwrap_or_default(),
    );
    a.insert("Material".into(), materials(m, e.id).join(", "));
    for p in element_props(m, e.id) {
        a.insert(format!("{}.{}", p.set, p.name), p.value);
    }
    a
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

pub fn diff(old: &Model, new: &Model) -> Diff {
    let t0 = std::time::Instant::now();
    let (io, dup_o) = index(old);
    let (inew, dup_n) = index(new);
    let mut d = Diff {
        duplicate_guids_old: dup_o,
        duplicate_guids_new: dup_n,
        ..Default::default()
    };
    for (i, e) in new.elements.iter().enumerate() {
        if !io.contains_key(e.guid.as_str()) {
            d.added.push(Ref {
                guid: e.guid.clone(),
                name: e.name.clone(),
                category: e.category.clone(),
                index: i as u32,
            });
        }
    }
    for (i, e) in old.elements.iter().enumerate() {
        let Some(&j) = inew.get(e.guid.as_str()) else {
            d.removed.push(Ref {
                guid: e.guid.clone(),
                name: e.name.clone(),
                category: e.category.clone(),
                index: i as u32,
            });
            continue;
        };
        let n = &new.elements[j];
        let (mo, mn) = (&old.meshes[i], &new.meshes[j]);
        let geometry = geometry_hash(mo) != geometry_hash(mn);
        let moved = if geometry && !mo.pos.is_empty() && !mn.pos.is_empty() {
            let (a, b) = (mo.aabb().center(), mn.aabb().center());
            Some(crate::geom::len(crate::geom::sub(a, b)))
        } else {
            None
        };
        let (ao, an) = (attrs(old, e), attrs(new, n));
        let mut changes = Vec::new();
        for (k, v) in &ao {
            match an.get(k) {
                Some(w) if w == v => {}
                Some(w) => changes.push(Change {
                    field: k.clone(),
                    old: v.clone(),
                    new: w.clone(),
                }),
                None => changes.push(Change {
                    field: k.clone(),
                    old: v.clone(),
                    new: String::new(),
                }),
            }
        }
        for (k, w) in &an {
            if !ao.contains_key(k) {
                changes.push(Change {
                    field: k.clone(),
                    old: String::new(),
                    new: w.clone(),
                });
            }
        }
        if geometry || !changes.is_empty() {
            d.changed.push(Changed {
                guid: e.guid.clone(),
                name: n.name.clone(),
                category: n.category.clone(),
                old_index: i as u32,
                new_index: j as u32,
                geometry,
                moved,
                changes,
            });
        } else {
            d.unchanged += 1;
        }
    }
    d.ms = t0.elapsed().as_secs_f64() * 1000.0;
    d
}
