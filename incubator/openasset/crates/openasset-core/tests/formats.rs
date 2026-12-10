mod common;

use common::*;
use openasset_core::meta::{self, mesh, Extracted, Src};
use openasset_core::thumbs;
use std::path::Path;
use std::sync::Arc;

fn ex(path: &Path) -> Result<Extracted, String> {
    let (_, f) = meta::format_of(path).unwrap();
    let src = Src::Mem(Arc::new(std::fs::read(path).unwrap()));
    meta::extract(path, f, &src)
}

#[test]
fn images_dimensions_colour_and_exif() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(d.path());
    let png = ex(&lib.p("images/photo.png")).unwrap();
    assert_eq!((png.width, png.height), (Some(64), Some(48)));
    assert_eq!(png.meta["color"], "Rgb8");
    let jpg = ex(&lib.p("images/shot.jpg")).unwrap();
    assert_eq!((jpg.width, jpg.height), (Some(40), Some(30)));
    assert_eq!(jpg.meta["exif"]["Make"], "OpenAsset");
    assert_eq!(jpg.meta["exif"]["Model"], "Fixture Cam 1");
    assert!(jpg.meta["exif"]["DateTimeOriginal"]
        .as_str()
        .unwrap()
        .starts_with("2026-12-03"));
    assert!(jpg.fields.iter().any(|f| f == "Fixture Cam 1"));
    let webp = ex(&lib.p("images/web.webp")).unwrap();
    assert_eq!((webp.width, webp.height), (Some(20), Some(10)));
    let tif = ex(&lib.p("images/scan.tiff")).unwrap();
    assert_eq!((tif.width, tif.height), (Some(33), Some(17)));
    let renamed = d.path().join("really_png.jpg");
    std::fs::copy(lib.p("images/photo.png"), &renamed).unwrap();
    assert_eq!(ex(&renamed).unwrap().meta["content_format"], "png");
}

#[test]
fn images_large_file_path_reads_header_from_disk() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(d.path());
    let p = lib.p("images/shot.jpg");
    let x = meta::extract(&p, "jpeg", &Src::File(p.clone())).unwrap();
    assert_eq!(x.width, Some(40));
    assert_eq!(x.meta["exif"]["Make"], "OpenAsset");
}

#[test]
fn audio_duration_rate_channels_and_tags() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(d.path());
    let w = ex(&lib.p("audio/beep.wav")).unwrap();
    assert_eq!(w.sample_rate, Some(22050));
    assert_eq!(w.channels, Some(2));
    assert_eq!(w.duration_ms, Some(500));
    assert_eq!(w.meta["bits_per_sample"], 16);
    let f = ex(&lib.p("audio/tone.flac")).unwrap();
    assert_eq!(
        (f.sample_rate, f.channels, f.duration_ms),
        (Some(8000), Some(1), Some(1000))
    );
    assert_eq!(f.meta["tags"]["title"], "Synthetic Tone");
    assert_eq!(f.meta["tags"]["artist"], "OpenAsset Tests");
    assert_eq!(f.meta["codec"], "flac");
    let m = ex(&lib.p("audio/tone.mp3")).unwrap();
    assert_eq!(m.sample_rate, Some(8000));
    assert_eq!(m.channels, Some(1));
    let ms = m.duration_ms.unwrap();
    assert!((950..=1250).contains(&ms), "mp3 duration {ms}");
    assert_eq!(m.meta["tags"]["title"], "Synthetic Tone");
    assert_eq!(m.meta["codec"], "mp3");
    assert!(m.fields.iter().any(|x| x == "OpenAsset Tests"));
}

