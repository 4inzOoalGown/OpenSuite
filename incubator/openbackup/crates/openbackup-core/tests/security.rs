mod fixtures;

use fixtures::*;
use openbackup_core::backup::{backup, Options};
use openbackup_core::crypto::NONCE;
use openbackup_core::repo::{parse_id, BlobReader, Repo, MAX_INDEX, MAX_SNAPSHOT};
use openbackup_core::report::Outcome;
use openbackup_core::restore::{self, restore};
use openbackup_core::verify::{self, verify};
use openbackup_core::{hex, service, Error};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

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

fn encrypted() -> (T, Repo, String) {
    let t = T::new();
    make_tree(&t.p("src"), 21);
    let repo = Repo::init(&t.p("repo"), Some("pw"), fast_kdf()).unwrap();
    let r = run(|e| backup(&repo, Options::new(t.p("src")), e)).unwrap();
    assert_eq!(r.outcome, Outcome::Completed);
    (t, repo, r.snapshot.unwrap())
}

fn files_of(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut st = vec![root.to_path_buf()];
    while let Some(d) = st.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let rel = e.path().strip_prefix(root).unwrap().display().to_string();
            if e.file_type().unwrap().is_dir() {
                out.insert(rel, "dir".into());
                st.push(e.path());
            } else {
                out.insert(rel, sha(&fs::read(e.path()).unwrap()));
            }
        }
    }
    out
}

