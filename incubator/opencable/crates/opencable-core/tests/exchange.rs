use opencable_core::analysis::{analyse, route_all, RouteState};
use opencable_core::model::{Cable, Project, SegmentKind, Status};
use opencable_core::{ifc, reports, sample, xlsx};

fn fixture() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sample-mm.ifc"
    ))
    .unwrap()
}

fn close(a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6 && (a.2 - b.2).abs() < 1e-6
}

#[test]
fn reads_the_ifc_fixture_with_units_placements_and_geometry() {
    let d = ifc::read(&fixture()).unwrap();
    assert_eq!(d.schema, "IFC4");
    assert_eq!(d.unit_m, 0.001);
    assert!(!d.unit_assumed);
    assert_eq!(d.segments.len(), 3);
    let a = &d.segments[0];
    assert_eq!(
        (a.name.as_str(), a.kind, a.geometry),
        ("Tray A", SegmentKind::Tray, "axis")
    );
    assert!(
        close(a.a, (0.0, 0.0, 3.0)) && close(a.b, (0.0, 10.0, 3.0)),
        "{:?} {:?}",
        a.a,
        a.b
    );
    assert_eq!((a.width_mm, a.height_mm), (300.0, 60.0));
    let b = &d.segments[1];
    assert_eq!((b.kind, b.geometry), (SegmentKind::Ladder, "body"));
    assert!(
        close(b.a, (0.0, 10.0, 3.0)) && close(b.b, (-6.0, 10.0, 3.0)),
        "{:?} {:?}",
        b.a,
        b.b
    );
    assert_eq!((b.width_mm, b.height_mm), (200.0, 60.0));
    let c = &d.segments[2];
    assert_eq!(c.kind, SegmentKind::Conduit);
    assert_eq!(c.width_mm, 32.0);
    assert!(
        close(c.a, (0.0, 5.0, 3.0)) && close(c.b, (0.0, 5.0, 1.5)),
        "{:?} {:?}",
        c.a,
        c.b
    );
    assert_eq!(d.fittings.len(), 1);
    assert!(close(d.fittings[0].p, (0.0, 10.0, 3.0)));
    assert_eq!(d.equipment.len(), 2);
    let board = d.equipment.iter().find(|e| e.tag == "=HV01").unwrap();
    assert!(close(board.p, (0.0, -1.0, 1.0)), "{:?}", board.p);
    assert_eq!(board.location, "Room 001");
    let outlet = d.equipment.iter().find(|e| e.name == "Outlet 1").unwrap();
    assert_eq!(outlet.tag, "Outlet 1");
    assert_eq!(outlet.location, "Level 1");
    assert!(close(outlet.p, (-0.5, 5.0, 0.3)), "{:?}", outlet.p);
    assert_eq!(d.cable_segments, 1);
    assert_eq!(d.skipped.len(), 1);
    assert_eq!(d.skipped[0].reason, "unsupported_geometry");
}

#[test]
fn import_merges_nodes_splits_t_junctions_and_routes_a_cable() {
    let d = ifc::read(&fixture()).unwrap();
    let mut p = Project::new("ifc");
    p.categories = sample::categories();
    p.cable_types = sample::cable_types();
    let r = ifc::apply(&mut p, &d, 0.05);
    assert_eq!(r.nodes_added, 5);
    assert_eq!(r.segments_added, 3);
    assert_eq!(r.segments_split, 1);
    assert_eq!(r.equipment_added, 2);
    assert_eq!(p.segments.len(), 4);
    assert_eq!(p.nodes.len(), 5);
    let fitting = p.nodes.iter().find(|n| n.name == "Bend 1").unwrap();
    assert!(close(fitting.p(), (0.0, 10.0, 3.0)));
    let board = p
        .equipment
        .iter()
        .find(|e| e.tag == "=HV01")
        .unwrap()
        .id
        .clone();
    let outlet = p
        .equipment
        .iter()
        .find(|e| e.tag == "Outlet 1")
        .unwrap()
        .id
        .clone();
    p.cables.push(Cable {
        id: "W1".into(),
        tag: "WP-001".into(),
        type_id: "T2".into(),
        from: board,
        to: outlet,
        system: "P".into(),
        status: Status::Planned,
        extra_reserve_m: 0.0,
        waypoints: vec![],
        drum: String::new(),
        drum_auto: false,
        notes: String::new(),
        route: None,
        install: None,
    });
    let a = analyse(&p);
    let rt = &a.routes[0];
    assert_eq!(rt.state, RouteState::Routed);
    assert_eq!(rt.steps.len(), 2);
    assert!((rt.path_m - 6.5).abs() < 1e-6, "{}", rt.path_m);
    assert!((rt.drop_from_m - 3.0).abs() < 1e-6, "{}", rt.drop_from_m);
    assert!((rt.drop_to_m - 1.7).abs() < 1e-6, "{}", rt.drop_to_m);
    assert!((rt.length_m - 13.2).abs() < 1e-6);
    let again = ifc::apply(&mut p, &d, 0.05);
    assert_eq!(again.equipment_updated, 2);
    assert_eq!(again.equipment_added, 0);
    assert_eq!(again.segments_replaced, 3);
    assert_eq!(again.nodes_added, 0);
    assert_eq!(p.equipment.len(), 2);
}

