use openclean_core::{analyze, Category, Error, Options, Store};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

fn write(p: &Path, data: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

fn age(p: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86400);
    fs::File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(t)
        .unwrap();
}

fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn base() -> Options {
    Options {
        temp: false,
        cache: false,
        temp_dirs: vec![],
        cache_dirs: vec![],
        large_min: 1 << 20,
        dupe_min: 1,
        ..Options::default()
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[test]
fn temp_items_respect_minimum_age_and_aggregate_folders() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("old.log"), b"old");
    age(&tmp.join("old.log"), 10);
    write(&tmp.join("fresh.log"), b"fresh");
    write(&tmp.join("build-1/a.o"), &[1; 100]);
    write(&tmp.join("build-1/sub/b.o"), &[2; 50]);
    age(&tmp.join("build-1/a.o"), 5);
    age(&tmp.join("build-1/sub/b.o"), 5);
    write(&tmp.join("build-2/c.o"), &[3; 10]);
    age(&tmp.join("build-2/c.o"), 5);
    write(&tmp.join("build-2/d.o"), &[4; 10]);
    fs::create_dir_all(tmp.join("empty")).unwrap();

    let a = analyze(
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            ..base()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    let mut got: Vec<(String, u64, u64, bool)> = a
        .items
        .iter()
        .map(|i| {
            (
                Path::new(&i.path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                i.size,
                i.files,
                i.folder,
            )
        })
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            ("build-1".into(), 150, 2, true),
            ("old.log".into(), 3, 1, false)
        ]
    );
    let sum = a
        .summary
        .iter()
        .find(|s| s.category == Category::Temp)
        .unwrap();
    assert_eq!((sum.count, sum.bytes, sum.reclaimable), (2, 153, 153));
}

