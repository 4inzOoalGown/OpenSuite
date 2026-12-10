use crate::ocr::OcrPage;
use crate::prep::Affine;
use crate::store::{DocRow, PageRow};
use crate::{iso, now_ms, Error, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct ExportPage {
    pub row: PageRow,
    pub ocr: Option<OcrPage>,
}

pub fn stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let s = match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    };
    let clean: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let t = clean.trim().trim_end_matches('.').to_string();
    if t.is_empty() {
        "document".into()
    } else {
        t
    }
}

pub fn write_new(dir: &Path, base: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
    if !dir.is_absolute() {
        return Err(Error::new(
            "not_absolute",
            format!("not an absolute path: {}", dir.display()),
        )
        .with("path", dir.display().to_string()));
    }
    if !dir.is_dir() {
        return Err(
            Error::new("not_a_folder", format!("not a folder: {}", dir.display()))
                .with("path", dir.display().to_string()),
        );
    }
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{base}.{ext}")
        } else {
            format!("{base} ({n}).{ext}")
        };
        let p = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
        {
            Ok(mut f) => {
                let r = f.write_all(bytes).and_then(|_| f.sync_all());
                if let Err(e) = r {
                    drop(f);
                    let _ = std::fs::remove_file(&p);
                    return Err(Error::io(&p, &e));
                }
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&p, &e)),
        }
    }
    Err(Error::new("exists", "too many files with the same name")
        .with("path", dir.join(base).display().to_string()))
}

pub fn page_text(p: &ExportPage) -> String {
    p.ocr
        .as_ref()
        .map(|o| o.text_with(&p.row.edits))
        .unwrap_or_default()
}

pub fn txt(pages: &[ExportPage]) -> String {
    let mut s = String::new();
    for (i, p) in pages.iter().enumerate() {
        if i > 0 {
            s.push('\u{0C}');
        }
        let t = page_text(p);
        s.push_str(&t);
        s.push('\n');
    }
    s
}

fn bbox(b: &crate::ocr::BBox) -> Value {
    json!([b.x0, b.y0, b.x1, b.y1])
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

pub fn quad(m: Option<Affine>, b: &crate::ocr::BBox) -> Vec<[f64; 2]> {
    let m = m.unwrap_or(Affine::IDENTITY);
    [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)]
        .iter()
        .map(|&(x, y)| {
            let (a, c) = m.apply(x as f64, y as f64);
            [round1(a), round1(c)]
        })
        .collect()
}

