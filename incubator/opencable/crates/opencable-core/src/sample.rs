#![allow(clippy::too_many_arguments)]

use crate::analysis::route_all;
use crate::model::*;

pub const SAMPLE_NOTE: &str = "Sample data written for OpenCable. Not manufacturer data: replace with the values of the cables you actually use.";
pub const RULE_NOTE: &str = "Example rule, not a normative requirement. Set the separation that the standards, regulations and manufacturer instructions of your project require.";

pub fn categories() -> Vec<Category> {
    vec![
        Category {
            id: "power".into(),
            name: "Power (low voltage)".into(),
            color: "#c0622b".into(),
        },
        Category {
            id: "control".into(),
            name: "Control and signal".into(),
            color: "#7a6a1d".into(),
        },
        Category {
            id: "data".into(),
            name: "Data and telecom".into(),
            color: "#2b6cc0".into(),
        },
        Category {
            id: "safety".into(),
            name: "Safety systems".into(),
            color: "#c02b5a".into(),
        },
    ]
}

pub fn rules() -> Vec<SeparationRule> {
    vec![
        SeparationRule {
            id: "R1".into(),
            a: "power".into(),
            b: "data".into(),
            kind: RuleKind::SeparateCompartment,
            note: RULE_NOTE.into(),
        },
        SeparationRule {
            id: "R2".into(),
            a: "power".into(),
            b: "safety".into(),
            kind: RuleKind::SeparateSegment,
            note: RULE_NOTE.into(),
        },
    ]
}

fn ty(
    id: &str,
    name: &str,
    cond: &str,
    cs: f64,
    od: f64,
    kg: f64,
    bend: f64,
    volt: &str,
    cat: &str,
) -> CableType {
    CableType {
        id: id.into(),
        name: name.into(),
        conductors: cond.into(),
        cross_section_mm2: cs,
        outer_diameter_mm: od,
        weight_kg_per_m: kg,
        min_bend_factor: bend,
        voltage: volt.into(),
        category: cat.into(),
        sample: true,
    }
}

pub fn cable_types() -> Vec<CableType> {
    vec![
        ty(
            "T1",
            "Sample power 3x1.5",
            "3G1.5",
            1.5,
            8.5,
            0.12,
            8.0,
            "0.6/1 kV",
            "power",
        ),
        ty(
            "T2",
            "Sample power 5x2.5",
            "5G2.5",
            2.5,
            11.0,
            0.2,
            8.0,
            "0.6/1 kV",
            "power",
        ),
        ty(
            "T3",
            "Sample power 5x16",
            "5G16",
            16.0,
            21.0,
            0.95,
            8.0,
            "0.6/1 kV",
            "power",
        ),
        ty(
            "T4",
            "Sample power 5x50",
            "5G50",
            50.0,
            33.0,
            2.9,
            8.0,
            "0.6/1 kV",
            "power",
        ),
        ty(
            "T5",
            "Sample control 12x1.5",
            "12G1.5",
            1.5,
            14.0,
            0.3,
            10.0,
            "300/500 V",
            "control",
        ),
        ty(
            "T6",
            "Sample data 4x2 shielded",
            "4x2xAWG23",
            0.0,
            7.5,
            0.06,
            8.0,
            "",
            "data",
        ),
        ty(
            "T7",
            "Sample fibre 24 fibres",
            "24F",
            0.0,
            9.0,
            0.08,
            15.0,
            "",
            "data",
        ),
        ty(
            "T8",
            "Sample safety 2x2x0.8",
            "2x2x0.8",
            0.5,
            7.0,
            0.06,
            10.0,
            "",
            "safety",
        ),
    ]
}

fn node(id: &str, name: &str, x: f64, y: f64, z: f64) -> Node {
    Node {
        id: id.into(),
        name: name.into(),
        x,
        y,
        z,
        source: None,
    }
}

fn comp(name: &str, w: f64, allowed: &[&str]) -> Compartment {
    Compartment {
        name: name.into(),
        width_mm: w,
        allowed: allowed.iter().map(|s| s.to_string()).collect(),
    }
}

fn seg(
    id: &str,
    from: &str,
    to: &str,
    kind: SegmentKind,
    w: f64,
    h: f64,
    allowed: &[&str],
    comps: Vec<Compartment>,
) -> Segment {
    Segment {
        id: id.into(),
        name: String::new(),
        from: from.into(),
        to: to.into(),
        kind,
        width_mm: w,
        height_mm: h,
        max_fill_percent: None,
        allowed: allowed.iter().map(|s| s.to_string()).collect(),
        compartments: comps,
        ifc_guid: None,
    }
}

fn eq(
    id: &str,
    tag: &str,
    name: &str,
    loc: &str,
    x: f64,
    y: f64,
    z: f64,
    node: Option<&str>,
) -> Equipment {
    Equipment {
        id: id.into(),
        tag: tag.into(),
        name: name.into(),
        location: loc.into(),
        x,
        y,
        z,
        node: node.map(|s| s.into()),
        ifc_guid: None,
    }
}

