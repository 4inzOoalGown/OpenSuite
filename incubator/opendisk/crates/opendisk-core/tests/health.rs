use opendisk_core::report::{self, Format};
use opendisk_core::storage_wmi::{self, Query, Snapshot};
use opendisk_core::{inventory, linux, parse, smartctl, Avail, Device};
use std::path::{Path, PathBuf};

fn fixture_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn read_fixture(name: &str) -> Vec<u8> {
    assert!(name.starts_with("fixture-"), "{name}");
    std::fs::read(fixture_file(name)).unwrap()
}

fn put(root: &Path, rel: &str, v: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, format!("{v}\n")).unwrap();
}

fn copy(root: &Path, rel: &str, fixture: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, read_fixture(fixture)).unwrap();
}

fn val<T: Clone>(a: &Avail<T>) -> T {
    a.value()
        .cloned()
        .unwrap_or_else(|| panic!("unavailable: {:?}", a.reason()))
}

#[test]
fn smartctl_ata_fixture_is_parsed() {
    let r = smartctl::parse(&read_fixture("fixture-smartctl-ata-synthetic.json")).unwrap();
    assert_eq!(r.version.as_deref(), Some("7.4"));
    assert_eq!(r.protocol.as_deref(), Some("ATA"));
    assert_eq!(r.model.as_deref(), Some("Fixture SATA SSD 500GB"));
    assert_eq!(r.capacity, Some(500_107_862_016));
    assert_eq!(r.passed, Some(true));
    assert_eq!(r.power_on_hours, Some(12_034));
    assert_eq!(r.power_cycles, Some(815));
    assert_eq!(r.temperature_c, Some(33.0));
    assert_eq!(r.ata_logged_errors, Some(3));
    let a = r.ata.as_ref().unwrap();
    assert_eq!(a.len(), 7);
    assert_eq!(a[0].id, 5);
    assert_eq!(a[0].name, "Reallocated sectors count");
    assert!(a[0].prefailure);
    assert_eq!(a[0].threshold, Avail::ok(10));
    assert_eq!(a[0].raw, 2);
    assert_eq!(a[5].raw, 41_236_758_912);
    assert_eq!(a[6].name, "Fixture Vendor Attribute");
    assert!(r.nvme.is_none() && r.scsi.is_none());
    assert_eq!(r.summary(), "smartctl 7.4 · ATA");
}

#[test]
fn smartctl_nvme_fixture_is_parsed() {
    let r = smartctl::parse(&read_fixture("fixture-smartctl-nvme-synthetic.json")).unwrap();
    assert_eq!(r.passed, Some(false));
    let n = r.nvme.unwrap();
    assert_eq!(n.critical_warning, Some(4));
    assert_eq!(n.percentage_used, Some(23));
    assert_eq!(n.available_spare, Some(96));
    assert_eq!(n.data_read_bytes, Some(56_123_456 * 512_000));
    assert_eq!(n.data_written_bytes, Some(43_987_654 * 512_000));
    assert_eq!(n.power_on_hours, Some(18_766));
    assert_eq!(n.media_errors, Some(3));
    assert_eq!(n.error_log_entries, Some(118));
    assert_eq!(n.warning_temp_minutes, Some(12));
    assert_eq!(n.critical_temp_minutes, Some(1));
    assert_eq!(n.sensors, vec![47.0, 55.0]);
}

#[test]
fn smartctl_scsi_fixture_gives_error_counters() {
    let r = smartctl::parse(&read_fixture("fixture-smartctl-scsi-synthetic.json")).unwrap();
    let e = r.scsi.unwrap();
    assert_eq!(e.read_corrected, Some(12));
    assert_eq!(e.read_uncorrected, Some(0));
    assert_eq!(e.write_uncorrected, Some(1));
    assert_eq!(r.power_on_hours, Some(30_120));
    assert_eq!(r.rotation_rate, Some(7200));
}

