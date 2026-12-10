mod common;

use common::*;
use openasset_core::db;
use openasset_core::service::{Host, Wait};
use openasset_core::thumbs::{self, Cache};
use serde_json::json;

fn indexed(n: usize) -> (tempfile::TempDir, Host, Vec<db::Asset>) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("lib");
    for i in 0..n {
        let img = image::RgbImage::from_fn(300, 300, |x, y| {
            image::Rgb([
                (x * 7 + i as u32 * 13) as u8,
                (y * 3 + i as u32) as u8,
                ((x * y) as u8).wrapping_add(i as u8),
            ])
        });
        write(
            &root.join(format!("img{i:02}.png")),
            &encode(&img, image::ImageFormat::Png),
        );
    }
    write(&root.join("broken.png"), b"\x89PNG\r\n\x1a\nnot really");
    let h = Host::new(d.path().join("data"), Wait::Foreground);
    h.run(
        "add_library",
        &json!({ "path": root.display().to_string() }),
    )
    .unwrap();
    h.run("scan_start", &json!({})).unwrap();
    let c = db::open(&d.path().join("data/openasset.db")).unwrap();
    let all = db::search(
        &c,
        &db::Query {
            limit: Some(100),
            ..Default::default()
        },
    )
    .unwrap()
    .items;
    (d, h, all)
}

#[test]
fn lru_eviction_keeps_cache_under_limit() {
    let (d, _h, all) = indexed(6);
    let c = db::open(&d.path().join("data/openasset.db")).unwrap();
    let imgs: Vec<&db::Asset> = all.iter().filter(|a| a.name.starts_with("img")).collect();
    let probe = Cache {
        dir: d.path().join("probe"),
        limit: u64::MAX,
        log_dir: d.path().to_path_buf(),
    };
    let one = probe.get(&c, imgs[0]).unwrap().png.len() as u64;
    probe.clear(&c).unwrap();
    let cache = Cache {
        dir: d.path().join("thumbs"),
        limit: one * 3 + one / 2,
        log_dir: d.path().to_path_buf(),
    };
    for a in &imgs[..3] {
        assert!(!cache.get(&c, a).unwrap().cached);
    }
    assert!(cache.get(&c, imgs[0]).unwrap().cached);
    cache.get(&c, imgs[3]).unwrap();
    let st = cache.stats(&c).unwrap();
    assert_eq!(st.files, 3);
    assert!(
        st.bytes as u64 <= cache.limit,
        "{} > {}",
        st.bytes,
        cache.limit
    );
    assert!(
        cache.get(&c, imgs[0]).unwrap().cached,
        "recently used survives"
    );
    assert!(cache.get(&c, imgs[2]).unwrap().cached);
    assert!(
        !cache.get(&c, imgs[1]).unwrap().cached,
        "least recently used was evicted"
    );
    let files = std::fs::read_dir(&cache.dir)
        .unwrap()
        .flat_map(|d| std::fs::read_dir(d.unwrap().path()).unwrap())
        .count();
    assert_eq!(files, 3, "evicted thumbnails are deleted from disk");
    for a in &imgs {
        cache.get(&c, a).unwrap();
    }
    let st = cache.stats(&c).unwrap();
    assert!(st.bytes as u64 <= cache.limit);
    assert_eq!(st.files, 3);
}

#[test]
fn deleted_cache_file_is_regenerated() {
    let (d, _h, all) = indexed(1);
    let c = db::open(&d.path().join("data/openasset.db")).unwrap();
    let a = all.iter().find(|a| a.name == "img00.png").unwrap();
    let cache = Cache {
        dir: d.path().join("t"),
        limit: 1 << 30,
        log_dir: d.path().to_path_buf(),
    };
    let first = cache.get(&c, a).unwrap();
    for e in std::fs::read_dir(&cache.dir).unwrap() {
        std::fs::remove_dir_all(e.unwrap().path()).unwrap();
    }
    let again = cache.get(&c, a).unwrap();
    assert!(!again.cached);
    assert_eq!(first.png, again.png);
    let img = image::load_from_memory(&again.png).unwrap();
    assert_eq!((img.width(), img.height()), (256, 256));
}

#[test]
fn preview_failure_gives_placeholder_and_logged_reason() {
    let (d, h, all) = indexed(1);
    let broken = all.iter().find(|a| a.name == "broken.png").unwrap();
    let r = h.run("thumbs", &json!({ "ids": [broken.id] })).unwrap();
    let t = &r[broken.id.to_string()];
    let reason = t["error"].as_str().unwrap().to_string();
    assert!(!reason.is_empty());
    assert!(t["data"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    let log = std::fs::read_to_string(d.path().join("data/openasset.log")).unwrap();
    assert!(
        log.contains("preview failed") && log.contains("broken.png") && log.contains(&reason),
        "{log}"
    );
    let r2 = h.run("thumbs", &json!({ "ids": [broken.id] })).unwrap();
    assert_eq!(r2[broken.id.to_string()]["cached"], true);
    assert_eq!(
        std::fs::read_to_string(d.path().join("data/openasset.log"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    let det = h.run("asset", &json!({ "id": broken.id })).unwrap();
    assert_eq!(det["thumb_error"], reason);
    assert!(thumbs::placeholder().len() > 100);
    let s = h.run("cache_stats", &json!({})).unwrap();
    assert_eq!(s["errors"], 1);
    h.run("clear_cache", &json!({})).unwrap();
    assert_eq!(h.run("cache_stats", &json!({})).unwrap()["files"], 0);
}

#[test]
fn previews_for_ui() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(&d.path().join("lib"));
    let h = Host::new(d.path().join("data"), Wait::Foreground);
    h.run(
        "add_library",
        &json!({ "path": lib.root.display().to_string() }),
    )
    .unwrap();
    h.run("scan_start", &json!({})).unwrap();
    let items = h
        .run("search", &json!({ "query": { "limit": 100 } }))
        .unwrap()["items"]
        .clone();
    let id = |rel: &str| {
        items
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["rel"] == rel)
            .unwrap()["id"]
            .clone()
    };
    let p = h
        .run("preview", &json!({ "id": id("images/photo.png") }))
        .unwrap();
    assert!(p["data"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    let t = h
        .run("preview", &json!({ "id": id("images/scan.tiff") }))
        .unwrap();
    assert_eq!(t["converted"], true);
    assert!(t["data"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    let a = h
        .run("preview", &json!({ "id": id("audio/tone.flac") }))
        .unwrap();
    assert!(a["data"]
        .as_str()
        .unwrap()
        .starts_with("data:audio/flac;base64,"));
    let m = h
        .run("preview", &json!({ "id": id("models/ext/crate.gltf") }))
        .unwrap();
    use base64::Engine;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(m["base64"].as_str().unwrap())
        .unwrap();
    let j: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    assert!(j["buffers"][0]["uri"]
        .as_str()
        .unwrap()
        .starts_with("data:application/octet-stream;base64,"));
    assert_eq!(j["images"][0]["uri"], "crate_albedo.png");
    let e = h
        .run("preview", &json!({ "id": id("broken/garbage.png") }))
        .unwrap();
    assert!(e["data"].as_str().is_some());
    let e = h
        .run("preview", &json!({ "id": id("broken/truncated.png") }))
        .unwrap();
    assert!(e["data"].as_str().is_some());
}