pub fn json(doc: &DocRow, pages: &[ExportPage]) -> Value {
    let pages: Vec<Value> = pages
        .iter()
        .map(|p| {
            let edits: &BTreeMap<usize, String> = &p.row.edits;
            let prep = p.row.prep.clone().unwrap_or_default();
            let mut idx = 0usize;
            let lines: Vec<Value> = p
                .ocr
                .as_ref()
                .map(|o| {
                    o.lines
                        .iter()
                        .map(|l| {
                            let words: Vec<Value> = l
                                .words
                                .iter()
                                .map(|w| {
                                    let id = idx;
                                    idx += 1;
                                    let text = edits.get(&id).cloned().unwrap_or_else(|| w.text.clone());
                                    json!({
                                        "id": id,
                                        "text": text,
                                        "ocr_text": w.text,
                                        "edited": edits.contains_key(&id),
                                        "conf": round1(w.conf as f64),
                                        "bbox": bbox(&w.bbox),
                                    })
                                })
                                .collect();
                            json!({ "bbox": bbox(&l.bbox), "block": l.block, "paragraph": l.par, "baseline": l.baseline.map(|(a, b)| json!([a, b])), "words": words })
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({
                "page": p.row.idx + 1,
                "status": p.row.status,
                "error": p.row.error,
                "width": prep.width,
                "height": prep.height,
                "dpi": p.row.dpi,
                "dpi_source": p.row.dpi_source,
                "rotation_quarters": prep.rotation,
                "skew_degrees": prep.skew,
                "threshold": prep.threshold,
                "to_original": prep.to_original.map(|a| a.0),
                "original_size": [p.row.width, p.row.height],
                "confidence": p.row.mean_conf.map(round1),
                "words": p.row.words,
                "text": page_text(p),
                "ocr_text": p.ocr.as_ref().map(|o| o.text()).unwrap_or_default(),
                "lines": lines,
            })
        })
        .collect();
    json!({
        "format": "openocr-result",
        "version": 1,
        "created": iso(now_ms()),
        "generator": concat!("OpenOCR ", env!("CARGO_PKG_VERSION")),
        "coordinates": "pixels of the recognised page image after rotation and deskew; to_original maps them to the source page",
        "document": {
            "name": doc.name,
            "source": doc.path,
            "kind": doc.kind,
            "pages": doc.page_count,
            "status": doc.status,
        },
        "engine": {
            "name": "tesseract",
            "version": doc.engine,
            "languages": doc.options.langs,
            "psm": doc.options.psm,
        },
        "preprocessing": doc.options.prep,
        "pages": pages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::{BBox, Line, Word};

    #[test]
    fn never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let a = write_new(d.path(), "scan-ocr", "txt", b"one").unwrap();
        let b = write_new(d.path(), "scan-ocr", "txt", b"two").unwrap();
        assert_eq!(a.file_name().unwrap(), "scan-ocr.txt");
        assert_eq!(b.file_name().unwrap(), "scan-ocr (2).txt");
        assert_eq!(std::fs::read(&a).unwrap(), b"one");
        assert_eq!(std::fs::read(&b).unwrap(), b"two");
        assert_eq!(
            write_new(Path::new("rel"), "x", "txt", b"")
                .unwrap_err()
                .code,
            "not_absolute"
        );
        assert_eq!(
            write_new(&d.path().join("missing"), "x", "txt", b"")
                .unwrap_err()
                .code,
            "not_a_folder"
        );
        assert_eq!(stem("Scan: 1/2.pdf"), "2");
        assert_eq!(stem("a:b.png"), "a_b");
        assert_eq!(stem(r"C:\\scans\\page.1.tif"), "page.1");
        assert_eq!(stem(".hidden"), ".hidden");
        assert_eq!(stem(""), "document");
    }

    #[test]
    fn quads_follow_the_transform() {
        let b = BBox {
            x0: 0,
            y0: 0,
            x1: 10,
            y1: 20,
        };
        let q = quad(Some(Affine([0.0, 1.0, 0.0, -1.0, 0.0, 100.0])), &b);
        assert_eq!(q[0], [0.0, 100.0]);
        assert_eq!(q[2], [20.0, 90.0]);
        assert_eq!(quad(None, &b)[2], [10.0, 20.0]);
    }

    #[test]
    fn txt_uses_edits_and_form_feeds() {
        let ocr = OcrPage {
            width: 10,
            height: 10,
            lines: vec![Line {
                block: 1,
                par: 1,
                bbox: BBox::default(),
                baseline: None,
                words: vec![Word {
                    text: "Helo".into(),
                    conf: 50.0,
                    bbox: BBox::default(),
                }],
            }],
        };
        let row = |idx, edits: BTreeMap<usize, String>| PageRow {
            idx,
            width: 10,
            height: 10,
            dpi: Some(300.0),
            dpi_source: None,
            unsupported: None,
            notes: vec![],
            status: "done".into(),
            error: None,
            prep: None,
            mean_conf: Some(50.0),
            words: 1,
            low_words: 1,
            duration_ms: None,
            edited_at: None,
            edits,
        };
        let mut e = BTreeMap::new();
        e.insert(0, "Hello".to_string());
        let pages = vec![
            ExportPage {
                row: row(0, e),
                ocr: Some(ocr.clone()),
            },
            ExportPage {
                row: row(1, BTreeMap::new()),
                ocr: Some(ocr),
            },
        ];
        assert_eq!(txt(&pages), "Hello\n\u{0C}Helo\n");
    }
}
