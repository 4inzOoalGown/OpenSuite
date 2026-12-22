use crate::analysis::{natural_cmp, Analysis};
use crate::install::planned_m;
use crate::model::*;
use crate::pdf;
use crate::reports::{label, n, status, t, Table};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

struct Unit<'a> {
    label: String,
    drum: &'a Drum,
    mm: i64,
}

fn mm(m: f64) -> i64 {
    (m.clamp(0.0, 1e9) * 1000.0).round() as i64
}

fn metres(mm: i64) -> f64 {
    mm as f64 / 1000.0
}

fn units(p: &Project) -> Vec<Unit<'_>> {
    p.drums
        .iter()
        .flat_map(|d| {
            d.labels().into_iter().map(move |label| Unit {
                label,
                drum: d,
                mm: mm(d.length_m),
            })
        })
        .take(MAX_DRUMS)
        .collect()
}

fn needed(p: &Project, a: &Analysis, i: usize) -> Option<i64> {
    let c = &p.cables[i];
    let stored = || {
        c.route
            .as_ref()
            .filter(|_| c.status != Status::Planned)
            .map(|r| r.length_m)
    };
    c.actual_m()
        .or_else(|| planned_m(a, i))
        .or_else(stored)
        .map(mm)
}

fn free(c: &Cable) -> bool {
    c.status == Status::Planned && (c.drum.trim().is_empty() || c.drum_auto)
}

fn index_of(units: &[Unit]) -> HashMap<String, usize> {
    units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.label.to_lowercase(), i))
        .collect()
}

fn best(set: &mut BTreeSet<(i64, usize)>, need: i64) -> Option<usize> {
    let &(rest, u) = set.range((need, 0)..).next()?;
    set.remove(&(rest, u));
    set.insert((rest - need, u));
    Some(u)
}

struct Fit {
    unit: Vec<Option<usize>>,
    open: Vec<usize>,
    missing: Vec<usize>,
}

