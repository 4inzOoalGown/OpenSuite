#![allow(dead_code)]

use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

pub const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

pub fn write(p: &Path, b: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b).unwrap();
}

pub fn gradient(w: u32, h: u32, seed: u8) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        Rgb([
            (x * 255 / w.max(1)) as u8,
            (y * 255 / h.max(1)) as u8,
            seed.wrapping_mul(37).wrapping_add((x ^ y) as u8),
        ])
    })
}

pub fn encode(img: &RgbImage, f: ImageFormat) -> Vec<u8> {
    let mut out = Vec::new();
    if f == ImageFormat::WebP {
        image::DynamicImage::ImageRgba8(RgbaImage::from_fn(img.width(), img.height(), |x, y| {
            let p = img.get_pixel(x, y);
            Rgba([p[0], p[1], p[2], 255])
        }))
        .write_to(&mut Cursor::new(&mut out), f)
        .unwrap();
    } else {
        image::DynamicImage::ImageRgb8(img.clone())
            .write_to(&mut Cursor::new(&mut out), f)
            .unwrap();
    }
    out
}

pub fn jpeg_with_exif(img: &RgbImage) -> Vec<u8> {
    use exif::{Field, In, Tag, Value};
    let jpeg = encode(img, ImageFormat::Jpeg);
    let fields = [
        Field {
            tag: Tag::Make,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![b"OpenAsset".to_vec()]),
        },
        Field {
            tag: Tag::Model,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![b"Fixture Cam 1".to_vec()]),
        },
        Field {
            tag: Tag::Orientation,
            ifd_num: In::PRIMARY,
            value: Value::Short(vec![1]),
        },
        Field {
            tag: Tag::DateTimeOriginal,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![b"2026:12:03 12:00:00".to_vec()]),
        },
    ];
    let mut w = exif::experimental::Writer::new();
    for f in &fields {
        w.push_field(f);
    }
    let mut tiff = Cursor::new(Vec::new());
    w.write(&mut tiff, false).unwrap();
    let tiff = tiff.into_inner();
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
    out.extend_from_slice(&((tiff.len() + 8) as u16).to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&tiff);
    out.extend_from_slice(&jpeg[2..]);
    out
}

pub fn wav(path: &Path, rate: u32, channels: u16, frames: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..frames {
        let v =
            ((i as f32 * 2.0 * std::f32::consts::PI * 330.0 / rate as f32).sin() * 12000.0) as i16;
        for _ in 0..channels {
            w.write_sample(v).unwrap();
        }
    }
    w.finalize().unwrap();
}

pub const CUBE_OBJ: &str = "# synthetic cube\nmtllib cube.mtl\no Cube\nv -1 -1 -1\nv 1 -1 -1\nv 1 1 -1\nv -1 1 -1\nv -1 -1 1\nv 1 -1 1\nv 1 1 1\nv -1 1 1\nusemtl Painted\nf 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nusemtl Rubber\nf 2 6 7 3\nf 3 7 8 4\nf 5 1 4 8\n";
pub const CUBE_MTL: &str = "newmtl Painted\nKd 0.8 0.2 0.2\nmap_Kd textures/paint_albedo.png\nnewmtl Rubber\nmap_Bump -bm 0.5 textures/rubber_normal.png\nmap_Ks missing_spec.png\n";
pub const TETRA_STL: &str = "solid tetra\nfacet normal 0 0 -1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nfacet normal 0 -1 0\nouter loop\nvertex 0 0 0\nvertex 0 0 1\nvertex 1 0 0\nendloop\nendfacet\nfacet normal -1 0 0\nouter loop\nvertex 0 0 0\nvertex 0 1 0\nvertex 0 0 1\nendloop\nendfacet\nfacet normal 1 1 1\nouter loop\nvertex 1 0 0\nvertex 0 0 1\nvertex 0 1 0\nendloop\nendfacet\nendsolid tetra\n";

