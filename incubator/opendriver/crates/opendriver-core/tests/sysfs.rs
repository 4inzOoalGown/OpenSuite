#![cfg(unix)]
use opendriver_core::linux::{self, Roots};
use opendriver_core::model::{Flag, Status};
use opendriver_core::text::Lang;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

fn w(p: &Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}

fn dev(
    sys: &Path,
    bus: &str,
    name: &str,
    real: &str,
    files: &[(&str, &str)],
    driver: Option<&str>,
) {
    let d = sys.join("devices").join(real);
    fs::create_dir_all(&d).unwrap();
    for (k, v) in files {
        w(&d.join(k), &format!("{v}\n"));
    }
    let link = sys.join("bus").join(bus).join("devices").join(name);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&d, &link).unwrap();
    if let Some(drv) = driver {
        let dd = sys.join("bus").join(bus).join("drivers").join(drv);
        fs::create_dir_all(&dd).unwrap();
        symlink(&dd, d.join("driver")).unwrap();
    }
}

fn tree() -> (tempfile::TempDir, Roots) {
    let t = tempfile::tempdir().unwrap();
    let sys = t.path().join("sys");
    dev(
        &sys,
        "pci",
        "0000:00:02.0",
        "pci0000:00/0000:00:02.0",
        &[
            ("vendor", "0x8086"),
            ("device", "0x46a6"),
            ("class", "0x030000"),
            (
                "modalias",
                "pci:v00008086d000046A6sv00001028sd00000B45bc03sc00i00",
            ),
        ],
        Some("i915"),
    );
    dev(
        &sys,
        "pci",
        "0000:00:14.3",
        "pci0000:00/0000:00:14.3",
        &[
            ("vendor", "0x8086"),
            ("device", "0x51f0"),
            ("class", "0x028000"),
            (
                "modalias",
                "pci:v00008086d000051F0sv00008086sd00000094bc02sc80i00",
            ),
        ],
        Some("iwlwifi"),
    );
    dev(
        &sys,
        "pci",
        "0000:00:1f.4",
        "pci0000:00/0000:00:1f.4",
        &[
            ("vendor", "0x8086"),
            ("device", "0x51a3"),
            ("class", "0x0c0500"),
            (
                "modalias",
                "pci:v00008086d000051A3sv00001028sd00000B45bc0Csc05i00",
            ),
        ],
        None,
    );
    dev(
        &sys,
        "pci",
        "0000:01:00.0",
        "pci0000:00/0000:01:00.0",
        &[
            ("vendor", "0x10de"),
            ("device", "0x25a2"),
            ("class", "0x030200"),
            (
                "modalias",
                "pci:v000010DEd000025A2sv00001028sd00000B45bc03sc02i00",
            ),
        ],
        Some("nvidia"),
    );
    dev(
        &sys,
        "usb",
        "1-3",
        "pci0000:00/0000:00:14.0/usb1/1-3",
        &[
            ("idVendor", "1a86"),
            ("idProduct", "7523"),
            ("bDeviceClass", "ff"),
            ("product", "USB Serial"),
            ("manufacturer", "Fixture"),
        ],
        Some("usb"),
    );
    dev(
        &sys,
        "usb",
        "1-3:1.0",
        "pci0000:00/0000:00:14.0/usb1/1-3/1-3:1.0",
        &[
            ("bInterfaceClass", "ff"),
            (
                "modalias",
                "usb:v1A86p7523d0264dcFFdsc00dp00icFFisc01ip02in00",
            ),
        ],
        Some("ch341"),
    );
    dev(
        &sys,
        "virtio",
        "virtio0",
        "pci0000:00/0000:00:03.0/virtio0",
        &[
            ("device", "0x0001"),
            ("modalias", "virtio:d00000001v00001AF4"),
        ],
        Some("virtio_net"),
    );
    dev(
        &sys,
        "acpi",
        "PNP0C0A:00",
        "LNXSYSTM:00/PNP0C0A:00",
        &[("path", "\\_SB_.BAT0"), ("modalias", "acpi:PNP0C0A:")],
        None,
    );
    dev(&sys, "cpu", "cpu0", "system/cpu/cpu0", &[], None);
    let m = sys.join("bus/pci/drivers/i915");
    fs::create_dir_all(sys.join("module/i915")).unwrap();
    symlink(sys.join("module/i915"), m.join("module")).unwrap();
    fs::create_dir_all(sys.join("module/nvidia")).unwrap();
    symlink(
        sys.join("module/nvidia"),
        sys.join("bus/pci/drivers/nvidia/module"),
    )
    .unwrap();
    w(&sys.join("module/nvidia/version"), "550.54.14\n");
    w(&sys.join("module/nvidia/taint"), "POE\n");
    fs::create_dir_all(sys.join("module/ch341")).unwrap();
    symlink(
        sys.join("module/ch341"),
        sys.join("bus/usb/drivers/ch341/module"),
    )
    .unwrap();
    fs::create_dir_all(sys.join("module/virtio_net")).unwrap();
    symlink(
        sys.join("module/virtio_net"),
        sys.join("bus/virtio/drivers/virtio_net/module"),
    )
    .unwrap();
    w(
        &sys.join("module/virtio_net/srcversion"),
        "ABCDEF0123456789\n",
    );
    let proc = t.path().join("modules");
    w(&proc, "nvidia 56823808 1 nvidia_modeset, Live 0x0000000000000000 (POE)\ni915 4136960 3 - Live 0x0000000000000000\nch341 24576 0 - Live 0x0000000000000000\nvirtio_net 69632 0 - Live 0x0000000000000000\nnvidia_modeset 1310720 0 - Live 0x0000000000000000 (POE)\n");
    let ids = t.path().join("ids");
    w(&ids.join("pci.ids"), "# fixture\n8086  Intel Corporation\n\t46a6  Alder Lake-P GT2 [Iris Xe Graphics]\n\t\t1028 0b45  subsystem\n\t51f0  Alder Lake-P PCH CNVi WiFi\n10de  NVIDIA Corporation\nC 00  Unclassified device\n\t00  Non-VGA unclassified device\n");
    let roots = Roots {
        sys,
        proc_modules: proc,
        ids_dirs: vec![ids],
    };
    (t, roots)
}

