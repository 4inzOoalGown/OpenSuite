use crate::ocr::OcrPage;
use crate::{Error, Result};
use image::codecs::jpeg::JpegEncoder;
use image::DynamicImage;
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, TextRenderingMode};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use std::collections::BTreeMap;
use std::io::Write;

const GLYPHLESS: &[u8] = include_bytes!("../assets/glyphless.ttf");

pub struct PdfPage<'a> {
    pub image: &'a DynamicImage,
    pub dpi: f32,
    pub ocr: &'a OcrPage,
    pub edits: &'a BTreeMap<usize, String>,
}

fn deflate(b: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = e.write_all(b);
    e.finish().unwrap_or_default()
}

fn to_unicode_cmap() -> Vec<u8> {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let ranges: Vec<u32> = (0u32..=0xFF)
        .filter(|h| !(0xD8..=0xDF).contains(h))
        .collect();
    for chunk in ranges.chunks(100) {
        s.push_str(&format!("{} beginbfrange\n", chunk.len()));
        for h in chunk {
            s.push_str(&format!("<{h:02X}00> <{h:02X}FF> <{h:02X}00>\n"));
        }
        s.push_str("endbfrange\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s.into_bytes()
}

fn utf16(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| {
            if (c as u32) <= 0xFFFF {
                c as u32 as u16
            } else {
                0xFFFD
            }
        })
        .flat_map(|u| u.to_be_bytes())
        .collect()
}

fn jpeg(img: &DynamicImage, quality: u8) -> Result<(Vec<u8>, bool)> {
    let mut out = Vec::new();
    let gray = matches!(
        img,
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageLuma16(_) | DynamicImage::ImageLumaA8(_)
    );
    let enc = JpegEncoder::new_with_quality(&mut out, quality);
    let r = if gray {
        img.to_luma8().write_with_encoder(enc)
    } else {
        img.to_rgb8().write_with_encoder(enc)
    };
    r.map_err(|e| Error::new("export_failed", format!("JPEG: {e}")).with("detail", e.to_string()))?;
    Ok((out, gray))
}

pub fn write_searchable(pages: &[PdfPage], title: &str, quality: u8) -> Result<Vec<u8>> {
    if pages.is_empty() {
        return Err(Error::new("nothing_to_export", "no recognised pages"));
    }
    let mut pdf = Pdf::new();
    let mut next = 1;
    let mut alloc = || {
        let r = Ref::new(next);
        next += 1;
        r
    };
    let catalog = alloc();
    let tree = alloc();
    let info = alloc();
    let type0 = alloc();
    let cid = alloc();
    let desc = alloc();
    let file = alloc();
    let cmap = alloc();
    let c2g = alloc();
    let ids: Vec<(Ref, Ref, Ref)> = pages.iter().map(|_| (alloc(), alloc(), alloc())).collect();

    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(ids.iter().map(|i| i.0))
        .count(ids.len() as i32);
    {
        let mut di = pdf.document_info(info);
        di.title(TextStr(title));
        di.producer(TextStr(concat!("OpenOCR ", env!("CARGO_PKG_VERSION"))));
    }
    pdf.type0_font(type0)
        .base_font(Name(b"GlyphLessFont"))
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(cmap);
    pdf.cid_font(cid)
        .subtype(CidFontType::Type2)
        .base_font(Name(b"GlyphLessFont"))
        .system_info(SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        })
        .font_descriptor(desc)
        .default_width(500.0)
        .cid_to_gid_map_stream(c2g);
    pdf.font_descriptor(desc)
        .name(Name(b"GlyphLessFont"))
        .flags(FontFlags::FIXED_PITCH | FontFlags::SYMBOLIC)
        .bbox(Rect::new(0.0, 0.0, 500.0, 1000.0))
        .italic_angle(0.0)
        .ascent(1000.0)
        .descent(-1.0)
        .cap_height(1000.0)
        .stem_v(80.0)
        .font_file2(file);
    pdf.stream(file, GLYPHLESS)
        .pair(Name(b"Length1"), GLYPHLESS.len() as i32);
    let map: Vec<u8> = (0..65536u32).flat_map(|_| [0u8, 1u8]).collect();
    pdf.stream(c2g, &deflate(&map)).filter(Filter::FlateDecode);
    pdf.stream(cmap, &deflate(&to_unicode_cmap()))
        .filter(Filter::FlateDecode);

    for (p, &(page_id, img_id, content_id)) in pages.iter().zip(&ids) {
        let dpi = if p.dpi > 0.0 { p.dpi } else { 300.0 };
        let k = 72.0 / dpi;
        let (pw, ph) = (p.image.width() as f32 * k, p.image.height() as f32 * k);
        let (data, gray) = jpeg(p.image, quality)?;
        {
            let mut x = pdf.image_xobject(img_id, &data);
            x.filter(Filter::DctDecode);
            x.width(p.image.width() as i32);
            x.height(p.image.height() as i32);
            x.bits_per_component(8);
            if gray {
                x.color_space().device_gray();
            } else {
                x.color_space().device_rgb();
            }
        }
        let mut c = Content::new();
        c.save_state();
        c.transform([pw, 0.0, 0.0, ph, 0.0, 0.0]);
        c.x_object(Name(b"Im0"));
        c.restore_state();
        c.begin_text();
        c.set_text_rendering_mode(TextRenderingMode::Invisible);
        let mut idx = 0usize;
        for line in &p.ocr.lines {
            let words: Vec<(usize, &crate::ocr::Word)> = line
                .words
                .iter()
                .map(|w| {
                    idx += 1;
                    (idx - 1, w)
                })
                .collect();
            let shown: Vec<(&crate::ocr::Word, String)> = words
                .iter()
                .filter_map(|(i, w)| {
                    let t = p.edits.get(i).cloned().unwrap_or_else(|| w.text.clone());
                    (!t.trim().is_empty()).then(|| (*w, t.trim().to_string()))
                })
                .collect();
            for (n, (w, text)) in shown.iter().enumerate() {
                let base_px = match line.baseline {
                    Some((slope, off)) => {
                        line.bbox.y1 as f32 + off + slope * (w.bbox.x0 - line.bbox.x0) as f32
                    }
                    None => w.bbox.y1 as f32,
                };
                let top = line.bbox.y0.min(w.bbox.y0) as f32;
                let size = ((base_px - top) * k).max(1.0);
                let last = n + 1 == shown.len();
                let right = if last {
                    w.bbox.x1
                } else {
                    shown[n + 1].0.bbox.x0.max(w.bbox.x1)
                };
                let s = if last {
                    text.clone()
                } else {
                    format!("{text} ")
                };
                let chars = s.chars().count().max(1) as f32;
                let width_pt = (right - w.bbox.x0).max(1) as f32 * k;
                let scale = (100.0 * width_pt / (chars * 0.5 * size)).clamp(1.0, 5000.0);
                c.set_font(Name(b"F0"), size);
                c.set_horizontal_scaling(scale);
                c.set_text_matrix([1.0, 0.0, 0.0, 1.0, w.bbox.x0 as f32 * k, ph - base_px * k]);
                c.show(Str(&utf16(&s)));
            }
        }
        c.end_text();
        let raw = c.finish();
        pdf.stream(content_id, &deflate(&raw))
            .filter(Filter::FlateDecode);
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, pw, ph))
            .parent(tree)
            .contents(content_id);
        let mut res = page.resources();
        res.x_objects().pair(Name(b"Im0"), img_id);
        res.fonts().pair(Name(b"F0"), type0);
        res.finish();
        page.finish();
    }
    Ok(pdf.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::{BBox, Line, Word};

    fn page() -> OcrPage {
        let w = |t: &str, x0, x1| Word {
            text: t.into(),
            conf: 90.0,
            bbox: BBox {
                x0,
                y0: 100,
                x1,
                y1: 140,
            },
        };
        OcrPage {
            width: 1000,
            height: 600,
            lines: vec![Line {
                block: 1,
                par: 1,
                bbox: BBox {
                    x0: 100,
                    y0: 100,
                    x1: 700,
                    y1: 150,
                },
                baseline: Some((0.0, -10.0)),
                words: vec![
                    w("Grüße", 100, 260),
                    w("aus", 290, 380),
                    w("Zürich", 410, 600),
                ],
            }],
        }
    }

    #[test]
    fn searchable_pdf_has_image_and_extractable_text() {
        let img =
            DynamicImage::ImageLuma8(image::GrayImage::from_pixel(1000, 600, image::Luma([240])));
        let ocr = page();
        let mut edits = BTreeMap::new();
        edits.insert(1, "from".to_string());
        let bytes = write_searchable(
            &[PdfPage {
                image: &img,
                dpi: 200.0,
                ocr: &ocr,
                edits: &edits,
            }],
            "Test",
            80,
        )
        .unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        let doc = lopdf::Document::load_mem(&bytes).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
        let text = doc.extract_text(&[1]).unwrap();
        let norm = crate::metrics::normalize(&text);
        assert!(norm.contains("Grüße from Zürich"), "{norm:?}");
        let page_id = doc.get_pages()[&1];
        let mb = doc
            .get_dictionary(page_id)
            .unwrap()
            .get(b"MediaBox")
            .unwrap()
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(mb[2].as_float().unwrap(), 360.0);
        assert!(write_searchable(&[], "x", 80).is_err());
    }

    #[test]
    fn cmap_covers_bmp_without_surrogates() {
        let c = String::from_utf8(to_unicode_cmap()).unwrap();
        assert!(c.contains("<0000> <00FF> <0000>"));
        assert!(c.contains("<FF00> <FFFF> <FF00>"));
        assert!(!c.contains("<D800>"));
        assert_eq!(utf16("ä€"), vec![0x00, 0xE4, 0x20, 0xAC]);
        assert_eq!(utf16("𝄞"), vec![0xFF, 0xFD]);
    }
}