// Best fit decreasing
fn fit(p: &Project, a: &Analysis, units: &[Unit], keep: bool) -> Fit {
    let at = index_of(units);
    let mut rest: Vec<i64> = units.iter().map(|u| u.mm).collect();
    let mut kept: Vec<(i64, usize, usize)> = Vec::new();
    let mut todo: Vec<(i64, usize)> = Vec::new();
    for (i, c) in p.cables.iter().enumerate() {
        let Some(need) = needed(p, a, i) else {
            continue;
        };
        let here = at.get(&c.drum.trim().to_lowercase()).copied();
        match here {
            Some(u) if !free(c) => rest[u] -= need,
            Some(u) if keep && units[u].drum.type_id == c.type_id => {
                rest[u] -= need;
                kept.push((need, i, u));
            }
            _ if free(c) => todo.push((need, i)),
            _ => {}
        }
    }
    let over: Vec<bool> = rest.iter().map(|&r| r < 0).collect();
    let mut unit = vec![None; p.cables.len()];
    for (need, i, u) in kept {
        if over[u] {
            rest[u] += need;
            todo.push((need, i));
        } else {
            unit[i] = Some(u);
        }
    }
    let moved = todo.iter().map(|x| x.1).collect();
    todo.sort_by(|x, y| {
        y.0.cmp(&x.0)
            .then_with(|| natural_cmp(&p.cables[x.1].tag, &p.cables[y.1].tag))
            .then(x.1.cmp(&y.1))
    });
    let mut sets: HashMap<&str, BTreeSet<(i64, usize)>> = HashMap::new();
    for (i, u) in units.iter().enumerate() {
        sets.entry(u.drum.type_id.as_str())
            .or_default()
            .insert((rest[i], i));
    }
    let mut out = Fit {
        unit,
        open: moved,
        missing: Vec::new(),
    };
    for (need, i) in todo {
        let u = sets
            .get_mut(p.cables[i].type_id.as_str())
            .and_then(|s| best(s, need));
        out.unit[i] = u;
        if u.is_none() {
            out.missing.push(i);
        }
    }
    out
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Assigned {
    pub assigned: usize,
    pub missing: usize,
    pub changed: usize,
}

pub fn assign(p: &mut Project, a: &Analysis) -> Assigned {
    let mut res = Assigned::default();
    let new: Vec<(usize, String)> = {
        let units = units(p);
        let f = fit(p, a, &units, false);
        res.missing = f.missing.len();
        (0..p.cables.len())
            .filter(|&i| free(&p.cables[i]))
            .map(|i| {
                (
                    i,
                    f.unit[i]
                        .map(|u| units[u].label.clone())
                        .unwrap_or_default(),
                )
            })
            .collect()
    };
    for (i, label) in new {
        let c = &mut p.cables[i];
        res.assigned += usize::from(!label.is_empty());
        res.changed += usize::from(c.drum != label);
        c.drum_auto = !label.is_empty();
        c.drum = label;
    }
    res
}

pub fn clear(p: &mut Project) -> usize {
    let mut n = 0;
    for c in p.cables.iter_mut() {
        if c.drum_auto && free(c) {
            c.drum.clear();
            c.drum_auto = false;
            n += 1;
        }
    }
    n
}

#[derive(Debug, Clone, Serialize)]
pub struct Cut {
    pub cable: String,
    pub tag: String,
    pub type_name: String,
    pub from: String,
    pub to: String,
    pub length_m: Option<f64>,
    pub rest_m: Option<f64>,
    pub status: Status,
    pub fixed: bool,
    pub measured: bool,
    pub wrong_type: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DrumUse {
    pub drum: String,
    pub known: bool,
    pub type_id: String,
    pub type_name: String,
    pub length_m: Option<f64>,
    pub used_m: f64,
    pub rest_m: Option<f64>,
    pub over: bool,
    pub cuts: Vec<Cut>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Order {
    pub type_id: String,
    pub type_name: String,
    pub cables: usize,
    pub length_m: f64,
    pub longest_m: f64,
    pub drum_length_m: Option<f64>,
    pub drums: usize,
    pub too_long: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub drums: Vec<DrumUse>,
    pub unassigned: Vec<Cut>,
    pub order: Vec<Order>,
    pub pending: usize,
    pub unrouted: usize,
    pub pulled_without_drum: usize,
}

pub fn plan(p: &Project, a: &Analysis) -> Plan {
    let units = units(p);
    let at = index_of(&units);
    let names: HashMap<&str, &str> = p
        .cable_types
        .iter()
        .map(|t| (t.id.as_str(), t.name.as_str()))
        .collect();
    let equip: HashMap<&str, &str> = p
        .equipment
        .iter()
        .map(|e| (e.id.as_str(), e.tag.as_str()))
        .collect();
    let tname = |id: &str| names.get(id).copied().unwrap_or(id).to_string();
    let tag = |id: &str| equip.get(id).copied().unwrap_or(id).to_string();
    let f = fit(p, a, &units, true);

    let mut on: Vec<Vec<usize>> = vec![Vec::new(); units.len()];
    let mut other: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut none: Vec<usize> = Vec::new();
    let pending = f
        .open
        .iter()
        .filter(|&&i| f.unit[i].is_some() || p.cables[i].drum_auto)
        .count();
    let (mut unrouted, mut pulled_without_drum) = (0, 0);
    for (i, c) in p.cables.iter().enumerate() {
        let key = c.drum.trim().to_lowercase();
        let here = at.get(&key).copied();
        if free(c) {
            unrouted += usize::from(needed(p, a, i).is_none());
        }
        match here {
            Some(u) => on[u].push(i),
            None if key.is_empty() => {
                pulled_without_drum += usize::from(c.status != Status::Planned);
                none.push(i);
            }
            None => other.entry(key).or_default().push(i),
        }
    }

    let need: Vec<Option<i64>> = (0..p.cables.len()).map(|i| needed(p, a, i)).collect();
    let sort = |l: &mut Vec<usize>| {
        l.sort_by(|&x, &y| {
            let (c, d) = (&p.cables[x], &p.cables[y]);
            (c.status == Status::Planned)
                .cmp(&(d.status == Status::Planned))
                .then_with(|| need[y].cmp(&need[x]))
                .then_with(|| natural_cmp(&c.tag, &d.tag))
        })
    };
    let cuts = |l: &[usize], ty: Option<&str>, total: Option<i64>| -> (Vec<Cut>, i64) {
        let mut used = 0;
        let list = l
            .iter()
            .map(|&i| {
                let c = &p.cables[i];
                used += need[i].unwrap_or(0);
                Cut {
                    cable: c.id.clone(),
                    tag: c.tag.clone(),
                    type_name: tname(&c.type_id),
                    from: tag(&c.from),
                    to: tag(&c.to),
                    length_m: need[i].map(metres),
                    rest_m: total.map(|t| metres(t - used)),
                    status: c.status,
                    fixed: !free(c),
                    measured: c.actual_m().is_some(),
                    wrong_type: ty.is_some_and(|t| t != c.type_id),
                }
            })
            .collect();
        (list, used)
    };

    let mut drums = Vec::with_capacity(units.len() + other.len());
    for (u, mut l) in units.iter().zip(on) {
        sort(&mut l);
        let (list, used) = cuts(&l, Some(&u.drum.type_id), Some(u.mm));
        drums.push(DrumUse {
            drum: u.label.clone(),
            known: true,
            type_id: u.drum.type_id.clone(),
            type_name: tname(&u.drum.type_id),
            length_m: Some(metres(u.mm)),
            used_m: metres(used),
            rest_m: Some(metres(u.mm - used)),
            over: used > u.mm,
            cuts: list,
        });
    }
    for (_, mut l) in other {
        sort(&mut l);
        let (list, used) = cuts(&l, None, None);
        let first = &p.cables[l[0]];
        let same = l.iter().all(|&i| p.cables[i].type_id == first.type_id);
        drums.push(DrumUse {
            drum: first.drum.trim().to_string(),
            known: false,
            type_id: if same {
                first.type_id.clone()
            } else {
                String::new()
            },
            type_name: if same {
                tname(&first.type_id)
            } else {
                String::new()
            },
            length_m: None,
            used_m: metres(used),
            rest_m: None,
            over: false,
            cuts: list,
        });
    }
    sort(&mut none);

    let mut sizes: HashMap<&str, i64> = HashMap::new();
    for d in &p.drums {
        let e = sizes.entry(d.type_id.as_str()).or_default();
        *e = (*e).max(mm(d.length_m));
    }
    let mut order: BTreeMap<&str, (Order, Vec<i64>)> = BTreeMap::new();
    for &i in &f.missing {
        let (o, l) = order.entry(p.cables[i].type_id.as_str()).or_default();
        o.cables += 1;
        l.push(need[i].unwrap_or(0));
    }
    let order = order
        .into_iter()
        .map(|(ty, (mut o, l))| {
            let size = sizes.get(ty).copied();
            let mut set = BTreeSet::new();
            for &need in &l {
                match size {
                    Some(s) if need > s => o.too_long += 1,
                    Some(s) if best(&mut set, need).is_none() => {
                        set.insert((s - need, o.drums));
                        o.drums += 1;
                    }
                    _ => {}
                }
            }
            o.type_id = ty.to_string();
            o.type_name = tname(ty);
            o.length_m = metres(l.iter().sum());
            o.longest_m = metres(l.iter().copied().max().unwrap_or(0));
            o.drum_length_m = size.map(metres);
            o
        })
        .collect();
    let (unassigned, _) = cuts(&none, None, None);
    Plan {
        drums,
        unassigned,
        order,
        pending,
        unrouted,
        pulled_without_drum,
    }
}

fn notes(d: Option<&DrumUse>, c: &Cut, lang: &str) -> String {
    let mut v = Vec::new();
    if c.length_m.is_none() {
        v.push(label(lang, "no_length"));
    }
    if c.measured {
        v.push(label(lang, "measured"));
    }
    if c.wrong_type {
        v.push(label(lang, "wrong_type"));
    }
    if d.is_some_and(|d| d.over) {
        v.push(label(lang, "drum_over"));
    }
    v.join(", ")
}

pub fn tables(plan: &Plan, lang: &str) -> Vec<Table> {
    let l = |k| label(lang, k);
    let head = |keys: &[&'static str]| keys.iter().map(|k| l(k)).collect::<Vec<_>>();
    let len = |v: Option<f64>| v.map(|v| n(v, 2)).unwrap_or_else(|| t(""));
    let mut cutting = Vec::new();
    for d in &plan.drums {
        for (i, c) in d.cuts.iter().enumerate() {
            cutting.push(vec![
                t(&d.drum),
                n(i as f64 + 1.0, 0),
                t(&c.tag),
                t(&c.type_name),
                t(&c.from),
                t(&c.to),
                len(c.length_m),
                len(c.rest_m),
                t(l(status(c.status))),
                t(l(if c.fixed { "fixed" } else { "automatic" })),
                t(notes(Some(d), c, lang)),
            ]);
        }
    }
    for c in &plan.unassigned {
        cutting.push(vec![
            t(""),
            t(""),
            t(&c.tag),
            t(&c.type_name),
            t(&c.from),
            t(&c.to),
            len(c.length_m),
            t(""),
            t(l(status(c.status))),
            t(l("no_drum")),
            t(notes(None, c, lang)),
        ]);
    }
    vec![
        Table {
            name: l("cutting"),
            headers: head(&[
                "drum",
                "number",
                "tag",
                "type",
                "from",
                "to",
                "length_m",
                "rest_after",
                "status",
                "assignment",
                "note",
            ]),
            rows: cutting,
        },
        Table {
            name: l("drums"),
            headers: head(&[
                "drum",
                "type",
                "drum_length",
                "used_m",
                "leftover_m",
                "cables",
                "note",
            ]),
            rows: plan
                .drums
                .iter()
                .map(|d| {
                    vec![
                        t(&d.drum),
                        t(&d.type_name),
                        len(d.length_m),
                        n(d.used_m, 2),
                        len(d.rest_m),
                        n(d.cuts.len() as f64, 0),
                        t(if d.over {
                            l("drum_over")
                        } else if !d.known {
                            l("drum_unknown")
                        } else {
                            String::new()
                        }),
                    ]
                })
                .collect(),
        },
        Table {
            name: l("order"),
            headers: head(&[
                "type",
                "cables",
                "missing_m",
                "longest_m",
                "drum_length",
                "drums_to_order",
                "too_long",
            ]),
            rows: plan
                .order
                .iter()
                .map(|o| {
                    vec![
                        t(&o.type_name),
                        n(o.cables as f64, 0),
                        n(o.length_m, 2),
                        n(o.longest_m, 2),
                        len(o.drum_length_m),
                        if o.drum_length_m.is_some() {
                            n(o.drums as f64, 0)
                        } else {
                            t("")
                        },
                        if o.drum_length_m.is_some() {
                            n(o.too_long as f64, 0)
                        } else {
                            t("")
                        },
                    ]
                })
                .collect(),
        },
    ]
}

pub fn cutting_pdf(p: &Project, plan: &Plan, lang: &str, generated: &str) -> (Vec<u8>, usize) {
    let l = |k| label(lang, k);
    let len = |v: Option<f64>| v.map(|v| pdf::number(v, 2, lang)).unwrap_or("–".into());
    let count = |v: usize| pdf::number(v as f64, 0, lang);
    let mut d = pdf::Report::new(&format!("{}: {}", l("cutting"), p.name), lang);
    d.text(&format!("{} {generated}", l("generated")));
    d.text(&l("method_note"));
    if plan.pending > 0 {
        d.text(&format!("{}: {}", l("pending_note"), count(plan.pending)));
    }
    d.heading(&l("drums"));
    d.table(
        &[
            (l("drum"), 85.0, false),
            (l("type"), 172.0, false),
            (l("length_m"), 60.0, true),
            (l("used_m"), 55.0, true),
            (l("leftover_m"), 55.0, true),
            (l("cables"), 40.0, true),
            (l("note"), 60.0, false),
        ],
        plan.drums.iter().map(|x| {
            vec![
                x.drum.clone(),
                x.type_name.clone(),
                len(x.length_m),
                len(Some(x.used_m)),
                len(x.rest_m),
                count(x.cuts.len()),
                if x.over {
                    l("drum_over")
                } else if !x.known {
                    l("drum_unknown")
                } else {
                    String::new()
                },
            ]
        }),
    );
    d.heading(&l("order"));
    if plan.order.is_empty() {
        d.text(&l("nothing"));
    } else {
        d.table(
            &[
                (l("type"), 162.0, false),
                (l("cables"), 45.0, true),
                (l("missing_m"), 60.0, true),
                (l("longest_m"), 60.0, true),
                (l("drum_length"), 75.0, true),
                (l("drums_to_order"), 65.0, true),
                (l("too_long"), 60.0, true),
            ],
            plan.order.iter().map(|o| {
                let known = |v: usize| {
                    if o.drum_length_m.is_some() {
                        count(v)
                    } else {
                        "–".into()
                    }
                };
                vec![
                    o.type_name.clone(),
                    count(o.cables),
                    len(Some(o.length_m)),
                    len(Some(o.longest_m)),
                    len(o.drum_length_m),
                    known(o.drums),
                    known(o.too_long),
                ]
            }),
        );
    }
    let cols = [
        (l("number"), 24.0, true),
        (l("tag"), 98.0, false),
        (l("from"), 78.0, false),
        (l("to"), 78.0, false),
        (l("length_m"), 52.0, true),
        (l("rest_after"), 52.0, true),
        (l("status"), 70.0, false),
        (l("note"), 75.0, false),
    ];
    let row = |i: usize, c: &Cut, u: Option<&DrumUse>| {
        vec![
            count(i + 1),
            c.tag.clone(),
            c.from.clone(),
            c.to.clone(),
            len(c.length_m),
            len(c.rest_m),
            l(status(c.status)),
            notes(u, c, lang),
        ]
    };
    for x in plan.drums.iter().filter(|x| !x.cuts.is_empty()) {
        d.heading(&format!(
            "{} {} · {} · {} m · {} {} m",
            l("drum"),
            x.drum,
            x.type_name,
            len(x.length_m),
            l("leftover"),
            len(x.rest_m)
        ));
        d.table(
            &cols,
            x.cuts.iter().enumerate().map(|(i, c)| row(i, c, Some(x))),
        );
    }
    if !plan.unassigned.is_empty() {
        d.heading(&l("no_drum"));
        d.table(
            &cols,
            plan.unassigned
                .iter()
                .enumerate()
                .map(|(i, c)| row(i, c, None)),
        );
    }
    d.finish()
}
