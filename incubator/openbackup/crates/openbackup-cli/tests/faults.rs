#![cfg(feature = "fault-injection")]

use openbackup_core::backup::{backup, Options};
use openbackup_core::crypto::KdfParams;
use openbackup_core::fault::{self, Action};
use openbackup_core::prune::{forget, prune};
use openbackup_core::repo::Repo;
use openbackup_core::report::{Outcome, Progress, Report};
use openbackup_core::restore::{self, restore};
use openbackup_core::verify::{self, verify};
use openbackup_core::{Env, Result};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

const BIN: &str = env!("CARGO_BIN_EXE_openbackup");
static SERIAL: Mutex<()> = Mutex::new(());
static NO: AtomicBool = AtomicBool::new(false);

fn kdf() -> KdfParams {
    KdfParams {
        m_cost: 256,
        t_cost: 1,
        p_cost: 1,
    }
}

fn rnd(seed: u64, n: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9e3779b97f4a7c15) | 1;
    let mut v = Vec::with_capacity(n + 8);
    while v.len() < n {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.extend_from_slice(&x.to_le_bytes());
    }
    v.truncate(n);
    v
}

fn write(p: &Path, b: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, b).unwrap();
}

fn hashes(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut st = vec![root.to_path_buf()];
    while let Some(d) = st.pop() {
        for e in fs::read_dir(d).unwrap().flatten() {
            let rel = e
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if e.file_type().unwrap().is_dir() {
                st.push(e.path());
            } else {
                out.insert(
                    rel,
                    format!("{:x}", Sha256::digest(fs::read(e.path()).unwrap())),
                );
            }
        }
    }
    out
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dst);
        } else {
            fs::copy(e.path(), &dst).unwrap();
        }
    }
}

fn env_run<R>(f: impl FnOnce(&mut Env) -> R) -> R {
    let mut sink = |_: &Progress| {};
    let free = |_: &Path| Ok(1u64 << 40);
    let mut env = Env {
        cancel: &NO,
        free: &free,
        progress: &mut sink,
    };
    f(&mut env)
}

