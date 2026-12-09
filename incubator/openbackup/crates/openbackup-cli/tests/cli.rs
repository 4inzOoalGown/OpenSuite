use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_openbackup");

struct T {
    dir: tempfile::TempDir,
}

impl T {
    fn new() -> T {
        T {
            dir: tempfile::tempdir().unwrap(),
        }
    }
    fn p(&self, s: &str) -> PathBuf {
        self.dir.path().join(s)
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.arg("--repo")
            .arg(self.p("repo"))
            .arg("--data")
            .arg(self.p("data"))
            .arg("--test-kdf")
            .args(args);
        c.env_remove("OPENBACKUP_PASSWORD")
            .env_remove("OPENBACKUP_REPO");
        c
    }
    fn ok(&self, args: &[&str]) -> (i32, String) {
        let o = self.cmd(args).output().unwrap();
        (
            o.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        )
    }
}

fn rnd(seed: u64, n: usize) -> Vec<u8> {
    let mut x = seed | 1;
    let mut v = Vec::with_capacity(n);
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
            let m = fs::symlink_metadata(e.path()).unwrap();
            let rel = e
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if m.is_dir() {
                st.push(e.path());
            } else if m.is_file() {
                out.insert(
                    rel,
                    format!("{:x}", Sha256::digest(fs::read(e.path()).unwrap())),
                );
            }
        }
    }
    out
}

fn tree(t: &T, mib: usize) {
    for i in 0..mib {
        write(
            &t.p(&format!("src/data/{i}.bin")),
            &rnd(i as u64 + 1, 1 << 20),
        );
    }
    for i in 0..200 {
        write(
            &t.p(&format!("src/small/{i}.txt")),
            format!("small file {i}\n").repeat(i + 1).as_bytes(),
        );
    }
}

fn json(s: &str) -> serde_json::Value {
    serde_json::from_str(&s[s.find('{').unwrap()..]).unwrap_or_else(|e| panic!("{e}: {s}"))
}

#[test]
fn help_lists_the_commands() {
    let o = Command::new(BIN).arg("--help").output().unwrap();
    let s = String::from_utf8_lossy(&o.stdout);
    for c in [
        "init",
        "backup",
        "snapshots",
        "restore",
        "verify",
        "forget",
        "prune",
        "unlock",
        "history",
    ] {
        assert!(s.contains(c), "{c} missing in {s}");
    }
    assert!(!s.contains("ipc"));
}

