mod common;

use common::*;
use openparts_core::{catalog, code128, labels, service};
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
        let svg = labels::svg(&a, s, None).unwrap();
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

fn read_gray(png_bytes: &[u8]) -> (usize, usize, Vec<u8>) {
    let dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Grayscale);
    (info.width as usize, info.height as usize, buf)
}

fn decode_code128(png_bytes: &[u8]) -> String {
    let (w, h, buf) = read_gray(png_bytes);
    let row = &buf[(h / 2) * w..(h / 2 + 1) * w];
    let mut runs: Vec<(bool, usize)> = vec![];
    for p in row {
        let dark = *p < 128;
        match runs.last_mut() {
            Some((d, n)) if *d == dark => *n += 1,
            _ => runs.push((dark, 1)),
        }
    }
    assert!(!runs.first().unwrap().0 && !runs.last().unwrap().0);
    let quiet = (runs[0].1, runs.last().unwrap().1);
    let bars: Vec<usize> = runs[1..runs.len() - 1].iter().map(|r| r.1).collect();
    assert_eq!(bars.len() % 6, 1, "6 elements per symbol plus 7 for stop");
    let x = bars[..6].iter().sum::<usize>() as f64 / 11.0;
    assert!(
        quiet.0 as f64 >= 10.0 * x && quiet.1 as f64 >= 10.0 * x,
        "quiet zones"
    );
    let widths = |s: &[usize]| -> String {
        s.iter()
            .map(|n| char::from(b'0' + (*n as f64 / x).round() as u8))
            .collect()
    };
    let lookup = |p: &str| -> u32 {
        code128::WIDTHS
            .iter()
            .position(|q| *q == p)
            .unwrap_or_else(|| panic!("unknown symbol {p}")) as u32
    };
    let syms: Vec<u32> = bars[..bars.len() - 7]
        .chunks(6)
        .map(|c| lookup(&widths(c)))
        .collect();
    assert_eq!(widths(&bars[bars.len() - 7..]), "2331112", "stop");
    let start = syms[0];
    assert!(start == 104 || start == 105, "start B or C");
    let data = &syms[1..syms.len() - 1];
    let sum: u32 = start
        + data
            .iter()
            .enumerate()
            .map(|(i, v)| (i as u32 + 1) * v)
            .sum::<u32>();
    assert_eq!(sum % 103, *syms.last().unwrap(), "check symbol");
    if start == 105 {
        data.iter().map(|v| format!("{v:02}")).collect()
    } else {
        data.iter().map(|v| char::from((v + 32) as u8)).collect()
    }
}

#[test]
fn even_digit_numbers_use_set_c_and_decode_back() {
    let mut f = fx();
    let a = catalog::save_article(
        &mut f.c,
        &json!({ "number": "00123456", "name": "Numeric" }),
    )
    .unwrap();
    let code = code128::encode(&labels::payload(&a)).unwrap();
    assert_eq!((code.set, code.modules.len()), ('C', 79));
    assert_eq!(
        decode_code128(&labels::code128_png(&code, 2).unwrap()),
        "00123456"
    );
    let odd = code128::encode("1234567").unwrap();
    assert_eq!(odd.set, 'B');
    assert_eq!(
        decode_code128(&labels::code128_png(&odd, 2).unwrap()),
        "1234567"
    );
}

#[test]
fn code128_png_decodes_to_the_article_number() {
    let mut f = fx();
    let a =
        catalog::save_article(&mut f.c, &json!({ "number": "B-1002/x", "name": "Bolt" })).unwrap();
    let code = code128::encode(&labels::payload(&a)).unwrap();
    for px in [1, 2, 3, 5] {
        assert_eq!(
            decode_code128(&labels::code128_png(&code, px).unwrap()),
            "B-1002/x"
        );
    }
    let out = f.dir.path().join("labels");
    std::fs::create_dir(&out).unwrap();
    let v = service::run(
        &f.data(),
        "save_label",
        &json!({ "id": a.id, "dir": out, "format": "code128_png" }),
    )
    .unwrap();
    let p = v["path"].as_str().unwrap();
    assert!(p.ends_with("label-B-1002_x-code128.png"), "{p}");
    assert_eq!(decode_code128(&std::fs::read(p).unwrap()), "B-1002/x");
    let (w, h, _) = read_gray(&std::fs::read(p).unwrap());
    assert_eq!((w, h), ((code.modules.len() + 20) * 3, 120));
}

