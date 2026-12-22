mod fixtures;

use fixtures::*;
use opendisk_core::assess::{self, Action, Assessment, Level, Trend, RULES};
use opendisk_core::history::{self, DeviceSnapshot, Snapshot};
use opendisk_core::report::{self, Format};
use opendisk_core::storage_wmi::{self, Query};
use opendisk_core::{inventory, linux, smartctl, Avail, Device, ReportedStatus};
use std::fs;

const DAY: u64 = 86_400;
const NOW: u64 = 1_796_817_600;
const SOURCE: &str = "this computer";

fn device(name: &str, raw: &[(&str, Vec<u8>)]) -> Device {
    let t = tempfile::tempdir().unwrap();
    let block = t.path().join("block").join(name);
    fs::create_dir_all(&block).unwrap();
    fs::write(block.join("size"), "1000000\n").unwrap();
    let dir = t.path().join("raw").join(name);
    fs::create_dir_all(&dir).unwrap();
    for (f, b) in raw {
        fs::write(dir.join(f), b).unwrap();
    }
    linux::devices(t.path()).remove(0)
}

fn nvme(change: impl FnOnce(&mut Nvme)) -> Device {
    let mut n = nvme_example();
    change(&mut n);
    device("nvme0n1", &[("nvme-smart-log.bin", nvme_log(&n))])
}

fn ata(attrs: &[Attr], limits: &[(u8, u8)]) -> Device {
    device(
        "sda",
        &[
            ("ata-smart-data.bin", smart_data(attrs)),
            ("ata-smart-thresholds.bin", smart_thresholds(limits)),
        ],
    )
}

fn healthy_ata(change: impl FnOnce(&mut Vec<Attr>)) -> Device {
    let mut a: Vec<Attr> = vec![
        (5, 0x0033, 100, 100, 0),
        (9, 0x0032, 77, 77, 20_345),
        (194, 0x0022, 36, 45, 36),
        (197, 0x0012, 100, 100, 0),
        (198, 0x0010, 100, 100, 0),
    ];
    change(&mut a);
    ata(&a, &[(5, 36), (9, 0), (194, 0), (197, 0), (198, 0)])
}

fn judge(d: &Device) -> Assessment {
    assess::assess(d, SOURCE, NOW, &[])
}

fn rules(a: &Assessment) -> Vec<&str> {
    a.findings.iter().map(|f| f.rule.as_str()).collect()
}

fn past(d: &Device, at: u64, set: impl FnOnce(&mut DeviceSnapshot)) -> Snapshot {
    let mut s = DeviceSnapshot {
        key: history::device_key(d),
        name: d.name.clone(),
        temperature_c: None,
        power_on_hours: None,
        power_cycles: None,
        percentage_used: None,
        available_spare: None,
        media_errors: None,
        data_written_bytes: None,
        data_read_bytes: None,
        reallocated_sectors: None,
        pending_sectors: None,
        offline_uncorrectable: None,
        uncorrected_errors: None,
    };
    set(&mut s);
    Snapshot {
        at,
        source: SOURCE.into(),
        devices: vec![s],
    }
}

#[test]
fn a_readable_drive_without_findings_is_good() {
    for d in [nvme(|_| {}), healthy_ata(|_| {})] {
        let a = judge(&d);
        assert_eq!(a.level, Level::Good, "{a:?}");
        assert!(a.findings.is_empty() && a.actions.is_empty());
        assert!(a.unread.iter().all(|u| !u.needed));
    }
}

#[test]
fn every_nvme_warning_bit_has_its_rule() {
    let want = [
        ("nvme_spare", Level::Act),
        ("nvme_temperature", Level::Watch),
        ("nvme_reliability", Level::Act),
        ("nvme_read_only", Level::Act),
        ("nvme_backup", Level::Act),
        ("nvme_pmr", Level::Watch),
        ("nvme_other", Level::Watch),
        ("nvme_other", Level::Watch),
    ];
    for (bit, (rule, level)) in want.into_iter().enumerate() {
        let a = judge(&nvme(|n| n.critical_warning = 1 << bit));
        assert_eq!(rules(&a), [rule], "bit {bit}");
        assert_eq!(a.level, level, "bit {bit}");
    }
    let a = judge(&nvme(|n| n.critical_warning = 0b0000_0110));
    assert_eq!(rules(&a), ["nvme_reliability", "nvme_temperature"]);
    assert_eq!(a.actions, [Action::Replace, Action::Cool]);
}

