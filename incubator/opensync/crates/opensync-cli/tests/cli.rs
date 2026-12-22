use std::process::{Child, Command, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_opensync")
}

fn run(data: &std::path::Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(bin())
        .arg("--data")
        .arg(data)
        .args(args)
        .output()
        .unwrap();
    (
        o.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn id(data: &std::path::Path) -> String {
    run(data, &["id"])
        .1
        .lines()
        .next()
        .unwrap()
        .replace('-', "")
}

#[test]
fn two_cli_processes_pair_and_sync() {
    let d = tempfile::tempdir().unwrap();
    let (da, db) = (d.path().join("a"), d.path().join("b"));
    let (ra, rb) = (d.path().join("ra"), d.path().join("rb"));
    std::fs::create_dir_all(&ra).unwrap();
    std::fs::write(ra.join("report.txt"), "from process A").unwrap();
    let (ida, idb) = (id(&da), id(&db));
    assert_eq!(ida.len(), 52);
    let serve = Command::new(bin())
        .arg("--data")
        .arg(&da)
        .args(["serve", "--listen", "127.0.0.1:0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut serve = Kill(serve);
    let mut line = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(serve.0.stdout.as_mut().unwrap()),
        &mut line,
    )
    .unwrap();
    let addr = line
        .trim()
        .strip_prefix("listening on ")
        .unwrap()
        .to_string();
    assert!(run(&da, &["device", "add", &idb, "--name", "B"]).0);
    assert!(
        run(
            &da,
            &[
                "folder",
                "add",
                ra.to_str().unwrap(),
                "--id",
                "shared",
                "--share",
                &idb
            ]
        )
        .0
    );
    assert!(
        run(
            &db,
            &["device", "add", &ida, "--name", "A", "--address", &addr]
        )
        .0
    );
    let (ok, out) = run(&db, &["sync", "--device", &ida]);
    assert!(ok, "{out}");
    let (ok, status) = run(&db, &["status", "--json"]);
    assert!(ok);
    let s: serde_json::Value = serde_json::from_str(&status).unwrap();
    assert_eq!(s["pending_folders"][0]["id"], "shared", "{status}");
    let (ok, out) = run(
        &db,
        &[
            "folder",
            "accept",
            "shared",
            "--device",
            &ida,
            "--path",
            rb.to_str().unwrap(),
            "--create",
        ],
    );
    assert!(ok, "{out}");
    let (ok, out) = run(&db, &["sync", "--device", &ida]);
    assert!(ok, "{out}");
    assert!(out.contains("shared: synced (in 1"), "{out}");
    assert_eq!(
        std::fs::read_to_string(rb.join("report.txt")).unwrap(),
        "from process A"
    );
    let (ok, out) = run(&db, &["log"]);
    assert!(ok && out.contains("-> A"), "{out}");
    let (ok, out) = run(&db, &["verify", "shared"]);
    assert!(ok, "{out}");
    let (ok, out) = run(&db, &["ipc", "nope", "{}"]);
    assert!(ok && out.contains("unknown_command"), "{out}");
    let (ok, out) = run(&db, &["set", "--watch", "off", "--discovery", "on"]);
    assert!(ok && out.contains("\"watch\": false") && out.contains("\"discovery\": true"));
    let (ok, out) = run(&db, &["set", "--watch", "maybe"]);
    assert!(!ok && out.contains("use on or off"), "{out}");
    let (ok, out) = run(&db, &["device", "add", "not-an-id"]);
    assert!(!ok && out.contains("bad_device_id"), "{out}");
}
