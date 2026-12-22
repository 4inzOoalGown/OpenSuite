use opensearch_core::walk::{Entry, Visit};
use opensearch_core::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const ALPHABET: &[&str] = &[
    "a", "b", "c", "e", "r", "o", "t", "A", "B", "C", "E", "R", "0", "1", "2", " ", "-", "_", ".",
    "%", "'", "\"", "ä", "Ö", "ü", "ß", "İ", "ı", "K", "Σ", "σ", "é", "É", "😀", "日", "本", "ﬁ",
];

fn random_name(r: &mut Rng) -> String {
    let len = 1 + r.below(18);
    (0..len)
        .map(|_| ALPHABET[r.below(ALPHABET.len())])
        .collect()
}

struct Synthetic(Vec<String>);

impl Walker for Synthetic {
    fn walk(
        &self,
        root: &Path,
        _skip: &dyn Fn(&Path, &str) -> bool,
        visit: &mut dyn FnMut(Visit) -> bool,
    ) {
        for (i, n) in self.0.iter().enumerate() {
            visit(Visit::Entry(Entry {
                path: root.join(format!("d{}", i % 7)).join(n),
                kind: if i % 11 == 0 { Kind::Dir } else { Kind::File },
                size: i as u64,
                mtime: i as i64,
            }));
        }
    }
}

fn random_term(r: &mut Rng, names: &[String]) -> String {
    let base: Vec<char> = if r.below(4) == 0 {
        random_name(r).chars().collect()
    } else {
        names[r.below(names.len())].chars().collect()
    };
    let start = r.below(base.len());
    let len = 1 + r.below(6);
    let mut t: String = base[start..(start + len).min(base.len())]
        .iter()
        .collect::<String>()
        .split_whitespace()
        .next()
        .unwrap_or("x")
        .to_string();
    if r.below(3) == 0 {
        t = t.to_uppercase();
    }
    match r.below(8) {
        0 => format!("*{t}*"),
        1 => format!("{t}*"),
        2 => format!("*{t}"),
        3 => format!("?{t}*"),
        _ => t,
    }
}

#[test]
fn trigram_and_scan_give_identical_results_on_random_names() {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("tree");
    fs::create_dir_all(&tree).unwrap();
    let mut ix = Index::open(&t.path().join("data")).unwrap();
    let root = ix.add_root(&tree).unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut checked = 0;
    let mut used_trigram = 0;
    for seed in [7u64, 99, 2026] {
        let mut r = Rng(seed);
        let names: Vec<String> = (0..1500)
            .map(|_| random_name(&mut r))
            .filter(|n| seen.insert(n.clone()))
            .collect();
        let all = names.clone();
        ix.scan_with(&Synthetic(all), &root, &AtomicBool::new(false), &mut |_| {})
            .unwrap();
        for round in 0..250 {
            ix.set_trigram_cutoff(if round % 2 == 0 { None } else { Some(20) });
            let terms: Vec<String> = (0..1 + r.below(3))
                .map(|_| random_term(&mut r, &names))
                .collect();
            let q = Query {
                text: terms.join(" "),
                limit: 5000,
                sort: if r.below(2) == 0 {
                    Sort::Name
                } else {
                    Sort::Size
                },
                ..Default::default()
            };
            ix.set_trigram(true);
            let a = ix.search(&q).unwrap();
            ix.set_trigram(false);
            let b = ix.search(&q).unwrap();
            assert_eq!(b.plan, Plan::Scan);
            ix.set_trigram(true);
            if a.plan == Plan::Trigram {
                used_trigram += 1;
            }
            let pa: Vec<&str> = a.hits.iter().map(|h| h.path.as_str()).collect();
            let pb: Vec<&str> = b.hits.iter().map(|h| h.path.as_str()).collect();
            assert_eq!(a.total, b.total, "query {:?}", q.text);
            assert_eq!(pa, pb, "query {:?}", q.text);
            checked += 1;
        }
    }
    assert_eq!(checked, 750);
    assert!(used_trigram > 150, "trigram path used {used_trigram} times");
}

