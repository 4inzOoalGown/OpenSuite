use std::path::{Path, PathBuf};
use std::process::Command;

use openocr_core::engine;
use openocr_core::metrics::rates;
use openocr_core::ocr::{parse_hocr, parse_tsv};
use openocr_core::service::{Host, Mode};
use serde_json::{json, Value};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn tesseract() -> Option<PathBuf> {
    let e = engine::detect(
        std::env::var_os("OPENOCR_TESSERACT")
            .map(PathBuf::from)
            .as_deref(),
    );
    if e.found && e.langs.iter().any(|l| l == "eng") && e.langs.iter().any(|l| l == "deu") {
        e.path.map(PathBuf::from)
    } else {
        None
    }
}

macro_rules! need_engine {
    () => {
        match tesseract() {
            Some(p) => p,
            None => {
                eprintln!("SKIPPED (Tesseract with eng and deu not installed)");
                return;
            }
        }
    };
}

fn host(dir: &Path) -> Host {
    Host::open(dir.join("data"), Mode::Inline, None).unwrap()
}

fn call(h: &Host, cmd: &str, args: Value) -> Value {
    h.dispatch(cmd, &args, None)
        .unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn add(h: &Host, path: &Path, langs: &[&str]) -> i64 {
    let r = call(
        h,
        "import",
        json!({ "paths": [path], "queue": false, "options": { "langs": langs } }),
    );
    r["added"][0]
        .as_i64()
        .or_else(|| r["existing"][0].as_i64())
        .unwrap_or_else(|| panic!("{r}"))
}

fn recognise(h: &Host, id: i64) -> Value {
    call(h, "recognize", json!({ "id": id }));
    call(h, "document", json!({ "id": id }))
}

fn gt(name: &str) -> String {
    std::fs::read_to_string(fixtures().join(name)).unwrap()
}

#[test]
fn every_fixture_is_recognised_within_its_error_budget() {
    let _exe = need_engine!();
    let dir = tempfile::tempdir().unwrap();
    let h = host(dir.path());
    let m: Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures().join("manifest.json")).unwrap())
            .unwrap();
    let mut worst = Vec::new();
    for f in m["fixtures"].as_array().unwrap() {
        let file = f["file"].as_str().unwrap();
        let langs: Vec<&str> = f["langs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap())
            .collect();
        let id = add(&h, &fixtures().join(file), &langs);
        let d = recognise(&h, id);
        assert_eq!(d["doc"]["status"], "done", "{file}: {d}");
        let budget = if file.contains("noisy") || file.contains("scan") || file.contains("g4") {
            0.05
        } else {
            0.03
        };
        for (i, g) in f["pages"].as_array().unwrap().iter().enumerate() {
            let p = call(&h, "page", json!({ "id": id, "page": i }));
            let r = rates(&gt(g.as_str().unwrap()), p["text"].as_str().unwrap());
            eprintln!(
                "{file} page {}: CER {:.4} ({}/{}) WER {:.4} ({}/{})",
                i + 1,
                r.cer,
                r.char_errors,
                r.ref_chars,
                r.wer,
                r.word_errors,
                r.ref_words
            );
            assert!(
                r.cer <= budget,
                "{file} page {}: CER {} above {budget}\n{}",
                i + 1,
                r.cer,
                p["text"]
            );
            worst.push(r.cer);
        }
    }
    assert_eq!(worst.len(), 13);
}

#[test]
fn orientation_detection_turns_the_rotated_page_upright() {
    let _exe = need_engine!();
    if !engine::detect(
        std::env::var_os("OPENOCR_TESSERACT")
            .map(PathBuf::from)
            .as_deref(),
    )
    .osd
    {
        eprintln!("SKIPPED (Tesseract language data osd not installed)");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let h = host(dir.path());
    let id = add(&h, &fixtures().join("en-rot90.png"), &["eng"]);
    let d = recognise(&h, id);
    let prep = &d["pages"][0]["prep"];
    assert_eq!(prep["rotation"], 3, "{prep}");
    assert_eq!(prep["osd_rotation"], 3, "{prep}");
    assert!(prep["osd_confidence"].as_f64().unwrap() >= 2.0, "{prep}");
    let p = call(&h, "page", json!({ "id": id, "page": 0 }));
    let w = &p["words"][0];
    assert_eq!(w["text"], "Invoice");
    let q = w["quad"].as_array().unwrap();
    let xs: Vec<f64> = q.iter().map(|c| c[0].as_f64().unwrap()).collect();
    let ys: Vec<f64> = q.iter().map(|c| c[1].as_f64().unwrap()).collect();
    let (w0, h0) = (
        xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min),
        ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min),
    );
    assert!(
        h0 > w0 * 2.0,
        "first word in original coordinates should be vertical: {q:?}"
    );
}

