use openmesh3d_core::align::*;
use openmesh3d_core::analysis::{analyze, AnalyzeOpts};
use openmesh3d_core::boolean::{boolean, Op};
use openmesh3d_core::bvh::Bvh;
use openmesh3d_core::geom::*;
use openmesh3d_core::measure::*;
use openmesh3d_core::mesh::Mesh;
use openmesh3d_core::prim::*;
use openmesh3d_core::printability::{check, PrintOpts};
use openmesh3d_core::remesh::{remesh, taubin, RemeshOpts};
use openmesh3d_core::repair::*;
use openmesh3d_core::simplify::{simplify, SimplifyOpts};
use std::f64::consts::PI;

fn rep(m: &Mesh) -> openmesh3d_core::analysis::Report {
    analyze(m, &AnalyzeOpts::default()).0
}

#[test]
fn unit_cube_is_exact() {
    let r = rep(&cube([0.0; 3], 1.0));
    assert_eq!((r.vertices, r.faces, r.edges), (8, 12, 18));
    assert!((r.volume - 1.0).abs() < 1e-12, "{}", r.volume);
    assert!((r.area - 6.0).abs() < 1e-12);
    assert!(r.closed && r.volume_reliable);
    assert_eq!(r.shells, 1);
    assert_eq!(
        r.boundary_edges
            + r.holes
            + r.nonmanifold_edges
            + r.nonmanifold_vertices
            + r.inconsistent_edges,
        0
    );
    assert_eq!(r.degenerate_faces + r.duplicate_faces + r.inward_shells, 0);
    assert_eq!(r.self_intersections.unwrap().pairs, 0);
    let tw = r.thin_wall.unwrap();
    assert!((tw.min.unwrap() - 1.0).abs() < 1e-6, "{:?}", tw.min);
    assert_eq!(r.bbox.unwrap().size, [1.0, 1.0, 1.0]);
}

#[test]
fn sphere_area_and_volume_within_tolerance() {
    let s = icosphere([0.0; 3], 1.0, 4);
    let r = rep(&s);
    assert_eq!(r.faces, 5120);
    let ea = 4.0 * PI;
    let ev = 4.0 / 3.0 * PI;
    assert!((r.area - ea).abs() / ea < 0.01, "area {}", r.area);
    assert!((r.volume - ev).abs() / ev < 0.015, "volume {}", r.volume);
    assert!(r.closed && r.inconsistent_edges == 0 && r.self_intersections.unwrap().pairs == 0);
}

#[test]
fn cube_with_hole_is_filled_to_a_closed_unit_cube() {
    let mut m = cube_with_hole();
    let r = rep(&m);
    assert_eq!((r.boundary_edges, r.holes, r.closed), (4, 1, false));
    assert_eq!(r.hole_list[0].edges, 4);
    assert!((r.hole_list[0].perimeter - 4.0).abs() < 1e-12);
    let c = fill_holes(&mut m, 100);
    assert_eq!((c.holes_filled, c.added_faces, c.unfilled.len()), (1, 2, 0));
    let r = rep(&m);
    assert!(r.closed && r.inconsistent_edges == 0);
    assert!((r.volume - 1.0).abs() < 1e-12);
}

#[test]
fn non_planar_hole_uses_minimum_area_and_large_holes_are_reported() {
    let mut s = icosphere([0.0; 3], 1.0, 3);
    let keep: Vec<bool> = (0..s.nf())
        .map(|i| s.tri(i).iter().all(|p| p[2] < 0.6))
        .collect();
    s.retain_faces(&keep);
    s.compact();
    let r = rep(&s);
    assert_eq!(r.holes, 1);
    let mut small = s.clone();
    let c = fill_holes(&mut small, 4);
    assert_eq!(c.holes_filled, 0);
    assert_eq!(c.unfilled[0].reason, "too_large");
    let c = fill_holes(&mut s, 1000);
    assert_eq!(c.holes_filled, 1);
    let r = rep(&s);
    assert!(r.closed && r.inconsistent_edges == 0, "{r:?}");
    assert!(r.volume > 0.0);
}

