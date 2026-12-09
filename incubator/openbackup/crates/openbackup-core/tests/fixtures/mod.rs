#![allow(dead_code)]
use openbackup_core::crypto::KdfParams;
use openbackup_core::report::{Progress, Report};
use openbackup_core::Env;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(n + 8);
        while v.len() < n {
            v.extend_from_slice(&self.next().to_le_bytes());
        }
        v.truncate(n);
        v
    }
}

pub fn fast_kdf() -> KdfParams {
    KdfParams {
        m_cost: 256,
        t_cost: 1,
        p_cost: 1,
    }
}

pub fn sha(b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b);
    format!("{:x}", h.finalize())
}

pub fn write(p: &Path, b: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, b).unwrap();
}

pub fn make_tree(root: &Path, seed: u64) {
    let mut r = Rng::new(seed);
    write(
        &root.join("docs/report.txt"),
        b"quarterly report\n".repeat(400).as_slice(),
    );
    write(&root.join("docs/notes/a.md"), &r.bytes(3000));
    write(&root.join("docs/notes/b.md"), &r.bytes(70_000));
    write(&root.join("photos/big.bin"), &r.bytes(3 << 20));
    write(
        &root.join("photos/copy-of-big.bin"),
        &fs::read(root.join("photos/big.bin")).unwrap(),
    );
    write(&root.join("empty.txt"), b"");
    write(&root.join("cache/x.tmp"), b"temporary");
    write(&root.join("ünïcode name.txt"), "grüezi".as_bytes());
    fs::create_dir_all(root.join("empty-dir")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("docs/report.txt", root.join("link-to-report")).unwrap();
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Node {
    File(String),
    Dir,
    Link(String),
}

pub fn snapshot_of(root: &Path) -> BTreeMap<String, Node> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let rel = e
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let m = fs::symlink_metadata(e.path()).unwrap();
            if m.file_type().is_symlink() {
                out.insert(
                    rel,
                    Node::Link(fs::read_link(e.path()).unwrap().to_string_lossy().into()),
                );
            } else if m.is_dir() {
                out.insert(rel, Node::Dir);
                stack.push(e.path());
            } else {
                out.insert(rel, Node::File(sha(&fs::read(e.path()).unwrap())));
            }
        }
    }
    out
}

pub struct T {
    pub dir: tempfile::TempDir,
}

impl T {
    pub fn new() -> T {
        T {
            dir: tempfile::tempdir().unwrap(),
        }
    }
    pub fn p(&self, s: &str) -> PathBuf {
        self.dir.path().join(s)
    }
}

pub static NO: AtomicBool = AtomicBool::new(false);

pub fn big_free(_: &Path) -> std::io::Result<u64> {
    Ok(1 << 40)
}

pub fn run<R>(f: impl FnOnce(&mut Env) -> R) -> R {
    let mut sink = |_: &Progress| {};
    let mut env = Env {
        cancel: &NO,
        free: &big_free,
        progress: &mut sink,
    };
    f(&mut env)
}

pub fn stat(r: &Report, k: &str) -> u64 {
    r.get(k).unwrap_or_else(|| panic!("no stat {k}"))
}

pub fn kinds(r: &Report) -> Vec<String> {
    r.problems.iter().map(|p| p.kind.clone()).collect()
}
