#![allow(dead_code)]
use opentransfer_core::service::Host;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Dev {
    pub dir: tempfile::TempDir,
    pub h: Host,
    pub down: PathBuf,
    pub name: String,
}

impl Dev {
    pub fn new(name: &str) -> Dev {
        let dir = tempfile::tempdir().unwrap();
        let h = Host::open(dir.path().join("data")).unwrap();
        let down = dir.path().join("Downloads");
        h.run(
            "save_settings",
            &json!({ "settings": { "device_name": name, "download_dir": down, "listen_addr": "127.0.0.1", "port": 0, "discovery": false } }),
        )
        .unwrap();
        Dev {
            dir,
            h,
            down,
            name: name.into(),
        }
    }
    pub fn call(&self, cmd: &str, args: Value) -> Value {
        self.h
            .run(cmd, &args)
            .unwrap_or_else(|e| panic!("{cmd} failed: {}", e.to_json()))
    }
    pub fn err(&self, cmd: &str, args: Value) -> opentransfer_core::Error {
        self.h.run(cmd, &args).expect_err(cmd)
    }
    pub fn fp(&self) -> String {
        self.call("info", json!({}))["fingerprint"]
            .as_str()
            .unwrap()
            .to_string()
    }
    pub fn state(&self) -> Value {
        self.call("state", json!({}))
    }
    pub fn receive(&self) -> String {
        let s = self.call("set_receive", json!({ "enabled": true }));
        s["listening"].as_str().unwrap().to_string()
    }
    pub fn wait_state(&self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        wait(what, || {
            let s = self.state();
            f(&s).then_some(s)
        })
    }
    pub fn history(&self) -> Vec<Value> {
        self.call("history", json!({})).as_array().unwrap().clone()
    }
    pub fn finished(&self, id: &str) -> Value {
        wait(&format!("{} transfer {id} finished", self.name), || {
            self.history().into_iter().find(|t| t["id"] == id)
        })
    }
    pub fn last_in(&self, n: usize) -> Value {
        wait(
            &format!("{} has {n} finished incoming transfers", self.name),
            || {
                let h: Vec<Value> = self
                    .history()
                    .into_iter()
                    .filter(|t| t["direction"] == "in")
                    .collect();
                (h.len() >= n).then(|| h[0].clone())
            },
        )
    }
    pub fn offer(&self) -> Value {
        let s = self.wait_state("incoming offer", |s| {
            !s["offers"].as_array().unwrap().is_empty()
        });
        s["offers"][0].clone()
    }
    pub fn events(&self) -> Vec<Value> {
        self.call("events", json!({})).as_array().unwrap().clone()
    }
    pub fn has_event(&self, kind: &str) -> bool {
        self.events().iter().any(|e| e["kind"] == kind)
    }
    pub fn peer(&self, fp: &str) -> Option<Value> {
        self.call("peers", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["fingerprint"] == fp)
            .cloned()
    }
}

pub fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn pairing(d: &Dev, status: &str) -> Value {
    let s = d.wait_state(&format!("{} pairing {status}", d.name), |s| {
        s["pairings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["status"] == status)
    });
    s["pairings"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|p| p["status"] == status)
        .unwrap()
        .clone()
}

pub fn pairing_id(d: &Dev, id: &serde_json::Value, status: &str) -> Value {
    let s = d.wait_state(&format!("{} pairing {id} {status}", d.name), |s| {
        s["pairings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| &p["id"] == id && p["status"] == status)
    });
    s["pairings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| &p["id"] == id)
        .unwrap()
        .clone()
}

pub fn invite(a: &Dev) -> String {
    a.call("invite_start", json!({ "address": "127.0.0.1" }))["code"]
        .as_str()
        .unwrap()
        .to_string()
}

pub fn pair(a: &Dev, b: &Dev) {
    let code = invite(a);
    b.call("pair", json!({ "code": code }));
    let pa = pairing(a, "confirm");
    let pb = pairing(b, "confirm");
    assert_eq!(pa["sas"], pb["sas"]);
    assert_eq!(pa["peer_fp"], b.fp());
    assert_eq!(pb["peer_fp"], a.fp());
    a.call("pair_decide", json!({ "id": pa["id"], "accept": true }));
    b.call("pair_decide", json!({ "id": pb["id"], "accept": true }));
    pairing(a, "paired");
    pairing(b, "paired");
    assert!(a.peer(&b.fp()).is_some());
    assert!(b.peer(&a.fp()).is_some());
}

pub fn data(len: usize, seed: u8) -> Vec<u8> {
    let mut out = vec![0u8; len];
    let mut x = blake3::Hasher::new();
    x.update(&[seed]);
    x.finalize_xof().fill(&mut out);
    out
}

pub fn files_under(root: &Path) -> Vec<String> {
    let mut v = Vec::new();
    fn walk(base: &Path, d: &Path, v: &mut Vec<String>) {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, v);
                } else {
                    v.push(
                        p.strip_prefix(base)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
    }
    walk(root, root, &mut v);
    v.sort();
    v
}

pub fn hash(path: &Path) -> String {
    blake3::hash(&std::fs::read(path).unwrap())
        .to_hex()
        .to_string()
}
