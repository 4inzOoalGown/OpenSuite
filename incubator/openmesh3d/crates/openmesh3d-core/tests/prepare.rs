use openmesh3d_core::analysis::{analyze, AnalyzeOpts};
use openmesh3d_core::arrange::{arrange, Item};
use openmesh3d_core::boolean::{boolean, closed_manifold, Op};
use openmesh3d_core::cap::{triangulate, P2};
use openmesh3d_core::geom::*;
use openmesh3d_core::material::{estimate, measure, MaterialOpts};
use openmesh3d_core::mesh::Mesh;
use openmesh3d_core::prim::*;
use openmesh3d_core::service::Host;
use openmesh3d_core::split::{plan, split, split_cuts, PinOpts, Plane};
use serde_json::{json, Value};

const CUTS: usize = 120;

fn at(origin: V3, normal: V3) -> Plane {
    Plane { origin, normal }
}

fn sound(m: &Mesh) {
    let r = analyze(m, &AnalyzeOpts::default()).0;
    assert!(r.closed && r.volume_reliable, "closed and oriented");
    assert_eq!(
        (r.boundary_edges, r.nonmanifold_edges, r.inconsistent_edges),
        (0, 0, 0)
    );
    assert_eq!((r.nonmanifold_vertices, r.duplicate_faces), (0, 0));
    assert_eq!(r.self_intersections.unwrap().pairs, 0);
    assert!(r.volume > 0.0);
}

fn halves(m: &Mesh, p: Plane) -> (f64, f64) {
    let v = m.signed_volume();
    let s = split(m, &p, None).unwrap();
    assert_eq!(s.parts.len(), 2);
    s.parts.iter().for_each(sound);
    let (a, b) = (s.parts[0].signed_volume(), s.parts[1].signed_volume());
    assert!((a + b - v).abs() <= 1e-9 * v, "{a} + {b} != {v}");
    (a, b)
}

#[test]
fn cube_is_cut_between_through_and_along_its_vertices() {
    let c = cube([0.0; 3], 10.0);
    let (a, b) = halves(&c, at([0.0, 0.0, 3.0], [0.0, 0.0, 1.0]));
    assert!((a - 300.0).abs() < 1e-9 && (b - 700.0).abs() < 1e-9);
    let (a, _) = halves(&c, at([5.0; 3], [1.0, 1.0, 0.0]));
    assert!((a - 500.0).abs() < 1e-9);
    let (a, _) = halves(&c, at([5.0; 3], [1.0, -1.0, 0.0]));
    assert!((a - 500.0).abs() < 1e-9);
    let (a, _) = halves(&c, at([5.0; 3], [1.0, 1.0, 1.0]));
    assert!((a - 500.0).abs() < 1e-9);
    halves(&c, at([4.0, 5.0, 6.0], [0.3, -0.2, 0.9]));
}

