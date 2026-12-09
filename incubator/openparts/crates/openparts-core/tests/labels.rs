mod common;

use common::*;
use openparts_core::{catalog, labels, service};
use serde_json::json;

fn decode(png_bytes: &[u8]) -> String {
    let dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Grayscale);
    let (w, h) = (info.width as usize, info.height as usize);
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| buf[y * w + x]);
    let grids = img.detect_grids();
    assert_eq!(grids.len(), 1);
    grids[0].decode().unwrap().1
}

#[test]
fn png_label_decodes_to_the_article_number() {
    let mut f = fx();
    let a = catalog::save_article(
        &mut f.c,
        &json!({ "number": "ÖL-5W40/1L", "name": "Motor oil" }),
    )
    .unwrap();
    for px in [3, 8, 12] {
        assert_eq!(
            decode(&labels::png(&labels::payload(&a), px).unwrap()),
            "ÖL-5W40/1L"
        );
    }
    let out = f.dir.path().join("labels");
    std::fs::create_dir(&out).unwrap();
    let v = service::run(
        &f.data(),
        "save_label",
        &json!({ "id": a.id, "dir": out, "format": "png" }),
    )
    .unwrap();
    let p = v["path"].as_str().unwrap();
    assert!(p.ends_with("label-_L-5W40_1L.png"), "{p}");
    assert_eq!(decode(&std::fs::read(p).unwrap()), "ÖL-5W40/1L");
    let v2 = service::run(
        &f.data(),
        "save_label",
        &json!({ "id": a.id, "dir": out, "format": "png" }),
    )
    .unwrap();
    assert!(
        v2["path"]
            .as_str()
            .unwrap()
            .ends_with("label-_L-5W40_1L-2.png"),
        "no overwrite"
    );
}

#[test]
fn svg_label_has_qr_and_escaped_text() {
    let mut f = fx();
    let a = catalog::save_article(
        &mut f.c,
        &json!({ "number": "R&D-<7>", "name": "Bearing \"6203\" 2RS & seal with a very long name that has to wrap", "location_id": f.shelf, "bin": "B-12" }),
    )
    .unwrap();
    for s in labels::SIZES {
        let svg = labels::svg(&a, s).unwrap();
        assert!(
            svg.starts_with(&format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm""#,
                s.w, s.h
            )),
            "{svg}"
        );
        assert!(
            svg.contains("R&amp;D-&lt;7&gt;")
                && svg.contains("Bearing &quot;6203&quot;")
                && svg.contains("SHELF-A / B-12"),
            "{svg}"
        );
        assert!(!svg.contains("<7>") && svg.ends_with("</svg>"));
        assert!(svg.matches("<text ").count() >= 3);
    }
    let v = service::run(&f.data(), "label", &json!({ "id": a.id, "size": "100x50" })).unwrap();
    assert!(v["png"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    assert_eq!(v["content"], "R&D-<7>");
    assert_eq!(
        service::run(&f.data(), "label", &json!({ "id": a.id, "size": "A4" }))
            .unwrap_err()
            .code,
        "invalid"
    );
}

#[test]
fn errors_are_structured_json_for_the_ui() {
    let f = fx();
    let e = service::dispatch(
        &f.data(),
        "move",
        &json!({ "kind": "issue", "article_id": f.a, "qty": 3, "from_location_id": f.shelf }),
    )
    .unwrap_err();
    let v: serde_json::Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["code"], "insufficient_stock");
    assert_eq!(v["params"]["requested"], 3.0);
    assert!(v["message"]
        .as_str()
        .unwrap()
        .contains("not enough stock of P-1001 at SHELF-A"));
    let e = service::dispatch(&f.data(), "nope", &json!({})).unwrap_err();
    assert!(e.contains("unknown_command"));
}