#[test]
fn two_cubes_sharing_an_edge_are_non_manifold_and_get_split() {
    let mut m = two_cubes_sharing_edge();
    let r = rep(&m);
    assert_eq!(r.vertices, 14);
    assert_eq!(r.nonmanifold_edges, 1);
    assert_eq!(r.nonmanifold_vertices, 2);
    assert!(!r.closed);
    let c = make_manifold(&mut m);
    assert_eq!(c.split_vertices, 2);
    assert_eq!(c.removed_faces, 0);
    let r = rep(&m);
    assert_eq!(
        (r.nonmanifold_edges, r.nonmanifold_vertices, r.shells),
        (0, 0, 2)
    );
    assert!(r.closed);
    assert!((r.volume - 2.0).abs() < 1e-12);
}

#[test]
fn flipped_faces_are_unified_and_oriented_outward() {
    let mut m = flipped_faces();
    let r = rep(&m);
    assert_eq!(r.inconsistent_edges, 4);
    assert!(!r.volume_reliable);
    let c = unify_winding(&mut m);
    assert_eq!(c.flipped_faces, 2);
    let r = rep(&m);
    assert_eq!(r.inconsistent_edges, 0);
    assert!((r.volume - 1.0).abs() < 1e-12);
    let mut inv = cube([0.0; 3], 1.0);
    for i in 0..inv.nf() {
        inv.flip(i);
    }
    assert!((rep(&inv).volume + 1.0).abs() < 1e-12);
    assert_eq!(rep(&inv).inward_shells, 1);
    let c = orient_outward(&mut inv);
    assert_eq!(c.flipped_faces, 12);
    assert!((rep(&inv).volume - 1.0).abs() < 1e-12);
}

#[test]
fn degenerate_and_duplicate_faces_are_found_and_removed() {
    let mut m = with_degenerate_faces();
    let r = rep(&m);
    assert_eq!(r.degenerate_faces, 2);
    let c = remove_degenerate(&mut m, 1e-12);
    assert_eq!(c.faces_after, 12);
    let r = rep(&m);
    assert_eq!(r.degenerate_faces, 0);
    assert!(r.closed && (r.volume - 1.0).abs() < 1e-12);

    let mut cap = Mesh::new(
        vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
        ],
        vec![[0, 1, 2], [1, 0, 3]],
    );
    let c = remove_degenerate(&mut cap, 1e-12);
    assert_eq!((c.removed_faces, c.added_faces, cap.nf()), (2, 2, 2));
    assert!((cap.area() - 1.0).abs() < 1e-12);
    assert_eq!(rep(&cap).degenerate_faces, 0);

    let mut d = cube([0.0; 3], 1.0);
    d.push_face([0, 2, 3], 0);
    d.push_face([0, 3, 2], 0);
    assert_eq!(rep(&d).duplicate_faces, 2);
    let c = remove_duplicates(&mut d);
    assert_eq!(c.removed_faces, 2);
    assert_eq!(rep(&d).faces, 12);
}

#[test]
fn intersecting_boxes_report_self_intersections() {
    let m = intersecting_boxes();
    let r = rep(&m);
    assert_eq!(r.shells, 2);
    let s = r.self_intersections.unwrap();
    assert!(s.pairs > 0 && s.faces > 0, "{s:?}");
    let apart = {
        let mut a = cube([0.0; 3], 1.0);
        a.append(&cube([2.0, 0.0, 0.0], 1.0));
        a
    };
    assert_eq!(rep(&apart).self_intersections.unwrap().pairs, 0);
    let touching = {
        let mut a = cube([0.0; 3], 1.0);
        a.append(&cube([1.0, 1.0, 0.0], 1.0));
        a
    };
    assert_eq!(
        rep(&touching).self_intersections.unwrap().pairs,
        0,
        "touching along an edge is not an intersection"
    );
    let coincident = {
        let mut a = cube([0.0; 3], 1.0);
        a.append(&cube([1.0, 0.0, 0.0], 1.0));
        a
    };
    assert!(
        rep(&coincident).self_intersections.unwrap().pairs > 0,
        "overlapping coplanar faces are reported"
    );
}

