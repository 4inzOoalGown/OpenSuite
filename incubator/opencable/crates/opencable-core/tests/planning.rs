use opencable_core::analysis::{analyse, route_all, FillState, RouteState};
use opencable_core::model::*;
use opencable_core::numbering;
use opencable_core::reports;

fn node(id: &str, x: f64, y: f64) -> Node {
    Node {
        id: id.into(),
        name: format!("Node {id}"),
        x,
        y,
        z: 3.0,
        source: None,
    }
}

fn seg(id: &str, a: &str, b: &str, w: f64) -> Segment {
    Segment {
        id: id.into(),
        name: String::new(),
        from: a.into(),
        to: b.into(),
        kind: SegmentKind::Tray,
        width_mm: w,
        height_mm: 50.0,
        max_fill_percent: None,
        allowed: vec![],
        compartments: vec![],
        ifc_guid: None,
    }
}

fn eq(id: &str, x: f64, y: f64, node: &str) -> Equipment {
    Equipment {
        id: id.into(),
        tag: format!("={}", id.to_uppercase()),
        name: String::new(),
        location: String::new(),
        x,
        y,
        z: 0.0,
        node: Some(node.into()),
        ifc_guid: None,
    }
}

fn ty(id: &str, od: f64, cat: &str) -> CableType {
    CableType {
        id: id.into(),
        name: format!("Type {id}"),
        conductors: String::new(),
        cross_section_mm2: 0.0,
        outer_diameter_mm: od,
        weight_kg_per_m: 0.5,
        min_bend_factor: 8.0,
        voltage: String::new(),
        category: cat.into(),
        sample: true,
    }
}

fn cable(id: &str, t: &str, from: &str, to: &str) -> Cable {
    Cable {
        id: id.into(),
        tag: id.to_uppercase(),
        type_id: t.into(),
        from: from.into(),
        to: to.into(),
        system: "P".into(),
        status: Status::Planned,
        extra_reserve_m: 0.0,
        waypoints: vec![],
        drum: String::new(),
        drum_auto: false,
        notes: String::new(),
        route: None,
        install: None,
    }
}

fn net() -> Project {
    let mut p = Project::new("test");
    p.categories = ["power", "data", "safety"]
        .iter()
        .map(|c| Category {
            id: c.to_string(),
            name: c.to_string(),
            color: String::new(),
        })
        .collect();
    p.cable_types = vec![
        ty("P", 20.0, "power"),
        ty("D", 10.0, "data"),
        ty("S", 8.0, "safety"),
    ];
    p.nodes = vec![
        node("A", 0.0, 0.0),
        node("B", 10.0, 0.0),
        node("C", 10.0, 10.0),
        node("D", 0.0, 12.0),
        node("E", 20.0, 0.0),
    ];
    p.segments = vec![
        seg("AB", "A", "B", 100.0),
        seg("BC", "B", "C", 400.0),
        seg("CD", "C", "D", 400.0),
        seg("DA", "D", "A", 400.0),
        seg("BE", "B", "E", 200.0),
    ];
    p.equipment = vec![
        eq("e1", 0.0, 0.0, "A"),
        eq("e2", 20.0, 0.0, "E"),
        eq("e3", 10.0, 10.0, "C"),
    ];
    p
}

fn path(a: &opencable_core::analysis::Analysis, i: usize) -> Vec<String> {
    a.routes[i].nodes.clone()
}

#[test]
fn shortest_route_and_length_breakdown() {
    let mut p = net();
    p.cables = vec![cable("w1", "P", "e1", "e3")];
    let a = analyse(&p);
    let r = &a.routes[0];
    assert_eq!(r.state, RouteState::Routed);
    assert_eq!(r.nodes, vec!["A", "B", "C"]);
    assert_eq!(
        r.steps
            .iter()
            .map(|s| s.segment.as_str())
            .collect::<Vec<_>>(),
        vec!["AB", "BC"]
    );
    assert_eq!(r.path_m, 20.0);
    assert_eq!(r.drop_from_m, 3.0);
    assert_eq!(r.drop_to_m, 3.0);
    assert_eq!(r.reserve_m, 2.0);
    assert_eq!(r.length_m, 28.0);
    p.cables[0].extra_reserve_m = 1.5;
    p.settings.reserve_per_end_m = 0.5;
    assert_eq!(analyse(&p).routes[0].length_m, 20.0 + 6.0 + 1.0 + 1.5);
}

