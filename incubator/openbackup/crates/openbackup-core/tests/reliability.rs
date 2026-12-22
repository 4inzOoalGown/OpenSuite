mod fixtures;

use fixtures::*;
use openbackup_core::backup::{backup, Options};
use openbackup_core::prune::{forget, prune};
use openbackup_core::repo::Repo;
use openbackup_core::report::{Outcome, Progress};
use openbackup_core::restore::{self, plan, restore};
use openbackup_core::snapshot::{Entry, Kind, Mode, Snapshot, Summary};
use openbackup_core::verify::{self, verify};
use openbackup_core::{Conflict, Decision, Env, Error};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

fn full_verify(repo: &Repo) -> openbackup_core::report::Report {
    run(|e| {
        verify(
            repo,
            &verify::Options {
                snapshots: vec![],
                read_data: true,
                sample_percent: None,
            },
            e,
        )
    })
    .unwrap()
}

fn base() -> (T, Repo, String) {
    let t = T::new();
    make_tree(&t.p("src"), 3);
    let repo = Repo::init(&t.p("repo"), None, fast_kdf()).unwrap();
    let r = run(|e| backup(&repo, Options::new(t.p("src")), e)).unwrap();
    assert_eq!(r.outcome, Outcome::Completed);
    let v = full_verify(&repo);
    assert_eq!(v.outcome, Outcome::Completed);
    (t, repo, r.snapshot.unwrap())
}

fn add_data(src: &Path, mib: usize, seed: u64) {
    let mut r = Rng::new(seed);
    for i in 0..mib {
        write(&src.join(format!("new/{i}.bin")), &r.bytes(1 << 20));
    }
}

