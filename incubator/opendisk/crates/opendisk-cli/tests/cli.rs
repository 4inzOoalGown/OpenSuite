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
    assert_eq!(v["devices"]["value"][0]["health"]["state"], "unavailable");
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