#[test]
fn devices_drivers_and_modules_from_a_fixture_sysfs() {
    let (_t, r) = tree();
    let s = linux::scan(&r, Lang::En);
    assert!(s.errors.is_empty(), "{:?}", s.errors);
    let get = |id: &str| {
        s.devices
            .iter()
            .find(|d| d.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    assert!(!s.devices.iter().any(|d| d.bus.as_deref() == Some("cpu")));
    let gpu = get("pci/0000:00:02.0");
    assert_eq!(
        gpu.name,
        "Intel Corporation Alder Lake-P GT2 [Iris Xe Graphics]"
    );
    assert_eq!(gpu.class.as_deref(), Some("VGA compatible controller"));
    assert_eq!(
        (gpu.driver.as_deref(), gpu.module.as_deref(), gpu.builtin),
        (Some("i915"), Some("i915"), Some(false))
    );
    assert_eq!(gpu.status, Some(Status::Ok));
    assert_eq!(gpu.hardware_ids, ["PCI 8086:46a6"]);
    assert!(gpu
        .modalias
        .as_deref()
        .unwrap()
        .starts_with("pci:v00008086d000046A6"));
    let wifi = get("pci/0000:00:14.3");
    assert_eq!(wifi.driver.as_deref(), Some("iwlwifi"));
    assert_eq!(wifi.builtin, Some(true));
    let smbus = get("pci/0000:00:1f.4");
    assert_eq!(smbus.status, Some(Status::NoDriver));
    assert_eq!(smbus.flags, [Flag::NoDriver]);
    assert_eq!(smbus.name, "Intel Corporation device 51a3");
    let nv = get("pci/0000:01:00.0");
    assert_eq!(nv.name, "NVIDIA Corporation device 25a2");
    assert_eq!(nv.version.as_deref(), Some("550.54.14"));
    assert_eq!(nv.taint.as_deref(), Some("POE"));
    assert_eq!(nv.flags, [Flag::Unsigned, Flag::Tainted]);
    assert_eq!(nv.signed, Some(false));
    let serial = get("usb/1-3:1.0");
    assert_eq!(serial.name, "USB Serial (interface 1.0)");
    assert_eq!(serial.class.as_deref(), Some("Vendor specific"));
    assert_eq!(serial.module.as_deref(), Some("ch341"));
    assert_eq!(get("usb/1-3").name, "Fixture USB Serial");
    assert_eq!(get("virtio/virtio0").name, "Virtio network card");
    let bat = get("acpi/PNP0C0A:00");
    assert_eq!(bat.name, "PNP0C0A:00 (\\_SB_.BAT0)");
    assert_eq!(bat.status, Some(Status::NoDriver));
    assert!(
        bat.flags.is_empty(),
        "ACPI nodes without a driver are not flagged"
    );

    assert_eq!(s.modules.len(), 5);
    let m = s.modules.iter().find(|m| m.name == "nvidia").unwrap();
    assert_eq!(
        (m.size, m.refcount, m.devices),
        (Some(56_823_808), Some(1), 1)
    );
    assert_eq!(m.used_by, ["nvidia_modeset"]);
    assert_eq!(m.taint_meaning.len(), 3);
    assert!(m.taint_meaning[2].starts_with("E: unsigned module"));
    let v = s.modules.iter().find(|m| m.name == "virtio_net").unwrap();
    assert_eq!(v.srcversion.as_deref(), Some("ABCDEF0123456789"));
    assert_eq!(v.devices, 1);
}

#[test]
fn missing_proc_modules_is_reported_not_invented() {
    let (_t, mut r) = tree();
    r.proc_modules = r.sys.join("nope");
    let inv = opendriver_core::from_linux(&r, Lang::De, Some("fixture".into()));
    assert_eq!(inv.modules.len(), 0);
    assert!(inv.errors[0].contains("nope"));
    assert_eq!(inv.origin, opendriver_core::model::Origin::Fixture);
    assert!(inv.read_only.starts_with("Nur-Lese-Inventar"));
}

#[test]
fn usb_serial_numbers_are_only_kept_as_a_hash() {
    let (_t, r) = tree();
    let port = r.sys.join("devices/pci0000:00/0000:00:14.0/usb1/1-3");
    let track = |id: &str| {
        let inv = opendriver_core::from_linux(&r, Lang::En, Some("fixture".into()));
        let json = serde_json::to_string(&inv).unwrap();
        assert!(!json.contains("AB12CD34"), "{json}");
        inv.devices.into_iter().find(|d| d.id == id).unwrap().track
    };
    assert_eq!(track("usb/1-3").serial, None);
    w(&port.join("serial"), "0000000000\n");
    assert_eq!(track("usb/1-3").serial, None, "filler is no serial number");
    w(&port.join("serial"), "AB12CD34\n");
    let (d, i) = (track("usb/1-3"), track("usb/1-3:1.0"));
    assert_eq!(d.hw.as_deref(), Some("usb 1a86:7523"));
    assert_eq!(i.hw.as_deref(), Some("usb 1a86:7523 1.0"));
    assert!(d.serial.is_some() && d.serial == i.serial);
    assert_eq!(
        track("pci/0000:00:02.0").hw.as_deref(),
        Some("pci 8086:46a6")
    );
}
