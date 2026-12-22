use crate::bcf::esc;
use crate::service::{iso, now_ms, Error, Host};
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct ModelRow {
    pub id: String,
    pub name: String,
    pub file: String,
    pub schema: String,
    pub discipline: String,
    pub unit: String,
    pub elements: usize,
    pub geometry: BTreeMap<String, usize>,
    pub unsupported: BTreeMap<String, usize>,
    pub crs: Option<CrsRow>,
    pub transform: Option<[f64; 4]>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CrsRow {
    pub name: Option<String>,
    pub eastings: f64,
    pub northings: f64,
    pub orthogonal_height: f64,
    pub rotation_deg: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElemRef {
    pub category: String,
    pub name: String,
    pub guid: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetailRow {
    pub change: String,
    pub element: ElemRef,
    pub geometry: bool,
    pub moved: Option<f64>,
    pub properties: Vec<[String; 3]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClashLine {
    pub id: String,
    pub status: String,
    pub kind: String,
    pub value: f64,
    pub group: String,
    pub storey: String,
    pub a: ElemRef,
    pub b: ElemRef,
    pub point: [f64; 3],
    pub issue: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TestRow {
    pub name: String,
    pub tolerance: f64,
    pub clearance: f64,
    pub run_at: Option<String>,
    pub ms: Option<f64>,
    pub total: usize,
    pub by_status: BTreeMap<String, usize>,
    pub groups: BTreeMap<String, usize>,
    pub suppressed_openings: usize,
    pub clashes: Vec<ClashLine>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IssueRow {
    pub guid: String,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub topic_type: String,
    pub assigned_to: String,
    pub created: String,
    pub comments: usize,
    pub viewpoints: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompareRow {
    pub old: String,
    pub new: String,
    pub added: usize,
    pub removed: usize,
    pub geometry_changed: usize,
    pub properties_changed: usize,
    pub unchanged: usize,
    pub details: Vec<DetailRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub tool: String,
    pub generated: String,
    pub project: String,
    pub author: String,
    pub models: Vec<ModelRow>,
    pub clash_tests: Vec<TestRow>,
    pub clash_total: usize,
    pub issues: Vec<IssueRow>,
    pub issues_by_status: BTreeMap<String, usize>,
    pub compare: Option<CompareRow>,
    pub notes: Vec<String>,
}

pub const MAX_ROWS: usize = 500;

pub fn build(
    h: &Host,
    compare: Option<(String, String)>,
    progress: &dyn Fn(&str, f64),
) -> Result<Report, Error> {
    let p = h.project()?;
    let mut models = Vec::new();
    let mut loaded = BTreeMap::new();
    for m in &p.models {
        let t = &m.transform;
        let transform = (!t.is_identity()).then_some([t.tx, t.ty, t.tz, t.rz_deg]);
        match h.load_path(Path::new(&m.path), progress) {
            Ok(l) => {
                let md = &l.model;
                let mut geometry = BTreeMap::new();
                let mut unsupported = BTreeMap::new();
                for e in &md.elements {
                    *geometry.entry(e.geom.kind.clone()).or_default() += 1;
                    for u in &e.geom.unsupported {
                        *unsupported.entry(u.clone()).or_default() += 1;
                    }
                }
                let crs = md.crs.map_conversion.as_ref().map(|mc| CrsRow {
                    name: md.crs.projected_crs.as_ref().map(|c| c.name.clone()),
                    eastings: mc.eastings,
                    northings: mc.northings,
                    orthogonal_height: mc.orthogonal_height,
                    rotation_deg: mc.rotation_deg,
                });
                models.push(ModelRow {
                    id: m.id.clone(),
                    name: m.name.clone(),
                    file: m.path.clone(),
                    schema: md.schema.clone(),
                    discipline: m.discipline.clone(),
                    unit: md.unit.name.clone(),
                    elements: md.elements.len(),
                    geometry,
                    unsupported,
                    crs,
                    transform,
                    error: None,
                });
                loaded.insert(m.id.clone(), l);
            }
            Err(e) => models.push(ModelRow {
                id: m.id.clone(),
                name: m.name.clone(),
                file: m.path.clone(),
                schema: String::new(),
                discipline: m.discipline.clone(),
                unit: String::new(),
                elements: 0,
                geometry: BTreeMap::new(),
                unsupported: BTreeMap::new(),
                crs: None,
                transform,
                error: Some(e.message),
            }),
        }
    }
    let mut tests = Vec::new();
    let mut total = 0;
    for t in &p.clash_tests {
        let mut by_status = BTreeMap::new();
        let mut groups = BTreeMap::new();
        let mut lines = Vec::new();
        if let Some(r) = &t.last {
            for c in &r.clashes {
                *by_status.entry(c.status.clone()).or_default() += 1;
                *groups.entry(c.group.clone()).or_default() += 1;
                if lines.len() < MAX_ROWS {
                    lines.push(ClashLine {
                        id: c.id.clone(),
                        status: c.status.clone(),
                        kind: format!("{:?}", c.kind).to_lowercase(),
                        value: c.value,
                        group: c.group.clone(),
                        storey: c.storey.clone(),
                        a: ElemRef {
                            category: c.a.category.clone(),
                            name: c.a.name.clone(),
                            guid: c.a.guid.clone(),
                        },
                        b: ElemRef {
                            category: c.b.category.clone(),
                            name: c.b.name.clone(),
                            guid: c.b.guid.clone(),
                        },
                        point: c.point,
                        issue: c.issue.clone(),
                    });
                }
            }
            total += r.clashes.iter().filter(|c| c.status != "resolved").count();
        }
        tests.push(TestRow {
            name: t.name.clone(),
            tolerance: t.tolerance,
            clearance: t.clearance,
            run_at: t.last.as_ref().map(|r| iso(r.at)),
            ms: t.last.as_ref().map(|r| r.ms),
            total: t.last.as_ref().map(|r| r.clashes.len()).unwrap_or(0),
            by_status,
            groups,
            suppressed_openings: t.last.as_ref().map(|r| r.suppressed_openings).unwrap_or(0),
            clashes: lines,
        });
    }
    let issues = h.issues()?;
    let mut issues_by_status = BTreeMap::new();
    for i in &issues {
        *issues_by_status
            .entry(if i.status.is_empty() {
                "Open".to_string()
            } else {
                i.status.clone()
            })
            .or_default() += 1;
    }
    let issues: Vec<IssueRow> = issues
        .iter()
        .map(|i| IssueRow {
            guid: i.guid.clone(),
            title: i.title.clone(),
            status: i.status.clone(),
            priority: i.priority.clone(),
            topic_type: i.topic_type.clone(),
            assigned_to: i.assigned_to.clone(),
            created: i.creation_date.clone(),
            comments: i.comments.len(),
            viewpoints: i.viewpoints.len(),
        })
        .collect();
    let compare = match compare {
        Some((a, b)) => {
            let (Some(la), Some(lb)) = (loaded.get(&a), loaded.get(&b)) else {
                return Err(Error::new(
                    "no_model",
                    "comparison models not loaded",
                    json!({ "old": a, "new": b }),
                ));
            };
            let d = crate::compare::diff(&la.model, &lb.model);
            let name = |id: &str| {
                p.models
                    .iter()
                    .find(|m| m.id == id)
                    .map(|m| m.name.clone())
                    .unwrap_or_default()
            };
            let er = |category: &str, name: &str, guid: &str| ElemRef {
                category: category.to_string(),
                name: name.to_string(),
                guid: guid.to_string(),
            };
            let mut details: Vec<DetailRow> = Vec::new();
            for (change, list) in [("added", &d.added), ("removed", &d.removed)] {
                for x in list.iter().take(50) {
                    details.push(DetailRow {
                        change: change.into(),
                        element: er(&x.category, &x.name, &x.guid),
                        geometry: false,
                        moved: None,
                        properties: Vec::new(),
                    });
                }
            }
            for x in d.changed.iter().take(100) {
                details.push(DetailRow {
                    change: "changed".into(),
                    element: er(&x.category, &x.name, &x.guid),
                    geometry: x.geometry,
                    moved: x.moved,
                    properties: x
                        .changes
                        .iter()
                        .map(|c| [c.field.clone(), c.old.clone(), c.new.clone()])
                        .collect(),
                });
            }
            Some(CompareRow {
                old: name(&a),
                new: name(&b),
                added: d.added.len(),
                removed: d.removed.len(),
                geometry_changed: d.changed.iter().filter(|c| c.geometry).count(),
                properties_changed: d.changed.iter().filter(|c| !c.changes.is_empty()).count(),
                unchanged: d.unchanged,
                details,
            })
        }
        None => None,
    };
    let mut hints = vec![
        "openings_not_subtracted".to_string(),
        "row_limit".to_string(),
    ];
    if models.iter().any(|m| !m.unsupported.is_empty()) {
        hints.push("unsupported_geometry".into());
    }
    Ok(Report {
        tool: format!("OpenBIM {}", env!("CARGO_PKG_VERSION")),
        generated: iso(now_ms()),
        project: p.name,
        author: p.author,
        models,
        clash_tests: tests,
        clash_total: total,
        issues,
        issues_by_status,
        compare,
        notes: hints,
    })
}

fn l<'a>(de: bool, en: &'a str, d: &'a str) -> &'a str {
    if de {
        d
    } else {
        en
    }
}

fn status(k: &str, de: bool) -> String {
    let (en, d) = match k {
        "new" => ("New", "Neu"),
        "active" => ("Active", "Aktiv"),
        "reviewed" => ("Reviewed", "Geprüft"),
        "approved" => ("Approved", "Genehmigt"),
        "resolved" => ("Resolved", "Behoben"),
        "hard" => ("Hard", "Hart"),
        "clearance" => ("Clearance", "Abstand"),
        "mesh" => ("exact geometry", "exakte Geometrie"),
        "bbox" => ("box (fallback)", "Quader (Ersatz)"),
        "partial" => ("partly", "teilweise"),
        "none" => ("no geometry", "keine Geometrie"),
        "architectural" => ("Architecture", "Architektur"),
        "structural" => ("Structure", "Tragwerk"),
        "mep_hvac" => ("HVAC", "HLK"),
        "electrical" => ("Electrical", "Elektro"),
        "plumbing" => ("Plumbing", "Sanitär"),
        "other" => ("Other", "Andere"),
        _ => return k.to_string(),
    };
    l(de, en, d).to_string()
}

pub fn category(c: &str, de: bool) -> String {
    let k = c.strip_prefix("IFC").unwrap_or(c);
    let (en, d) = match k {
        "WALL" | "WALLSTANDARDCASE" => ("Wall", "Wand"),
        "SLAB" => ("Slab", "Decke"),
        "DOOR" => ("Door", "Tür"),
        "WINDOW" => ("Window", "Fenster"),
        "COLUMN" => ("Column", "Stütze"),
        "BEAM" => ("Beam", "Träger"),
        "MEMBER" => ("Member", "Stab"),
        "FOOTING" => ("Footing", "Fundament"),
        "PLATE" => ("Plate", "Platte"),
        "ROOF" => ("Roof", "Dach"),
        "STAIR" => ("Stair", "Treppe"),
        "RAILING" => ("Railing", "Geländer"),
        "COVERING" => ("Covering", "Bekleidung"),
        "FURNITURE" => ("Furniture", "Möbel"),
        "CURTAINWALL" => ("Curtain wall", "Vorhangfassade"),
        "DUCTSEGMENT" => ("Duct segment", "Luftkanal"),
        "DUCTFITTING" => ("Duct fitting", "Luftkanal-Formstück"),
        "PIPESEGMENT" => ("Pipe segment", "Rohr"),
        "PIPEFITTING" => ("Pipe fitting", "Rohr-Formstück"),
        "AIRTERMINAL" => ("Air terminal", "Luftdurchlass"),
        "CABLECARRIERSEGMENT" => ("Cable carrier segment", "Kabeltrasse"),
        "CABLECARRIERFITTING" => ("Cable carrier fitting", "Kabeltrassen-Formstück"),
        "CABLESEGMENT" => ("Cable segment", "Kabel"),
        "LIGHTFIXTURE" => ("Light fixture", "Leuchte"),
        "VALVE" => ("Valve", "Armatur"),
        "FLOWTERMINAL" => ("Flow terminal", "Endgerät"),
        "FLOWSEGMENT" => ("Flow segment", "Leitungssegment"),
        "BUILDINGELEMENTPROXY" => ("Proxy", "Platzhalter"),
        _ => return c.to_string(),
    };
    l(de, en, d).to_string()
}

fn elem(e: &ElemRef, de: bool) -> String {
    format!("{} {} ({})", category(&e.category, de), e.name, e.guid).replace('|', "/")
}

fn crs_text(m: &ModelRow, de: bool) -> String {
    match &m.crs {
        Some(c) => format!(
            "{} (E {}, N {}, H {}, {} {}°)",
            c.name.clone().unwrap_or_else(|| l(
                de,
                "IfcMapConversion without CRS name",
                "IfcMapConversion ohne KBS-Name"
            )
            .to_string()),
            num(c.eastings, 3, de),
            num(c.northings, 3, de),
            num(c.orthogonal_height, 3, de),
            l(de, "rotation", "Drehung"),
            num(c.rotation_deg, 4, de)
        ),
        None if m.error.is_some() => "–".into(),
        None => l(
            de,
            "not available: no IfcMapConversion in the file",
            "nicht verfügbar: keine IfcMapConversion in der Datei",
        )
        .into(),
    }
}

fn transform_text(m: &ModelRow, de: bool) -> String {
    if let Some(e) = &m.error {
        return format!("{}: {e}", l(de, "not loaded", "nicht geladen"));
    }
    match m.transform {
        Some([x, y, z, r]) => format!(
            "dx {} m, dy {} m, dz {} m, rz {}°",
            num(x, 3, de),
            num(y, 3, de),
            num(z, 3, de),
            num(r, 3, de)
        ),
        None => l(de, "none", "keine").into(),
    }
}

fn note(n: &str, de: bool) -> String {
    match n {
        "openings_not_subtracted" => l(
            de,
            "Geometry: openings are not subtracted and boolean differences are ignored; clashes inside opening boxes are suppressed.",
            "Geometrie: Öffnungen werden nicht abgezogen und boolesche Differenzen ignoriert; Kollisionen innerhalb von Öffnungsquadern werden unterdrückt.",
        )
        .into(),
        "row_limit" => format!(
            "{} {MAX_ROWS} {}",
            l(de, "Clash lists are limited to", "Kollisionslisten sind auf"),
            l(
                de,
                "rows per test; totals count all rows.",
                "Zeilen pro Prüfung begrenzt; Summen zählen alle Zeilen."
            )
        ),
        "unsupported_geometry" => l(
            de,
            "Some elements use geometry types this version does not mesh; they are shown as bounding boxes or not shown (see unsupported geometry).",
            "Einige Bauteile verwenden Geometrietypen, die diese Version nicht vernetzt; sie werden als Quader oder gar nicht dargestellt (siehe nicht unterstützte Geometrie).",
        )
        .into(),
        _ => n.into(),
    }
}

fn detail(d: &DetailRow, de: bool) -> String {
    let mut s = format!(
        "{} {}",
        match d.change.as_str() {
            "added" => l(de, "added", "neu"),
            "removed" => l(de, "removed", "entfernt"),
            _ => l(de, "changed", "geändert"),
        },
        elem(&d.element, de)
    );
    if d.geometry {
        s.push_str(&format!("; {}", l(de, "geometry", "Geometrie")));
        if let Some(m) = d.moved {
            s.push_str(&format!(
                " {} {} m",
                l(de, "moved", "verschoben um"),
                num(m, 3, de)
            ));
        }
    }
    for [f, a, b] in &d.properties {
        s.push_str(&format!("; {f}: '{a}' → '{b}'"));
    }
    s
}

pub fn num(x: f64, dec: usize, de: bool) -> String {
    let s = format!("{:.*}", dec, x.abs());
    let (int, frac) = s
        .split_once('.')
        .map(|(a, b)| (a.to_string(), Some(b.to_string())))
        .unwrap_or((s.clone(), None));
    let mut g = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            g.push(if de { '’' } else { ',' });
        }
        g.push(ch);
    }
    let sign = if x < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') {
        "-"
    } else {
        ""
    };
    match frac {
        Some(f) => format!("{sign}{g}.{f}"),
        None => format!("{sign}{g}"),
    }
}

pub fn date(iso: &str, de: bool) -> String {
    if iso.len() < 16 {
        return iso.to_string();
    }
    let (y, m, d, t) = (&iso[0..4], &iso[5..7], &iso[8..10], &iso[11..16]);
    if de {
        format!("{d}.{m}.{y} {t} UTC")
    } else {
        format!("{d}/{m}/{y} {t} UTC")
    }
}

pub fn markdown(r: &Report, de: bool) -> String {
    let mut o = String::new();
    o.push_str(&format!(
        "# {} – {}\n\n",
        l(de, "Coordination report", "Koordinationsbericht"),
        r.project
    ));
    o.push_str(&format!(
        "{}: {} · {}: {} · {}\n\n",
        l(de, "Generated", "Erstellt"),
        date(&r.generated, de),
        l(de, "Author", "Autor"),
        if r.author.is_empty() {
            "–"
        } else {
            &r.author
        },
        r.tool
    ));
    o.push_str(&format!("## {}\n\n", l(de, "Models", "Modelle")));
    o.push_str(&format!(
        "| {} | {} | {} | {} | {} | {} | {} |\n|---|---|---|---|---|---|---|\n",
        l(de, "Model", "Modell"),
        "Schema",
        l(de, "Discipline", "Disziplin"),
        l(de, "Elements", "Elemente"),
        l(de, "Geometry", "Geometrie"),
        l(de, "CRS", "KBS"),
        l(de, "Transform", "Transformation")
    ));
    for m in &r.models {
        let g: Vec<String> = m
            .geometry
            .iter()
            .map(|(k, v)| format!("{} {}", status(k, de), num(*v as f64, 0, de)))
            .collect();
        o.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} |\n",
            m.name,
            m.schema,
            status(&m.discipline, de),
            num(m.elements as f64, 0, de),
            g.join(", "),
            crs_text(m, de),
            transform_text(m, de)
        ));
    }
    for m in r.models.iter().filter(|m| !m.unsupported.is_empty()) {
        let u: Vec<String> = m
            .unsupported
            .iter()
            .map(|(k, v)| format!("{k} ({v})"))
            .collect();
        o.push_str(&format!(
            "\n{} {}: {}\n",
            l(
                de,
                "Unsupported geometry in",
                "Nicht unterstützte Geometrie in"
            ),
            m.name,
            u.join(", ")
        ));
    }
    o.push_str(&format!(
        "\n## {}\n\n",
        l(de, "Clash tests", "Kollisionsprüfungen")
    ));
    if r.clash_tests.is_empty() {
        o.push_str(&format!(
            "{}\n",
            l(
                de,
                "No clash tests defined.",
                "Keine Kollisionsprüfungen definiert."
            )
        ));
    }
    for t in &r.clash_tests {
        o.push_str(&format!("### {}\n\n", t.name));
        o.push_str(&format!(
            "{}: {} m · {}: {} m · ",
            l(de, "Tolerance", "Toleranz"),
            num(t.tolerance, 3, de),
            l(de, "Clearance", "Abstand"),
            num(t.clearance, 3, de)
        ));
        match (&t.run_at, t.ms) {
            (Some(a), Some(ms)) => o.push_str(&format!(
                "{}: {} ({} ms)\n\n",
                l(de, "Run", "Ausgeführt"),
                date(a, de),
                num(ms, 0, de)
            )),
            _ => o.push_str(&format!("{}\n\n", l(de, "not run", "nicht ausgeführt"))),
        }
        if t.run_at.is_none() {
            continue;
        }
        let st: Vec<String> = t
            .by_status
            .iter()
            .map(|(k, v)| format!("{}: {v}", status(k, de)))
            .collect();
        o.push_str(&format!(
            "{}: {} ({}) · {}: {}\n\n",
            l(de, "Clashes", "Kollisionen"),
            t.total,
            st.join(", "),
            l(de, "suppressed in openings", "in Öffnungen unterdrückt"),
            t.suppressed_openings
        ));
        if !t.groups.is_empty() {
            o.push_str(&format!(
                "| {} | {} |\n|---|---:|\n",
                l(de, "Group", "Gruppe"),
                l(de, "Count", "Anzahl")
            ));
            for (g, n) in &t.groups {
                let g: Vec<String> = g.split(" × ").map(|c| category(c, de)).collect();
                o.push_str(&format!("| {} | {n} |\n", g.join(" × ")));
            }
            o.push('\n');
            o.push_str(&format!(
                "| ID | Status | {} | {} | {} | A | B | {} |\n|---|---|---|---:|---|---|---|---|\n",
                l(de, "Kind", "Art"),
                l(de, "Value (m)", "Wert (m)"),
                l(de, "Storey", "Geschoss"),
                l(de, "Issue", "Pendenz")
            ));
            for c in &t.clashes {
                o.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
                    c.id,
                    status(&c.status, de),
                    status(&c.kind, de),
                    num(c.value, 3, de),
                    c.storey,
                    elem(&c.a, de),
                    elem(&c.b, de),
                    c.issue.clone().unwrap_or_default()
                ));
            }
            o.push('\n');
        }
    }
    o.push_str(&format!(
        "## {}\n\n",
        l(de, "Issues (BCF)", "Pendenzen (BCF)")
    ));
    if r.issues.is_empty() {
        o.push_str(&format!("{}\n", l(de, "No issues.", "Keine Pendenzen.")));
    } else {
        let st: Vec<String> = r
            .issues_by_status
            .iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect();
        o.push_str(&format!(
            "{}\n\n| {} | Status | {} | {} | {} | {} |\n|---|---|---|---|---|---:|\n",
            st.join(" · "),
            l(de, "Title", "Titel"),
            l(de, "Type", "Typ"),
            l(de, "Priority", "Priorität"),
            l(de, "Created", "Erstellt"),
            l(de, "Comments", "Kommentare")
        ));
        for i in &r.issues {
            o.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                i.title.replace('|', "/"),
                i.status,
                i.topic_type,
                i.priority,
                date(&i.created, de),
                i.comments
            ));
        }
    }
    if let Some(c) = &r.compare {
        o.push_str(&format!(
            "\n## {}: {} → {}\n\n",
            l(de, "Revision comparison", "Revisionsvergleich"),
            c.old,
            c.new
        ));
        o.push_str(&format!(
            "{}: {} · {}: {} · {}: {} · {}: {} · {}: {}\n\n",
            l(de, "Added", "Neu"),
            c.added,
            l(de, "Removed", "Entfernt"),
            c.removed,
            l(de, "Geometry changed", "Geometrie geändert"),
            c.geometry_changed,
            l(de, "Properties changed", "Eigenschaften geändert"),
            c.properties_changed,
            l(de, "Unchanged", "Unverändert"),
            c.unchanged
        ));
        for d in &c.details {
            o.push_str(&format!("- {}\n", detail(d, de)));
        }
    }
    o.push_str(&format!("\n## {}\n\n", l(de, "Notes", "Hinweise")));
    for n in &r.notes {
        o.push_str(&format!("- {}\n", note(n, de)));
    }
    o
}