#[test]
fn smartctl_failures_are_classified_not_invented() {
    let e = smartctl::parse(&read_fixture(
        "fixture-smartctl-permission-denied-synthetic.json",
    ))
    .unwrap_err();
    assert_eq!(e.0, "needs_admin");
    assert!(
        e.1.contains("Permission denied") && e.1.contains("administrator rights"),
        "{}",
        e.1
    );
    let e = smartctl::parse(&read_fixture("fixture-smartctl-standby-synthetic.json")).unwrap_err();
    assert_eq!(e.0, "standby");
    let e = smartctl::parse(&read_fixture(
        "fixture-smartctl-no-device-type-synthetic.json",
    ))
    .unwrap_err();
    assert_eq!(e.0, "unsupported");
    assert!(e.1.contains("Unable to detect device type"), "{}", e.1);
    let e = smartctl::parse(br#"{"smartctl":{"version":[7,4],"exit_status":1,"messages":[{"string":"=======> UNRECOGNIZED OPTION: q","severity":"error"}]}}"#).unwrap_err();
    assert_eq!(e.0, "os_error");
    let e = smartctl::parse(br#"{"smartctl":{"version":[7,4],"exit_status":4,"messages":[{"string":"SMART support is: Unavailable - device lacks SMART capability. (not supported)","severity":"information"}]}}"#).unwrap_err();
    assert_eq!(e.0, "unsupported");
    assert_eq!(smartctl::parse(b"not json").unwrap_err().0, "invalid_data");
    assert_eq!(smartctl::parse(b"{}").unwrap_err().0, "invalid_data");
    let e = smartctl::parse(br#"{"smartctl":{"version":[7,4],"exit_status":4},"model_name":"X"}"#)
        .unwrap_err();
    assert_eq!(e.0, "not_reported");
    assert_eq!(
        smartctl::read(None, "/dev/sda").unwrap_err().0,
        "not_installed"
    );
}

#[cfg(unix)]
fn fake_smartctl(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("smartctl");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[cfg(unix)]
#[test]
fn smartctl_runner_passes_read_only_arguments_and_honours_the_timeout() {
    let t = tempfile::tempdir().unwrap();
    let args = t.path().join("args.txt");
    let json = fixture_file("fixture-smartctl-permission-denied-synthetic.json");
    let p = fake_smartctl(
        t.path(),
        &format!(
            "echo \"$@\" > '{}'\ncat '{}'\nexit 2",
            args.display(),
            json.display()
        ),
    );
    let out = smartctl::run(&p, "/dev/sda", std::time::Duration::from_secs(10)).unwrap();
    assert_eq!(smartctl::parse(&out).unwrap_err().0, "needs_admin");
    let a = std::fs::read_to_string(&args).unwrap();
    assert_eq!(a.trim(), "--json=c --all --nocheck=standby /dev/sda");
    for forbidden in ["-t", "--test", "-s", "--smart", "-o", "-S", "--set"] {
        assert!(!a.split_whitespace().any(|w| w == forbidden), "{a}");
    }
    let slow = fake_smartctl(t.path(), "sleep 5");
    let e = smartctl::run(&slow, "/dev/sda", std::time::Duration::from_millis(300)).unwrap_err();
    assert_eq!(e.0, "timeout");
    let silent = fake_smartctl(t.path(), "exit 0");
    assert_eq!(
        smartctl::run(&silent, "/dev/sda", std::time::Duration::from_secs(5))
            .unwrap_err()
            .0,
        "os_error"
    );
}

#[test]
fn nvme_log_fixture_gives_sensors_and_temperature_times() {
    let l = parse::nvme_health_log(&read_fixture("fixture-nvme-health-log-synthetic.bin")).unwrap();
    assert_eq!(l.temperature_c, Some(36.9));
    assert_eq!(l.percentage_used, 7);
    assert_eq!(l.power_on_hours, 4_321);
    assert_eq!(l.data_written_bytes, 21_500_000 * 512_000);
    assert_eq!(l.warning_temp_minutes, 7);
    assert_eq!(l.critical_temp_minutes, 0);
    assert_eq!(l.sensors, vec![(1, 36.9), (2, 44.9)]);
}

fn tree() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    put(r, "block/nvme0n1/size", "1953525168");
    put(r, "block/nvme0n1/device/model", "Fixture NVMe");
    put(r, "class/nvme/nvme0/state", "live");
    put(r, "class/nvme/nvme0/transport", "pcie");
    put(r, "class/nvme/nvme0/hwmon3/name", "nvme");
    put(r, "class/nvme/nvme0/hwmon3/temp1_input", "37850");
    put(r, "class/nvme/nvme0/hwmon3/temp1_label", "Composite");
    put(r, "class/nvme/nvme0/hwmon3/temp1_max", "81850");
    put(r, "class/nvme/nvme0/hwmon3/temp1_crit", "84850");
    put(r, "class/nvme/nvme0/hwmon3/temp2_input", "45850");
    put(r, "class/nvme/nvme0/hwmon3/temp2_label", "Sensor 1");
    copy(
        r,
        "raw/nvme0n1/nvme-smart-log.bin",
        "fixture-nvme-health-log-synthetic.bin",
    );
    put(r, "block/nvme1n1/size", "3907029168");
    copy(
        r,
        "raw/nvme1n1/smartctl.json",
        "fixture-smartctl-nvme-synthetic.json",
    );
    put(r, "block/sdc/size", "976773168");
    put(r, "block/sdc/device/state", "running");
    put(r, "block/sdc/device/ioerr_cnt", "0x1a");
    put(r, "block/sdc/device/hwmon/hwmon5/name", "drivetemp");
    put(r, "block/sdc/device/hwmon/hwmon5/temp1_input", "34000");
    put(r, "block/sdc/device/hwmon/hwmon5/temp1_highest", "51000");
    copy(
        r,
        "raw/sdc/smartctl.json",
        "fixture-smartctl-ata-synthetic.json",
    );
    put(r, "block/sdd/size", "15628053168");
    copy(
        r,
        "raw/sdd/smartctl.json",
        "fixture-smartctl-scsi-synthetic.json",
    );
    put(r, "block/sde/size", "2000000");
    copy(
        r,
        "raw/sde/smartctl.json",
        "fixture-smartctl-permission-denied-synthetic.json",
    );
    put(r, "block/sdf/size", "2000000");
    t
}

fn by_name<'a>(d: &'a [Device], n: &str) -> &'a Device {
    d.iter().find(|x| x.name == n).unwrap()
}

#[test]
fn hwmon_class_nvme_and_raw_log_are_read_with_origins() {
    let t = tree();
    let d = linux::devices(t.path());
    let n = by_name(&d, "nvme0n1");
    let h = &n.health;
    assert_eq!(val(&n.state), "live");
    assert_eq!(val(&h.temperature_c), 37.85);
    assert_eq!(h.origins["temperature_c"], "hwmon");
    assert_eq!(val(&h.warning_temperature_c), 81.85);
    assert_eq!(val(&h.critical_temperature_c), 84.85);
    assert_eq!(h.origins["critical_temperature_c"], "hwmon");
    assert_eq!(val(&h.power_on_hours), 4_321);
    assert_eq!(h.origins["power_on_hours"], "nvme_log");
    assert_eq!(val(&h.wear_percent), 7);
    assert_eq!(val(&h.nvme.warning_temp_minutes), 7);
    let labels: Vec<&str> = h.sensors.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "nvme Composite",
            "nvme Sensor 1",
            "NVMe temperature sensor 1",
            "NVMe temperature sensor 2"
        ]
    );
    assert!(h.sensors[0]
        .location
        .replace('\\', "/")
        .ends_with("hwmon3/temp1_input"));
    let ids: Vec<&str> = n.sources.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "sysfs",
            "nvme_class",
            "hwmon",
            "udev",
            "nvme_log",
            "smartctl"
        ]
    );
    assert_eq!(val(&n.sources[1].result), "state live, transport pcie");
    assert_eq!(n.sources[5].result.code(), Some("not_reported"));
    assert_eq!(h.reported_status.code(), Some("not_reported"));
}

