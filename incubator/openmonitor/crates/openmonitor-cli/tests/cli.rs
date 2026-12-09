use std::process::Command;

#[test]
fn json_lines_and_csv_file() {
    let t = tempfile::tempdir().unwrap();
    let csv = t.path().join("m.csv");
    let o = Command::new(env!("CARGO_BIN_EXE_openmonitor"))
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
    assert_eq!(lines[0]["gpu"]["state"], "unavailable");
    let text = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(text.lines().count(), 4);
    assert!(text.starts_with("time_ms,cpu_percent,"));
}
