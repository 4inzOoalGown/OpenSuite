#[path = "../../openrecover-core/tests/fixtures/mod.rs"]
mod fixtures;

use fixtures::*;
use openrecover_core::Kind;
use std::io::Write;
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openrecover"))
}

fn image() -> (Fx, Image) {
    let mut img = Image::new(41);
    let mut rng = Rng::new(42);
    img.filler(3000);
    img.put(Kind::Png, &png(&mut rng, 5000));
    img.filler(3000);
    img.put(Kind::Gif, &gif(&mut rng, 900));
    img.filler(3000);
    (setup(&img.data), img)
}

#[test]
fn scan_writes_files_and_prints_a_table() {
    let (fx, img) = image();
    let data = fx.dir.path().join("data");
    let o = bin()
        .arg("--data")
        .arg(&data)
        .arg("scan")
        .arg(&fx.image)
        .arg("--out")
        .arg(&fx.out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(
        s.contains("png") && s.contains("complete") && s.contains("footer"),
        "{s}"
    );
    assert!(s.contains("2 files (2 complete)"), "{s}");
    let h = bin()
        .arg("--data")
        .arg(&data)
        .arg("history")
        .output()
        .unwrap();
    let h = String::from_utf8_lossy(&h.stdout);
    assert!(h.contains("completed") && h.contains("2 found"), "{h}");
    let o = bin()
        .args(["--data"])
        .arg(&data)
        .arg("scan")
        .arg(&fx.image)
        .args(["--types", "gif", "--json", "--out"])
        .arg(&fx.out)
        .output()
        .unwrap();
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["files"].as_array().unwrap().len(), 1);
    assert_eq!(v["files"][0]["offset"], img.placed[1].0);
    assert_eq!(v["files"][0]["sha256"], sha(&img.placed[1].2));
}

#[test]
fn raw_devices_are_refused() {
    let t = tempfile::tempdir().unwrap();
    for dev in ["/dev/sda", r"\\.\PhysicalDrive0"] {
        let o = bin()
            .arg("--data")
            .arg(t.path())
            .args(["scan", dev, "--out"])
            .arg(t.path())
            .output()
            .unwrap();
        assert!(!o.status.success());
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(e.contains("Make an image first"), "{e}");
    }
    assert!(std::fs::read_dir(t.path()).unwrap().next().is_none());
}

#[test]
fn bad_arguments_and_no_space_fail() {
    let (fx, _) = image();
    let o = bin()
        .arg("scan")
        .arg(&fx.image)
        .args(["--types", "exe", "--out"])
        .arg(&fx.out)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("unknown type exe"));
    let o = bin()
        .arg("--data")
        .arg(fx.dir.path().join("data"))
        .args(["--fake-free-space", "1000", "scan"])
        .arg(&fx.image)
        .arg("--out")
        .arg(&fx.out)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("not enough free space"));
}

#[test]
fn ipc_dispatch_and_cancel_through_stdin() {
    let (fx, _) = image();
    let data = fx.dir.path().join("data");
    let o = bin()
        .arg("--data")
        .arg(&data)
        .args(["ipc", "defaults"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["kinds"][0]["id"], "jpeg");
    let o = bin()
        .arg("--data")
        .arg(&data)
        .args(["ipc", "check_source", r#"{"path":"/dev/sda"}"#])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["err"].as_str().unwrap().contains("Make an image first"));

    let big = fx.dir.path().join("big.img");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(3 << 30)
        .unwrap();
    let args = serde_json::json!({ "source": big, "output": fx.out }).to_string();
    let mut c = bin()
        .arg("--data")
        .arg(&data)
        .args(["ipc", "recover", &args])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(b"cancel\n").unwrap();
    let o = c.wait_with_output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["outcome"], "cancelled", "{v}");
    assert!(v["ok"]["scanned"].as_u64().unwrap() < 3 << 30);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.lines().last().unwrap().contains("\"done\":true"),
        "{err}"
    );
}

#[test]
fn fs_lists_and_undelete_recovers_through_metadata() {
    use std::io::Read;
    let fx = setup(b"x");
    let gz = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../openrecover-core/tests/images/mbr-fat.img.gz");
    let mut b = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(gz).unwrap())
        .read_to_end(&mut b)
        .unwrap();
    std::fs::write(&fx.image, &b).unwrap();
    let data = fx.dir.path().join("data");
    let o = bin().arg("fs").arg(&fx.image).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(
        s.contains("partition table: mbr")
            && s.contains("OR-FAT32")
            && s.contains("/Docs/Résumé final 2026.txt"),
        "{s}"
    );
    let o = bin()
        .arg("--data")
        .arg(&data)
        .args(["undelete", "-p", "5", "--all", "--json", "-o"])
        .arg(&fx.out)
        .arg(&fx.image)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["files"].as_array().unwrap().len(), 2);
    let f = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "Bericht März.txt")
        .unwrap();
    assert_eq!(
        f["sha256"],
        "c31da46335efd21c8daf9d4f1d2a218fd7b210f93879a2c446fae105964e16c3"
    );
    let o = bin().args(["fs", "/dev/sda"]).output().unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("raw device"));
    assert_eq!(sha(&std::fs::read(&fx.image).unwrap()), sha(&b));
}

#[test]
fn image_command_copies_and_refuses_devices() {
    let (fx, img) = image();
    let dest = fx.dir.path().join("copy.img");
    let o = bin()
        .arg("image")
        .arg(&fx.image)
        .arg("--out")
        .arg(&dest)
        .arg("--json")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["sha256"], sha(&img.data));
    assert_eq!(v["verified"], true);
    assert_eq!(std::fs::read(&dest).unwrap(), img.data);
    let o = bin()
        .arg("image")
        .arg(&fx.image)
        .arg("--out")
        .arg(&dest)
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("never overwrites"));
    for dev in ["/dev/sda", r"\\.\PhysicalDrive0"] {
        let o = bin()
            .args(["image", dev, "--out"])
            .arg(fx.dir.path().join("dev.img"))
            .output()
            .unwrap();
        assert!(!o.status.success());
        assert!(String::from_utf8_lossy(&o.stderr).contains("Imaging physical devices is disabled"));
    }
}
