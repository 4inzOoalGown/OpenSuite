use crate::analysis::{loc, Ctx};
use crate::library::{library, Role};
use crate::model::Project;
use crate::render::tr;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize)]
pub struct Table {
    pub kind: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Option<(String, String)>>,
}

pub const KINDS: [&str; 5] = ["bom", "wires", "terminals", "cables", "nets"];

pub fn natural(a: &str, b: &str) -> Ordering {
    let key = |s: &str| -> Vec<(bool, u64, String)> {
        let mut out = vec![];
        let mut num = String::new();
        let mut txt = String::new();
        for c in s.chars() {
            if c.is_ascii_digit() {
                if !txt.is_empty() {
                    out.push((false, 0, std::mem::take(&mut txt)));
                }
                num.push(c);
            } else {
                if !num.is_empty() {
                    out.push((
                        true,
                        num.parse().unwrap_or(u64::MAX),
                        std::mem::take(&mut num),
                    ));
                }
                txt.push(c);
            }
        }
        if !num.is_empty() {
            out.push((true, num.parse().unwrap_or(u64::MAX), num));
        }
        if !txt.is_empty() {
            out.push((false, 0, txt));
        }
        out
    };
    let (ka, kb) = (key(a), key(b));
    for (x, y) in ka.iter().zip(kb.iter()) {
        let o = match (x.0, y.0) {
            (true, true) => x.1.cmp(&y.1),
            _ => x.2.cmp(&y.2),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    ka.len().cmp(&kb.len())
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Side {
    pub target: String,
    pub wire: String,
    pub cable: String,
    pub core: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TermRow {
    pub terminal: String,
    pub page: String,
    pub sym: String,
    pub at: String,
    pub upper: Side,
    pub lower: Side,
}

fn node_wires(ctx: &Ctx) -> HashMap<usize, Vec<(usize, usize, usize)>> {
    let mut m: HashMap<usize, Vec<(usize, usize, usize)>> = HashMap::new();
    for (pi, ends) in ctx.wire_ends.iter().enumerate() {
        for (wi, e) in ends.iter().enumerate() {
            m.entry(e[0]).or_default().push((pi, wi, 0));
            m.entry(e[1]).or_default().push((pi, wi, 1));
        }
    }
    m
}

fn side(ctx: &Ctx, nw: &HashMap<usize, Vec<(usize, usize, usize)>>, node: usize) -> Side {
    let mut s = Side::default();
    let mut t = vec![];
    let mut w = vec![];
    let mut c = vec![];
    let mut k = vec![];
    for &(pi, wi, end) in nw.get(&node).into_iter().flatten() {
        let wire = &ctx.p.pages[pi].wires[wi];
        t.push(ctx.end_desc(pi, wi, 1 - end));
        if let Some(n) = wire.number.as_deref().filter(|n| !n.is_empty()) {
            w.push(n.to_string());
        }
        if let Some(cr) = &wire.core {
            c.push(
                ctx.p
                    .cable(&cr.cable)
                    .map(|x| x.tag.full())
                    .unwrap_or_default(),
            );
            k.push(cr.core.clone());
        }
    }
    s.target = t.join(", ");
    s.wire = w.join(", ");
    s.cable = c.join(", ");
    s.core = k.join(", ");
    s
}

pub fn terminal_rows(ctx: &Ctx, strip: &str) -> Vec<TermRow> {
    rows_by_strip(ctx, Some(strip))
        .remove(strip)
        .unwrap_or_default()
}

fn rows_by_strip(ctx: &Ctx, only: Option<&str>) -> HashMap<String, Vec<TermRow>> {
    let nw = node_wires(ctx);
    let mut out: HashMap<String, Vec<TermRow>> = HashMap::new();
    for (pi, page) in ctx.p.pages.iter().enumerate() {
        for (si, s) in page.symbols.iter().enumerate() {
            let Some(d) = ctx.defs[pi][si] else { continue };
            let Some(strip) = s.device.as_deref() else {
                continue;
            };
            if d.role != Role::Terminal || only.is_some_and(|o| o != strip) {
                continue;
            }
            let base = ctx.node_base[pi][si];
            out.entry(strip.to_string()).or_default().push(TermRow {
                terminal: s.name.clone(),
                page: page.id.clone(),
                sym: s.id.clone(),
                at: loc(page, s.x),
                upper: side(ctx, &nw, base),
                lower: side(ctx, &nw, base + 1),
            });
        }
    }
    for rows in out.values_mut() {
        rows.sort_by(|a, b| natural(&a.terminal, &b.terminal));
    }
    out
}

pub fn strips(p: &Project, ctx: &Ctx) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for (pi, page) in p.pages.iter().enumerate() {
        for (si, s) in page.symbols.iter().enumerate() {
            if ctx.defs[pi][si]
                .map(|d| d.role == Role::Terminal)
                .unwrap_or(false)
            {
                if let Some(id) = &s.device {
                    if !v.contains(id) {
                        v.push(id.clone());
                    }
                }
            }
        }
    }
    v.sort_by(|a, b| {
        let ta = p.device(a).map(|d| d.tag.full()).unwrap_or_default();
        let tb = p.device(b).map(|d| d.tag.full()).unwrap_or_default();
        natural(&ta, &tb)
    });
    v
}

fn cols(c: &[&str]) -> Vec<String> {
    c.iter().map(|s| s.to_string()).collect()
}

pub fn table(ctx: &Ctx, kind: &str, lang: &str) -> Option<Table> {
    let p = ctx.p;
    let lang = if lang == "de" { "de" } else { "en" };
    let mut targets = vec![];
    let (columns, rows) = match kind {
        "bom" => {
            let mut count: HashMap<&str, usize> = HashMap::new();
            let mut first: HashMap<&str, (String, String)> = HashMap::new();
            for (pi, page) in p.pages.iter().enumerate() {
                for (si, s) in page.symbols.iter().enumerate() {
                    if let (Some(d), Some(id)) = (ctx.defs[pi][si], s.device.as_deref()) {
                        first.entry(id).or_insert((page.id.clone(), s.id.clone()));
                        if d.role == Role::Terminal {
                            *count.entry(id).or_default() += 1;
                        }
                    }
                }
            }
            let mut groups: BTreeMap<String, Vec<&crate::model::Device>> = BTreeMap::new();
            for d in &p.devices {
                groups.entry(d.component.clone()).or_default().push(d);
            }
            let mut rows = vec![];
            for (comp, mut devs) in groups {
                devs.sort_by(|a, b| natural(&a.tag.full(), &b.tag.full()));
                let c = library().component(&comp);
                let qty: usize = devs
                    .iter()
                    .map(|d| count.get(d.id.as_str()).copied().unwrap_or(1))
                    .sum();
                let desc = match c {
                    Some(c) => c.description.get(lang).cloned().unwrap_or_default(),
                    None if comp.is_empty() => String::new(),
                    None => "?".into(),
                };
                let unit = if c.map(|c| c.kind == "terminal").unwrap_or(false) {
                    tr(lang, "terminals", "Klemmen")
                } else {
                    tr(lang, "pcs", "Stk.")
                };
                rows.push(vec![
                    (rows.len() + 1).to_string(),
                    qty.to_string(),
                    unit.into(),
                    c.map(|c| c.part.clone()).unwrap_or_default(),
                    comp.clone(),
                    desc,
                    devs.iter()
                        .map(|d| d.tag.full())
                        .collect::<Vec<_>>()
                        .join(", "),
                ]);
                targets.push(devs.first().and_then(|d| first.get(d.id.as_str()).cloned()));
            }
            let mut cab: BTreeMap<String, Vec<&crate::model::Cable>> = BTreeMap::new();
            for c in &p.cables {
                cab.entry(c.component.clone()).or_default().push(c);
            }
            for (comp, cs) in cab {
                let c = library().component(&comp);
                let len: f64 = cs.iter().filter_map(|c| c.length_m).sum();
                rows.push(vec![
                    (rows.len() + 1).to_string(),
                    if len > 0.0 {
                        format!("{len}")
                    } else {
                        cs.len().to_string()
                    },
                    if len > 0.0 {
                        "m".into()
                    } else {
                        tr(lang, "pcs", "Stk.").into()
                    },
                    c.map(|c| c.part.clone()).unwrap_or_default(),
                    comp.clone(),
                    c.and_then(|c| c.description.get(lang).cloned())
                        .unwrap_or_default(),
                    cs.iter()
                        .map(|c| c.tag.full())
                        .collect::<Vec<_>>()
                        .join(", "),
                ]);
                targets.push(None);
            }
            (
                cols(&[
                    "pos",
                    "qty",
                    "unit",
                    "part",
                    "component",
                    "description",
                    "tags",
                ]),
                rows,
            )
        }
        "wires" => {
            let mut rows = vec![];
            for (pi, page) in p.pages.iter().enumerate() {
                for (wi, w) in page.wires.iter().enumerate() {
                    let net = &ctx.nets[ctx.wire_net[pi][wi]];
                    let (x, _, _) = ctx.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                    let (cable, core) = match &w.core {
                        Some(cr) => (
                            p.cable(&cr.cable).map(|c| c.tag.full()).unwrap_or_default(),
                            cr.core.clone(),
                        ),
                        None => (String::new(), String::new()),
                    };
                    rows.push(vec![
                        w.number.clone().unwrap_or_default(),
                        loc(page, x),
                        ctx.end_desc(pi, wi, 0),
                        ctx.end_desc(pi, wi, 1),
                        net.id.clone(),
                        net.potentials.join(", "),
                        cable,
                        core,
                        w.cross_section.clone(),
                        w.colour.clone(),
                    ]);
                    targets.push(Some((page.id.clone(), w.id.clone())));
                }
            }
            (
                cols(&[
                    "number",
                    "at",
                    "from",
                    "to",
                    "net",
                    "potential",
                    "cable",
                    "core",
                    "cross_section",
                    "colour",
                ]),
                rows,
            )
        }
        "terminals" => {
            let mut rows = vec![];
            let mut all = rows_by_strip(ctx, None);
            for strip in strips(p, ctx) {
                let tag = p.device(&strip).map(|d| d.tag.full()).unwrap_or_default();
                for r in all.remove(&strip).unwrap_or_default() {
                    targets.push(Some((r.page.clone(), r.sym.clone())));
                    rows.push(vec![
                        tag.clone(),
                        r.terminal,
                        r.at,
                        r.upper.target,
                        r.upper.wire,
                        [r.upper.cable, r.upper.core].join(" ").trim().to_string(),
                        r.lower.target,
                        r.lower.wire,
                        [r.lower.cable, r.lower.core].join(" ").trim().to_string(),
                    ]);
                }
            }
            (
                cols(&[
                    "strip",
                    "terminal",
                    "at",
                    "upper_target",
                    "upper_wire",
                    "upper_cable",
                    "lower_target",
                    "lower_wire",
                    "lower_cable",
                ]),
                rows,
            )
        }
        "cables" => {
            let mut rows = vec![];
            let mut uses: HashMap<(&str, &str), Vec<(usize, usize)>> = HashMap::new();
            for (pi, page) in p.pages.iter().enumerate() {
                for (wi, w) in page.wires.iter().enumerate() {
                    if let Some(cr) = &w.core {
                        uses.entry((cr.cable.as_str(), cr.core.as_str()))
                            .or_default()
                            .push((pi, wi));
                    }
                }
            }
            let mut cables: Vec<&crate::model::Cable> = p.cables.iter().collect();
            cables.sort_by(|a, b| natural(&a.tag.full(), &b.tag.full()));
            for c in cables {
                for core in &c.cores {
                    let u = uses.get(&(c.id.as_str(), core.as_str()));
                    match u.and_then(|v| v.first()) {
                        Some(&(pi, wi)) => {
                            let page = &p.pages[pi];
                            let w = &page.wires[wi];
                            let (x, _, _) = ctx.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                            rows.push(vec![
                                c.tag.full(),
                                c.component.clone(),
                                core.clone(),
                                w.number.clone().unwrap_or_default(),
                                ctx.end_desc(pi, wi, 0),
                                ctx.end_desc(pi, wi, 1),
                                loc(page, x),
                                u.map(|v| v.len()).unwrap_or(0).to_string(),
                            ]);
                            targets.push(Some((page.id.clone(), w.id.clone())));
                        }
                        None => {
                            rows.push(vec![
                                c.tag.full(),
                                c.component.clone(),
                                core.clone(),
                                String::new(),
                                String::new(),
                                String::new(),
                                String::new(),
                                "0".into(),
                            ]);
                            targets.push(None);
                        }
                    }
                }
            }
            (
                cols(&[
                    "cable",
                    "component",
                    "core",
                    "wire",
                    "from",
                    "to",
                    "at",
                    "uses",
                ]),
                rows,
            )
        }
        "nets" => {
            let mut rows = vec![];
            for n in ctx.nets.iter().filter(|n| !n.wire_refs.is_empty()) {
                let (pi, wi) = n.wire_refs[0];
                let page = &p.pages[pi];
                let mut nums: Vec<String> = n
                    .wire_refs
                    .iter()
                    .filter_map(|&(pi, wi)| p.pages[pi].wires[wi].number.clone())
                    .filter(|s| !s.is_empty())
                    .collect();
                nums.sort_by(|a, b| natural(a, b));
                nums.dedup();
                rows.push(vec![
                    n.id.clone(),
                    n.potentials.join(", "),
                    nums.join(", "),
                    n.wire_refs.len().to_string(),
                    n.pins.to_string(),
                    n.pages.len().to_string(),
                    if n.electrical {
                        tr(lang, "electrical", "elektrisch").into()
                    } else {
                        tr(lang, "overview", "Übersicht").into()
                    },
                ]);
                targets.push(Some((page.id.clone(), page.wires[wi].id.clone())));
            }
            (
                cols(&[
                    "net",
                    "potential",
                    "numbers",
                    "wires",
                    "pins",
                    "pages",
                    "kind",
                ]),
                rows,
            )
        }
        _ => return None,
    };
    Some(Table {
        kind: kind.into(),
        columns,
        rows,
        targets,
    })
}
