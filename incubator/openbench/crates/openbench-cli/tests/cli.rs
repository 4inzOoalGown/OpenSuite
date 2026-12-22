use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn bin(data: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_openbench"));
    c.arg("--data").arg(data);
    c
}

fn ok(o: Output) -> String {
    assert!(
        o.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}

const SMALL: &[&str] = &["--work-divisor", "256", "--memory-mib", "2", "--reps", "2"];

#[test]
fn run_history_show_compare_export() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let list = ok(bin(&data).arg("tests").output().unwrap());
    assert_eq!(list.lines().count(), 25);
    assert_eq!(list.matches("[not in quick]").count(), 5);
    assert!(list.contains("storage.rand_read") && list.contains("IOPS"));

    let out = ok(bin(&data)
        .args(["run", "--tests", "cpu.integer.single,memory.read"])
        .args(SMALL)
        .arg("--json")
        .output()
        .unwrap());
    let a: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(a["outcome"], "completed");
    assert_eq!(a["config"]["profile"], "custom");
    assert_eq!(a["tests"].as_array().unwrap().len(), 2);
    let text = ok(bin(&data)
        .args(["run", "--tests", "cpu"])
        .args(SMALL)
        .args(["--label", "second"])
        .output()
        .unwrap());
    assert!(
        text.contains("cpu.blake3.multi")
            && text.contains("Mkeys/s")
            && text.contains("methodology 1.1"),
        "{text}"
    );
    assert!(text.contains("CPU temperature"));
    let h: Value = serde_json::from_str(&ok(bin(&data)
        .args(["history", "--json"])
        .output()
        .unwrap()))
    .unwrap();
    assert_eq!(h.as_array().unwrap().len(), 2);
    let (ia, ib) = (
        a["id"].as_str().unwrap().to_string(),
        h[0]["id"].as_str().unwrap().to_string(),
    );
    assert_eq!(h[0]["label"], "second");
    assert!(ok(bin(&data).args(["show", &ia]).output().unwrap()).contains("memory.read"));
    let cmp = ok(bin(&data).args(["compare", &ia, &ib]).output().unwrap());
    assert!(
        cmp.contains("cpu.integer.single") && cmp.contains("Missing"),
        "{cmp}"
    );
    assert!(cmp.contains("rule 2: at least 3 samples per side"), "{cmp}");
    let set: Value = serde_json::from_str(&ok(bin(&data)
        .args(["compare", &format!("{ia},{ib}"), &ib, "--json"])
        .output()
        .unwrap()))
    .unwrap();
    assert_eq!(set["base"].as_array().unwrap().len(), 2);
    assert_eq!(set["rows"][0]["basis"], "repetitions");

    let csv = d.path().join("r.csv");
    ok(bin(&data)
        .args(["export", &ia, &ib, "--format", "csv", "-o"])
        .arg(&csv)
        .output()
        .unwrap());
    let body = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(body.lines().count(), 1 + 2 + 12);
    let again = bin(&data)
        .args(["export", &ia, "--format", "csv", "-o"])
        .arg(&csv)
        .output()
        .unwrap();
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("--force"));
    ok(bin(&data)
        .args(["export", &ia, "--format", "json", "--force", "-o"])
        .arg(&csv)
        .output()
        .unwrap());
    let j: Value = serde_json::from_str(&std::fs::read_to_string(&csv).unwrap()).unwrap();
    assert_eq!(j["id"], ia.as_str());
    ok(bin(&data).args(["delete", &ia]).output().unwrap());
    assert!(!bin(&data)
        .args(["show", &ia])
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn storage_run_leaves_no_file_and_refuses_devices() {
    let d = tempfile::tempdir().unwrap();
    let disk = d.path().join("disk");
    std::fs::create_dir(&disk).unwrap();
    let data = d.path().join("data");
    let out = ok(bin(&data)
        .args([
            "run",
            "--tests",
            "storage",
            "--file-mib",
            "16",
            "--duration",
            "0.2",
            "--reps",
            "2",
            "--folder",
        ])
        .arg(&disk)
        .arg("--json")
        .output()
        .unwrap());
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(r["outcome"], "completed");
    assert_eq!(r["storage"]["removed"], true);
    assert!(r["tests"][2]["latency"]["p99_us"].as_f64().unwrap() > 0.0);
    assert_eq!(std::fs::read_dir(&disk).unwrap().count(), 0);

    let out = ok(bin(&data)
        .args(["run", "--tests", "storage.rand_read_mt", "--folder"])
        .arg(&disk)
        .args(["--file-mib", "16", "--duration", "0.1", "--json"])
        .output()
        .unwrap());
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(r["config"]["profile"], "custom");
    assert_eq!(r["tests"][0]["threads"], 4);

    let e = bin(&data)
        .args(["run", "--tests", "storage"])
        .output()
        .unwrap();
    assert!(!e.status.success() && String::from_utf8_lossy(&e.stderr).contains("--folder"));
    let e = bin(&data)
        .args(["run", "--tests", "storage.seq_read", "--folder", "/dev"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&e.stderr).contains("never opens raw devices"));
    let e = bin(&data)
        .args(["run", "--tests", "nope"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&e.stderr).contains("unknown test"));
}

#[test]
fn thermal_limit_stops_with_an_error() {
    let d = tempfile::tempdir().unwrap();
    let o = bin(&d.path().join("data"))
        .args([
            "--fake-temp",
            "97",
            "run",
            "--tests",
            "memory.read",
            "--temp-limit",
            "85",
        ])
        .args(SMALL)
        .output()
        .unwrap();
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("ThermalStop") && err.contains("97.0"), "{err}");
    assert!(String::from_utf8_lossy(&o.stdout).contains("97.0 °C at start"));
}

