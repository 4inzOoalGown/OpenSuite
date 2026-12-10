#![allow(dead_code)]
use opensync_core::service::{Host, Mode};
use opensync_core::stats::Session;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

pub struct Peer {
    pub dir: tempfile::TempDir,
    pub data: PathBuf,
    pub root: PathBuf,
    pub host: Host,
    pub addr: SocketAddr,
    pub id: String,
}

impl Peer {
    pub fn new(name: &str) -> Peer {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let root = dir.path().join("sync");
        std::fs::create_dir_all(&root).unwrap();
        let host = Host::open(&data, Mode::Service).unwrap();
        host.run("settings_save", &json!({ "device_name": name }))
            .unwrap();
        let addr = host.listen("127.0.0.1:0".parse().unwrap()).unwrap();
        let id = host.node.id().to_string();
        Peer {
            dir,
            data,
            root,
            host,
            addr,
            id,
        }
    }
    pub fn reopen(data: &Path) -> Host {
        Host::open(data, Mode::Service).unwrap()
    }
    pub fn run(&self, cmd: &str, args: Value) -> Value {
        self.host
            .run(cmd, &args)
            .unwrap_or_else(|e| panic!("{cmd}: {}", e.to_json()))
    }
    pub fn err(&self, cmd: &str, args: Value) -> String {
        self.host.run(cmd, &args).expect_err(cmd).code.to_string()
    }
    pub fn add(&self, other: &Peer) {
        self.run(
            "device_add",
            json!({ "id": other.id, "name": "peer", "address": other.addr.to_string() }),
        );
    }
    pub fn share(&self, folder: &str, with: &[&Peer]) {
        let ids: Vec<&str> = with.iter().map(|p| p.id.as_str()).collect();
        self.run("folder_add", json!({ "id": folder, "label": folder, "path": self.root.display().to_string(), "devices": ids }));
    }
    pub fn sync(&self, other: &Peer) -> Session {
        let v = self.run("sync", json!({ "device": other.id }));
        let mut s: Vec<Session> = serde_json::from_value(v).unwrap();
        s.remove(0)
    }
    pub fn write(&self, rel: &str, data: &[u8]) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(rel)).ok()
    }
    pub fn tree(&self) -> Vec<(String, String)> {
        let mut out = vec![];
        let mut stack = vec![(self.root.clone(), String::new())];
        while let Some((d, rel)) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let r = if rel.is_empty() {
                    name.clone()
                } else {
                    format!("{rel}/{name}")
                };
                if r == ".opensync" {
                    continue;
                }
                if e.file_type().unwrap().is_dir() {
                    stack.push((e.path(), r));
                } else {
                    out.push((
                        r,
                        blake3::hash(&std::fs::read(e.path()).unwrap())
                            .to_hex()
                            .to_string(),
                    ));
                }
            }
        }
        out.sort();
        out
    }
    pub fn folder(&self, id: &str) -> Value {
        let o = self.run("overview", json!({}));
        o["folders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == id)
            .cloned()
            .unwrap()
    }
}

pub fn pair(a: &Peer, b: &Peer) {
    a.add(b);
    b.add(a);
}

pub fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

pub fn folder_report<'a>(s: &'a Session, id: &str) -> &'a opensync_core::stats::FolderReport {
    s.folders
        .iter()
        .find(|f| f.folder == id)
        .unwrap_or_else(|| panic!("no report for {id}: {s:?}"))
}

pub fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !f() {
        assert!(
            std::time::Instant::now() < end,
            "timed out waiting for {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

pub fn log_len(p: &Peer) -> usize {
    p.run("log", json!({})).as_array().unwrap().len()
}