#[test]
fn spare_below_the_drives_own_threshold() {
    for (spare, limit, hit) in [
        (11, 10, false),
        (10, 10, false),
        (9, 10, true),
        (0, 1, true),
        (0, 0, false),
    ] {
        let a = judge(&nvme(|n| {
            n.spare = spare;
            n.spare_threshold = limit;
        }));
        assert_eq!(!a.findings.is_empty(), hit, "{spare}/{limit}");
        if hit {
            assert_eq!(rules(&a), ["spare_below"]);
            assert_eq!(a.level, Level::Act);
        }
    }
}

#[test]
fn percentage_used_at_90_and_100() {
    for (used, want) in [
        (89, None),
        (90, Some(("wear_90", Level::Watch))),
        (99, Some(("wear_90", Level::Watch))),
        (100, Some(("wear_100", Level::Act))),
        (255, Some(("wear_100", Level::Act))),
    ] {
        let a = judge(&nvme(|n| n.used = used));
        match want {
            None => assert_eq!(a.level, Level::Good),
            Some((rule, level)) => {
                assert_eq!(rules(&a), [rule], "{used}");
                assert_eq!(a.level, level, "{used}");
            }
        }
    }
}

#[test]
fn media_errors_above_zero_and_rising() {
    assert_eq!(judge(&nvme(|n| n.media_errors = 0)).level, Level::Good);
    let d = nvme(|n| n.media_errors = 1);
    let a = judge(&d);
    assert_eq!(rules(&a), ["media_errors"]);
    assert_eq!(a.level, Level::Watch);
    assert_eq!(a.findings[0].trend, Some(Trend::NoHistory));
    assert!(a.findings[0].text.contains("Without earlier readings"));

    let seen = |old: Option<u64>| vec![past(&d, NOW - DAY, |s| s.media_errors = old)];
    let a = assess::assess(&d, SOURCE, NOW, &seen(Some(1)));
    assert_eq!(rules(&a), ["media_errors"]);
    assert_eq!(a.findings[0].trend, Some(Trend::Steady));
    assert!(a.findings[0].text.contains("not risen since 2026-12-08"));
    let a = assess::assess(&d, SOURCE, NOW, &seen(Some(0)));
    assert_eq!(rules(&a), ["media_errors_rising"]);
    assert_eq!(a.level, Level::Act);
    assert!(
        a.findings[0].text.contains("0 on 2026-12-08, now 1"),
        "{}",
        a.findings[0].text
    );
    let a = assess::assess(&d, SOURCE, NOW, &seen(Some(2)));
    assert_eq!(rules(&a), ["media_errors"]);
    let a = assess::assess(&d, SOURCE, NOW, &seen(None));
    assert_eq!(a.findings[0].trend, Some(Trend::NoHistory));
}

#[test]
fn rising_is_measured_within_thirty_days() {
    let d = nvme(|n| n.media_errors = 5);
    let at = |days: u64, n: u64| past(&d, NOW - days * DAY, |s| s.media_errors = Some(n));
    let level = |h: &[Snapshot]| assess::assess(&d, SOURCE, NOW, h).level;
    assert_eq!(level(&[at(31, 0), at(30, 5), at(1, 5)]), Level::Watch);
    assert_eq!(level(&[at(30, 4), at(1, 5)]), Level::Act);
    assert_eq!(level(&[at(400, 0), at(90, 5)]), Level::Watch);
    assert_eq!(level(&[at(400, 5), at(90, 4)]), Level::Act);
    let mut future = at(0, 0);
    future.at = NOW + 1;
    assert_eq!(level(&[future]), Level::Watch);
}