#[test]
fn equipment_without_node_attaches_to_nearest_node_with_horizontal_and_vertical_drop() {
    let mut p = net();
    p.equipment[0].node = None;
    p.equipment[0].x = 9.0;
    p.equipment[0].y = 1.0;
    p.cables = vec![cable("w1", "P", "e1", "e2")];
    let r = &analyse(&p).routes[0];
    assert_eq!(r.nodes, vec!["B", "E"]);
    assert!(
        (r.drop_from_m - (2f64.sqrt() + 3.0)).abs() < 1e-3,
        "{}",
        r.drop_from_m
    );
}

#[test]
fn waypoints_force_the_route_through_a_node() {
    let mut p = net();
    let mut c = cable("w1", "P", "e1", "e3");
    c.waypoints = vec!["D".into()];
    p.cables = vec![c];
    let r = &analyse(&p).routes[0];
    assert_eq!(r.nodes, vec!["A", "D", "C"]);
    assert!((r.path_m - (12.0 + 104f64.sqrt())).abs() < 1e-3);
}

#[test]
fn fill_ratio_reserve_and_warning_level() {
    let mut p = net();
    p.cables = (0..6)
        .map(|i| cable(&format!("w{i}"), "P", "e1", "e2"))
        .collect();
    let a = analyse(&p);
    let ab = &a.segments[0];
    let area = std::f64::consts::PI * 100.0;
    assert_eq!(ab.cables, 6);
    assert_eq!(ab.area_mm2, 5000.0);
    assert!((ab.used_mm2 - 6.0 * area).abs() < 0.1);
    assert!(
        (ab.fill_percent - 6.0 * area / 50.0).abs() < 0.01,
        "{}",
        ab.fill_percent
    );
    assert_eq!(ab.max_percent, 40.0);
    assert!((ab.reserve_mm2 - (2000.0 - 6.0 * area)).abs() < 0.1);
    assert_eq!(ab.state, FillState::Warn);
    assert_eq!(a.segments[1].state, FillState::Empty);
    p.settings.area_method = AreaMethod::Square;
    let a = analyse(&p);
    assert!((a.segments[0].used_mm2 - 5.0 * 400.0).abs() < 0.1);
    assert_eq!(
        path(&a, 5),
        vec!["A", "D", "C", "B", "E"],
        "square areas fill the tray after five cables"
    );
}

#[test]
fn full_segment_is_avoided_and_overfill_reported_when_there_is_no_way_around() {
    let mut p = net();
    p.cables = (0..7)
        .map(|i| cable(&format!("w{i}"), "P", "e1", "e2"))
        .collect();
    let a = analyse(&p);
    for i in 0..6 {
        assert_eq!(path(&a, i), vec!["A", "B", "E"], "cable {i}");
    }
    assert_eq!(path(&a, 6), vec!["A", "D", "C", "B", "E"]);
    assert!(!a.routes[6].over_capacity);
    p.segments.retain(|s| s.id != "DA");
    let a = analyse(&p);
    assert_eq!(path(&a, 6), vec!["A", "B", "E"]);
    assert!(a.routes[6].over_capacity);
    assert_eq!(a.segments[0].state, FillState::Over);
    assert!(a
        .issues
        .iter()
        .any(|i| i.kind == "overfill" && i.segment.as_deref() == Some("AB")));
    assert!(a
        .issues
        .iter()
        .any(|i| i.kind == "over_capacity" && i.cables == vec!["w6"]));
    p.settings.capacity_routing = false;
    let a = analyse(&p);
    assert!(!a.routes[6].over_capacity);
    assert_eq!(a.segments[0].state, FillState::Over);
    p.segments[0].max_fill_percent = Some(60.0);
    assert_eq!(analyse(&p).segments[0].state, FillState::Warn);
}

