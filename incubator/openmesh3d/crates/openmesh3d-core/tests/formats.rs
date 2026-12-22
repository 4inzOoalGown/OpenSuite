use openmesh3d_core::analysis::{analyze, AnalyzeOpts};
use openmesh3d_core::geom::*;
use openmesh3d_core::io::*;
use openmesh3d_core::mesh::{Mesh, Part};
use openmesh3d_core::prim::*;
use std::io::Write;

fn lim() -> Limits {
    Limits::default()
}

fn closed_volume(m: &Mesh) -> f64 {
    let r = analyze(
        m,
        &AnalyzeOpts {
            self_intersections: false,
            thin_wall: false,
            ..Default::default()
        },
    )
    .0;
    assert!(r.closed, "closed");
    r.volume
}

fn one(b: &[u8], f: Format) -> Imported {
    let mut v = import_bytes(b, f, "t", &lim()).unwrap();
    assert_eq!(v.len(), 1);
    v.remove(0)
}

#[test]
fn stl_binary_and_ascii_round_trip() {
    let c = cube([0.0; 3], 1.0);
    let bin = export_bytes(&[("cube", &c, 1.0)], Format::Stl, &ExportOpts::default()).unwrap();
    assert_eq!(bin.len(), 84 + 50 * 12);
    let m = one(&bin, Format::Stl).mesh;
    assert_eq!((m.nv(), m.nf()), (8, 12));
    assert!((closed_volume(&m) - 1.0).abs() < 1e-12);
    let asc = export_bytes(
        &[("cube", &c, 1.0)],
        Format::Stl,
        &ExportOpts {
            ascii: true,
            unit: None,
        },
    )
    .unwrap();
    assert!(asc.starts_with(b"solid cube"));
    let i = one(&asc, Format::Stl);
    assert_eq!((i.mesh.nv(), i.mesh.nf()), (8, 12));
    assert!(i.warnings.is_empty(), "{:?}", i.warnings);
    let s = icosphere([0.1, 0.2, 0.3], 1.3, 2);
    let a2 = export_bytes(
        &[("s", &s, 1.0)],
        Format::Stl,
        &ExportOpts {
            ascii: true,
            unit: None,
        },
    )
    .unwrap();
    let back = one(&a2, Format::Stl).mesh;
    let sorted = |m: &Mesh| {
        let mut v: Vec<[u64; 3]> = m.v.iter().map(|p| p.map(f64::to_bits)).collect();
        v.sort_unstable();
        v
    };
    assert!(
        sorted(&back) == sorted(&s),
        "ASCII STL keeps full precision"
    );
}

#[test]
fn stl_binary_header_starting_with_solid_and_wrong_normals() {
    let c = cube([0.0; 3], 1.0);
    let mut bin = export_bytes(&[("cube", &c, 1.0)], Format::Stl, &ExportOpts::default()).unwrap();
    bin[..5].copy_from_slice(b"solid");
    let nz = (-1.0f32).to_le_bytes();
    bin[84 + 50 * 2 + 8..84 + 50 * 2 + 12].copy_from_slice(&nz);
    let i = one(&bin, Format::Stl);
    assert_eq!(i.mesh.nf(), 12);
    assert_eq!(
        i.warnings,
        vec![Warning {
            code: "stored_normal_disagrees".into(),
            count: 1
        }]
    );
}

