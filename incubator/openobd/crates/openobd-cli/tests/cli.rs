use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openobd"))
}

fn run(data: &std::path::Path, args: &[&str], stdin: &str) -> (bool, String, String) {
    let mut c = bin()
        .arg("--data")
        .arg(data)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into(),
        String::from_utf8_lossy(&o.stderr).into(),
    )
}

#[test]
fn scan_with_simulator() {
    let d = tempfile::tempdir().unwrap();
    let (ok, out, err) = run(d.path(), &["scan", "--sim", "can11"], "");
    assert!(ok, "{err}");
    assert!(out.contains("(SIMULATOR)"), "{out}");
    assert!(out.contains("P0133 stored"), "{out}");
    assert!(out.contains("Freeze frame for P0133"), "{out}");
    assert!(out.contains("check digit valid"), "{out}");
    let (ok, out, _) = run(d.path(), &["scan", "--sim", "no_vehicle"], "");
    assert!(!ok && out.is_empty());
}

#[test]
fn clear_needs_setting_and_typed_confirmation() {
    let d = tempfile::tempdir().unwrap();
    let (ok, _, err) = run(
        d.path(),
        &["clear-dtcs", "--sim", "can11", "--engine-off"],
        "CLEAR\n",
    );
    assert!(!ok && err.contains("clear_disabled"), "{err}");
    assert!(run(d.path(), &["settings", "--allow-clear", "true"], "").0);
    let (ok, out, err) = run(
        d.path(),
        &["clear-dtcs", "--sim", "can11", "--engine-off"],
        "no\n",
    );
    assert!(
        !ok && err.contains("cancelled") && out.contains("readiness monitors"),
        "{err}"
    );
    let (ok, out, err) = run(
        d.path(),
        &["clear-dtcs", "--sim", "can11", "--engine-off"],
        "CLEAR\n",
    );
    assert!(ok, "{err}");
    assert!(out.contains("acknowledged by [\"7E8\",\"7E9\"]"), "{out}");
    let (ok, _, err) = run(d.path(), &["clear-dtcs", "--sim", "can11"], "CLEAR\n");
    assert!(!ok && err.contains("engine_running"), "{err}");
}

#[test]
fn ipc_serve_keeps_the_connection() {
    let d = tempfile::tempdir().unwrap();
    let mut c = bin()
        .arg("--data")
        .arg(d.path())
        .arg("ipc-serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = c.stdin.take().unwrap();
    let mut out = BufReader::new(c.stdout.take().unwrap());
    let mut ask = |id: u32, cmd: &str, args: &str| -> Value {
        writeln!(stdin, "{{\"id\":{id},\"cmd\":\"{cmd}\",\"args\":{args}}}").unwrap();
        let mut l = String::new();
        out.read_line(&mut l).unwrap();
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["id"], id);
        v
    };
    assert_eq!(
        ask(1, "connect", r#"{"kind":"simulator","scenario":"iso9141"}"#)["ok"]["adapter"]
            ["protocol"],
        3
    );
    assert_eq!(
        ask(2, "dtcs", "{}")["ok"]["dtcs"].as_array().unwrap().len(),
        4
    );
    assert!(ask(3, "nope", "{}")["err"]
        .as_str()
        .unwrap()
        .contains("unknown_cmd"));
    drop(stdin);
    assert!(c.wait().unwrap().success());
}

#[test]
fn simulate_tcp_then_scan() {
    let d = tempfile::tempdir().unwrap();
    let mut sim = bin()
        .args(["simulate", "--scenario", "can29", "--tcp", "127.0.0.1:0"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(sim.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let ep = line.trim().rsplit(' ').next().unwrap().to_string();
    assert!(
        line.starts_with("SIMULATOR can29 listening on 127.0.0.1:"),
        "{line}"
    );
    let (ok, out, err) = run(d.path(), &["scan", "--tcp", &ep], "");
    assert!(ok, "{err}");
    assert!(
        out.contains("P2002") && out.contains("ISO 15765-4 CAN (29 bit ID, 500 kbaud)"),
        "{out}"
    );
    let (ok, out, err) = run(
        d.path(),
        &[
            "live",
            "--tcp",
            &ep,
            "--pids",
            "0C,5E",
            "--seconds",
            "2",
            "--log",
            "cli",
        ],
        "",
    );
    assert!(ok, "{err}");
    assert!(
        out.contains("rpm") && out.contains("ecu_fuel_rate"),
        "{out}"
    );
    drop(sim.stdin.take());
    assert!(sim.wait().unwrap().success());
    let (_, out, _) = run(d.path(), &["logs"], "");
    assert!(out.contains("cli"), "{out}");
    let (ok, out, _) = run(d.path(), &["decode-vin", "1M8GDM9AXKP042788"], "");
    assert!(ok && out.contains("\"check_digit\": \"valid\""));
}