fn assert_previous_intact(t: &T, repo: &Repo, snap: &str) {
    assert_eq!(repo.list("snapshots").unwrap(), vec![snap.to_string()]);
    let v = full_verify(repo);
    assert!(
        matches!(v.outcome, Outcome::Completed | Outcome::Warnings),
        "{:?}",
        v.problems
    );
    assert!(
        v.problems
            .iter()
            .all(|p| p.kind == "unindexed_pack" || p.kind == "temporary_file"),
        "{:?}",
        v.problems
    );
    let out = t.p(&format!("check-{}", openbackup_core::random_id(3)));
    let rr = run(|e| {
        restore(
            repo,
            restore::Options {
                snapshot: snap.into(),
                target: out.clone(),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(rr.outcome, Outcome::Completed, "{:?}", rr.problems);
    assert_eq!(
        snapshot_of(&out)["docs/notes/b.md"],
        snapshot_of(&t.p("src"))["docs/notes/b.md"]
    );
}

#[test]
fn destination_io_error_mid_backup_keeps_previous_snapshot_valid() {
    let (t, repo, snap) = base();
    add_data(&t.p("src"), 40, 4);
    let mut o = Options::new(t.p("src"));
    o.faults.fail_after_bytes = Some(20 << 20);
    let r = run(|e| backup(&repo, o, e)).unwrap();
    assert_eq!(r.outcome, Outcome::Failed);
    assert!(
        r.error.as_deref().unwrap().contains("destination error")
            && r.error.as_deref().unwrap().contains("injected"),
        "{:?}",
        r.error
    );
    assert!(r.snapshot.is_none());
    assert!(repo.tmp_files().is_empty(), "partial pack removed");
    assert_previous_intact(&t, &repo, &snap);
    let again = run(|e| backup(&repo, Options::new(t.p("src")), e)).unwrap();
    assert_eq!(again.outcome, Outcome::Completed);
    assert!(
        stat(&again, "new_bytes") < 40 << 20,
        "finished packs of the failed run are reused: {}",
        stat(&again, "new_bytes")
    );
    assert_eq!(full_verify(&repo).outcome, Outcome::Completed);
}

#[test]
fn destination_folder_disappearing_is_reported() {
    let (t, repo, snap) = base();
    add_data(&t.p("src"), 40, 5);
    let tmp = t.p("repo/tmp");
    let gone = t.p("repo/tmp-gone");
    let mut o = Options::new(t.p("src"));
    let (a, b) = (tmp.clone(), gone.clone());
    o.faults.after_pack = Some(Box::new(move |n| {
        if n == 1 {
            fs::rename(&a, &b).unwrap();
        }
    }));
    let r = run(|e| backup(&repo, o, e)).unwrap();
    assert_eq!(r.outcome, Outcome::Failed);
    let msg = r.error.clone().unwrap();
    assert!(
        msg.contains("destination error") && msg.contains("tmp"),
        "{msg}"
    );
    fs::rename(&gone, &tmp).unwrap();
    assert_previous_intact(&t, &repo, &snap);
}

#[test]
fn disk_full_is_checked_before_and_handled_during_backup() {
    let (t, repo, snap) = base();
    add_data(&t.p("src"), 40, 6);
    let mut sink = |_: &Progress| {};
    let tiny = |_: &Path| Ok(10u64 << 20);
    let mut env = Env {
        cancel: &NO,
        free: &tiny,
        progress: &mut sink,
    };
    let e = backup(&repo, Options::new(t.p("src")), &mut env).unwrap_err();
    assert!(matches!(e, Error::NoSpace { .. }), "{e}");
    assert!(repo.all_packs().unwrap().len() == 1 && repo.tmp_files().is_empty());

    let calls = Arc::new(AtomicU64::new(0));
    let c2 = calls.clone();
    let shrinking = move |_: &Path| {
        Ok(if c2.fetch_add(1, Ordering::SeqCst) < 2 {
            1u64 << 40
        } else {
            70u64 << 20
        })
    };
    let mut env = Env {
        cancel: &NO,
        free: &shrinking,
        progress: &mut sink,
    };
    let r = backup(&repo, Options::new(t.p("src")), &mut env).unwrap();
    assert_eq!(r.outcome, Outcome::NoSpace, "{:?}", r.error);
    assert!(r.error.unwrap().contains("not enough free space"));
    assert_previous_intact(&t, &repo, &snap);

    let mut o = Options::new(t.p("src"));
    o.faults.fail_after_bytes = Some(5 << 20);
    o.faults.fail_errno = Some(if cfg!(windows) { 112 } else { 28 });
    let r = run(|e| backup(&repo, o, e)).unwrap();
    assert_eq!(r.outcome, Outcome::NoSpace);
    assert!(repo.tmp_files().is_empty());
    assert_previous_intact(&t, &repo, &snap);
}

#[test]
fn corrupted_chunk_is_detected_by_verify_and_restore() {
    let (t, repo, snap) = base();
    let ix = repo.load_index().unwrap();
    let s = repo.load_snapshot(&snap).unwrap();
    let e = s
        .entries
        .iter()
        .find(|e| e.path == "docs/notes/b.md")
        .unwrap();
    let id = openbackup_core::repo::parse_id(&e.chunks[0]).unwrap();
    let loc = ix.map[&id];
    let pack = repo.pack_path(&ix.packs[loc.pack as usize]);
    let mut b = fs::read(&pack).unwrap();
    b[loc.offset as usize + 100] ^= 0x40;
    fs::write(&pack, b).unwrap();

    let v = full_verify(&repo);
    assert_eq!(v.outcome, Outcome::Damaged);
    assert_eq!(stat(&v, "chunks_damaged"), 1);
    assert_eq!(stat(&v, "files_affected"), 1);
    assert!(
        v.problems
            .iter()
            .any(|p| p.kind == "file_damaged" && p.path.ends_with("docs/notes/b.md")),
        "{:?}",
        v.problems
    );
    assert!(
        repo.verified().iter().all(|m| m.snapshot != snap),
        "verified mark removed"
    );

    let rr = run(|e| {
        restore(
            &repo,
            restore::Options {
                snapshot: snap.clone(),
                target: t.p("out"),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(rr.outcome, Outcome::Damaged);
    assert_eq!(stat(&rr, "failed"), 1);
    assert!(
        !t.p("out/docs/notes/b.md").exists(),
        "damaged file not written"
    );
    assert!(t.p("out/docs/notes/a.md").exists());
    assert!(fs::read_dir(t.p("out/docs/notes")).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".part")));
}

#[test]
fn corrupted_metadata_is_detected() {
    let (t, repo, snap) = base();
    let p = t.p(&format!("repo/snapshots/{snap}.json"));
    let mut b = fs::read(&p).unwrap();
    let i = b.iter().position(|&c| c == b'r').unwrap();
    b[i] = b's';
    fs::write(&p, b).unwrap();
    let v = full_verify(&repo);
    assert_eq!(v.outcome, Outcome::Damaged);
    assert!(
        v.problems
            .iter()
            .any(|p| p.kind == "snapshot_damaged" && p.message.contains("content hash")),
        "{:?}",
        v.problems
    );
    assert!(matches!(repo.load_snapshot(&snap), Err(Error::Corrupt(_))));
    let e = run(|e| {
        restore(
            &repo,
            restore::Options {
                snapshot: snap.clone(),
                target: t.p("out"),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap_err();
    assert!(e.to_string().contains("damaged"), "{e}");

    let ixf = repo.list("index").unwrap()[0].clone();
    fs::write(t.p(&format!("repo/index/{ixf}.json")), b"{broken").unwrap();
    let v = full_verify(&repo);
    assert!(v.problems.iter().any(|p| p.kind == "index_damaged"));
    let e = run(|e| prune(&repo, e)).unwrap_err();
    assert!(e.to_string().contains("prune refused"), "{e}");
}

#[test]
fn encrypted_and_truncated_corruption_is_detected() {
    let t = T::new();
    make_tree(&t.p("src"), 8);
    let repo = Repo::init(&t.p("repo"), Some("pw"), fast_kdf()).unwrap();
    run(|e| backup(&repo, Options::new(t.p("src")), e)).unwrap();
    let (pack, size) = repo.all_packs().unwrap()[0].clone();
    let p = repo.pack_path(&pack);
    let mut b = fs::read(&p).unwrap();
    b[40] ^= 1;
    fs::write(&p, &b).unwrap();
    let v = full_verify(&repo);
    assert_eq!(v.outcome, Outcome::Damaged);
    assert!(
        v.problems
            .iter()
            .any(|p| p.kind == "chunk_damaged" && p.message.contains("authentication failed")),
        "{:?}",
        v.problems
    );
    fs::OpenOptions::new()
        .write(true)
        .open(&p)
        .unwrap()
        .set_len(size / 2)
        .unwrap();
    let v = full_verify(&repo);
    assert!(
        v.problems.iter().any(|p| p.kind == "pack_trailer_damaged"),
        "{:?}",
        v.problems
    );
    assert!(stat(&v, "chunks_damaged") > 1);
}

#[test]
fn file_changed_during_backup_is_detected_and_reported() {
    let t = T::new();
    make_tree(&t.p("src"), 10);
    let repo = Repo::init(&t.p("repo"), None, fast_kdf()).unwrap();
    let mut o = Options::new(t.p("src"));
    let target = t.p("src/docs/report.txt");
    o.hooks.after_read = Some(Box::new(move |rel| {
        if rel == "docs/report.txt" {
            use std::io::Write;
            fs::OpenOptions::new()
                .append(true)
                .open(&target)
                .unwrap()
                .write_all(b"appended while reading\n")
                .unwrap();
        }
    }));
    let r = run(|e| backup(&repo, o, e)).unwrap();
    assert_eq!(r.outcome, Outcome::Warnings);
    assert_eq!(stat(&r, "changed_during_backup"), 1);
    let p = r
        .problems
        .iter()
        .find(|p| p.kind == "changed_during_backup")
        .unwrap();
    assert_eq!(p.path, "docs/report.txt");
    let s = repo.load_snapshot(r.snapshot.as_ref().unwrap()).unwrap();
    assert!(
        s.entries
            .iter()
            .find(|e| e.path == "docs/report.txt")
            .unwrap()
            .changed
    );
    let r2 = run(|e| backup(&repo, Options::new(t.p("src")), e)).unwrap();
    assert_eq!(stat(&r2, "files_read"), 1, "changed file is read again");
    assert_eq!(r2.outcome, Outcome::Completed);
}

#[test]
fn unreadable_files_do_not_abort_the_backup() {
    let t = T::new();
    make_tree(&t.p("src"), 11);
    let repo = Repo::init(&t.p("repo"), None, fast_kdf()).unwrap();
    let locked = t.p("src/docs/notes/a.md");
    #[cfg(unix)]
    let real = {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        fs::File::open(&locked).is_err()
    };
    #[cfg(not(unix))]
    let real = {
        let _ = &locked;
        false
    };
    let mut o = Options::new(t.p("src"));
    if !real {
        o.hooks.deny_read = vec!["docs/notes/a.md".into()];
    }
    eprintln!(
        "permission error source: {}",
        if real { "real chmod 000" } else { "injected" }
    );
    let r = run(|e| backup(&repo, o, e)).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
    }
    assert_eq!(r.outcome, Outcome::Warnings);
    assert!(r.snapshot.is_some());
    let p = r
        .problems
        .iter()
        .find(|p| p.kind == "permission_denied")
        .unwrap();
    assert_eq!(p.path, "docs/notes/a.md");
    let s = repo.load_snapshot(r.snapshot.as_ref().unwrap()).unwrap();
    assert!(s.entries.iter().all(|e| e.path != "docs/notes/a.md"));
    assert!(s.entries.iter().any(|e| e.path == "docs/notes/b.md"));
}

#[cfg(unix)]
#[test]
fn symlinks_are_stored_as_links_and_never_followed() {
    let t = T::new();
    write(&t.p("outside/huge.bin"), &Rng::new(1).bytes(2 << 20));
    write(&t.p("src/a.txt"), b"a");
    std::os::unix::fs::symlink(t.p("outside"), t.p("src/dir-link")).unwrap();
    std::os::unix::fs::symlink("does-not-exist", t.p("src/dangling")).unwrap();
    let repo = Repo::init(&t.p("repo"), None, fast_kdf()).unwrap();
    let r = run(|e| backup(&repo, Options::new(t.p("src")), e)).unwrap();
    assert_eq!(r.outcome, Outcome::Completed);
    assert_eq!(stat(&r, "symlinks"), 2);
    assert!(stat(&r, "new_bytes") < 100);
    run(|e| {
        restore(
            &repo,
            restore::Options {
                snapshot: "latest".into(),
                target: t.p("out"),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(fs::read_link(t.p("out/dir-link")).unwrap(), t.p("outside"));
    assert_eq!(
        fs::read_link(t.p("out/dangling")).unwrap().to_str(),
        Some("does-not-exist")
    );
}

static STOP: AtomicBool = AtomicBool::new(false);

#[test]
fn interrupted_restore_leaves_no_half_written_files() {
    let (t, repo, snap) = base();
    let mut sink = |_: &Progress| {};
    let mut env = Env {
        cancel: &STOP,
        free: &big_free,
        progress: &mut sink,
    };
    let hooks = restore::Hooks {
        after_bytes: Some(Box::new(|n| {
            if n > 1 << 20 {
                STOP.store(true, Ordering::SeqCst)
            }
        })),
    };
    let r = restore(
        &repo,
        restore::Options {
            snapshot: snap.clone(),
            target: t.p("out"),
            ..Default::default()
        },
        &mut env,
        hooks,
    )
    .unwrap();
    STOP.store(false, Ordering::SeqCst);
    assert_eq!(r.outcome, Outcome::Cancelled);
    let got = snapshot_of(&t.p("out"));
    let want = snapshot_of(&t.p("src"));
    assert!(!got.keys().any(|k| k.ends_with(".part")), "{got:?}");
    assert!(
        !got.contains_key("photos/big.bin"),
        "interrupted file not visible"
    );
    for (k, v) in &got {
        if let Node::File(_) = v {
            assert_eq!(Some(v), want.get(k), "{k} complete");
        }
    }
    let leftover = t.p("out/photos/.big.bin.obk-deadbeef.part");
    fs::write(&leftover, b"half").unwrap();
    let p = plan(
        &repo,
        &restore::Options {
            snapshot: snap.clone(),
            target: t.p("out"),
            ..Default::default()
        },
        &big_free,
    )
    .unwrap();
    assert_eq!(p.leftovers.len(), 1);
    let r2 = run(|e| {
        restore(
            &repo,
            restore::Options {
                snapshot: snap,
                target: t.p("out"),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert!(r2.problems.iter().any(|p| p.kind == "leftover_removed"));
    assert!(!leftover.exists());
    let mut want = want;
    want.remove("cache");
    want.remove("cache/x.tmp");
    let mut got = snapshot_of(&t.p("out"));
    got.remove("cache");
    got.remove("cache/x.tmp");
    assert_eq!(got, want);
}

#[test]
fn restore_never_overwrites_silently() {
    let (t, repo, snap) = base();
    let out = t.p("out");
    write(&out.join("docs/report.txt"), b"my newer local edit");
    write(&out.join("docs/notes/a.md"), b"local a");
    let o = |c: Conflict, d: HashMap<String, Decision>| restore::Options {
        snapshot: snap.clone(),
        target: out.clone(),
        paths: vec!["docs".into()],
        conflict: c,
        decisions: d,
    };
    let p = plan(&repo, &o(Conflict::Skip, HashMap::new()), &big_free).unwrap();
    assert_eq!(p.conflicts_total, 2);
    assert_eq!(p.conflicts[0].existing, "file");
    let r = run(|e| {
        restore(
            &repo,
            o(Conflict::Skip, HashMap::new()),
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(stat(&r, "skipped_conflicts"), 2);
    assert_eq!(r.outcome, Outcome::Warnings);
    assert_eq!(
        fs::read(out.join("docs/report.txt")).unwrap(),
        b"my newer local edit"
    );
    let r = run(|e| {
        restore(
            &repo,
            o(Conflict::Rename, HashMap::new()),
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(
        stat(&r, "renamed"),
        3,
        "b.md was restored by the first run and now conflicts too"
    );
    assert_eq!(
        fs::read(out.join("docs/report.txt")).unwrap(),
        b"my newer local edit"
    );
    assert_eq!(
        sha(&fs::read(out.join("docs/report (restored 1).txt")).unwrap()),
        sha(&fs::read(t.p("src/docs/report.txt")).unwrap())
    );
    let mut d = HashMap::new();
    d.insert("docs/report.txt".to_string(), Decision::Overwrite);
    let r = run(|e| restore(&repo, o(Conflict::Ask, d), e, Default::default())).unwrap();
    assert_eq!(stat(&r, "overwritten"), 1);
    assert!(stat(&r, "skipped_conflicts") >= 1, "no decision means keep");
    assert_eq!(fs::read(out.join("docs/notes/a.md")).unwrap(), b"local a");
    assert_eq!(
        sha(&fs::read(out.join("docs/report.txt")).unwrap()),
        sha(&fs::read(t.p("src/docs/report.txt")).unwrap())
    );
}

#[test]
fn last_verified_snapshot_is_never_deleted_and_prune_keeps_data_consistent() {
    let (t, repo, s1) = base();
    add_data(&t.p("src"), 3, 12);
    let r2 = run(|e| backup(&repo, Options::new(t.p("src")), e)).unwrap();
    let s2 = r2.snapshot.unwrap();
    let e = forget(&repo, std::slice::from_ref(&s1), None).unwrap_err();
    assert!(e.to_string().contains("last verified snapshot"), "{e}");
    assert_eq!(repo.list("snapshots").unwrap().len(), 2);
    let r = forget(&repo, &[], Some(0)).unwrap();
    assert_eq!(stat(&r, "snapshots_removed"), 1);
    assert_eq!(repo.list("snapshots").unwrap(), vec![s1.clone()]);
    let p = run(|e| prune(&repo, e)).unwrap();
    assert_eq!(p.outcome, Outcome::Completed, "{:?}", p.error);
    assert!(
        stat(&p, "bytes_freed") >= 3 << 20,
        "{}",
        stat(&p, "bytes_freed")
    );
    assert_eq!(full_verify(&repo).outcome, Outcome::Completed);
    let _ = s2;
    assert_previous_intact(&t, &repo, &s1);

    let t2 = T::new();
    make_tree(&t2.p("src"), 13);
    let repo2 = Repo::init(&t2.p("repo"), None, fast_kdf()).unwrap();
    let a = run(|e| backup(&repo2, Options::new(t2.p("src")), e))
        .unwrap()
        .snapshot
        .unwrap();
    let e = forget(&repo2, &[a], None).unwrap_err();
    assert!(e.to_string().contains("no snapshot is verified"), "{e}");
}

#[test]
fn crafted_snapshot_paths_cannot_escape_the_target() {
    let t = T::new();
    let repo = Repo::init(&t.p("repo"), None, fast_kdf()).unwrap();
    let mk = |p: &str| Entry {
        path: p.into(),
        kind: Kind::File,
        size: 0,
        mtime_ns: 0,
        mode: None,
        inode: None,
        target: None,
        chunks: vec![],
        blake3: Some(blake3::hash(b"").to_hex().to_string()),
        changed: false,
    };
    let s = Snapshot {
        version: 1,
        time: 1,
        finished: 1,
        host: "h".into(),
        source: "/s".into(),
        profile: None,
        parent: None,
        mode: Mode::Full,
        excludes: vec![],
        summary: Summary::default(),
        entries: vec![mk("../evil.txt"), mk("/abs.txt"), mk("ok.txt")],
    };
    let id = repo.save_snapshot(&s).unwrap();
    let r = run(|e| {
        restore(
            &repo,
            restore::Options {
                snapshot: id,
                target: t.p("out"),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(stat(&r, "files_restored"), 1);
    assert_eq!(
        r.problems
            .iter()
            .filter(|p| p.kind == "unsafe_path")
            .count(),
        2
    );
    assert!(!t.p("evil.txt").exists());
    assert!(t.p("out/ok.txt").exists());
    let v = full_verify(&repo);
    assert!(v
        .problems
        .iter()
        .any(|p| p.kind == "snapshot_damaged" && p.message.contains("unsafe path")));
}

#[cfg(unix)]
#[test]
fn restore_does_not_follow_symlinks_in_the_target() {
    let (t, repo, snap) = base();
    fs::create_dir_all(t.p("elsewhere")).unwrap();
    fs::create_dir_all(t.p("out")).unwrap();
    std::os::unix::fs::symlink(t.p("elsewhere"), t.p("out/docs")).unwrap();
    let r = run(|e| {
        restore(
            &repo,
            restore::Options {
                snapshot: snap,
                target: t.p("out"),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert!(
        r.problems
            .iter()
            .any(|p| p.kind == "blocked" && p.path == "docs"),
        "{:?}",
        r.problems
    );
    assert_eq!(fs::read_dir(t.p("elsewhere")).unwrap().count(), 0);
    assert!(t.p("out/photos/big.bin").exists());
}

#[test]
fn locks_block_prune_during_backup_and_stale_locks_need_explicit_removal() {
    let (_t, repo, _) = base();
    let l = repo.lock(false).unwrap();
    let e = run(|e| prune(&repo, e)).unwrap_err();
    assert!(matches!(e, Error::Locked(_)), "{e}");
    assert!(e.to_string().contains("in use by process"), "{e}");
    drop(l);
    assert!(repo.locks().is_empty());
    run(|e| prune(&repo, e)).unwrap();
    let stale = serde_json::json!({ "exclusive": true, "host": openbackup_core::repo::host(), "pid": 999_999_999u32, "time": 1, "heartbeat": 1 });
    fs::write(repo.root.join("locks/old.json"), stale.to_string()).unwrap();
    assert!(repo.locks()[0].stale);
    for _ in 0..2 {
        let e = repo
            .lock(false)
            .err()
            .expect("a stale lock is never removed silently");
        assert!(e.to_string().contains("stale exclusive lock"), "{e}");
        assert_eq!(repo.locks().len(), 1);
    }
    let live = serde_json::json!({ "exclusive": false, "host": "other-host", "pid": 1u32, "time": openbackup_core::now_ms(), "heartbeat": openbackup_core::now_ms() });
    fs::write(repo.root.join("locks/live.json"), live.to_string()).unwrap();
    let e = repo
        .break_locks(&["live.json".to_string()], false)
        .unwrap_err();
    assert!(e.to_string().contains("not stale"), "{e}");
    assert_eq!(
        repo.break_locks(&["old.json".to_string()], false).unwrap(),
        1
    );
    assert_eq!(repo.locks().len(), 1);
    let shared = repo.lock(false).unwrap();
    drop(shared);
    assert!(run(|e| prune(&repo, e)).is_err());
    assert_eq!(
        repo.break_locks(&["live.json".to_string()], true).unwrap(),
        1
    );
    run(|e| prune(&repo, e)).unwrap();
}

#[test]
fn restore_checks_free_space_first() {
    let (t, repo, snap) = base();
    let mut sink = |_: &Progress| {};
    let tiny = |_: &Path| Ok(1u64 << 20);
    let mut env = Env {
        cancel: &NO,
        free: &tiny,
        progress: &mut sink,
    };
    let r = restore(
        &repo,
        restore::Options {
            snapshot: snap.clone(),
            target: t.p("out"),
            ..Default::default()
        },
        &mut env,
        Default::default(),
    )
    .unwrap();
    assert_eq!(r.outcome, Outcome::NoSpace);
    assert_eq!(stat(&r, "files_restored"), 0);
    let p = plan(
        &repo,
        &restore::Options {
            snapshot: snap,
            target: t.p("out"),
            ..Default::default()
        },
        &tiny,
    )
    .unwrap();
    assert!(!p.enough_space);
}