#[test]
fn obj_groups_materials_and_polygons() {
    let src = "# SYNTHETIC\nmtllib parts.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nvn 0 0 1\nvt 0 0\ng base\nusemtl steel\nf 1 4 3 2\ng tip\nusemtl brass\nf 1/1/1 2/1/1 5/1/1\nf -5 -1 -2\nl 1 2\n";
    let i = one(src.as_bytes(), Format::Obj);
    let m = &i.mesh;
    assert_eq!((m.nv(), m.nf()), (5, 4));
    assert_eq!(m.mtllibs, vec!["parts.mtl".to_string()]);
    assert_eq!(
        m.parts,
        vec![
            Part {
                name: "base".into(),
                material: Some("steel".into())
            },
            Part {
                name: "tip".into(),
                material: Some("brass".into())
            }
        ]
    );
    assert_eq!(m.fpart, vec![0, 0, 1, 1]);
    let codes: Vec<&str> = i.warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(
        codes,
        vec![
            "polygons_triangulated",
            "lines_ignored",
            "normals_recomputed",
            "texcoords_ignored"
        ]
    );
    let out = export_bytes(&[("x", m, 1.0)], Format::Obj, &ExportOpts::default()).unwrap();
    let back = one(&out, Format::Obj).mesh;
    assert_eq!(back.v, m.v);
    assert_eq!(back.parts, m.parts);
    assert_eq!(back.mtllibs, m.mtllibs);
    assert_eq!(back.f.len(), 4);
    let c = icosphere([0.0; 3], 2.0, 2);
    let o2 = export_bytes(&[("s", &c, 1.0)], Format::Obj, &ExportOpts::default()).unwrap();
    let b2 = one(&o2, Format::Obj).mesh;
    assert_eq!(b2.v, c.v);
    assert_eq!(b2.f, c.f);
}

#[test]
fn ply_ascii_binary_le_and_be_round_trip() {
    let c = cube([0.0; 3], 1.0);
    for ascii in [true, false] {
        let b = export_bytes(
            &[("c", &c, 1.0)],
            Format::Ply,
            &ExportOpts { ascii, unit: None },
        )
        .unwrap();
        let m = one(&b, Format::Ply).mesh;
        assert_eq!(m.v, c.v);
        assert_eq!(m.f, c.f);
    }
    let mut be = b"ply\nformat binary_big_endian 1.0\ncomment SYNTHETIC\nelement vertex 4\nproperty double x\nproperty double y\nproperty double z\nproperty uchar red\nelement face 1\nproperty list uchar uint vertex_indices\nelement edge 1\nproperty int vertex1\nproperty int vertex2\nend_header\n".to_vec();
    for p in [
        [0.0f64, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 3.0, 0.0],
        [0.0, 3.0, 0.0],
    ] {
        for x in p {
            be.extend_from_slice(&x.to_be_bytes());
        }
        be.push(200);
    }
    be.push(4);
    for i in [0u32, 1, 2, 3] {
        be.extend_from_slice(&i.to_be_bytes());
    }
    be.extend_from_slice(&0i32.to_be_bytes());
    be.extend_from_slice(&1i32.to_be_bytes());
    let i = one(&be, Format::Ply);
    assert_eq!((i.mesh.nv(), i.mesh.nf()), (4, 2));
    assert!((i.mesh.area() - 6.0).abs() < 1e-12);
    let codes: Vec<&str> = i.warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(
        codes,
        vec!["polygons_triangulated", "other_elements_skipped"]
    );
    let mut n = cube([0.0; 3], 1.0);
    n.normals = Some(n.vertex_normals());
    let b = export_bytes(&[("c", &n, 1.0)], Format::Ply, &ExportOpts::default()).unwrap();
    assert!(one(&b, Format::Ply).mesh.normals.is_some());
}