pub fn html(r: &Report, de: bool) -> String {
    let md = markdown(r, de);
    let mut body = String::new();
    let mut in_table = false;
    let mut in_list = false;
    let mut header_row = true;
    for line in md.lines() {
        if line.starts_with('|') {
            if line.starts_with("|---") || line.starts_with("|--") {
                continue;
            }
            if !in_table {
                body.push_str("<table>");
                in_table = true;
                header_row = true;
            }
            let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
            let tag = if header_row { "th" } else { "td" };
            body.push_str("<tr>");
            for c in cells {
                body.push_str(&format!("<{tag}>{}</{tag}>", esc(c)));
            }
            body.push_str("</tr>\n");
            header_row = false;
            continue;
        } else if in_table {
            body.push_str("</table>\n");
            in_table = false;
        }
        if let Some(x) = line.strip_prefix("- ") {
            if !in_list {
                body.push_str("<ul>");
                in_list = true;
            }
            body.push_str(&format!("<li>{}</li>", esc(x)));
            continue;
        } else if in_list {
            body.push_str("</ul>\n");
            in_list = false;
        }
        if let Some(x) = line.strip_prefix("### ") {
            body.push_str(&format!("<h3>{}</h3>\n", esc(x)));
        } else if let Some(x) = line.strip_prefix("## ") {
            body.push_str(&format!("<h2>{}</h2>\n", esc(x)));
        } else if let Some(x) = line.strip_prefix("# ") {
            body.push_str(&format!("<h1>{}</h1>\n", esc(x)));
        } else if !line.trim().is_empty() {
            body.push_str(&format!("<p>{}</p>\n", esc(line)));
        }
    }
    if in_table {
        body.push_str("</table>\n");
    }
    if in_list {
        body.push_str("</ul>\n");
    }
    format!(
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>body{{font:13px/1.45 system-ui,sans-serif;margin:24px;color:#1d1d1f}}h1{{font-size:20px}}h2{{font-size:16px;margin-top:24px;border-bottom:1px solid #ccc}}h3{{font-size:14px}}table{{border-collapse:collapse;margin:8px 0}}th,td{{border:1px solid #d0d0d0;padding:3px 6px;text-align:left;vertical-align:top}}th{{background:#f2f2f2}}</style>\n</head>\n<body>\n{}</body>\n</html>\n",
        if de { "de-CH" } else { "en-GB" },
        esc(&format!("{} – {}", l(de, "Coordination report", "Koordinationsbericht"), r.project)),
        body
    )
}

pub fn write(r: &Report, dir: &Path, lang: &str) -> Result<Vec<String>, Error> {
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let de = lang == "de";
    let mut files = Vec::new();
    for (name, data) in [
        (
            "coordination-report.json",
            serde_json::to_string_pretty(r).unwrap_or_default(),
        ),
        ("coordination-report.md", markdown(r, de)),
        ("coordination-report.html", html(r, de)),
    ] {
        let p = dir.join(name);
        std::fs::write(&p, data).map_err(|e| Error::io(&p, e))?;
        files.push(p.display().to_string());
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swiss_numbers() {
        assert_eq!(num(1234.5, 2, true), "1’234.50");
        assert_eq!(num(1234.5, 2, false), "1,234.50");
        assert_eq!(num(-0.0001, 3, true), "0.000");
        assert_eq!(num(-12.0, 0, true), "-12");
        assert_eq!(date("2026-12-03T08:05:00Z", true), "03.12.2026 08:05 UTC");
    }
}
