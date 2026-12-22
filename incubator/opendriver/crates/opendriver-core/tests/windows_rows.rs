use opendriver_core::model::{Flag, Origin, Status};
use opendriver_core::text::{problem_meaning, Lang, PROBLEMS};
use opendriver_core::windows::{cim_date, devices, PnpEntity, SignedDriver, WmiSnapshot};
use opendriver_core::{export, from_fixture, EXAMPLE_FIXTURE};

#[test]
fn fixture_example_merges_wmi_rows() {
    let inv = from_fixture(EXAMPLE_FIXTURE, Lang::En).unwrap();
    assert_eq!(inv.origin, Origin::Fixture);
    assert!(inv
        .fixture
        .as_deref()
        .unwrap()
        .contains("not read from a real computer"));
    assert!(inv
        .read_only
        .contains("does not install, update, replace or download drivers"));
    assert_eq!(inv.devices.len(), 25);
    let get = |n: &str| inv.devices.iter().find(|d| d.name == n).unwrap();
    let gpu = get("Example Iris Xe Graphics");
    assert_eq!(gpu.provider.as_deref(), Some("Intel Corporation"));
    assert_eq!(gpu.version.as_deref(), Some("31.0.101.4502"));
    assert_eq!(gpu.date.as_deref(), Some("2023-06-08"));
    assert_eq!(gpu.inf.as_deref(), Some("oem42.inf"));
    assert_eq!(gpu.signed, Some(true));
    assert_eq!(gpu.driver.as_deref(), Some("igfx"));
    assert_eq!(gpu.bus.as_deref(), Some("PCI"));
    assert_eq!(gpu.status, Some(Status::Ok));
    assert!(gpu.flags.is_empty());

    let eth = get("Example Realtek PCIe GbE Family Controller");
    assert_eq!(eth.status, Some(Status::Problem));
    assert_eq!(eth.problem.as_ref().unwrap().code, 10);
    assert_eq!(
        eth.problem.as_ref().unwrap().meaning,
        "This device cannot start."
    );
    assert_eq!(eth.flags, [Flag::Problem]);

    let none = get("PCI Data Acquisition and Signal Processing Controller");
    assert_eq!(none.status, Some(Status::NoDriver));
    assert_eq!(none.flags, [Flag::Problem, Flag::NoDriver]);
    assert_eq!(none.hardware_ids.len(), 3);
    assert_eq!(none.signed, None);

    let ser = get("Example USB-SERIAL CH340 (COM5)");
    assert_eq!(ser.signed, Some(false));
    assert_eq!(ser.signer, None);
    assert_eq!(ser.flags, [Flag::Unsigned]);

    let usb = get("Example USB Gigabit Ethernet Adapter");
    assert_eq!(usb.status, Some(Status::NotPresent));
    assert_eq!(usb.flags, [Flag::NotPresent]);

    let wan = get("WAN Miniport (IP)");
    assert_eq!(wan.status, Some(Status::Unknown));
    assert_eq!(wan.class.as_deref(), Some("Net"));
    assert_eq!(wan.class_reported.as_deref(), Some("NET"));
    let net = inv
        .devices
        .iter()
        .filter(|d| d.class.as_deref() == Some("Net"))
        .count();
    assert_eq!(net, 6);
    let mut seen: Vec<String> = inv.devices.iter().filter_map(|d| d.class.clone()).collect();
    seen.sort();
    seen.dedup();
    let mut folded: Vec<String> = seen.iter().map(|c| c.to_lowercase()).collect();
    folded.sort();
    folded.dedup();
    assert_eq!(seen.len(), folded.len(), "{seen:?}");

    let problems = inv
        .devices
        .iter()
        .filter(|d| d.flags.contains(&Flag::Problem))
        .count();
    assert_eq!(problems, 4);
}

#[test]
fn problem_codes_and_dates() {
    assert_eq!(
        problem_meaning(43, Lang::En),
        "Windows has stopped this device because it has reported problems."
    );
    assert_eq!(
        problem_meaning(22, Lang::De),
        "Dieses Gerät ist deaktiviert."
    );
    assert!(problem_meaning(99, Lang::En).starts_with("Problem code 99"));
    for p in PROBLEMS {
        assert!(
            !p.1.is_empty() && !p.2.is_empty() && !p.2.contains('ß'),
            "{}",
            p.0
        );
    }
    assert_eq!(
        cim_date("20230608000000.******+000").as_deref(),
        Some("2023-06-08")
    );
    assert_eq!(cim_date("2023").as_deref(), None);
    assert_eq!(cim_date("20231308000000").as_deref(), None);
    assert_eq!(cim_date("abcd0608").as_deref(), None);
}

#[test]
fn present_false_and_unmatched_rows() {
    let snap = WmiSnapshot {
        description: None,
        entities: vec![PnpEntity {
            device_id: Some("USB\\X\\1".into()),
            name: Some("Gone".into()),
            config_manager_error_code: Some(0),
            present: Some(false),
            ..Default::default()
        }],
        drivers: vec![SignedDriver {
            device_id: Some("usb\\x\\1".into()),
            is_signed: Some(true),
            driver_version: Some("1.0".into()),
            ..Default::default()
        }],
        errors: vec![],
    };
    let d = devices(&snap, Lang::En);
    assert_eq!(d.len(), 1, "the driver row joins case-insensitively");
    assert_eq!(d[0].status, Some(Status::NotPresent));
    assert_eq!(d[0].version.as_deref(), Some("1.0"));
}

#[test]
fn csv_and_json_export() {
    let inv = from_fixture(EXAMPLE_FIXTURE, Lang::De).unwrap();
    let csv = export::render(&inv, "csv").unwrap();
    let lines: Vec<&str> = csv.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(lines.len(), 26);
    assert!(lines[0].starts_with("name,class,bus,status,problem_code,problem_meaning,flags"));
    let eth = lines
        .iter()
        .find(|l| l.starts_with("Example Realtek PCIe"))
        .unwrap();
    assert!(
        eth.contains(",problem,10,Das Gerät kann nicht gestartet werden.,problem,"),
        "{eth}"
    );
    assert!(
        csv.contains("\"Example USB-SERIAL CH340 (COM5)\"")
            || csv.contains("Example USB-SERIAL CH340 (COM5),")
    );
    assert_eq!(export::csv_cell("=1+2"), "'=1+2");
    assert_eq!(export::csv_cell("a,\"b\""), "\"a,\"\"b\"\"\"");
    let j: serde_json::Value =
        serde_json::from_str(&export::render(&inv, "json").unwrap()).unwrap();
    assert_eq!(j["devices"].as_array().unwrap().len(), 25);
    assert!(export::render(&inv, "xml").is_err());
    assert_eq!(export::stamp(1_796_026_500), "20261130-081500");
}

#[cfg(windows)]
#[test]
fn live_wmi_inventory() {
    let inv = opendriver_core::collect(&opendriver_core::Mode::Live, Lang::En).unwrap();
    assert!(inv.errors.is_empty(), "{:?}", inv.errors);
    assert!(inv.devices.len() > 10, "{}", inv.devices.len());
    assert!(inv
        .devices
        .iter()
        .any(|d| d.inf.is_some() && d.version.is_some()));
}