#[test]
fn smartctl_output_fills_values_and_keeps_their_origin() {
    let t = tree();
    let d = linux::devices(t.path());
    let n = &by_name(&d, "nvme1n1").health;
    assert_eq!(val(&n.reported_status).status, "failed");
    assert_eq!(val(&n.reported_status).origin, "smartctl");
    assert_eq!(val(&n.temperature_c), 47.0);
    assert_eq!(n.origins["temperature_c"], "smartctl");
    assert_eq!(val(&n.nvme.critical_warning), 4);
    assert_eq!(val(&n.nvme.media_errors), 3);
    assert_eq!(val(&n.wear_percent), 23);
    assert_eq!(n.origins["nvme"], "smartctl");
    assert_eq!(n.sensors.len(), 2);
    assert_eq!(n.errors.read_uncorrected.code(), Some("not_reported"));

    let s = by_name(&d, "sdc");
    let h = &s.health;
    assert_eq!(val(&s.state), "running");
    assert_eq!(val(&h.temperature_c), 34.0);
    assert_eq!(h.origins["temperature_c"], "hwmon");
    assert_eq!(val(&h.max_temperature_c), 51.0);
    assert_eq!(h.warning_temperature_c.code(), Some("not_reported"));
    assert_eq!(val(&h.power_on_hours), 12_034);
    assert_eq!(h.origins["power_on_hours"], "smartctl");
    assert_eq!(val(&h.smart).len(), 7);
    assert_eq!(val(&h.errors.logged_errors), 3);
    assert_eq!(val(&h.errors.kernel_io_errors), 26);
    assert_eq!(h.origins["errors.kernel_io_errors"], "sysfs");
    assert_eq!(h.nvme.percentage_used.code(), Some("not_nvme"));
    let sc = s.sources.iter().find(|x| x.id == "smartctl").unwrap();
    assert_eq!(val(&sc.result), "smartctl 7.4 · ATA");
    assert!(sc.location.starts_with("fixture file "));

    let sas = &by_name(&d, "sdd").health;
    assert_eq!(val(&sas.errors.read_corrected), 12);
    assert_eq!(val(&sas.errors.write_uncorrected), 1);
    assert_eq!(val(&sas.reported_status).status, "passed");
}

