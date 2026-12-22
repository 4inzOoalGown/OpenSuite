use openclean_core::{analyze, Analysis, Options, Store};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

fn write(p: &Path, data: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

fn age(p: &Path, days: u64) {
    fs::File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(days * 86400))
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

fn temp_opts(tmp: &Path) -> Options {
    Options {
        temp: true,
        temp_dirs: vec![s(tmp)],
        ..opts()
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

fn probe(
    f: impl Fn(&str, &Path) -> io::Result<()> + Send + Sync + 'static,
) -> Option<Arc<openclean_core::clean::ProbeFn>> {
    Some(Arc::new(f))
}

fn clean(store: &Store, a: &Analysis, ids: &[u64]) -> openclean_core::CleanReport {
    store.clean(&a.id, ids, &never(), &mut |_, _| {}).unwrap()
}

fn job(tmp: &Path, name: &str) -> PathBuf {
    let d = tmp.join(name);
    write(&d.join("a.part"), &noise(11, 4000));
    write(&d.join("deep/b.part"), &noise(12, 3000));
    write(&d.join("z.part"), &noise(13, 2000));
    for f in ["a.part", "deep/b.part", "z.part"] {
        age(&d.join(f), 5);
    }
    d
}

#[cfg(unix)]
fn whole_job(d: &Path) -> bool {
    fs::read(d.join("a.part")).ok() == Some(noise(11, 4000))
        && fs::read(d.join("deep/b.part")).ok() == Some(noise(12, 3000))
        && fs::read(d.join("z.part")).ok() == Some(noise(13, 2000))
}

#[cfg(unix)]
fn link_dir(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at).unwrap();
}

#[cfg(windows)]
fn link_dir(target: &Path, at: &Path) {
    let st = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(at)
        .arg(target)
        .output()
        .unwrap();
    assert!(st.status.success(), "{st:?}");
}

#[cfg(unix)]
#[test]
fn a_file_replaced_by_name_between_the_last_check_and_the_unlink_is_never_deleted() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d = job(&tmp, "job");
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(&store, &temp_opts(&tmp));
    let it = item(&a, "job").clone();
    use std::sync::atomic::AtomicUsize;
    let calls = Arc::new(AtomicUsize::new(0));
    let (c2, d2) = (calls.clone(), d.clone());
    store.probe = probe(move |p, _| {
        if p == "unlink-window" && c2.fetch_add(1, Ordering::SeqCst) == 0 {
            fs::create_dir_all(&d2)?;
            fs::write(d2.join(".z.new"), b"another program saved this")?;
            fs::rename(d2.join(".z.new"), d2.join("z.part"))?;
        }
        Ok(())
    });
    let r = clean(&store, &a, &[it.id]);
    assert!(calls.load(Ordering::SeqCst) > 0);
    assert_eq!(
        fs::read(d.join("z.part")).ok().as_deref(),
        Some(&b"another program saved this"[..]),
        "{r:?}"
    );
    let b = store.batches().unwrap();
    let held = b
        .first()
        .and_then(|b| b.entries.first())
        .map(|e| store.dir.join(&e.stored));
    assert!(
        held.as_deref().is_some_and(whole_job),
        "the analysed folder is not complete in the quarantine: {r:?}"
    );
}

#[test]
fn a_folder_swapped_for_a_link_during_the_rename_never_moves_the_outside_file() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("files");
    let outside = t.path().join("outside");
    let aside = t.path().join("moved-away");
    write(&root.join("sub/big.bin"), &noise(1, 100_000));
    write(&outside.join("big.bin"), &noise(2, 100_000));
    let mut store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            large_roots: vec![s(&root)],
            ..opts()
        },
    );
    let it = item(&a, "big.bin").clone();
    let left = Arc::new(AtomicBool::new(false));
    let once = Arc::new(AtomicBool::new(false));
    let (r2, o2, m2, l2, once2) = (
        root.clone(),
        outside.clone(),
        aside.clone(),
        left.clone(),
        once.clone(),
    );
    store.probe = probe(move |p, _| {
        match p {
            "rename" if !once2.swap(true, Ordering::SeqCst) => {
                fs::rename(r2.join("sub"), &m2)?;
                link_dir(&o2, &r2.join("sub"));
            }
            "after-rename" if !o2.join("big.bin").exists() => l2.store(true, Ordering::SeqCst),
            _ => {}
        }
        Ok(())
    });
    let r = clean(&store, &a, &[it.id]);
    assert!(
        !left.load(Ordering::SeqCst),
        "the file outside the analysed folder was moved into the quarantine: {r:?}"
    );
    assert_eq!(
        fs::read(outside.join("big.bin")).unwrap(),
        noise(2, 100_000)
    );
    let held: Vec<PathBuf> = store
        .batches()
        .unwrap()
        .iter()
        .flat_map(|b| b.entries.iter().map(|e| store.dir.join(&e.stored)))
        .collect();
    let copies = held
        .iter()
        .chain([aside.join("big.bin")].iter())
        .filter(|p| fs::read(p).ok() == Some(noise(1, 100_000)))
        .count();
    assert_eq!(copies, 1, "{r:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_locked_by_another_program_is_left_in_place() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("locked.tmp"), b"held by a running program");
    write(&tmp.join("free.tmp"), b"nobody uses this");
    write(&tmp.join("session/inner.db"), b"lock inside a folder");
    for p in ["locked.tmp", "free.tmp", "session/inner.db"] {
        age(&tmp.join(p), 9);
    }
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(&store, &temp_opts(&tmp));
    let ids: Vec<u64> = ["locked.tmp", "free.tmp", "session"]
        .iter()
        .map(|n| item(&a, n).id)
        .collect();
    let f = fs::File::open(tmp.join("locked.tmp")).unwrap();
    f.lock().unwrap();
    let g = fs::File::open(tmp.join("session/inner.db")).unwrap();
    g.lock_shared().unwrap();
    let r = clean(&store, &a, &ids);
    assert_eq!(r.moved, 1, "{r:?}");
    assert_eq!(r.failed.len(), 2, "{r:?}");
    assert!(r.failed.iter().all(|f| f.reason.contains("lock")), "{r:?}");
    assert!(tmp.join("locked.tmp").exists());
    assert!(tmp.join("session/inner.db").exists());
    assert!(!tmp.join("free.tmp").exists());
    drop(f);
    drop(g);
    let r = clean(&store, &a, &[ids[0], ids[2]]);
    assert_eq!(r.moved, 2, "{r:?}");
}

