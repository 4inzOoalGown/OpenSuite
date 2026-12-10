use openclean_core::{analyze, tree, Analysis, Category, Kind, Options, Settings, State, Store};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
    set_mtime(p, SystemTime::now() - Duration::from_secs(days * 86400));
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

fn whole_job(d: &Path) -> bool {
    fs::read(d.join("a.part")).ok() == Some(noise(11, 4000))
        && fs::read(d.join("deep/b.part")).ok() == Some(noise(12, 3000))
        && fs::read(d.join("z.part")).ok() == Some(noise(13, 2000))
}

fn leftovers(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with(".partial")
                || n.starts_with(".openclean-restore")
                || n.starts_with(".openclean-removing")
                || n.starts_with(".openclean-case")
            {
                out.push(p.clone());
            }
            if fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
                stack.push(p);
            }
        }
    }
    out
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

#[test]
fn a_folder_swapped_for_a_link_between_check_and_rename_never_moves_the_outside_file() {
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
    let (r2, o2, m2) = (root.clone(), outside.clone(), aside.clone());
    store.probe = probe(move |p, _| {
        if p == "before-rename" {
            fs::rename(r2.join("sub"), &m2)?;
            link_dir(&o2, &r2.join("sub"));
        }
        Ok(())
    });
    let r = clean(&store, &a, &[it.id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert_eq!(
        fs::read(outside.join("big.bin")).unwrap(),
        noise(2, 100_000)
    );
    assert_eq!(fs::read(aside.join("big.bin")).unwrap(), noise(1, 100_000));
    assert!(store.batches().unwrap().is_empty());
}

#[test]
fn an_item_swapped_during_the_rename_is_put_back() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("old.tmp"), b"analysed temporary file");
    age(&tmp.join("old.tmp"), 9);
    let mut store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(&store, &temp_opts(&tmp));
    let it = item(&a, "old.tmp").clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let (c2, tmp2, aside) = (calls.clone(), tmp.clone(), t.path().join("aside.tmp"));
    store.probe = probe(move |p, _| {
        if p == "rename-window" && c2.fetch_add(1, Ordering::SeqCst) == 0 {
            fs::rename(tmp2.join("old.tmp"), &aside)?;
            fs::write(tmp2.join("old.tmp"), b"another program's file")?;
        }
        Ok(())
    });
    let r = clean(&store, &a, &[it.id]);
    assert_eq!(
        fs::read(tmp.join("old.tmp")).unwrap(),
        b"another program's file"
    );
    if cfg!(windows) {
        assert_eq!(r.moved, 1, "{r:?}");
        let b = store.batches().unwrap();
        assert_eq!(
            fs::read(store.dir.join(&b[0].entries[0].stored)).unwrap(),
            b"analysed temporary file"
        );
    } else {
        assert_eq!(r.moved, 0, "{r:?}");
        assert!(r.failed[0].reason.contains("put back"), "{r:?}");
        assert_eq!(
            fs::read(t.path().join("aside.tmp")).unwrap(),
            b"analysed temporary file"
        );
        assert!(store.batches().unwrap().is_empty());
    }
}

#[test]
fn a_swapped_object_that_cannot_be_put_back_stays_in_the_quarantine() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("old.tmp"), b"analysed temporary file");
    age(&tmp.join("old.tmp"), 9);
    let mut store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(&store, &temp_opts(&tmp));
    let it = item(&a, "old.tmp").clone();
    let (tmp2, aside) = (tmp.clone(), t.path().join("aside.tmp"));
    store.probe = probe(move |p, _| {
        match p {
            "rename-window" => {
                fs::rename(tmp2.join("old.tmp"), &aside)?;
                fs::write(tmp2.join("old.tmp"), b"intruder")?;
            }
            "after-rename" => fs::write(tmp2.join("old.tmp"), b"third file")?,
            _ => {}
        }
        Ok(())
    });
    let r = clean(&store, &a, &[it.id]);
    if cfg!(windows) {
        assert_eq!(r.moved, 1, "{r:?}");
        let b = store.batches().unwrap();
        assert_eq!(
            fs::read(store.dir.join(&b[0].entries[0].stored)).unwrap(),
            b"analysed temporary file"
        );
        assert_eq!(fs::read(tmp.join("old.tmp")).unwrap(), b"third file");
        return;
    }
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(
        r.failed[0].reason.contains("kept in the quarantine"),
        "{r:?}"
    );
    let b = store.batches().unwrap();
    assert_eq!(b[0].entries[0].state, State::Attention);
    assert_eq!(
        fs::read(store.dir.join(&b[0].entries[0].stored)).unwrap(),
        b"intruder"
    );
    assert_eq!(fs::read(tmp.join("old.tmp")).unwrap(), b"third file");
    assert_eq!(
        fs::read(t.path().join("aside.tmp")).unwrap(),
        b"analysed temporary file"
    );
}