#[test]
fn threemf_round_trip_with_units_transforms_and_components() {
    let c = cube([0.0; 3], 1.0);
    let s = icosphere([3.0, 0.0, 0.0], 0.5, 1);
    let b = export_bytes(
        &[("Cube", &c, 1.0), ("Ball", &s, 1.0)],
        Format::ThreeMf,
        &ExportOpts {
            ascii: false,
            unit: Some("inch".into()),
        },
    )
    .unwrap();
    let v = import_bytes(&b, Format::ThreeMf, "f", &lim()).unwrap();
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].name, "Cube");
    assert_eq!(v[1].name, "Ball");
    assert_eq!(v[0].unit.as_deref(), Some("inch"));
    assert_eq!(v[0].mesh.v, c.v);
    assert_eq!(v[1].mesh.f, s.f);
    assert!(v[0].warnings.is_empty(), "{:?}", v[0].warnings);

    let model = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="centimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <resources>
  <object id="1" type="model"><mesh><vertices>
   <vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/><vertex x="0" y="0" z="1"/>
  </vertices><triangles>
   <triangle v1="0" v2="2" v3="1"/><triangle v1="0" v2="1" v3="3"/><triangle v1="1" v2="2" v3="3"/><triangle v1="0" v2="3" v3="2"/>
  </triangles></mesh></object>
  <object id="2" name="Pair" type="model"><components>
   <component objectid="1"/>
   <component objectid="1" transform="1 0 0 0 1 0 0 0 1 5 0 0"/>
  </components></object>
 </resources>
 <build><item objectid="2" transform="2 0 0 0 2 0 0 0 2 0 0 10"/></build>
</model>"#;
    let z = zip_of(&[("3D/3dmodel.model", model), ("_rels/.rels", RELS)]);
    let v = import_bytes(&z, Format::ThreeMf, "f", &lim()).unwrap();
    assert_eq!(v.len(), 1);
    let m = &v[0].mesh;
    assert_eq!(v[0].name, "Pair");
    assert_eq!(v[0].unit.as_deref(), Some("centimeter"));
    assert_eq!((m.nv(), m.nf()), (8, 8));
    let bb = m.bbox();
    assert_eq!(bb.min, [0.0, 0.0, 10.0]);
    assert_eq!(bb.max, [12.0, 2.0, 12.0]);
    assert!((m.signed_volume() - 2.0 * 8.0 / 6.0).abs() < 1e-12);
}

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#;

fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        for (n, c) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(c.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    buf.into_inner()
}

fn code(r: Result<Vec<Imported>, openmesh3d_core::error::Error>) -> String {
    match r {
        Ok(_) => "ok".into(),
        Err(e) => e.code,
    }
}