fn full_verify(repo: &Repo) -> Report {
    env_run(|e| {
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

fn restored(repo: &Repo, snap: &str, out: &Path) -> BTreeMap<String, String> {
    let r = env_run(|e| {
        restore(
            repo,
            restore::Options {
                snapshot: snap.into(),
                target: out.to_path_buf(),
                ..Default::default()
            },
            e,
            Default::default(),
        )
    })
    .unwrap();
    assert_eq!(r.outcome, Outcome::Completed, "{:?}", r.problems);
    hashes(out)
}

fn failed(r: &Result<Report>) -> bool {
    match r {
        Ok(r) => r.outcome != Outcome::Completed,
        Err(_) => true,
    }
}

fn intact(repo: &Repo, snaps: &[(&str, &BTreeMap<String, String>)], tmp: &Path) {
    let v = full_verify(repo);
    assert!(
        v.problems
            .iter()
            .all(|p| matches!(p.kind.as_str(), "unindexed_pack" | "temporary_file")),
        "{:?}",
        v.problems
    );
    for (i, (s, want)) in snaps.iter().enumerate() {
        let out = tmp.join(format!("check-{i}-{}", openbackup_core::random_id(3)));
        assert_eq!(&restored(repo, s, &out), *want, "snapshot {s}");
        fs::remove_dir_all(&out).unwrap();
    }
}

#[test]
fn backup_failing_at_every_write_keeps_the_previous_snapshot() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("src");
    for i in 0..3 {
        write(&src.join(format!("a/{i}.bin")), &rnd(i, 300_000));
    }
    write(&src.join("note.txt"), b"first");
    let tpl = t.path().join("template");
    let repo = Repo::init(&tpl, Some("pw"), kdf()).unwrap();
    let s1 = env_run(|e| backup(&repo, Options::new(&src), e))
        .unwrap()
        .snapshot
        .unwrap();
    assert_eq!(full_verify(&repo).outcome, Outcome::Completed);
    let first = hashes(&src);
    for i in 0..4 {
        write(&src.join(format!("b/{i}.bin")), &rnd(100 + i, 280_000));
    }
    write(&src.join("note.txt"), b"second");
    drop(repo);

    let mut n = 1u64;
    loop {
        let work = t.path().join(format!("w{n}"));
        copy_dir(&tpl, &work);
        let repo = Repo::open(&work, Some("pw")).unwrap();
        fault::set(Action::Fail, n, "");
        let r = env_run(|e| backup(&repo, Options::new(&src), e));
        let steps = fault::count();
        fault::clear();
        if !failed(&r) {
            assert!(steps < n, "step {n} was reached but the backup completed");
            assert!(n > 5, "the backup has several write steps");
            eprintln!(
                "backup: injected an IO error at each of {} write steps",
                n - 1
            );
            break;
        }
        let snaps = repo.list("snapshots").unwrap();
        assert_eq!(snaps, vec![s1.clone()], "step {n}: {:?}", fault::log());
        intact(&repo, &[(&s1, &first)], t.path());
        let again = env_run(|e| backup(&repo, Options::new(&src), e)).unwrap();
        assert_eq!(again.outcome, Outcome::Completed);
        let p = env_run(|e| prune(&repo, e)).unwrap();
        assert_eq!(p.outcome, Outcome::Completed, "{:?}", p.problems);
        let second = hashes(&src);
        intact(
            &repo,
            &[(&s1, &first), (again.snapshot.as_deref().unwrap(), &second)],
            t.path(),
        );
        assert!(repo.tmp_files().is_empty());
        drop(repo);
        fs::remove_dir_all(&work).unwrap();
        n += 1;
        assert!(n < 400);
    }
}

#[test]
fn prune_failing_at_every_step_never_destroys_the_last_verified_snapshot() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("src");
    write(&src.join("keep.bin"), &rnd(1, 400_000));
    let tpl = t.path().join("template");
    let repo = Repo::init(&tpl, None, kdf()).unwrap();
    let s1 = env_run(|e| backup(&repo, Options::new(&src), e))
        .unwrap()
        .snapshot
        .unwrap();
    assert_eq!(full_verify(&repo).outcome, Outcome::Completed);
    let h1 = hashes(&src);
    for i in 0..5 {
        write(&src.join(format!("gone/{i}.bin")), &rnd(10 + i, 300_000));
    }
    write(&src.join("stays.bin"), &rnd(50, 300_000));
    let s2 = env_run(|e| backup(&repo, Options::new(&src), e))
        .unwrap()
        .snapshot
        .unwrap();
    fs::remove_dir_all(src.join("gone")).unwrap();
    let s3 = env_run(|e| backup(&repo, Options::new(&src), e))
        .unwrap()
        .snapshot
        .unwrap();
    let h3 = hashes(&src);
    forget(&repo, std::slice::from_ref(&s2), None).unwrap();
    fs::write(tpl.join("tmp/leftover.pack.tmp"), b"partial").unwrap();
    fs::create_dir_all(tpl.join("packs/ff")).unwrap();
    fs::write(
        tpl.join(format!("packs/ff/{}.pack", "f".repeat(32))),
        b"unindexed",
    )
    .unwrap();
    assert_eq!(repo.last_verified().as_deref(), Some(s1.as_str()));
    drop(repo);

    let mut n = 1u64;
    let mut seen = Vec::new();
    loop {
        let work = t.path().join(format!("p{n}"));
        copy_dir(&tpl, &work);
        let repo = Repo::open(&work, None).unwrap();
        fault::set(Action::Fail, n, "");
        let r = env_run(|e| prune(&repo, e));
        let steps = fault::count();
        let log = fault::log();
        fault::clear();
        if !failed(&r) {
            assert!(steps < n);
            let p = r.unwrap();
            assert!(p.get("packs_repacked").unwrap() >= 1, "{:?}", p.stats);
            assert!(p.get("packs_deleted").unwrap() >= 1, "{:?}", p.stats);
            eprintln!(
                "prune: injected an IO error at each of {} steps: {seen:?}",
                n - 1
            );
            break;
        }
        seen.push(log.last().cloned().unwrap_or_default());
        assert_eq!(repo.last_verified().as_deref(), Some(s1.as_str()));
        let mut snaps = repo.list("snapshots").unwrap();
        snaps.sort();
        let mut want = vec![s1.clone(), s3.clone()];
        want.sort();
        assert_eq!(snaps, want);
        intact(&repo, &[(&s1, &h1), (&s3, &h3)], t.path());
        let p = env_run(|e| prune(&repo, e)).unwrap();
        assert_eq!(p.outcome, Outcome::Completed, "{:?}", p.problems);
        let v = full_verify(&repo);
        assert_eq!(v.outcome, Outcome::Completed, "{:?}", v.problems);
        intact(&repo, &[(&s1, &h1), (&s3, &h3)], t.path());
        drop(repo);
        fs::remove_dir_all(&work).unwrap();
        n += 1;
        assert!(n < 400);
    }
    assert!(seen.iter().any(|s| s == "delete"));
    assert!(seen.iter().any(|s| s == "pack-write"));
    assert!(seen.iter().any(|s| s == "pack-rename"));
}

#[test]
fn forget_failing_never_removes_the_protected_snapshot() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("src");
    write(&src.join("a.bin"), &rnd(3, 300_000));
    let repo = Repo::init(&t.path().join("repo"), None, kdf()).unwrap();
    let mut ids = Vec::new();
    for i in 0..4 {
        write(&src.join(format!("n{i}.txt")), &rnd(i, 1000));
        ids.push(
            env_run(|e| backup(&repo, Options::new(&src), e))
                .unwrap()
                .snapshot
                .unwrap(),
        );
        if i == 1 {
            assert_eq!(full_verify(&repo).outcome, Outcome::Completed);
        }
    }
    fault::set(Action::Fail, 2, "delete");
    let r = forget(&repo, &[], Some(1));
    fault::clear();
    assert!(r.is_err());
    let left = repo.list("snapshots").unwrap();
    assert!(left.len() < 4 && left.len() >= 2, "{left:?}");
    assert!(left.contains(&ids[1]), "the last verified snapshot is kept");
    forget(&repo, &[], Some(1)).unwrap();
    let mut left = repo.list("snapshots").unwrap();
    left.sort();
    let mut want = vec![ids[1].clone(), ids[3].clone()];
    want.sort();
    assert_eq!(left, want);
}

