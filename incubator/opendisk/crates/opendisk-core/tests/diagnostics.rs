mod fixtures;

use fixtures::*;
use opendisk_core::history::{self, Snapshot};
use opendisk_core::report::{self, Format};
use opendisk_core::{inventory, linux, service, Avail};
use serde_json::json;
use std::fs;
use std::path::Path;

fn put(root: &Path, rel: &str, v: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, format!("{v}\n")).unwrap();
}

fn put_bin(root: &Path, rel: &str, v: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, v).unwrap();
}

fn fixture() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let s = t.path();
    put(s, "block/nvme0n1/size", "1953525168");
    put(s, "block/nvme0n1/dev", "259:0");
    put(s, "block/nvme0n1/queue/rotational", "0");
    put(s, "block/nvme0n1/queue/logical_block_size", "512");
    put(s, "block/nvme0n1/device/model", "Example NVMe 1TB");
    put(s, "block/nvme0n1/device/serial", "FX-NVME-1");
    put(s, "block/nvme0n1/device/firmware_rev", "3B2QGXA7");
    for (n, start, size, dev) in [(1, 2048, 532480, "259:1"), (2, 534528, 1900000000, "259:2")] {
        let p = format!("block/nvme0n1/nvme0n1p{n}");
        put(s, &format!("{p}/partition"), &n.to_string());
        put(s, &format!("{p}/start"), &start.to_string());
        put(s, &format!("{p}/size"), &size.to_string());
        put(s, &format!("{p}/dev"), dev);
    }
    put(s, "udev/b259:0", "E:ID_PART_TABLE_TYPE=gpt");
    put(
        s,
        "udev/b259:1",
        "S:disk/by-partlabel/EFI\nE:ID_FS_TYPE=vfat\nE:ID_PART_ENTRY_TYPE=c12a7328-f81f-11d2-ba4b-00a0c93ec93b\nE:ID_PART_ENTRY_NAME=EFI\\x20system\\x20partition",
    );
    put(
        s,
        "udev/b259:2",
        "E:ID_FS_TYPE=ext4\nE:ID_PART_ENTRY_TYPE=0fc63daf-8483-4772-8e79-3d69d8477de4\nE:ID_PART_ENTRY_NAME=root",
    );
    put_bin(
        s,
        "raw/nvme0n1/nvme-smart-log.bin",
        &nvme_log(&nvme_example()),
    );

    put(s, "block/sda/size", "7814037168");
    put(s, "block/sda/dev", "8:0");
    put(s, "block/sda/queue/rotational", "1");
    put(s, "block/sda/device/model", "ST4000DM004");
    put(s, "block/sda/device/vendor", "ATA");
    put(s, "udev/b8:0", "E:ID_PART_TABLE_TYPE=dos");
    put(s, "block/sda/sda1/partition", "1");
    put(s, "block/sda/sda1/start", "2048");
    put(s, "block/sda/sda1/size", "7814000000");
    put(s, "block/sda/sda1/dev", "8:1");
    put(
        s,
        "udev/b8:1",
        "E:ID_FS_TYPE=ntfs\nE:ID_PART_ENTRY_TYPE=0x7",
    );
    put_bin(
        s,
        "raw/sda/ata-smart-data.bin",
        &smart_data(&smart_example()),
    );
    put_bin(
        s,
        "raw/sda/ata-smart-thresholds.bin",
        &smart_thresholds(&[(1, 6), (5, 36)]),
    );

    put(s, "block/sdb/size", "60000000");
    put(s, "block/sdb/removable", "1");
    let mut garbled = smart_data(&smart_example());
    garbled[7] ^= 0xFF;
    put_bin(s, "raw/sdb/ata-smart-data.bin", &garbled);

    let vols = json!([
        {"mount": "/", "name": "/dev/nvme0n1p2", "file_system": "ext4", "total": 972_000_000_000u64, "available": 600_000_000_000u64, "used": 372_000_000_000u64, "kind": "ssd", "removable": false, "read_only": false},
        {"mount": "/boot/efi", "name": "/dev/nvme0n1p1", "file_system": "vfat", "total": 272_000_000u64, "available": 200_000_000u64, "used": 72_000_000u64, "kind": "ssd", "removable": false, "read_only": false},
        {"mount": "/media/stick", "name": "/dev/sdb", "file_system": "vfat", "total": 30_000_000_000u64, "available": 29_000_000_000u64, "used": 1_000_000_000u64, "kind": "hdd", "removable": true, "read_only": false}
    ]);
    put(s, "volumes.json", &vols.to_string());
    t
}

