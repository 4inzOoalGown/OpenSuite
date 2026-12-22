use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

struct Peer {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    n: u64,
}

impl Peer {
    fn start(data: &std::path::Path) -> Peer {
        let mut child = Command::new(env!("CARGO_BIN_EXE_opentransfer"))
            .args(["--data", data.to_str().unwrap(), "serve"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Peer {
            child,
            input,
            output,
            n: 0,
        }
    }
    fn call(&mut self, cmd: &str, args: Value) -> Value {
        self.n += 1;
        writeln!(
            self.input,
            "{}",
            json!({ "id": self.n, "cmd": cmd, "args": args })
        )
        .unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], self.n);
        assert!(v.get("err").is_none(), "{cmd}: {}", v["err"]);
        v["ok"].clone()
    }
    fn until(&mut self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let s = self.call("state", json!({}));
            if f(&s) {
                return s;
            }
            assert!(Instant::now() < end, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn setup(p: &mut Peer, name: &str, down: &std::path::Path) {
    p.call("save_settings", json!({ "settings": { "device_name": name, "download_dir": down, "listen_addr": "127.0.0.1", "port": 0, "discovery": false } }));
    p.call("set_receive", json!({ "enabled": true }));
}

#[test]
fn two_cli_processes_pair_and_transfer() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Peer::start(&dir.path().join("a"));
    let mut b = Peer::start(&dir.path().join("b"));
    setup(&mut a, "Alpha", &dir.path().join("down-a"));
    setup(&mut b, "Bravo", &dir.path().join("down-b"));
    let code = a.call("invite_start", json!({ "address": "127.0.0.1" }))["code"].clone();
    let pid = b.call("pair", json!({ "code": code }))["id"].clone();
    let sa = a.until("a confirm", |s| s["pairings"][0]["status"] == "confirm");
    let sb = b.until("b confirm", |s| s["pairings"][0]["status"] == "confirm");
    assert_eq!(sa["pairings"][0]["sas"], sb["pairings"][0]["sas"]);
    a.call(
        "pair_decide",
        json!({ "id": sa["pairings"][0]["id"], "accept": true }),
    );
    b.call("pair_decide", json!({ "id": pid, "accept": true }));
    a.until("a paired", |s| s["pairings"][0]["status"] == "paired");
    b.until("b paired", |s| s["pairings"][0]["status"] == "paired");
    let afp = a.call("info", json!({}))["fingerprint"].clone();
    let src = dir.path().join("hello.txt");
    std::fs::write(&src, "Grüezi from process B\n".repeat(5000)).unwrap();
    b.call("send", json!({ "fingerprint": afp, "paths": [src] }));
    let s = a.until("offer", |s| !s["offers"].as_array().unwrap().is_empty());
    a.call(
        "offer_decide",
        json!({ "id": s["offers"][0]["id"], "accept": true }),
    );
    let end = Instant::now() + Duration::from_secs(60);
    let t = loop {
        let h = b.call("history", json!({}));
        if let Some(t) = h.as_array().unwrap().first() {
            break t.clone();
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(t["status"], "completed", "{t}");
    let got = std::fs::read(dir.path().join("down-a/hello.txt")).unwrap();
    assert_eq!(got, std::fs::read(&src).unwrap());
    let end = Instant::now() + Duration::from_secs(60);
    let ta = loop {
        let h = a.call("history", json!({}));
        if let Some(x) = h
            .as_array()
            .unwrap()
            .first()
            .filter(|x| x["status"] != "running")
        {
            break x.clone();
        }
        assert!(Instant::now() < end, "sender history: {h}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(ta["status"], "completed", "{ta}");
    assert_eq!(ta["checksum"], t["checksum"]);
}