pub fn cube_tris() -> Vec<[[f32; 3]; 3]> {
    let v = |i: usize| -> [f32; 3] {
        [
            if i & 1 == 0 { 0.0 } else { 2.0 },
            if i & 2 == 0 { 0.0 } else { 3.0 },
            if i & 4 == 0 { 0.0 } else { 1.0 },
        ]
    };
    let quads = [
        [0, 1, 3, 2],
        [4, 6, 7, 5],
        [0, 4, 5, 1],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 5, 7, 3],
    ];
    let mut t = Vec::new();
    for q in quads {
        t.push([v(q[0]), v(q[1]), v(q[2])]);
        t.push([v(q[0]), v(q[2]), v(q[3])]);
    }
    t
}

pub fn binary_stl(tris: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b[..12].copy_from_slice(b"binary block");
    b.extend_from_slice(&(tris.len() as u32).to_le_bytes());
    for t in tris {
        b.extend_from_slice(&[0u8; 12]);
        for p in t {
            for c in p {
                b.extend_from_slice(&c.to_le_bytes());
            }
        }
        b.extend_from_slice(&[0, 0]);
    }
    b
}

fn cube_buffers() -> (Vec<u8>, usize, usize) {
    let pos: [[f32; 3]; 8] = [
        [-1., -1., -1.],
        [1., -1., -1.],
        [1., 1., -1.],
        [-1., 1., -1.],
        [-1., -1., 1.],
        [1., -1., 1.],
        [1., 1., 1.],
        [-1., 1., 1.],
    ];
    let idx: [u16; 36] = [
        0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 1, 5, 6, 1, 6, 2, 2, 6, 7, 2, 7, 3,
        4, 0, 3, 4, 3, 7,
    ];
    let mut bin = Vec::new();
    for p in pos {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let ilen = idx.len() * 2;
    for i in idx {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    (bin, 96, ilen)
}

fn gltf_json(
    buffer: serde_json::Value,
    img: Option<(usize, usize)>,
    uri_image: Option<&str>,
) -> serde_json::Value {
    let (_, plen, ilen) = cube_buffers();
    let mut views = vec![
        serde_json::json!({ "buffer": 0, "byteOffset": 0, "byteLength": plen, "target": 34962 }),
        serde_json::json!({ "buffer": 0, "byteOffset": plen, "byteLength": ilen, "target": 34963 }),
    ];
    let mut images = Vec::new();
    if let Some((off, len)) = img {
        views.push(serde_json::json!({ "buffer": 0, "byteOffset": off, "byteLength": len }));
        images.push(serde_json::json!({ "bufferView": 2, "mimeType": "image/png" }));
    }
    if let Some(u) = uri_image {
        images.push(serde_json::json!({ "uri": u }));
    }
    let mut j = serde_json::json!({
        "asset": { "version": "2.0", "generator": "openasset test writer" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0, "translation": [10.0, 0.0, 0.0], "scale": [2.0, 1.0, 1.0], "name": "Crate" }],
        "meshes": [{ "name": "CrateMesh", "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1, "material": 0 }] }],
        "materials": [{ "name": "Painted Metal", "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }],
        "textures": [{ "source": 0 }],
        "images": images,
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3", "min": [-1.0, -1.0, -1.0], "max": [1.0, 1.0, 1.0] },
            { "bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR" }
        ],
        "buffers": [buffer],
        "bufferViews": views,
    });
    if j["images"].as_array().unwrap().is_empty() {
        j.as_object_mut().unwrap().remove("images");
        j.as_object_mut().unwrap().remove("textures");
        j["materials"][0]
            .as_object_mut()
            .unwrap()
            .remove("pbrMetallicRoughness");
    }
    j
}

pub fn glb() -> Vec<u8> {
    let (mut bin, _, _) = cube_buffers();
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let png = encode(&gradient(8, 8, 3), ImageFormat::Png);
    let off = bin.len();
    bin.extend_from_slice(&png);
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let j = gltf_json(
        serde_json::json!({ "byteLength": bin.len() }),
        Some((off, png.len())),
        None,
    );
    let mut js = serde_json::to_vec(&j).unwrap();
    while !js.len().is_multiple_of(4) {
        js.push(b' ');
    }
    let total = 12 + 8 + js.len() + 8 + bin.len();
    let mut out = Vec::new();
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(js.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&js);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}

pub fn gltf_external() -> (Vec<u8>, Vec<u8>) {
    let (bin, _, _) = cube_buffers();
    let j = gltf_json(
        serde_json::json!({ "byteLength": bin.len(), "uri": "crate%20data.bin" }),
        None,
        Some("crate_albedo.png"),
    );
    (serde_json::to_vec_pretty(&j).unwrap(), bin)
}

pub struct Lib {
    pub root: PathBuf,
}

impl Lib {
    pub fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}

pub fn make_library(root: &Path) -> Lib {
    let png = encode(&gradient(64, 48, 1), ImageFormat::Png);
    write(&root.join("images/photo.png"), &png);
    write(&root.join("backup/photo copy.png"), &png);
    write(
        &root.join("images/shot.jpg"),
        &jpeg_with_exif(&gradient(40, 30, 2)),
    );
    write(
        &root.join("images/web.webp"),
        &encode(&gradient(20, 10, 3), ImageFormat::WebP),
    );
    write(
        &root.join("images/scan.tiff"),
        &encode(&gradient(33, 17, 4), ImageFormat::Tiff),
    );
    write(
        &root.join("models/textures/paint_albedo.png"),
        &encode(&gradient(16, 16, 5), ImageFormat::Png),
    );
    write(
        &root.join("models/textures/rubber_normal.png"),
        &encode(&gradient(16, 16, 6), ImageFormat::Png),
    );
    write(
        &root.join("images/brick_roughness.png"),
        &encode(&gradient(32, 32, 7), ImageFormat::Png),
    );
    wav(&root.join("audio/beep.wav"), 22050, 2, 11025);
    std::fs::create_dir_all(root.join("audio")).unwrap();
    std::fs::copy(
        Path::new(FIXTURES).join("tone.flac"),
        root.join("audio/tone.flac"),
    )
    .unwrap();
    std::fs::copy(
        Path::new(FIXTURES).join("tone.mp3"),
        root.join("audio/tone.mp3"),
    )
    .unwrap();
    write(&root.join("models/cube.obj"), CUBE_OBJ.as_bytes());
    write(&root.join("models/cube.mtl"), CUBE_MTL.as_bytes());
    write(&root.join("models/tetra.stl"), TETRA_STL.as_bytes());
    write(&root.join("models/block.stl"), &binary_stl(&cube_tris()));
    write(&root.join("models/crate.glb"), &glb());
    let (gj, gb) = gltf_external();
    write(&root.join("models/ext/crate.gltf"), &gj);
    write(&root.join("models/ext/crate data.bin"), &gb);
    write(
        &root.join("broken/garbage.png"),
        b"this is not an image at all, just text",
    );
    let mut trunc = encode(&gradient(64, 64, 9), ImageFormat::Png);
    trunc.truncate(120);
    write(&root.join("broken/truncated.png"), &trunc);
    write(
        &root.join("broken/bad.obj"),
        b"v 0 0 0\nv 1 nope 0\nf 1 2 3\n",
    );
    write(
        &root.join("broken/cut.stl"),
        b"solid cut\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\n",
    );
    write(
        &root.join("broken/bad.glb"),
        b"glTF\x02\x00\x00\x00\xff\xff\x00\x00garbage",
    );
    write(
        &root.join("broken/noise.wav"),
        b"RIFF\x10\x00\x00\x00WAVEjunkjunkjunk",
    );
    write(&root.join("broken/empty.mp3"), b"");
    write(
        &root.join("notes/readme.txt"),
        b"ignored: not an asset type",
    );
    Lib {
        root: root.to_path_buf(),
    }
}

pub fn snapshot(root: &Path) -> BTreeMap<String, (String, std::time::SystemTime)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(b) = std::fs::read(&p) {
                let m = std::fs::metadata(&p).unwrap().modified().unwrap();
                out.insert(
                    p.display().to_string(),
                    (blake3::hash(&b).to_hex().to_string(), m),
                );
            }
        }
    }
    out
}

pub fn root_cannot_bypass(path: &Path) -> bool {
    std::fs::File::open(path).is_err()
}