#[test]
fn permission_errors_become_needs_admin_and_missing_smartctl_keeps_needs_root() {
    let t = tree();
    let d = linux::devices(t.path());
    let e = &by_name(&d, "sde").health;
    assert_eq!(e.power_on_hours.code(), Some("needs_admin"));
    assert!(e
        .power_on_hours
        .reason()
        .unwrap()
        .contains("Permission denied"));
    assert_eq!(e.smart.code(), Some("needs_admin"));
    assert_eq!(e.temperature_c.code(), Some("no_sensor"));
    let f = by_name(&d, "sdf");
    assert_eq!(f.health.power_on_hours.code(), Some("needs_root"));
    assert_eq!(
        f.health.errors.kernel_io_errors.code(),
        Some("not_reported")
    );
    assert!(f.health.origins.is_empty());
    assert!(f.health.sensors.is_empty());
}

#[test]
fn wmi_fixture_maps_status_reliability_and_admin_errors() {
    let snap: Snapshot =
        serde_json::from_slice(&read_fixture("fixture-wmi-storage-synthetic.json")).unwrap();
    assert_eq!(snap.disks.len(), 2);
    assert!(snap.disks[0]
        .object_id
        .as_deref()
        .unwrap()
        .contains("PD:{fixture-disk-0}"));
    let base = {
        let t = tree();
        by_name(&linux::devices(t.path()), "sdf").clone()
    };
    let q = Query::from_snapshot(snap);
    let mut d0 = base.clone();
    d0.health
        .retag("needs_root", "write_handle", "needs a write handle");
    storage_wmi::apply(&mut d0, "0", &q);
    let h = &d0.health;
    assert_eq!(val(&h.reported_status).status, "healthy");
    assert_eq!(val(&h.reported_status).detail.as_deref(), Some("OK"));
    assert_eq!(val(&h.temperature_c), 39.0);
    assert_eq!(val(&h.max_temperature_c), 71.0);
    assert_eq!(val(&h.wear_percent), 6);
    assert_eq!(val(&h.power_on_hours), 5_120);
    assert_eq!(val(&h.power_cycles), 1_404);
    assert_eq!(val(&h.errors.read_uncorrected), 0);
    assert_eq!(h.origins["wear_percent"], "wmi_reliability");
    assert_eq!(h.origins["reported_status"], "wmi_physical_disk");

    let mut d1 = base.clone();
    d1.health
        .retag("needs_root", "write_handle", "needs a write handle");
    storage_wmi::apply(&mut d1, "1", &q);
    let h = &d1.health;
    assert_eq!(val(&h.reported_status).status, "warning");
    assert_eq!(
        val(&h.reported_status).detail.as_deref(),
        Some("Degraded, Predictive failure")
    );
    assert_eq!(h.temperature_c.code(), Some("no_sensor"));
    assert_eq!(h.max_temperature_c.code(), Some("not_reported"));
    assert_eq!(h.wear_percent.code(), Some("not_reported"));
    assert_eq!(val(&h.errors.read_uncorrected), 2);
    assert_eq!(h.errors.write_total.code(), Some("not_reported"));
    assert!(h
        .errors
        .write_total
        .reason()
        .unwrap()
        .contains("MSFT_StorageReliabilityCounter"));
    assert_eq!(h.smart.code(), Some("write_handle"));
    assert!(val(&d1.rotational));
    assert_eq!(d1.sources.len(), base.sources.len() + 2);

    let mut d9 = base.clone();
    storage_wmi::apply(&mut d9, "9", &q);
    assert_eq!(
        d9.sources.last().unwrap().result.code(),
        Some("not_reported")
    );

    let denied = storage_wmi::hresult_fail(0x8004_1003u32 as i32, "MSFT_StorageReliabilityCounter");
    assert_eq!(denied.0, "needs_admin");
    let q = Query {
        disks: Ok(vec![]),
        reliability: Err(denied),
    };
    let mut d = base.clone();
    d.health
        .retag("needs_root", "write_handle", "needs a write handle");
    storage_wmi::apply(&mut d, "0", &q);
    assert_eq!(d.health.power_on_hours.code(), Some("needs_admin"));
    assert_eq!(d.health.errors.read_total.code(), Some("needs_admin"));
    assert!(!d.health.reported_status.is_available());
    assert_eq!(
        storage_wmi::hresult_fail(0x8004_100Eu32 as i32, "x").0,
        "unsupported"
    );
    assert_eq!(
        storage_wmi::hresult_fail(0x8004_1001u32 as i32, "x").0,
        "os_error"
    );
}

