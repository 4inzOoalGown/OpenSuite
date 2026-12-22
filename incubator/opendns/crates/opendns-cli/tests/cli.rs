use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_opendns"))
}

fn run(data: &Path, args: &[&str]) -> Output {
    bin().arg("--data").arg(data).args(args).output().unwrap()
}

fn ok(data: &Path, args: &[&str]) -> String {
    let o = run(data, args);
    assert!(
        o.status.success(),
        "{args:?}: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn ipc(data: &Path, cmd: &str, args: &str) -> Value {
    let s = ok(data, &["ipc", cmd, args]);
    serde_json::from_str(&s).unwrap()
}

#[test]
fn help_and_unknown_ipc_command() {
    let o = bin().arg("--help").output().unwrap();
    assert!(o.status.success());
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(s.contains("serve") && s.contains("explain"));
    let d = tempfile::tempdir().unwrap();
    let v = ipc(d.path(), "frobnicate", "{}");
    let e: Value = serde_json::from_str(v["err"].as_str().unwrap()).unwrap();
    assert_eq!(e["code"], "unknown_command");
}

#[test]
fn serve_refuses_public_exposure_without_flag() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["clients", "192.168.1.0/24"]);
    let o = run(d.path(), &["serve", "--listen", "0.0.0.0:0"]);
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("public_bind"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let o = run(d.path(), &["listen", "0.0.0.0", "5335"]);
    assert!(!o.status.success());
    let o = run(d.path(), &["clients", "0.0.0.0/0"]);
    assert!(String::from_utf8_lossy(&o.stderr).contains("open_resolver"));
}

#[test]
fn configuration_commands_and_explain() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["block", "ads.example.test"]);
    ok(d.path(), &["allow", "ok.ads.example.test"]);
    ok(
        d.path(),
        &["record-add", "nas.home.arpa", "a", "192.168.1.5"],
    );
    ok(
        d.path(),
        &[
            "group-add",
            "kids",
            "--name",
            "Kids",
            "--client",
            "192.168.1.50",
            "--category",
            "ads",
        ],
    );
    let list = d.path().join("list.txt");
    std::fs::write(&list, "# SYNTHETIC\ntracker.test\n").unwrap();
    ok(
        d.path(),
        &[
            "list-add",
            "mine",
            "--name",
            "Mine",
            "--file",
            list.to_str().unwrap(),
            "--category",
            "tracking",
        ],
    );
    let out = ok(d.path(), &["update"]);
    assert!(
        out.contains("mine") && out.contains("updated") && out.contains("1 entries"),
        "{out}"
    );
    let e: Value = serde_json::from_str(&ok(d.path(), &["explain", "x.ads.example.test"])).unwrap();
    assert_eq!(e["decision"]["decision"], "blocked");
    let e: Value =
        serde_json::from_str(&ok(d.path(), &["explain", "ok.ads.example.test"])).unwrap();
    assert_eq!(e["decision"]["decision"], "allowed");
    let e: Value = serde_json::from_str(&ok(
        d.path(),
        &["explain", "tracker.test", "--client", "192.168.1.50"],
    ))
    .unwrap();
    assert_eq!(e["group"], "kids");
    assert_eq!(e["decision"]["decision"], "none");
    let e: Value = serde_json::from_str(&ok(d.path(), &["explain", "tracker.test"])).unwrap();
    assert_eq!(e["decision"]["by"], "mine");
    let c = ok(d.path(), &["check"]);
    assert!(c.contains("configuration valid"), "{c}");
    let o = run(
        d.path(),
        &[
            "list-add",
            "web",
            "--name",
            "Web",
            "--url",
            "http://lists.invalid/x.txt",
        ],
    );
    assert!(String::from_utf8_lossy(&o.stderr).contains("not_https"));
}

#[test]
fn headless_service_answers_and_follows_config_changes() {
    let d = tempfile::tempdir().unwrap();
    ok(
        d.path(),
        &["record-add", "nas.home.arpa", "a", "192.168.1.5"],
    );
    ok(d.path(), &["upstream-remove", "quad9-dot"]);
    ok(d.path(), &["upstream-remove", "quad9-doh"]);
    let mut child = bin()
        .arg("--data")
        .arg(d.path())
        .args(["serve", "--listen", "127.0.0.1:0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while !d.path().join("status.json").exists() {
        assert!(Instant::now() < end, "service did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = ok(d.path(), &["query", "nas.home.arpa"]);
    assert!(
        out.starts_with("NOERROR") && out.contains("192.168.1.5"),
        "{out}"
    );
    ok(d.path(), &["block", "nas.home.arpa"]);
    ok(d.path(), &["record-remove", "nas.home.arpa"]);
    let mut last = String::new();
    while Instant::now() < end {
        last = ok(d.path(), &["query", "nas.home.arpa"]);
        if last.contains("0.0.0.0") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(last.contains("0.0.0.0"), "{last}");
    let s: Value = serde_json::from_str(&ok(d.path(), &["status", "--json"])).unwrap();
    assert_eq!(s["mode"], "external");
    let mut log = String::new();
    while Instant::now() < end + Duration::from_secs(10) {
        log = ok(d.path(), &["log"]);
        if log.contains("blocked") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(
        log.contains("nas.home.arpa") && log.contains("blocked") && log.contains("local"),
        "{log}"
    );
}

#[test]
fn pause_and_resume_survive_a_restart() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["block", "ads.example.test"]);
    ok(d.path(), &["upstream-remove", "quad9-dot"]);
    ok(d.path(), &["upstream-remove", "quad9-doh"]);
    assert!(!run(d.path(), &["pause", "forever"]).status.success());
    assert!(!run(d.path(), &["pause", "5m", "--group", "nope"])
        .status
        .success());
    assert!(!d.path().join("pause.json").exists());
    let out = ok(d.path(), &["pause", "30m"]);
    assert!(out.contains("all devices") && out.contains("left"), "{out}");
    let stored = std::fs::read(d.path().join("pause.json")).unwrap();
    let blocked = |want: bool| {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let o = ok(d.path(), &["query", "ads.example.test"]);
            if o.contains("0.0.0.0") == want {
                return;
            }
            assert!(Instant::now() < end, "blocked {want}: {o}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    for round in 0..2 {
        let mut child = bin()
            .arg("--data")
            .arg(d.path())
            .args(["serve", "--listen", "127.0.0.1:0"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        while !d.path().join("status.json").exists() {
            assert!(Instant::now() < end, "service did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        blocked(false);
        assert_eq!(std::fs::read(d.path().join("pause.json")).unwrap(), stored);
        if round == 1 {
            assert!(ok(d.path(), &["status"]).contains("filtering paused"));
            ok(d.path(), &["resume"]);
            blocked(true);
        }
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(d.path().join("status.json"));
    }
    assert!(!ok(d.path(), &["status"]).contains("paused"));
}

#[test]
fn wildcard_rules_keep_their_meaning() {
    let d = tempfile::tempdir().unwrap();
    ok(d.path(), &["block", "*.cdn.test"]);
    let decision = |n: &str| {
        let e: Value = serde_json::from_str(&ok(d.path(), &["explain", n])).unwrap();
        e["decision"]["decision"].clone()
    };
    assert_eq!(decision("cdn.test"), "none");
    assert_eq!(decision("a.cdn.test"), "blocked");
    ok(d.path(), &["unrule", "cdn.test"]);
    assert_eq!(decision("a.cdn.test"), "none");
}