#[test]
fn deskew_is_measured_and_applied_on_the_skewed_scans() {
    let _exe = need_engine!();
    let dir = tempfile::tempdir().unwrap();
    let h = host(dir.path());
    for (file, lang, angle) in [("en-skew3.png", "eng", 3.0), ("de-scan.jpg", "deu", 1.5)] {
        let id = add(&h, &fixtures().join(file), &[lang]);
        let d = recognise(&h, id);
        let skew = d["pages"][0]["prep"]["skew"].as_f64().unwrap();
        assert!(
            (skew - angle).abs() <= 0.25,
            "{file}: measured {skew}, expected {angle}"
        );
    }
}

#[test]
fn multi_page_tiff_and_image_pdfs_are_recognised_per_page() {
    let _exe = need_engine!();
    let dir = tempfile::tempdir().unwrap();
    let h = host(dir.path());
    for (file, pages) in [("multi.tif", 2), ("scan.pdf", 2), ("en-g4.pdf", 1)] {
        let id = add(&h, &fixtures().join(file), &["eng", "deu"]);
        let d = recognise(&h, id);
        let ps = d["pages"].as_array().unwrap();
        assert_eq!(ps.len(), pages, "{file}");
        assert!(ps.iter().all(|p| p["status"] == "done"), "{file}: {d}");
        assert!(
            ps.iter().all(|p| p["words"].as_i64().unwrap() > 40),
            "{file}: {d}"
        );
    }
}

#[test]
fn a_pdf_written_by_tesseract_itself_is_imported_and_flagged_as_having_text() {
    let exe = need_engine!();
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("tess");
    let st = engine::command(&exe)
        .arg(fixtures().join("en-serif.png"))
        .arg(&base)
        .args(["-l", "eng", "pdf"])
        .output()
        .unwrap();
    assert!(
        st.status.success(),
        "{}",
        String::from_utf8_lossy(&st.stderr)
    );
    let h = host(dir.path());
    let pdf = dir.path().join("tess.pdf");
    let probe = call(&h, "probe", json!({ "path": pdf }));
    assert!(probe.to_string().contains("pdf_has_text"), "{probe}");
    let id = add(&h, &pdf, &["eng"]);
    let d = recognise(&h, id);
    assert_eq!(d["doc"]["status"], "done", "{d}");
    let p = call(&h, "page", json!({ "id": id, "page": 0 }));
    let r = rates(&gt("en-serif.gt.txt"), p["text"].as_str().unwrap());
    eprintln!("tesseract pdf: CER {:.4} WER {:.4}", r.cer, r.wer);
    assert!(r.cer <= 0.03, "{}", p["text"]);
}

#[test]
fn hocr_and_tsv_from_the_same_run_agree() {
    let exe = need_engine!();
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("out");
    let st = engine::command(&exe)
        .arg(fixtures().join("de-sans.png"))
        .arg(&base)
        .args(["-l", "deu", "--psm", "3", "hocr", "tsv"])
        .output()
        .unwrap();
    assert!(st.status.success());
    let h = parse_hocr(&std::fs::read_to_string(dir.path().join("out.hocr")).unwrap()).unwrap();
    let t = parse_tsv(&std::fs::read_to_string(dir.path().join("out.tsv")).unwrap()).unwrap();
    let hw: Vec<_> = h.words().collect();
    let tw: Vec<_> = t.words().collect();
    assert!(hw.len() > 40);
    assert_eq!(hw.len(), tw.len());
    for (a, b) in hw.iter().zip(&tw) {
        assert_eq!(a.text, b.text);
        assert!(
            (a.conf - b.conf).abs() < 1.0,
            "{} {} {}",
            a.text,
            a.conf,
            b.conf
        );
        assert_eq!(
            (a.bbox.x0, a.bbox.y0, a.bbox.x1, a.bbox.y1),
            (b.bbox.x0, b.bbox.y0, b.bbox.x1, b.bbox.y1)
        );
    }
    assert_eq!(h.lines.len(), t.lines.len());
    assert!(h.text().contains("Größere"), "{}", h.text());
}

fn tool(name: &str) -> bool {
    Command::new(name).arg("-v").output().is_ok()
}