#[test]
fn protected_locations_are_never_listed() {
    let t = tempfile::tempdir().unwrap();
    let cache = t.path().join("cache");
    write(&cache.join("thumbnails/x.bin"), b"x");
    write(&cache.join(".ssh/id_test"), b"not a real key");
    write(&cache.join("google/chrome/User Data/Default/Cookies"), b"c");
    write(&cache.join("mozilla/firefox/profile/places.sqlite"), b"p");
    let a = analyze(
        &Options {
            cache: true,
            cache_dirs: vec![s(&cache), "/etc".into()],
            ..base()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    let names: Vec<String> = a.items.iter().map(|i| i.path.clone()).collect();
    assert_eq!(names, vec![s(&cache.join("thumbnails"))]);
    assert!(a.protected_skipped >= 3, "{}", a.protected_skipped);
    assert!(openclean_core::protected(Path::new("C:\\Windows\\System32")).is_some());
    assert!(openclean_core::protected(Path::new(
        "C:\\Users\\a\\AppData\\Roaming\\Microsoft\\Credentials\\x"
    ))
    .is_some());
    assert!(
        openclean_core::protected(Path::new("/home/a/.config/google-chrome/Default")).is_some()
    );
    assert!(openclean_core::protected(Path::new("/home/a/Downloads/setup.iso")).is_none());
}

#[test]
fn documents_inside_temp_folders_are_counted() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("export/report.docx"), b"d");
    write(&tmp.join("export/x.bin"), b"b");
    age(&tmp.join("export/report.docx"), 9);
    age(&tmp.join("export/x.bin"), 9);
    let a = analyze(
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            ..base()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(a.items.len(), 1);
    assert_eq!(a.items[0].documents, 1);
}

#[test]
fn duplicates_are_verified_by_content_and_hardlinks_are_not_copies() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("files");
    let big = noise(7, 200_000);
    write(&r.join("a/photo.raw"), &big);
    write(&r.join("b/photo copy.raw"), &big);
    write(&r.join("c/photo.raw"), &big);
    let mut tail = big.clone();
    *tail.last_mut().unwrap() ^= 0xff;
    write(&r.join("d/same-head.raw"), &tail);
    write(&r.join("e/small.bin"), b"tiny but equal");
    write(&r.join("e/small2.bin"), b"tiny but equal");
    write(&r.join("e/other.bin"), b"tiny but other");
    #[cfg(unix)]
    fs::hard_link(r.join("a/photo.raw"), r.join("a/hardlink.raw")).unwrap();

    let a = analyze(
        &Options {
            dupe_roots: vec![s(&r)],
            ..base()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(a.groups.len(), 2);
    let g = &a.groups[0];
    assert_eq!(g.size, 200_000);
    assert_eq!(g.items.len(), 3);
    let paths: Vec<&str> = g
        .items
        .iter()
        .map(|id| a.items.iter().find(|i| i.id == *id).unwrap().path.as_str())
        .collect();
    assert!(paths.iter().all(|p| !p.contains("same-head")), "{paths:?}");
    assert_eq!(a.groups[1].items.len(), 2);
    let sum = a
        .summary
        .iter()
        .find(|s| s.category == Category::Duplicate)
        .unwrap();
    assert_eq!(sum.reclaimable, 2 * 200_000 + 14);
}

#[test]
fn large_files_and_excludes() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("home");
    write(&r.join("video.mkv"), &vec![0; 3 << 20]);
    write(&r.join("disk.img"), &vec![0; 2 << 20]);
    write(&r.join("keep/archive.zip"), &vec![0; 2 << 20]);
    write(&r.join("small.bin"), &vec![0; 1000]);
    let a = analyze(
        &Options {
            large_roots: vec![s(&r)],
            excludes: vec!["*.img".into(), s(&r.join("keep"))],
            ..base()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    let names: Vec<_> = a.items.iter().map(|i| (i.category, i.size)).collect();
    assert_eq!(names, vec![(Category::Large, 3 << 20)]);
    assert_eq!(a.items[0].documents, 1);
    let sum = a
        .summary
        .iter()
        .find(|s| s.category == Category::Large)
        .unwrap();
    assert_eq!(sum.reclaimable, 0);
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("root");
    let outside = t.path().join("outside");
    write(&outside.join("big.bin"), &vec![1; 2 << 20]);
    fs::create_dir_all(&r).unwrap();
    std::os::unix::fs::symlink(&outside, r.join("link")).unwrap();
    std::os::unix::fs::symlink(outside.join("big.bin"), r.join("file-link")).unwrap();
    let a = analyze(
        &Options {
            large_roots: vec![s(&r)],
            dupe_roots: vec![s(&r)],
            ..base()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    assert!(a.items.is_empty());
}

#[test]
fn cancelled_analysis_stops() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("x"), b"x");
    let stop = AtomicBool::new(true);
    let r = analyze(
        &Options {
            large_roots: vec![s(t.path())],
            ..base()
        },
        &stop,
        &mut |_, _| {},
    );
    assert!(matches!(r, Err(Error::Cancelled)));
}

struct Fx {
    _t: tempfile::TempDir,
    data: PathBuf,
    files: PathBuf,
    store: Store,
}

fn dupes_fixture() -> (Fx, openclean_core::Analysis) {
    let t = tempfile::tempdir().unwrap();
    let files = t.path().join("files");
    let data = t.path().join("data");
    let body = noise(3, 70_000);
    for n in ["one", "two", "three"] {
        write(&files.join(n).join("setup.bin"), &body);
    }
    let store = Store::open(&data).unwrap();
    let a = analyze(
        &Options {
            dupe_roots: vec![s(&files)],
            ..base()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    store.save_analysis(&a).unwrap();
    (
        Fx {
            _t: t,
            data,
            files,
            store,
        },
        a,
    )
}

#[test]
fn clean_keeps_one_copy_and_restore_puts_files_back() {
    let (fx, a) = dupes_fixture();
    let ids = a.groups[0].items.clone();
    assert_eq!(ids.len(), 3);
    let all = fx.store.clean(&a.id, &ids, &never(), &mut |_, _| {});
    assert!(matches!(all, Err(Error::Refused(_))), "{all:?}");
    for n in ["one", "two", "three"] {
        assert!(fx.files.join(n).join("setup.bin").exists());
    }

    let r = fx
        .store
        .clean(&a.id, &ids[1..], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!((r.moved, r.bytes, r.failed.len()), (2, 140_000, 0));
    assert!(fx.files.join("one/setup.bin").exists());
    assert!(!fx.files.join("three/setup.bin").exists());
    assert!(!fx.files.join("two/setup.bin").exists());
    let batches = fx.store.batches().unwrap();
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0].bytes(), 140_000);
    for e in &batches[0].entries {
        assert!(fx.data.join(&e.stored).exists());
    }

    let back = fx.store.restore(&batches[0].id).unwrap();
    assert_eq!((back.moved, back.failed.len()), (2, 0));
    let body = noise(3, 70_000);
    for n in ["one", "two", "three"] {
        assert_eq!(fs::read(fx.files.join(n).join("setup.bin")).unwrap(), body);
    }
    assert!(fx.store.batches().unwrap().is_empty());
    let h: Vec<String> = fx
        .store
        .history()
        .unwrap()
        .into_iter()
        .map(|h| h.action)
        .collect();
    assert_eq!(h, vec!["clean", "restore"]);
}

#[test]
fn changed_files_are_not_moved() {
    let (fx, a) = dupes_fixture();
    let ids = a.groups[0].items.clone();
    let victim = a
        .items
        .iter()
        .find(|i| i.id == ids[1])
        .unwrap()
        .path
        .clone();
    fs::write(&victim, b"edited after the analysis").unwrap();
    let r = fx
        .store
        .clean(&a.id, &ids[1..], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 1);
    assert_eq!(r.failed.len(), 1);
    assert_eq!(r.failed[0].path, victim);
    assert!(r.failed[0].reason.contains("changed"));
    assert_eq!(fs::read(&victim).unwrap(), b"edited after the analysis");
}

#[test]
fn stale_analysis_and_unknown_items_are_refused() {
    let (fx, a) = dupes_fixture();
    assert!(matches!(
        fx.store
            .clean("other", &[a.items[0].id], &never(), &mut |_, _| {}),
        Err(Error::Refused(_))
    ));
    assert!(matches!(
        fx.store.clean(&a.id, &[999], &never(), &mut |_, _| {}),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        fx.store.clean(&a.id, &[], &never(), &mut |_, _| {}),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(fx.store.restore("../x"), Err(Error::Invalid(_))));
    assert!(matches!(fx.store.purge("nope"), Err(Error::NotFound(_))));
}

#[test]
fn purge_deletes_only_the_batch() {
    let (fx, a) = dupes_fixture();
    let r = fx
        .store
        .clean(&a.id, &a.groups[0].items[..1], &never(), &mut |_, _| {})
        .unwrap();
    let id = r.batch.unwrap();
    assert_eq!(fx.store.purge(&id).unwrap().bytes, 70_000);
    assert!(fx.store.batches().unwrap().is_empty());
    assert_eq!(fs::read_dir(fx.data.join("quarantine")).unwrap().count(), 0);
    let left = ["one", "two", "three"]
        .iter()
        .filter(|n| fx.files.join(n).join("setup.bin").exists())
        .count();
    assert_eq!(left, 2);
    let h: Vec<String> = fx
        .store
        .history()
        .unwrap()
        .into_iter()
        .map(|h| h.action)
        .collect();
    assert_eq!(h, vec!["clean", "purge"]);
}

#[test]
fn restore_never_overwrites() {
    let (fx, a) = dupes_fixture();
    let first = a
        .items
        .iter()
        .find(|i| i.id == a.groups[0].items[0])
        .unwrap()
        .path
        .clone();
    let id = fx
        .store
        .clean(&a.id, &a.groups[0].items[..1], &never(), &mut |_, _| {})
        .unwrap()
        .batch
        .unwrap();
    fs::write(&first, b"new file at the same place").unwrap();
    let r = fx.store.restore(&id).unwrap();
    assert_eq!((r.moved, r.failed.len()), (0, 1));
    assert_eq!(fs::read(&first).unwrap(), b"new file at the same place");
    assert_eq!(fx.store.batches().unwrap().len(), 1);
    fs::remove_file(&first).unwrap();
    assert_eq!(fx.store.restore(&id).unwrap().moved, 1);
    assert!(fx.store.batches().unwrap().is_empty());
}

#[test]
fn one_operation_at_a_time() {
    let (fx, a) = dupes_fixture();
    let _held = fx.store.lock().unwrap();
    let other = Store::open(&fx.data).unwrap();
    assert!(matches!(
        other.clean(&a.id, &a.groups[0].items[..1], &never(), &mut |_, _| {}),
        Err(Error::Busy(_))
    ));
}

#[test]
fn cancelled_clean_keeps_a_consistent_batch() {
    let (fx, a) = dupes_fixture();
    let stop = AtomicBool::new(true);
    let r = fx
        .store
        .clean(&a.id, &a.groups[0].items[1..], &stop, &mut |_, _| {})
        .unwrap();
    assert!(r.cancelled);
    assert_eq!(r.moved, 0);
    assert!(r.batch.is_none());
    assert!(fx.store.batches().unwrap().is_empty());
}
