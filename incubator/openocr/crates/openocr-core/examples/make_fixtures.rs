use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use image::codecs::jpeg::{JpegEncoder, PixelDensity, PixelDensityUnit};
use image::{DynamicImage, GrayImage, Luma};
use imageproc::drawing::draw_text_mut;
use openocr_core::prep;
use pdf_writer::{Content, Filter, Name, Pdf, Rect, Ref};
use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};

const EN: &str = "Invoice 2026-0412 for the repair of the north gate. The work was finished on 3 March 2026 after two days of rain. Materials: 14 hinges, 2.5 m of steel bar and one lock. Total amount: 1,284.50 EUR including tax. Please pay within 30 days to the account given below. Questions about this invoice can be sent by letter or by phone between 8 and 17 o'clock.";
const DE: &str = "Protokoll der Sitzung vom 12. Mai 2026. Anwesend waren fünf Mitglieder des Vorstands. Die Kasse weist einen Bestand von 3420.75 Franken aus. Für die Reparatur der Brücke über den Bach werden Offerten eingeholt. Größere Ausgaben müssen künftig schriftlich begründet werden. Die nächste Sitzung findet am Donnerstag um 19.30 Uhr im Gemeindesaal statt.";

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32) / (u32::MAX >> 1) as f32
    }
}

