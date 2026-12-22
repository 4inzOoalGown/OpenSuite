use opendriver_core::computer::{
    self, binary_size, collect, disk_size, windows_facts, Computer, Missing, WmiComputer, QUERIES,
};
use opendriver_core::model::Origin;
use opendriver_core::text::Lang;
use opendriver_core::{Mode, EXAMPLE_FIXTURE};
use serde_json::{json, Value};

fn value<'a>(c: &'a Computer, section: &str, label: &str) -> &'a str {
    let s = c.sections.iter().find(|s| s.id == section).unwrap();
    let r = s
        .rows
        .iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("{section}/{label}: {:?}", s.rows));
    r.value.as_deref().or(r.missing.as_deref()).unwrap()
}

#[test]
fn windows_example_is_parsed_and_labelled_as_fixture() {
    let c = collect(&Mode::Example, Lang::En).unwrap();
    assert_eq!(c.origin, Origin::Fixture);
    let v = |s, l| value(&c, s, l);
    assert_eq!(v("system", "Manufacturer"), "Example Computers Inc.");
    assert_eq!(v("system", "Model"), "ExampleBook 15 7530");
    assert_eq!(
        v("system", "Mainboard"),
        "Example Computers Inc. 0EX4MP A00"
    );
    assert_eq!(
        v("firmware", "BIOS/UEFI version"),
        "Example Computers Inc. 1.21.0"
    );
    assert_eq!(v("firmware", "BIOS/UEFI date"), "14/09/2023");
    assert_eq!(v("os", "Edition"), "Microsoft Windows 11 Pro");
    assert_eq!(v("os", "Version"), "10.0.22621");
    assert_eq!(v("os", "Build"), "22621");
    assert_eq!(
        v("cpu", "Processor"),
        "Example Core i7 processor · 14 cores · 20 threads"
    );
    assert_eq!(v("memory", "Installed"), "16 GiB");
    assert_eq!(v("memory", "DIMM A (BANK 0)"), "8 GiB · DDR5 · 4400 MT/s");
    assert_eq!(v("memory", "DIMM B"), "8 GiB · DDR5 · 4800 MT/s");
    assert_eq!(
        v("graphics", "Example Iris Xe Graphics"),
        "Driver 31.0.101.4502 · 08/06/2023"
    );
    assert_eq!(
        v("graphics", "Example GeForce RTX Laptop GPU"),
        "Driver 31.0.15.3640 · date not reported"
    );
    assert_eq!(v("disks", "EXAMPLE SSD 1TB"), "1.02 TB · SSD (NVMe)");
    assert_eq!(v("disks", "Example USB Stick"), "62.1 GB · USB");
    let net = c.sections.iter().find(|s| s.id == "network").unwrap();
    assert_eq!(net.rows.len(), 2, "only physical adapters");
    assert!(c.text.contains("FIXTURE: synthetic Windows 11 WMI rows"));
    assert!(c.text.contains("  Model: ExampleBook 15 7530\n"));
    assert!(c.text.trim_end().ends_with(&c.left_out));

    let de = collect(&Mode::Example, Lang::De).unwrap();
    assert_eq!(value(&de, "firmware", "BIOS/UEFI-Datum"), "14.09.2023");
    assert!(de
        .text
        .contains("Für diese Übersicht nicht gelesen: Seriennummern"));
    assert!(!de.text.contains('ß'));
}