#[test]
fn corrupted_encrypted_chunk_is_rejected_with_its_id_and_restore_continues() {
    let (t, repo, snap) = encrypted();
    let s = repo.load_snapshot(&snap).unwrap();
    let e = s
        .entries
        .iter()
        .find(|e| e.path == "docs/notes/b.md")
        .unwrap();
    let id = parse_id(&e.chunks[0]).unwrap();
    let ix = repo.load_index().unwrap();
    let loc = ix.map[&id];
    let pack = repo.pack_path(&ix.packs[loc.pack as usize]);
    let mut b = fs::read(&pack).unwrap();
    b[loc.offset as usize + NONCE + 100] ^= 0x40;
    fs::write(&pack, &b).unwrap();

    let err = BlobReader::new(&repo).read(&ix, &id).unwrap_err();
    assert!(matches!(err, Error::Corrupt(_)));
    assert!(err.to_string().contains(&hex(&id)), "{err}");
    assert!(err.to_string().contains("authentication failed"), "{err}");

    let r = run(|en| {
        restore(
            &repo,
            restore::Options {
                snapshot: snap.clone(),
                target: t.p("out"),
                ..Default::default()
            },
            en,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(r.outcome, Outcome::Damaged);
    let p = r
        .problems
        .iter()
        .find(|p| p.kind == "damaged")
        .expect("damaged file reported");
    assert_eq!(p.path, "docs/notes/b.md");
    assert!(p.message.contains(&hex(&id)), "{}", p.message);
    assert!(p.message.contains("authentication failed"), "{}", p.message);
    assert!(!t.p("out/docs/notes/b.md").exists());
    let leftovers: Vec<_> = fs::read_dir(t.p("out/docs/notes"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty());
    let src = snapshot_of(&t.p("src"));
    let out = snapshot_of(&t.p("out"));
    for k in [
        "docs/report.txt",
        "docs/notes/a.md",
        "photos/big.bin",
        "ünïcode name.txt",
    ] {
        assert_eq!(
            out[k], src[k],
            "{k} restored although another file is damaged"
        );
    }
    assert_eq!(stat(&r, "failed"), 1);

    let v = full_verify(&repo);
    assert_eq!(v.outcome, Outcome::Damaged);
    assert!(v
        .problems
        .iter()
        .any(|p| p.kind == "chunk_damaged" && p.path == hex(&id)));
    assert!(repo.verified().is_empty());
}

#[test]
fn modified_encrypted_metadata_is_detected_even_under_its_new_hash_name() {
    let (_t, repo, snap) = encrypted();
    let rename_to_hash = |dir: &str, id: &str, b: &[u8]| -> String {
        let new = hex(&blake3::hash(b).as_bytes()[..16]);
        fs::remove_file(repo.root.join(dir).join(format!("{id}.json"))).unwrap();
        fs::write(repo.root.join(dir).join(format!("{new}.json")), b).unwrap();
        new
    };
    let p = repo.root.join("snapshots").join(format!("{snap}.json"));
    let mut b = fs::read(&p).unwrap();
    let n = b.len();
    b[n - 20] ^= 1;
    let forged = rename_to_hash("snapshots", &snap, &b);
    let e = repo.load_snapshot(&forged).unwrap_err();
    assert!(matches!(e, Error::Corrupt(_)), "{e}");
    assert!(e.to_string().contains("authentication failed"), "{e}");

    let idx = repo.list("index").unwrap()[0].clone();
    let ib = fs::read(repo.root.join("index").join(format!("{idx}.json"))).unwrap();
    let mut changed = ib.clone();
    changed[NONCE + 3] ^= 1;
    let forged_ix = rename_to_hash("index", &idx, &changed);
    let ix = repo.load_index().unwrap();
    assert_eq!(ix.problems.len(), 1, "{:?}", ix.problems);
    assert!(ix.problems[0].contains("authentication failed"));

    fs::remove_file(repo.root.join("index").join(format!("{forged_ix}.json"))).unwrap();
    fs::write(repo.root.join("index").join(format!("{idx}.json")), &ib).unwrap();
    fs::write(repo.root.join("snapshots").join(format!("{idx}.json")), &ib).unwrap();
    let e = repo.load_snapshot(&idx).unwrap_err();
    assert!(
        e.to_string().contains("authentication failed"),
        "an index file moved into snapshots/ is rejected: {e}"
    );

    let mut b2 = fs::read(repo.root.join("index").join(format!("{idx}.json"))).unwrap();
    b2.truncate(b2.len() - 1);
    fs::write(repo.root.join("index").join(format!("{idx}.json")), &b2).unwrap();
    assert!(repo.load_index().unwrap().problems[0].contains("does not match its name"));
}

#[test]
fn tampered_config_is_refused() {
    let (t, repo, _) = encrypted();
    let cfg_path = repo.root.join("config.json");
    let orig: serde_json::Value = serde_json::from_slice(&fs::read(&cfg_path).unwrap()).unwrap();
    let put = |v: &serde_json::Value| fs::write(&cfg_path, serde_json::to_vec(v).unwrap()).unwrap();

    let mut v = orig.clone();
    v["encryption"]["m_cost"] = json!(4_000_000u32);
    put(&v);
    let start = std::time::Instant::now();
    let e = Repo::open(&t.p("repo"), Some("pw")).err().unwrap();
    assert!(e.to_string().contains("memory"), "{e}");
    assert!(start.elapsed().as_secs() < 2);
    for (k, val) in [("t_cost", json!(1_000_000)), ("p_cost", json!(255))] {
        let mut v = orig.clone();
        v["encryption"][k] = val;
        put(&v);
        let e = Repo::open(&t.p("repo"), Some("pw")).err().unwrap();
        assert!(e.to_string().contains("refused"), "{k}: {e}");
    }

    let mut v = orig.clone();
    v["chunker"]["max"] = json!(1u64 << 40);
    put(&v);
    assert!(matches!(
        Repo::open(&t.p("repo"), Some("pw")),
        Err(Error::Corrupt(_))
    ));
    let mut v = orig.clone();
    v["pack_target"] = json!(1u64 << 40);
    put(&v);
    assert!(matches!(
        Repo::open(&t.p("repo"), Some("pw")),
        Err(Error::Corrupt(_))
    ));

    let mut v = orig.clone();
    v["hash"] = json!("blake3");
    put(&v);
    assert!(matches!(
        Repo::open(&t.p("repo"), Some("pw")),
        Err(Error::Corrupt(_))
    ));

    let mut v = orig.clone();
    v["encryption"] = json!(null);
    v["hash"] = json!("blake3");
    v["chunker"]["seeded"] = json!(false);
    put(&v);
    let e = Repo::open(&t.p("repo"), Some("pw")).err().unwrap();
    assert!(
        e.to_string()
            .contains("not encrypted, but a password was given"),
        "{e}"
    );
    let e = Repo::open(&t.p("repo"), None).err().unwrap();
    assert!(e.to_string().contains("metadata is not plain JSON"), "{e}");

    fs::write(&cfg_path, vec![b' '; 70 << 10]).unwrap();
    let e = Repo::open(&t.p("repo"), Some("pw")).err().unwrap();
    assert!(e.to_string().contains("limit"), "{e}");
    put(&orig);
    Repo::open(&t.p("repo"), Some("pw")).unwrap();
}

#[test]
fn oversized_metadata_and_blobs_are_refused_before_allocation() {
    let (_t, repo, snap) = encrypted();
    let huge = repo
        .root
        .join("snapshots")
        .join(format!("{}.json", "ab".repeat(16)));
    fs::File::create(&huge)
        .unwrap()
        .set_len(MAX_SNAPSHOT + 1)
        .unwrap();
    let e = repo.load_snapshot(&"ab".repeat(16)).unwrap_err();
    assert!(e.to_string().contains("limit"), "{e}");
    let heads = repo.snapshot_heads().unwrap();
    assert_eq!(heads.iter().filter(|(_, h)| h.is_err()).count(), 1);
    assert!(heads.iter().any(|(id, h)| id == &snap && h.is_ok()));
    fs::remove_file(&huge).unwrap();

    let big_ix = repo
        .root
        .join("index")
        .join(format!("{}.json", "cd".repeat(16)));
    fs::File::create(&big_ix)
        .unwrap()
        .set_len(MAX_INDEX + 1)
        .unwrap();
    let ix = repo.load_index().unwrap();
    assert!(
        ix.problems.iter().any(|p| p.contains("limit")),
        "{:?}",
        ix.problems
    );
    fs::remove_file(&big_ix).unwrap();

    let mut ix = repo.load_index().unwrap();
    let (id, loc) = ix.map.iter().next().map(|(k, v)| (*k, *v)).unwrap();
    ix.map.insert(
        id,
        openbackup_core::repo::Loc {
            length: u32::MAX,
            ..loc
        },
    );
    let e = BlobReader::new(&repo).read(&ix, &id).unwrap_err();
    assert!(e.to_string().contains("impossible length"), "{e}");

    let (pack, size) = repo.all_packs().unwrap()[0].clone();
    let p = repo.pack_path(&pack);
    let mut b = fs::read(&p).unwrap();
    let n = b.len();
    b[n - 12..n - 8].copy_from_slice(&u32::MAX.to_le_bytes());
    fs::write(&p, &b).unwrap();
    let e = openbackup_core::pack::read_trailer(&repo, &pack).unwrap_err();
    assert!(
        e.to_string().contains("limit"),
        "{e} (pack of {size} bytes)"
    );
}

#[test]
fn wrong_password_fails_without_writing_anything() {
    let (t, repo, snap) = encrypted();
    let before = files_of(&repo.root);
    let data = t.p("data");
    let no = AtomicBool::new(false);
    let free = |_: &Path| Ok(1u64 << 40);
    let repo_s = repo.root.display().to_string();
    let target = t.p("restore-target");
    let calls = [
        ("snapshots", json!({})),
        ("backup", json!({ "source": t.p("src") })),
        ("restore", json!({ "snapshot": snap, "target": target })),
        (
            "restore_plan",
            json!({ "snapshot": snap, "target": target }),
        ),
        ("verify", json!({ "read_data": true })),
        ("forget", json!({ "keep_last": 0 })),
        ("prune", json!({})),
        ("unlock", json!({ "confirm": true })),
        ("change_password", json!({ "new_password": "x" })),
    ];
    for (cmd, mut args) in calls {
        args["repo"] = json!(repo_s);
        args["password"] = json!("wrong password!");
        let e = service::dispatch(&data, cmd, &args, &no, &free, &mut |_| {}).unwrap_err();
        assert!(e.contains("wrong password"), "{cmd}: {e}");
    }
    assert_eq!(files_of(&repo.root), before, "the repository is unchanged");
    assert!(!target.exists(), "no restore target was created");
    assert!(
        !data.join("history.jsonl").exists(),
        "no report was written"
    );
    assert!(repo.locks().is_empty());
}

#[test]
fn concurrent_backups_from_two_threads_do_not_corrupt_the_repository() {
    let t = T::new();
    make_tree(&t.p("a"), 31);
    make_tree(&t.p("b"), 32);
    let mut r = Rng::new(7);
    write(&t.p("a/shared.bin"), &r.bytes(2 << 20));
    fs::copy(t.p("a/shared.bin"), t.p("b/shared.bin")).unwrap();
    Repo::init(&t.p("repo"), Some("pw"), fast_kdf()).unwrap();
    let root = t.p("repo");
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = ["a", "b"]
        .into_iter()
        .map(|s| {
            let (root, src, b) = (root.clone(), t.p(s), barrier.clone());
            std::thread::spawn(move || {
                let repo = Repo::open(&root, Some("pw")).unwrap();
                b.wait();
                run(|e| backup(&repo, Options::new(src), e)).unwrap()
            })
        })
        .collect();
    let reports: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    for r in &reports {
        assert_eq!(r.outcome, Outcome::Completed, "{:?}", r.error);
    }
    let repo = Repo::open(&root, Some("pw")).unwrap();
    assert_eq!(repo.list("snapshots").unwrap().len(), 2);
    assert!(repo.locks().is_empty());
    let v = full_verify(&repo);
    assert_eq!(v.outcome, Outcome::Completed, "{:?}", v.problems);
    for (r, s) in reports.iter().zip(["a", "b"]) {
        let out = t.p(&format!("out-{s}"));
        let rr = run(|e| {
            restore(
                &repo,
                restore::Options {
                    snapshot: r.snapshot.clone().unwrap(),
                    target: out.clone(),
                    ..Default::default()
                },
                e,
                Default::default(),
            )
        })
        .unwrap();
        assert_eq!(rr.outcome, Outcome::Completed);
        assert_eq!(snapshot_of(&out), snapshot_of(&t.p(s)));
    }
}