#[test]
fn separation_between_compartments() {
    let mut p = net();
    p.rules = vec![SeparationRule {
        id: "R1".into(),
        a: "power".into(),
        b: "data".into(),
        kind: RuleKind::SeparateCompartment,
        note: String::new(),
    }];
    p.cables = vec![cable("w1", "P", "e1", "e2"), cable("w2", "D", "e1", "e2")];
    let a = analyse(&p);
    assert_eq!(path(&a, 0), vec!["A", "B", "E"]);
    assert_eq!(
        a.routes[1].state,
        RouteState::NoRoute,
        "BE has one compartment that already holds power"
    );
    assert_eq!(a.routes[1].reason.as_deref(), Some("constraints"));
    p.segments[4].compartments = vec![
        Compartment {
            name: "A".into(),
            width_mm: 120.0,
            allowed: vec![],
        },
        Compartment {
            name: "B".into(),
            width_mm: 80.0,
            allowed: vec![],
        },
    ];
    let a = analyse(&p);
    assert_eq!(
        path(&a, 1),
        vec!["A", "D", "C", "B", "E"],
        "data avoids the power compartment of AB"
    );
    assert_eq!(a.routes[1].steps[3].compartment, 1);
    assert!(a.issues.iter().all(|i| i.kind != "separation"));
    p.segments[0].compartments = vec![
        Compartment {
            name: "A".into(),
            width_mm: 60.0,
            allowed: vec![],
        },
        Compartment {
            name: "B".into(),
            width_mm: 40.0,
            allowed: vec![],
        },
    ];
    let a = analyse(&p);
    assert_eq!(path(&a, 1), vec!["A", "B", "E"]);
    assert_eq!(a.routes[0].steps[0].compartment, 0);
    assert_eq!(a.routes[1].steps[0].compartment, 1);
    let ab = &a.segments[0];
    assert_eq!(ab.compartments[0].categories, vec!["power"]);
    assert_eq!(ab.compartments[1].categories, vec!["data"]);
    assert_eq!(ab.compartments[1].area_mm2, 40.0 * 50.0);
    assert!(!ab.conflict);
}

#[test]
fn separate_segment_rule_and_allowed_categories() {
    let mut p = net();
    p.rules = vec![SeparationRule {
        id: "R2".into(),
        a: "power".into(),
        b: "safety".into(),
        kind: RuleKind::SeparateSegment,
        note: String::new(),
    }];
    p.segments[0].compartments = vec![
        Compartment {
            name: "A".into(),
            width_mm: 50.0,
            allowed: vec!["power".into()],
        },
        Compartment {
            name: "B".into(),
            width_mm: 50.0,
            allowed: vec!["safety".into()],
        },
    ];
    p.cables = vec![cable("w1", "P", "e1", "e3"), cable("w2", "S", "e1", "e3")];
    let a = analyse(&p);
    assert_eq!(path(&a, 0), vec!["A", "B", "C"]);
    assert_eq!(
        path(&a, 1),
        vec!["A", "D", "C"],
        "safety may not share a segment with power, even in another compartment"
    );
    p.segments[3].allowed = vec!["data".into()];
    let a = analyse(&p);
    assert_eq!(a.routes[1].state, RouteState::NoRoute);
    assert_eq!(a.routes[1].reason.as_deref(), Some("constraints"));
    p.nodes.push(node("F", 50.0, 50.0));
    p.equipment.push(eq("e4", 50.0, 50.0, "F"));
    p.cables.push(cable("w3", "P", "e1", "e4"));
    let a = analyse(&p);
    assert_eq!(a.routes[2].reason.as_deref(), Some("no_path"));
    assert!(a.issues.iter().filter(|i| i.kind == "no_route").count() == 2);
}

#[test]
fn locked_cables_keep_their_route_and_network_changes_report_affected_cables() {
    let mut p = net();
    p.cables = vec![cable("w1", "P", "e1", "e3"), cable("w2", "P", "e1", "e2")];
    let (_, affected) = route_all(&mut p);
    assert!(affected.is_empty());
    p.cables[0].status = Status::Pulled;
    p.nodes[1].y = 1.0;
    let (a, affected) = route_all(&mut p);
    assert_eq!(a.routes[0].state, RouteState::Locked);
    assert_eq!(affected, vec!["w1", "w2"], "both routes changed length");
    let (_, again) = route_all(&mut p);
    assert!(again.is_empty(), "reported once");
    p.segments.retain(|s| s.id != "BC");
    let (a, affected) = route_all(&mut p);
    assert_eq!(a.routes[0].state, RouteState::Invalid);
    assert_eq!(affected, vec!["w1"]);
    assert!(a.issues.iter().any(|i| i.kind == "route_invalid"));
    let (_, again) = route_all(&mut p);
    assert!(again.is_empty());
    p.cables[0].status = Status::Planned;
    let (a, affected) = route_all(&mut p);
    assert_eq!(a.routes[0].nodes, vec!["A", "D", "C"]);
    assert_eq!(affected, vec!["w1"]);
}