#[test]
fn malformed_files_give_errors_not_panics() {
    let l = lim();
    assert_eq!(
        code(import_bytes(
            b"v 0 0 0\nv 1 0 0\nf 1 2 3\n",
            Format::Obj,
            "x",
            &l
        )),
        "index_out_of_range"
    );
    assert_eq!(
        code(import_bytes(
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 0\n",
            Format::Obj,
            "x",
            &l
        )),
        "index_out_of_range"
    );
    assert_eq!(
        code(import_bytes(b"v 0 0 nan\n", Format::Obj, "x", &l)),
        "parse"
    );
    assert_eq!(code(import_bytes(b"ply\nformat ascii 1.0\nelement vertex 4000000000\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n", Format::Ply, "x", &l)), "parse");
    assert_eq!(code(import_bytes(b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 1 0 0 0 1 0\n3 0 1 7\n", Format::Ply, "x", &l)), "index_out_of_range");
    let c = cube([0.0; 3], 1.0);
    let bin = export_bytes(&[("c", &c, 1.0)], Format::Stl, &ExportOpts::default()).unwrap();
    assert_eq!(
        code(import_bytes(&bin[..300], Format::Stl, "x", &l)),
        "parse"
    );
    assert_eq!(
        code(import_bytes(
            b"solid x\n facet normal 0 0 1\n outer loop\n vertex 0 0 0\n vertex 1 0",
            Format::Stl,
            "x",
            &l
        )),
        "parse"
    );
    assert_eq!(
        code(import_bytes(
            &zip_of(&[("readme.txt", "x")]),
            Format::ThreeMf,
            "x",
            &l
        )),
        "parse"
    );
    let cyc = r#"<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1"><components><component objectid="2"/></components></object><object id="2"><components><component objectid="1"/></components></object></resources><build><item objectid="1"/></build></model>"#;
    assert_eq!(
        code(import_bytes(
            &zip_of(&[("3D/3dmodel.model", cyc)]),
            Format::ThreeMf,
            "x",
            &l
        )),
        "parse"
    );
    let bad_idx = r#"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/></vertices><triangles><triangle v1="0" v2="0" v3="9"/></triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#;
    assert_eq!(
        code(import_bytes(
            &zip_of(&[("3D/3dmodel.model", bad_idx)]),
            Format::ThreeMf,
            "x",
            &l
        )),
        "index_out_of_range"
    );
    let small = Limits {
        max_triangles: 5,
        ..Limits::default()
    };
    assert_eq!(
        code(import_bytes(&bin, Format::Stl, "x", &small)),
        "too_many_triangles"
    );
    let tiny = Limits {
        max_file_bytes: 100,
        ..Limits::default()
    };
    assert_eq!(
        code(import_bytes(&bin, Format::Stl, "x", &tiny)),
        "too_large"
    );
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

#[test]
fn truncated_and_garbage_input_never_panics() {
    let c = icosphere([0.0; 3], 1.0, 1);
    let samples: Vec<(Format, Vec<u8>)> = vec![
        (
            Format::Stl,
            export_bytes(&[("c", &c, 1.0)], Format::Stl, &ExportOpts::default()).unwrap(),
        ),
        (
            Format::Stl,
            export_bytes(
                &[("c", &c, 1.0)],
                Format::Stl,
                &ExportOpts {
                    ascii: true,
                    unit: None,
                },
            )
            .unwrap(),
        ),
        (
            Format::Obj,
            export_bytes(&[("c", &c, 1.0)], Format::Obj, &ExportOpts::default()).unwrap(),
        ),
        (
            Format::Ply,
            export_bytes(&[("c", &c, 1.0)], Format::Ply, &ExportOpts::default()).unwrap(),
        ),
        (
            Format::Ply,
            export_bytes(
                &[("c", &c, 1.0)],
                Format::Ply,
                &ExportOpts {
                    ascii: true,
                    unit: None,
                },
            )
            .unwrap(),
        ),
        (
            Format::ThreeMf,
            export_bytes(&[("c", &c, 1.0)], Format::ThreeMf, &ExportOpts::default()).unwrap(),
        ),
    ];
    let mut rng = Lcg(42);
    let mut runs = 0;
    for (f, b) in &samples {
        let step = (b.len() / 97).max(1);
        let mut cut = 0;
        while cut < b.len() {
            let _ = import_bytes(&b[..cut], *f, "fuzz", &lim());
            cut += step;
            runs += 1;
        }
        for _ in 0..150 {
            let mut x = b.clone();
            let n = 1 + rng.next() as usize % 8;
            for _ in 0..n {
                let i = rng.next() as usize % x.len();
                x[i] = rng.next() as u8;
            }
            if let Ok(v) = import_bytes(&x, *f, "fuzz", &lim()) {
                for i in v {
                    i.mesh.validate().unwrap();
                    let _ = analyze(
                        &i.mesh,
                        &AnalyzeOpts {
                            thin_wall_samples: 100,
                            ..Default::default()
                        },
                    );
                }
            }
            runs += 1;
        }
        for _ in 0..30 {
            let n = rng.next() as usize % 4096;
            let g: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
            let _ = import_bytes(&g, *f, "fuzz", &lim());
            runs += 1;
        }
    }
    assert!(runs > 1000, "{runs}");
}

#[test]
fn export_scales_mixed_units_for_3mf() {
    let c = cube([0.0; 3], 1.0);
    let b = export_bytes(
        &[("inch cube", &c, 25.4)],
        Format::ThreeMf,
        &ExportOpts {
            ascii: false,
            unit: Some("millimeter".into()),
        },
    )
    .unwrap();
    let v = import_bytes(&b, Format::ThreeMf, "x", &lim()).unwrap();
    assert!((v[0].mesh.bbox().size()[0] - 25.4).abs() < 1e-12);
    assert_eq!(unit_mm("inch"), Some(25.4));
    assert_eq!(dist([0.0; 3], [3.0, 4.0, 0.0]), 5.0);
}
