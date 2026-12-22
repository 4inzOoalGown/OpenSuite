use opendriver_core::model::{Inventory, Status};
use opendriver_core::snapshot::{
    auto, changes, compare, create, csv, discard, folder, list, load, save, store, take, Kind,
    SaveError, SnapDevice, Snapshot, What, LIMIT, MAX_BYTES, NOW,
};
use opendriver_core::text::Lang;
use opendriver_core::{collect, Mode};
use std::fs;
use std::path::Path;
use std::slice::from_ref;

fn example() -> Inventory {
    collect(&Mode::Example, Lang::En).unwrap()
}

fn dev(id: &str, class: &str) -> SnapDevice {
    SnapDevice {
        id: id.into(),
        name: format!("Device {id}"),
        class: Some(class.into()),
        status: Some(Status::Ok),
        version: Some("1.0".into()),
        signed: Some(true),
        ..SnapDevice::default()
    }
}

fn what(a: &[SnapDevice], b: &[SnapDevice]) -> Vec<(String, Vec<What>)> {
    changes(a, b, Lang::En)
        .into_iter()
        .map(|c| (c.id, c.what))
        .collect()
}

fn snap(at: i64, kind: Kind) -> Snapshot {
    let mut s = take(&example(), "example", kind);
    s.created_at = at;
    s
}

fn put(dir: &Path, at: i64, kind: Kind) -> String {
    save(dir, &snap(at, kind)).ok().unwrap().id
}

fn files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn driver_status_and_signature_changes() {
    let a = dev("PCI\\VEN_1&DEV_2\\3&1&0&10", "Net");
    let mut b = a.clone();
    b.id = b.id.to_lowercase();
    assert!(what(from_ref(&a), from_ref(&b)).is_empty(), "case only");
    b.version = Some("2.0".into());
    b.date = Some("2026-01-02".into());
    b.provider = Some("Example".into());
    b.inf = Some("oem2.inf".into());
    b.status = Some(Status::Problem);
    b.problem_code = Some(10);
    b.signed = Some(false);
    let c = changes(&[a], &[b], Lang::De);
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].what, [What::Status, What::Driver, What::Signature]);
    let f = |n: &str| c[0].fields.iter().find(|f| f.field == n).unwrap();
    assert_eq!(f("version").old.as_deref(), Some("1.0"));
    assert_eq!(f("version").new.as_deref(), Some("2.0"));
    assert_eq!(f("status").new.as_deref(), Some("problem"));
    assert_eq!(
        f("problem_code").new.as_deref(),
        Some("10: Das Gerät kann nicht gestartet werden.")
    );
    assert_eq!(f("signed").new.as_deref(), Some("no"));
    assert!(c[0].fields.iter().any(|f| f.field == "inf"));
}

#[test]
fn moved_only_when_hardware_id_and_serial_are_certain() {
    let usb = |instance: &str, port: &str| SnapDevice {
        location: Some(port.into()),
        ..dev(&format!("USB\\VID_0BDA&PID_8153\\{instance}"), "Net")
    };
    let a = usb("000001000000", "Port_#0004.Hub_#0002");
    assert_eq!(
        what(from_ref(&a), &[usb("000001000000", "Port_#0001.Hub_#0002")])[0].1,
        [What::Moved]
    );
    assert!(
        what(&[a], &[usb("000001000000", "Port_#0004.Hub_#0005")]).is_empty(),
        "hub numbers are given out again at every start"
    );
    let r = what(
        &[usb("5&2B3C4D5E&0&3", "Port_#0003.Hub_#0001")],
        &[usb("5&2B3C4D5E&0&4", "Port_#0004.Hub_#0001")],
    );
    let kinds: Vec<_> = r.iter().map(|x| x.1[0]).collect();
    assert_eq!(kinds, [What::Removed, What::Added], "no serial number");

    let lin = |id: &str, serial: Option<&str>| SnapDevice {
        hw: Some("usb 0bda:5634".into()),
        serial_hash: serial.map(str::to_string),
        ..dev(id, "Video")
    };
    let c = changes(
        &[lin("usb/1-7", Some("s1"))],
        &[SnapDevice {
            version: Some("2.0".into()),
            ..lin("usb/1-9", Some("s1"))
        }],
        Lang::En,
    );
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].what, [What::Moved, What::Driver]);
    assert_eq!(c[0].previous_id.as_deref(), Some("usb/1-7"));
    assert_eq!(
        what(&[lin("usb/1-7", None)], &[lin("usb/1-9", None)]).len(),
        2
    );
    assert_eq!(
        what(
            &[lin("usb/1-7", Some("s1")), lin("usb/1-8", Some("s1"))],
            &[lin("usb/1-8", Some("s1")), lin("usb/1-9", Some("s1"))]
        )
        .len(),
        2,
        "two devices with the same serial number are not certain"
    );
    assert_eq!(
        what(&[lin("usb/1-7", Some("s1"))], &[lin("usb/1-7", Some("s2"))]).len(),
        2,
        "another unit in the same port"
    );
    let other = SnapDevice {
        hw: Some("usb 1111:2222".into()),
        ..dev("usb/1-7", "Video")
    };
    assert_eq!(what(&[lin("usb/1-7", None)], &[other]).len(), 2);
}