#[test]
fn locked_cable_in_a_shared_compartment_is_a_separation_conflict() {
    let mut p = net();
    p.rules = vec![SeparationRule {
        id: "R1".into(),
        a: "power".into(),
        b: "data".into(),
        kind: RuleKind::SeparateCompartment,
        note: String::new(),
    }];
    p.cables = vec![cable("w1", "P", "e1", "e2"), cable("w2", "D", "e1", "e2")];
    for c in p.cables.iter_mut() {
        c.status = Status::Pulled;
        c.route = Some(StoredRoute {
            nodes: vec!["A".into(), "B".into(), "E".into()],
            steps: vec![
                Step {
                    segment: "AB".into(),
                    compartment: 0,
                },
                Step {
                    segment: "BE".into(),
                    compartment: 0,
                },
            ],
            length_m: 0.0,
            invalid: false,
        });
    }
    let a = analyse(&p);
    assert_eq!(a.routes[0].state, RouteState::Locked);
    assert_eq!(a.routes[1].state, RouteState::Locked);
    let bc = a.segments.iter().find(|s| s.segment == "BE").unwrap();
    assert!(bc.conflict);
    let sep = a
        .issues
        .iter()
        .find(|i| i.kind == "separation" && i.segment.as_deref() == Some("BE"))
        .unwrap();
    assert_eq!(sep.cables, vec!["w1", "w2"]);
}

#[test]
fn conduit_area_is_round() {
    let mut p = net();
    p.segments[4].kind = SegmentKind::Conduit;
    p.segments[4].width_mm = 40.0;
    p.segments[4].height_mm = 0.0;
    p.cables = vec![cable("w1", "D", "e1", "e2")];
    let a = analyse(&p);
    let be = &a.segments[4];
    assert!((be.area_mm2 - std::f64::consts::PI * 400.0).abs() < 0.1);
    assert!((be.fill_percent - 6.25).abs() < 0.01, "{}", be.fill_percent);
}

#[test]
fn numbering_pattern_next_tag_and_renumber() {
    let mut p = net();
    p.settings.numbering = Numbering {
        pattern: "W{sys}-{n:03}".into(),
        start: 1,
    };
    p.cables = vec![
        cable("w1", "P", "e1", "e2"),
        cable("w2", "P", "e1", "e3"),
        cable("w3", "D", "e1", "e3"),
    ];
    p.cables[0].tag = "WP-001".into();
    p.cables[2].system = "D".into();
    let mut c = cable("w9", "P", "e1", "e2");
    c.tag.clear();
    assert_eq!(numbering::next_tag(&p, &c), "WP-002");
    let ids: Vec<String> = p.cables.iter().map(|c| c.id.clone()).collect();
    let ch = numbering::renumber(&mut p, &ids);
    let tags: Vec<&str> = p.cables.iter().map(|c| c.tag.as_str()).collect();
    assert_eq!(tags, vec!["WP-001", "WP-002", "WD-001"]);
    assert_eq!(ch.len(), 2);
    p.settings.numbering.pattern = "{from}-{to}/{n}".into();
    let ch = numbering::renumber(&mut p, &ids[1..2]);
    assert_eq!(ch[0].2, "=E1-=E3/1");
    let mut dup = p.cables[0].clone();
    dup.id = "w4".into();
    dup.tag = "wp-001".into();
    assert_eq!(p.validate_cable(&dup).unwrap_err().code, "duplicate_tag");
}

#[test]
fn materials_and_pulling_list_from_the_sample_project() {
    let p = opencable_core::sample::demo();
    let a = analyse(&p);
    assert_eq!(a.totals.cables, 48);
    assert_eq!(a.totals.routed, 47);
    assert_eq!(a.totals.no_route, 1);
    let m = reports::materials(&p, &a);
    let tray: f64 = m.trays.iter().map(|t| t.length_m).sum();
    assert!((tray - a.totals.tray_length_m).abs() < 0.01);
    assert!(
        m.fittings.iter().any(|f| f.kind == "tee" && f.count >= 2),
        "{:?}",
        m.fittings
    );
    assert!(m.fittings.iter().all(|f| f.kind != "cross"));
    let cable_len: f64 = m.cables.iter().map(|c| c.length_m).sum();
    assert!((cable_len - a.totals.cable_length_m).abs() < 0.05);
    assert_eq!(m.unrouted_cables, 1);
    let pl = reports::pulling(&p, &a);
    assert_eq!(pl.len(), 47);
    let first = &pl[0];
    assert_eq!(first.route.first().unwrap(), &first.from);
    assert_eq!(first.route.last().unwrap(), &first.to);
    assert!(first.bend_radius_mm.unwrap() > 0.0);
    assert!(
        a.segments.iter().any(|s| s.state == FillState::Warn),
        "the sample shows a warning"
    );
}