#[test]
fn weld_by_tolerance_closes_a_triangle_soup() {
    let c = cube([0.0; 3], 1.0);
    let mut soup = Mesh::default();
    let mut k = 0u32;
    for i in 0..c.nf() {
        for p in c.tri(i) {
            let j = (k as f64 * 0.37).sin() * 1e-7;
            soup.v.push([p[0] + j, p[1] - j, p[2] + j]);
            k += 1;
        }
        soup.push_face([k - 3, k - 2, k - 1], 0);
    }
    assert_eq!(rep(&soup).boundary_edges, 36);
    let ch = weld(&mut soup, 1e-5);
    assert_eq!(ch.merged_vertices, 28);
    assert_eq!(soup.nv(), 8);
    let r = rep(&soup);
    assert!(r.closed && (r.volume - 1.0).abs() < 1e-5);
}

#[test]
fn simplification_keeps_volume_within_two_percent() {
    let mut s = icosphere([0.0; 3], 1.0, 4);
    let v0 = s.signed_volume();
    let (c, err) = simplify(
        &mut s,
        SimplifyOpts {
            target_faces: 1000,
            max_error: 0.0,
        },
    );
    let r = rep(&s);
    assert!(r.faces <= 1000 && r.faces >= 900, "{}", r.faces);
    assert!(r.closed && r.nonmanifold_edges == 0 && r.inconsistent_edges == 0);
    assert!((r.volume - v0).abs() / v0 < 0.02, "{} vs {}", r.volume, v0);
    assert!(err > 0.0 && err < 0.05);
    assert_eq!(c.faces_after, r.faces);
    let mut p = grid_plane(20, 1.0);
    simplify(
        &mut p,
        SimplifyOpts {
            target_faces: 50,
            max_error: 0.0,
        },
    );
    let b = p.bbox();
    assert!(
        (b.size()[0] - 1.0).abs() < 1e-9 && (b.size()[1] - 1.0).abs() < 1e-9,
        "boundary kept"
    );
    assert!((p.area() - 1.0).abs() < 1e-9);
    let mut e = icosphere([0.0; 3], 1.0, 4);
    simplify(
        &mut e,
        SimplifyOpts {
            target_faces: 4,
            max_error: 1e-4,
        },
    );
    assert!(e.nf() > 1000, "error bound stops early: {}", e.nf());
}

#[test]
fn isotropic_remeshing_reaches_target_edge_length() {
    let mut s = icosphere([0.0; 3], 1.0, 2);
    let v0 = s.signed_volume();
    remesh(
        &mut s,
        RemeshOpts {
            edge_length: 0.1,
            iterations: 5,
            feature_angle_deg: 60.0,
        },
    );
    let r = rep(&s);
    assert!(
        r.closed && r.nonmanifold_edges == 0 && r.inconsistent_edges == 0,
        "{r:?}"
    );
    let topo = openmesh3d_core::topo::Topo::build(&s);
    let mean: f64 = topo
        .edges
        .iter()
        .map(|e| dist(s.v[e.a as usize], s.v[e.b as usize]))
        .sum::<f64>()
        / topo.edges.len() as f64;
    assert!((mean - 0.1).abs() < 0.025, "mean edge {mean}");
    assert!((r.volume - v0).abs() / v0 < 0.03, "{}", r.volume);
    let mut c = cube([0.0; 3], 1.0);
    remesh(
        &mut c,
        RemeshOpts {
            edge_length: 0.2,
            iterations: 3,
            feature_angle_deg: 45.0,
        },
    );
    let r = rep(&c);
    assert!(
        r.closed && (r.volume - 1.0).abs() < 1e-9,
        "cube keeps its sharp edges: {}",
        r.volume
    );
    assert!(r.faces > 100);
}

#[test]
fn taubin_smoothing_reduces_noise_without_shrinking() {
    let mut s = icosphere([0.0; 3], 1.0, 3);
    for (i, p) in s.v.iter_mut().enumerate() {
        let k = 1.0 + 0.03 * ((i as f64) * 12.9898).sin();
        *p = mul(*p, k);
    }
    let dev = |m: &Mesh| m.v.iter().map(|p| (len(*p) - 1.0).abs()).sum::<f64>() / m.nv() as f64;
    let before = dev(&s);
    taubin(&mut s, 10, 0.5, -0.53, true);
    let after = dev(&s);
    assert!(after < before * 0.5, "{before} -> {after}");
    let v = s.signed_volume();
    assert!((v - 4.0 / 3.0 * PI).abs() / (4.0 / 3.0 * PI) < 0.05, "{v}");
}