#[test]
fn placeholders_failures_and_old_fixtures_are_shown_as_not_available() {
    let c: WmiComputer = serde_json::from_value(json!({
        "system": [{ "Manufacturer": "To Be Filled By O.E.M.", "Model": "System Product Name\u{7}" }],
        "disks": [{ "Model": "Example HDD", "Size": 2000398934016u64, "InterfaceType": "IDE" }],
        "errors": ["Win32_BIOS: access denied"],
    }))
    .unwrap();
    let f = windows_facts(&c);
    assert_eq!(f.manufacturer, Err(Missing::NotReported));
    assert_eq!(f.model, Err(Missing::NotReported));
    assert_eq!(f.firmware, Err(Missing::Failed));
    assert_eq!(f.memory, Err(Missing::NotReported));
    let disk = &f.disks.unwrap()[0];
    assert_eq!(disk.kind.as_deref(), Some("IDE"));
    assert_eq!(disk_size(disk.size.unwrap()), "2 TB");
    let c: WmiComputer = serde_json::from_value(json!({
        "errors": [format!("{}: x", computer::CONNECTION_FAILED)],
    }))
    .unwrap();
    assert_eq!(windows_facts(&c).os, Err(Missing::Failed));

    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("old.json");
    std::fs::write(&p, r#"{"description":"old","entities":[],"drivers":[]}"#).unwrap();
    let c = collect(&Mode::Fixture(p.clone()), Lang::En).unwrap();
    assert_eq!(
        c.notice.as_deref(),
        Some("This fixture file has no data for this page.")
    );
    assert_eq!(
        value(&c, "memory", "Memory modules"),
        "not available: not reported by the source"
    );
    std::fs::write(&p, "{").unwrap();
    assert!(collect(&Mode::Fixture(p), Lang::En)
        .unwrap_err()
        .starts_with("invalid fixture"));
}

#[test]
fn sizes() {
    assert_eq!(binary_size(17_179_869_184), "16 GiB");
    assert_eq!(binary_size(512 << 20), "512 MiB");
    assert_eq!(disk_size(999_999_999_999), "1 TB");
    assert_eq!(disk_size(512_110_190_592), "512.1 GB");
}

#[test]
fn queries_never_ask_for_identifying_values() {
    for q in QUERIES {
        assert!(q.starts_with("SELECT ") && !q.contains('*'), "{q}");
        let q = q.to_lowercase();
        for w in [
            "serial",
            "uuid",
            "asset",
            "identifyingnumber",
            "macaddress",
            "ipaddress",
            "username",
            "csname",
            "systemname",
            "registered",
            "owner",
            "domain",
            "processorid",
            "guid",
            "uniqueid",
            "netconnectionid",
        ] {
            assert!(!q.contains(w), "{q} asks for {w}");
        }
    }
    let src = include_str!("../src/computer.rs");
    for w in [
        "_serial",
        "_uuid",
        "asset_tag",
        "hostname",
        "\"address\"",
        "machine-id",
        "\"serial\"",
    ] {
        assert!(!src.contains(w), "{w}");
    }
}

#[test]
fn identifying_values_in_the_source_do_not_reach_the_text() {
    let mut j: Value = serde_json::from_str(EXAMPLE_FIXTURE).unwrap();
    for rows in j["computer"].as_object_mut().unwrap().values_mut() {
        for r in rows.as_array_mut().unwrap() {
            r["SerialNumber"] = json!("SECRET-1");
            r["MACAddress"] = json!("02:00:5E:SECRET");
            r["UserName"] = json!("SECRET-user");
            r["CSName"] = json!("SECRET-host");
        }
    }
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("f.json");
    std::fs::write(&p, j.to_string()).unwrap();
    let c = collect(&Mode::Fixture(p), Lang::En).unwrap();
    assert!(c.text.contains("ExampleBook"));
    assert!(!serde_json::to_string(&c).unwrap().contains("SECRET"));
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use opendriver_core::computer::{from_linux, LinuxRoots};
    use opendriver_core::linux::Roots;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    fn w(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    fn pci(sys: &Path, slot: &str, files: &[(&str, &str)], driver: Option<&str>) {
        let d = sys.join("devices/pci0000:00").join(slot);
        for (k, v) in files {
            w(&d.join(k), v);
        }
        let l = sys.join("bus/pci/devices").join(slot);
        fs::create_dir_all(l.parent().unwrap()).unwrap();
        symlink(&d, l).unwrap();
        if let Some(n) = driver {
            let dd = sys.join("bus/pci/drivers").join(n);
            fs::create_dir_all(&dd).unwrap();
            symlink(dd, d.join("driver")).unwrap();
        }
    }

    fn tree(root: &Path) -> LinuxRoots {
        let sys = root.join("sys");
        let dmi = sys.join("class/dmi/id");
        for (k, v) in [
            ("sys_vendor", "Example Computers Inc.\n"),
            ("product_name", "ExampleBook 14\n"),
            ("product_version", "Default string\n"),
            ("board_vendor", "Example Computers Inc.\n"),
            ("board_name", "EB14\n"),
            ("bios_vendor", "Example BIOS Ltd.\n"),
            ("bios_version", "N2IET99W (1.77)\n"),
            ("bios_date", "03/21/2024\n"),
            ("product_serial", "SECRET-SERIAL\n"),
            ("product_uuid", "SECRET-UUID\n"),
            ("chassis_asset_tag", "SECRET-TAG\n"),
        ] {
            w(&dmi.join(k), v);
        }
        w(&sys.join("firmware/dmi/tables/DMI"), "SECRET-DMI");
        fs::create_dir_all(sys.join("firmware/efi")).unwrap();
        pci(
            &sys,
            "0000:00:02.0",
            &[
                ("vendor", "0x8086"),
                ("device", "0x46a6"),
                ("class", "0x030000"),
            ],
            Some("i915"),
        );
        pci(
            &sys,
            "0000:00:14.3",
            &[
                ("vendor", "0x8086"),
                ("device", "0x51f0"),
                ("class", "0x028000"),
            ],
            Some("iwlwifi"),
        );
        pci(
            &sys,
            "0000:00:1f.6",
            &[
                ("vendor", "0x8086"),
                ("device", "0x1a1e"),
                ("class", "0x020000"),
            ],
            None,
        );
        let net = sys.join("class/net/wlxSECRETMAC");
        w(&net.join("address"), "02:00:5e:SECRET");
        fs::create_dir_all(net.join("wireless")).unwrap();
        symlink(
            sys.join("devices/pci0000:00/0000:00:14.3"),
            net.join("device"),
        )
        .unwrap();
        fs::create_dir_all(sys.join("class/net/lo")).unwrap();
        for (name, model, sectors, rot) in [
            ("nvme0n1", "Example NVMe 512GB", "1000215216", "0"),
            ("sda", "Example Disk", "3907029168", "1"),
            ("sdb", "Empty reader", "0", "1"),
        ] {
            let b = sys.join("block").join(name);
            w(&b.join("device/model"), model);
            w(&b.join("device/serial"), "SECRET-DISK");
            w(&b.join("size"), sectors);
            w(&b.join("queue/rotational"), rot);
        }
        w(&sys.join("block/sda/device/vendor"), "ATA     ");
        w(&sys.join("block/loop0/size"), "2048");
        w(
            &root.join("etc/os-release"),
            "NAME=\"Example Linux\"\nPRETTY_NAME=\"Example Linux 24.04 LTS\"\n",
        );
        w(&root.join("etc/hostname"), "SECRET-HOST\n");
        w(
            &root.join("proc/sys/kernel/osrelease"),
            "6.8.0-45-generic\n",
        );
        w(&root.join("proc/sys/kernel/arch"), "x86_64\n");
        w(&root.join("proc/meminfo"), "MemTotal:       16303428 kB\n");
        let cpu = |p: u32, c: u32| {
            format!("processor\t: {p}\nmodel name\t: Example CPU  @ 2.10GHz\nphysical id\t: 0\ncore id\t\t: {c}\n\n")
        };
        w(
            &root.join("proc/cpuinfo"),
            &[cpu(0, 0), cpu(1, 0), cpu(2, 1), cpu(3, 1)].concat(),
        );
        w(&root.join("modules"), "");
        let ids = root.join("ids");
        w(
            &ids.join("pci.ids"),
            "8086  Intel Corporation\n\t46a6  Example GT2\n\t51f0  Example WiFi\n",
        );
        LinuxRoots {
            scan: Roots {
                sys,
                proc_modules: root.join("modules"),
                ids_dirs: vec![ids],
            },
            root: root.into(),
        }
    }

    #[test]
    fn overview_from_a_synthetic_tree() {
        let d = tempfile::tempdir().unwrap();
        let r = tree(d.path());
        let c = from_linux(&r, Lang::En, Some("tree".into()));
        let v = |s, l| value(&c, s, l);
        assert_eq!(v("system", "Model"), "ExampleBook 14");
        assert_eq!(v("system", "Mainboard"), "Example Computers Inc. EB14");
        assert_eq!(
            v("firmware", "BIOS/UEFI version"),
            "Example BIOS Ltd. N2IET99W (1.77)"
        );
        assert_eq!(v("firmware", "BIOS/UEFI date"), "21/03/2024");
        assert_eq!(v("firmware", "Started with"), "UEFI");
        assert_eq!(v("os", "Distribution"), "Example Linux 24.04 LTS");
        assert_eq!(v("os", "Kernel"), "6.8.0-45-generic");
        assert_eq!(
            v("cpu", "Processor"),
            "Example CPU @ 2.10GHz · 2 cores · 4 threads"
        );
        assert_eq!(v("memory", "Usable by the system"), "15.5 GiB");
        assert_eq!(
            v("memory", "Memory modules"),
            "not available: only root can read this"
        );
        assert_eq!(
            v("graphics", "Intel Corporation Example GT2"),
            "Driver i915 kernel 6.8.0-45-generic · date not reported"
        );
        assert_eq!(v("disks", "Example NVMe 512GB"), "512.1 GB · SSD (NVMe)");
        assert_eq!(v("disks", "Example Disk"), "2 TB · HDD");
        assert!(!c.text.contains("Empty reader"));
        assert_eq!(
            v("network", "Intel Corporation Example WiFi"),
            "Wi-Fi (iwlwifi)"
        );
        assert!(c.text.contains("  Intel Corporation device 1a1e\n"));
        let all = serde_json::to_string(&c).unwrap();
        assert!(!all.contains("SECRET"), "{all}");
    }

    #[test]
    fn an_empty_tree_gives_reasons_and_no_real_data() {
        let d = tempfile::tempdir().unwrap();
        let r = LinuxRoots {
            scan: Roots {
                sys: d.path().join("sys"),
                proc_modules: d.path().join("modules"),
                ids_dirs: vec![],
            },
            root: d.path().into(),
        };
        let c = from_linux(&r, Lang::De, Some("leer".into()));
        for s in &c.sections {
            for r in &s.rows {
                assert_eq!(
                    r.missing.as_deref(),
                    Some("nicht verfügbar: von der Quelle nicht gemeldet"),
                    "{}/{}",
                    s.id,
                    r.label
                );
            }
        }
    }

    #[test]
    fn garbage_files_do_not_panic() {
        let d = tempfile::tempdir().unwrap();
        let r = tree(d.path());
        for f in [
            "proc/cpuinfo",
            "proc/meminfo",
            "etc/os-release",
            "sys/class/dmi/id/bios_date",
            "sys/block/sda/size",
        ] {
            fs::write(
                d.path().join(f),
                [
                    0xff, 0x00, b':', b'=', b'/', b'9', b'9', b'9', 0xc3, 0x28, b'\n',
                ]
                .repeat(50),
            )
            .unwrap();
        }
        let c = from_linux(&r, Lang::En, Some("x".into()));
        assert_eq!(
            value(&c, "firmware", "BIOS/UEFI date"),
            "not available: not reported by the source"
        );
    }
}

#[cfg(windows)]
#[test]
fn live_wmi_computer() {
    let c = collect(&Mode::Live, Lang::En).unwrap();
    assert!(c.errors.is_empty(), "{:?}", c.errors);
    assert!(value(&c, "os", "Edition").contains("Windows"));
    assert!(value(&c, "memory", "Usable by the system").ends_with("GiB"));
}