#[test]
fn exports_are_valid_contain_the_corrections_and_never_overwrite() {
    let _exe = need_engine!();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let h = host(dir.path());
    let id = add(&h, &fixtures().join("scan.pdf"), &["eng", "deu"]);
    recognise(&h, id);
    let p = call(&h, "page", json!({ "id": id, "page": 1 }));
    let w = p["words"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["text"] == "Invoice")
        .unwrap()["id"]
        .clone();
    call(
        &h,
        "save_word",
        json!({ "id": id, "page": 1, "word": w, "text": "Rechnung" }),
    );

    let pdf = call(
        &h,
        "export",
        json!({ "id": id, "format": "pdf", "dir": out }),
    );
    let path = PathBuf::from(pdf["path"].as_str().unwrap());
    assert_eq!(path.file_name().unwrap(), "scan-ocr.pdf");
    let doc = lopdf::Document::load(&path).unwrap();
    assert_eq!(doc.get_pages().len(), 2);
    let t1 = doc.extract_text(&[1]).unwrap();
    let t2 = doc.extract_text(&[2]).unwrap();
    assert!(
        t1.contains("Größere") && t1.contains("Gemeindesaal"),
        "{t1}"
    );
    assert!(t2.contains("Rechnung") && !t2.contains("Invoice"), "{t2}");
    if tool("pdftotext") {
        let o = Command::new("pdftotext")
            .args(["-enc", "UTF-8"])
            .arg(&path)
            .arg("-")
            .output()
            .unwrap();
        let s = String::from_utf8_lossy(&o.stdout);
        assert!(
            s.contains("Größere") && s.contains("Rechnung 2026-0412"),
            "{s}"
        );
        eprintln!("pdftotext extracted {} characters", s.chars().count());
    } else {
        eprintln!("pdftotext not installed, checked with lopdf only");
    }
    if Command::new("qpdf").arg("--version").output().is_ok() {
        let o = Command::new("qpdf")
            .arg("--check")
            .arg(&path)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    }
    if tool("pdfinfo") {
        let o = Command::new("pdfinfo").arg(&path).output().unwrap();
        let s = String::from_utf8_lossy(&o.stdout);
        assert!(
            o.status.success() && s.contains("Pages:           2"),
            "{s}"
        );
    }

    let a = call(
        &h,
        "export",
        json!({ "id": id, "format": "txt", "dir": out }),
    );
    let first = std::fs::read(a["path"].as_str().unwrap()).unwrap();
    let txt = String::from_utf8(first.clone()).unwrap();
    assert!(
        txt.contains('\u{c}') && txt.contains("Rechnung 2026-0412"),
        "{txt}"
    );
    let b = call(
        &h,
        "export",
        json!({ "id": id, "format": "txt", "dir": out }),
    );
    assert_ne!(a["path"], b["path"]);
    assert!(b["path"].as_str().unwrap().ends_with("scan-ocr (2).txt"));
    assert_eq!(std::fs::read(a["path"].as_str().unwrap()).unwrap(), first);

    let j = call(
        &h,
        "export",
        json!({ "id": id, "format": "json", "dir": out }),
    );
    let v: Value =
        serde_json::from_slice(&std::fs::read(j["path"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(v["format"], "openocr-result");
    let words: Vec<&Value> = v["pages"][1]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|l| l["words"].as_array().unwrap())
        .collect();
    let e = words.iter().find(|w| w["edited"] == true).unwrap();
    assert_eq!(e["text"], "Rechnung");
    assert_eq!(e["ocr_text"], "Invoice");

    let d = call(
        &h,
        "export",
        json!({ "id": id, "format": "docx", "dir": out }),
    );
    let path = PathBuf::from(d["path"].as_str().unwrap());
    assert_eq!(path.file_name().unwrap(), "scan-ocr.docx");
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml)
        .unwrap();
    assert!(
        xml.contains("Größere") && xml.contains("Rechnung 2026-0412") && !xml.contains("Invoice"),
        "{xml}"
    );
    assert_eq!(xml.matches("<w:pageBreakBefore/>").count(), 1);

    let t = call(&h, "text", json!({ "id": id }));
    let t = t["text"].as_str().unwrap();
    assert!(
        t.contains("Gemeindesaal") && t.contains("Rechnung 2026-0412"),
        "{t}"
    );

    let fresh = call(&h, "page", json!({ "id": id, "page": 1 }));
    assert!(fresh["ocr_text"].as_str().unwrap().starts_with("Invoice"));
}

#[test]
fn a_missing_engine_is_reported_and_nothing_is_recognised() {
    let dir = tempfile::tempdir().unwrap();
    let h = Host::open(
        dir.path().join("data"),
        Mode::Inline,
        Some(dir.path().join("missing").join(engine::exe_name())),
    )
    .unwrap();
    let e = call(&h, "engine", json!({}));
    assert_eq!(e["found"], false);
    assert_eq!(e["problem"], "configured_missing");
    let id = add(&h, &fixtures().join("en-sans.png"), &["eng"]);
    let err = h
        .dispatch("recognize", &json!({ "id": id }), None)
        .unwrap_err();
    assert!(err.contains("engine_missing"), "{err}");
    let d = call(&h, "document", json!({ "id": id }));
    assert_ne!(d["doc"]["status"], "done");
    assert!(d["pages"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["words"] == 0));
}

#[test]
fn a_pasted_picture_is_recognised_like_a_file() {
    use base64::Engine as _;
    let _exe = need_engine!();
    let dir = tempfile::tempdir().unwrap();
    let h = host(dir.path());
    let png = std::fs::read(fixtures().join("en-sans.png")).unwrap();
    let r = call(
        &h,
        "import_image",
        json!({
            "image": base64::engine::general_purpose::STANDARD.encode(&png),
            "time": { "year": 2026, "month": 12, "day": 22, "hour": 14, "minute": 5 },
            "queue": true,
            "options": { "langs": ["eng"] },
        }),
    );
    assert_eq!(r["existing"], false);
    let d = call(&h, "document", json!({ "id": r["id"] }));
    assert_eq!(d["doc"]["status"], "done", "{d}");
    let t = call(&h, "text", json!({ "id": r["id"] }));
    assert!(t["text"].as_str().unwrap().contains("hinges"), "{t}");
}