#[test]
fn placement_and_face_alignment() {
    let mut c = cube([3.0, 4.0, 5.0], 2.0);
    place_on_bed(&mut c);
    assert_eq!(c.bbox().min[2], 0.0);
    center_xy(&mut c, [0.0, 0.0]);
    let b = c.bbox();
    assert!((b.center()[0]).abs() < 1e-12 && (b.center()[1]).abs() < 1e-12);
    let mut t = cube([0.0; 3], 1.0);
    t.transform(&rotation_xyz_deg([30.0, 20.0, 10.0]));
    let m = face_to_bed(&mut t, 4).unwrap();
    assert!(det3(&m) > 0.0);
    let n = t.face_normal(4);
    assert!(dot(n, [0.0, 0.0, -1.0]) > 1.0 - 1e-9);
    assert!(t.bbox().min[2].abs() < 1e-12);
    assert!((t.bbox().size()[2] - 1.0).abs() < 1e-9);
    let mut s = cube([0.0; 3], 1.0);
    let mt = transform_matrix(
        &s,
        &TransformSpec {
            scale: Some([2.0, 1.0, 1.0]),
            ..Default::default()
        },
    );
    s.transform(&mt);
    assert!((s.signed_volume() - 2.0).abs() < 1e-12);
    let mut f = cube([0.0; 3], 1.0);
    f.transform(&transform_matrix(
        &f,
        &TransformSpec {
            scale: Some([-1.0, 1.0, 1.0]),
            ..Default::default()
        },
    ));
    assert!(
        (f.signed_volume() - 1.0).abs() < 1e-12,
        "mirror keeps outward normals"
    );
}

#[test]
fn icp_recovers_a_rigid_motion() {
    let mut dst = boxm([0.0; 3], [1.0, 2.0, 3.0]);
    dst.append(&icosphere([0.5, 2.5, 1.0], 0.6, 2));
    let mut src = dst.clone();
    let motion = mat_mul(
        &translation([0.05, -0.03, 0.04]),
        &rotation_xyz_deg([4.0, -3.0, 5.0]),
    );
    src.transform(&motion);
    let r = icp(&src, &dst, 100, 5000, false).unwrap();
    assert!(r.rms_before > 0.02, "{}", r.rms_before);
    assert!(r.rms_after < 1e-6, "{}", r.rms_after);
    let mut back = src.clone();
    back.transform(&r.matrix);
    let err = back
        .v
        .iter()
        .zip(&dst.v)
        .map(|(a, b)| dist(*a, *b))
        .fold(0.0, f64::max);
    assert!(err < 1e-5, "{err}");
}

#[test]
fn booleans_on_overlapping_cubes() {
    let a = cube([0.0; 3], 1.0);
    let b = cube([0.5, 0.5, 0.5], 1.0);
    for (op, vol) in [
        (Op::Union, 1.875),
        (Op::Difference, 0.875),
        (Op::Intersection, 0.125),
    ] {
        let m = boolean(&a, &b, op).unwrap();
        let r = rep(&m);
        assert!(r.closed && r.inconsistent_edges == 0, "{op:?} {r:?}");
        assert!((r.volume - vol).abs() < 1e-9, "{op:?}: {}", r.volume);
        assert_eq!(r.self_intersections.unwrap().pairs, 0, "{op:?}");
    }
    let s1 = icosphere([0.0; 3], 1.0, 3);
    let s2 = icosphere([0.7, 0.0, 0.0], 1.0, 3);
    let u = boolean(&s1, &s2, Op::Union).unwrap();
    let r = rep(&u);
    assert!(r.closed && r.volume > s1.signed_volume() && r.volume < 2.0 * s1.signed_volume());
    let open = cube_with_hole();
    assert_eq!(
        boolean(&open, &a, Op::Union).unwrap_err().code,
        "boolean_needs_closed"
    );
}

