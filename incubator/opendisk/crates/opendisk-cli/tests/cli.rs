use std::process::Command;

#[test]
fn json_output_from_a_fixture() {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("block/vda")).unwrap();
    std::fs::write(t.path().join("block/vda/size"), "41943040\n").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_opendisk"))
        .args(["--json", "--sysfs"])
        .arg(t.path())
        .output()
        .unwrap();
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["devices"]["value"][0]["name"], "vda");
    assert_eq!(v["devices"]["value"][0]["size"], 41943040u64 * 512);
    assert_eq!(
        v["devices"]["value"][0]["health"]["power_on_hours"]["state"],
        "unavailable"
    );
    assert_eq!(
        v["devices"]["value"][0]["health"]["smart"]["state"],
        "unavailable"
    );
    assert!(v["source"].as_str().unwrap().starts_with("fixture"));
}

#[test]
fn table_output_on_this_computer() {
    let o = Command::new(env!("CARGO_BIN_EXE_opendisk"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(s.contains("source: this computer"));
    assert!(s.contains("Disks"));
}

fn fixture() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("block/sda/sda1")).unwrap();
    std::fs::write(t.path().join("block/sda/size"), "2000000\n").unwrap();
    std::fs::write(t.path().join("block/sda/sda1/partition"), "1\n").unwrap();
    std::fs::write(t.path().join("block/sda/sda1/start"), "2048\n").unwrap();
    std::fs::write(t.path().join("block/sda/sda1/size"), "1000000\n").unwrap();
    t
}

fn ipc(
    data: &std::path::Path,
    sysfs: &std::path::Path,
    cmd: &str,
    args: &str,
) -> serde_json::Value {
    let o = Command::new(env!("CARGO_BIN_EXE_opendisk"))
        .arg("--data")
        .arg(data)
        .arg("--sysfs")
        .arg(sysfs)
        .args(["ipc", cmd, args])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}

#[test]
fn ipc_inventory_history_and_report() {
    let t = fixture();
    let data = tempfile::tempdir().unwrap();
    let inv = ipc(data.path(), t.path(), "get_inventory", "{}");
    assert_eq!(
        inv["ok"]["devices"]["value"][0]["partitions"][0]["start"],
        2048 * 512
    );
    assert_eq!(inv["ok"]["fixture"], true);
    ipc(data.path(), t.path(), "get_inventory", "{}");
    let h = ipc(data.path(), t.path(), "history", "{}");
    assert_eq!(h["ok"].as_array().unwrap().len(), 2);
    let r = ipc(data.path(), t.path(), "report", r#"{"format":"text"}"#);
    assert!(r["ok"].as_str().unwrap().contains("OpenDisk report"));
    let e = ipc(
        data.path(),
        t.path(),
        "export_report",
        r#"{"path":"/dev/null.json"}"#,
    );
    assert!(e["err"].as_str().unwrap().contains("device path"));
    let e = ipc(data.path(), t.path(), "nope", "{}");
    assert!(e["err"].as_str().unwrap().contains("unknown command"));
}

#[test]
fn report_flag_writes_html() {
    let t = fixture();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("disk.html");
    let o = Command::new(env!("CARGO_BIN_EXE_opendisk"))
        .arg("--sysfs")
        .arg(t.path())
        .arg("--report")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let html = std::fs::read_to_string(&out).unwrap();
    assert!(html.contains("<h2>sda</h2>"));
    assert!(html.contains("unavailable"));
    let bad = Command::new(env!("CARGO_BIN_EXE_opendisk"))
        .arg("--sysfs")
        .arg(t.path())
        .arg("--report")
        .arg(dir.path().join("nope/x.txt"))
        .output()
        .unwrap();
    assert!(!bad.status.success());
}

#[test]
fn report_flag_writes_csv() {
    let t = fixture();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("health.csv");
    let o = Command::new(env!("CARGO_BIN_EXE_opendisk"))
        .arg("--sysfs")
        .arg(t.path())
        .arg("--report")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let csv = std::fs::read_to_string(&out).unwrap();
    assert!(csv.starts_with("source,collected_utc,device,model,serial,section,item,value"));
    assert!(csv.contains(",sda,,,health,power_on_hours,,h,unavailable,needs_root,"));
    assert!(csv.contains(",sda,,,partition,sda1 size,512000000,bytes,available,"));
}
