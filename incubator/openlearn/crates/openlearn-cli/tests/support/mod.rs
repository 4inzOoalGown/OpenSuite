#![allow(dead_code)]
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

pub struct Backend {
    child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<String>,
    err: Receiver<String>,
    next: u64,
}

impl Backend {
    pub fn start(data: &Path, env: &[(&str, &str)]) -> Backend {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_openlearn"));
        cmd.args(["--data", data.to_str().unwrap(), "serve"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_remove("OPENLEARN_FAULT");
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("start openlearn serve");
        let stdin = child.stdin.take();
        let (otx, out) = channel();
        let stdout = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                if otx.send(l).is_err() {
                    break;
                }
            }
        });
        let (etx, err) = channel();
        let stderr = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            for l in BufReader::new(stderr).lines().map_while(Result::ok) {
                if etx.send(l).is_err() {
                    break;
                }
            }
        });
        Backend {
            child,
            stdin,
            out,
            err,
            next: 1,
        }
    }

    pub fn send(&mut self, cmd: &str, args: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        let line = json!({ "id": id, "cmd": cmd, "args": args }).to_string();
        let w = self.stdin.as_mut().unwrap();
        writeln!(w, "{line}").unwrap();
        w.flush().unwrap();
        id
    }

    pub fn reply(&mut self, id: u64) -> Result<Value, String> {
        let l = self
            .out
            .recv_timeout(Duration::from_secs(60))
            .expect("reply from openlearn serve");
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["id"], id);
        match v["res"].get("ok") {
            Some(ok) => Ok(ok.clone()),
            None => Err(v["res"]["err"].as_str().unwrap_or_default().to_string()),
        }
    }

    pub fn call(&mut self, cmd: &str, args: Value) -> Value {
        let id = self.send(cmd, args.clone());
        self.reply(id)
            .unwrap_or_else(|e| panic!("{cmd} {args}: {e}"))
    }

    pub fn fails(&mut self, cmd: &str, args: Value) -> String {
        let id = self.send(cmd, args);
        self.reply(id).expect_err(cmd)
    }

    pub fn wait_stderr(&self, text: &str) {
        loop {
            let l = self
                .err
                .recv_timeout(Duration::from_secs(60))
                .unwrap_or_else(|_| panic!("no \"{text}\" on stderr"));
            if l.contains(text) {
                return;
            }
        }
    }

    pub fn no_reply_yet(&self) -> bool {
        self.out.try_recv().is_err()
    }

    pub fn kill(mut self) {
        self.child.kill().expect("kill openlearn serve");
        self.child.wait().unwrap();
    }

    pub fn close(mut self) {
        drop(self.stdin.take());
        let s = self.child.wait().unwrap();
        assert!(s.success());
    }
}

pub fn correct(a: &Value) -> Value {
    match a["type"].as_str().unwrap() {
        "single" | "multiple" | "true_false" => a["correct"].clone(),
        "numeric" => json!(a["value"].to_string()),
        _ => a["accepted"][0].clone(),
    }
}

pub fn wrong(a: &Value) -> Value {
    match a["type"].as_str().unwrap() {
        "single" => json!(
            (a["correct"].as_u64().unwrap() + 1) % a["choices"].as_array().unwrap().len() as u64
        ),
        "multiple" => {
            if a["correct"].as_array().unwrap().contains(&json!(0)) {
                json!([1])
            } else {
                json!([0])
            }
        }
        "true_false" => json!(!a["correct"].as_bool().unwrap()),
        "numeric" => json!((a["value"].as_f64().unwrap() * 3.0 + 7.0).to_string()),
        _ => json!("certainly not this"),
    }
}