#[test]
fn csv_report_lists_values_reasons_and_origins() {
    let t = tree();
    let inv = inventory(Some(t.path()));
    let csv = report::render(&inv, Format::Csv);
    let mut lines = csv.split("\r\n");
    assert_eq!(lines.next().unwrap(), report::CSV_HEADER.join(","));
    let rows: Vec<&str> = lines.filter(|l| !l.is_empty()).collect();
    let has = |needle: &str| rows.iter().any(|r| r.contains(needle));
    assert!(has(
        ",nvme0n1,Fixture NVMe,,health,temperature_c,37.85,°C,available,,,hwmon,,,"
    ));
    assert!(has(
        ",nvme1n1,,,health,reported_status,failed,,available,,,smartctl,,,"
    ));
    assert!(has(
        ",sdc,,,smart,5 Reallocated sectors count,2,raw,available,,,smartctl,100,100,10"
    ));
    assert!(has(
        ",sde,,,health,power_on_hours,,h,unavailable,needs_admin,"
    ));
    assert!(has(
        ",sdf,,,health,power_on_hours,,h,unavailable,needs_root,"
    ));
    assert!(has(
        ",sdc,,,errors,kernel_io_errors,26,,available,,,sysfs,,,"
    ));
    assert!(has(
        ",sdc,,,source,smartctl,smartctl 7.4 · ATA,,available,,,fixture file "
    ));
    for r in &rows {
        assert!(
            r.starts_with("\"fixture: ") || r.starts_with("fixture: "),
            "{r}"
        );
    }
    assert_eq!(report::csv_field("=HYPERLINK(1)"), "'=HYPERLINK(1)");
    assert_eq!(report::csv_field("-5"), "-5");
    assert_eq!(report::csv_field("a,\"b\""), "\"a,\"\"b\"\"\"");
    assert_eq!(report::csv_field("@x"), "'@x");
}

#[test]
fn html_report_is_printable_and_names_sources() {
    let t = tree();
    let inv = inventory(Some(t.path()));
    let html = report::render(&inv, Format::Html);
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("@media print") && html.contains("@page"));
    assert!(html.contains("<h2>Summary</h2>"));
    assert!(html.contains("Fixture data: these values come from test files"));
    assert!(html.contains("<td class=\"o\">smartctl (smartmontools)</td>"));
    assert!(html.contains("<td class=\"o\">Linux hwmon sensor</td>"));
    assert!(html.contains("<h3>Sources read</h3>"));
    assert!(
        html.contains("no computed health score")
            || html.contains("There is no computed health score")
    );
    assert!(!html.contains("<script"));
    let txt = report::render(&inv, Format::Text);
    assert!(txt.lines().any(|l| l.contains("Power-on hours")
        && l.contains("smartctl (smartmontools)")
        && l.ends_with(" 12034")));
    assert!(txt.contains("Sources read"));
    assert_eq!(Format::parse("CSV").unwrap(), Format::Csv);
    assert_eq!(Format::from_path(Path::new("x.csv")), Format::Csv);
}