#[test]
fn a_folder_changed_with_equal_totals_after_the_copy_is_left_in_place() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d = job(&tmp, "job");
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(&store, &temp_opts(&tmp));
    let it = item(&a, "job").clone();
    let target = d.join("a.part");
    store.probe = probe(move |p, _| {
        if p == "after-copied" {
            let when = mtime(&target);
            fs::OpenOptions::new()
                .write(true)
                .open(&target)
                .and_then(|mut f| io::Write::write_all(&mut f, &noise(99, 4000)))?;
            set_mtime(&target, when);
        }
        Ok(())
    });
    let r = clean(&store, &a, &[it.id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(r.failed[0].reason.contains("file by file"), "{r:?}");
    assert_eq!(fs::read(d.join("a.part")).unwrap(), noise(99, 4000));
    assert_eq!(fs::read(d.join("z.part")).unwrap(), noise(13, 2000));
    assert!(store.batches().unwrap().is_empty());
    assert!(leftovers(&store.dir).is_empty());
}

#[test]
fn a_file_changed_with_equal_size_and_time_after_the_copy_is_left_in_place() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("files");
    let p = root.join("disk.img");
    write(&p, &noise(3, 100_000));
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(
        &store,
        &Options {
            large_roots: vec![s(&root)],
            ..opts()
        },
    );
    let it = item(&a, "disk.img").clone();
    let p2 = p.clone();
    store.probe = probe(move |point, _| {
        if point == "after-copied" {
            let when = mtime(&p2);
            fs::OpenOptions::new()
                .write(true)
                .open(&p2)
                .and_then(|mut f| io::Write::write_all(&mut f, &noise(4, 100_000)))?;
            set_mtime(&p2, when);
        }
        Ok(())
    });
    let r = clean(&store, &a, &[it.id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert_eq!(fs::read(&p).unwrap(), noise(4, 100_000));
    assert!(store.batches().unwrap().is_empty());
}

#[test]
fn a_write_between_the_comparison_and_the_removal_keeps_every_version() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d = job(&tmp, "job");
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(&store, &temp_opts(&tmp));
    let it = item(&a, "job").clone();
    let target = d.join("a.part");
    store.probe = probe(move |p, _| {
        if p == "before-source-removal" {
            fs::write(&target, noise(98, 4000))?;
        }
        Ok(())
    });
    let r = clean(&store, &a, &[it.id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(r.failed[0].reason.contains("file by file"), "{r:?}");
    assert_eq!(fs::read(d.join("a.part")).unwrap(), noise(98, 4000));
    assert_eq!(fs::read(d.join("deep/b.part")).unwrap(), noise(12, 3000));
    assert_eq!(fs::read(d.join("z.part")).unwrap(), noise(13, 2000));
    assert!(store.batches().unwrap().is_empty(), "{r:?}");
    assert!(leftovers(&tmp).is_empty());
}

fn manifest_path(store: &Store, id: &str) -> PathBuf {
    store.dir.join("quarantine").join(id).join("manifest.json")
}

fn set_state(mpath: &Path, state: &str) {
    let mut m: serde_json::Value = serde_json::from_slice(&fs::read(mpath).unwrap()).unwrap();
    m["entries"][0]["state"] = state.into();
    fs::write(mpath, serde_json::to_vec(&m).unwrap()).unwrap();
}

fn copy_tree(from: &Path, to: &Path) {
    if fs::metadata(from).unwrap().is_dir() {
        fs::create_dir_all(to).unwrap();
        for e in fs::read_dir(from).unwrap().flatten() {
            copy_tree(&e.path(), &to.join(e.file_name()));
        }
    } else {
        fs::copy(from, to).unwrap();
    }
}

struct Held {
    _t: tempfile::TempDir,
    store: Store,
    original: PathBuf,
    stored: PathBuf,
    mpath: PathBuf,
}

fn held_file() -> Held {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("old.bin"), &noise(21, 50_000));
    age(&tmp.join("old.bin"), 5);
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(&store, &temp_opts(&tmp));
    let r = clean(&store, &a, &[item(&a, "old.bin").id]);
    assert_eq!(r.moved, 1, "{r:?}");
    let id = r.batch.unwrap();
    let mpath = manifest_path(&store, &id);
    let stored = store
        .dir
        .join(&store.batches().unwrap()[0].entries[0].stored);
    Held {
        original: tmp.join("old.bin"),
        _t: t,
        store,
        stored,
        mpath,
    }
}

fn held_job() -> Held {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    job(&tmp, "job");
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(&store, &temp_opts(&tmp));
    let r = clean(&store, &a, &[item(&a, "job").id]);
    assert_eq!(r.moved, 1, "{r:?}");
    let id = r.batch.unwrap();
    let mpath = manifest_path(&store, &id);
    let stored = store
        .dir
        .join(&store.batches().unwrap()[0].entries[0].stored);
    Held {
        original: tmp.join("job"),
        _t: t,
        store,
        stored,
        mpath,
    }
}

#[test]
fn recovery_never_removes_the_original_when_the_quarantine_copy_is_missing() {
    let h = held_file();
    fs::copy(&h.stored, &h.original).unwrap();
    fs::remove_file(&h.stored).unwrap();
    set_state(&h.mpath, "copied");
    let rec = h.store.recover().unwrap();
    assert_eq!(rec.attention + rec.completed, 0, "{rec:?}");
    assert_eq!(fs::read(&h.original).unwrap(), noise(21, 50_000));
}

#[test]
fn recovery_never_removes_the_original_when_the_quarantine_copy_is_damaged() {
    let h = held_file();
    fs::copy(&h.stored, &h.original).unwrap();
    fs::write(&h.stored, noise(22, 50_000)).unwrap();
    set_state(&h.mpath, "copied");
    let rec = h.store.recover().unwrap();
    assert_eq!(rec.attention, 1, "{rec:?}");
    assert_eq!(fs::read(&h.original).unwrap(), noise(21, 50_000));
    assert_eq!(fs::read(&h.stored).unwrap(), noise(22, 50_000));
}

#[test]
fn pending_recovery_keeps_a_copy_that_differs_from_the_original() {
    let h = held_job();
    fs::create_dir_all(&h.original).unwrap();
    fs::copy(h.stored.join("a.part"), h.original.join("a.part")).unwrap();
    set_state(&h.mpath, "pending");
    let rec = h.store.recover().unwrap();
    assert_eq!(rec.attention, 1, "{rec:?}");
    assert!(whole_job(&h.stored));
}

#[test]
fn a_root_replaced_by_a_link_is_refused_even_for_the_same_file() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let elsewhere = t.path().join("documents");
    write(&tmp.join("old.tmp"), b"same file");
    age(&tmp.join("old.tmp"), 9);
    let store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(&store, &temp_opts(&tmp));
    let it = item(&a, "old.tmp").clone();
    fs::rename(&tmp, &elsewhere).unwrap();
    link_dir(&elsewhere, &tmp);
    let r = clean(&store, &a, &[it.id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(r.failed[0].reason.contains("another place"), "{r:?}");
    assert_eq!(fs::read(elsewhere.join("old.tmp")).unwrap(), b"same file");
}

#[test]
fn recovery_keeps_every_unique_copy_in_every_state() {
    type Setup = fn(&Held);
    let none: Setup = |_| {};
    let orig_only: Setup = |h| {
        copy_tree(&h.stored, &h.original);
        fs::remove_dir_all(&h.stored).unwrap();
    };
    let both_same: Setup = |h| copy_tree(&h.stored, &h.original);
    let orig_part: Setup = |h| {
        fs::create_dir_all(&h.original).unwrap();
        fs::copy(h.stored.join("a.part"), h.original.join("a.part")).unwrap();
    };
    let orig_changed: Setup = |h| {
        copy_tree(&h.stored, &h.original);
        fs::write(h.original.join("a.part"), noise(77, 4000)).unwrap();
    };
    let copy_damaged: Setup = |h| {
        copy_tree(&h.stored, &h.original);
        fs::write(h.stored.join("z.part"), noise(78, 2000)).unwrap();
    };
    let neither: Setup = |h| fs::remove_dir_all(&h.stored).unwrap();
    let cases: &[(&str, &str, Setup, Option<State>)] = &[
        ("pending", "original only", orig_only, None),
        ("pending", "copy only", none, Some(State::Moved)),
        ("pending", "both identical", both_same, None),
        (
            "pending",
            "original partial",
            orig_part,
            Some(State::Attention),
        ),
        ("pending", "neither", neither, Some(State::Attention)),
        ("copied", "original only", orig_only, None),
        ("copied", "copy only", none, Some(State::Moved)),
        (
            "copied",
            "original partly removed",
            orig_part,
            Some(State::Moved),
        ),
        ("copied", "both identical", both_same, Some(State::Moved)),
        (
            "copied",
            "original changed",
            orig_changed,
            Some(State::Attention),
        ),
        (
            "copied",
            "copy damaged",
            copy_damaged,
            Some(State::Attention),
        ),
        ("copied", "neither", neither, Some(State::Attention)),
        (
            "restoring",
            "original only",
            orig_only,
            Some(State::Restored),
        ),
        ("restoring", "copy only", none, Some(State::Moved)),
        (
            "restoring",
            "both identical",
            both_same,
            Some(State::Restored),
        ),
        (
            "restoring",
            "original partial",
            orig_part,
            Some(State::Moved),
        ),
        ("restoring", "neither", neither, Some(State::Attention)),
        ("moved", "copy only", none, Some(State::Moved)),
        (
            "attention",
            "both identical",
            both_same,
            Some(State::Attention),
        ),
    ];
    for (state, what, setup, after) in cases {
        let h = held_job();
        setup(&h);
        set_state(&h.mpath, state);
        let had_whole = whole_job(&h.original) || whole_job(&h.stored);
        let changed_orig = fs::read(h.original.join("a.part")).ok();
        let damaged_copy = fs::read(h.stored.join("z.part")).ok();
        h.store.recover().unwrap();
        let label = format!("{state}, {what}");
        if had_whole {
            assert!(
                whole_job(&h.original) || whole_job(&h.stored),
                "{label}: lost the only complete copy"
            );
        }
        if let Some(c) = changed_orig.filter(|c| *c == noise(77, 4000)) {
            assert_eq!(fs::read(h.original.join("a.part")).ok(), Some(c), "{label}");
        }
        if let Some(c) = damaged_copy.filter(|c| *c == noise(78, 2000)) {
            assert_eq!(fs::read(h.stored.join("z.part")).ok(), Some(c), "{label}");
            assert!(whole_job(&h.original), "{label}");
        }
        let b = h.store.batches().unwrap();
        let st = b.first().and_then(|b| b.entries.first()).map(|e| e.state);
        match after {
            Some(State::Restored) => assert!(
                b.is_empty() || st == Some(State::Restored),
                "{label}: {b:?}"
            ),
            Some(want) => assert_eq!(st, Some(*want), "{label}: {b:?}"),
            None => assert!(b.is_empty(), "{label}: {b:?}"),
        }
        assert!(
            leftovers(h.original.parent().unwrap()).is_empty(),
            "{label}"
        );
    }
}

#[test]
fn recovery_of_a_single_file_in_every_state() {
    for state in ["pending", "copied", "restoring"] {
        for (what, orig, copy) in [
            ("original only", true, false),
            ("copy only", false, true),
            ("both", true, true),
        ] {
            let h = held_file();
            if orig {
                fs::copy(&h.stored, &h.original).unwrap();
            }
            if !copy {
                fs::remove_file(&h.stored).unwrap();
            }
            set_state(&h.mpath, state);
            h.store.recover().unwrap();
            let here = fs::read(&h.original).ok() == Some(noise(21, 50_000));
            let held = fs::read(&h.stored).ok() == Some(noise(21, 50_000));
            assert!(here || held, "{state}, {what}: lost the file");
        }
    }
}

#[test]
fn a_partial_removal_failure_puts_the_item_back_and_the_batch_goes_on() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d1 = job(&tmp, "job1");
    let d2 = job(&tmp, "job2");
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(&store, &temp_opts(&tmp));
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    store.probe = probe(move |p, at| {
        if p == "unlink"
            && at.to_string_lossy().contains("job1")
            && n2.fetch_add(1, Ordering::SeqCst) == 1
        {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(())
    });
    let r = clean(&store, &a, &[item(&a, "job1").id, item(&a, "job2").id]);
    assert_eq!(r.moved, 1, "{r:?}");
    assert_eq!(r.failed.len(), 1, "{r:?}");
    assert!(r.failed[0].path.ends_with("job1"), "{r:?}");
    assert!(r.failed[0].reason.contains("permission denied"), "{r:?}");
    assert!(r.failed[0].reason.contains("put back"), "{r:?}");
    assert!(whole_job(&d1));
    assert!(!d2.exists());
    let b = store.batches().unwrap();
    assert_eq!(b[0].entries.len(), 1);
    assert!(whole_job(&store.dir.join(&b[0].entries[0].stored)));
    assert!(leftovers(&store.dir).is_empty());
}

#[test]
fn a_removal_refused_at_the_first_entry_leaves_the_item() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d = job(&tmp, "job");
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(&store, &temp_opts(&tmp));
    store.probe = probe(|p, _| {
        if p == "unlink" {
            return Err(io::Error::from(io::ErrorKind::ReadOnlyFilesystem));
        }
        Ok(())
    });
    let r = clean(&store, &a, &[item(&a, "job").id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(r.failed[0].reason.contains("read-only"), "{r:?}");
    assert!(whole_job(&d));
    assert!(store.batches().unwrap().is_empty());
}

#[test]
fn transient_errors_are_retried() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    write(&tmp.join("a.tmp"), b"a");
    write(&tmp.join("b.tmp"), b"b");
    age(&tmp.join("a.tmp"), 5);
    age(&tmp.join("b.tmp"), 5);
    let mut store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(&store, &temp_opts(&tmp));
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    store.probe = probe(move |p, at| {
        if p == "rename" {
            if at.ends_with("b.tmp") {
                return Err(io::Error::from(io::ErrorKind::ResourceBusy));
            }
            if n2.fetch_add(1, Ordering::SeqCst) < 2 {
                return Err(io::Error::from(io::ErrorKind::ResourceBusy));
            }
        }
        Ok(())
    });
    let r = clean(&store, &a, &[item(&a, "a.tmp").id, item(&a, "b.tmp").id]);
    assert_eq!(r.moved, 1, "{r:?}");
    assert_eq!(n.load(Ordering::SeqCst), 3);
    assert!(!tmp.join("a.tmp").exists());
    assert!(r.failed[0].path.ends_with("b.tmp"), "{r:?}");
    assert!(r.failed[0].reason.contains("in use"), "{r:?}");
    assert_eq!(fs::read(tmp.join("b.tmp")).unwrap(), b"b");
}

#[test]
fn transient_errors_while_copying_are_retried() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d = job(&tmp, "job");
    let mut store = Store::open(&t.path().join("data")).unwrap();
    store.copy_always = true;
    let a = analysed(&store, &temp_opts(&tmp));
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    store.probe = probe(move |p, _| {
        if matches!(p, "copy-open" | "unlink" | "partial-rename")
            && n2.fetch_add(1, Ordering::SeqCst).is_multiple_of(2)
        {
            return Err(io::Error::from(io::ErrorKind::ResourceBusy));
        }
        Ok(())
    });
    let r = clean(&store, &a, &[item(&a, "job").id]);
    assert_eq!((r.moved, r.failed.len()), (1, 0), "{r:?}");
    assert!(!d.exists());
    let b = store.batches().unwrap();
    assert!(whole_job(&store.dir.join(&b[0].entries[0].stored)));
}

#[test]
fn the_quarantine_limit_and_the_free_space_margin_refuse_a_clean() {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d = job(&tmp, "job");
    let mut store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(&store, &temp_opts(&tmp));
    let id = item(&a, "job").id;
    let u = store
        .set_settings(&Settings {
            quarantine_limit: Some(5000),
            free_margin: 1 << 20,
        })
        .unwrap();
    assert_eq!((u.limit, u.margin, u.items), (Some(5000), 1 << 20, 0));
    let e = store
        .clean(&a.id, &[id], &never(), &mut |_, _| {})
        .unwrap_err();
    assert!(e.to_string().contains("limit"), "{e}");
    assert!(whole_job(&d));

    store
        .set_settings(&Settings {
            quarantine_limit: None,
            free_margin: 1 << 20,
        })
        .unwrap();
    store.copy_always = true;
    store.free_space_override = Some((1 << 20) + 8000);
    let e = store
        .clean(&a.id, &[id], &never(), &mut |_, _| {})
        .unwrap_err();
    assert!(e.to_string().contains("free space"), "{e}");
    assert!(whole_job(&d));

    store.free_space_override = Some((1 << 20) + 9000);
    let r = clean(&store, &a, &[id]);
    assert_eq!(r.moved, 1, "{r:?}");
    let u = store.usage().unwrap();
    assert_eq!((u.batches, u.items, u.bytes), (1, 1, 9000));
    assert_eq!(u.free, Some((1 << 20) + 9000));
    assert_eq!(store.settings().quarantine_limit, None);
}

#[test]
fn the_default_margin_is_kept_free() {
    let t = tempfile::tempdir().unwrap();
    let store = Store::open(t.path()).unwrap();
    assert_eq!(store.settings().free_margin, 1 << 30);
    assert_eq!(store.settings().quarantine_limit, None);
    let u = store.usage().unwrap();
    assert!(u.free.is_some());
    assert_eq!((u.items, u.bytes), (0, 0));
}

#[test]
fn unknown_application_data_is_never_preselected() {
    let t = tempfile::tempdir().unwrap();
    let cache = t.path().join("cache");
    let tmp = t.path().join("tmp");
    let files = t.path().join("files");
    write(&cache.join("someapp/state.bin"), b"unknown");
    write(
        &cache.join("otherapp/thumbnails/x.bin"),
        b"nested known name",
    );
    write(&cache.join("thumbnails/a.bin"), b"thumb");
    write(&cache.join("fontconfig"), b"a file with a known name");
    write(&cache.join("session.lock"), b"loose file");
    write(&tmp.join("old.tmp"), b"temp");
    age(&tmp.join("old.tmp"), 9);
    write(&files.join("a/big.iso"), &noise(5, 70_000));
    write(&files.join("b/big.iso"), &noise(5, 70_000));
    let a = analyze(
        &Options {
            cache: true,
            cache_dirs: vec![s(&cache)],
            temp: true,
            temp_dirs: vec![s(&tmp)],
            large_roots: vec![s(&files)],
            dupe_roots: vec![s(&files)],
            ..opts()
        },
        &never(),
        &mut |_, _| {},
    )
    .unwrap();
    for n in ["someapp", "otherapp", "session.lock"] {
        assert_eq!(item(&a, n).kind, Kind::AppData, "{n}");
    }
    for i in &a.items {
        if matches!(i.kind, Kind::AppData | Kind::UserFiles)
            || matches!(i.category, Category::Large | Category::Duplicate)
        {
            assert!(!i.recommended, "{i:?}");
        }
    }
    assert!(item(&a, "thumbnails").recommended);
    assert!(a.items.iter().any(|i| i.category == Category::Duplicate));
}

fn files_named(dir: &Path, n: &[(&str, &[u8])]) {
    for (rel, data) in n {
        write(&dir.join(rel), data);
    }
}

#[test]
fn folders_are_compared_file_by_file_not_by_totals() {
    let t = tempfile::tempdir().unwrap();
    let x = t.path().join("x");
    let y = t.path().join("y");
    let z = t.path().join("z");
    let w = t.path().join("w");
    files_named(&x, &[("a", b"abc"), ("sub/b", b"def")]);
    files_named(&y, &[("a", b"abd"), ("sub/b", b"dee")]);
    files_named(&z, &[("c", b"abc"), ("sub/b", b"def")]);
    files_named(&w, &[("a", b"abc"), ("sub/b", b"def")]);
    fs::create_dir(w.join("empty")).unwrap();
    let m = |p: &Path| tree::manifest_at(p).unwrap();
    assert!(tree::same_content(&m(&x), &m(&x)));
    assert!(!tree::same_content(&m(&x), &m(&y)));
    assert!(!tree::same_content(&m(&x), &m(&z)));
    assert!(!tree::same_content(&m(&x), &m(&w)));
    assert!(tree::covered(&m(&x), &m(&w)));
    assert!(!tree::covered(&m(&w), &m(&x)));
    assert_ne!(tree::digest(&m(&x)), tree::digest(&m(&y)));
}

#[cfg(unix)]
#[test]
fn a_link_on_the_way_to_an_analysed_location_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let real = t.path().join("real");
    fs::create_dir_all(real.join("inner")).unwrap();
    std::os::unix::fs::symlink(&real, t.path().join("alias")).unwrap();
    let base = fs::canonicalize(t.path()).unwrap();
    assert!(tree::Dir::open_nofollow(&base.join("real/inner")).is_ok());
    assert!(tree::Dir::open_nofollow(&base.join("alias/inner")).is_err());
    let d = tree::Dir::open_nofollow(&base).unwrap();
    assert!(d.step(std::ffi::OsStr::new("alias")).is_err());
    assert!(d.sub(std::ffi::OsStr::new("alias")).is_err());
}

#[cfg(unix)]
#[test]
fn permission_errors_leave_items_in_place_with_a_reason() {
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("skipped: permissions are not enforced for root");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let d = job(&tmp, "job");
    write(&d.join("locked/f.part"), &noise(14, 1000));
    age(&d.join("locked/f.part"), 5);
    let root = t.path().join("files");
    write(&root.join("ro/big.bin"), &noise(15, 100_000));
    write(&root.join("rw/big2.bin"), &noise(16, 100_000));
    let mut store = Store::open(&t.path().join("data")).unwrap();
    let a = analysed(
        &store,
        &Options {
            large_roots: vec![s(&root)],
            ..temp_opts(&tmp)
        },
    );
    let mode = |p: &Path, m: u32| fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    mode(&d.join("locked"), 0o555);
    mode(&root.join("ro"), 0o555);
    let r = clean(
        &store,
        &a,
        &[item(&a, "ro/big.bin").id, item(&a, "rw/big2.bin").id],
    );
    assert_eq!(r.moved, 1, "{r:?}");
    assert!(r.failed[0].reason.contains("permission denied"), "{r:?}");
    assert!(root.join("ro/big.bin").exists());
    store.copy_always = true;
    let r = clean(&store, &a, &[item(&a, "job").id]);
    assert_eq!(r.moved, 0, "{r:?}");
    assert!(r.failed[0].reason.contains("permission denied"), "{r:?}");
    assert!(r.failed[0].reason.contains("put back"), "{r:?}");
    assert!(whole_job(&d));
    assert_eq!(fs::read(d.join("locked/f.part")).unwrap(), noise(14, 1000));
    mode(&d.join("locked"), 0o755);
    mode(&root.join("ro"), 0o755);
}

#[cfg(windows)]
#[test]
fn a_file_held_open_without_sharing_is_reported_and_left_in_place() {
    use std::os::windows::fs::OpenOptionsExt;
    for copy in [false, true] {
        let t = tempfile::tempdir().unwrap();
        let tmp = t.path().join("tmp");
        write(&tmp.join("locked.tmp"), b"held open");
        write(&tmp.join("free.tmp"), b"free");
        age(&tmp.join("locked.tmp"), 5);
        age(&tmp.join("free.tmp"), 5);
        let mut store = Store::open(&t.path().join("data")).unwrap();
        store.copy_always = copy;
        let a = analysed(&store, &temp_opts(&tmp));
        let h = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(tmp.join("locked.tmp"))
            .unwrap();
        let r = clean(
            &store,
            &a,
            &[item(&a, "locked.tmp").id, item(&a, "free.tmp").id],
        );
        drop(h);
        assert_eq!(r.moved, 1, "copy {copy}: {r:?}");
        assert!(r.failed[0].path.ends_with("locked.tmp"), "{r:?}");
        let why = &r.failed[0].reason;
        assert!(
            why.contains("in use") || why.contains("access denied"),
            "copy {copy}: {why}"
        );
        assert_eq!(fs::read(tmp.join("locked.tmp")).unwrap(), b"held open");
        assert!(!tmp.join("free.tmp").exists());
    }
}
