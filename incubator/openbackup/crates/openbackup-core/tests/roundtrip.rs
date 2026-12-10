mod fixtures;

use fixtures::*;
use openbackup_core::backup::{backup, Options};
use openbackup_core::repo::Repo;
use openbackup_core::report::Outcome;
use openbackup_core::restore::{self, restore};
use openbackup_core::snapshot::Mode;
use openbackup_core::verify::{self, verify};
use openbackup_core::Conflict;
use std::fs;

fn opts(src: &std::path::Path) -> Options {
    let mut o = Options::new(src);
    o.excludes = vec!["*.tmp".into()];
    o
}

fn roundtrip(password: Option<&str>) {
    let t = T::new();
    let src = t.p("src");
    make_tree(&src, 1);
    let repo = Repo::init(&t.p("repo"), password, fast_kdf()).unwrap();
    let r1 = run(|e| backup(&repo, opts(&src), e)).unwrap();
    assert_eq!(r1.outcome, Outcome::Completed, "{:?}", r1.problems);
    let snap1 = r1.snapshot.clone().unwrap();
    assert_eq!(stat(&r1, "excluded"), 1);
    let big = 3 << 20;
    assert!(
        stat(&r1, "new_bytes") < big + 200_000,
        "duplicate file stored once: {}",
        stat(&r1, "new_bytes")
    );
    assert!(stat(&r1, "new_chunks") < stat(&r1, "chunks"));

    let repo = Repo::open(&t.p("repo"), password).unwrap();
    let rr = run(|e| {
        restore(
            &repo,
            restore::Options {
                snapshot: snap1.clone(),
                target: t.p("out"),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(rr.outcome, Outcome::Completed, "{:?}", rr.problems);
    let mut want = snapshot_of(&src);
    want.remove("cache/x.tmp");
    assert_eq!(snapshot_of(&t.p("out")), want);
    #[cfg(unix)]
    assert!(fs::symlink_metadata(t.p("out/link-to-report"))
        .unwrap()
        .file_type()
        .is_symlink());
    let m_src = fs::metadata(src.join("docs/notes/b.md"))
        .unwrap()
        .modified()
        .unwrap();
    let m_out = fs::metadata(t.p("out/docs/notes/b.md"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(m_src, m_out);

    let r2 = run(|e| backup(&repo, opts(&src), e)).unwrap();
    assert_eq!(stat(&r2, "new_chunks"), 0);
    assert_eq!(stat(&r2, "new_bytes"), 0);
    assert_eq!(stat(&r2, "files_read"), 0);
    assert_eq!(stat(&r2, "stored_bytes_added"), 0);
    assert_eq!(stat(&r2, "files_unchanged"), stat(&r1, "files"));

    let mut full = opts(&src);
    full.mode = Mode::Full;
    let r3 = run(|e| backup(&repo, full, e)).unwrap();
    assert_eq!(stat(&r3, "files_read"), stat(&r1, "files"));
    assert_eq!(
        stat(&r3, "new_chunks"),
        0,
        "full backup of unchanged data stores nothing new"
    );

    let mut b = fs::read(src.join("photos/big.bin")).unwrap();
    b[1_500_000] ^= 0xff;
    fs::write(src.join("photos/big.bin"), &b).unwrap();
    fs::write(src.join("docs/new.txt"), b"new file").unwrap();
    let r4 = run(|e| backup(&repo, opts(&src), e)).unwrap();
    assert_eq!(stat(&r4, "files_read"), 2);
    assert!(
        stat(&r4, "new_chunks") <= 3,
        "one changed region: {}",
        stat(&r4, "new_chunks")
    );
    assert!(stat(&r4, "new_bytes") < 4 << 20);

    let v = run(|e| {
        verify(
            &repo,
            &verify::Options {
                snapshots: vec![],
                read_data: true,
                sample_percent: None,
            },
            e,
        )
    })
    .unwrap();
    assert_eq!(v.outcome, Outcome::Completed, "{:?}", v.problems);
    assert_eq!(stat(&v, "snapshots_verified"), 4);
    assert!(stat(&v, "chunks_checked") >= stat(&r1, "new_chunks"));

    let sel = run(|e| {
        restore(
            &repo,
            restore::Options {
                snapshot: r4.snapshot.clone().unwrap(),
                target: t.p("sel"),
                paths: vec!["docs/notes".into(), "docs/new.txt".into()],
                conflict: Conflict::Skip,
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(stat(&sel, "files_restored"), 3);
    let got = snapshot_of(&t.p("sel"));
    assert_eq!(
        got.keys().cloned().collect::<Vec<_>>(),
        vec![
            "docs",
            "docs/new.txt",
            "docs/notes",
            "docs/notes/a.md",
            "docs/notes/b.md"
        ]
    );
    assert_eq!(fs::read(t.p("out/photos/big.bin")).unwrap().len(), 3 << 20);
}

#[test]
fn plain_repository_roundtrip_dedup_and_incremental() {
    roundtrip(None);
}

#[test]
fn encrypted_repository_roundtrip() {
    roundtrip(Some("correct horse battery staple"));
}

#[test]
fn encrypted_repository_hides_content_and_needs_the_password() {
    let t = T::new();
    let src = t.p("src");
    write(
        &src.join("secret.txt"),
        b"TOP-SECRET-MARKER ".repeat(1000).as_slice(),
    );
    let repo = Repo::init(&t.p("repo"), Some("pw"), fast_kdf()).unwrap();
    let r = run(|e| backup(&repo, Options::new(&src), e)).unwrap();
    assert_eq!(r.outcome, Outcome::Completed);
    let mut stack = vec![t.p("repo")];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                let b = fs::read(e.path()).unwrap();
                assert!(
                    !b.windows(17).any(|w| w == b"TOP-SECRET-MARKER"),
                    "plaintext in {}",
                    e.path().display()
                );
                assert!(
                    !b.windows(10).any(|w| w == b"secret.txt"),
                    "file name in {}",
                    e.path().display()
                );
            }
        }
    }
    assert!(Repo::open(&t.p("repo"), None).is_err());
    assert!(Repo::open(&t.p("repo"), Some("wrong")).is_err());
    let mut r = Repo::open(&t.p("repo"), Some("pw")).unwrap();
    r.change_password("pw", "new").unwrap();
    assert!(Repo::open(&t.p("repo"), Some("pw")).is_err());
    let r = Repo::open(&t.p("repo"), Some("new")).unwrap();
    assert_eq!(r.snapshot_heads().unwrap().len(), 1);
}

#[test]
fn large_file_streams_and_many_small_files() {
    let t = T::new();
    let src = t.p("src");
    let mut rng = Rng::new(9);
    {
        use std::io::Write;
        fs::create_dir_all(&src).unwrap();
        let mut f = fs::File::create(src.join("large.bin")).unwrap();
        for _ in 0..48 {
            f.write_all(&rng.bytes(1 << 20)).unwrap();
        }
    }
    for i in 0..2000 {
        write(
            &src.join(format!("small/{:02}/{i}.txt", i % 40)),
            format!("file {i} {}", i * 7).as_bytes(),
        );
    }
    let repo = Repo::init(&t.p("repo"), None, fast_kdf()).unwrap();
    let r = run(|e| backup(&repo, Options::new(&src), e)).unwrap();
    assert_eq!(r.outcome, Outcome::Completed);
    assert_eq!(stat(&r, "files"), 2001);
    assert!(stat(&r, "packs_written") >= 3);
    let max_chunk = repo.config.chunker.max as u64;
    let ix = repo.load_index().unwrap();
    assert!(ix.map.values().all(|l| (l.raw as u64) <= max_chunk));
    let rr = run(|e| {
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
    assert_eq!(stat(&rr, "files_restored"), 2001);
    assert_eq!(snapshot_of(&t.p("out")), snapshot_of(&src));
}