pub fn demo() -> Project {
    let mut p = Project::new("Sample floor (synthetic)");
    p.categories = categories();
    p.rules = rules();
    p.cable_types = cable_types();
    let xs = [0.0, 15.0, 30.0, 45.0, 60.0];
    for (i, x) in xs.iter().enumerate() {
        p.nodes.push(node(
            &format!("C{i}"),
            &format!("Corridor {i}"),
            *x,
            10.0,
            3.0,
        ));
        p.nodes.push(node(
            &format!("F{i}"),
            &format!("Safety {i}"),
            *x,
            11.0,
            3.2,
        ));
    }
    for (i, x) in [15.0, 30.0, 45.0].iter().enumerate() {
        p.nodes.push(node(
            &format!("B{}", i + 1),
            &format!("Branch {}", i + 1),
            *x,
            25.0,
            3.0,
        ));
    }
    p.nodes.push(node("K1", "Conduit end", 45.0, 32.0, 2.6));
    let trunk = |w: f64| {
        vec![
            comp("A", w * 0.6, &["power", "control"]),
            comp("B", w * 0.4, &["data"]),
        ]
    };
    for i in 0..4 {
        let w = if i == 0 { 300.0 } else { 200.0 };
        p.segments.push(seg(
            &format!("S{}", i + 1),
            &format!("C{i}"),
            &format!("C{}", i + 1),
            SegmentKind::Tray,
            w,
            60.0,
            &["power", "control", "data"],
            trunk(w),
        ));
        p.segments.push(seg(
            &format!("S{}", i + 11),
            &format!("F{i}"),
            &format!("F{}", i + 1),
            SegmentKind::Mesh,
            100.0,
            35.0,
            &["safety"],
            vec![],
        ));
    }
    for (i, c) in ["C1", "C2", "C3"].iter().enumerate() {
        let w = if i == 1 { 75.0 } else { 200.0 };
        p.segments.push(seg(
            &format!("S{}", i + 5),
            c,
            &format!("B{}", i + 1),
            SegmentKind::Ladder,
            w,
            60.0,
            &[],
            trunk(w),
        ));
    }
    p.segments.push(seg(
        "S8",
        "B1",
        "B2",
        SegmentKind::Tray,
        200.0,
        60.0,
        &[],
        trunk(200.0),
    ));
    p.segments.push(seg(
        "S9",
        "B3",
        "K1",
        SegmentKind::Conduit,
        32.0,
        0.0,
        &["control", "data"],
        vec![],
    ));
    p.equipment = vec![
        eq(
            "E1",
            "=HV01",
            "Main distribution board",
            "Room 001",
            1.0,
            8.0,
            0.0,
            Some("C0"),
        ),
        eq(
            "E2",
            "=UV01",
            "Sub-distribution board north",
            "Room 101",
            14.0,
            27.0,
            0.0,
            Some("B1"),
        ),
        eq(
            "E3",
            "=UV02",
            "Sub-distribution board centre",
            "Room 102",
            29.0,
            27.0,
            0.0,
            Some("B2"),
        ),
        eq(
            "E4",
            "=UV03",
            "Sub-distribution board east",
            "Room 103",
            44.0,
            27.0,
            0.0,
            Some("B3"),
        ),
        eq(
            "E5",
            "=ER01",
            "Network rack",
            "Room 004",
            59.0,
            8.0,
            0.0,
            Some("C4"),
        ),
        eq(
            "E6",
            "=BMZ01",
            "Fire alarm panel",
            "Room 001",
            1.0,
            12.0,
            1.5,
            Some("F0"),
        ),
        eq(
            "E7",
            "=GLT01",
            "Building automation panel",
            "Room 002",
            31.0,
            8.0,
            1.0,
            Some("C2"),
        ),
        eq(
            "E8",
            "=M01",
            "Ventilation motor",
            "Roof access",
            45.0,
            33.0,
            2.6,
            Some("K1"),
        ),
    ];
    let mut n = 9;
    let mut add = |p: &mut Project,
                   tag: &str,
                   name: &str,
                   loc: &str,
                   x: f64,
                   y: f64,
                   z: f64,
                   node: Option<&str>| {
        let id = format!("E{n}");
        n += 1;
        p.equipment.push(eq(&id, tag, name, loc, x, y, z, node));
        id
    };
    let mut cables: Vec<(&str, String, String, &str)> = Vec::new();
    for b in 0..3 {
        let board = format!("E{}", b + 2);
        cables.push(("T4", "E1".into(), board.clone(), "P"));
        for k in 0..4 {
            let x = 15.0 * (b + 1) as f64 - 4.0 + 2.5 * k as f64;
            let e = add(
                &mut p,
                &format!("=L{}{:02}", b + 1, k + 1),
                "Lighting circuit",
                &format!("Room 10{}", b + 1),
                x,
                28.0,
                2.8,
                Some(&format!("B{}", b + 1)),
            );
            cables.push(("T1", board.clone(), e, "L"));
            let s = add(
                &mut p,
                &format!("=X{}{:02}", b + 1, k + 1),
                "Socket circuit",
                &format!("Room 10{}", b + 1),
                x,
                22.0,
                0.3,
                Some(&format!("B{}", b + 1)),
            );
            cables.push(("T2", board.clone(), s, "P"));
            let d = add(
                &mut p,
                &format!("=TD{}{:02}", b + 1, k + 1),
                "Data outlet",
                &format!("Room 10{}", b + 1),
                x + 0.5,
                22.0,
                0.3,
                Some(&format!("B{}", b + 1)),
            );
            cables.push(("T6", "E5".into(), d, "D"));
        }
    }
    cables.push(("T7", "E5".into(), "E1".into(), "D"));
    cables.push(("T3", "E1".into(), "E5".into(), "P"));
    cables.push(("T5", "E7".into(), "E8".into(), "C"));
    cables.push(("T3", "E4".into(), "E8".into(), "P"));
    for k in 0..5 {
        let x = 2.0 + 14.0 * k as f64;
        let e = add(
            &mut p,
            &format!("=FD{:02}", k + 1),
            "Smoke detector",
            "Corridor",
            x,
            11.0,
            3.0,
            Some(&format!("F{}", k.min(4))),
        );
        cables.push(("T8", "E6".into(), e, "F"));
    }
    for (ty, from, to, sys) in cables {
        let id = p.new_id("W");
        p.cables.push(Cable {
            id,
            tag: String::new(),
            type_id: ty.into(),
            from,
            to,
            system: sys.into(),
            status: Status::Planned,
            extra_reserve_m: 0.0,
            waypoints: Vec::new(),
            drum: String::new(),
            drum_auto: false,
            notes: String::new(),
            route: None,
            install: None,
        });
    }
    let ids: Vec<String> = p.cables.iter().map(|c| c.id.clone()).collect();
    crate::numbering::renumber(&mut p, &ids);
    p.next_id = 1000;
    route_all(&mut p);
    p
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

pub fn synthetic(cables: usize, segments: usize, seed: u64) -> Project {
    let mut p = Project::new("Synthetic benchmark project");
    p.categories = categories();
    p.rules = rules().into_iter().take(1).collect();
    p.cable_types = cable_types();
    let k = (((segments as f64) / 2.0).sqrt().ceil() as usize + 1).max(2);
    let step = 6.0;
    for r in 0..k {
        for c in 0..k {
            p.nodes.push(node(
                &format!("N{}", r * k + c),
                "",
                c as f64 * step,
                r as f64 * step,
                3.0,
            ));
        }
    }
    let mut sid = 0;
    'outer: for r in 0..k {
        for c in 0..k {
            for (dr, dc) in [(0, 1), (1, 0)] {
                if sid >= segments {
                    break 'outer;
                }
                let (r2, c2) = (r + dr, c + dc);
                if r2 >= k || c2 >= k {
                    continue;
                }
                let w = if (r + c) % 5 == 0 { 600.0 } else { 400.0 };
                p.segments.push(seg(
                    &format!("S{sid}"),
                    &format!("N{}", r * k + c),
                    &format!("N{}", r2 * k + c2),
                    SegmentKind::Tray,
                    w,
                    85.0,
                    &[],
                    vec![
                        comp("A", w * 0.5, &["power", "control"]),
                        comp("B", w * 0.3, &["data"]),
                        comp("C", w * 0.2, &["safety"]),
                    ],
                ));
                sid += 1;
            }
        }
    }
    let mut rng = Rng(seed.max(1));
    let neq = (cables / 4).max(2);
    let span = (k - 1) as f64 * step;
    for i in 0..neq {
        let x = (rng.below(1000) as f64 / 1000.0) * span;
        let y = (rng.below(1000) as f64 / 1000.0) * span;
        p.equipment.push(eq(
            &format!("E{i}"),
            &format!("=EQ{i:05}"),
            "Synthetic equipment",
            "",
            x,
            y,
            0.5,
            None,
        ));
    }
    let types = ["T1", "T2", "T2", "T3", "T5", "T6", "T6", "T8"];
    let sys = ["P", "P", "P", "P", "C", "D", "D", "F"];
    for i in 0..cables {
        let t = rng.below(types.len());
        let a = rng.below(neq);
        let mut b = rng.below(neq);
        if b == a {
            b = (a + 1) % neq;
        }
        p.cables.push(Cable {
            id: format!("W{i}"),
            tag: format!("W{}-{:05}", sys[t], i + 1),
            type_id: types[t].into(),
            from: format!("E{a}"),
            to: format!("E{b}"),
            system: sys[t].into(),
            status: Status::Planned,
            extra_reserve_m: 0.0,
            waypoints: Vec::new(),
            drum: String::new(),
            drum_auto: false,
            notes: String::new(),
            route: None,
            install: None,
        });
    }
    p.next_id = (cables + segments + neq + k * k + 10) as u64;
    p
}
