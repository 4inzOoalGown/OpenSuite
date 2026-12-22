use opensearch_core::notify::event::{CreateKind, Flag};
use opensearch_core::notify::{self, Event, EventKind};
use opensearch_core::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

struct Fx {
    _t: tempfile::TempDir,
    data: PathBuf,
    tree: PathBuf,
}

fn write(p: &Path, body: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

fn fx() -> Fx {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("tree");
    write(&tree.join("docs/Report 2026.pdf"), b"pdf");
    write(&tree.join("docs/notes.txt"), b"notes");
    write(&tree.join("src/main.rs"), b"fn main() {}");
    write(&tree.join("photos/2026/IMG_0001.jpg"), b"jpg1");
    write(&tree.join("photos/2026/IMG_0002.jpg"), b"jpg2");
    let data = t.path().join("data");
    let ix = Index::open(&data).unwrap();
    ix.add_root(&tree).unwrap();
    Fx { data, tree, _t: t }
}

fn index(f: &Fx) {
    service::index(&f.data, None, &AtomicBool::new(false), &mut |_| {}).unwrap();
}

fn opts(backend: Backend) -> WatchOptions {
    WatchOptions {
        debounce: Duration::from_millis(100),
        backend,
        retry: Duration::from_millis(200),
        ..Default::default()
    }
}

fn start(f: &Fx, backend: Backend) -> Watcher {
    let w = Watcher::start(&f.data, opts(backend), None).unwrap();
    assert!(w.wait_idle(WAIT), "initial reconcile: {:?}", w.status());
    w
}

fn search(f: &Fx, q: Query) -> Results {
    Index::open(&f.data).unwrap().search(&q).unwrap()
}

fn count(f: &Fx, text: &str) -> u64 {
    search(
        f,
        Query {
            text: text.into(),
            ..Default::default()
        },
    )
    .total
}

fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let t = Instant::now();
    while t.elapsed() < WAIT {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out waiting for {what}");
}

fn hit(f: &Fx, text: &str) -> Option<Hit> {
    search(
        f,
        Query {
            text: text.into(),
            ..Default::default()
        },
    )
    .hits
    .into_iter()
    .next()
}

#[test]
fn watcher_applies_create_modify_delete_and_rename() {
    let f = fx();
    index(&f);
    let w = start(&f, Backend::Native);
    assert_eq!(w.status().roots[0].state, watch::RootState::Watching);

    write(&f.tree.join("docs/fresh.txt"), b"new");
    until("created file", || count(&f, "fresh") == 1);

    let deep = f.tree.join("newdir/a/b");
    fs::create_dir_all(&deep).unwrap();
    for i in 0..5 {
        fs::write(deep.join(format!("deep-{i}.txt")), b"x").unwrap();
    }
    until("new folder tree", || {
        count(&f, "deep-") == 5 && count(&f, "newdir/a/b") >= 5
    });

    fs::write(f.tree.join("src/main.rs"), b"abc").unwrap();
    until("size update", || {
        hit(&f, "main.rs").is_some_and(|h| h.size == 3)
    });

    fs::remove_file(f.tree.join("docs/notes.txt")).unwrap();
    until("deleted file", || count(&f, "notes") == 0);

    fs::rename(
        f.tree.join("docs/Report 2026.pdf"),
        f.tree.join("docs/Summary 2026.pdf"),
    )
    .unwrap();
    until("renamed file", || {
        count(&f, "summary") == 1 && count(&f, "report") == 0
    });
    let h = hit(&f, "summary").unwrap();
    assert_eq!(
        (h.ext.as_str(), h.dir.clone()),
        ("pdf", f.tree.join("docs").to_string_lossy().into_owned())
    );

    fs::rename(f.tree.join("photos"), f.tree.join("pictures")).unwrap();
    until("renamed folder and children", || {
        count(&f, "pictures/2026") == 3 && count(&f, "photos") == 0
    });
    let img = hit(&f, "img_0001").unwrap();
    assert_eq!(
        img.path,
        f.tree
            .join("pictures")
            .join("2026")
            .join("IMG_0001.jpg")
            .to_string_lossy()
    );
    if cfg!(target_os = "linux") {
        assert!(w.status().totals.renamed >= 1, "{:?}", w.status());
    }

    write(&f.tree.join("pictures/2026/after-rename.jpg"), b"x");
    until("file in renamed folder", || {
        count(&f, "pictures/2026/after-rename") == 1
    });

    fs::remove_dir_all(f.tree.join("pictures")).unwrap();
    until("deleted folder", || {
        count(&f, "img") == 0 && count(&f, "pictures") == 0
    });

    let st = w.stop();
    assert!(!st.running);
    assert!(st.batches >= 7, "{st:?}");
    assert!(st.last_update.is_some());
    assert_eq!(st.pending, 0);
}

#[test]
fn excluded_paths_are_ignored_by_the_watcher() {
    let f = fx();
    let mut ix = Index::open(&f.data).unwrap();
    ix.add_exclude("node_modules").unwrap();
    ix.add_exclude("*.tmp").unwrap();
    index(&f);
    let w = start(&f, Backend::Native);
    write(&f.tree.join("node_modules/pkg/index.js"), b"x");
    write(&f.tree.join("docs/download.tmp"), b"x");
    write(&f.tree.join("docs/sentinel.txt"), b"x");
    until("sentinel", || count(&f, "sentinel") == 1);
    assert!(w.wait_idle(WAIT));
    assert_eq!(count(&f, "index.js"), 0);
    assert_eq!(count(&f, "node_modules"), 0);
    assert_eq!(count(&f, "download"), 0);
    fs::rename(
        f.tree.join("docs/sentinel.txt"),
        f.tree.join("docs/sentinel.tmp"),
    )
    .unwrap();
    until("renamed into an excluded name", || {
        count(&f, "sentinel") == 0
    });
    drop(w);
}

#[test]
fn starting_the_watcher_reconciles_offline_changes() {
    let f = fx();
    index(&f);
    fs::remove_file(f.tree.join("docs/notes.txt")).unwrap();
    write(&f.tree.join("docs/offline.txt"), b"x");
    assert_eq!(count(&f, "notes"), 1);
    let w = start(&f, Backend::Native);
    assert_eq!(count(&f, "notes"), 0);
    assert_eq!(count(&f, "offline"), 1);
    let st = w.status();
    assert_eq!(st.totals.rescans, 1);
    assert_eq!((st.totals.added, st.totals.removed), (1, 1), "{st:?}");
}

#[test]
fn overflow_and_watcher_errors_trigger_a_reconciliation_rescan() {
    let f = fx();
    index(&f);
    let w = start(&f, Backend::Manual);
    write(&f.tree.join("docs/missed-1.txt"), b"x");
    fs::remove_file(f.tree.join("src/main.rs")).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(w.wait_idle(WAIT));
    assert_eq!(
        count(&f, "missed"),
        0,
        "manual backend sees nothing by itself"
    );

    let overflow = Event::new(EventKind::Other).set_flag(Flag::Rescan);
    w.feed(Ok(vec![DebouncedEvent::new(overflow, Instant::now())]));
    until("overflow rescan", || {
        count(&f, "missed") == 1 && count(&f, "main.rs") == 0
    });
    assert!(w.wait_idle(WAIT));
    assert_eq!(w.status().totals.rescans, 2);

    write(&f.tree.join("docs/missed-2.txt"), b"x");
    w.feed(Err(vec![
        notify::Error::generic("queue overflow").add_path(f.tree.join("docs"))
    ]));
    until("error rescan", || count(&f, "missed") == 2);
    assert!(w.wait_idle(WAIT));
    let st = w.status();
    assert_eq!(st.totals.rescans, 3);
    assert_eq!(st.errors, 1);
    assert!(st.error_samples[0].contains("queue overflow"), "{st:?}");

    let created = f.tree.join("docs/fed.txt");
    write(&created, b"x");
    w.feed(Ok(vec![DebouncedEvent::new(
        Event::new(EventKind::Create(CreateKind::File)).add_path(created),
        Instant::now(),
    )]));
    until("fed create event", || count(&f, "fed.txt") == 1);
    assert_eq!(w.status().totals.rescans, 3);
}

#[test]
fn reconcile_waits_for_a_running_index_and_retries() {
    let f = fx();
    index(&f);
    let ix = Index::open(&f.data).unwrap();
    let lock = ix.lock_scan().unwrap();
    write(&f.tree.join("docs/later.txt"), b"x");
    let w = Watcher::start(&f.data, opts(Backend::Manual), None).unwrap();
    until("waiting state", || {
        w.status()
            .roots
            .first()
            .is_some_and(|r| r.state == watch::RootState::Waiting)
    });
    assert!(w.status().busy);
    assert_eq!(count(&f, "later"), 0);
    drop(lock);
    until("retried reconcile", || count(&f, "later") == 1);
    assert!(w.wait_idle(WAIT));
}

#[test]
fn searches_stay_fast_while_the_watcher_applies_many_changes() {
    let f = fx();
    index(&f);
    let w = start(&f, Backend::Native);
    let bulk = f.tree.join("bulk");
    fs::create_dir_all(&bulk).unwrap();
    let writer = {
        let bulk = bulk.clone();
        std::thread::spawn(move || {
            for i in 0..3000 {
                fs::write(bulk.join(format!("bulk-{i:05}.txt")), b"x").unwrap();
            }
        })
    };
    let mut slowest = Duration::ZERO;
    let t = Instant::now();
    while count(&f, "bulk-") < 3000 && t.elapsed() < WAIT {
        let s = Instant::now();
        search(
            &f,
            Query {
                text: "bulk-".into(),
                ..Default::default()
            },
        );
        slowest = slowest.max(s.elapsed());
    }
    writer.join().unwrap();
    until("all bulk files", || count(&f, "bulk-") == 3000);
    assert!(
        slowest < Duration::from_secs(2),
        "slowest search {slowest:?}"
    );
    let t = w.status().totals;
    assert!(t.added + t.updated + t.rescans > 0, "{t:?}");
}

#[test]
fn content_follows_file_changes_while_watching() {
    let f = fx();
    let ix = Index::open(&f.data).unwrap();
    let root = ix.roots().unwrap().remove(0);
    ix.set_root_options(root.id, true, None).unwrap();
    index(&f);
    let w = start(&f, Backend::Native);
    let content = |text: &str| {
        search(
            &f,
            Query {
                text: text.into(),
                content: true,
                ..Default::default()
            },
        )
        .total
    };
    write(
        &f.tree.join("docs/minutes.md"),
        b"Decision: migrate the archive",
    );
    until("content of new file", || content("archive") == 1);
    fs::write(f.tree.join("docs/minutes.md"), b"Decision postponed").unwrap();
    until("content of changed file", || {
        content("postponed") == 1 && content("archive") == 0
    });
    fs::rename(
        f.tree.join("docs/minutes.md"),
        f.tree.join("docs/decisions.md"),
    )
    .unwrap();
    until("content kept after rename", || {
        search(
            &f,
            Query {
                text: "decisions content:postponed".into(),
                ..Default::default()
            },
        )
        .total
            == 1
    });
    fs::remove_file(f.tree.join("docs/decisions.md")).unwrap();
    until("content removed with file", || content("postponed") == 0);
    drop(w);
}

#[cfg(unix)]
#[test]
fn unreadable_new_folder_is_counted_as_skipped() {
    use std::os::unix::fs::PermissionsExt;
    let f = fx();
    index(&f);
    let w = start(&f, Backend::Native);
    let locked = f.tree.join("locked");
    let staging = f.tree.parent().unwrap().join("staging");
    write(&staging.join("secret.txt"), b"x");
    fs::set_permissions(&staging, fs::Permissions::from_mode(0o300)).unwrap();
    let readable = fs::read_dir(&staging).is_ok();
    fs::rename(&staging, &locked).unwrap();
    until("locked folder entry", || count(&f, "locked") >= 1);
    assert!(w.wait_idle(WAIT));
    let st = w.status();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        eprintln!("running with privileges that ignore permissions; skipped count not checked");
    } else {
        assert!(st.totals.skipped >= 1, "{st:?}");
        assert_eq!(count(&f, "secret"), 0);
    }
}
