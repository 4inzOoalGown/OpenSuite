use openclean_core::{
    analyze, fsx, service, Analysis, Category, Kind, Method, Options, State, Store,
};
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

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).unwrap().modified().unwrap()
}

fn set_mtime(p: &Path, t: SystemTime) {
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

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn opts() -> Options {
    Options {
        temp: false,
        cache: false,
        temp_dirs: vec![],
        cache_dirs: vec![],
        large_min: 1 << 16,
        dupe_min: 1,
        ..Options::default()
    }
}

fn analysed(store: &Store, o: &Options) -> Analysis {
    let a = analyze(o, &never(), &mut |_, _| {}).unwrap();
    store.save_analysis(&a).unwrap();
    a
}

fn item<'a>(a: &'a Analysis, end: &str) -> &'a openclean_core::Item {
    a.items
        .iter()
        .find(|i| i.path.replace('\\', "/").ends_with(end))
        .unwrap_or_else(|| panic!("no item {end}: {:?}", a.items))
}

fn other_device_dir() -> Option<tempfile::TempDir> {
    let shm = Path::new("/dev/shm");
    let here = tempfile::tempdir().ok()?;
    let d = tempfile::tempdir_in(shm).ok()?;
    (fsx::volume_of(d.path())? != fsx::volume_of(here.path())?).then_some(d)
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at).unwrap();
}

#[cfg(unix)]
#[test]
fn a_folder_replaced_by_a_link_after_the_analysis_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("files");
    let outside = t.path().join("outside");
    let body = noise(1, 100_000);
    write(&root.join("sub/big.bin"), &body);
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            large_roots: vec![s(&root)],
            ..opts()
        },
    );
    let it = item(&a, "big.bin").clone();
    let when = mtime(&root.join("sub/big.bin"));
    fs::rename(root.join("sub"), &outside).unwrap();
    set_mtime(&outside.join("big.bin"), when);
    link(&outside, &root.join("sub"));
    let r = store
        .clean(&a.id, &[it.id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(r.failed[0].reason.contains("resolves outside"), "{r:?}");
    assert_eq!(fs::read(outside.join("big.bin")).unwrap(), body);
    assert!(store.batches().unwrap().is_empty());
}

#[cfg(windows)]
fn junction(target: &Path, at: &Path) {
    let st = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(at)
        .arg(target)
        .output()
        .unwrap();
    assert!(st.status.success(), "{st:?}");
}

#[cfg(windows)]
#[test]
fn a_folder_replaced_by_a_junction_after_the_analysis_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("files");
    let outside = t.path().join("outside");
    let body = noise(1, 100_000);
    write(&root.join("sub/big.bin"), &body);
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            large_roots: vec![s(&root)],
            ..opts()
        },
    );
    let it = item(&a, "big.bin").clone();
    let when = mtime(&root.join("sub/big.bin"));
    fs::rename(root.join("sub"), &outside).unwrap();
    set_mtime(&outside.join("big.bin"), when);
    junction(&outside, &root.join("sub"));
    let r = store
        .clean(&a.id, &[it.id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(r.failed[0].reason.contains("resolves outside"), "{r:?}");
    assert_eq!(fs::read(outside.join("big.bin")).unwrap(), body);
    assert!(store.batches().unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn a_junction_inside_a_temp_folder_is_never_listed_or_followed() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let outside = t.path().join("documents");
    write(&outside.join("thesis.docx"), b"important");
    write(&tmp.join("old/a.tmp"), b"temporary");
    junction(&outside, &tmp.join("docs-link"));
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            temp_min_age_days: 0,
            ..opts()
        },
    );
    assert!(
        a.items.iter().any(|i| i.path.ends_with("old")),
        "{:?}",
        a.items
    );
    assert!(
        a.items.iter().all(|i| !i.path.contains("docs-link")),
        "{:?}",
        a.items
    );
    let ids: Vec<u64> = a.items.iter().map(|i| i.id).collect();
    store.clean(&a.id, &ids, &never(), &mut |_, _| {}).unwrap();
    assert_eq!(fs::read(outside.join("thesis.docx")).unwrap(), b"important");
    assert!(tmp.join("docs-link").exists());
}