#[test]
fn classes_are_grouped_and_duplicates_ignored() {
    let a = [dev("B\\1", "NET"), dev("A\\1", "Display")];
    let mut c = dev("C\\1", "Net");
    c.name = "Alpha".into();
    let b = [c.clone(), c, dev("D\\1", "Net")];
    let r = changes(&a, &b, Lang::En);
    let classes: Vec<_> = r.iter().map(|c| c.class.as_deref().unwrap()).collect();
    assert_eq!(classes, ["Display", "Net", "Net", "Net"]);
    let mut keys: Vec<_> = r.iter().map(|c| c.key.clone()).collect();
    keys.dedup();
    assert_eq!(keys.len(), 4);
}

#[test]
fn saved_listed_and_compared_with_now() {
    let d = tempfile::tempdir().unwrap();
    let e = create(d.path(), &Mode::Example, Lang::En).unwrap();
    assert_eq!((e.kind, e.devices), (Kind::Manual, Some(25)));
    let dir = folder(d.path(), "example");
    assert_eq!(files(&dir), [format!("{}.json", e.id)], "no temporary file");
    let c = compare(d.path(), &Mode::Example, &e.id, NOW, Lang::En).unwrap();
    assert!(c.changes.is_empty());
    assert_eq!((c.from.devices, c.to.devices), (25, 25));

    let mut s = load(&dir, "example", &e.id).unwrap();
    s.created_at -= 86_400;
    s.devices.retain(|d| !d.name.contains("CH340"));
    let gpu = s
        .devices
        .iter_mut()
        .find(|d| d.name == "Example Iris Xe Graphics")
        .unwrap();
    gpu.version = Some("=30.0".into());
    let old = save(&dir, &s).ok().unwrap();
    let c = compare(d.path(), &Mode::Example, &old.id, &e.id, Lang::En).unwrap();
    assert_eq!(c.changes.len(), 2);
    let t = csv(&c);
    let lines: Vec<&str> = t.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(
        lines[0],
        "change,class,device,field,before,after,id,previous_id,before_time,after_time"
    );
    assert_eq!(lines.len(), 3);
    assert!(
        lines[1].starts_with(
            "driver,Display,Example Iris Xe Graphics,version,'=30.0,31.0.101.4502,PCI\\"
        ),
        "{}",
        lines[1]
    );
    assert!(lines[2].starts_with("added,Ports,"), "{}", lines[2]);
    assert!(lines[1].ends_with('Z'));
}

#[test]
fn damaged_snapshots_are_listed_and_never_break_the_rest() {
    let d = tempfile::tempdir().unwrap();
    let dir = folder(d.path(), "example");
    let good = put(&dir, 1_796_026_500, Kind::Manual);
    let text = fs::read_to_string(dir.join(format!("{good}.json"))).unwrap();
    let w = |id: &str, s: &str| fs::write(dir.join(format!("{id}.json")), s).unwrap();
    w("20261201-000001-auto", &text[..text.len() / 2]);
    w(
        "20261201-000002-auto",
        &text.replace("\"version\":1,\"kind\"", "\"version\":2,\"kind\""),
    );
    w(
        "20261201-000003-manual",
        &text.replace("\"store\":\"example\"", "\"store\":\"live\""),
    );
    w("20261201-000004-auto", &"[".repeat(100_000));
    w("20261201-000005-auto", "{}");
    w("notes", "mine");
    w("20269901-000001-auto", "wrong date");
    fs::File::create(dir.join("20261201-000006-auto.json"))
        .unwrap()
        .set_len(MAX_BYTES + 1)
        .unwrap();
    fs::create_dir(dir.join("20261201-000007-auto.json")).unwrap();
    let l = list(&dir, "example").unwrap();
    let reasons: Vec<_> = l
        .iter()
        .map(|e| e.unreadable.as_ref().map(|u| u.reason).unwrap_or("ok"))
        .collect();
    assert_eq!(
        reasons,
        [
            "io",
            "too_large",
            "damaged",
            "damaged",
            "other_source",
            "newer",
            "damaged",
            "ok"
        ]
    );
    let e = compare(
        d.path(),
        &Mode::Example,
        "20261201-000001-auto",
        NOW,
        Lang::De,
    )
    .unwrap_err();
    assert!(e.contains("ist nicht lesbar"), "{e}");
    for id in ["../../x", "", "20261201-000001-auto/../x", "ä261201-0"] {
        assert!(compare(d.path(), &Mode::Example, id, NOW, Lang::En).is_err());
        assert!(discard(&dir, id).is_err());
    }
    discard(&dir, "20261201-000001-auto").unwrap();
    assert!(dir.join("notes.json").exists());
    assert_eq!(list(&dir, "example").unwrap().len(), 7);
    assert!(create(d.path(), &Mode::Example, Lang::En).is_ok());
}

