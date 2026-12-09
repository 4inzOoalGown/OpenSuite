use opensearch_core::walk::{Entry, Visit};
use opensearch_core::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

struct Fx {
    _t: tempfile::TempDir,
    data: PathBuf,
    tree: PathBuf,
}

fn write(p: &Path, bytes: usize) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, vec![b'x'; bytes]).unwrap();
}

fn fx() -> Fx {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("tree");
    write(&tree.join("docs/Report 2026.pdf"), 1200);
    write(&tree.join("docs/notes.txt"), 10);
    write(&tree.join("docs/Über Uns.md"), 30);
    write(&tree.join("src/main.rs"), 500);
    write(&tree.join("src/lib.rs"), 800);
    write(&tree.join("photos/2026/IMG_0001.JPG"), 5000);
    write(&tree.join("photos/2026/IMG_0002.jpg"), 7000);
    write(&tree.join("node_modules/pkg/index.js"), 50);
    Fx {
        data: t.path().join("data"),
        tree,
        _t: t,
    }
}

fn no_progress(_: &ScanProgress) {}

fn scan(ix: &mut Index) -> ScanReport {
    let r = ix.roots().unwrap().remove(0);
    ix.scan(&r, &AtomicBool::new(false), &mut no_progress)
        .unwrap()
}

fn q(text: &str) -> Query {
    Query {
        text: text.into(),
        ..Default::default()
    }
}

fn names(r: &Results) -> Vec<String> {
    r.hits.iter().map(|h| h.name.clone()).collect()
}

#[test]
fn index_then_search_with_filters_and_sorting() {
    let f = fx();
    let mut ix = Index::open(&f.data).unwrap();
    ix.add_root(&f.tree).unwrap();
    let rep = scan(&mut ix);
    assert_eq!(rep.added, 14, "{rep:?}");
    assert_eq!(rep.errors, 0);

    assert_eq!(
        names(&ix.search(&q("report")).unwrap()),
        vec!["Report 2026.pdf"]
    );
    assert_eq!(names(&ix.search(&q("über")).unwrap()), vec!["Über Uns.md"]);
    assert_eq!(
        names(&ix.search(&q("img jpg")).unwrap()),
        vec!["IMG_0001.JPG", "IMG_0002.jpg"]
    );
    assert_eq!(
        names(&ix.search(&q("*.rs")).unwrap()),
        vec!["lib.rs", "main.rs"]
    );
    assert_eq!(names(&ix.search(&q("photos/2026")).unwrap()).len(), 3);
    assert_eq!(names(&ix.search(&q("photos\\2026")).unwrap()).len(), 3);

    let jpg = Query {
        exts: vec![".JPG".into()],
        ..Default::default()
    };
    assert_eq!(ix.search(&jpg).unwrap().total, 2);
    let big = Query {
        min_size: Some(1000),
        sort: Sort::Size,
        desc: true,
        ..Default::default()
    };
    assert_eq!(
        names(&ix.search(&big).unwrap()),
        vec!["IMG_0002.jpg", "IMG_0001.JPG", "Report 2026.pdf"]
    );
    let small = Query {
        max_size: Some(30),
        kind: Some(Kind::File),
        ..Default::default()
    };
    assert_eq!(ix.search(&small).unwrap().total, 2);
    let dirs = Query {
        kind: Some(Kind::Dir),
        ..Default::default()
    };
    assert_eq!(ix.search(&dirs).unwrap().total, 6);

    let future = Query {
        after: Some(4_000_000_000),
        ..Default::default()
    };
    assert_eq!(ix.search(&future).unwrap().total, 0);
    let past = Query {
        before: Some(4_000_000_000),
        kind: Some(Kind::File),
        ..Default::default()
    };
    assert_eq!(ix.search(&past).unwrap().total, 8);

    let page = Query {
        kind: Some(Kind::File),
        limit: 3,
        offset: 3,
        ..Default::default()
    };
    let r = ix.search(&page).unwrap();
    assert_eq!((r.total, r.hits.len(), r.offset), (8, 3, 3));
}

#[test]
fn regex_search_and_invalid_regex() {
    let f = fx();
    let mut ix = Index::open(&f.data).unwrap();
    ix.add_root(&f.tree).unwrap();
    scan(&mut ix);
    let re = Query {
        text: r"^img_\d{4}\.jpg$".into(),
        regex: true,
        ..Default::default()
    };
    assert_eq!(ix.search(&re).unwrap().total, 2);
    let bad = Query {
        text: "(".into(),
        regex: true,
        ..Default::default()
    };
    assert!(matches!(ix.search(&bad), Err(Error::Invalid(_))));
}