#[test]
fn purge_refuses_a_batch_whose_quarantine_copy_changed() {
    for copy in [false, true] {
        let t = tempfile::tempdir().unwrap();
        let tmp = t.path().join("tmp");
        write(&tmp.join("old.tmp"), &noise(5, 30_000));
        age(&tmp.join("old.tmp"), 9);
        let mut store = Store::open(&t.path().join("data")).unwrap();
        store.copy_always = copy;
        let a = analysed(&store, &temp_opts(&tmp));
        let r = clean(&store, &a, &[item(&a, "old.tmp").id]);
        assert_eq!(r.moved, 1, "{r:?}");
        let id = r.batch.unwrap();
        let stored = store
            .dir
            .join(&store.batches().unwrap()[0].entries[0].stored);
        let mut f = fs::OpenOptions::new().append(true).open(&stored).unwrap();
        io::Write::write_all(&mut f, b"appended in the quarantine").unwrap();
        drop(f);
        assert!(store.purge(&id).is_err(), "copy {copy}");
        assert!(stored.exists(), "copy {copy}");
    }
}

fn volume_store(t: &Path, class: openclean_core::fsx::VolumeClass, read_only: bool) -> Store {
    let mut store = Store::open(&t.join("data")).unwrap();
    let data = store.dir.clone();
    store.volume_override = Some(Arc::new(move |p: &Path| {
        if p.starts_with(&data) {
            return openclean_core::fsx::volume_near(p).ok();
        }
        Some(openclean_core::fsx::Volume {
            fs_type: "nfs".into(),
            class,
            read_only,
        })
    }));
    store
}

