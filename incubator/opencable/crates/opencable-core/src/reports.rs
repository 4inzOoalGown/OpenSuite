use crate::analysis::{natural_cmp, Analysis, FillState, RouteState};
use crate::model::{dist3, Project, SegmentKind, Status};
use crate::{drums, install, round};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Cell {
    Text(String),
    Num(f64),
}

#[derive(Debug, Clone, Serialize)]
pub struct Table {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

const WORDS: &[(&str, &str, &str)] = &[
    ("cutting", "Cutting list", "Zuschnittliste"),
    ("order", "To order", "Zu bestellen"),
    ("number", "No.", "Nr."),
    ("rest_after", "Left after cut m", "Rest nach Schnitt m"),
    ("assignment", "Assignment", "Zuweisung"),
    ("fixed", "fixed", "fest"),
    ("automatic", "automatic", "automatisch"),
    ("no_drum", "No drum", "Ohne Trommel"),
    ("no_length", "no route", "ohne Weg"),
    ("measured", "measured length", "gemessene Länge"),
    ("wrong_type", "other cable type", "anderer Kabeltyp"),
    ("drum_over", "drum too short", "Trommel zu kurz"),
    ("drum_unknown", "length not entered", "Länge nicht erfasst"),
    ("drum_length", "Drum length m", "Trommellänge m"),
    ("used_m", "Used m", "Benutzt m"),
    ("leftover", "leftover", "Rest"),
    ("leftover_m", "Leftover m", "Rest m"),
    ("missing_m", "Missing m", "Fehlt m"),
    ("longest_m", "Longest cable m", "Längstes Kabel m"),
    ("drums_to_order", "Drums to order", "Trommeln bestellen"),
    ("too_long", "Longer than drum", "Länger als Trommel"),
    ("nothing", "Nothing", "Nichts"),
    ("generated", "Generated", "Erstellt"),
    (
        "method_note",
        "Assignment method: best fit decreasing (longest cable first, onto the drum with the smallest sufficient rest). Another split may need fewer drums. Lengths include the reserves set in the project.",
        "Zuweisung mit «Best Fit Decreasing»: längstes Kabel zuerst, auf die Trommel mit dem kleinsten passenden Rest. Eine andere Aufteilung kann weniger Trommeln brauchen. Längen mit den Reserven aus dem Projekt.",
    ),
    (
        "pending_note",
        "Cables whose drum assignment is missing or out of date",
        "Kabel mit fehlender oder veralteter Trommelzuweisung",
    ),
    ("progress", "Installation progress", "Montagestand"),
    ("step_pulled", "Pulled", "Eingezogen"),
    ("step_pulled_by", "Pulled by", "Eingezogen von"),
    ("step_a", "Connected at A", "Angeschlossen A"),
    ("step_a_by", "Connected at A by", "Angeschlossen A von"),
    ("step_b", "Connected at B", "Angeschlossen B"),
    ("step_b_by", "Connected at B by", "Angeschlossen B von"),
    ("step_tested", "Tested", "Geprüft"),
    ("step_tested_by", "Tested by", "Geprüft von"),
    ("planned_m", "Planned length m", "Geplante Länge m"),
    ("actual_m", "Measured length m", "Gemessene Länge m"),
    ("diff_m", "Difference m", "Abweichung m"),
    ("labels", "Labels", "Etiketten"),
    ("end", "End", "Ende"),
    ("at", "Label at", "Etikett bei"),
    ("location", "Location", "Ort"),
];

pub(crate) fn t(s: impl Into<String>) -> Cell {
    Cell::Text(s.into())
}
pub(crate) fn n(v: f64, d: i32) -> Cell {
    Cell::Num(round(v, d))
}

pub fn label(lang: &str, key: &str) -> String {
    let de = lang == "de";
    let s = match key {
        "cables" => {
            if de {
                "Kabel"
            } else {
                "Cables"
            }
        }
        "pulling" => {
            if de {
                "Einzugsliste"
            } else {
                "Pulling list"
            }
        }
        "segments" => {
            if de {
                "Trassenabschnitte"
            } else {
                "Segments"
            }
        }
        "materials" => {
            if de {
                "Material"
            } else {
                "Materials"
            }
        }
        "issues" => {
            if de {
                "Probleme"
            } else {
                "Issues"
            }
        }
        "tag" => {
            if de {
                "Kennzeichen"
            } else {
                "Tag"
            }
        }
        "type" => {
            if de {
                "Kabeltyp"
            } else {
                "Cable type"
            }
        }
        "conductors" => {
            if de {
                "Adern"
            } else {
                "Conductors"
            }
        }
        "category" => {
            if de {
                "Kategorie"
            } else {
                "Category"
            }
        }
        "system" => "System",
        "from" => {
            if de {
                "Von"
            } else {
                "From"
            }
        }
        "from_loc" => {
            if de {
                "Von Ort"
            } else {
                "From location"
            }
        }
        "to" => {
            if de {
                "Nach"
            } else {
                "To"
            }
        }
        "to_loc" => {
            if de {
                "Nach Ort"
            } else {
                "To location"
            }
        }
        "status" => "Status",
        "route_state" => {
            if de {
                "Trassierung"
            } else {
                "Route state"
            }
        }
        "path_m" => {
            if de {
                "Trassenlänge m"
            } else {
                "Route length m"
            }
        }
        "drops_m" => {
            if de {
                "Abgänge m"
            } else {
                "Drops m"
            }
        }
        "reserve_m" => "Reserve m",
        "length_m" => {
            if de {
                "Länge m"
            } else {
                "Length m"
            }
        }
        "drum" => {
            if de {
                "Trommel"
            } else {
                "Drum"
            }
        }
        "notes" => {
            if de {
                "Bemerkungen"
            } else {
                "Notes"
            }
        }
        "route" => {
            if de {
                "Weg"
            } else {
                "Route"
            }
        }
        "segment_ids" => {
            if de {
                "Abschnitte"
            } else {
                "Segments"
            }
        }
        "bend_mm" => {
            if de {
                "Min. Biegeradius mm"
            } else {
                "Min. bend radius mm"
            }
        }
        "weight_kg" => {
            if de {
                "Gewicht kg"
            } else {
                "Weight kg"
            }
        }
        "segment" => {
            if de {
                "Abschnitt"
            } else {
                "Segment"
            }
        }
        "name" => "Name",
        "kind" => {
            if de {
                "Art"
            } else {
                "Kind"
            }
        }
        "width_mm" => {
            if de {
                "Breite mm"
            } else {
                "Width mm"
            }
        }
        "height_mm" => {
            if de {
                "Höhe mm"
            } else {
                "Height mm"
            }
        }
        "count" => {
            if de {
                "Anzahl Kabel"
            } else {
                "Cables"
            }
        }
        "fill" => {
            if de {
                "Füllgrad %"
            } else {
                "Fill %"
            }
        }
        "max" => {
            if de {
                "Max. %"
            } else {
                "Max %"
            }
        }
        "reserve_mm2" => "Reserve mm²",
        "state" => {
            if de {
                "Zustand"
            } else {
                "State"
            }
        }
        "conflict" => {
            if de {
                "Trennkonflikt"
            } else {
                "Separation conflict"
            }
        }
        "compartments" => {
            if de {
                "Kammern"
            } else {
                "Compartments"
            }
        }
        "section" => {
            if de {
                "Bereich"
            } else {
                "Section"
            }
        }
        "item" => {
            if de {
                "Position"
            } else {
                "Item"
            }
        }
        "size" => {
            if de {
                "Grösse"
            } else {
                "Size"
            }
        }
        "qty" => {
            if de {
                "Menge"
            } else {
                "Quantity"
            }
        }
        "unit" => {
            if de {
                "Einheit"
            } else {
                "Unit"
            }
        }
        "note" => {
            if de {
                "Hinweis"
            } else {
                "Note"
            }
        }
        "severity" => {
            if de {
                "Schwere"
            } else {
                "Severity"
            }
        }
        "detail" => "Detail",
        "estimate" => {
            if de {
                "Schätzung"
            } else {
                "Estimate"
            }
        }
        "tray_len" => {
            if de {
                "Trassenlänge"
            } else {
                "Tray length"
            }
        }
        "pieces" => {
            if de {
                "Gerade Stücke"
            } else {
                "Straight pieces"
            }
        }
        "supports" => {
            if de {
                "Abhänger/Konsolen"
            } else {
                "Supports"
            }
        }
        "fittings" => {
            if de {
                "Formteile"
            } else {
                "Fittings"
            }
        }
        "cable_len" => {
            if de {
                "Kabellänge inkl. Reserve"
            } else {
                "Cable length incl. reserve"
            }
        }
        "drums" => {
            if de {
                "Trommeln"
            } else {
                "Drums"
            }
        }
        "bend_horizontal" => {
            if de {
                "Bogen horizontal"
            } else {
                "Horizontal bend"
            }
        }
        "bend_vertical" => {
            if de {
                "Bogen vertikal"
            } else {
                "Vertical bend"
            }
        }
        "tee" => {
            if de {
                "T-Stück"
            } else {
                "Tee"
            }
        }
        "cross" => {
            if de {
                "Kreuzung"
            } else {
                "Cross"
            }
        }
        "yes" => {
            if de {
                "ja"
            } else {
                "yes"
            }
        }
        "no" => {
            if de {
                "nein"
            } else {
                "no"
            }
        }
        "routed" => {
            if de {
                "trassiert"
            } else {
                "routed"
            }
        }
        "locked" => {
            if de {
                "fixiert"
            } else {
                "locked"
            }
        }
        "no_route" => {
            if de {
                "kein Weg"
            } else {
                "no route"
            }
        }
        "invalid" => {
            if de {
                "ungültig"
            } else {
                "invalid"
            }
        }
        "unconnected" => {
            if de {
                "nicht angeschlossen"
            } else {
                "unconnected"
            }
        }
        "planned" => {
            if de {
                "geplant"
            } else {
                "planned"
            }
        }
        "pulled" => {
            if de {
                "eingezogen"
            } else {
                "pulled"
            }
        }
        "connected" => {
            if de {
                "angeschlossen"
            } else {
                "connected"
            }
        }
        "empty" => {
            if de {
                "leer"
            } else {
                "empty"
            }
        }
        "ok" => "ok",
        "warn" => {
            if de {
                "Warnung"
            } else {
                "warning"
            }
        }
        "over" => {
            if de {
                "überfüllt"
            } else {
                "over"
            }
        }
        "tray" => {
            if de {
                "Kabelrinne"
            } else {
                "Cable tray"
            }
        }
        "ladder" => {
            if de {
                "Kabelleiter"
            } else {
                "Cable ladder"
            }
        }
        "mesh" => {
            if de {
                "Gitterrinne"
            } else {
                "Mesh tray"
            }
        }
        "trunking" => {
            if de {
                "Kabelkanal"
            } else {
                "Trunking"
            }
        }
        "conduit" => {
            if de {
                "Rohr"
            } else {
                "Conduit"
            }
        }
        "error" => {
            if de {
                "Fehler"
            } else {
                "error"
            }
        }
        "warning" => {
            if de {
                "Warnung"
            } else {
                "warning"
            }
        }
        _ => WORDS
            .iter()
            .find(|w| w.0 == key)
            .map_or(key, |w| if de { w.2 } else { w.1 }),
    };
    s.to_string()
}

fn route_state(s: RouteState) -> &'static str {
    match s {
        RouteState::Routed => "routed",
        RouteState::Locked => "locked",
        RouteState::NoRoute => "no_route",
        RouteState::Invalid => "invalid",
        RouteState::Unconnected => "unconnected",
    }
}