#[test]
fn added_deleted_renamed_and_modified_files_are_tracked() {
    let f = fx();
    let mut ix = Index::open(&f.data).unwrap();
    ix.add_root(&f.tree).unwrap();
    scan(&mut ix);

    let again = scan(&mut ix);
    assert_eq!((again.added, again.updated, again.removed), (0, 0, 0));

    fs::rename(
        f.tree.join("docs/notes.txt"),
        f.tree.join("docs/minutes.txt"),
    )
    .unwrap();
    fs::remove_file(f.tree.join("src/lib.rs")).unwrap();
    write(&f.tree.join("src/new.rs"), 1);
    fs::write(f.tree.join("src/main.rs"), b"changed size").unwrap();
    fs::rename(f.tree.join("photos"), f.tree.join("pictures")).unwrap();
    let r = scan(&mut ix);
    assert_eq!(r.removed, 1 + 1 + 4, "{r:?}");
    assert_eq!(r.added, 1 + 1 + 4, "{r:?}");
    assert!((1..=4).contains(&r.updated), "{r:?}");
    let main = ix.search(&q("main.rs")).unwrap();
    assert_eq!(main.hits[0].size, 12);

    assert_eq!(ix.search(&q("notes")).unwrap().total, 0);
    assert_eq!(ix.search(&q("minutes")).unwrap().total, 1);
    assert_eq!(ix.search(&q("lib.rs")).unwrap().total, 0);
    assert_eq!(ix.search(&q("pictures/2026")).unwrap().total, 3);
    assert_eq!(ix.search(&q("photos")).unwrap().total, 0);
    let main = ix.search(&q("main.rs")).unwrap().hits.remove(0);
    assert_eq!(main.size, 12);
}

#[test]
fn index_survives_reopening() {
    let f = fx();
    {
        let mut ix = Index::open(&f.data).unwrap();
        ix.add_root(&f.tree).unwrap();
        scan(&mut ix);
        ix.save_search(
            "Photos",
            &Query {
                exts: vec!["jpg".into()],
                ..Default::default()
            },
        )
        .unwrap();
        ix.remember("report").unwrap();
        ix.remember("img").unwrap();
    }
    let ix = Index::open(&f.data).unwrap();
    assert_eq!(ix.search(&q("report")).unwrap().total, 1);
    let roots = ix.roots().unwrap();
    assert_eq!((roots[0].files, roots[0].dirs), (8, 6));
    assert!(roots[0].complete && roots[0].scanned.is_some());
    assert_eq!(ix.saved().unwrap()[0].query.exts, vec!["jpg"]);
    assert_eq!(ix.recent().unwrap(), vec!["img", "report"]);
    assert!(ix.stats().unwrap().index_bytes > 0);
}

#[test]
fn exclusions_skip_names_and_paths_and_purge_existing_entries() {
    let f = fx();
    let mut ix = Index::open(&f.data).unwrap();
    ix.add_root(&f.tree).unwrap();
    scan(&mut ix);
    assert_eq!(ix.search(&q("index.js")).unwrap().total, 1);
    let purged = ix.add_exclude("node_modules").unwrap();
    assert_eq!(purged, 3);
    assert_eq!(ix.search(&q("index.js")).unwrap().total, 0);
    ix.add_exclude(&f.tree.join("photos").to_string_lossy())
        .unwrap();
    assert_eq!(ix.search(&q("img")).unwrap().total, 0);
    ix.add_exclude("*.TXT").unwrap();
    let r = scan(&mut ix);
    assert_eq!(r.added, 0, "{r:?}");
    assert_eq!(ix.search(&q("notes")).unwrap().total, 0);
    ix.remove_exclude("*.TXT").unwrap();
    scan(&mut ix);
    assert_eq!(ix.search(&q("notes")).unwrap().total, 1);
    assert!(matches!(
        ix.remove_exclude("nothing"),
        Err(Error::NotFound(_))
    ));
}

#[cfg(unix)]
#[test]
fn symlink_loops_are_not_followed() {
    let f = fx();
    std::os::unix::fs::symlink(&f.tree, f.tree.join("docs/loop")).unwrap();
    std::os::unix::fs::symlink(f.tree.join("src"), f.tree.join("src/self")).unwrap();
    let mut ix = Index::open(&f.data).unwrap();
    ix.add_root(&f.tree).unwrap();
    let r = scan(&mut ix);
    assert_eq!(r.added, 16, "{r:?}");
    let links = Query {
        kind: Some(Kind::Link),
        ..Default::default()
    };
    assert_eq!(ix.search(&links).unwrap().total, 2);
}

#[cfg(unix)]
#[test]
fn unreadable_folder_is_reported_and_the_rest_indexed() {
    use std::os::unix::fs::PermissionsExt;
    let f = fx();
    let locked = f.tree.join("locked");
    write(&locked.join("secret.txt"), 3);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let readable = fs::read_dir(&locked).is_ok();
    let mut ix = Index::open(&f.data).unwrap();
    ix.add_root(&f.tree).unwrap();
    let r = scan(&mut ix);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(ix.search(&q("report")).unwrap().total, 1);
    if readable {
        eprintln!("running with privileges that ignore permissions; injected errors are tested separately");
    } else {
        assert_eq!(r.errors, 1, "{r:?}");
        assert!(r.error_samples[0].contains("locked"));
    }
}