#[test]
fn items_on_network_and_user_space_file_systems_need_an_explicit_confirmation() {
    use openclean_core::fsx::VolumeClass;
    for class in [
        VolumeClass::Network,
        VolumeClass::Userspace,
        VolumeClass::Unknown,
    ] {
        let t = tempfile::tempdir().unwrap();
        let tmp = t.path().join("tmp");
        write(&tmp.join("old.tmp"), b"on a share");
        age(&tmp.join("old.tmp"), 9);
        let store = volume_store(t.path(), class, false);
        let a = analysed(&store, &temp_opts(&tmp));
        let id = item(&a, "old.tmp").id;
        let e = store
            .clean(&a.id, &[id], &never(), &mut |_, _| {})
            .unwrap_err();
        assert!(e.to_string().contains("Confirm"), "{class:?}: {e}");
        assert!(tmp.join("old.tmp").exists());
        assert!(store.batches().unwrap().is_empty());
        let r = store
            .clean_with(
                &a.id,
                &[id],
                &openclean_core::Confirm { network: true },
                &never(),
                &mut |_, _| {},
            )
            .unwrap();
        assert_eq!(r.moved, 1, "{class:?}: {r:?}");
    }
}

#[test]
fn a_quarantine_on_a_network_file_system_needs_an_explicit_confirmation() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("old.tmp"), b"local");
    age(&tmp.join("old.tmp"), 9);
    let mut store = Store::open(&t.path().join("data")).unwrap();
    let data = store.dir.clone();
    store.volume_override = Some(Arc::new(move |p: &Path| {
        Some(openclean_core::fsx::Volume {
            fs_type: "cifs".into(),
            class: if p.starts_with(&data) {
                openclean_core::fsx::VolumeClass::Network
            } else {
                openclean_core::fsx::VolumeClass::Local
            },
            read_only: false,
        })
    }));
    let a = analysed(&store, &temp_opts(&tmp));
    let e = store
        .clean(&a.id, &[item(&a, "old.tmp").id], &never(), &mut |_, _| {})
        .unwrap_err();
    assert!(
        e.to_string().contains("quarantine folder is on a network"),
        "{e}"
    );
    assert!(tmp.join("old.tmp").exists());
}