#[test]
fn caps_with_holes_and_several_loops() {
    let t = torus(20.0, 6.0, 48, 24);
    for p in [
        at([0.0; 3], [0.0, 0.0, 1.0]),
        at([0.0; 3], [1.0, 0.0, 0.0]),
        at([14.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        at([1.0, 2.0, 0.5], [0.2, 0.3, 1.0]),
    ] {
        halves(&t, p);
    }
    let mut hollow = icosphere([0.0; 3], 10.0, 3);
    let mut inner = icosphere([1.0, 0.0, 0.0], 5.0, 3);
    (0..inner.nf()).for_each(|i| inner.flip(i));
    hollow.append(&inner);
    halves(&hollow, at([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
    halves(&hollow, at([1.0, 0.0, 2.0], [0.4, 0.1, 1.0]));
    let mut plate = boxm([0.0; 3], [60.0, 60.0, 8.0]);
    for i in 0..3 {
        for j in 0..3 {
            let bore = cylinder(
                [10.0 + 20.0 * i as f64, 10.0 + 20.0 * j as f64, -1.0],
                5.0,
                10.0,
                24,
            );
            plate = boolean(&plate, &bore, Op::Difference).unwrap();
        }
    }
    halves(&plate, at([0.0, 0.0, 4.0], [0.0, 0.0, 1.0]));
    halves(&plate, at([30.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
    halves(&plate, at([30.0, 30.0, 4.0], [0.1, 0.05, 1.0]));
}

#[test]
fn coplanar_step_faces_and_touching_corners() {
    let step = boolean(
        &boxm([0.0; 3], [20.0, 20.0, 10.0]),
        &boxm([5.0, 5.0, 9.0], [10.0, 10.0, 11.0]),
        Op::Union,
    )
    .unwrap();
    let (a, b) = halves(&step, at([0.0, 0.0, 10.0], [0.0, 0.0, 1.0]));
    assert!((a - 4000.0).abs() < 1e-6 && (b - 1000.0).abs() < 1e-6);
    let mut two = boxm([0.0; 3], [10.0, 10.0, 10.0]);
    two.append(&boxm([10.0, 10.0, 0.0], [10.0, 10.0, 10.0]));
    let s = split(&two, &at([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]), None).unwrap();
    assert!((s.parts_volume - 2000.0).abs() < 1e-9);
}

fn rough(seed: &mut u64) -> f64 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5
}

#[test]
fn many_planes_through_single_precision_meshes() {
    let mut seed = 7;
    let shapes = [
        icosphere([0.0; 3], 10.0, 2),
        torus(12.0, 4.0, 24, 12),
        cylinder([0.0, 0.0, -10.0], 8.0, 20.0, 32),
        boxm([-9.0, -8.0, -7.0], [18.0, 16.0, 14.0]),
    ];
    let mut cuts = 0;
    for k in 0..CUTS {
        let mut m = shapes[k % 4].clone();
        let r = rotation_xyz_deg([0; 3].map(|_| 360.0 * rough(&mut seed)));
        m.transform(&r);
        for p in m.v.iter_mut() {
            *p = p.map(|x| x as f32 as f64);
        }
        let axis = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]][k / 4 % 3];
        let n = if k % 3 == 0 {
            [0; 3].map(|_| rough(&mut seed))
        } else {
            apply_dir(&r, axis)
        };
        let o = if k % 2 == 0 {
            [0.0; 3]
        } else {
            [0; 3].map(|_| 8.0 * rough(&mut seed))
        };
        let v = m.signed_volume();
        let s = split(&m, &at(o, n), None).unwrap_or_else(|e| panic!("{k}: {e}"));
        s.parts.iter().for_each(|p| assert!(closed_manifold(p)));
        assert!((s.parts_volume - v).abs() < 2e-6 * v, "{k}");
        cuts += 1;
    }
    assert_eq!(cuts, CUTS);
}

#[test]
fn cut_refuses_bad_input() {
    let c = cube([0.0; 3], 10.0);
    let code = |m: &Mesh, p: Plane| split(m, &p, None).err().unwrap().code;
    assert_eq!(
        code(&c, at([0.0, 0.0, 10.0], [0.0, 0.0, 1.0])),
        "plane_misses"
    );
    assert_eq!(code(&c, at([5.0; 3], [0.0; 3])), "bad_args");
    assert_eq!(code(&c, at([5.0; 3], [f64::NAN, 0.0, 1.0])), "bad_args");
    let mut open = c.clone();
    open.retain_faces(&(0..12).map(|i| i != 3).collect::<Vec<_>>());
    assert_eq!(
        code(&open, at([5.0; 3], [0.0, 0.0, 1.0])),
        "split_needs_closed"
    );
    let mut inward = c.clone();
    (0..12).for_each(|i| inward.flip(i));
    assert_eq!(
        code(&inward, at([5.0; 3], [0.0, 0.0, 1.0])),
        "split_needs_outward"
    );
}

#[test]
fn overlapping_bodies_stay_closed() {
    let mut m = cube([0.0; 3], 10.0);
    m.append(&cube([5.0, 5.0, 0.5], 10.0));
    let s = split(&m, &at([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]), None).unwrap();
    assert!(s.parts.iter().all(closed_manifold));
    assert!((s.parts_volume - 2000.0).abs() < 1e-9);
}

#[test]
fn crossing_outline_is_reported() {
    let pts: Vec<P2> = vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 8.0]];
    assert!(triangulate(&pts, vec![vec![0, 1, 2, 3]]).is_err());
}

#[test]
fn pins_and_holes_match() {
    let b = boxm([0.0; 3], [40.0, 30.0, 40.0]);
    let o = PinOpts::default();
    let s = split(
        &b,
        &at([0.0, 0.0, 20.0], [0.0, 0.0, 1.0]),
        Some((&o, 1.0, 0.8)),
    )
    .unwrap();
    s.parts.iter().for_each(sound);
    assert_eq!(s.pins.unwrap().placed, 2);
    let (a, c) = (s.parts[0].signed_volume(), s.parts[1].signed_volume());
    let pin = std::f64::consts::PI * 2.5 * 2.5 * 8.0;
    let hole = std::f64::consts::PI * 2.7 * 2.7 * 8.2;
    assert!((a - 24000.0 - 2.0 * pin).abs() < 0.01 * pin, "{a}");
    assert!((24000.0 - c - 2.0 * hole).abs() < 0.01 * hole, "{c}");
    assert!((s.parts[0].bbox().max[2] - 28.0).abs() < 1e-9);
    let both = boolean(&s.parts[0], &s.parts[1], Op::Intersection);
    assert!(both.map(|m| m.signed_volume() < 1e-6).unwrap_or(true));
}

#[test]
fn pins_need_room_and_depth() {
    let b = boxm([0.0; 3], [40.0, 30.0, 40.0]);
    let p = |z: f64| at([0.0, 0.0, z], [0.0, 0.0, 1.0]);
    let run = |z: f64, o: PinOpts| split(&b, &p(z), Some((&o, 1.0, 0.8)));
    let code = |z, o| run(z, o).err().unwrap().code;
    let big = PinOpts {
        diameter_mm: 29.0,
        ..Default::default()
    };
    assert_eq!(code(20.0, big), "pins_no_room");
    assert_eq!(code(35.0, PinOpts::default()), "pins_no_room");
    let many = PinOpts {
        count: 20,
        diameter_mm: 12.0,
        ..Default::default()
    };
    let r = run(20.0, many).unwrap().pins.unwrap();
    assert!(r.placed > 1 && r.placed < 20, "{r:?}");
    let none = PinOpts {
        count: 0,
        ..Default::default()
    };
    assert_eq!(code(20.0, none), "bad_pins");
}

#[test]
fn split_to_fit_the_printer() {
    let b = boxm([-100.0, -100.0, 0.0], [230.0, 200.0, 45.0]);
    let o = PinOpts::default();
    let build = [120.0, 120.0, 120.0];
    let cuts = plan(b.bbox().size(), b.bbox().min, build, o.length_mm).unwrap();
    assert_eq!(cuts.len(), 3);
    let s = split_cuts(&b, &cuts, Some((&o, 1.0, 0.8)), &|_| {}).unwrap();
    assert_eq!(s.parts.len(), 6);
    let r = s.pins.unwrap();
    assert_eq!((r.joints, r.joints_without, r.placed), (7, 0, 14));
    for p in &s.parts {
        sound(p);
        let z = p.bbox().size();
        assert!((0..3).all(|i| z[i] <= build[i] + 1e-9), "{z:?}");
    }
    assert!((s.parts_volume - s.volume).abs() < 1e-6 * s.volume);
    assert!(plan([10.0; 3], [0.0; 3], build, 8.0).unwrap().is_empty());
    let e = plan([9000.0; 3], [0.0; 3], build, 8.0).err().unwrap();
    assert_eq!(e.code, "too_many_parts");
    let e = plan([200.0; 3], [0.0; 3], [5.0; 3], 8.0).err().unwrap();
    assert_eq!(e.code, "pins_too_long");
}

#[test]
fn arrangement_never_overlaps() {
    let sizes = [
        [50.0, 30.0, 10.0],
        [20.0, 20.0, 10.0],
        [100.0, 15.0, 5.0],
        [33.0, 61.0, 9.0],
    ];
    for turn in [false, true] {
        for gap in [0.0, 3.0, 7.5] {
            let items: Vec<Item> = (0..40)
                .map(|i| Item {
                    key: i,
                    size: sizes[i % 4],
                })
                .collect();
            let p = arrange(&items, [200.0, 180.0, 100.0], gap, turn);
            assert!(p.len() > 8 && p.len() < 40, "{}", p.len());
            let r: Vec<[f64; 4]> = p
                .iter()
                .map(|p| {
                    let s = items[p.key].size;
                    let (w, h) = if p.turned { (s[1], s[0]) } else { (s[0], s[1]) };
                    [p.at[0], p.at[1], p.at[0] + w, p.at[1] + h]
                })
                .collect();
            for (i, a) in r.iter().enumerate() {
                assert!(a[0] >= -100.0 - 1e-6 && a[2] <= 100.0 + 1e-6);
                assert!(a[1] >= -90.0 - 1e-6 && a[3] <= 90.0 + 1e-6);
                for b in &r[i + 1..] {
                    let dx = (b[0] - a[2]).max(a[0] - b[2]);
                    let dy = (b[1] - a[3]).max(a[1] - b[3]);
                    assert!(dx.max(dy) >= gap - 1e-6);
                }
            }
        }
    }
    let long = [Item {
        key: 0,
        size: [50.0, 150.0, 1.0],
    }];
    assert_eq!(arrange(&long, [160.0, 60.0, 10.0], 0.0, false).len(), 0);
    assert!(arrange(&long, [160.0, 60.0, 10.0], 0.0, true)[0].turned);
}

#[test]
fn material_estimate() {
    let c = cube([0.0; 3], 2.0);
    let o = MaterialOpts::default();
    let e = estimate(&measure(&c), 10.0, &o);
    assert!((e.volume_cm3.unwrap() - 8.0).abs() < 1e-9);
    assert!((e.solid_g.unwrap() - 9.92).abs() < 1e-9);
    let shell = 24.0 * 0.12;
    let want = (shell + (8.0 - shell) * 0.15) * 1.24;
    assert!((e.printed_g.unwrap() - want).abs() < 1e-9);
    let own = MaterialOpts {
        kind: "own".into(),
        density: 2.0,
        infill_percent: 100.0,
        ..Default::default()
    };
    assert!((estimate(&measure(&c), 10.0, &own).printed_g.unwrap() - 16.0).abs() < 1e-9);
    let mut open = c.clone();
    open.retain_faces(&(0..12).map(|i| i > 0).collect::<Vec<_>>());
    assert!(estimate(&measure(&open), 10.0, &o).volume_cm3.is_none());
}

struct Env {
    h: Host,
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        Env {
            h: Host::new(dir.path().join("data")),
            dir,
        }
    }
    fn call(&self, cmd: &str, a: Value) -> Value {
        self.h.dispatch(cmd, &a, &|_, _| {}).unwrap()
    }
    fn code(&self, cmd: &str, a: Value) -> String {
        self.h.dispatch(cmd, &a, &|_, _| {}).unwrap_err().code
    }
    fn state(&self) -> Vec<(u64, String, u64, f64)> {
        let l = self.call("objects", json!({}));
        l.as_array()
            .unwrap()
            .iter()
            .map(|o| {
                (
                    o["id"].as_u64().unwrap(),
                    o["name"].as_str().unwrap().to_string(),
                    o["faces"].as_u64().unwrap(),
                    o["bbox"]["min"][0].as_f64().unwrap(),
                )
            })
            .collect()
    }
}

#[test]
fn split_is_undone_and_redone_with_its_parts() {
    let e = Env::new();
    let id = e.h.add_mesh("Box", cube([0.0; 3], 20.0), "millimeter");
    e.call("transform", json!({ "id": id, "translate": [1, 0, 0] }));
    let before = e.state();
    let r = e.call(
        "split",
        json!({ "id": id, "origin": [0, 0, 8], "normal": [0, 0, 1], "pins": { "count": 1 } }),
    );
    let (a, b) = (r["created"][0].clone(), r["created"][1].clone());
    assert_eq!(r["pins"]["placed"], 1);
    let after = e.state();
    assert_eq!(after.len(), 2);
    assert_eq!(
        (after[0].1.as_str(), after[1].1.as_str()),
        ("Box A", "Box B")
    );
    e.call("transform", json!({ "id": b, "translate": [50, 0, 0] }));
    assert_eq!(e.code("undo", json!({ "id": a })), "undo_later_first");
    e.call("undo", json!({ "id": b }));
    let u = e.call("undo", json!({ "id": a }));
    assert_eq!(u["label"], "split");
    assert_eq!(u["object"]["can_undo"], "transform");
    assert_eq!(e.state(), before);
    let r = e.call("redo", json!({ "id": id }));
    assert_eq!(r["objects"].as_array().unwrap().len(), 2);
    assert_eq!(e.state(), after);
    e.call("redo", json!({ "id": b }));
    assert_eq!(e.state()[1].3, 51.0);
    e.call("undo", json!({ "id": b }));
    e.call("undo", json!({ "id": b }));
    e.call("undo", json!({ "id": id }));
    assert_eq!(e.state()[0].3, 0.0);
    e.call("transform", json!({ "id": id, "translate": [3, 0, 0] }));
    assert_eq!(e.code("redo", json!({ "id": id })), "nothing_to_undo");
}

#[test]
fn failed_split_changes_nothing() {
    let e = Env::new();
    let id = e.h.add_mesh("Box", cube([0.0; 3], 20.0), "millimeter");
    let before = e.state();
    let a = json!({ "id": id, "origin": [0, 0, 8], "normal": [0, 0, 1], "pins": { "count": 1, "diameter_mm": 19 } });
    assert_eq!(e.code("split", a), "pins_no_room");
    let a = json!({ "id": id, "origin": [0, 0, 80], "normal": [0, 0, 1] });
    assert_eq!(e.code("split", a), "plane_misses");
    let a = json!({ "id": id, "fit": true });
    assert_eq!(e.code("split", a), "already_fits");
    assert_eq!(e.state(), before);
}

#[test]
fn arrange_copies_units_and_undo() {
    let e = Env::new();
    let a = e.h.add_mesh("A", cube([7.0; 3], 20.0), "millimeter");
    let b = e.h.add_mesh("B", cube([0.0; 3], 3.0), "centimeter");
    let c = e.h.add_mesh("C", cube([0.0; 3], 300.0), "millimeter");
    let before = e.state();
    let args = json!({ "items": [{ "id": a, "copies": 3 }, { "id": b, "copies": 2 }, { "id": c }], "gap_mm": 4, "build_mm": [100, 100, 100] });
    let r = e.call("arrange", args);
    assert_eq!(
        (r["placed"].as_u64(), r["wanted"].as_u64()),
        (Some(5), Some(6))
    );
    assert_eq!(r["left_out"][0]["reason"], "too_large");
    assert_eq!(r["left_out"][0]["name"], "C");
    let l = r["objects"].as_array().unwrap();
    assert_eq!(l.len(), 6);
    for o in l {
        assert_eq!(o["unit"], "millimeter");
        assert!(o["bbox"]["min"][2].as_f64().unwrap().abs() < 1e-9);
    }
    let big = l.iter().find(|o| o["name"] == "C").unwrap();
    assert!(big["bbox"]["min"][0].as_f64().unwrap() >= 50.0);
    let two = l.iter().find(|o| o["name"] == "B (2)").unwrap();
    assert!((two["bbox"]["size"][0].as_f64().unwrap() - 30.0).abs() < 1e-9);
    e.call("undo", json!({ "id": two["id"] }));
    assert_eq!(e.state(), before);
    let r = e.call("redo", json!({ "id": a }));
    assert_eq!(r["objects"].as_array().unwrap().len(), 6);
    let full =
        json!({ "items": [{ "id": a, "copies": 50 }], "gap_mm": 4, "build_mm": [100, 100, 100] });
    let r = e.call("arrange", full);
    assert_eq!(r["placed"], 16);
    assert_eq!(r["left_out"][0]["reason"], "no_room");
    assert_eq!(r["left_out"][0]["missing"], 34);
    let many = json!({ "items": [{ "id": a, "copies": 501 }] });
    assert_eq!(e.code("arrange", many), "too_many_copies");
}

#[test]
fn repeated_arranging_keeps_a_bounded_undo_history() {
    let e = Env::new();
    let id = e.h.add_mesh("A", cube([7.0; 3], 20.0), "millimeter");
    for _ in 0..45 {
        e.call("arrange", json!({ "items": [{ "id": id }] }));
    }
    let mut n = 0;
    while e
        .h
        .dispatch("undo", &json!({ "id": id }), &|_, _| {})
        .is_ok()
    {
        n += 1;
    }
    assert!((25..=31).contains(&n), "{n}");
}

#[test]
fn old_settings_file_still_loads() {
    let e = Env::new();
    let d = e.dir.path().join("data");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("settings.json"), r#"{"print":{"min_wall_mm":1.1,"build_mm":[90.0,80.0,70.0]},"weld_tolerance":0.5,"default_unit":"inch"}"#).unwrap();
    let s = e.call("settings", json!({}));
    assert_eq!(
        (&s["default_unit"], &s["weld_tolerance"]),
        (&json!("inch"), &json!(0.5))
    );
    assert_eq!(s["print"]["build_mm"], json!([90.0, 80.0, 70.0]));
    assert_eq!(s["material"]["kind"], "pla");
    let m = json!({ "kind": "own", "density": 1.5, "infill_percent": 20, "wall_mm": 0.8 });
    e.call("save_settings", json!({ "material": m }));
    let s = e.call("settings", json!({}));
    assert_eq!(s["material"]["density"], 1.5);
    assert_eq!(s["print"]["min_wall_mm"], 1.1);
    let bad = json!({ "material": { "kind": "x" } });
    assert_eq!(e.code("save_settings", bad), "bad_args");
}