pub(crate) fn status(s: Status) -> &'static str {
    match s {
        Status::Planned => "planned",
        Status::Pulled => "pulled",
        Status::Connected => "connected",
    }
}

fn fill_state(s: FillState) -> &'static str {
    match s {
        FillState::Empty => "empty",
        FillState::Ok => "ok",
        FillState::Warn => "warn",
        FillState::Over => "over",
    }
}

pub fn cables(p: &Project, a: &Analysis, lang: &str) -> Table {
    let l = |k| label(lang, k);
    let mut rows = Vec::new();
    let mut idx: Vec<usize> = (0..p.cables.len()).collect();
    idx.sort_by(|&x, &y| natural_cmp(&p.cables[x].tag, &p.cables[y].tag));
    for i in idx {
        let c = &p.cables[i];
        let r = &a.routes[i];
        let ty = p.cable_type(&c.type_id);
        let ef = p.equip(&c.from);
        let et = p.equip(&c.to);
        rows.push(vec![
            t(&c.tag),
            t(ty.map(|t| t.name.clone()).unwrap_or_default()),
            t(ty.map(|t| t.conductors.clone()).unwrap_or_default()),
            t(ty.map(|t| t.category.clone()).unwrap_or_default()),
            t(&c.system),
            t(ef.map(|e| e.tag.clone()).unwrap_or_default()),
            t(ef.map(|e| e.location.clone()).unwrap_or_default()),
            t(et.map(|e| e.tag.clone()).unwrap_or_default()),
            t(et.map(|e| e.location.clone()).unwrap_or_default()),
            t(l(status(c.status))),
            t(l(route_state(r.state))),
            n(r.path_m, 2),
            n(r.drop_from_m + r.drop_to_m, 2),
            n(r.reserve_m, 2),
            n(r.length_m, 2),
            t(&c.drum),
            t(&c.notes),
        ]);
    }
    Table {
        name: l("cables"),
        headers: [
            "tag",
            "type",
            "conductors",
            "category",
            "system",
            "from",
            "from_loc",
            "to",
            "to_loc",
            "status",
            "route_state",
            "path_m",
            "drops_m",
            "reserve_m",
            "length_m",
            "drum",
            "notes",
        ]
        .iter()
        .map(|k| l(k))
        .collect(),
        rows,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PullItem {
    pub cable: String,
    pub tag: String,
    pub drum: String,
    pub type_name: String,
    pub from: String,
    pub to: String,
    pub length_m: f64,
    pub route: Vec<String>,
    pub segments: Vec<String>,
    pub bend_radius_mm: Option<f64>,
    pub weight_kg: f64,
    pub status: Status,
}

pub fn pulling(p: &Project, a: &Analysis) -> Vec<PullItem> {
    let names: HashMap<&str, &str> = p
        .nodes
        .iter()
        .map(|n| {
            (
                n.id.as_str(),
                if n.name.is_empty() {
                    n.id.as_str()
                } else {
                    n.name.as_str()
                },
            )
        })
        .collect();
    let mut out = Vec::new();
    for (i, c) in p.cables.iter().enumerate() {
        let r = &a.routes[i];
        if !matches!(r.state, RouteState::Routed | RouteState::Locked) {
            continue;
        }
        let ty = p.cable_type(&c.type_id);
        let mut route = vec![p.equip(&c.from).map(|e| e.tag.clone()).unwrap_or_default()];
        route.extend(
            r.nodes
                .iter()
                .map(|n| names.get(n.as_str()).unwrap_or(&n.as_str()).to_string()),
        );
        route.push(p.equip(&c.to).map(|e| e.tag.clone()).unwrap_or_default());
        out.push(PullItem {
            cable: c.id.clone(),
            tag: c.tag.clone(),
            drum: c.drum.clone(),
            type_name: ty.map(|t| t.name.clone()).unwrap_or_default(),
            from: p.equip(&c.from).map(|e| e.tag.clone()).unwrap_or_default(),
            to: p.equip(&c.to).map(|e| e.tag.clone()).unwrap_or_default(),
            length_m: r.length_m,
            route,
            segments: r.steps.iter().map(|s| s.segment.clone()).collect(),
            bend_radius_mm: ty
                .filter(|t| t.min_bend_factor > 0.0)
                .map(|t| round(t.min_bend_factor * t.outer_diameter_mm, 1)),
            weight_kg: round(ty.map(|t| t.weight_kg_per_m).unwrap_or(0.0) * r.length_m, 2),
            status: c.status,
        });
    }
    out.sort_by(|x, y| {
        (x.drum.is_empty())
            .cmp(&y.drum.is_empty())
            .then_with(|| natural_cmp(&x.drum, &y.drum))
            .then_with(|| natural_cmp(&x.tag, &y.tag))
    });
    out
}

pub fn pulling_table(p: &Project, a: &Analysis, lang: &str) -> Table {
    let l = |k| label(lang, k);
    let rows = pulling(p, a)
        .into_iter()
        .map(|x| {
            vec![
                t(x.drum),
                t(x.tag),
                t(x.type_name),
                t(x.from),
                t(x.to),
                n(x.length_m, 2),
                t(x.route.join(" > ")),
                t(x.segments.join(" ")),
                x.bend_radius_mm.map(|b| n(b, 1)).unwrap_or_else(|| t("")),
                n(x.weight_kg, 2),
                t(l(status(x.status))),
            ]
        })
        .collect();
    Table {
        name: l("pulling"),
        headers: [
            "drum",
            "tag",
            "type",
            "from",
            "to",
            "length_m",
            "route",
            "segment_ids",
            "bend_mm",
            "weight_kg",
            "status",
        ]
        .iter()
        .map(|k| l(k))
        .collect(),
        rows,
    }
}

pub fn segments_table(p: &Project, a: &Analysis, lang: &str) -> Table {
    let l = |k| label(lang, k);
    let rows = p
        .segments
        .iter()
        .zip(a.segments.iter())
        .map(|(s, ld)| {
            let comps = ld
                .compartments
                .iter()
                .map(|c| format!("{} {:.1}%", c.name, c.fill_percent))
                .collect::<Vec<_>>()
                .join(" / ");
            vec![
                t(&s.id),
                t(&s.name),
                t(&s.from),
                t(&s.to),
                t(l(s.kind.as_str())),
                n(s.width_mm, 0),
                n(s.height_mm, 0),
                n(ld.length_m, 2),
                n(ld.cables as f64, 0),
                n(ld.fill_percent, 1),
                n(ld.max_percent, 1),
                n(ld.reserve_mm2, 0),
                t(l(fill_state(ld.state))),
                t(l(if ld.conflict { "yes" } else { "no" })),
                t(comps),
            ]
        })
        .collect();
    Table {
        name: l("segments"),
        headers: [
            "segment",
            "name",
            "from",
            "to",
            "kind",
            "width_mm",
            "height_mm",
            "length_m",
            "count",
            "fill",
            "max",
            "reserve_mm2",
            "state",
            "conflict",
            "compartments",
        ]
        .iter()
        .map(|k| l(k))
        .collect(),
        rows,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TrayQty {
    pub kind: SegmentKind,
    pub width_mm: f64,
    pub height_mm: f64,
    pub length_m: f64,
    pub pieces_est: u64,
    pub supports_est: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FittingQty {
    pub kind: &'static str,
    pub width_mm: f64,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CableQty {
    pub type_id: String,
    pub name: String,
    pub cables: usize,
    pub length_m: f64,
    pub weight_kg: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DrumQty {
    pub drum: String,
    pub type_id: String,
    pub name: String,
    pub cables: usize,
    pub length_m: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Materials {
    pub trays: Vec<TrayQty>,
    pub fittings: Vec<FittingQty>,
    pub cables: Vec<CableQty>,
    pub drums: Vec<DrumQty>,
    pub unrouted_cables: usize,
}

pub fn materials(p: &Project, a: &Analysis) -> Materials {
    let mut trays: BTreeMap<(SegmentKind, i64, i64), f64> = BTreeMap::new();
    for (s, ld) in p.segments.iter().zip(a.segments.iter()) {
        *trays
            .entry((
                s.kind,
                (s.width_mm * 10.0).round() as i64,
                (s.height_mm * 10.0).round() as i64,
            ))
            .or_default() += ld.length_m;
    }
    let piece = p.settings.tray_piece_length_m;
    let support = p.settings.support_spacing_m;
    let trays = trays
        .into_iter()
        .map(|((kind, w, h), len)| TrayQty {
            kind,
            width_mm: w as f64 / 10.0,
            height_mm: h as f64 / 10.0,
            length_m: round(len, 2),
            pieces_est: (len / piece - 1e-9).ceil().max(0.0) as u64,
            supports_est: if kind == SegmentKind::Conduit {
                0
            } else {
                (len / support).ceil() as u64
            },
        })
        .collect();
    let mut inc: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, s) in p.segments.iter().enumerate() {
        if s.kind == SegmentKind::Conduit {
            continue;
        }
        inc.entry(s.from.as_str()).or_default().push(i);
        inc.entry(s.to.as_str()).or_default().push(i);
    }
    let mut fit: BTreeMap<(&'static str, i64), u64> = BTreeMap::new();
    for (node, segs) in &inc {
        let Some(nd) = p.node(node) else { continue };
        let w = segs
            .iter()
            .map(|&i| p.segments[i].width_mm)
            .fold(0.0, f64::max);
        let kind = match segs.len() {
            0 | 1 => continue,
            2 => {
                let dir = |i: usize| {
                    let s = &p.segments[i];
                    let o = if s.from == *node { &s.to } else { &s.from };
                    let o = p.node(o).map(|o| o.p()).unwrap_or(nd.p());
                    let l = dist3(o, nd.p()).max(1e-9);
                    ((o.0 - nd.x) / l, (o.1 - nd.y) / l, (o.2 - nd.z) / l)
                };
                let (d1, d2) = (dir(segs[0]), dir(segs[1]));
                let cos = d1.0 * d2.0 + d1.1 * d2.1 + d1.2 * d2.2;
                if cos < -0.985 {
                    continue;
                }
                let h1 = (d1.0.hypot(d1.1), d2.0.hypot(d2.1));
                let plan_cos = if h1.0 > 1e-6 && h1.1 > 1e-6 {
                    (d1.0 * d2.0 + d1.1 * d2.1) / (h1.0 * h1.1)
                } else {
                    -1.0
                };
                if plan_cos < -0.985 {
                    "bend_vertical"
                } else {
                    "bend_horizontal"
                }
            }
            3 => "tee",
            _ => "cross",
        };
        *fit.entry((kind, (w * 10.0).round() as i64)).or_default() += 1;
    }
    let fittings = fit
        .into_iter()
        .map(|((kind, w), count)| FittingQty {
            kind,
            width_mm: w as f64 / 10.0,
            count,
        })
        .collect();
    let mut cab: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut drums: BTreeMap<(String, String), (usize, f64)> = BTreeMap::new();
    let mut unrouted = 0;
    for (c, r) in p.cables.iter().zip(a.routes.iter()) {
        if !matches!(r.state, RouteState::Routed | RouteState::Locked) {
            unrouted += 1;
            continue;
        }
        let e = cab.entry(c.type_id.clone()).or_default();
        e.0 += 1;
        e.1 += r.length_m;
        if !c.drum.is_empty() {
            let d = drums
                .entry((c.drum.clone(), c.type_id.clone()))
                .or_default();
            d.0 += 1;
            d.1 += r.length_m;
        }
    }
    let tname = |id: &str| {
        p.cable_type(id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| id.to_string())
    };
    let cables = cab
        .into_iter()
        .map(|(id, (count, len))| CableQty {
            name: tname(&id),
            weight_kg: round(
                len * p.cable_type(&id).map(|t| t.weight_kg_per_m).unwrap_or(0.0),
                2,
            ),
            type_id: id,
            cables: count,
            length_m: round(len, 2),
        })
        .collect();
    let mut drums: Vec<DrumQty> = drums
        .into_iter()
        .map(|((drum, id), (count, len))| DrumQty {
            drum,
            name: tname(&id),
            type_id: id,
            cables: count,
            length_m: round(len, 2),
        })
        .collect();
    drums.sort_by(|a, b| natural_cmp(&a.drum, &b.drum));
    Materials {
        trays,
        fittings,
        cables,
        drums,
        unrouted_cables: unrouted,
    }
}

pub fn materials_table(p: &Project, a: &Analysis, lang: &str) -> Table {
    let l = |k| label(lang, k);
    let m = materials(p, a);
    let mut rows = Vec::new();
    for x in &m.trays {
        let size = if x.kind == SegmentKind::Conduit {
            format!("Ø{}", x.width_mm)
        } else {
            format!("{}x{}", x.width_mm, x.height_mm)
        };
        rows.push(vec![
            t(l("tray_len")),
            t(l(x.kind.as_str())),
            t(&size),
            n(x.length_m, 2),
            t("m"),
            t(""),
        ]);
        rows.push(vec![
            t(l("pieces")),
            t(l(x.kind.as_str())),
            t(&size),
            n(x.pieces_est as f64, 0),
            t("pcs"),
            t(format!(
                "{} ({} m)",
                l("estimate"),
                p.settings.tray_piece_length_m
            )),
        ]);
        if x.supports_est > 0 {
            rows.push(vec![
                t(l("supports")),
                t(l(x.kind.as_str())),
                t(&size),
                n(x.supports_est as f64, 0),
                t("pcs"),
                t(format!(
                    "{} ({} m)",
                    l("estimate"),
                    p.settings.support_spacing_m
                )),
            ]);
        }
    }
    for f in &m.fittings {
        rows.push(vec![
            t(l("fittings")),
            t(l(f.kind)),
            t(format!("{}", f.width_mm)),
            n(f.count as f64, 0),
            t("pcs"),
            t(l("estimate")),
        ]);
    }
    for c in &m.cables {
        rows.push(vec![
            t(l("cable_len")),
            t(&c.name),
            t(format!("{}x", c.cables)),
            n(c.length_m, 2),
            t("m"),
            t(format!("{} kg", round(c.weight_kg, 1))),
        ]);
    }
    for d in &m.drums {
        rows.push(vec![
            t(l("drums")),
            t(&d.drum),
            t(&d.name),
            n(d.length_m, 2),
            t("m"),
            t(format!("{}x", d.cables)),
        ]);
    }
    Table {
        name: l("materials"),
        headers: ["section", "item", "size", "qty", "unit", "note"]
            .iter()
            .map(|k| l(k))
            .collect(),
        rows,
    }
}

pub fn issue_text(p: &Project, i: &crate::analysis::Issue) -> String {
    let mut parts: Vec<String> = i
        .params
        .iter()
        .map(|(k, v)| {
            format!(
                "{k}={}",
                v.as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| v.to_string())
            )
        })
        .collect();
    parts.sort();
    let _ = p;
    parts.join(", ")
}

pub fn issues_table(p: &Project, a: &Analysis, lang: &str) -> Table {
    let l = |k| label(lang, k);
    let tag: HashMap<&str, &str> = p
        .cables
        .iter()
        .map(|c| (c.id.as_str(), c.tag.as_str()))
        .collect();
    let rows = a
        .issues
        .iter()
        .map(|i| {
            vec![
                t(l(i.severity)),
                t(i.kind),
                t(i.segment.clone().unwrap_or_default()),
                t(i.cables
                    .iter()
                    .map(|c| tag.get(c.as_str()).copied().unwrap_or(c.as_str()))
                    .collect::<Vec<_>>()
                    .join(" ")),
                t(issue_text(p, i)),
            ]
        })
        .collect();
    Table {
        name: l("issues"),
        headers: ["severity", "kind", "segment", "cables", "detail"]
            .iter()
            .map(|k| l(k))
            .collect(),
        rows,
    }
}

pub fn all_tables(p: &Project, a: &Analysis, lang: &str) -> Vec<Table> {
    let mut v = vec![
        cables(p, a, lang),
        pulling_table(p, a, lang),
        segments_table(p, a, lang),
        materials_table(p, a, lang),
        issues_table(p, a, lang),
    ];
    if !p.drums.is_empty() {
        v.extend(drums::tables(&drums::plan(p, a), lang));
    }
    if p.cables.iter().any(|c| c.install.is_some()) {
        v.push(install::progress_table(p, a, lang));
    }
    v
}

fn cell_text(c: &Cell) -> String {
    match c {
        Cell::Text(s) => s.clone(),
        Cell::Num(v) => {
            if v.fract() == 0.0 && v.abs() < 1e15 {
                format!("{}", *v as i64)
            } else {
                format!("{v}")
            }
        }
    }
}

pub fn csv(table: &Table, delim: char) -> String {
    csv_text(table, delim, false)
}

pub fn csv_text(table: &Table, delim: char, exact: bool) -> String {
    let esc = |s: &str| {
        let s = if !exact
            && s.starts_with(['=', '+', '-', '@'])
            && s.len() > 1
            && !s[1..].chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            format!("'{s}")
        } else {
            s.to_string()
        };
        if s.contains(delim) || s.contains('"') || s.contains('\n') || s.contains('\r') {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s
        }
    };
    let mut out = String::from("\u{feff}");
    let line = |cells: Vec<String>| {
        cells
            .iter()
            .map(|c| esc(c))
            .collect::<Vec<_>>()
            .join(&delim.to_string())
    };
    out.push_str(&line(table.headers.clone()));
    out.push_str("\r\n");
    for r in &table.rows {
        out.push_str(&line(r.iter().map(cell_text).collect()));
        out.push_str("\r\n");
    }
    out
}

fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn md_esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('\n', " ")
}

fn summary(p: &Project, a: &Analysis, lang: &str) -> Vec<(String, String)> {
    let de = lang == "de";
    let x = &a.totals;
    let mut v = vec![
        (if de { "Projekt" } else { "Project" }, p.name.clone()),
        (if de { "Kabel" } else { "Cables" }, x.cables.to_string()),
        (
            if de {
                "Trassiert / fixiert"
            } else {
                "Routed / locked"
            },
            format!("{} / {}", x.routed, x.locked),
        ),
        (
            if de {
                "Ohne Weg / ungültig / nicht angeschlossen"
            } else {
                "No route / invalid / unconnected"
            },
            format!("{} / {} / {}", x.no_route, x.invalid, x.unconnected),
        ),
        (
            if de {
                "Kabellänge gesamt m"
            } else {
                "Total cable length m"
            },
            format!("{:.1}", x.cable_length_m),
        ),
        (
            if de {
                "Trassenlänge m"
            } else {
                "Tray length m"
            },
            format!("{:.1}", x.tray_length_m),
        ),
        (
            if de {
                "Abschnitte überfüllt / Warnung"
            } else {
                "Segments over / warning"
            },
            format!("{} / {}", x.segments_over, x.segments_warn),
        ),
        (
            if de {
                "Abschnitte mit Trennkonflikt"
            } else {
                "Segments with separation conflict"
            },
            x.separation.to_string(),
        ),
        (
            if de {
                "Max. Füllgrad (Benutzereinstellung)"
            } else {
                "Max. fill (user setting)"
            },
            format!("{} %", p.settings.max_fill_percent),
        ),
        (
            if de {
                "Reserve je Ende (Benutzereinstellung)"
            } else {
                "Reserve per end (user setting)"
            },
            format!("{} m", p.settings.reserve_per_end_m),
        ),
    ];
    v.push((
        if de { "Hinweis" } else { "Note" },
        if de {
            "Füllgrade, Trennregeln und Reserven sind Benutzereinstellungen. Dieser Bericht bestätigt keine Normkonformität (z. B. EN 50174, IEC 60364, NIN). Formteile, Stücke und Abhänger sind Schätzungen."
        } else {
            "Fill limits, separation rules and reserves are user settings. This report does not confirm compliance with any standard (for example EN 50174, IEC 60364, NIN). Fittings, pieces and supports are estimates."
        }
        .to_string(),
    ));
    v.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

pub fn markdown(p: &Project, a: &Analysis, lang: &str, generated: &str) -> String {
    let mut s = format!(
        "# OpenCable: {}\n\n{} {generated}\n\n",
        md_esc(&p.name),
        if lang == "de" {
            "Erstellt"
        } else {
            "Generated"
        }
    );
    for (k, v) in summary(p, a, lang) {
        s.push_str(&format!("- **{}**: {}\n", md_esc(&k), md_esc(&v)));
    }
    for tb in all_tables(p, a, lang) {
        s.push_str(&format!("\n## {}\n\n", md_esc(&tb.name)));
        if tb.rows.is_empty() {
            s.push_str("–\n");
            continue;
        }
        s.push_str(&format!(
            "| {} |\n",
            tb.headers
                .iter()
                .map(|h| md_esc(h))
                .collect::<Vec<_>>()
                .join(" | ")
        ));
        s.push_str(&format!(
            "|{}\n",
            tb.headers.iter().map(|_| "---|").collect::<String>()
        ));
        for r in &tb.rows {
            s.push_str(&format!(
                "| {} |\n",
                r.iter()
                    .map(|c| md_esc(&cell_text(c)))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
        }
    }
    s
}

pub fn html(p: &Project, a: &Analysis, lang: &str, generated: &str) -> String {
    let mut s = format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>OpenCable: {}</title><style>body{{font:13px system-ui,sans-serif;margin:24px;color:#1d2125}}table{{border-collapse:collapse;margin:8px 0 20px}}th,td{{border:1px solid #c8ccd0;padding:3px 6px;text-align:left;vertical-align:top}}th{{background:#eef0f2}}td.n{{text-align:right;font-variant-numeric:tabular-nums}}h1{{font-size:18px}}h2{{font-size:15px;margin-top:24px}}dl{{display:grid;grid-template-columns:max-content auto;gap:2px 12px}}dt{{font-weight:600}}</style></head><body>\n<h1>OpenCable: {}</h1>\n<p>{} {}</p>\n<dl>",
        if lang == "de" { "de-CH" } else { "en-GB" },
        html_esc(&p.name),
        html_esc(&p.name),
        if lang == "de" { "Erstellt" } else { "Generated" },
        html_esc(generated)
    );
    for (k, v) in summary(p, a, lang) {
        s.push_str(&format!(
            "<dt>{}</dt><dd>{}</dd>",
            html_esc(&k),
            html_esc(&v)
        ));
    }
    s.push_str("</dl>\n");
    for tb in all_tables(p, a, lang) {
        s.push_str(&format!(
            "<h2>{}</h2>\n<table><thead><tr>",
            html_esc(&tb.name)
        ));
        for h in &tb.headers {
            s.push_str(&format!("<th>{}</th>", html_esc(h)));
        }
        s.push_str("</tr></thead><tbody>\n");
        for r in &tb.rows {
            s.push_str("<tr>");
            for c in r {
                match c {
                    Cell::Num(_) => {
                        s.push_str(&format!("<td class=\"n\">{}</td>", html_esc(&cell_text(c))))
                    }
                    Cell::Text(x) => s.push_str(&format!("<td>{}</td>", html_esc(x))),
                }
            }
            s.push_str("</tr>\n");
        }
        s.push_str("</tbody></table>\n");
    }
    s.push_str("</body></html>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_and_neutralises_formulas() {
        let tb = Table {
            name: "x".into(),
            headers: vec!["a".into(), "b".into()],
            rows: vec![
                vec![t("=HV01"), t("x;y \"q\"")],
                vec![n(1.5, 2), t("-12.5")],
            ],
        };
        let s = csv(&tb, ';');
        assert!(s.starts_with('\u{feff}'));
        assert!(s.contains("'=HV01;\"x;y \"\"q\"\"\""), "{s}");
        assert!(s.contains("1.5;-12.5\r\n"), "{s}");
    }
}