#[test]
fn short_terms_wildcards_and_regex_use_the_scan_path() {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("tree");
    for n in ["Report.pdf", "re.txt", "notes.md", "a-report-2.PDF"] {
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join(n), b"x").unwrap();
    }
    let mut ix = Index::open(&t.path().join("data")).unwrap();
    let root = ix.add_root(&tree).unwrap();
    ix.scan(&root, &AtomicBool::new(false), &mut |_| {})
        .unwrap();
    ix.set_trigram_cutoff(None);
    let run = |text: &str, regex: bool| {
        ix.search(&Query {
            text: text.into(),
            regex,
            ..Default::default()
        })
        .unwrap()
    };
    let r = run("report", false);
    assert_eq!((r.total, r.plan), (2, Plan::Trigram));
    let r = run("re", false);
    assert_eq!((r.total, r.plan), (3, Plan::Scan));
    let r = run("*.pdf", false);
    assert_eq!((r.total, r.plan), (2, Plan::Trigram));
    let r = run("*d", false);
    assert_eq!((r.total, r.plan), (1, Plan::Scan));
    let r = run("rep?rt", false);
    assert_eq!((r.total, r.plan), (0, Plan::Trigram));
    let r = run("*rep?rt*", false);
    assert_eq!((r.total, r.plan), (2, Plan::Trigram));
    let r = run("^re", true);
    assert_eq!((r.total, r.plan), (2, Plan::Scan));
    ix.set_trigram_cutoff(Some(20));
    let common = ix.search(&q("report")).unwrap();
    assert_eq!((common.total, common.plan), (2, Plan::Scan));
}

fn q(text: &str) -> Query {
    Query {
        text: text.into(),
        ..Default::default()
    }
}

#[test]
fn trigram_is_used_when_the_match_is_selective() {
    let files: Vec<(String, Vec<u8>)> = (0..400)
        .map(|i| (format!("f/file-{i:04}.txt"), vec![]))
        .chain([("f/Quarterly Report.pdf".to_string(), vec![])])
        .collect();
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_slice()))
        .collect();
    let (_t, tree, data) = tree_with(&refs);
    let mut ix = Index::open(&data).unwrap();
    let root = ix.add_root(&tree).unwrap();
    ix.scan(&root, &AtomicBool::new(false), &mut |_| {})
        .unwrap();
    let r = ix.search(&q("report")).unwrap();
    assert_eq!((r.total, r.plan), (1, Plan::Trigram));
    let r = ix.search(&q("file-")).unwrap();
    assert_eq!((r.total, r.plan), (400, Plan::Scan));
    let r = ix.search(&q("file-0007")).unwrap();
    assert_eq!((r.total, r.plan), (1, Plan::Trigram));
}

fn tree_with(files: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("tree");
    for (rel, body) in files {
        let p = tree.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    let data = t.path().join("data");
    (t, tree, data)
}

#[test]
fn keyset_cursor_pages_through_all_results_in_order() {
    let files: Vec<(String, Vec<u8>)> = (0..1234)
        .map(|i| {
            (
                format!("d{}/file-{:04}.txt", i % 9, (i * 7919) % 1234),
                vec![b'x'; i % 50],
            )
        })
        .collect();
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_slice()))
        .collect();
    let (_t, tree, data) = tree_with(&refs);
    let mut ix = Index::open(&data).unwrap();
    let root = ix.add_root(&tree).unwrap();
    ix.scan(&root, &AtomicBool::new(false), &mut |_| {})
        .unwrap();
    for (sort, desc) in [(Sort::Name, false), (Sort::Size, true), (Sort::Path, false)] {
        let base = Query {
            text: "file".into(),
            sort,
            desc,
            limit: 5000,
            ..Default::default()
        };
        let all: Vec<String> = ix
            .search(&base)
            .unwrap()
            .hits
            .into_iter()
            .map(|h| h.path)
            .collect();
        assert_eq!(all.len(), 1234);
        let mut paged = Vec::new();
        let mut q = Query {
            limit: 100,
            ..base.clone()
        };
        let mut pages = 0;
        loop {
            let r = ix.search(&q).unwrap();
            assert_eq!(r.total, 1234);
            paged.extend(r.hits.into_iter().map(|h| h.path));
            pages += 1;
            match r.next {
                Some(c) => q.cursor = Some(c),
                None => break,
            }
        }
        assert_eq!(paged, all, "{sort:?}");
        assert_eq!(pages, 13);
        let offset = ix
            .search(&Query {
                offset: 1200,
                limit: 100,
                ..base.clone()
            })
            .unwrap();
        assert_eq!(offset.hits.len(), 34);
        assert_eq!(offset.hits[0].path, all[1200]);
    }
    let bad = Query {
        sort: Sort::Size,
        cursor: Some(Cursor {
            key: serde_json::json!("text"),
            path: String::new(),
        }),
        ..Default::default()
    };
    assert!(matches!(ix.search(&bad), Err(Error::Invalid(_))));
}