#[test]
fn another_drive_or_source_is_no_history() {
    let d = nvme(|n| n.media_errors = 5);
    let mut other = past(&d, NOW - DAY, |s| s.media_errors = Some(0));
    other.devices[0].key = "nvme0n1#OTHER".into();
    let mut source = past(&d, NOW - DAY, |s| s.media_errors = Some(0));
    source.source = "fixture: x".into();
    let a = assess::assess(&d, SOURCE, NOW, &[other, source]);
    assert_eq!(a.findings[0].trend, Some(Trend::NoHistory));
}

#[test]
fn sector_counters_above_zero_and_rising() {
    type Set = fn(&mut DeviceSnapshot, u64);
    let cases: [(u8, &str, &str, Set); 3] = [
        (5, "reallocated", "reallocated_rising", |s, n| {
            s.reallocated_sectors = Some(n)
        }),
        (197, "pending", "pending_rising", |s, n| {
            s.pending_sectors = Some(n)
        }),
        (198, "offline", "offline_rising", |s, n| {
            s.offline_uncorrectable = Some(n)
        }),
    ];
    for (id, steady, rising, set) in cases {
        let with =
            |n: u64| healthy_ata(|a| a.iter_mut().filter(|x| x.0 == id).for_each(|x| x.4 = n));
        assert_eq!(judge(&with(0)).level, Level::Good, "{id}");
        let d = with(1);
        let a = judge(&d);
        assert_eq!(rules(&a), [steady]);
        assert_eq!(a.level, Level::Watch);
        let a = assess::assess(&d, SOURCE, NOW, &[past(&d, NOW - DAY, |s| set(s, 1))]);
        assert_eq!(rules(&a), [steady]);
        let a = assess::assess(&d, SOURCE, NOW, &[past(&d, NOW - DAY, |s| set(s, 0))]);
        assert_eq!(rules(&a), [rising]);
        assert_eq!(a.level, Level::Act);
    }
}

#[test]
fn attributes_at_or_below_their_threshold() {
    for (id, flags, rule, level) in [
        (3, 0x0003, "attribute_prefail", Level::Act),
        (190, 0x0022, "attribute_old_age", Level::Watch),
    ] {
        for (current, limit, hit) in [
            (41, 40, false),
            (40, 40, true),
            (39, 40, true),
            (1, 0, false),
        ] {
            let a = judge(&ata(
                &[(5, 0x33, 100, 100, 0), (id, flags, current, current, 0)],
                &[(5, 36), (id, limit)],
            ));
            assert_eq!(!a.findings.is_empty(), hit, "{id}: {current}/{limit}");
            if hit {
                assert_eq!(rules(&a), [rule]);
                assert_eq!(a.level, level);
                assert_eq!(a.findings[0].attribute.as_ref().unwrap().id, id);
            } else {
                assert_eq!(a.level, Level::Good);
            }
        }
    }
}

#[test]
fn temperature_against_the_drives_own_limits() {
    let warm = |t: f64, warn: Option<f64>, crit: Option<f64>| {
        let mut d = nvme(|_| {});
        d.health.temperature_c = Avail::ok(t);
        d.health.warning_temperature_c = warn.map_or(Avail::no("x"), Avail::ok);
        d.health.critical_temperature_c = crit.map_or(Avail::no("x"), Avail::ok);
        judge(&d)
    };
    for (t, want) in [
        (69.9, None),
        (70.0, Some("temperature_warning")),
        (79.9, Some("temperature_warning")),
        (80.0, Some("temperature_critical")),
    ] {
        let a = warm(t, Some(70.0), Some(80.0));
        assert_eq!(rules(&a), want.into_iter().collect::<Vec<_>>(), "{t}");
        if want.is_some() {
            assert_eq!(a.actions, [Action::Cool]);
        }
    }
    assert_eq!(warm(80.0, None, Some(80.0)).level, Level::Act);
    assert_eq!(warm(70.0, Some(70.0), None).level, Level::Watch);
    let a = warm(200.0, None, None);
    assert_eq!(a.level, Level::Good);
    assert!(a.unread.iter().any(|u| u.subject == "temperature_limits"));
}