#[test]
fn ipc_cancel_through_stdin_deletes_the_test_file() {
    let d = tempfile::tempdir().unwrap();
    let disk = d.path().join("disk");
    std::fs::create_dir(&disk).unwrap();
    let cfg = serde_json::json!({ "config": {
        "profile": "custom", "tests": ["storage.seq_write", "storage.rand_read"], "repetitions": 20, "warmup": false, "threads": 1,
        "memory_mib": 16, "temp_limit_c": 90.0,
        "storage": { "folder": disk, "file_mib": 64, "random_seconds": 30.0, "direct": true }
    }});
    let mut c = bin(&d.path().join("data"))
        .args(["ipc", "run", &cfg.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = c.stdin.take().unwrap();
    let err = BufReader::new(c.stderr.take().unwrap());
    let mut sent = false;
    for l in err.lines() {
        let v: Value = serde_json::from_str(&l.unwrap()).unwrap();
        if !sent
            && v["progress"]["test"] == "storage.rand_read"
            && v["progress"]["phase"] == "measure"
        {
            assert_eq!(std::fs::read_dir(&disk).unwrap().count(), 1);
            writeln!(stdin, "cancel").unwrap();
            sent = true;
        }
    }
    assert!(sent);
    let out = c.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["ok"]["outcome"], "cancelled");
    assert_eq!(v["ok"]["tests"][1]["status"], "cancelled");
    assert_eq!(std::fs::read_dir(&disk).unwrap().count(), 0);
}

#[test]
fn a_killed_run_is_cleaned_up_by_the_next_run() {
    let d = tempfile::tempdir().unwrap();
    let disk = d.path().join("disk");
    let data = d.path().join("data");
    std::fs::create_dir(&disk).unwrap();
    std::fs::write(disk.join("openbench-notes.tmp"), b"mine").unwrap();
    let cfg = serde_json::json!({ "config": {
        "profile": "custom", "tests": ["storage.rand_write_mt"], "repetitions": 20, "warmup": false, "threads": 1,
        "memory_mib": 16, "temp_limit_c": 90.0,
        "storage": { "folder": disk, "file_mib": 16, "random_seconds": 30.0, "direct": true }
    }});
    let mut c = bin(&data)
        .args(["ipc", "run", &cfg.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let running = BufReader::new(c.stderr.take().unwrap())
        .lines()
        .map_while(|l| l.ok())
        .any(|l| l.contains("\"phase\":\"measure\""));
    assert!(running);
    assert_eq!(std::fs::read_dir(&disk).unwrap().count(), 2);

    let small = |data: &Path| {
        ok(bin(data)
            .args(["run", "--tests", "memory.read"])
            .args(SMALL)
            .output()
            .unwrap())
    };
    small(&data);
    assert_eq!(
        std::fs::read_dir(&disk).unwrap().count(),
        2,
        "file of a run in progress"
    );
    c.kill().unwrap();
    c.wait().unwrap();
    assert_eq!(std::fs::read_dir(&disk).unwrap().count(), 2);
    small(&data);
    let left: Vec<_> = std::fs::read_dir(&disk)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["openbench-notes.tmp"]);
}