#[cfg(unix)]
#[test]
fn an_item_replaced_by_a_link_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("old.tmp"), b"old temporary data");
    age(&tmp.join("old.tmp"), 9);
    let secret = t.path().join("secret.txt");
    write(&secret, b"keep me");
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            ..opts()
        },
    );
    let it = item(&a, "old.tmp").clone();
    fs::remove_file(tmp.join("old.tmp")).unwrap();
    link(&secret, &tmp.join("old.tmp"));
    let r = store
        .clean(&a.id, &[it.id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(r.failed[0].reason.contains("link"), "{r:?}");
    assert_eq!(fs::read(&secret).unwrap(), b"keep me");
}

#[cfg(unix)]
#[test]
fn roots_that_resolve_to_protected_places_are_refused() {
    let t = tempfile::tempdir().unwrap();
    let keys = t.path().join("home/.ssh");
    write(&keys.join("id_backup"), &noise(2, 100_000));
    let alias = t.path().join("downloads");
    link(&keys, &alias);
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            large_roots: vec![s(&alias)],
            ..opts()
        },
    );
    assert!(a.items.is_empty(), "{:?}", a.items);
    assert_eq!(a.protected_skipped, 1);

    let plain = t.path().join("plain");
    write(&plain.join("id_backup"), &noise(2, 100_000));
    let other = t.path().join("other");
    link(&plain, &other);
    let a = analysed(
        &store,
        &Options {
            large_roots: vec![s(&other)],
            ..opts()
        },
    );
    let it = item(&a, "id_backup").clone();
    fs::remove_file(&other).unwrap();
    let when = mtime(&plain.join("id_backup"));
    fs::remove_dir_all(&keys).unwrap();
    fs::rename(&plain, &keys).unwrap();
    set_mtime(&keys.join("id_backup"), when);
    link(&keys, &other);
    let r = store
        .clean(&a.id, &[it.id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(r.failed[0].reason.contains("protected"), "{r:?}");
    assert!(keys.join("id_backup").exists());
}

#[test]
fn a_file_replaced_with_the_same_size_and_time_is_detected() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("files");
    let p = root.join("disk.img");
    write(&p, &noise(3, 100_000));
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            large_roots: vec![s(&root)],
            ..opts()
        },
    );
    let it = item(&a, "disk.img").clone();
    let when = mtime(&p);
    let fresh = root.join("fresh");
    fs::write(&fresh, noise(4, 100_000)).unwrap();
    set_mtime(&fresh, when);
    fs::rename(&fresh, &p).unwrap();
    let r = store
        .clean(&a.id, &[it.id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0);
    if cfg!(any(unix, windows)) {
        assert!(r.failed[0].reason.contains("replaced"), "{r:?}");
    }
    assert_eq!(fs::read(&p).unwrap(), noise(4, 100_000));
}

#[test]
fn a_folder_that_changed_inside_is_not_moved() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("job/a.part"), b"aaa");
    age(&tmp.join("job/a.part"), 5);
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            ..opts()
        },
    );
    let it = item(&a, "job").clone();
    write(&tmp.join("job/new.part"), b"fresh");
    let r = store
        .clean(&a.id, &[it.id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(r.failed[0].reason.contains("changed"), "{r:?}");
    assert!(tmp.join("job/new.part").exists());
}

fn dupes(t: &Path) -> (Store, Analysis, PathBuf) {
    let files = t.join("files");
    for n in ["one", "two"] {
        write(&files.join(n).join("setup.bin"), &noise(7, 90_000));
    }
    let store = Store::open(&t.join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            dupe_roots: vec![s(&files)],
            ..opts()
        },
    );
    assert_eq!(a.groups.len(), 1);
    (store, a, files)
}

