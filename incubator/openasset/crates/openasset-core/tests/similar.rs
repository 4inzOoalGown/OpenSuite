mod common;

use common::*;
use image::{imageops, DynamicImage, ImageFormat, Rgb, RgbImage};
use openasset_core::service::{Host, Wait};
use openasset_core::similar;
use serde_json::{json, Value};
use std::io::Cursor;

fn call(h: &Host, cmd: &str, args: Value) -> Value {
    h.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
}

fn scene(seed: u32) -> RgbImage {
    let mut img = RgbImage::from_pixel(480, 320, Rgb([210, 215, 225]));
    let mut s = seed.wrapping_mul(2_654_435_761) | 1;
    let mut next = |n: u32| {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s % n
    };
    for _ in 0..7 {
        let (x, y, w, h) = (next(400), next(260), 60 + next(160), 50 + next(120));
        let c = Rgb([next(256) as u8, next(256) as u8, next(256) as u8]);
        for yy in y..(y + h).min(320) {
            for xx in x..(x + w).min(480) {
                img.put_pixel(xx, yy, c);
            }
        }
    }
    img
}

fn jpeg(img: &RgbImage, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(img)
        .unwrap();
    out
}

fn host(files: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, Host) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("lib");
    for (n, b) in files {
        write(&root.join(n), b);
    }
    let h = Host::new(d.path().join("data"), Wait::Foreground);
    call(
        &h,
        "add_library",
        json!({ "path": root.display().to_string() }),
    );
    let p = call(&h, "scan_start", json!({}));
    assert_eq!(p["progress"]["state"], "done");
    (d, h)
}

fn id(h: &Host, name: &str) -> i64 {
    call(h, "search", json!({ "query": { "limit": 1000 } }))["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == name)
        .unwrap()["id"]
        .as_i64()
        .unwrap()
}

fn names(v: &Value) -> Vec<String> {
    let mut n: Vec<String> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap().to_string())
        .collect();
    n.sort();
    n
}

#[test]
fn resized_recompressed_and_slightly_changed_versions_are_grouped() {
    let a = scene(1);
    let small = imageops::resize(&a, 200, 133, imageops::FilterType::Lanczos3);
    let mut marked = a.clone();
    for y in 290..306 {
        for x in 380..470 {
            marked.put_pixel(x, y, Rgb([255, 255, 0]));
        }
    }
    let png = encode(&a, ImageFormat::Png);
    let (_d, h) = host(&[
        ("a.png", png.clone()),
        ("a copy.png", png),
        ("a-small.png", encode(&small, ImageFormat::Png)),
        ("a-q35.jpg", jpeg(&a, 35)),
        ("a.webp", encode(&a, ImageFormat::WebP)),
        ("a-marked.png", encode(&marked, ImageFormat::Png)),
        ("b.png", encode(&scene(2), ImageFormat::Png)),
        ("c.png", encode(&scene(3), ImageFormat::Png)),
        ("d.png", encode(&scene(4), ImageFormat::Png)),
        ("d-only.jpg", jpeg(&scene(4), 80)),
    ]);
    for level in ["strict", "normal", "loose"] {
        let r = call(&h, "similar_groups", json!({ "level": level }));
        assert_eq!(r["total"], 2, "{level}");
        assert_eq!(r["groups"][0]["count"], 5, "exact copies count once");
        let n = names(&r["groups"][0]["items"]);
        assert!(n.iter().all(|n| n.starts_with('a')), "{n:?}");
        assert_eq!(names(&r["groups"][1]["items"]), vec!["d-only.jpg", "d.png"]);
        let one = call(
            &h,
            "similar_to",
            json!({ "id": id(&h, "a-small.png"), "level": level }),
        );
        assert_eq!((&one["state"], &one["total"]), (&json!("ok"), &json!(4)));
        assert!(names(&one["items"])
            .iter()
            .all(|n| n.starts_with('a') && n != "a-small.png"));
    }
    let none = call(
        &h,
        "similar_to",
        json!({ "id": id(&h, "b.png"), "level": "loose" }),
    );
    assert_eq!(none["total"], 0);
    assert_eq!(call(&h, "duplicates", json!({}))[0]["count"], 2);
    assert_eq!(
        h.run("similar_groups", &json!({ "level": "x" }))
            .unwrap_err()
            .code,
        "invalid"
    );
}