struct Cli {
    root: PathBuf,
}

impl Cli {
    fn run(&self, repo: &Path, env: &[(&str, &str)], args: &[&str]) -> (Option<i32>, String) {
        let mut c = Command::new(BIN);
        c.arg("--repo")
            .arg(repo)
            .arg("--data")
            .arg(self.root.join("data"))
            .arg("--test-kdf")
            .args(args)
            .env_remove("OPENBACKUP_PASSWORD")
            .env_remove("OPENBACKUP_FAULT");
        for (k, v) in env {
            c.env(k, v);
        }
        let o = c.output().unwrap();
        (
            o.status.code(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        )
    }
}

fn break_stale(cli: &Cli, repo: &Path) {
    let args: &[&str] = if cfg!(target_os = "linux") {
        &["unlock", "--yes"]
    } else {
        &["unlock", "--all", "--yes"]
    };
    let (c, out) = cli.run(repo, &[], args);
    assert_eq!(c, Some(0), "{out}");
}

#[test]
fn processes_killed_mid_write_keep_the_last_verified_snapshot() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t = tempfile::tempdir().unwrap();
    let cli = Cli {
        root: t.path().to_path_buf(),
    };
    let src = t.path().join("src");
    for i in 0..3 {
        write(&src.join(format!("d/{i}.bin")), &rnd(i + 7, 600_000));
    }
    let tpl = t.path().join("tpl");
    assert_eq!(cli.run(&tpl, &[], &["init"]).0, Some(0));
    let (c, out) = cli.run(&tpl, &[], &["--json", "backup", src.to_str().unwrap()]);
    assert_eq!(c, Some(0), "{out}");
    let v: serde_json::Value = serde_json::from_str(&out[out.find('{').unwrap()..]).unwrap();
    let s1 = v["snapshot"].as_str().unwrap().to_string();
    assert_eq!(cli.run(&tpl, &[], &["verify"]).0, Some(0));
    let h1 = hashes(&src);
    for i in 0..3 {
        write(&src.join(format!("e/{i}.bin")), &rnd(i + 70, 500_000));
    }
    let src_s = src.to_str().unwrap().to_string();

    for (what, args) in [
        ("backup", vec!["backup", src_s.as_str()]),
        ("prune", vec!["prune"]),
    ] {
        let base = t.path().join(format!("{what}-base"));
        copy_dir(&tpl, &base);
        if what == "prune" {
            let (c, out) = cli.run(&base, &[], &["backup", &src_s]);
            assert_eq!(c, Some(0), "{out}");
            let (c, out) = cli.run(&base, &[], &["forget", "--keep-last", "0"]);
            assert_eq!(c, Some(3), "{out}");
        }
        let mut n = 1u64;
        loop {
            let work = t.path().join(format!("{what}-{n}"));
            copy_dir(&base, &work);
            let spec = format!("abort@{n}");
            let (c, out) = cli.run(&work, &[("OPENBACKUP_FAULT", &spec)], &args);
            if c == Some(0) || c == Some(3) {
                eprintln!("{what}: process aborted at each of {} write steps", n - 1);
                assert!(n > 3, "{what} has several write steps");
                break;
            }
            assert!(out.contains("fault: abort at step"), "{what} {n}: {out}");
            let (_, list) = cli.run(&work, &[], &["unlock"]);
            if !list.contains("no locks") {
                let (c, out) = cli.run(&work, &[], &["prune"]);
                assert_eq!(c, Some(1), "a killed operation's lock blocks prune: {out}");
                break_stale(&cli, &work);
            }
            let (c, out) = cli.run(&work, &[], &["verify"]);
            assert!(c == Some(0) || c == Some(3), "{what} {n}: {out}");
            assert!(!out.contains("damaged"), "{what} {n}: {out}");
            let (_, out) = cli.run(&work, &[], &["--json", "snapshots"]);
            assert!(out.contains(&s1), "{what} {n}: {out}");
            let r = t.path().join(format!("r-{what}-{n}"));
            let (c, out) = cli.run(
                &work,
                &[],
                &["restore", &s1, "--target", r.to_str().unwrap()],
            );
            assert_eq!(c, Some(0), "{out}");
            assert_eq!(hashes(&r), h1);
            let (c, out) = cli.run(&work, &[], &["prune"]);
            assert!(c == Some(0) || c == Some(3), "{out}");
            let (c, out) = cli.run(&work, &[], &["verify"]);
            assert_eq!(c, Some(0), "{what} {n} after prune: {out}");
            fs::remove_dir_all(&work).unwrap();
            fs::remove_dir_all(&r).unwrap();
            n += 1;
            assert!(n < 300);
        }
    }
}