#[test]
fn a_kept_duplicate_that_changed_blocks_the_removal_of_the_other() {
    let t = tempfile::tempdir().unwrap();
    let (store, a, files) = dupes(t.path());
    let keep = files.join("one/setup.bin");
    let when = mtime(&keep);
    let mut body = noise(7, 90_000);
    body[100] ^= 0xff;
    fs::write(&keep, &body).unwrap();
    set_mtime(&keep, when);
    let victim = item(&a, "two/setup.bin").id;
    let r = store
        .clean(&a.id, &[victim], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(r.failed[0].reason.contains("no verified copy"), "{r:?}");
    assert!(files.join("two/setup.bin").exists());
}

#[test]
fn a_deleted_kept_duplicate_blocks_the_removal_of_the_other() {
    let t = tempfile::tempdir().unwrap();
    let (store, a, files) = dupes(t.path());
    fs::remove_file(files.join("one/setup.bin")).unwrap();
    let victim = item(&a, "two/setup.bin").id;
    let r = store
        .clean(&a.id, &[victim], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(files.join("two/setup.bin").exists());
}

#[test]
fn a_selected_duplicate_edited_in_place_is_not_moved() {
    let t = tempfile::tempdir().unwrap();
    let (store, a, files) = dupes(t.path());
    let p = files.join("two/setup.bin");
    let when = mtime(&p);
    let mut body = noise(7, 90_000);
    body[5] ^= 1;
    fs::OpenOptions::new()
        .write(true)
        .open(&p)
        .and_then(|mut f| std::io::Write::write_all(&mut f, &body))
        .unwrap();
    set_mtime(&p, when);
    let r = store
        .clean(
            &a.id,
            &[item(&a, "two/setup.bin").id],
            &never(),
            &mut |_, _| {},
        )
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(r.failed[0].reason.contains("changed"), "{r:?}");
}

#[test]
fn not_enough_space_for_a_copy_leaves_everything_in_place() {
    let t = tempfile::tempdir().unwrap();
    let (mut store, a, files) = dupes(t.path());
    store.copy_always = true;
    store.free_space_override = Some(1_000);
    let r = store
        .clean(
            &a.id,
            &[item(&a, "two/setup.bin").id],
            &never(),
            &mut |_, _| {},
        )
        .unwrap();
    assert_eq!(r.moved, 0);
    assert!(r.failed[0].reason.contains("free space"), "{r:?}");
    assert!(files.join("two/setup.bin").exists());
    assert!(store.batches().unwrap().is_empty());
}

fn copy_round_trip(store: &Store, a: &Analysis, files: &Path) {
    let id = item(a, "two/setup.bin").id;
    let r = store.clean(&a.id, &[id], &never(), &mut |_, _| {}).unwrap();
    assert_eq!((r.moved, r.failed.len()), (1, 0), "{r:?}");
    assert_eq!(r.other_volume_bytes, 90_000);
    assert!(!files.join("two/setup.bin").exists());
    let b = &store.batches().unwrap()[0];
    assert_eq!(b.entries[0].method, Method::Copy);
    assert_eq!(b.entries[0].state, State::Moved);
    assert_eq!(
        fs::read(store.dir.join(&b.entries[0].stored)).unwrap(),
        noise(7, 90_000)
    );
    let leftovers: Vec<_> = fsx::walk_files(&store.dir.join("quarantine"))
        .unwrap()
        .into_iter()
        .filter(|(p, _)| p.to_string_lossy().contains(".partial"))
        .collect();
    assert!(leftovers.is_empty());
    let back = store.restore(&b.id).unwrap();
    assert_eq!((back.moved, back.failed.len()), (1, 0), "{back:?}");
    assert_eq!(
        fs::read(files.join("two/setup.bin")).unwrap(),
        noise(7, 90_000)
    );
    assert!(store.batches().unwrap().is_empty());
}

#[test]
fn copy_path_verifies_and_restores() {
    let t = tempfile::tempdir().unwrap();
    let (mut store, a, files) = dupes(t.path());
    store.copy_always = true;
    copy_round_trip(&store, &a, &files);
}

#[test]
fn real_cross_device_move_and_restore() {
    let Some(shm) = other_device_dir() else {
        eprintln!("skipped: no second file system available");
        return;
    };
    let t = tempfile::tempdir().unwrap();
    let files = t.path().join("files");
    for n in ["one", "two"] {
        write(&files.join(n).join("setup.bin"), &noise(7, 90_000));
    }
    let store = Store::open(&shm.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            dupe_roots: vec![s(&files)],
            ..opts()
        },
    );
    copy_round_trip(&store, &a, &files);
}

#[test]
fn quarantine_and_data_folder_are_never_listed() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let data = tmp.join("openclean-data");
    write(&tmp.join("stale.log"), b"x");
    age(&tmp.join("stale.log"), 9);
    let store = Store::open(&data).unwrap();
    write(&data.join("quarantine/x/files/0/old.bin"), b"quarantined");
    age(&data.join("quarantine/x/files/0/old.bin"), 9);
    let a = service::run_analysis(
        &data,
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            large_roots: vec![s(&tmp)],
            dupe_roots: vec![s(&tmp)],
            large_min: 1,
            ..opts()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    assert!(
        a.items.iter().all(|i| !i.path.contains("openclean-data")),
        "{:?}",
        a.items
    );
    assert!(a.items.iter().any(|i| i.path.ends_with("stale.log")));
    drop(store);
}

#[test]
fn only_known_locations_are_recommended() {
    let t = tempfile::tempdir().unwrap();
    let cache = t.path().join("cache");
    write(&cache.join("thumbnails/large/a.png.cache"), b"thumb");
    write(&cache.join("someapp/state.db"), b"unknown application data");
    write(&cache.join("pip/http/x"), b"wheel");
    write(&cache.join("pictures/scan.pdf"), b"document");
    let a = analyze(
        &Options {
            cache: true,
            cache_dirs: vec![s(&cache)],
            ..opts()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    let by = |n: &str| item(&a, n).clone();
    assert_eq!(by("thumbnails").kind, Kind::KnownCache);
    assert!(by("thumbnails").recommended);
    assert!(by("pip").recommended);
    assert_eq!(by("someapp").kind, Kind::AppData);
    assert!(!by("someapp").recommended);
    assert!(!by("pictures").recommended);
    assert!(a
        .items
        .iter()
        .filter(|i| i.category == Category::Cache)
        .all(|i| i.kind != Kind::UserFiles));
}

#[test]
fn folders_holding_excluded_entries_are_not_offered_whole() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("build/keep.log"), b"log");
    write(&tmp.join("build/obj.o"), b"obj");
    for f in ["build/keep.log", "build/obj.o"] {
        age(&tmp.join(f), 5);
    }
    let a = analyze(
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            excludes: vec!["*.log".into()],
            ..opts()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    assert!(
        a.items.iter().all(|i| !i.path.ends_with("build")),
        "{:?}",
        a.items
    );
}

#[cfg(unix)]
#[test]
fn hard_linked_files_count_as_not_recoverable() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("a.tmp"), &noise(9, 5000));
    fs::hard_link(tmp.join("a.tmp"), t.path().join("elsewhere")).unwrap();
    age(&tmp.join("a.tmp"), 5);
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            ..opts()
        },
    );
    let it = item(&a, "a.tmp").clone();
    assert_eq!(it.links, 2);
    assert!(!it.recommended);
    let r = store
        .clean(&a.id, &[it.id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 1);
    assert_eq!(r.reclaimable_after_purge, 0);
    let p = store.purge(&r.batch.unwrap()).unwrap();
    assert_eq!((p.bytes, p.reclaimable), (5000, 0));
    assert!(p.free_before.is_some() && p.free_after.is_some());
}

