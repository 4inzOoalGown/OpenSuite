use image::{DynamicImage, GrayImage, ImageFormat, Luma, Rgba, RgbaImage};
use openvault_core::qr::{from_base64, read_totp, MAX_IMAGE};
use openvault_core::Error;
use std::io::Cursor;
use std::time::Instant;

const URI: &str =
    "otpauth://totp/Example%20Mail:anna?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Example%20Mail";

fn draw(img: &mut GrayImage, text: &str, x0: u32, y0: u32, scale: u32) {
    let code = qrcode::QrCode::new(text).unwrap();
    let w = code.width() as u32;
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark {
            let (x, y) = (i as u32 % w, i as u32 / w);
            for dy in 0..scale {
                for dx in 0..scale {
                    img.put_pixel(x0 + x * scale + dx, y0 + y * scale + dy, Luma([0]));
                }
            }
        }
    }
}

fn blank(w: u32, h: u32) -> GrayImage {
    GrayImage::from_pixel(w, h, Luma([255]))
}

fn single(text: &str) -> GrayImage {
    let mut img = blank(360, 360);
    draw(&mut img, text, 24, 24, 5);
    img
}

fn save(img: &DynamicImage, f: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, f).unwrap();
    out.into_inner()
}

fn png(img: GrayImage) -> Vec<u8> {
    save(&DynamicImage::ImageLuma8(img), ImageFormat::Png)
}

fn err(b: &[u8]) -> Error {
    match read_totp(b) {
        Ok(_) => panic!("accepted"),
        Err(e) => e,
    }
}

#[test]
fn reads_totp_from_png_and_jpeg_in_every_pixel_format() {
    let gray = DynamicImage::ImageLuma8(single(URI));
    for f in [ImageFormat::Png, ImageFormat::Jpeg] {
        let t = read_totp(&save(&gray, f)).unwrap();
        assert_eq!(
            (t.issuer.as_str(), t.account.as_str()),
            ("Example Mail", "anna")
        );
        assert!(t
            .to_uri()
            .contains("secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"));
    }
    let rgb = DynamicImage::ImageRgb8(gray.to_rgb8());
    read_totp(&save(&rgb, ImageFormat::Jpeg)).unwrap();
    for img in [
        rgb,
        DynamicImage::ImageRgba8(gray.to_rgba8()),
        DynamicImage::ImageLumaA8(gray.to_luma_alpha8()),
        DynamicImage::ImageLuma16(gray.to_luma16()),
        DynamicImage::ImageRgb16(gray.to_rgb16()),
        DynamicImage::ImageRgba16(gray.to_rgba16()),
    ] {
        read_totp(&save(&img, ImageFormat::Png))
            .unwrap_or_else(|e| panic!("{:?} {e}", img.color()));
    }
}

#[test]
fn reads_transparent_background_and_rotated_codes() {
    let g = single(URI);
    let clear = RgbaImage::from_fn(g.width(), g.height(), |x, y| {
        Rgba([0, 0, 0, 255 - g.get_pixel(x, y).0[0]])
    });
    read_totp(&save(&DynamicImage::ImageRgba8(clear), ImageFormat::Png)).unwrap();
    let turned = DynamicImage::ImageLuma8(g).rotate90();
    read_totp(&save(&turned, ImageFormat::Png)).unwrap();
}

#[test]
fn refuses_everything_that_is_not_one_totp_code() {
    for (text, code) in [
        (
            "otpauth-migration://offline?data=CjEKCkhlbGxvId6tvu8SGA",
            "qr_migration",
        ),
        ("OTPAUTH-MIGRATION://offline?data=CjEK", "qr_migration"),
        (
            "https://example.test/otpauth://totp/x?secret=GEZDGNBVGY3TQOJQ",
            "qr_not_totp",
        ),
        ("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", "qr_not_totp"),
        ("otpauth://other/x?secret=GEZDGNBVGY3TQOJQ", "qr_not_totp"),
        (
            "otpauth://hotp/x?secret=GEZDGNBVGY3TQOJQ&counter=1",
            "totp_invalid",
        ),
        ("otpauth://totp/x?secret=GEZDGNBV", "totp_invalid"),
    ] {
        let e = err(&png(single(text)));
        assert_eq!(e.code, code, "{text}");
        assert!(!e.to_json().contains("GEZDGNBV") && !e.to_json().contains("CjEK"));
    }
    let e = err(&png(single(
        "otpauth://hotp/x?secret=GEZDGNBVGY3TQOJQ&counter=1",
    )));
    assert_eq!(e.params["reason"], "hotp_not_supported");
    assert_eq!(err(&png(blank(200, 200))).code, "qr_none");
    let mut inverted = single(URI);
    image::imageops::invert(&mut inverted);
    assert_eq!(err(&png(inverted)).code, "qr_none");
}

#[test]
fn several_codes_are_refused_but_one_shown_twice_is_not() {
    let mut two = blank(800, 400);
    draw(&mut two, URI, 24, 24, 5);
    draw(
        &mut two,
        "otpauth://totp/B:b?secret=JBSWY3DPEHPK3PXP",
        430,
        24,
        5,
    );
    let e = err(&png(two));
    assert_eq!((e.code, e.params["n"].as_u64()), ("qr_several", Some(2)));
    let mut same = blank(800, 400);
    draw(&mut same, URI, 24, 24, 5);
    draw(&mut same, URI, 430, 24, 5);
    read_totp(&png(same)).unwrap();
}

#[test]
fn image_size_and_type_are_bounded() {
    assert_eq!(err(&png(blank(10_001, 1))).code, "image_dimensions");
    let e = err(&png(blank(6000, 5000)));
    assert_eq!(
        (e.code, e.params["mp"].as_u64()),
        ("image_dimensions", Some(24))
    );
    for b in [
        &b"GIF89a\x01\x00\x01\x00"[..],
        b"",
        b"<svg/>",
        b"RIFF\0\0\0\0WEBP",
    ] {
        assert_eq!(err(b).code, "image_format");
    }
    assert_eq!(err(b"\x89PNG\r\n\x1a\n").code, "image_unreadable");
    assert_eq!(err(b"\xff\xd8\xff\xe0").code, "image_unreadable");
    assert_eq!(from_base64("***").unwrap_err().code, "image_unreadable");
    let big = "A".repeat(MAX_IMAGE.div_ceil(3) * 4 + 4);
    assert_eq!(from_base64(&big).unwrap_err().code, "too_large");
}

#[test]
fn damaged_images_never_panic_out() {
    let whole = [
        png(single(URI)),
        save(&DynamicImage::ImageLuma8(single(URI)), ImageFormat::Jpeg),
    ];
    for b in &whole {
        for i in 0..60 {
            let _ = read_totp(&b[..b.len() * i / 60]);
            let mut c = b.clone();
            let at = (i * 7919) % c.len();
            c[at] ^= 1 << (i % 8);
            let _ = read_totp(&c);
        }
    }
}

#[test]
fn an_image_full_of_finder_patterns_stops_early() {
    let mut img = blank(3000, 3000);
    for y in (0..2990).step_by(9) {
        for x in (0..2990).step_by(9) {
            for (dx, dy) in (0..7).flat_map(|a| (0..7).map(move |b| (a, b))) {
                let ring = dx == 0 || dx == 6 || dy == 0 || dy == 6;
                if ring || ((2..5).contains(&dx) && (2..5).contains(&dy)) {
                    img.put_pixel(x + dx, y + dy, Luma([0]));
                }
            }
        }
    }
    let b = png(img);
    let t = Instant::now();
    assert_eq!(err(&b).code, "image_unreadable");
    assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
}