#[test]
fn udev_data_gives_partition_types_names_and_file_systems() {
    let t = fixture();
    let d = linux::devices(t.path());
    let n = &d[0];
    assert_eq!(n.partition_style, Avail::ok("gpt".to_string()));
    assert_eq!(n.sector_size, Avail::ok(512));
    let p = &n.partitions[0];
    assert_eq!(p.number, Avail::ok(1));
    assert_eq!(p.kind, Avail::ok("efi".to_string()));
    assert_eq!(p.label, Avail::ok("EFI system partition".to_string()));
    assert_eq!(p.file_system, Avail::ok("vfat".to_string()));
    assert_eq!(n.partitions[1].kind, Avail::ok("linux".to_string()));
    let s = &d[1];
    assert_eq!(s.partition_style, Avail::ok("mbr".to_string()));
    assert_eq!(s.partitions[0].kind, Avail::ok("ntfs-exfat".to_string()));
    assert_eq!(d[2].partition_style, Avail::ok("none".to_string()));
}

#[test]
fn nvme_health_comes_from_the_raw_log() {
    let t = fixture();
    let n = &linux::devices(t.path())[0];
    let h = &n.health;
    assert_eq!(h.power_on_hours, Avail::ok(5_678));
    assert_eq!(h.power_cycles, Avail::ok(1_234));
    assert_eq!(h.temperature_c, Avail::ok(37.9));
    assert_eq!(h.nvme.percentage_used, Avail::ok(3));
    assert_eq!(h.nvme.available_spare, Avail::ok(100));
    assert_eq!(h.nvme.available_spare_threshold, Avail::ok(10));
    assert_eq!(h.nvme.media_errors, Avail::ok(0));
    assert_eq!(h.nvme.data_written_bytes, Avail::ok(18_000_000 * 512_000));
    assert_eq!(h.nvme.critical_warning, Avail::ok(0));
    assert!(h
        .smart
        .reason()
        .unwrap()
        .contains("NVMe devices have no ATA SMART"));
    let j = serde_json::to_value(h).unwrap();
    assert_eq!(j["smart"]["code"], "not_ata");
    assert!(j.get("percentage").is_none() && j.get("score").is_none());
}

#[test]
fn ata_smart_comes_from_the_raw_pages() {
    let t = fixture();
    let d = linux::devices(t.path());
    let s = &d[1];
    let attrs = s.health.smart.value().unwrap();
    assert_eq!(attrs.len(), 7);
    assert_eq!(attrs[1].threshold, Avail::ok(36));
    assert_eq!(s.health.power_on_hours, Avail::ok(20_345));
    assert_eq!(s.health.temperature_c, Avail::ok(36.0));
    assert_eq!(
        s.health.nvme.percentage_used.reason(),
        Some("not an NVMe device")
    );

    let garbled = &d[2];
    let reason = garbled.health.smart.reason().unwrap();
    assert!(reason.contains("checksum"), "{reason}");
    assert!(garbled
        .health
        .power_on_hours
        .reason()
        .unwrap()
        .contains("checksum"));
}

#[test]
fn volumes_are_linked_to_partitions_and_whole_disks() {
    let t = fixture();
    let inv = inventory(Some(t.path()));
    assert_eq!(inv.volumes.len(), 3);
    let d = inv.devices.value().unwrap();
    let root = &d[0].partitions[1];
    assert_eq!(root.mount, Avail::ok("/".to_string()));
    assert_eq!(root.used, Avail::ok(372_000_000_000));
    assert_eq!(root.free, Avail::ok(600_000_000_000));
    assert_eq!(d[0].partitions[0].mount, Avail::ok("/boot/efi".to_string()));
    assert!(matches!(
        d[1].partitions[0].mount,
        Avail::Unavailable { .. }
    ));
    assert_eq!(d[2].mounts, vec!["/media/stick".to_string()]);
}

#[test]
fn history_appends_and_keeps_recent_entries() {
    let dir = tempfile::tempdir().unwrap();
    let t = fixture();
    let inv = inventory(Some(t.path()));
    let mut s = history::snapshot(&inv);
    assert_eq!(s.devices[0].key, "nvme0n1#FX-NVME-1");
    assert_eq!(s.devices[0].power_on_hours, Some(5_678));
    assert_eq!(s.devices[2].power_on_hours, None);
    for i in 0..600 {
        s.at = 1_000 + i;
        history::append(dir.path(), &s).unwrap();
    }
    let all: Vec<Snapshot> = history::read(dir.path()).unwrap();
    assert_eq!(all.len(), 600);
    assert_eq!(all[0].at, 1_000);
    assert_eq!(all[599].at, 1_599);
    fs::write(
        dir.path().join(history::FILE),
        format!("{}\nnot json\n", serde_json::to_string(&s).unwrap()),
    )
    .unwrap();
    assert_eq!(history::read(dir.path()).unwrap().len(), 1);
    assert!(history::read(&dir.path().join("missing"))
        .unwrap()
        .is_empty());
}