fn with_status(status: &str) -> Device {
    let mut d = healthy_ata(|_| {});
    d.health.reported_status = Avail::ok(ReportedStatus {
        status: status.into(),
        detail: None,
        origin: "test".into(),
    });
    d
}

#[test]
fn overall_status_of_drive_and_windows() {
    for (status, want, level) in [
        ("passed", None, Level::Good),
        ("healthy", None, Level::Good),
        ("failed", Some("status_failed"), Level::Act),
        ("warning", Some("windows_warning"), Level::Watch),
        ("unhealthy", Some("windows_unhealthy"), Level::Act),
    ] {
        let a = judge(&with_status(status));
        assert_eq!(rules(&a), want.into_iter().collect::<Vec<_>>());
        assert_eq!(a.level, level, "{status}");
    }
}

#[test]
fn a_failed_status_is_not_repeated_for_known_nvme_bits() {
    let failed = with_status("failed").health.reported_status;
    for (bits, want) in [
        (0u8, vec!["status_failed"]),
        (2, vec!["nvme_temperature"]),
        (64, vec!["status_failed", "nvme_other"]),
    ] {
        let mut d = nvme(|n| n.critical_warning = bits);
        d.health.reported_status = failed.clone();
        assert_eq!(rules(&judge(&d)), want, "{bits}");
    }
}

#[test]
fn uncorrected_errors_from_smartctl_and_windows() {
    let mut d = device("sdd", &[]);
    let json = include_bytes!("fixtures/fixture-smartctl-scsi-synthetic.json");
    smartctl::apply(&mut d.health, &smartctl::parse(json).unwrap());
    let a = judge(&d);
    assert_eq!(rules(&a), ["uncorrected"]);
    assert_eq!(a.level, Level::Watch);
    let h = |n| [past(&d, NOW - DAY, |s| s.uncorrected_errors = Some(n))];
    assert_eq!(
        rules(&assess::assess(&d, SOURCE, NOW, &h(1))),
        ["uncorrected"]
    );
    assert_eq!(
        rules(&assess::assess(&d, SOURCE, NOW, &h(0))),
        ["uncorrected_rising"]
    );
    d.health.errors.write_uncorrected = Avail::ok(0);
    assert_eq!(judge(&d).level, Level::Good);
    d.health.errors.write_uncorrected = Avail::no("x");
    assert_eq!(judge(&d).level, Level::NotAssessable);
}

#[test]
fn unreadable_values_are_never_good() {
    let a = judge(&device("sdb", &[]));
    assert_eq!(a.level, Level::NotAssessable);
    assert_eq!(a.actions, [Action::KeepBackup]);
    let why = a.unread.iter().find(|u| u.needed).unwrap();
    assert_eq!(
        (why.subject.as_str(), why.code.as_str()),
        ("smart", "needs_root")
    );

    let full = nvme(|_| {});
    let hide: [fn(&mut Device); 5] = [
        |d| d.health.nvme.critical_warning = Avail::no("x"),
        |d| d.health.nvme.available_spare = Avail::no("x"),
        |d| d.health.nvme.available_spare_threshold = Avail::no("x"),
        |d| d.health.nvme.percentage_used = Avail::no("x"),
        |d| d.health.nvme.media_errors = Avail::no("x"),
    ];
    for (i, f) in hide.into_iter().enumerate() {
        let mut d = full.clone();
        f(&mut d);
        assert_eq!(judge(&d).level, Level::NotAssessable, "{i}");
    }

    let mut status_only = device("sdb", &[]);
    status_only.health.reported_status = with_status("healthy").health.reported_status;
    assert_eq!(judge(&status_only).level, Level::NotAssessable);

    let no_limits = ata(&[(5, 0x33, 100, 100, 0)], &[(5, 0)]);
    assert_eq!(judge(&no_limits).level, Level::NotAssessable);

    let mut warm = device("sdb", &[]);
    warm.health.temperature_c = Avail::ok(70.0);
    warm.health.warning_temperature_c = Avail::ok(60.0);
    let a = judge(&warm);
    assert_eq!(a.level, Level::Watch);
    assert!(a.unread.iter().any(|u| u.needed));
}

