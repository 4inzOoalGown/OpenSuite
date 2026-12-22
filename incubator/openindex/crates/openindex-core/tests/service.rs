mod common;
use common::*;
use openindex_core::llm::Transport;
use openindex_core::service::{Host, Wait};
use openindex_core::Result;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<(String, Value)>>,
    n: AtomicUsize,
}

impl Transport for Fake {
    fn post(&self, url: &str, body: &Value, _: Duration) -> Result<Value> {
        self.n.fetch_add(1, Ordering::SeqCst);
        self.calls.lock().unwrap().push((url.into(), body.clone()));
        Ok(
            json!({ "choices": [{ "message": { "content": "The compressor is serviced every two years [1]." } }] }),
        )
    }
    fn get(&self, url: &str, _: Duration) -> Result<Value> {
        self.n.fetch_add(1, Ordering::SeqCst);
        self.calls.lock().unwrap().push((url.into(), Value::Null));
        Ok(json!({ "data": [{ "id": "fake-model" }] }))
    }
}

struct T {
    dir: tempfile::TempDir,
    host: Host,
    fake: Arc<Fake>,
}

impl T {
    fn root(&self) -> PathBuf {
        self.dir.path().join("docs")
    }
    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }
    fn call(&self, cmd: &str, args: Value) -> Value {
        self.host
            .run(cmd, &args)
            .unwrap_or_else(|e| panic!("{cmd}: {}", e.to_json()))
    }
    fn err(&self, cmd: &str, args: Value) -> openindex_core::Error {
        self.host.run(cmd, &args).expect_err(cmd)
    }
    fn index(&self) -> Value {
        self.call("index_start", json!({}))
    }
    fn top(&self, q: &str, mode: &str) -> String {
        let r = self.call("search", json!({ "q": q, "mode": mode }));
        r["results"][0]["doc"]["rel"]
            .as_str()
            .unwrap_or("<none>")
            .to_string()
    }
}

const FILLER: &[&str] = &[
    "The weekly team meeting covered holiday schedules and parking spaces.",
    "Der Bericht beschreibt die Entwicklung der Mitgliederzahlen im Verein.",
    "Printer toner was ordered for the second floor office.",
    "Die Bibliothek bleibt über die Feiertage geschlossen.",
    "Bicycle storage rules were updated after the renovation.",
    "Das Protokoll der Generalversammlung wurde genehmigt.",
];

fn corpus(root: &Path) {
    pdf(&root.join("tech/heat-pump.pdf"), "Heat pump service manual", &[
        "Heat pump maintenance overview.\nThe outdoor unit must stay free of leaves and snow.",
        "The compressor must be serviced every two years by a certified technician.\nRefrigerant pressure is checked during the service.",
    ]);
    docx(
        &root.join("home/lease.docx"),
        "Mietvertrag Seestrasse",
        &[
            P::Text("Mietvertrag für die Wohnung an der Seestrasse 12 in Zürich."),
            P::Text("Die Kündigungsfrist beträgt drei Monate auf Ende jedes Quartals."),
            P::PageBreak,
            P::Text("Haustiere sind nach Absprache mit der Verwaltung erlaubt."),
        ],
    );
    xlsx(
        &root.join("finance/budget-2027.xlsx"),
        &[(
            "Investments",
            vec![
                (1, vec!["Item", "CHF"]),
                (2, vec!["Solar panels on the barn roof", "12500"]),
                (3, vec!["Battery storage", "8200"]),
            ],
        )],
    );
    pptx(
        &root.join("projects/kickoff.pptx"),
        &[
            &["Website relaunch kickoff"],
            &["Milestones", "Launch of the new website in March"],
        ],
    );
    write(
        &root.join("garden.md"),
        "# Garden\n\nPlant tomatoes after the last frost in May. Water them in the evening.\n",
    );
    write(&root.join("finance/invoices.txt"), "Invoice 2026-114 from Alpine Roofing for the roof repair.\nTotal CHF 4800, payable by 31.01.2027.\n");
    write(&root.join("recipes/fondue.html"), "<html><head><title>Fondue</title></head><body><h1>Moitié-moitié fondue</h1><p>Melt Gruyère and Vacherin with white wine and garlic.</p></body></html>");
    odt(
        &root.join("home/wartung.odt"),
        "Wartungsplan",
        &[
            P::Text("Der Kaminfeger kommt jedes Jahr im Oktober."),
            P::Text("Die Dachrinne wird im Herbst gereinigt."),
        ],
    );
    ods(
        &root.join("home/inventar.ods"),
        &[(
            "Werkzeug",
            vec![
                (1, vec!["Bohrmaschine", "Keller"]),
                (2, vec!["Leiter", "Garage"]),
            ],
        )],
    );
    odp(
        &root.join("projects/verein.odp"),
        &[
            &["Jahresversammlung"],
            &["Neue Statuten für den Turnverein"],
        ],
    );
    for i in 0..24 {
        let text: String = (0..8)
            .map(|j| FILLER[(i + j) % FILLER.len()])
            .collect::<Vec<_>>()
            .join(" ");
        write(
            &root.join(format!("misc/note-{i:02}.txt")),
            &format!("Note {i}. {text}\n"),
        );
    }
}

