use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream, StringFormat};
use openindex_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;

const WORDS: &[&str] = &[
    "invoice",
    "contract",
    "budget",
    "supplier",
    "quarter",
    "delivery",
    "warranty",
    "meeting",
    "project",
    "schedule",
    "pump",
    "boiler",
    "roof",
    "insurance",
    "tenant",
    "lease",
    "payment",
    "reminder",
    "account",
    "report",
    "review",
    "safety",
    "training",
    "audit",
    "customer",
    "order",
    "shipping",
    "tax",
    "salary",
    "holiday",
    "vehicle",
    "service",
    "Rechnung",
    "Vertrag",
    "Lieferant",
    "Versicherung",
    "Mietvertrag",
    "Zahlung",
    "Bericht",
    "Wartung",
    "Kunde",
    "the",
    "and",
    "for",
    "with",
    "after",
    "before",
    "during",
    "every",
    "each",
    "new",
    "old",
    "next",
    "last",
];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize
    }
    fn sentence(&mut self, extra: usize) -> String {
        let n = extra + self.next() % (extra + 4);
        let mut s: Vec<&str> = (0..n).map(|_| WORDS[self.next() % WORDS.len()]).collect();
        s.push("2026");
        s.join(" ") + "."
    }
}

fn pdf(path: &Path, pages: &[Vec<String>]) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let res = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let mut kids = Vec::new();
    for lines in pages {
        let mut ops = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 10.into()]),
            Operation::new("Td", vec![50.into(), 780.into()]),
        ];
        for l in lines {
            ops.push(Operation::new(
                "Tj",
                vec![Object::String(l.as_bytes().to_vec(), StringFormat::Literal)],
            ));
            ops.push(Operation::new("Td", vec![0.into(), (-14).into()]));
        }
        ops.push(Operation::new("ET", vec![]));
        let cid = doc.add_object(Stream::new(
            dictionary! {},
            Content { operations: ops }.encode().unwrap(),
        ));
        let pid = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "Contents" => cid, "Resources" => res, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()] });
        kids.push(pid.into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

fn corpus(root: &Path, texts: usize, pdfs: usize) -> u64 {
    let mut r = Rng(42);
    let mut bytes = 0u64;
    for i in 0..texts {
        let d = root.join(format!("text/{:03}", i / 100));
        std::fs::create_dir_all(&d).unwrap();
        let body: Vec<String> = (0..12 + r.next() % 24).map(|_| r.sentence(8)).collect();
        let s = format!("Note {i}\n\n{}\n", body.join("\n"));
        bytes += s.len() as u64;
        std::fs::write(d.join(format!("note-{i:05}.txt")), s).unwrap();
    }
    std::fs::create_dir_all(root.join("pdf")).unwrap();
    for i in 0..pdfs {
        let pages: Vec<Vec<String>> = (0..5)
            .map(|_| (0..30).map(|_| r.sentence(6)).collect())
            .collect();
        let p = root.join(format!("pdf/manual-{i:03}.pdf"));
        pdf(&p, &pages);
        bytes += std::fs::metadata(&p).unwrap().len();
    }
    bytes
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let texts: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10_000);
    let pdfs: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(200);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("corpus");
    let t = Instant::now();
    let bytes = corpus(&root, texts, pdfs);
    println!(
        "corpus: {texts} text files + {pdfs} PDFs (5 pages each), {:.1} MiB, generated in {:.1} s",
        bytes as f64 / 1048576.0,
        t.elapsed().as_secs_f64()
    );
    let host = Host::system(tmp.path().join("data"), Wait::Foreground);
    host.run("add_folder", &json!({ "path": root })).unwrap();
    let t = Instant::now();
    let p = host.run("index_start", &json!({})).unwrap();
    let secs = t.elapsed().as_secs_f64();
    let files = (texts + pdfs) as f64;
    println!(
        "full index: {secs:.1} s, {:.0} files/s, {:.2} MiB/s, added {} failed {}",
        files / secs,
        bytes as f64 / 1048576.0 / secs,
        p["added"],
        p["failed"]
    );
    let info = host.run("info", &json!({})).unwrap();
    println!(
        "index: {} passages, {:.1} MiB on disk",
        info["counts"]["chunks"],
        info["index_bytes"].as_f64().unwrap() / 1048576.0
    );
    let t = Instant::now();
    let p = host.run("index_start", &json!({})).unwrap();
    println!(
        "unchanged re-index: {:.2} s, unchanged {}",
        t.elapsed().as_secs_f64(),
        p["unchanged"]
    );
    for i in (0..texts).step_by(100) {
        let f = root.join(format!("text/{:03}/note-{i:05}.txt", i / 100));
        let mut s = std::fs::read_to_string(&f).unwrap();
        s.push_str("Added line about the warranty claim.\n");
        std::fs::write(&f, s).unwrap();
    }
    let t = Instant::now();
    let p = host.run("index_start", &json!({})).unwrap();
    println!(
        "incremental after changing {} files: {:.2} s, updated {}",
        texts.div_ceil(100),
        t.elapsed().as_secs_f64(),
        p["updated"]
    );
    let queries = [
        "invoice supplier",
        "warranty claim pump",
        "Rechnung Lieferant",
        "roof insurance tenant",
        "salary holiday",
        "boiler maintenence",
        "Versicherungen",
        "audit safety training report",
    ];
    for mode in ["keyword", "semantic", "hybrid"] {
        let first = Instant::now();
        host.run("search", &json!({ "q": queries[0], "mode": mode }))
            .unwrap();
        let cold = first.elapsed().as_secs_f64() * 1000.0;
        let mut ms = Vec::new();
        for _ in 0..5 {
            for q in queries {
                let t = Instant::now();
                let r: Value = host
                    .run("search", &json!({ "q": q, "mode": mode }))
                    .unwrap();
                ms.push(t.elapsed().as_secs_f64() * 1000.0);
                assert!(r["results"].is_array());
            }
        }
        println!("search {mode:8}: first {cold:.0} ms, then median {:.0} ms, p95 {:.0} ms over {} queries", pct(&mut ms, 0.5), pct(&mut ms, 0.95), ms.len());
    }
    let mut ms = Vec::new();
    for q in queries {
        let t = Instant::now();
        host.run("ask", &json!({ "question": q })).unwrap();
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "ask (extract): median {:.0} ms over {} questions",
        pct(&mut ms, 0.5),
        ms.len()
    );
}