#[test]
fn reports_list_values_and_unavailable_reasons() {
    let t = fixture();
    let inv = inventory(Some(t.path()));
    let txt = report::render(&inv, Format::Text);
    assert!(txt.contains("Source: fixture: "));
    assert!(txt.contains("Example NVMe 1TB"));
    assert!(txt
        .lines()
        .any(|l| l.trim_start().starts_with("NVMe percentage used") && l.ends_with(" 3 %")));
    assert!(txt.contains("unavailable (not an NVMe device)"));
    assert!(txt.contains("Reallocated sectors count"));
    let html = report::render(&inv, Format::Html);
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<td>5678</td>"));
    assert!(!html.contains("<script"));
    let j: serde_json::Value = serde_json::from_str(&report::render(&inv, Format::Json)).unwrap();
    assert_eq!(
        j["devices"]["value"][0]["health"]["power_on_hours"]["value"],
        5678
    );
    assert_eq!(report::utc(0), "1970-01-01 00:00:00 UTC");
    assert_eq!(report::utc(1_796_817_600), "2026-12-09 12:00:00 UTC");
}

#[test]
fn service_dispatch_records_history_and_exports_reports() {
    let t = fixture();
    let data = tempfile::tempdir().unwrap();
    let args = json!({ "fixture": t.path() });
    let inv = service::dispatch(data.path(), "get_inventory", &args).unwrap();
    assert!(inv["source"].as_str().unwrap().starts_with("fixture: "));
    assert!(inv.get("history_error").is_none());
    service::dispatch(data.path(), "get_inventory", &args).unwrap();
    let h = service::dispatch(data.path(), "history", &json!({ "source": inv["source"] })).unwrap();
    assert_eq!(h.as_array().unwrap().len(), 2);
    let h = service::dispatch(
        data.path(),
        "history",
        &json!({ "source": "this computer" }),
    )
    .unwrap();
    assert_eq!(h.as_array().unwrap().len(), 0);

    let txt = service::dispatch(
        data.path(),
        "report",
        &json!({ "fixture": t.path(), "format": "html" }),
    )
    .unwrap();
    assert!(txt.as_str().unwrap().contains("<h1>OpenDisk report</h1>"));

    let out = data.path().join("r.json");
    let r = service::dispatch(
        data.path(),
        "export_report",
        &json!({ "fixture": t.path(), "path": out }),
    )
    .unwrap();
    assert!(r["bytes"].as_u64().unwrap() > 100);
    let j: serde_json::Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
    assert!(j["devices"]["value"].is_array());

    for (path, want) in [
        (data.path().join("r.exe"), "must end with .json"),
        (data.path().join("missing/r.json"), "does not exist"),
        ("/dev/sda.json".into(), "device path"),
        ("\\\\.\\PhysicalDrive0.json".into(), "device path"),
        (
            data.path().to_path_buf().join("sub.json"),
            "not a regular file",
        ),
    ] {
        if want == "not a regular file" {
            fs::create_dir_all(&path).unwrap();
        }
        let e = service::dispatch(
            data.path(),
            "export_report",
            &json!({ "fixture": t.path(), "path": path, "format": "json" }),
        )
        .unwrap_err();
        assert!(e.contains(want), "{path:?}: {e}");
    }
    assert!(service::dispatch(data.path(), "nope", &json!({}))
        .unwrap_err()
        .contains("unknown command"));
    assert!(
        service::dispatch(data.path(), "report", &json!({ "format": "pdf" }))
            .unwrap_err()
            .contains("unknown report format")
    );
}

#[test]
fn reports_use_the_stored_history() {
    let t = fixture();
    let data = tempfile::tempdir().unwrap();
    let args = json!({ "fixture": t.path(), "format": "text" });
    let inv = service::dispatch(data.path(), "get_inventory", &args).unwrap();
    assert_eq!(inv["history_skipped"], 0);
    let sda = |v: &serde_json::Value| v["devices"]["value"][1]["assessment"].clone();
    assert_eq!(sda(&inv)["findings"][0]["trend"], "no_history");
    let file = data.path().join(history::FILE);
    let line = fs::read_to_string(&file).unwrap();
    assert!(line.contains("\"reallocated_sectors\":8"), "{line}");
    let mut old: Snapshot = serde_json::from_str(&line).unwrap();
    old.at -= 3 * 86_400;
    old.devices[1].reallocated_sectors = Some(3);
    fs::write(
        &file,
        format!("{}\nbroken\n", serde_json::to_string(&old).unwrap()),
    )
    .unwrap();
    let txt = service::dispatch(data.path(), "report", &args).unwrap();
    assert!(txt.as_str().unwrap().contains("increasing: 3 on "), "{txt}");
    let inv = service::dispatch(data.path(), "get_inventory", &args).unwrap();
    assert_eq!(sda(&inv)["findings"][0]["rule"], "reallocated_rising");
    assert_eq!(inv["history_skipped"], 1);
}

#[test]
fn history_failure_does_not_hide_the_inventory() {
    let t = fixture();
    let file = tempfile::NamedTempFile::new().unwrap();
    let inv = service::dispatch(
        file.path(),
        "get_inventory",
        &json!({ "fixture": t.path() }),
    )
    .unwrap();
    assert!(inv["devices"]["value"].is_array());
    assert!(inv["history_error"].as_str().unwrap().contains("cannot"));
}
