use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_openmonitor");

#[test]
fn json_lines_and_csv_file() {
    let t = tempfile::tempdir().unwrap();
    let csv = t.path().join("m.csv");
    let o = Command::new(BIN)
        .args(["--interval-ms", "150", "--count", "3", "--json", "--csv"])
        .arg(&csv)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let lines: Vec<serde_json::Value> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[2]["at_ms"].as_u64().unwrap() > lines[0]["at_ms"].as_u64().unwrap());
    assert!(["available", "unavailable"].contains(&lines[0]["gpu"]["state"].as_str().unwrap()));
    assert!(
        lines[0]["core_mhz"].as_array().unwrap().len()
            == lines[0]["cores"].as_array().unwrap().len()
    );
    let text = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(text.lines().count(), 4);
    assert!(text.starts_with("time_ms,cpu_percent,"));
    assert!(text
        .lines()
        .next()
        .unwrap()
        .contains(",unix_time_ms,cpu_mhz_avg,"));
}

#[test]
fn record_refuses_to_overwrite_and_writes_rows() {
    let t = tempfile::tempdir().unwrap();
    let rec = t.path().join("r.csv");
    let o = Command::new(BIN)
        .args([
            "--interval-ms",
            "100",
            "--count",
            "2",
            "--no-gpu",
            "--record",
        ])
        .arg(&rec)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read_to_string(&rec).unwrap().lines().count(), 3);
    let o = Command::new(BIN)
        .args(["--count", "1", "--record"])
        .arg(&rec)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("cannot record"));
}

#[test]
fn serve_answers_json_requests() {
    let t = tempfile::tempdir().unwrap();
    let mut c = Command::new(BIN)
        .arg("--data")
        .arg(t.path())
        .arg("serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = c.stdin.take().unwrap();
    let mut out = BufReader::new(c.stdout.take().unwrap());
    let mut ask = |id: u32, cmd: &str, args: serde_json::Value| {
        writeln!(
            stdin,
            "{}",
            serde_json::json!({"id": id, "cmd": cmd, "args": args})
        )
        .unwrap();
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], id);
        v
    };
    assert_eq!(
        ask(1, "start", serde_json::json!({"interval_ms": 250}))["ok"],
        250
    );
    assert!(ask(2, "bogus", serde_json::json!({}))["err"]
        .as_str()
        .unwrap()
        .contains("unknown"));
    let rules = ask(3, "alerts_get", serde_json::json!({}))["ok"].clone();
    assert_eq!(rules.as_array().unwrap().len(), 4);
    ask(4, "alerts_set", serde_json::json!({"rules": [rules[0]]}));
    assert!(t.path().join("alerts.json").exists());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut n = 0;
    while n < 2 && std::time::Instant::now() < end {
        n = ask(5, "samples", serde_json::json!({"since": -1}))["ok"]
            .as_array()
            .unwrap()
            .len();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(n >= 2);
    drop(stdin);
    assert!(c.wait().unwrap().success());
}

#[test]
fn bench_and_info_report() {
    let o = Command::new(BIN)
        .args([
            "bench",
            "--seconds",
            "3",
            "--intervals",
            "250",
            "--parts",
            "core,gpu",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(s.contains("gpu provider"), "{s}");
    let core = s
        .lines()
        .find(|l| l.starts_with("core "))
        .expect("core line");
    let calls: u32 = core.split_whitespace().nth(3).unwrap().parse().unwrap();
    assert!((2..=13).contains(&calls), "{core}");
    assert!(s.lines().any(|l| l.starts_with("gpu ")));
    let o = Command::new(BIN).arg("info").output().unwrap();
    assert!(String::from_utf8_lossy(&o.stdout).contains("cores"));
    let o = Command::new(BIN)
        .args(["ipc", "record_status"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["active"], false);
}