fn setup_with(fake: Arc<Fake>) -> T {
    let dir = tempfile::tempdir().unwrap();
    let t = T {
        host: Host::new(dir.path().join("data"), Wait::Foreground, fake.clone()),
        fake,
        dir,
    };
    corpus(&t.root());
    t.call("add_folder", json!({ "path": t.root() }));
    t
}

fn setup() -> T {
    setup_with(Arc::new(Fake::default()))
}

#[test]
fn indexes_all_formats_and_ranks_known_documents_first() {
    let t = setup();
    let p = t.index();
    assert_eq!(p["state"], "finished", "{p}");
    assert_eq!(p["added"], 34, "{p}");
    assert_eq!(p["failed"], 0, "{p}");
    for (q, mode, want) in [
        ("compressor serviced", "keyword", "tech/heat-pump.pdf"),
        ("Kündigungsfrist", "keyword", "home/lease.docx"),
        ("Kündigungsfristen", "keyword", "home/lease.docx"),
        ("solar panels", "keyword", "finance/budget-2027.xlsx"),
        ("website relaunch", "hybrid", "projects/kickoff.pptx"),
        ("tomatoes frost", "hybrid", "garden.md"),
        ("Alpine Roofing invoice", "hybrid", "finance/invoices.txt"),
        ("Gruyère Vacherin", "hybrid", "recipes/fondue.html"),
        ("Kaminfeger", "keyword", "home/wartung.odt"),
        ("Bohrmaschine", "keyword", "home/inventar.ods"),
        ("Statuten Turnverein", "hybrid", "projects/verein.odp"),
        ("Wohnung Mietvertrag", "semantic", "home/lease.docx"),
        ("Vertrag Miete", "semantic", "home/lease.docx"),
        ("compresor maintenence", "semantic", "tech/heat-pump.pdf"),
        ("heat pump manual", "keyword", "tech/heat-pump.pdf"),
    ] {
        assert_eq!(t.top(q, mode), want, "query {q:?} in {mode}");
    }
    assert_eq!(t.top("compresor", "keyword"), "<none>");
    let r = t.call(
        "search",
        json!({ "q": "xylophone quartet", "mode": "semantic" }),
    );
    assert!(
        r["results"].as_array().unwrap().len() <= 2,
        "unrelated queries return little: {r}"
    );
}

#[test]
fn results_carry_citations_snippets_and_previews() {
    let t = setup();
    t.index();
    let r = t.call(
        "search",
        json!({ "q": "refrigerant pressure", "mode": "hybrid" }),
    );
    let p = &r["results"][0]["passages"][0];
    assert_eq!(p["cite"]["kind"], "page");
    assert_eq!(p["cite"]["label"], "2");
    assert_eq!(p["cite_text"], "page 2");
    assert!(
        p["snippet"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["hl"] == true && s["text"] == "Refrigerant"),
        "{p}"
    );
    let doc = r["results"][0]["doc"]["id"].as_i64().unwrap();
    let v = t.call("preview", json!({ "doc": doc, "chunk": p["chunk"] }));
    assert_eq!(v["seg"], 2);
    assert_eq!(v["segments"].as_array().unwrap().len(), 2);
    let text = v["text"].as_str().unwrap();
    let (a, b) = (
        v["mark"][0].as_u64().unwrap() as usize,
        v["mark"][1].as_u64().unwrap() as usize,
    );
    let utf16: Vec<u16> = text.encode_utf16().collect();
    assert!(String::from_utf16_lossy(&utf16[a..b]).contains("Refrigerant pressure"));
    let r = t.call(
        "search",
        json!({ "q": "Battery storage", "mode": "keyword" }),
    );
    assert_eq!(
        r["results"][0]["passages"][0]["cite_text"],
        "sheet 'Investments', row 1"
    );
    let r = t.call("search", json!({ "q": "Haustiere", "mode": "keyword" }));
    assert_eq!(
        r["results"][0]["passages"][0]["cite_text"],
        "page 2, paragraph 3"
    );
    let r = t.call("search", json!({ "q": "payable", "mode": "keyword" }));
    assert_eq!(r["results"][0]["passages"][0]["cite_text"], "line 1");
}