#[test]
fn at_most_fifty_and_manual_ones_are_kept() {
    let d = tempfile::tempdir().unwrap();
    let dir = folder(d.path(), "example");
    let t = 1_796_026_500;
    let first_manual = put(&dir, t, Kind::Manual);
    let first_auto = put(&dir, t + 1, Kind::Auto);
    for i in 2..LIMIT as i64 {
        put(&dir, t + i, Kind::Auto);
    }
    assert_eq!(files(&dir).len(), LIMIT);
    let same_second = put(&dir, t + 49, Kind::Auto);
    assert!(same_second.ends_with("-2-auto"), "{same_second}");
    let now = files(&dir);
    assert_eq!(now.len(), LIMIT);
    assert!(now.contains(&format!("{first_manual}.json")));
    assert!(!now.contains(&format!("{first_auto}.json")));

    for i in 0..LIMIT as i64 - 1 {
        put(&dir, t + 100 + i, Kind::Manual);
    }
    let l = list(&dir, "example").unwrap();
    assert_eq!(l.len(), LIMIT);
    assert!(l.iter().all(|e| e.kind == Kind::Manual));
    for k in [Kind::Manual, Kind::Auto] {
        assert!(matches!(
            save(&dir, &snap(t + 500, k)),
            Err(SaveError::Full)
        ));
    }
    let e = create(d.path(), &Mode::Example, Lang::De).unwrap_err();
    assert!(e.contains("50"), "{e}");
    assert_eq!(files(&dir).len(), LIMIT);
    let mut inv = example();
    inv.devices[0].version = Some("9.9".into());
    assert_eq!(auto(d.path(), &Mode::Example, &inv).state, "full");
}

#[test]
fn automatic_only_when_something_differs() {
    let d = tempfile::tempdir().unwrap();
    let m = Mode::Example;
    let dir = folder(d.path(), "example");
    let mut inv = example();
    assert_eq!(auto(d.path(), &m, &inv).state, "saved");
    assert_eq!(auto(d.path(), &m, &inv).state, "unchanged");
    inv.collected_at += 60;
    inv.devices[0].version = Some("9.9".into());
    assert_eq!(auto(d.path(), &m, &inv).state, "saved");
    inv.collected_at += 60;
    inv.devices[0].version = Some("9.8".into());
    inv.errors
        .push("Win32_PnPSignedDriver: access denied".into());
    assert_eq!(auto(d.path(), &m, &inv).state, "incomplete");
    inv.errors.clear();
    inv.devices.clear();
    assert_eq!(auto(d.path(), &m, &inv).state, "incomplete");
    let l = list(&dir, "example").unwrap();
    assert_eq!(l.len(), 2);
    fs::write(dir.join(format!("{}.json", l[0].id)), "x").unwrap();
    assert_eq!(auto(d.path(), &m, &example()).state, "unchanged");
}

#[test]
fn every_source_has_its_own_store() {
    let d = tempfile::tempdir().unwrap();
    let e = create(d.path(), &Mode::Example, Lang::En).unwrap();
    let live = store(&Mode::Live);
    let file = store(&Mode::Fixture("/a.json".into()));
    assert_eq!(live, "live");
    assert_ne!(file, store(&Mode::Fixture("/b.json".into())));
    assert!(list(&folder(d.path(), &live), &live).unwrap().is_empty());
    assert!(compare(d.path(), &Mode::Live, &e.id, NOW, Lang::En).is_err());
    let from = folder(d.path(), "example").join(format!("{}.json", e.id));
    let to = folder(d.path(), &live);
    fs::create_dir_all(&to).unwrap();
    fs::copy(from, to.join(format!("{}.json", e.id))).unwrap();
    assert_eq!(
        list(&to, &live).unwrap()[0]
            .unreadable
            .as_ref()
            .unwrap()
            .reason,
        "other_source"
    );
}