#[test]
fn rename_without_replace_never_overwrites() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a");
    let b = t.path().join("b");
    fs::write(&a, b"new").unwrap();
    fs::write(&b, b"existing").unwrap();
    let e = fsx::rename_noreplace(&a, &b).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&b).unwrap(), b"existing");
    assert_eq!(fs::read(&a).unwrap(), b"new");
    fs::create_dir(t.path().join("d1")).unwrap();
    fs::create_dir(t.path().join("d2")).unwrap();
    fs::write(t.path().join("d2/x"), b"x").unwrap();
    assert!(fsx::rename_noreplace(&t.path().join("d1"), &t.path().join("d2")).is_err());
    assert!(t.path().join("d2/x").exists());
}

#[test]
fn restore_after_a_copy_refuses_an_occupied_place() {
    let t = tempfile::tempdir().unwrap();
    let (mut store, a, files) = dupes(t.path());
    store.copy_always = true;
    let r = store
        .clean(
            &a.id,
            &[item(&a, "two/setup.bin").id],
            &never(),
            &mut |_, _| {},
        )
        .unwrap();
    fs::write(files.join("two/setup.bin"), b"newer file").unwrap();
    let back = store.restore(&r.batch.clone().unwrap()).unwrap();
    assert_eq!((back.moved, back.failed.len()), (0, 1));
    assert_eq!(
        fs::read(files.join("two/setup.bin")).unwrap(),
        b"newer file"
    );
    assert_eq!(store.batches().unwrap()[0].bytes(), 90_000);
    let stray: Vec<_> = fs::read_dir(files.join("two"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".openclean"))
        .collect();
    assert!(stray.is_empty());
}