#[test]
fn encrypted_backup_restore_and_reports_through_the_cli() {
    let t = T::new();
    tree(&t, 3);
    write(&t.p("pw"), b"s3cret\n");
    let pwf = t.p("pw");
    let pw = pwf.to_str().unwrap();
    let (c, out) = t.ok(&["--password-file", pw, "init", "--encrypt"]);
    assert_eq!(c, 0, "{out}");
    let (c, out) = t.ok(&["snapshots"]);
    assert_ne!(c, 0);
    assert!(out.contains("needs a password"), "{out}");
    let src = t.p("src");
    let (c, out) = t.ok(&[
        "--password-file",
        pw,
        "--json",
        "backup",
        src.to_str().unwrap(),
        "--exclude",
        "small/1*.txt",
    ]);
    assert_eq!(c, 0, "{out}");
    let r = json(&out);
    assert_eq!(r["outcome"], "completed");
    let stat = |r: &serde_json::Value, k: &str| {
        r["stats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["key"] == k)
            .unwrap()["value"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(stat(&r, "excluded"), 111);
    let (c, out) = t.ok(&[
        "--password-file",
        pw,
        "--json",
        "backup",
        src.to_str().unwrap(),
        "--exclude",
        "small/1*.txt",
    ]);
    assert_eq!(c, 0, "{out}");
    assert_eq!(stat(&json(&out), "new_bytes"), 0);
    let (c, out) = t.ok(&["--password-file", pw, "verify"]);
    assert_eq!(c, 0, "{out}");
    assert!(
        out.contains("Chunks re-read and re-hashed") && out.contains("Outcome:     completed"),
        "{out}"
    );
    let (c, out) = t.ok(&[
        "--password-file",
        pw,
        "restore",
        "latest",
        "--target",
        t.p("out").to_str().unwrap(),
    ]);
    assert_eq!(c, 0, "{out}");
    let mut want = hashes(&src);
    want.retain(|k, _| !k.starts_with("small/1"));
    assert_eq!(hashes(&t.p("out")), want);
    let (c, out) = t.ok(&[
        "--password-file",
        pw,
        "restore",
        "latest",
        "--target",
        t.p("out").to_str().unwrap(),
    ]);
    assert_eq!(c, 3, "conflicts are reported as warnings: {out}");
    assert!(out.contains("Skipped (already exist)"), "{out}");
    let (c, out) = t.ok(&["--password-file", pw, "snapshots"]);
    assert_eq!(c, 0);
    assert_eq!(out.lines().count(), 2);
    assert!(out.contains("verified"));
    let (_, out) = t.ok(&["history"]);
    assert!(
        out.contains("backup")
            && out.contains("restore")
            && out.contains("verify")
            && out.contains("init"),
        "{out}"
    );
    let id = out
        .lines()
        .find(|l| l.contains(" verify "))
        .unwrap()
        .split_whitespace()
        .nth(7)
        .unwrap()
        .to_string();
    let (_, txt) = t.ok(&["report", &id]);
    assert!(txt.starts_with("OpenBackup verify report"), "{txt}");
}

fn wait_for(child: &mut std::process::Child, needle: &str) -> String {
    let err = child.stderr.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let n = needle.to_string();
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            if l.contains(&n) {
                let _ = tx.send(l);
                return;
            }
        }
    });
    rx.recv_timeout(Duration::from_secs(120))
        .expect("pause point reached")
}

fn after_kill(t: &T) {
    if !cfg!(target_os = "linux") {
        t.ok(&["unlock", "--all"]);
    }
}