#[test]
fn meshes_counts_bounds_materials_textures() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(d.path());
    let o = ex(&lib.p("models/cube.obj")).unwrap();
    assert_eq!((o.vertices, o.triangles), (Some(8), Some(12)));
    assert_eq!(o.meta["bbox"]["min"], serde_json::json!([-1.0, -1.0, -1.0]));
    assert_eq!(o.meta["bbox"]["size"], serde_json::json!([2.0, 2.0, 2.0]));
    assert_eq!(
        o.meta["materials"],
        serde_json::json!(["Painted", "Rubber"])
    );
    let tex = o.meta["textures"].as_array().unwrap();
    assert_eq!(tex.len(), 3, "{tex:?}");
    assert_eq!(
        tex[0],
        serde_json::json!({ "uri": "textures/paint_albedo.png", "exists": true })
    );
    assert_eq!(
        tex[1],
        serde_json::json!({ "uri": "textures/rubber_normal.png", "exists": true })
    );
    assert_eq!(
        tex[2],
        serde_json::json!({ "uri": "missing_spec.png", "exists": false })
    );

    let t = ex(&lib.p("models/tetra.stl")).unwrap();
    assert_eq!((t.vertices, t.triangles), (Some(4), Some(4)));
    assert_eq!(t.meta["encoding"], "ascii");
    assert_eq!(t.meta["name"], "tetra");
    let b = ex(&lib.p("models/block.stl")).unwrap();
    assert_eq!((b.vertices, b.triangles), (Some(8), Some(12)));
    assert_eq!(b.meta["encoding"], "binary");
    assert_eq!(b.meta["bbox"]["max"], serde_json::json!([2.0, 3.0, 1.0]));

    let g = ex(&lib.p("models/crate.glb")).unwrap();
    assert_eq!((g.vertices, g.triangles), (Some(8), Some(12)));
    assert_eq!(g.meta["bbox"]["min"], serde_json::json!([8.0, -1.0, -1.0]));
    assert_eq!(g.meta["bbox"]["max"], serde_json::json!([12.0, 1.0, 1.0]));
    assert_eq!(g.meta["materials"], serde_json::json!(["Painted Metal"]));
    assert_eq!(g.meta["binary"], true);
    assert!(g.meta["textures"][0]["uri"]
        .as_str()
        .unwrap()
        .contains("image/png, embedded"));

    let e = ex(&lib.p("models/ext/crate.gltf")).unwrap();
    assert_eq!((e.vertices, e.triangles), (Some(8), Some(12)));
    assert_eq!(e.meta["binary"], false);
    assert_eq!(
        e.meta["buffers"][0],
        serde_json::json!({ "uri": "crate%20data.bin", "exists": true })
    );
    assert_eq!(
        e.meta["textures"][0],
        serde_json::json!({ "uri": "crate_albedo.png", "exists": false })
    );
}

#[test]
fn corrupt_files_give_reasons_not_panics() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(d.path());
    for (f, needle) in [
        ("broken/garbage.png", "not a recognised image"),
        ("broken/bad.obj", "line 2"),
        ("broken/cut.stl", "truncated"),
        ("broken/bad.glb", "invalid glTF"),
        ("broken/noise.wav", "wav"),
        ("broken/empty.mp3", "mp3"),
    ] {
        let e = ex(&lib.p(f)).unwrap_err();
        assert!(e.contains(needle), "{f}: {e}");
    }
    assert!(ex(&lib.p("broken/truncated.png")).is_ok());
}

#[test]
fn previews_render_for_each_kind_and_fail_cleanly() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(d.path());
    let r = |rel: &str| {
        let p = lib.p(rel);
        let (k, f) = meta::format_of(&p).unwrap();
        thumbs::render(&p, k, f, std::fs::metadata(&p).unwrap().len())
    };
    let img = r("images/photo.png").unwrap();
    assert_eq!((img.width(), img.height()), (64, 48));
    let wave = r("audio/beep.wav").unwrap();
    assert_eq!((wave.width(), wave.height()), (256, 128));
    let blue = wave.pixels().filter(|p| p[2] == 214).count();
    assert!(blue > 1000, "waveform pixels {blue}");
    for m in [
        "models/cube.obj",
        "models/block.stl",
        "models/crate.glb",
        "models/ext/crate.gltf",
        "models/tetra.stl",
    ] {
        let i = r(m).unwrap();
        let covered = i.pixels().filter(|p| p[3] > 0).count();
        assert!(covered > 5000, "{m}: {covered}");
        let shades: std::collections::HashSet<u8> =
            i.pixels().filter(|p| p[3] == 255).map(|p| p[0]).collect();
        assert!(
            shades.len() >= 2,
            "{m}: flat shading should give several face tones"
        );
    }
    for f in ["audio/tone.flac", "audio/tone.mp3"] {
        assert!(r(f).is_ok(), "{f}");
    }
    for f in [
        "broken/garbage.png",
        "broken/truncated.png",
        "broken/bad.obj",
        "broken/cut.stl",
        "broken/bad.glb",
        "broken/noise.wav",
        "broken/empty.mp3",
    ] {
        assert!(r(f).is_err(), "{f} should fail");
    }
}

#[test]
fn gltf_buffer_uri_outside_folder_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let (j, bin) = gltf_external();
    let j = String::from_utf8(j)
        .unwrap()
        .replace("crate%20data.bin", "../secret.bin");
    write(&d.path().join("secret.bin"), &bin);
    let p = d.path().join("sub/evil.gltf");
    write(&p, j.as_bytes());
    let e = mesh::load_triangles(&p, "gltf", j.as_bytes()).unwrap_err();
    assert!(e.contains("not a relative path"), "{e}");
    assert!(mesh::safe_rel(Path::new("/x"), "/etc/passwd").is_none());
    assert!(mesh::safe_rel(Path::new("/x"), "C:/a.bin").is_none());
    assert_eq!(
        mesh::safe_rel(Path::new("/x"), "a%20b/c.bin").unwrap(),
        Path::new("/x/a b/c.bin")
    );
}