fn wrap(font: &FontVec, px: f32, text: &str, width: f32) -> Vec<String> {
    let sf = font.as_scaled(PxScale::from(px));
    let measure = |s: &str| {
        s.chars()
            .map(|c| sf.h_advance(font.glyph_id(c)))
            .sum::<f32>()
    };
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in text.split_whitespace() {
        let cand = if cur.is_empty() {
            w.to_string()
        } else {
            format!("{cur} {w}")
        };
        if measure(&cand) > width && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = w.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

fn render(font: &FontVec, text: &str, dpi: f32, pt: f32, width_px: u32) -> (GrayImage, String) {
    let px = pt * dpi / 72.0;
    let margin = (dpi * 0.4) as u32;
    let lines = wrap(font, px, text, (width_px - 2 * margin) as f32);
    let lh = px * 1.45;
    let height = (2 * margin) as f32 + lh * lines.len() as f32;
    let mut img = GrayImage::from_pixel(width_px, height.ceil() as u32, Luma([255]));
    for (i, l) in lines.iter().enumerate() {
        draw_text_mut(
            &mut img,
            Luma([20]),
            margin as i32,
            (margin as f32 + i as f32 * lh) as i32,
            PxScale::from(px),
            font,
            l,
        );
    }
    (img, lines.join("\n"))
}

fn crc_chunk(ty: &[u8], data: &[u8]) -> Vec<u8> {
    let mut c = flate2::Crc::new();
    c.update(ty);
    c.update(data);
    let mut v = (data.len() as u32).to_be_bytes().to_vec();
    v.extend_from_slice(ty);
    v.extend_from_slice(data);
    v.extend_from_slice(&c.sum().to_be_bytes());
    v
}

fn save_png(img: &GrayImage, dpi: f32, path: &Path) {
    let mut b = Vec::new();
    DynamicImage::ImageLuma8(img.clone())
        .write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png)
        .unwrap();
    let ppm = (dpi / 0.0254).round() as u32;
    let mut d = ppm.to_be_bytes().to_vec();
    d.extend_from_slice(&ppm.to_be_bytes());
    d.push(1);
    let mut out = b[..33].to_vec();
    out.extend(crc_chunk(b"pHYs", &d));
    out.extend_from_slice(&b[33..]);
    std::fs::write(path, out).unwrap();
}

fn jpeg(img: &GrayImage, dpi: u16, q: u8) -> Vec<u8> {
    let mut b = Vec::new();
    let mut e = JpegEncoder::new_with_quality(&mut b, q);
    e.set_pixel_density(PixelDensity {
        density: (dpi, dpi),
        unit: PixelDensityUnit::Inches,
    });
    img.write_with_encoder(e).unwrap();
    b
}

fn scanned(img: &GrayImage, seed: u64, skew_ccw: f64) -> GrayImage {
    let mut rng = Lcg(seed);
    let blurred = imageproc::filter::gaussian_blur_f32(img, 0.9);
    let (w, h) = blurred.dimensions();
    let paper = GrayImage::from_fn(w, h, |x, y| {
        let base = 238.0 - 18.0 * (x as f32 / w as f32) - 10.0 * (y as f32 / h as f32);
        let v = blurred.get_pixel(x, y).0[0] as f32 / 255.0;
        let n = (rng.next() - 0.5) * 34.0;
        Luma([(base * v + 12.0 * (1.0 - v) + n).clamp(0.0, 255.0) as u8])
    });
    let (rot, _) = prep::rotate_cw(&DynamicImage::ImageLuma8(paper), -skew_ccw);
    let g = rot.to_luma8();
    let (rw, rh) = g.dimensions();
    let mut rng = Lcg(seed ^ 0x5eed);
    GrayImage::from_fn(rw, rh, |x, y| {
        let p = g.get_pixel(x, y).0[0];
        let r = rng.next();
        Luma([if p == 255 { 226 + (r * 20.0) as u8 } else { p }])
    })
}

fn salt_pepper(img: &GrayImage, seed: u64, amount: f32) -> GrayImage {
    let mut rng = Lcg(seed);
    GrayImage::from_fn(img.width(), img.height(), |x, y| {
        let r = rng.next();
        if r < amount / 2.0 {
            Luma([0])
        } else if r < amount {
            Luma([255])
        } else {
            *img.get_pixel(x, y)
        }
    })
}

fn pdf_with_images(pages: &[(Vec<u8>, u32, u32, bool, f32)], path: &Path) {
    let mut pdf = Pdf::new();
    let (catalog, tree) = (Ref::new(1), Ref::new(2));
    let ids: Vec<(Ref, Ref, Ref)> = (0..pages.len())
        .map(|i| {
            (
                Ref::new(3 + 3 * i as i32),
                Ref::new(4 + 3 * i as i32),
                Ref::new(5 + 3 * i as i32),
            )
        })
        .collect();
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(ids.iter().map(|x| x.0))
        .count(ids.len() as i32);
    for ((data, w, h, is_jpeg, dpi), (pid, iid, cid)) in pages.iter().zip(&ids) {
        let (pw, ph) = (*w as f32 * 72.0 / dpi, *h as f32 * 72.0 / dpi);
        {
            let mut x = pdf.image_xobject(*iid, data);
            x.filter(if *is_jpeg {
                Filter::DctDecode
            } else {
                Filter::FlateDecode
            });
            x.width(*w as i32);
            x.height(*h as i32);
            x.color_space().device_gray();
            x.bits_per_component(8);
        }
        let mut c = Content::new();
        c.save_state();
        c.transform([pw, 0.0, 0.0, ph, 0.0, 0.0]);
        c.x_object(Name(b"Im0"));
        c.restore_state();
        pdf.stream(*cid, &c.finish());
        let mut p = pdf.page(*pid);
        p.media_box(Rect::new(0.0, 0.0, pw, ph))
            .parent(tree)
            .contents(*cid);
        p.resources().x_objects().pair(Name(b"Im0"), *iid);
    }
    std::fs::write(path, pdf.finish()).unwrap();
}

fn deflate(b: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    e.write_all(b).unwrap();
    e.finish().unwrap()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let fonts = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu".into()),
    );
    let out = PathBuf::from(
        args.next()
            .unwrap_or_else(|| "crates/openocr-core/tests/fixtures".into()),
    );
    std::fs::create_dir_all(&out).unwrap();
    let load = |f: &str| FontVec::try_from_vec(std::fs::read(fonts.join(f)).unwrap()).unwrap();
    let sans = load("DejaVuSans.ttf");
    let serif = load("DejaVuSerif.ttf");
    let mono = load("DejaVuSansMono.ttf");
    let mut manifest = Vec::new();
    let gt = |name: &str, text: &str| {
        std::fs::write(out.join(format!("{name}.gt.txt")), format!("{text}\n")).unwrap();
        format!("{name}.gt.txt")
    };

    let (en_sans, en_sans_t) = render(&sans, EN, 300.0, 11.0, 2100);
    save_png(&en_sans, 300.0, &out.join("en-sans.png"));
    let g = gt("en-sans", &en_sans_t);
    manifest.push(json!({ "file": "en-sans.png", "pages": [g], "langs": ["eng"], "what": "DejaVu Sans 11 pt, 300 dpi, clean" }));

    let (en_serif, en_serif_t) = render(&serif, EN, 300.0, 11.0, 2100);
    save_png(&en_serif, 300.0, &out.join("en-serif.png"));
    let g = gt("en-serif", &en_serif_t);
    manifest.push(json!({ "file": "en-serif.png", "pages": [g], "langs": ["eng"], "what": "DejaVu Serif 11 pt, 300 dpi, clean" }));

    let (en_mono, en_mono_t) = render(&mono, EN, 300.0, 10.0, 2100);
    save_png(&en_mono, 300.0, &out.join("en-mono.png"));
    let g = gt("en-mono", &en_mono_t);
    manifest.push(json!({ "file": "en-mono.png", "pages": [g], "langs": ["eng"], "what": "DejaVu Sans Mono 10 pt, 300 dpi, clean" }));

    let (de_sans, de_sans_t) = render(&sans, DE, 300.0, 11.0, 2100);
    save_png(&de_sans, 300.0, &out.join("de-sans.png"));
    let g = gt("de-sans", &de_sans_t);
    manifest.push(json!({ "file": "de-sans.png", "pages": [g], "langs": ["deu"], "what": "German, DejaVu Sans 11 pt, 300 dpi, clean" }));

    let rot90 = DynamicImage::ImageLuma8(en_sans.clone())
        .rotate90()
        .to_luma8();
    save_png(&rot90, 300.0, &out.join("en-rot90.png"));
    manifest.push(json!({ "file": "en-rot90.png", "pages": ["en-sans.gt.txt"], "langs": ["eng"], "what": "en-sans turned 90 degrees clockwise (needs orientation detection)", "rotation": 90 }));

    let (skew, _) = prep::rotate_cw(&DynamicImage::ImageLuma8(en_serif.clone()), -3.0);
    save_png(&skew.to_luma8(), 300.0, &out.join("en-skew3.png"));
    manifest.push(json!({ "file": "en-skew3.png", "pages": ["en-serif.gt.txt"], "langs": ["eng"], "what": "en-serif rotated 3 degrees counter-clockwise", "skew": 3.0 }));

    let de_scan_full = scanned(&de_sans, 7, 1.5);
    let de_scan = image::imageops::resize(
        &de_scan_full,
        de_scan_full.width() * 2 / 3,
        de_scan_full.height() * 2 / 3,
        image::imageops::FilterType::Triangle,
    );
    let de_scan_jpg = jpeg(&de_scan, 200, 60);
    std::fs::write(out.join("de-scan.jpg"), &de_scan_jpg).unwrap();
    manifest.push(json!({ "file": "de-scan.jpg", "pages": ["de-sans.gt.txt"], "langs": ["deu"], "what": "scanned look: blur, grey uneven paper, noise, 1.5 degrees skew, 200 dpi, JPEG quality 60", "skew": 1.5 }));

    let (small, small_t) = render(&sans, EN, 200.0, 9.0, 1400);
    let noisy = salt_pepper(&small, 11, 0.012);
    save_png(&noisy, 200.0, &out.join("en-noisy.png"));
    let g = gt("en-noisy", &small_t);
    manifest.push(json!({ "file": "en-noisy.png", "pages": [g], "langs": ["eng"], "what": "DejaVu Sans 9 pt, 200 dpi, 1.2 % salt and pepper noise" }));

    {
        use tiff::encoder::{
            colortype, compression::DeflateLevel, Compression, Rational, TiffEncoder,
        };
        use tiff::tags::ResolutionUnit;
        let f = std::fs::File::create(out.join("multi.tif")).unwrap();
        let mut enc = TiffEncoder::new(f)
            .unwrap()
            .with_compression(Compression::Deflate(DeflateLevel::Best));
        for img in [&en_sans, &de_sans] {
            let mut im = enc
                .new_image::<colortype::Gray8>(img.width(), img.height())
                .unwrap();
            im.resolution(ResolutionUnit::Inch, Rational { n: 300, d: 1 });
            im.write_data(img.as_raw()).unwrap();
        }
    }
    manifest.push(json!({ "file": "multi.tif", "pages": ["en-sans.gt.txt", "de-sans.gt.txt"], "langs": ["eng", "deu"], "what": "two-page TIFF (Deflate), en-sans and de-sans, 300 dpi" }));

    pdf_with_images(
        &[
            (
                de_scan_jpg.clone(),
                de_scan.width(),
                de_scan.height(),
                true,
                200.0,
            ),
            (
                deflate(en_serif.as_raw()),
                en_serif.width(),
                en_serif.height(),
                false,
                300.0,
            ),
        ],
        &out.join("scan.pdf"),
    );
    manifest.push(json!({ "file": "scan.pdf", "pages": ["de-sans.gt.txt", "en-serif.gt.txt"], "langs": ["eng", "deu"], "what": "two-page image PDF: page 1 JPEG (DCTDecode, de-scan), page 2 Flate greyscale (en-serif)" }));

    if out.join("en-g4.pdf").exists() {
        manifest.push(json!({ "file": "en-g4.pdf", "pages": ["en-sans.gt.txt"], "langs": ["eng"], "what": "CCITT Group 4 PDF made from en-sans.png by ImageMagick 6.9.12: convert en-sans.png -threshold 50% -density 300 -units PixelsPerInch -compress Group4 en-g4.pdf" }));
    }
    std::fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&json!({ "generated_by": "cargo run -p openocr-core --example make_fixtures", "fixtures": manifest })).unwrap()).unwrap();
    println!("fixtures written to {}", out.display());
}