#[test]
fn svg_label_with_code128_bars() {
    let mut f = fx();
    let a = catalog::save_article(
        &mut f.c,
        &json!({ "number": "P-2001", "name": "Hex bolt M8", "location_id": f.shelf, "bin": "B-12" }),
    )
    .unwrap();
    let code = code128::encode("P-2001").unwrap();
    let dark_runs = code
        .modules
        .iter()
        .zip(std::iter::once(&false).chain(code.modules.iter()))
        .filter(|(m, prev)| **m && !**prev)
        .count();
    assert_eq!(dark_runs, 3 * 9 + 1);
    for s in labels::SIZES {
        let plain = labels::svg(&a, s, None).unwrap();
        let svg = labels::svg(&a, s, Some(&code)).unwrap();
        assert_eq!(plain.split("<g transform=").count(), 2);
        let g = svg.split("<g transform=").nth(2).unwrap();
        let d = g.split("d=\"").nth(1).unwrap().split('"').next().unwrap();
        assert_eq!(d.matches('z').count(), dark_runs, "{}", s.id);
        assert!(svg.contains("P-2001") && svg.contains("SHELF-A / B-12"));
        let m = labels::module_mm(s, &code);
        assert!(m >= code128::MIN_MODULE_MM, "{} {m}", s.id);
    }
    let v = service::run(
        &f.data(),
        "label",
        &json!({ "id": a.id, "size": "50x25", "code": "qr_code128" }),
    )
    .unwrap();
    assert_eq!(v["code"], "qr_code128");
    assert_eq!(v["code128"]["check"], 66);
    assert_eq!(v["code128"]["modules"], 101);
    assert_eq!(v["code128"]["narrow"], false);
    assert!(v["code128"]["png"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));
    assert!(v["code128_error"].is_null());
    let q = service::run(&f.data(), "label", &json!({ "id": a.id })).unwrap();
    assert_eq!(q["code"], "qr");
    assert!(q["code128"].is_null() && q["code128_error"].is_null());
    assert_eq!(
        service::run(&f.data(), "label", &json!({ "id": a.id, "code": "ean13" }))
            .unwrap_err()
            .code,
        "invalid"
    );
}

#[test]
fn code128_is_unavailable_for_non_ascii_numbers() {
    let mut f = fx();
    let a = catalog::save_article(
        &mut f.c,
        &json!({ "number": "ÖL-5W40/1L", "name": "Motor oil" }),
    )
    .unwrap();
    let v = service::run(
        &f.data(),
        "label",
        &json!({ "id": a.id, "code": "qr_code128" }),
    )
    .unwrap();
    assert!(v["code128"].is_null());
    assert_eq!(v["code128_error"]["code"], "code128");
    assert_eq!(v["code128_error"]["params"]["char"], "Ö");
    assert_eq!(
        v["svg"],
        labels::svg(&a, labels::size("62x29").unwrap(), None).unwrap()
    );
    let out = f.dir.path().join("labels");
    std::fs::create_dir(&out).unwrap();
    for (format, code) in [("code128_png", "qr"), ("svg", "qr_code128")] {
        let e = service::run(
            &f.data(),
            "save_label",
            &json!({ "id": a.id, "dir": out, "format": format, "code": code }),
        )
        .unwrap_err();
        assert_eq!(e.code, "code128");
    }
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
}