#[test]
fn recovery_finishes_or_rolls_back_journal_states() {
    let t = tempfile::tempdir().unwrap();
    let (mut store, a, files) = dupes(t.path());
    store.copy_always = true;
    let r = store
        .clean(
            &a.id,
            &[item(&a, "two/setup.bin").id],
            &never(),
            &mut |_, _| {},
        )
        .unwrap();
    let id = r.batch.unwrap();
    let mpath = store.dir.join("quarantine").join(&id).join("manifest.json");
    let mut m: serde_json::Value = serde_json::from_slice(&fs::read(&mpath).unwrap()).unwrap();
    let stored = store.dir.join(m["entries"][0]["stored"].as_str().unwrap());

    fs::copy(&stored, files.join("two/setup.bin")).unwrap();
    m["entries"][0]["state"] = "copied".into();
    fs::write(&mpath, serde_json::to_vec(&m).unwrap()).unwrap();
    let rec = store.recover().unwrap();
    assert_eq!(rec.completed, 1, "{rec:?}");
    assert!(!files.join("two/setup.bin").exists());
    assert!(stored.exists());

    fs::write(files.join("two/setup.bin"), b"user wrote a new file").unwrap();
    let mut m: serde_json::Value = serde_json::from_slice(&fs::read(&mpath).unwrap()).unwrap();
    m["entries"][0]["state"] = "copied".into();
    fs::write(&mpath, serde_json::to_vec(&m).unwrap()).unwrap();
    let rec = store.recover().unwrap();
    assert_eq!(rec.attention, 1, "{rec:?}");
    assert_eq!(
        fs::read(files.join("two/setup.bin")).unwrap(),
        b"user wrote a new file"
    );
    assert!(stored.exists());
    fs::remove_file(files.join("two/setup.bin")).unwrap();

    let mut m: serde_json::Value = serde_json::from_slice(&fs::read(&mpath).unwrap()).unwrap();
    m["entries"][0]["state"] = "pending".into();
    fs::write(&mpath, serde_json::to_vec(&m).unwrap()).unwrap();
    fs::copy(&stored, files.join("two/setup.bin")).unwrap();
    let rec = store.recover().unwrap();
    assert_eq!(rec.rolled_back, 1, "{rec:?}");
    assert!(files.join("two/setup.bin").exists());
    assert!(store.batches().unwrap().is_empty());
}

#[test]
fn an_empty_folder_at_the_original_place_never_discards_the_quarantine_copy() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("job/a.part"), &noise(11, 4000));
    write(&tmp.join("job/deep/b.part"), &noise(12, 3000));
    age(&tmp.join("job/a.part"), 5);
    age(&tmp.join("job/deep/b.part"), 5);
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(
        &store,
        &Options {
            temp: true,
            temp_dirs: vec![s(&tmp)],
            ..opts()
        },
    );
    let r = store
        .clean(&a.id, &[item(&a, "job").id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 1, "{r:?}");
    let id = r.batch.unwrap();
    let mpath = store.dir.join("quarantine").join(&id).join("manifest.json");
    let mut m: serde_json::Value = serde_json::from_slice(&fs::read(&mpath).unwrap()).unwrap();
    let stored = store.dir.join(m["entries"][0]["stored"].as_str().unwrap());
    assert_eq!(m["entries"][0]["method"], "copy");
    m["entries"][0]["state"] = "restoring".into();
    fs::write(&mpath, serde_json::to_vec(&m).unwrap()).unwrap();
    fs::create_dir_all(tmp.join("job")).unwrap();

    let rec = store.recover().unwrap();
    assert_eq!(rec.rolled_back, 1, "{rec:?}");
    assert_eq!(
        fs::read(stored.join("deep/b.part")).unwrap(),
        noise(12, 3000)
    );
    assert_eq!(store.batches().unwrap()[0].entries[0].state, State::Moved);

    fs::remove_dir(tmp.join("job")).unwrap();
    let back = store.restore(&id).unwrap();
    assert_eq!((back.moved, back.failed.len()), (1, 0), "{back:?}");
    assert_eq!(
        fs::read(tmp.join("job/deep/b.part")).unwrap(),
        noise(12, 3000)
    );
}

