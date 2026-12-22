use openocr_core::docx;
use openocr_core::export::ExportPage;
use openocr_core::ocr::{BBox, Line, OcrPage, Word};
use openocr_core::prep::PrepReport;
use openocr_core::service::{Host, Mode};
use openocr_core::store::{DocOptions, DocRow, PageRow, Store};
use quick_xml::events::Event;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::Path;
use std::process::Command;

type Lines<'a> = &'a [(u32, u32, &'a str)];

fn page(idx: i64, lines: Option<Lines>, edits: &[(usize, &str)]) -> ExportPage {
    let ocr = lines.map(|ls| OcrPage {
        width: 100,
        height: 100,
        lines: ls
            .iter()
            .map(|(block, par, text)| Line {
                block: *block,
                par: *par,
                bbox: BBox::default(),
                baseline: None,
                words: text
                    .split(' ')
                    .map(|w| Word {
                        text: w.into(),
                        conf: 90.0,
                        bbox: BBox::default(),
                    })
                    .collect(),
            })
            .collect(),
    });
    ExportPage {
        row: PageRow {
            idx,
            width: 100,
            height: 100,
            dpi: Some(300.0),
            dpi_source: None,
            unsupported: None,
            notes: vec![],
            status: "done".into(),
            error: None,
            prep: None,
            mean_conf: None,
            words: 0,
            low_words: 0,
            duration_ms: None,
            edited_at: None,
            edits: edits
                .iter()
                .map(|(i, t)| (*i, t.to_string()))
                .collect::<BTreeMap<_, _>>(),
        },
        ocr,
    }
}

fn doc(langs: &[&str]) -> DocRow {
    DocRow {
        id: 1,
        name: "A & B <scan>.png".into(),
        path: "/x/a.png".into(),
        kind: "png".into(),
        size: 1,
        mtime: None,
        page_count: 1,
        added_at: 0,
        status: "done".into(),
        error: None,
        options: DocOptions {
            langs: langs.iter().map(|l| l.to_string()).collect(),
            ..Default::default()
        },
        started_at: None,
        finished_at: None,
        duration_ms: None,
        engine: None,
        mean_conf: None,
        words: 0,
        low_words: 0,
        pages_done: 1,
        edited_words: 0,
        clipboard: false,
    }
}

fn sample() -> Vec<ExportPage> {
    vec![
        page(
            0,
            Some(&[
                (1, 1, "Rechnung Nr. 7"),
                (1, 2, "Grösse & <Menge>"),
                (1, 2, "\"zwei\" Zeilen"),
                (2, 1, "weg damit"),
                (3, 1, "bad\u{1}char\u{FFFF}"),
            ]),
            &[(0, "Quittung"), (8, ""), (9, "")],
        ),
        page(1, None, &[]),
        page(2, Some(&[(1, 1, "Dritte Seite")]), &[]),
    ]
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

// (page break before, text) per paragraph
fn read_back(xml: &str) -> Vec<(bool, String)> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut out: Vec<(bool, String)> = Vec::new();
    loop {
        match r.read_event().unwrap() {
            Event::Start(e) if e.name().as_ref() == "w:p" => out.push((false, String::new())),
            Event::Empty(e) if e.name().as_ref() == "w:pageBreakBefore" => {
                out.last_mut().unwrap().0 = true
            }
            Event::Text(t) => {
                if let Some(p) = out.last_mut() {
                    p.1.push_str(&t);
                }
            }
            Event::GeneralRef(e) => out.last_mut().unwrap().1.push(match &e[..] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                x => panic!("{x:?}"),
            }),
            Event::Eof => break,
            _ => {}
        }
    }
    out
}

#[test]
fn paragraphs_corrections_page_breaks_and_language_are_written() {
    let bytes = docx::write(&doc(&["deu", "eng"]), &sample()).unwrap();
    let paras = read_back(&part(&bytes, "word/document.xml"));
    let want = [
        (false, "Quittung Nr. 7"),
        (false, "Grösse & <Menge> \"zwei\" Zeilen"),
        (false, "badchar"),
        (true, ""),
        (true, "Dritte Seite"),
    ];
    assert_eq!(paras.len(), want.len(), "{paras:?}");
    for (a, b) in paras.iter().zip(want) {
        assert_eq!((a.0, a.1.as_str()), b);
    }
    assert!(part(&bytes, "word/styles.xml").contains("<w:lang w:val=\"de-CH\"/>"));
    let core = part(&bytes, "docProps/core.xml");
    assert!(core.contains("<dc:language>de-CH</dc:language>"), "{core}");
    assert!(
        core.contains("<dc:title>A &amp; B _scan_</dc:title>"),
        "{core}"
    );
    let mut z = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    for i in 0..z.len() {
        let mut s = String::new();
        let mut f = z.by_index(i).unwrap();
        f.read_to_string(&mut s).unwrap();
        let mut r = quick_xml::Reader::from_str(&s);
        while !matches!(r.read_event().unwrap(), Event::Eof) {}
    }
}

#[test]
fn unknown_languages_are_left_out() {
    let bytes = docx::write(&doc(&["xyz"]), &sample()).unwrap();
    assert!(!part(&bytes, "word/styles.xml").contains("w:lang"));
    assert!(!part(&bytes, "docProps/core.xml").contains("dc:language"));
    let bytes = docx::write(&doc(&["xyz", "jpn"]), &sample()).unwrap();
    assert!(
        part(&bytes, "word/styles.xml").contains("<w:lang w:val=\"ja-JP\" w:eastAsia=\"ja-JP\"/>")
    );
}

#[test]
fn text_and_docx_of_the_service_use_the_corrections() {
    let d = tempfile::tempdir().unwrap();
    let h = Host::open(
        d.path().join("data"),
        Mode::Inline,
        Some(d.path().join("no-tesseract")),
    )
    .unwrap();
    let run = |cmd: &str, args: Value| h.dispatch(cmd, &args, None);
    let code = |r: Result<Value, String>| {
        serde_json::from_str::<Value>(&r.unwrap_err()).unwrap()["code"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/multi.tif");
    let r = run("import", json!({ "paths": [source], "queue": false })).unwrap();
    let id = r["added"][0].as_i64().unwrap();
    assert_eq!(code(run("text", json!({ "id": id }))), "nothing_to_export");
    assert_eq!(code(run("text", json!({ "id": 99 }))), "not_found");

    let seed = |idx: i64, lines: Lines| {
        let ocr = page(idx, Some(lines), &[]).ocr.unwrap();
        Store::open(&d.path().join("data/openocr.sqlite3"))
            .unwrap()
            .page_done(id, idx, &ocr, &PrepReport::default(), 60.0, 1, 300.0)
            .unwrap();
    };
    seed(0, &[(1, 1, "Helo world"), (1, 1, "again"), (2, 1, "Bye")]);
    let part_done = run("text", json!({ "id": id })).unwrap();
    assert_eq!(part_done["recognised"], 1);
    assert_eq!(part_done["pages"], 2);
    seed(1, &[(1, 1, "Second page")]);
    run(
        "save_word",
        json!({ "id": id, "page": 0, "word": 0, "text": "Hello" }),
    )
    .unwrap();
    let all = run("text", json!({ "id": id })).unwrap();
    assert_eq!(all["text"], "Hello world\nagain\n\nBye\n\nSecond page");

    let out = d.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let export = || {
        let r = run("export", json!({ "id": id, "format": "docx", "dir": out })).unwrap();
        std::path::PathBuf::from(r["path"].as_str().unwrap())
    };
    let a = export();
    assert_eq!(a.file_name().unwrap(), "multi-ocr.docx");
    let bytes = std::fs::read(&a).unwrap();
    assert_eq!(
        read_back(&part(&bytes, "word/document.xml")),
        [
            (false, "Hello world again".to_string()),
            (false, "Bye".to_string()),
            (true, "Second page".to_string())
        ]
    );
    assert!(part(&bytes, "word/styles.xml").contains("w:val=\"en-GB\""));
    assert_eq!(export().file_name().unwrap(), "multi-ocr (2).docx");
    assert_eq!(std::fs::read(&a).unwrap(), bytes);
}

#[test]
fn libreoffice_opens_the_document() {
    let exe = ["soffice", "libreoffice"]
        .into_iter()
        .find(|e| Command::new(e).arg("--version").output().is_ok());
    let Some(exe) = exe else {
        eprintln!("SKIPPED (LibreOffice not installed)");
        return;
    };
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("a.docx");
    std::fs::write(&file, docx::write(&doc(&["deu"]), &sample()).unwrap()).unwrap();
    let profile = d.path().join("profile").display().to_string();
    let profile = profile.replace('\\', "/");
    let profile = profile.trim_start_matches('/');
    let convert = |to: &str| {
        let o = Command::new(exe)
            .arg(format!("-env:UserInstallation=file:///{profile}"))
            .args(["--headless", "--convert-to", to, "--outdir"])
            .arg(d.path())
            .arg(&file)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    convert("txt:Text (encoded):UTF8");
    let txt = std::fs::read_to_string(d.path().join("a.txt")).unwrap();
    for want in [
        "Quittung Nr. 7",
        "Grösse & <Menge> \"zwei\" Zeilen",
        "Dritte Seite",
    ] {
        assert!(txt.contains(want), "{txt}");
    }
    convert("pdf");
    let pdf = lopdf::Document::load(d.path().join("a.pdf")).unwrap();
    assert_eq!(pdf.get_pages().len(), 3);
    eprintln!("LibreOffice opened the document");
}