#[test]
fn windows_storage_values_are_assessed() {
    let json = include_bytes!("fixtures/fixture-wmi-storage-synthetic.json");
    let q = Query::from_snapshot(serde_json::from_slice(json).unwrap());
    let judged = |n: &str| {
        let mut d = device("sdb", &[]);
        storage_wmi::apply(&mut d, n, &q);
        judge(&d)
    };
    assert_eq!(judged("0").level, Level::Good);
    let a = judged("1");
    assert_eq!(rules(&a), ["windows_warning", "uncorrected"]);
}

#[test]
fn reports_carry_the_assessment() {
    let t = tempfile::tempdir().unwrap();
    for n in ["nvme0n1", "sdb"] {
        fs::create_dir_all(t.path().join("block").join(n)).unwrap();
        fs::write(t.path().join("block").join(n).join("size"), "1000000\n").unwrap();
    }
    fs::create_dir_all(t.path().join("raw/nvme0n1")).unwrap();
    let mut n = nvme_example();
    n.media_errors = 4;
    fs::write(
        t.path().join("raw/nvme0n1/nvme-smart-log.bin"),
        nvme_log(&n),
    )
    .unwrap();
    let mut inv = inventory(Some(t.path()));
    let text = report::render(&inv, Format::Text);
    assert!(text.contains("Assessment: Watch."), "{text}");
    assert!(text.contains("Without earlier readings"));
    assert!(text.contains("Assessment: Not assessable."));
    let d = inv.devices.value().unwrap()[0].clone();
    let mut old = past(&d, inv.collected - DAY, |s| s.media_errors = Some(1));
    old.source = inv.source.clone();
    assess::apply(&mut inv, &[old]);
    let text = report::render(&inv, Format::Text);
    assert!(text.contains("Assessment: Act now."), "{text}");
    assert!(text.contains("What to do: Back up your data soon and plan to replace the drive."));
    let html = report::render(&inv, Format::Html);
    assert!(html.contains("<th>Assessment</th>") && html.contains("class=\"level act\""));
    let csv = report::render(&inv, Format::Csv);
    assert!(csv.contains(",assessment,level,act,,available,"));
    assert!(csv.contains(",assessment,media_errors_rising,act,,available,"));
    assert!(csv.contains(",assessment,level,not_assessable,,available,needs_root,"));
    let j: serde_json::Value = serde_json::from_str(&report::render(&inv, Format::Json)).unwrap();
    assert_eq!(j["devices"]["value"][0]["assessment"]["level"], "act");
    assert_eq!(
        j["devices"]["value"][1]["assessment"]["level"],
        "not_assessable"
    );
}

#[test]
fn every_rule_is_unique_documented_and_translated() {
    let readme = include_str!("../../../README.md");
    let i18n = include_str!("../../../app/src/i18n.tsx");
    let mut ids: Vec<&str> = RULES.iter().map(|r| r.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), RULES.len());
    for r in RULES {
        assert!(!r.source.is_empty() && !r.when.is_empty());
        let row = format!(
            "| `{}` | {} | {} | {} |",
            r.id,
            r.level.label(),
            r.when,
            r.source
        );
        assert!(readme.contains(&row), "README row missing: {row}");
        let key = format!("'rule.{}':", r.id);
        assert_eq!(i18n.matches(&key).count(), 2, "{key}");
        let shown = format!("{key} {:?}", r.text);
        let single = format!("{key} '{}'", r.text);
        assert!(
            i18n.contains(&shown) || i18n.contains(&single),
            "English text differs: {}",
            r.id
        );
    }
}