#[test]
fn content_index_is_optional_and_follows_limits() {
    let big = vec![b'a'; 3000];
    let (_t, tree, data) = tree_with(&[
        (
            "notes/meeting.txt",
            "Quarterly budget review with the steering committee".as_bytes(),
        ),
        (
            "notes/Über.md",
            "Die Gemüse-Preise sind gestiegen".as_bytes(),
        ),
        ("src/lib.rs", b"pub fn budget_total() -> u64 { 42 }"),
        ("bin/data.txt", b"budget\0binary"),
        ("big/large.txt", &big),
        ("photos/budget.jpg", b"budget"),
        ("node_modules/x/readme.md", b"budget"),
    ]);
    let mut ix = Index::open(&data).unwrap();
    let root = ix.add_root(&tree).unwrap();
    ix.add_exclude("node_modules").unwrap();
    let cancel = AtomicBool::new(false);
    let reps = service::index(&data, None, &cancel, &mut |_| {}).unwrap();
    assert!(reps[0].content.is_none());
    let content = |text: &str| Query {
        text: text.into(),
        content: true,
        ..Default::default()
    };
    assert_eq!(ix.search(&content("budget")).unwrap().total, 0);

    let r = ix.set_root_options(root.id, true, Some(2048)).unwrap();
    assert!(r.content && r.content_max == 2048);
    let reps = service::index(&data, None, &cancel, &mut |_| {}).unwrap();
    let c = reps[0].content.clone().unwrap();
    assert_eq!((c.indexed, c.binary, c.errors), (3, 1, 0), "{c:?}");
    assert_eq!(ix.roots().unwrap()[0].content_files, 3);

    let r = ix.search(&content("budget")).unwrap();
    assert_eq!(r.plan, Plan::Content);
    let names: Vec<&str> = r.hits.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, vec!["lib.rs", "meeting.txt"]);
    let snip = r.hits[1].snippet.clone().unwrap();
    assert!(snip.contains("\u{2}budget\u{3}"), "{snip}");
    assert_eq!(ix.search(&content("budget_total")).unwrap().total, 1);
    assert_eq!(ix.search(&content("gemuse")).unwrap().total, 1);
    assert_eq!(ix.search(&content("quart*")).unwrap().total, 1);
    assert_eq!(ix.search(&content("steering budget")).unwrap().total, 1);
    assert_eq!(ix.search(&content("steering missing")).unwrap().total, 0);
    let syntax = ix
        .search(&Query {
            text: "meeting content:committee".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(syntax.total, 1);
    assert_eq!(syntax.plan, Plan::Content);
    let syntax = ix
        .search(&Query {
            text: "notes content:committee".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(syntax.total, 0);

    fs::write(tree.join("notes/meeting.txt"), "Agenda moved to Friday").unwrap();
    let reps = service::index(&data, None, &cancel, &mut |_| {}).unwrap();
    assert_eq!(reps[0].content.as_ref().unwrap().indexed, 1);
    assert_eq!(ix.search(&content("steering")).unwrap().total, 0);
    assert_eq!(ix.search(&content("friday")).unwrap().total, 1);

    ix.set_root_options(root.id, true, Some(4096)).unwrap();
    service::index(&data, None, &cancel, &mut |_| {}).unwrap();
    assert_eq!(ix.search(&content("aaa*")).unwrap().total, 1);
    ix.set_root_options(root.id, true, Some(1024)).unwrap();
    let reps = service::index(&data, None, &cancel, &mut |_| {}).unwrap();
    assert_eq!(reps[0].content.as_ref().unwrap().removed, 1);
    assert_eq!(ix.search(&content("aaa*")).unwrap().total, 0);

    ix.set_root_options(root.id, false, None).unwrap();
    assert_eq!(ix.search(&content("friday")).unwrap().total, 0);
    assert_eq!(ix.roots().unwrap()[0].content_files, 0);
}

#[test]
fn session_two_database_is_migrated_and_searchable() {
    let t = tempfile::tempdir().unwrap();
    let data = t.path().join("data");
    fs::create_dir_all(&data).unwrap();
    {
        let c = rusqlite::Connection::open(data.join("index.db")).unwrap();
        c.execute_batch(
            "CREATE TABLE roots(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, added INTEGER NOT NULL,
               scanned INTEGER, duration_ms INTEGER, errors INTEGER NOT NULL DEFAULT 0, complete INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE excludes(pattern TEXT PRIMARY KEY);
             CREATE TABLE entries(id INTEGER PRIMARY KEY, root INTEGER NOT NULL, path TEXT NOT NULL UNIQUE,
               dir TEXT NOT NULL, name TEXT NOT NULL, lname TEXT NOT NULL, ext TEXT NOT NULL, kind INTEGER NOT NULL,
               size INTEGER NOT NULL, mtime INTEGER NOT NULL);
             CREATE TABLE saved(name TEXT PRIMARY KEY, query TEXT NOT NULL);
             CREATE TABLE recent(text TEXT PRIMARY KEY, at INTEGER NOT NULL);
             INSERT INTO roots(id, path, added, scanned, complete) VALUES (1, '/old', 1, 1, 1);
             INSERT INTO entries(root, path, dir, name, lname, ext, kind, size, mtime)
               VALUES (1, '/old/Quarterly Report.pdf', '/old', 'Quarterly Report.pdf', 'quarterly report.pdf', 'pdf', 0, 5, 1),
                      (1, '/old/notes.txt', '/old', 'notes.txt', 'notes.txt', 'txt', 0, 5, 1);",
        )
        .unwrap();
    }
    let mut ix = Index::open(&data).unwrap();
    ix.set_trigram_cutoff(None);
    let r = ix
        .search(&Query {
            text: "report".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!((r.total, r.plan), (1, Plan::Trigram));
    let root = ix.roots().unwrap().remove(0);
    assert!(!root.content);
    assert_eq!(root.content_max, 1 << 20);
    assert!(ix.settings().unwrap().watch);
    drop(ix);
    let ix = Index::open(&data).unwrap();
    assert_eq!(ix.search(&Query::default()).unwrap().total, 2);
}

#[test]
fn settings_round_trip() {
    let t = tempfile::tempdir().unwrap();
    let ix = Index::open(t.path()).unwrap();
    assert!(ix.settings().unwrap().watch);
    assert!(!ix.set_settings(&Settings { watch: false }).unwrap().watch);
    assert!(!Index::open(t.path()).unwrap().settings().unwrap().watch);
}

#[test]
fn interrupted_bulk_load_is_repaired_by_the_next_scan() {
    let (_t, tree, data) = tree_with(&[("a/Quarterly Report.pdf", b"x"), ("a/notes.txt", b"x")]);
    let mut ix = Index::open(&data).unwrap();
    ix.set_trigram_cutoff(None);
    let root = ix.add_root(&tree).unwrap();
    ix.scan(&root, &AtomicBool::new(false), &mut |_| {})
        .unwrap();
    assert_eq!(
        ix.search(&Query {
            text: "report".into(),
            ..Default::default()
        })
        .unwrap()
        .total,
        1
    );
    {
        let c = rusqlite::Connection::open(data.join("index.db")).unwrap();
        c.execute_batch(
            "INSERT INTO names_fts(names_fts) VALUES ('delete-all');
             INSERT INTO fts_paused(root) VALUES (1);",
        )
        .unwrap();
    }
    let report = Query {
        text: "report".into(),
        ..Default::default()
    };
    assert_eq!(ix.search(&report).unwrap().total, 0);
    let rep = ix
        .scan(&root, &AtomicBool::new(false), &mut |_| {})
        .unwrap();
    assert_eq!(rep.added + rep.removed, 0);
    let r = ix.search(&report).unwrap();
    assert_eq!((r.total, r.plan), (1, Plan::Trigram));
    ix.set_trigram(false);
    assert_eq!(ix.search(&report).unwrap().total, 1);
}

#[test]
fn content_prefix_is_parsed_without_breaking_multibyte_names() {
    use opensearch_core::query::split_content;
    assert_eq!(
        split_content("report content:budget 2027"),
        ("report".into(), Some("budget 2027".into()))
    );
    assert_eq!(
        split_content("CONTENT: x"),
        (String::new(), Some("x".into()))
    );
    assert_eq!(split_content("ıııı content"), ("ıııı content".into(), None));
    assert_eq!(split_content("conténu:x"), ("conténu:x".into(), None));
}

#[test]
fn fresh_index_opened_from_many_threads_at_once() {
    for _ in 0..20 {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("data");
        let gate = std::sync::Arc::new(std::sync::Barrier::new(8));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let dir = dir.clone();
                let gate = gate.clone();
                std::thread::spawn(move || {
                    gate.wait();
                    let ix = Index::open(&dir).map_err(|e| e.to_string())?;
                    ix.stats()
                        .and(ix.settings())
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
    }
}