#[test]
fn killed_backup_leaves_previous_snapshots_valid() {
    let t = T::new();
    tree(&t, 4);
    let src = t.p("src");
    assert_eq!(t.ok(&["init"]).0, 0);
    let (c, out) = t.ok(&["--json", "backup", src.to_str().unwrap()]);
    assert_eq!(c, 0, "{out}");
    let first = json(&out)["snapshot"].as_str().unwrap().to_string();
    assert_eq!(t.ok(&["verify"]).0, 0);
    for i in 0..40 {
        write(&t.p(&format!("src/more/{i}.bin")), &rnd(1000 + i, 1 << 20));
    }
    let mut child = t
        .cmd(&["backup", src.to_str().unwrap(), "--pause-after-packs", "1"])
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let line = wait_for(&mut child, "paused");
    child.kill().unwrap();
    child.wait().unwrap();
    eprintln!("killed at: {line}");
    after_kill(&t);
    let (_, out) = t.ok(&["--json", "snapshots"]);
    let snaps: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(snaps.as_array().unwrap().len(), 1);
    assert_eq!(snaps[0]["id"], first.as_str());
    let (c, out) = t.ok(&["verify"]);
    assert!(c == 0 || c == 3, "no damage after the kill: {out}");
    assert!(!out.contains("damaged"), "{out}");
    let (c, out) = t.ok(&["restore", &first, "--target", t.p("r1").to_str().unwrap()]);
    assert_eq!(c, 0, "{out}");
    let mut want = hashes(&src);
    want.retain(|k, _| !k.starts_with("more/"));
    assert_eq!(hashes(&t.p("r1")), want);
    let (c, out) = t.ok(&["--json", "backup", src.to_str().unwrap()]);
    assert_eq!(c, 0, "{out}");
    let r = json(&out);
    let new_bytes = r["stats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "new_bytes")
        .unwrap()["value"]
        .as_u64()
        .unwrap();
    assert!(
        new_bytes < 40 << 20,
        "the pack finished before the kill is reused: {new_bytes}"
    );
    assert_eq!(t.ok(&["prune"]).0, 0);
    let (c, out) = t.ok(&["verify"]);
    assert_eq!(c, 0, "{out}");
}

#[test]
fn backups_killed_at_random_moments_never_damage_the_repository() {
    let t = T::new();
    tree(&t, 24);
    let src = t.p("src");
    assert_eq!(t.ok(&["init"]).0, 0);
    let start = Instant::now();
    let (c, out) = t.ok(&["--json", "backup", src.to_str().unwrap()]);
    let full = start.elapsed();
    assert_eq!(c, 0, "{out}");
    let first = json(&out)["snapshot"].as_str().unwrap().to_string();
    let mut killed = 0;
    for (i, frac) in [0.05f64, 0.15, 0.3, 0.5, 0.7, 0.9].iter().enumerate() {
        for k in 0..4 {
            write(
                &t.p(&format!("src/round{i}/{k}.bin")),
                &rnd(5000 + (i * 10 + k) as u64, 1 << 20),
            );
        }
        let at = full.mul_f64(*frac);
        let mut child = t
            .cmd(&["backup", "--full", src.to_str().unwrap()])
            .stderr(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while start.elapsed() < at {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if child.try_wait().unwrap().is_none() {
            child.kill().unwrap();
            killed += 1;
        }
        child.wait().unwrap();
        after_kill(&t);
        let (c, out) = t.ok(&["verify"]);
        assert!(c == 0 || c == 3, "round {i} ({at:?}): {out}");
        let (_, out) = t.ok(&["--json", "snapshots"]);
        assert!(out.contains(&first), "first snapshot still listed");
    }
    eprintln!("full backup took {full:?}; killed {killed} of 6 runs");
    assert!(killed >= 3, "most runs were interrupted");
    let (c, out) = t.ok(&["restore", &first, "--target", t.p("r").to_str().unwrap()]);
    assert_eq!(c, 0, "{out}");
    let mut want = hashes(&src);
    want.retain(|k, _| !k.starts_with("round"));
    assert_eq!(hashes(&t.p("r")), want);
}

#[test]
fn killed_restore_leaves_no_half_written_target_file() {
    let t = T::new();
    write(&t.p("src/a-small.txt"), b"small");
    write(&t.p("src/b-large.bin"), &rnd(7, 12 << 20));
    let src = t.p("src");
    assert_eq!(t.ok(&["init"]).0, 0);
    assert_eq!(t.ok(&["backup", src.to_str().unwrap()]).0, 0);
    let out_dir = t.p("out");
    let mut child = t
        .cmd(&[
            "restore",
            "latest",
            "--target",
            out_dir.to_str().unwrap(),
            "--pause-after-bytes",
            &(5u64 << 20).to_string(),
        ])
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(&mut child, "paused");
    child.kill().unwrap();
    child.wait().unwrap();
    let names: Vec<String> = fs::read_dir(&out_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!names.iter().any(|n| n == "b-large.bin"), "{names:?}");
    assert!(
        names.iter().any(|n| n.ends_with(".part")),
        "the unfinished data stays in a hidden .part file: {names:?}"
    );
    assert_eq!(fs::read(out_dir.join("a-small.txt")).unwrap(), b"small");
    let (c, out) = t.ok(&["restore", "latest", "--target", out_dir.to_str().unwrap()]);
    assert_eq!(c, 3, "{out}");
    assert!(out.contains("leftover_removed"), "{out}");
    assert_eq!(hashes(&out_dir), hashes(&src));
}

#[test]
fn ipc_dispatch_answers_json() {
    let t = T::new();
    write(&t.p("src/x.txt"), b"x");
    let o = t
        .cmd(&[
            "ipc",
            "repo_init",
            &serde_json::json!({ "repo": t.p("repo") }).to_string(),
        ])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["encrypted"], false);
    let o = t
        .cmd(&[
            "ipc",
            "backup",
            &serde_json::json!({ "repo": t.p("repo"), "source": t.p("src") }).to_string(),
        ])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["outcome"], "completed");
    assert!(String::from_utf8_lossy(&o.stderr).contains("\"progress\""));
    let o = t.cmd(&["ipc", "nope", "{}"]).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["err"], "unknown command nope");
}