#[cfg(unix)]
#[test]
fn temp_folders_holding_links_special_files_or_other_users_files_are_held_back() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    for d in ["plain", "linked", "fifo", "foreign"] {
        write(&tmp.join(d).join("a.part"), b"data");
        age(&tmp.join(d).join("a.part"), 5);
    }
    write(&tmp.join("theirs.tmp"), b"x");
    age(&tmp.join("theirs.tmp"), 5);
    link(&t.path().join("elsewhere"), &tmp.join("linked/l"));
    let fifo = std::ffi::CString::new(s(&tmp.join("fifo/pipe"))).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let root = unsafe { libc::geteuid() } == 0;
    if root {
        std::os::unix::fs::chown(tmp.join("foreign/a.part"), Some(65534), Some(65534)).unwrap();
        std::os::unix::fs::chown(tmp.join("theirs.tmp"), Some(65534), Some(65534)).unwrap();
    }
    let store = Store::open(&t.path().join("data")).unwrap();
    let o = Options {
        temp: true,
        temp_dirs: vec![s(&tmp)],
        ..opts()
    };
    let a = analysed(&store, &o);
    let names: Vec<_> = a
        .items
        .iter()
        .map(|i| i.path.rsplit('/').next().unwrap().to_string())
        .collect();
    assert!(names.contains(&"plain".into()), "{names:?}");
    assert!(!names.contains(&"linked".into()), "{names:?}");
    assert!(!names.contains(&"fifo".into()), "{names:?}");
    if root {
        assert!(!names.contains(&"foreign".into()), "{names:?}");
        assert!(!names.contains(&"theirs.tmp".into()), "{names:?}");
    }

    let plain = item(&a, "plain").clone();
    let when = mtime(&tmp.join("plain/a.part"));
    link(&t.path().join("elsewhere"), &tmp.join("plain/late"));
    set_mtime(&tmp.join("plain/a.part"), when);
    let r = store
        .clean(&a.id, &[plain.id], &never(), &mut |_, _| {})
        .unwrap();
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(r.failed[0].reason.contains("links"), "{r:?}");
    assert!(tmp.join("plain/a.part").exists());
}

#[test]
fn the_last_copy_cannot_leave_through_another_item_for_the_same_path() {
    let t = tempfile::tempdir().unwrap();
    let files = t.path().join("files");
    let tmp = t.path().join("tmp");
    write(&files.join("one/setup.bin"), &noise(7, 90_000));
    write(&files.join("two/setup.bin"), &noise(7, 90_000));
    write(&tmp.join("job/setup.bin"), &noise(8, 70_000));
    write(&files.join("three/setup.bin"), &noise(8, 70_000));
    age(&tmp.join("job/setup.bin"), 5);
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            dupe_roots: vec![s(&files), s(&tmp)],
            large_roots: vec![s(&files)],
            temp: true,
            temp_dirs: vec![s(&tmp)],
            ..opts()
        },
    );
    assert_eq!(a.groups.len(), 2, "{:?}", a.groups);
    let of = |end: &str, cat: Category| {
        a.items
            .iter()
            .find(|i| i.category == cat && i.path.replace('\\', "/").ends_with(end))
            .unwrap_or_else(|| panic!("no {cat:?} {end}: {:?}", a.items))
            .id
    };
    let both = [
        of("one/setup.bin", Category::Duplicate),
        of("two/setup.bin", Category::Large),
    ];
    let e = store
        .clean(&a.id, &both, &never(), &mut |_, _| {})
        .unwrap_err();
    assert!(e.to_string().contains("keep at least one"), "{e}");

    let via_folder = [
        of("three/setup.bin", Category::Duplicate),
        of("job", Category::Temp),
    ];
    let e = store
        .clean(&a.id, &via_folder, &never(), &mut |_, _| {})
        .unwrap_err();
    assert!(e.to_string().contains("keep at least one"), "{e}");
    for f in ["files/one", "files/two", "files/three", "tmp/job"] {
        assert!(t.path().join(f).join("setup.bin").exists(), "{f}");
    }
}

#[test]
fn a_copy_stops_when_the_source_is_larger_than_analysed() {
    let t = tempfile::tempdir().unwrap();
    write(&t.path().join("a"), &noise(3, 200_000));
    let mut budget = 100_000;
    let e =
        fsx::copy_file_hashed(&t.path().join("a"), &t.path().join("b"), &mut budget).unwrap_err();
    assert!(e.to_string().contains("grew"), "{e}");
    let mut budget = 200_000;
    fsx::copy_file_hashed(&t.path().join("a"), &t.path().join("c"), &mut budget).unwrap();
    assert_eq!(budget, 0);
}
