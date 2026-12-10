use std::path::{Path, PathBuf};

use openocr_core::pages::{load, probe, read_source, Kind};
use openocr_core::prep::{binarize, measure_skew};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn page(file: &str, i: usize) -> openocr_core::pages::Page {
    let (k, b) = read_source(&fixtures().join(file)).unwrap();
    load(k, &b, i).unwrap()
}

#[test]
fn every_fixture_is_probed_with_its_pages_and_resolution() {
    let cases: [(&str, Kind, usize, f32); 11] = [
        ("en-sans.png", Kind::Png, 1, 300.0),
        ("en-serif.png", Kind::Png, 1, 300.0),
        ("en-mono.png", Kind::Png, 1, 300.0),
        ("de-sans.png", Kind::Png, 1, 300.0),
        ("en-rot90.png", Kind::Png, 1, 300.0),
        ("en-skew3.png", Kind::Png, 1, 300.0),
        ("de-scan.jpg", Kind::Jpeg, 1, 200.0),
        ("en-noisy.png", Kind::Png, 1, 200.0),
        ("multi.tif", Kind::Tiff, 2, 300.0),
        ("scan.pdf", Kind::Pdf, 2, 200.0),
        ("en-g4.pdf", Kind::Pdf, 1, 300.0),
    ];
    for (file, kind, pages, dpi) in cases {
        let (k, b) = read_source(&fixtures().join(file)).unwrap();
        assert_eq!(k, kind, "{file}");
        let info = probe(k, &b).unwrap();
        assert_eq!(info.pages.len(), pages, "{file}");
        let d = info.pages[0].dpi.unwrap_or(0.0);
        assert!((d - dpi).abs() < 1.0, "{file}: dpi {d}");
        assert!(info.pages.iter().all(|p| p.unsupported.is_none()), "{file}");
        for (i, pi) in info.pages.iter().enumerate() {
            let p = load(k, &b, i).unwrap();
            assert_eq!(
                (p.image.width(), p.image.height()),
                (pi.width, pi.height),
                "{file} page {i}"
            );
        }
    }
}

#[test]
fn skew_is_measured_on_the_generated_scans() {
    for (file, angle) in [
        ("en-skew3.png", 3.0),
        ("de-scan.jpg", 1.5),
        ("en-sans.png", 0.0),
        ("en-serif.png", 0.0),
    ] {
        let g = page(file, 0).image.to_luma8();
        let s = measure_skew(&g, 15.0).unwrap_or(0.0);
        eprintln!("{file}: measured {s:.2} degrees, generated with {angle:.2}");
        assert!((s - angle).abs() <= 0.2, "{file}: {s} vs {angle}");
    }
}

#[test]
fn group4_pdf_decodes_with_black_text_on_white() {
    let g4 = binarize(&page("en-g4.pdf", 0).image.to_luma8()).0;
    let png = binarize(&page("en-sans.png", 0).image.to_luma8()).0;
    assert_eq!(g4.dimensions(), png.dimensions());
    let black = |i: &image::GrayImage| {
        i.pixels().filter(|p| p.0[0] < 128).count() as f64 / (i.width() * i.height()) as f64
    };
    let (a, b) = (black(&g4), black(&png));
    assert!(a > 0.01 && a < 0.2, "g4 black share {a}");
    assert!((a - b).abs() < 0.01, "g4 {a} vs png {b}");
    let same = g4
        .pixels()
        .zip(png.pixels())
        .filter(|(x, y)| (x.0[0] < 128) == (y.0[0] < 128))
        .count() as f64
        / (g4.width() * g4.height()) as f64;
    assert!(same > 0.99, "pixel agreement {same}");
}

#[test]
fn the_pdf_pages_keep_their_image_encoding_distinct() {
    let jpeg = page("scan.pdf", 0);
    let flate = page("scan.pdf", 1);
    assert_eq!((jpeg.image.width(), jpeg.image.height()), (1408, 374));
    assert!(flate.image.width() > 2000);
    assert!(jpeg.dpi.is_some() && flate.dpi.is_some());
}
