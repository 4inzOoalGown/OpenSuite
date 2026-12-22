use opendisk_core::{inventory, linux, Avail};
use std::fs;
use std::path::Path;

fn put(root: &Path, rel: &str, v: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, format!("{v}\n")).unwrap();
}

fn fixture() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let s = t.path();
    put(s, "block/nvme0n1/size", "1000215216");
    put(s, "block/nvme0n1/queue/rotational", "0");
    put(s, "block/nvme0n1/removable", "0");
    put(s, "block/nvme0n1/ro", "0");
    put(s, "block/nvme0n1/device/model", "Example NVMe 512GB");
    put(s, "block/nvme0n1/device/serial", "FIXTURE-0001");
    put(s, "block/nvme0n1/device/firmware_rev", "1.0.0");
    put(
        s,
        "block/nvme0n1/device/nvme0/hwmon/hwmon3/temp1_input",
        "38850",
    );
    put(s, "block/nvme0n1/nvme0n1p1/partition", "1");
    put(s, "block/nvme0n1/nvme0n1p1/start", "2048");
    put(s, "block/nvme0n1/nvme0n1p1/size", "1048576");
    put(s, "block/nvme0n1/nvme0n1p2/partition", "2");
    put(s, "block/nvme0n1/nvme0n1p2/start", "1050624");
    put(s, "block/nvme0n1/nvme0n1p2/size", "999162511");
    put(s, "block/sda/size", "7814037168");
    put(s, "block/sda/queue/rotational", "1");
    put(s, "block/sda/removable", "0");
    put(s, "block/sda/device/vendor", "ATA");
    put(s, "block/sda/device/rev", "SC61");
    put(s, "block/loop0/size", "2048");
    put(s, "block/sdb/size", "0");
    t
}

#[test]
fn reads_physical_disks_from_sysfs() {
    let t = fixture();
    let d = linux::devices(t.path());
    let names: Vec<&str> = d.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["nvme0n1", "sda"]);

    let n = &d[0];
    assert_eq!(n.size, 1000215216 * 512);
    assert_eq!(n.model, Avail::ok("Example NVMe 512GB".to_string()));
    assert_eq!(n.serial.value().map(String::as_str), Some("FIXTURE-0001"));
    assert_eq!(n.transport.value().map(String::as_str), Some("nvme"));
    assert_eq!(n.rotational, Avail::ok(false));
    assert_eq!(n.health.temperature_c, Avail::ok(38.85));
    assert_eq!(n.partitions.len(), 2);
    assert_eq!(n.partitions[0].start, 2048 * 512);
    assert_eq!(n.partitions[1].name, "nvme0n1p2");

    let s = &d[1];
    assert_eq!(s.rotational, Avail::ok(true));
    assert_eq!(s.firmware.value().map(String::as_str), Some("SC61"));
    assert!(matches!(s.model, Avail::Unavailable { .. }));
    assert!(matches!(s.health.temperature_c, Avail::Unavailable { .. }));
    assert!(s.partitions.is_empty());
}

#[test]
fn health_is_never_invented() {
    let t = fixture();
    for d in linux::devices(t.path()) {
        for reason in [
            d.health.power_on_hours.reason(),
            d.health.nvme.percentage_used.reason(),
            d.health.smart.reason(),
        ] {
            let reason = reason.expect("health must be unavailable without device data");
            assert!(
                reason.contains("root")
                    || reason.contains("not an NVMe")
                    || reason.contains("no ATA SMART"),
                "{reason}"
            );
        }
    }
    let json = serde_json::to_value(linux::devices(t.path())).unwrap();
    assert_eq!(json[0]["health"]["power_on_hours"]["state"], "unavailable");
    assert_eq!(json[0]["health"]["temperature_c"]["state"], "available");
    assert_eq!(json[0]["health"]["temperature_c"]["value"], 38.85);
}

#[cfg(unix)]
#[test]
fn transport_comes_from_the_device_link() {
    let t = fixture();
    let s = t.path();
    put(
        s,
        "devices/pci0000:00/usb2/2-1/host6/target6:0:0/6:0:0:0/model",
        "x",
    );
    put(s, "block/sdc/size", "60000000");
    std::os::unix::fs::symlink(
        s.join("devices/pci0000:00/usb2/2-1/host6/target6:0:0/6:0:0:0"),
        s.join("block/sdc/device"),
    )
    .unwrap();
    let d = linux::devices(s);
    let c = d.iter().find(|x| x.name == "sdc").unwrap();
    assert_eq!(c.transport.value().map(String::as_str), Some("usb"));
}

#[test]
fn fixture_inventory_is_labelled_and_lists_no_host_volumes() {
    let t = fixture();
    let inv = inventory(Some(t.path()));
    assert!(inv.source.starts_with("fixture: "));
    assert!(inv.fixture);
    assert!(inv.volumes.is_empty());
    assert_eq!(inv.devices.value().unwrap().len(), 2);
}

#[test]
fn missing_sysfs_gives_an_empty_list() {
    let t = tempfile::tempdir().unwrap();
    assert!(linux::devices(t.path()).is_empty());
}