struct Faulty;

impl Walker for Faulty {
    fn walk(
        &self,
        root: &Path,
        _skip: &dyn Fn(&Path, &str) -> bool,
        visit: &mut dyn FnMut(Visit) -> bool,
    ) {
        visit(Visit::Error(
            root.join("denied"),
            std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        ));
        visit(Visit::Entry(Entry {
            path: root.join("ok.txt"),
            kind: Kind::File,
            size: 1,
            mtime: 1,
        }));
    }
}

#[test]
fn walker_errors_are_counted_without_stopping() {
    let f = fx();
    let mut ix = Index::open(&f.data).unwrap();
    let root = ix.add_root(&f.tree).unwrap();
    let r = ix
        .scan_with(&Faulty, &root, &AtomicBool::new(false), &mut no_progress)
        .unwrap();
    assert_eq!((r.errors, r.added), (1, 1));
    assert!(r.error_samples[0].contains("denied"));
    assert_eq!(ix.roots().unwrap()[0].errors, 1);
}

#[test]
fn cancelled_scan_keeps_existing_entries() {
    let f = fx();
    let mut ix = Index::open(&f.data).unwrap();
    let root = ix.add_root(&f.tree).unwrap();
    scan(&mut ix);
    fs::remove_file(f.tree.join("docs/notes.txt")).unwrap();
    let r = ix
        .scan(&root, &AtomicBool::new(true), &mut no_progress)
        .unwrap();
    assert!(r.cancelled);
    assert_eq!(r.removed, 0);
    assert_eq!(ix.search(&q("notes")).unwrap().total, 1);
    assert!(!ix.roots().unwrap()[0].complete);
}

#[test]
fn overlapping_and_missing_roots_are_rejected() {
    let f = fx();
    let ix = Index::open(&f.data).unwrap();
    ix.add_root(&f.tree.join("docs")).unwrap();
    assert!(matches!(ix.add_root(&f.tree), Err(Error::Invalid(_))));
    assert!(matches!(
        ix.add_root(&f.tree.join("docs")),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        ix.add_root(&f.tree.join("nope")),
        Err(Error::NotADirectory(_))
    ));
    ix.add_root(&f.tree.join("src")).unwrap();
    assert_eq!(ix.roots().unwrap().len(), 2);
}

#[test]
fn removing_a_root_removes_its_entries() {
    let f = fx();
    let mut ix = Index::open(&f.data).unwrap();
    let docs = ix.add_root(&f.tree.join("docs")).unwrap();
    let src = ix.add_root(&f.tree.join("src")).unwrap();
    for r in [&docs, &src] {
        ix.scan(r, &AtomicBool::new(false), &mut no_progress)
            .unwrap();
    }
    assert_eq!(ix.search(&Query::default()).unwrap().total, 5);
    let only_src = Query {
        root: Some(src.id),
        ..Default::default()
    };
    assert_eq!(ix.search(&only_src).unwrap().total, 2);
    ix.remove_root(docs.id).unwrap();
    assert_eq!(ix.search(&Query::default()).unwrap().total, 2);
}

#[test]
fn second_indexing_run_is_refused_while_one_is_active() {
    let f = fx();
    let ix = Index::open(&f.data).unwrap();
    let other = Index::open(&f.data).unwrap();
    let _held = ix.lock_scan().unwrap();
    assert!(matches!(other.lock_scan(), Err(Error::Busy(_))));
}

#[test]
fn service_dispatch_round_trip() {
    let f = fx();
    let c = AtomicBool::new(false);
    let call = |cmd: &str, args: serde_json::Value| {
        service::dispatch(&f.data, cmd, &args, &c, &mut |_| {})
    };
    let st = call("add_root", serde_json::json!({"path": f.tree})).unwrap();
    assert_eq!(st["roots"].as_array().unwrap().len(), 1);
    let reps = call("index", serde_json::json!({})).unwrap();
    assert_eq!(reps[0]["added"], 14);
    let r = call(
        "search",
        serde_json::json!({"query": {"text": "report", "sort": "size"}, "remember": true}),
    )
    .unwrap();
    assert_eq!(r["total"], 1);
    assert_eq!(r["hits"][0]["kind"], "file");
    assert_eq!(
        call("get_status", serde_json::json!({})).unwrap()["recent"][0],
        "report"
    );
    let e = call("search", serde_json::json!({"query": {"sort": "colour"}})).unwrap_err();
    assert!(e.to_string().contains("argument query"), "{e}");
    assert!(call("nope", serde_json::json!({})).is_err());
    let path = r["hits"][0]["path"].as_str().unwrap();
    assert!(service::indexed_path(&f.data, path).is_ok());
    assert!(service::indexed_path(&f.data, "/etc/passwd").is_err());
}