#[test]
fn cross_sections_overhang_and_thickness() {
    let c = cube([0.0; 3], 1.0);
    let s = section(&c, [0.0, 0.0, 0.5], [0.0, 0.0, 1.0]);
    assert_eq!(s.loops.len(), 1);
    assert!(s.loops[0].closed);
    assert!(
        (s.area - 1.0).abs() < 1e-12 && (s.perimeter - 4.0).abs() < 1e-12,
        "{} {}",
        s.area,
        s.perimeter
    );
    let t = torus(3.0, 1.0, 200, 100);
    let s = section(&t, [0.0; 3], [0.0, 0.0, 1.0]);
    assert_eq!(s.loops.len(), 2);
    let expected = 4.0 * PI * 3.0 * 1.0;
    assert!((s.area - expected).abs() / expected < 0.01, "{}", s.area);
    assert!((s.perimeter - 2.0 * PI * 6.0).abs() / (2.0 * PI * 6.0) < 0.01);
    let (o, f) = overhang(&c, 45.0);
    assert_eq!((o.faces, o.bed_faces), (0, 2));
    assert!(f.is_empty());
    let mut lifted = cube([0.0; 3], 1.0);
    lifted.transform(&translation([0.0, 0.0, 1.0]));
    let mut both = cube([0.0; 3], 0.2);
    both.append(&lifted);
    let (o, _) = overhang(&both, 45.0);
    assert_eq!(o.faces, 2);
    assert!((o.area - 1.0).abs() < 1e-12);
    let bvh = Bvh::build(&c);
    let th = thickness_at(&c, &bvh, [0.3, 0.4, 1.0], 2, 1.0);
    assert!((th.thickness.unwrap() - 1.0).abs() < 1e-9);
    let p = pick(&c, &bvh, [0.3, 0.4, 5.0], [0.0, 0.0, -1.0]).unwrap();
    assert!((p.distance - 4.0).abs() < 1e-12 && (p.point[2] - 1.0).abs() < 1e-12);
    assert!(dot(p.normal, [0.0, 0.0, 1.0]) > 0.999);
    assert!((angle_deg([1.0, 0.0, 0.0], [0.0; 3], [0.0, 1.0, 0.0]).unwrap() - 90.0).abs() < 1e-12);
}

#[test]
fn printability_report() {
    let mut c = cube([0.0; 3], 10.0);
    let (p, _, _, _) = check(&c, 1.0, &PrintOpts::default());
    assert_eq!(p.verdict, "ok", "{:?}", p.items);
    let (p, _, _, _) = check(&c, 25.4, &PrintOpts::default());
    assert_eq!(
        p.items
            .iter()
            .find(|i| i.check == "build_volume")
            .unwrap()
            .status,
        "fail"
    );
    c.transform(&translation([0.0, 0.0, 5.0]));
    let (p, _, _, _) = check(&c, 1.0, &PrintOpts::default());
    assert_eq!(
        p.items.iter().find(|i| i.check == "on_bed").unwrap().status,
        "warn"
    );
    assert_eq!(
        p.items
            .iter()
            .find(|i| i.check == "overhang")
            .unwrap()
            .status,
        "ok"
    );
    let mut t = cube([4.0, 4.0, 0.0], 2.0);
    t.append(&boxm([0.0, 0.0, 2.0], [10.0, 10.0, 2.0]));
    let (p, _, _, _) = check(&t, 1.0, &PrintOpts::default());
    let o = p.items.iter().find(|i| i.check == "overhang").unwrap();
    assert_eq!(o.status, "warn");
    assert!(
        (o.value.unwrap() - 100.0 * 100.0 / (24.0 + 280.0)).abs() < 1e-9,
        "{:?}",
        o.value
    );
    let thin = boxm([0.0; 3], [20.0, 20.0, 0.3]);
    let (p, _, _, _) = check(&thin, 1.0, &PrintOpts::default());
    let w = p.items.iter().find(|i| i.check == "min_wall").unwrap();
    assert_eq!(w.status, "warn");
    assert!((w.value.unwrap() - 0.3).abs() < 1e-6);
    let (p, _, _, _) = check(&cube_with_hole(), 1.0, &PrintOpts::default());
    assert_eq!(p.verdict, "fail");
}

#[test]
fn auto_repair_combines_steps() {
    let mut m = two_cubes_sharing_edge();
    let mut h = cube_with_hole();
    h.transform(&translation([5.0, 0.0, 0.0]));
    m.append(&h);
    m.flip(0);
    let (c, steps) = auto_repair(&mut m, &AutoOpts::default());
    assert!(steps.len() >= 6);
    let r = rep(&m);
    assert!(
        r.closed && r.inconsistent_edges == 0 && r.inward_shells == 0,
        "{r:?}"
    );
    assert!((r.volume - 3.0).abs() < 1e-9, "{}", r.volume);
    assert!(c.holes_filled == 1 && c.split_vertices == 2);
}