#[test]
fn plain_images_do_not_match_each_other() {
    let solid = |c: [u8; 3], w, h| RgbImage::from_pixel(w, h, Rgb(c));
    let (_d, h) = host(&[
        (
            "red.png",
            encode(&solid([200, 20, 20], 64, 64), ImageFormat::Png),
        ),
        (
            "red2.png",
            encode(&solid([200, 21, 20], 128, 128), ImageFormat::Png),
        ),
        ("red.jpg", jpeg(&solid([200, 20, 20], 64, 64), 50)),
        (
            "blue.png",
            encode(&solid([20, 20, 200], 64, 64), ImageFormat::Png),
        ),
        (
            "white.png",
            encode(&solid([255, 255, 255], 64, 64), ImageFormat::Png),
        ),
        (
            "dot.png",
            encode(&solid([255, 255, 255], 1, 1), ImageFormat::Png),
        ),
    ]);
    assert_eq!(
        call(&h, "similar_groups", json!({ "level": "loose" }))["total"],
        0
    );
    let r = call(
        &h,
        "similar_to",
        json!({ "id": id(&h, "red.png"), "level": "loose" }),
    );
    assert_eq!((&r["state"], &r["total"]), (&json!("plain"), &json!(0)));
}

#[test]
fn undecodable_and_huge_images_are_noted_once() {
    let mut cut = encode(&gradient(200, 150, 3), ImageFormat::Png);
    cut.truncate(2000);
    let mut huge = Vec::new();
    huge.extend_from_slice(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR");
    let ihdr = [
        &60_000u32.to_be_bytes()[..],
        &60_000u32.to_be_bytes()[..],
        &[8, 2, 0, 0, 0],
    ]
    .concat();
    huge.extend_from_slice(&ihdr);
    let mut crc = !0u32;
    for b in b"IHDR".iter().chain(&ihdr) {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    huge.extend_from_slice(&(!crc).to_be_bytes());
    huge.extend_from_slice(b"\x00\x00\x00\x04IDAT\x00\x00\x00\x00\x00\x00\x00\x00");
    let (_d, h) = host(&[("cut.png", cut), ("huge.png", huge)]);
    for n in ["cut.png", "huge.png"] {
        let r = call(&h, "similar_to", json!({ "id": id(&h, n) }));
        assert_eq!(r["state"], "failed", "{n} {r}");
    }
    let s = call(&h, "scan_start", json!({}));
    assert_eq!(s["last"][0]["hashed_bytes"], 0, "not decoded again");
}

#[test]
fn colours_are_stored_searched_and_removed_with_the_asset() {
    let two = |a: [u8; 3], b: [u8; 3]| {
        encode(
            &RgbImage::from_fn(100, 50, |x, _| Rgb(if x < 70 { a } else { b })),
            ImageFormat::Png,
        )
    };
    let (d, h) = host(&[
        ("sea.png", two([30, 80, 210], [250, 250, 250])),
        ("leaf.png", two([40, 150, 50], [20, 60, 200])),
        ("fire.png", two([220, 30, 20], [250, 150, 20])),
    ]);
    let find = |q: Value| names(&call(&h, "search", json!({ "query": q }))["items"]);
    assert_eq!(
        find(json!({ "q": "color:blue" })),
        vec!["leaf.png", "sea.png"]
    );
    assert_eq!(find(json!({ "q": "farbe:blau sea" })), vec!["sea.png"]);
    assert_eq!(find(json!({ "color": "green" })), vec!["leaf.png"]);
    assert_eq!(find(json!({ "q": "colour:RED" })), vec!["fire.png"]);
    assert!(find(json!({ "q": "color:nothing" })).is_empty());
    let a = call(&h, "asset", json!({ "id": id(&h, "sea.png") }));
    assert_eq!(a["colors"][0]["hex"], "#1E50D2");
    assert_eq!(a["colors"][0]["name"], "blue");
    assert!((a["colors"][0]["share"].as_f64().unwrap() - 0.7).abs() < 0.02);
    std::fs::remove_file(d.path().join("lib").join("fire.png")).unwrap();
    call(&h, "scan_start", json!({}));
    call(&h, "remove_missing", json!({}));
    let c = openasset_core::db::open(&d.path().join("data").join("openasset.db")).unwrap();
    assert_eq!(similar::known(&c).unwrap().len(), 2);
}

#[test]
fn transparent_and_sixteen_bit_images_are_compared() {
    let a = scene(5);
    let wide = DynamicImage::ImageRgb8(a.clone()).to_rgb16();
    let mut out = Vec::new();
    DynamicImage::ImageRgb16(wide)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .unwrap();
    let mut clear = DynamicImage::ImageRgb8(a.clone()).to_rgba8();
    for p in clear.pixels_mut().filter(|p| p.0 == [210, 215, 225, 255]) {
        p.0 = [0, 0, 0, 0];
    }
    let mut see = Vec::new();
    DynamicImage::ImageRgba8(clear)
        .write_to(&mut Cursor::new(&mut see), ImageFormat::Png)
        .unwrap();
    let (_d, h) = host(&[
        ("8.png", encode(&a, ImageFormat::Png)),
        ("16.png", out),
        ("clear.png", see),
    ]);
    let r = call(
        &h,
        "similar_to",
        json!({ "id": id(&h, "8.png"), "level": "loose" }),
    );
    assert_eq!(names(&r["items"]), vec!["16.png", "clear.png"]);
}