#[test]
fn filters_restrict_folder_type_and_date() {
    let t = setup();
    t.index();
    let both = |f: Value| {
        let r = t.call(
            "search",
            json!({ "q": "roof", "mode": "hybrid", "filters": f }),
        );
        r["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["doc"]["rel"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let all = both(json!({}));
    assert!(
        all.contains(&"finance/invoices.txt".to_string())
            && all.contains(&"finance/budget-2027.xlsx".to_string()),
        "{all:?}"
    );
    assert_eq!(
        both(json!({ "groups": ["sheet"] })),
        ["finance/budget-2027.xlsx"]
    );
    assert!(both(json!({ "from": openindex_core::now_ms() + 86_400_000 })).is_empty());
    assert!(both(json!({ "folders": [999] })).is_empty());
}

#[test]
fn incremental_updates_handle_modify_delete_and_rename() {
    let t = setup();
    t.index();
    let p = t.index();
    assert_eq!(
        (
            p["added"].as_u64(),
            p["updated"].as_u64(),
            p["unchanged"].as_u64()
        ),
        (Some(0), Some(0), Some(34)),
        "{p}"
    );
    write(
        &t.root().join("garden.md"),
        "# Garden\n\nPlant zucchini in June and harvest pumpkins in October.\n",
    );
    std::fs::remove_file(t.root().join("finance/invoices.txt")).unwrap();
    std::fs::rename(
        t.root().join("tech/heat-pump.pdf"),
        t.root().join("tech/waermepumpe.pdf"),
    )
    .unwrap();
    let p = t.index();
    assert_eq!(p["updated"], 1, "{p}");
    assert_eq!(p["removed"], 1, "{p}");
    assert_eq!(p["renamed"], 1, "{p}");
    assert_eq!(p["added"], 0, "{p}");
    assert_eq!(t.top("zucchini", "keyword"), "garden.md");
    assert_eq!(t.top("tomatoes", "keyword"), "<none>");
    assert_eq!(t.top("Alpine Roofing", "keyword"), "<none>");
    assert_eq!(t.top("compressor", "keyword"), "tech/waermepumpe.pdf");
    assert_eq!(t.top("waermepumpe", "keyword"), "tech/waermepumpe.pdf");
    let c = rusqlite_counts(&t.data());
    assert_eq!(c.0, c.1, "fts rows match chunks");
}

fn rusqlite_counts(data: &Path) -> (i64, i64) {
    let c = openindex_core::store::open(data).unwrap();
    let chunks: i64 = c
        .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
        .unwrap();
    let fts: i64 = c
        .query_row("SELECT COUNT(*) FROM chunks_fts", [], |r| r.get(0))
        .unwrap();
    (chunks, fts)
}

#[test]
fn cancel_keeps_committed_work_and_the_next_run_resumes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("big");
    for i in 0..400 {
        write(
            &root.join(format!("f{i:03}.txt")),
            &format!(
                "Document {i} about topic{i} and shared words {}\n",
                "lorem ipsum ".repeat(50)
            ),
        );
    }
    let data = dir.path().join("data");
    let host = Host::new(data.clone(), Wait::Foreground, Arc::new(Fake::default()));
    host.run("add_folder", &json!({ "path": root })).unwrap();
    let control = openindex_core::index::Control::default();
    let report = |p: &openindex_core::index::Progress| {
        if p.done >= 100 {
            control.cancel.store(true, Ordering::SeqCst);
        }
    };
    let p = openindex_core::index::Indexer::new(&data, &control, &report)
        .run(None)
        .unwrap();
    assert_eq!(p.state, "cancelled");
    assert!(p.added >= 100 && p.added < 400, "{}", p.added);
    let p = host.run("index_start", &json!({})).unwrap();
    assert_eq!(p["state"], "finished");
    assert_eq!(
        p["added"].as_u64().unwrap() + p["unchanged"].as_u64().unwrap(),
        400,
        "{p}"
    );
    let c = openindex_core::store::open(&data).unwrap();
    let docs: i64 = c
        .query_row("SELECT COUNT(*) FROM docs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(docs, 400);
    let (chunks, fts) = rusqlite_counts(&data);
    assert_eq!(chunks, fts);
    let r = host
        .run("search", &json!({ "q": "topic399", "mode": "keyword" }))
        .unwrap();
    assert_eq!(r["results"][0]["doc"]["rel"], "f399.txt");
}

#[test]
fn exclusions_hidden_files_include_patterns_and_size_limits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("r");
    write(&root.join("keep.txt"), "visible apricot");
    write(&root.join("drafts/x.txt"), "draft apricot");
    write(&root.join(".hidden/y.txt"), "hidden apricot");
    write(&root.join(".secret.txt"), "secret apricot");
    write(&root.join("node_modules/z.txt"), "module apricot");
    write(&root.join("big.txt"), &"apricot ".repeat(200_000));
    write(&root.join("tool.exe"), "binary apricot");
    std::fs::write(root.join("old.doc"), [0xD0, 0xCF, 0x11, 0xE0]).unwrap();
    let host = Host::new(
        dir.path().join("d"),
        Wait::Foreground,
        Arc::new(Fake::default()),
    );
    let f = host
        .run(
            "add_folder",
            &json!({ "path": root, "exclude": ["**/drafts/**"], "max_mb": 1 }),
        )
        .unwrap();
    host.run("index_start", &json!({})).unwrap();
    let names = |h: &Host| -> Vec<String> {
        let r = h
            .run("search", &json!({ "q": "apricot", "mode": "keyword" }))
            .unwrap();
        r["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["doc"]["rel"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&host), ["keep.txt"]);
    let probs = host.run("documents", &json!({ "problems": true })).unwrap();
    let mut st: Vec<(String, String)> = probs["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["rel"].as_str().unwrap().into(),
                d["status"].as_str().unwrap().into(),
            )
        })
        .collect();
    st.sort();
    assert_eq!(
        st,
        [
            ("big.txt".to_string(), "too_large".to_string()),
            ("old.doc".into(), "unsupported".into())
        ]
    );
    host.run(
        "update_folder",
        &json!({ "id": f["id"], "exclude": [], "max_mb": 1, "hidden": true, "include": ["*.txt"] }),
    )
    .unwrap();
    host.run(
        "save_settings",
        &json!({ "settings": { "exclude": [], "generation": {} } }),
    )
    .unwrap();
    let p = host.run("index_start", &json!({})).unwrap();
    assert_eq!(p["removed"], 1, "old.doc no longer included: {p}");
    let mut n = names(&host);
    n.sort();
    assert_eq!(
        n,
        [
            ".hidden/y.txt",
            ".secret.txt",
            "drafts/x.txt",
            "keep.txt",
            "node_modules/z.txt"
        ]
    );
    assert_eq!(
        host.run("add_folder", &json!({ "path": root.join("drafts") }))
            .unwrap_err()
            .code,
        "folder_overlap"
    );
    assert_eq!(
        host.run("add_folder", &json!({ "path": "relative/path" }))
            .unwrap_err()
            .code,
        "not_absolute"
    );
    assert_eq!(
        host.run("add_folder", &json!({ "path": root.join("keep.txt") }))
            .unwrap_err()
            .code,
        "not_a_folder"
    );
    assert_eq!(
        host.run(
            "update_folder",
            &json!({ "id": f["id"], "include": ["a[b"] })
        )
        .unwrap_err()
        .code,
        "bad_pattern"
    );
}

#[cfg(unix)]
#[test]
fn unreadable_files_and_folders_are_listed_not_elevated() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("r");
    write(&root.join("ok.txt"), "readable mango");
    write(&root.join("locked.txt"), "locked mango");
    write(&root.join("closed/inner.txt"), "inner mango");
    std::fs::set_permissions(
        root.join("locked.txt"),
        std::fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    std::fs::set_permissions(root.join("closed"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable_anyway = std::fs::read(root.join("locked.txt")).is_ok();
    let host = Host::new(
        dir.path().join("d"),
        Wait::Foreground,
        Arc::new(Fake::default()),
    );
    host.run("add_folder", &json!({ "path": root })).unwrap();
    let p = host.run("index_start", &json!({})).unwrap();
    std::fs::set_permissions(root.join("closed"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::set_permissions(
        root.join("locked.txt"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    if readable_anyway {
        eprintln!("skipped permission assertions: running with privileges that bypass file modes");
        return;
    }
    assert_eq!(p["state"], "finished");
    let probs = host.run("documents", &json!({ "problems": true })).unwrap();
    let mut st: Vec<(String, String, String)> = probs["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["rel"].as_str().unwrap().into(),
                d["status"].as_str().unwrap().into(),
                d["detail"].as_str().unwrap_or("").into(),
            )
        })
        .collect();
    st.sort();
    assert_eq!(st.len(), 2, "{st:?}");
    assert_eq!(
        (st[0].0.as_str(), st[0].1.as_str()),
        ("closed", "unreadable")
    );
    assert_eq!(
        (st[1].0.as_str(), st[1].1.as_str()),
        ("locked.txt", "unreadable")
    );
    assert!(st[1].2.to_lowercase().contains("permission"), "{st:?}");
    let r = host
        .run("search", &json!({ "q": "mango", "mode": "keyword" }))
        .unwrap();
    assert_eq!(r["results"].as_array().unwrap().len(), 1);
    let p = host.run("index_start", &json!({})).unwrap();
    assert_eq!(
        p["added"].as_u64().unwrap() + p["updated"].as_u64().unwrap(),
        2,
        "readable again after permissions changed: {p}"
    );
    let r = host
        .run("search", &json!({ "q": "mango", "mode": "keyword" }))
        .unwrap();
    assert_eq!(r["results"].as_array().unwrap().len(), 3);
}

#[test]
fn removing_a_folder_deletes_its_text_from_the_index_file() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    write(
        &a.join("x.txt"),
        &format!("zebracornish secret {}", "filler words here ".repeat(30)),
    );
    write(&b.join("y.txt"), "ordinary content stays");
    let data = dir.path().join("data");
    let host = Host::new(data.clone(), Wait::Foreground, Arc::new(Fake::default()));
    let fa = host.run("add_folder", &json!({ "path": a })).unwrap();
    host.run("add_folder", &json!({ "path": b })).unwrap();
    host.run("index_start", &json!({})).unwrap();
    let has = |needle: &str| {
        ["index.sqlite", "index.sqlite-wal"].iter().any(|f| {
            std::fs::read(data.join(f))
                .map(|bytes| bytes.windows(needle.len()).any(|w| w == needle.as_bytes()))
                .unwrap_or(false)
        })
    };
    let r = host
        .run("search", &json!({ "q": "zebracornish", "mode": "keyword" }))
        .unwrap();
    assert_eq!(r["results"].as_array().unwrap().len(), 1);
    let out = host
        .run("remove_folder", &json!({ "id": fa["id"] }))
        .unwrap();
    assert_eq!(out["documents"], 1);
    let r = host
        .run("search", &json!({ "q": "zebracornish", "mode": "hybrid" }))
        .unwrap();
    assert!(r["results"].as_array().unwrap().is_empty());
    assert!(!has("zebracorn"), "removed text still in the index file");
    assert!(has("ordinary content stays"));
    assert_eq!(
        host.run("folders", &json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn no_connection_is_made_without_a_configured_endpoint() {
    let t = setup();
    t.index();
    t.call("search", json!({ "q": "compressor", "mode": "hybrid" }));
    let a = t.call(
        "ask",
        json!({ "question": "How often must the compressor be serviced?" }),
    );
    assert!(a["generated"].is_null());
    assert_eq!(a["passages"][0]["doc"]["rel"], "tech/heat-pump.pdf");
    let ex = a["extract"].as_array().unwrap();
    assert!(
        ex[0]["text"].as_str().unwrap().contains("every two years"),
        "{a}"
    );
    assert_eq!(ex[0]["n"], 1);
    assert_eq!(
        t.err(
            "ask",
            json!({ "question": "compressor?", "generate": true })
        )
        .code,
        "generation_disabled"
    );
    assert_eq!(t.err("check_endpoint", json!({})).code, "required");
    assert_eq!(t.fake.n.load(Ordering::SeqCst), 0);
}

#[test]
fn remote_endpoint_needs_confirmation_of_the_exact_passages() {
    let t = setup();
    t.index();
    t.call("save_settings", json!({ "settings": { "generation": { "enabled": true, "endpoint": "https://llm.example.org/v1", "model": "m1" } } }));
    let q = json!({ "question": "How often must the compressor be serviced?", "generate": true });
    let e = t.err("ask", q.clone());
    assert_eq!(e.code, "confirm_required");
    assert_eq!(e.params["host"], "llm.example.org");
    let ps = e.params["passages"].as_array().unwrap();
    assert!(!ps.is_empty() && ps.len() <= 5);
    assert_eq!(
        ps[0]["path"].as_str().unwrap(),
        t.root()
            .join("tech")
            .join("heat-pump.pdf")
            .to_string_lossy()
    );
    assert_eq!(
        t.fake.n.load(Ordering::SeqCst),
        0,
        "nothing sent before confirmation"
    );
    let mut wrong = q.clone();
    wrong["confirm"] = json!("0000");
    assert_eq!(t.err("ask", wrong).code, "confirm_required");
    assert_eq!(t.fake.n.load(Ordering::SeqCst), 0);
    let mut ok = q.clone();
    ok["confirm"] = e.params["fingerprint"].clone();
    let a = t.call("ask", ok);
    assert_eq!(t.fake.n.load(Ordering::SeqCst), 1);
    let calls = t.fake.calls.lock().unwrap();
    assert_eq!(calls[0].0, "https://llm.example.org/v1/chat/completions");
    let body = calls[0].1.to_string();
    assert!(body.contains("every two years") && body.contains("\"model\":\"m1\""));
    assert!(
        body.len() < 12_000,
        "only passages are sent: {}",
        body.len()
    );
    assert_eq!(
        a["generated"]["text"],
        "The compressor is serviced every two years [1]."
    );
    assert_eq!(a["generated"]["loopback"], false);
    assert_eq!(a["generated"]["sent"].as_array().unwrap().len(), ps.len());
}

#[test]
fn settings_reject_plain_http_to_other_hosts() {
    let t = setup();
    let e = t.err("save_settings", json!({ "settings": { "generation": { "enabled": true, "endpoint": "http://10.0.0.5:8080" } } }));
    assert_eq!(e.code, "insecure_endpoint");
    assert_eq!(
        t.err(
            "save_settings",
            json!({ "settings": { "generation": { "enabled": true, "endpoint": "" } } })
        )
        .code,
        "required"
    );
    assert_eq!(
        t.err(
            "save_settings",
            json!({ "settings": { "exclude": ["[x"] } })
        )
        .code,
        "bad_pattern"
    );
}

fn fake_server() -> (String, Arc<Mutex<Vec<String>>>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    std::thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut r = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            let mut len = 0usize;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
                head.push_str(&line);
            }
            let mut body = vec![0u8; len];
            r.read_exact(&mut body).unwrap();
            s2.lock()
                .unwrap()
                .push(format!("{head}\n{}", String::from_utf8_lossy(&body)));
            let reply = if head.starts_with("GET") {
                json!({ "data": [{ "id": "tiny-local" }] }).to_string()
            } else {
                json!({ "choices": [{ "message": { "content": "Every two years [1]." } }] })
                    .to_string()
            };
            let _ = write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
        }
    });
    (url, seen)
}

#[test]
fn loopback_endpoint_gets_only_the_cited_passages() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("docs");
    corpus(&root);
    write(
        &root.join("long.txt"),
        &format!(
            "{}\nThe compressor warranty lasts five years.\n{}{}",
            "unrelated padding sentence. ".repeat(800),
            "more unrelated padding. ".repeat(150),
            "closing marker qwertyzx. ".repeat(400)
        ),
    );
    let host = Host::system(dir.path().join("data"), Wait::Foreground);
    host.run("add_folder", &json!({ "path": root })).unwrap();
    host.run("index_start", &json!({})).unwrap();
    let (url, seen) = fake_server();
    host.run("save_settings", &json!({ "settings": { "generation": { "enabled": true, "endpoint": url, "model": "tiny-local" } } })).unwrap();
    let m = host.run("check_endpoint", &json!({})).unwrap();
    assert_eq!(m["models"], json!(["tiny-local"]));
    let a = host
        .run(
            "ask",
            &json!({ "question": "How often is the compressor serviced?", "generate": true }),
        )
        .unwrap();
    assert_eq!(a["generated"]["text"], "Every two years [1].");
    assert_eq!(a["generated"]["loopback"], true);
    let reqs = seen.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(reqs[1].starts_with("POST /v1/chat/completions"));
    assert!(reqs[1].contains("every two years"));
    assert!(
        !reqs[1].contains("qwertyzx"),
        "parts of documents that were not retrieved are not sent"
    );
    assert!(reqs[1].len() < 14_000, "{}", reqs[1].len());
}