#[test]
fn items_on_a_read_only_file_system_are_reported_and_left() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("old.tmp"), b"read only");
    age(&tmp.join("old.tmp"), 9);
    let store = volume_store(t.path(), openclean_core::fsx::VolumeClass::Local, true);
    let a = analysed(&store, &temp_opts(&tmp));
    let r = clean(&store, &a, &[item(&a, "old.tmp").id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(
        r.failed[0].reason.contains("read-only file system"),
        "{r:?}"
    );
    assert!(tmp.join("old.tmp").exists());
}

#[test]
fn the_real_volume_of_a_temporary_folder_is_local_and_writable() {
    let t = tempfile::tempdir().unwrap();
    let v = openclean_core::fsx::volume(t.path()).unwrap();
    assert_eq!(v.class, openclean_core::fsx::VolumeClass::Local, "{v:?}");
    assert!(!v.read_only, "{v:?}");
    let a = analyze(&temp_opts(t.path()), &never(), &mut |_, _| {}).unwrap();
    assert_eq!(a.roots[0].volume.as_ref(), Some(&v));
}

#[test]
fn names_that_differ_only_in_case_are_refused_for_a_case_insensitive_quarantine() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d = tmp.join("job");
    fs::create_dir_all(&d).unwrap();
    if openclean_core::fsx::folds_case(&d).unwrap() {
        eprintln!("skipped: the source folder ignores case");
        return;
    }
    write(&d.join("Readme.txt"), b"first");
    write(&d.join("README.txt"), b"second");
    for f in ["Readme.txt", "README.txt"] {
        age(&d.join(f), 9);
    }
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    store.fold_case_override = Some(true);
    let a = analysed(&store, &temp_opts(&tmp));
    let id = item(&a, "job").id;
    let r = clean(&store, &a, &[id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(r.failed[0].reason.contains("upper and lower case"), "{r:?}");
    assert_eq!(fs::read(d.join("Readme.txt")).unwrap(), b"first");
    assert_eq!(fs::read(d.join("README.txt")).unwrap(), b"second");
    store.fold_case_override = Some(false);
    let r = clean(&store, &a, &[id]);
    assert_eq!(r.moved, 1, "{r:?}");
}

#[test]
fn the_quarantine_is_verified_on_demand_and_before_a_permanent_delete() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("renamed.tmp"), &noise(6, 20_000));
    job(&tmp, "copied");
    age(&tmp.join("renamed.tmp"), 9);
    let mut store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(&store, &temp_opts(&tmp));
    let r1 = clean(&store, &a, &[item(&a, "renamed.tmp").id]);
    store.copy_always = true;
    let r2 = clean(&store, &a, &[item(&a, "copied").id]);
    assert_eq!(r1.moved + r2.moved, 2);
    let v = store.verify(None).unwrap();
    assert_eq!((v.checked, v.ok), (2, 2), "{v:?}");
    let stored = |id: &str| {
        let b = store.batches().unwrap();
        let b = b.iter().find(|b| b.id == id).unwrap();
        assert!(b.entries[0].meta.is_some() || b.entries[0].tree.is_some());
        store.dir.join(&b.entries[0].stored)
    };
    let (b1, b2) = (r1.batch.unwrap(), r2.batch.unwrap());
    fs::write(stored(&b2).join("deep/b.part"), noise(40, 3000)).unwrap();
    let v = store.verify(None).unwrap();
    assert_eq!(v.damaged.len(), 1, "{v:?}");
    assert!(v.damaged[0].reason.contains("SHA-256"), "{v:?}");
    let e = store.purge(&b2).unwrap_err();
    assert!(e.to_string().contains("even-if-changed"), "{e}");
    assert!(stored(&b2).exists());
    let p = store.purge_with(&b2, true).unwrap();
    assert_eq!(p.changed, 1);
    let p = store.purge(&b1).unwrap();
    assert_eq!((p.verified, p.changed), (1, 0));
}

#[cfg(unix)]
#[test]
fn a_protected_folder_is_not_listed_when_the_root_is_given_by_another_spelling() {
    let t = tempfile::tempdir().unwrap();
    let real = t.path().join("home/.config");
    for f in [
        "chromium/Default/Cookies",
        "chromium/Default/big.bin",
        "other/c.bin",
    ] {
        write(&real.join(f), &noise(7, 1 << 17));
        age(&real.join(f), 9);
    }
    let alias = t.path().join("cfg");
    std::os::unix::fs::symlink(&real, &alias).unwrap();
    let o = Options {
        temp: true,
        temp_dirs: vec![s(&alias)],
        large_roots: vec![s(&alias)],
        dupe_roots: vec![s(&alias)],
        ..opts()
    };
    let a = analyze(&o, &never(), &mut |_, _| {}).unwrap();
    let listed: Vec<_> = a.items.iter().map(|i| i.path.clone()).collect();
    assert!(listed.iter().all(|p| !p.contains("chromium")), "{listed:?}");
    assert!(listed.iter().any(|p| p.ends_with("other")), "{listed:?}");
    assert!(a.protected_skipped > 0, "{:?}", a.protected_skipped);
}