#[test]
fn export_ifc_and_read_it_back() {
    let mut p = sample::demo();
    let (a, _) = route_all(&mut p);
    let text = ifc::export(&p, &a, "demo.ifc", "2026-12-10T10:00:00");
    assert!(text.starts_with("ISO-10303-21;"));
    assert!(text.contains("FILE_SCHEMA(('IFC4'));"));
    assert!(text.contains("not verified with BIM authoring tools"));
    let back = ifc::read(&text).unwrap();
    assert_eq!(back.unit_m, 1.0);
    assert_eq!(back.segments.len(), p.segments.len());
    assert_eq!(back.cable_segments, a.totals.routed + a.totals.locked);
    assert_eq!(back.equipment.len(), p.equipment.len());
    let s1 = back.segments.iter().find(|s| s.name == "S1").unwrap();
    let n0 = p.node("C0").unwrap();
    assert!(close(s1.a, n0.p()));
    assert_eq!(s1.width_mm, 300.0);
    let conduit = back
        .segments
        .iter()
        .find(|s| s.kind == SegmentKind::Conduit)
        .unwrap();
    assert_eq!(conduit.width_mm, 32.0);
    let hv = back.equipment.iter().find(|e| e.tag == "=HV01").unwrap();
    assert!(close(hv.p, (1.0, 8.0, 0.0)));
    let parsed = ifc::parse(&text).unwrap();
    let cs = parsed
        .entities
        .values()
        .filter(|e| e.ty == "IFCCABLESEGMENT")
        .count();
    assert_eq!(cs, back.cable_segments);
    let mut q = Project::new("re-import");
    q.categories = sample::categories();
    let r = ifc::apply(&mut q, &back, 0.01);
    assert_eq!(r.segments_added, p.segments.len());
    assert_eq!(q.nodes.len(), p.nodes.len());
    assert_eq!(
        ifc::export(&p, &a, "demo.ifc", "2026-12-10T10:00:00"),
        text,
        "export is deterministic"
    );
}

#[test]
fn xlsx_export_round_trip_and_csv_html_markdown() {
    let p = sample::demo();
    let a = analyse(&p);
    let tables = reports::all_tables(&p, &a, "de");
    let bytes = xlsx::write(&tables).unwrap();
    let sheets = xlsx::read(&bytes).unwrap();
    let names: Vec<&str> = sheets.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Kabel",
            "Einzugsliste",
            "Trassenabschnitte",
            "Material",
            "Probleme"
        ]
    );
    let cab = &sheets[0].1;
    assert_eq!(cab.len(), p.cables.len() + 1);
    assert_eq!(cab[0][0], "Kennzeichen");
    assert_eq!(cab[1][0], "WC-001");
    let len_col = cab[0].iter().position(|h| h == "Länge m").unwrap();
    let total: f64 = cab[1..]
        .iter()
        .map(|r| r[len_col].parse::<f64>().unwrap_or(0.0))
        .sum();
    assert!((total - a.totals.cable_length_m).abs() < 0.1, "{total}");
    assert_eq!(sheets[4].1.len(), a.issues.len() + 1);
    let csv = reports::csv(&reports::pulling_table(&p, &a, "en"), ';');
    let lines: Vec<&str> = csv.trim_end().split("\r\n").collect();
    assert_eq!(lines.len(), 48);
    assert!(lines[0].starts_with("\u{feff}Drum;Tag;Cable type;From;To;Length m"));
    assert!(lines.iter().any(|l| l.contains("'=HV01")));
    let html = reports::html(&p, &a, "en", "2026-12-10");
    assert!(html.contains("does not confirm compliance"));
    assert!(html.contains("<td class=\"n\">"));
    let md = reports::markdown(&p, &a, "de", "2026-12-10");
    assert!(md.contains("## Einzugsliste"));
    assert!(md.contains("bestätigt keine Normkonformität"));
}

#[test]
fn rejects_broken_ifc() {
    assert_eq!(
        ifc::read("ISO-10303-21;\nHEADER;\nENDSEC;\n")
            .unwrap_err()
            .code,
        "not_ifc"
    );
    assert_eq!(
        ifc::read("ISO-10303-21;\nDATA;\n#1=IFCWALL('x',;\nENDSEC;")
            .unwrap_err()
            .code,
        "ifc_syntax"
    );
    let d = ifc::read(
        "ISO-10303-21;\nDATA;\n#1=IFCCABLECARRIERSEGMENT('g',$,'n',$,$,#99,$,$,$);\nENDSEC;",
    )
    .unwrap();
    assert!(d.unit_assumed);
    assert_eq!(d.skipped.len(), 1);
}
