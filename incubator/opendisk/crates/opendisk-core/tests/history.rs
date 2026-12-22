use opendisk_core::history::{self, DeviceSnapshot, Snapshot, FILE, MAX_LINE};
use std::fs;
use std::io::Write;
use std::path::Path;

const DAY: u64 = 86_400;
const NOW: u64 = 1_796_817_600;

fn snap(at: u64, keys: &[&str]) -> Snapshot {
    Snapshot {
        at,
        source: "this computer".into(),
        devices: keys
            .iter()
            .map(|k| DeviceSnapshot {
                key: k.to_string(),
                name: "sda".into(),
                temperature_c: Some(30.0),
                power_on_hours: Some(at / 3600),
                power_cycles: None,
                percentage_used: None,
                available_spare: None,
                media_errors: None,
                data_written_bytes: None,
                data_read_bytes: None,
                reallocated_sectors: Some(2),
                pending_sectors: None,
                offline_uncorrectable: None,
                uncorrected_errors: None,
            })
            .collect(),
    }
}

fn write(dir: &Path, lines: &[Vec<u8>]) {
    let mut f = fs::File::create(dir.join(FILE)).unwrap();
    for l in lines {
        f.write_all(l).unwrap();
        f.write_all(b"\n").unwrap();
    }
}

fn json(s: &Snapshot) -> Vec<u8> {
    serde_json::to_vec(s).unwrap()
}

fn times(dir: &Path) -> Vec<u64> {
    history::read(dir).unwrap().iter().map(|s| s.at).collect()
}

#[test]
fn damaged_lines_are_skipped_and_counted() {
    let t = tempfile::tempdir().unwrap();
    write(
        t.path(),
        &[
            json(&snap(NOW - 3, &["a"])),
            b"\xff\xfe broken".to_vec(),
            b"{\"at\":1,".to_vec(),
            vec![],
            vec![b'['; 100_000],
            vec![b'x'; MAX_LINE + 10],
            json(&snap(NOW - 2, &["a"])),
        ],
    );
    let l = history::load(t.path()).unwrap();
    assert_eq!(l.snapshots.len(), 2);
    assert_eq!(l.skipped, 4);
    assert!(!l.truncated);
}

#[test]
fn lines_of_the_previous_version_still_load() {
    let t = tempfile::tempdir().unwrap();
    let old = br#"{"at":1796000000,"source":"this computer","devices":[{"key":"sda#S","name":"sda","temperature_c":31.5,"power_on_hours":10,"power_cycles":2,"percentage_used":null,"available_spare":null,"media_errors":null,"data_written_bytes":null,"data_read_bytes":null}]}"#;
    write(t.path(), &[old.to_vec()]);
    let all = history::read(t.path()).unwrap();
    assert_eq!(all[0].devices[0].temperature_c, Some(31.5));
    assert_eq!(all[0].devices[0].reallocated_sectors, None);
    history::append(t.path(), &snap(NOW, &["sda#S"])).unwrap();
    let raw = fs::read(t.path().join(FILE)).unwrap();
    assert!(raw.starts_with(old));
    assert_eq!(times(t.path()), [1_796_000_000, NOW]);
}

#[test]
fn thinning_keeps_a_week_then_one_line_a_day_for_two_years() {
    let t = tempfile::tempdir().unwrap();
    let midnight = NOW / DAY * DAY;
    let mut lines = vec![];
    for day in (0..800).rev() {
        for hour in [1, 9, 20] {
            let at = midnight - day * DAY + hour * 3600;
            if at < NOW {
                lines.push(json(&snap(at, &["a"])));
            }
        }
    }
    write(t.path(), &lines);
    history::append(t.path(), &snap(NOW, &["a"])).unwrap();
    let all = times(t.path());
    let recent = all.iter().filter(|at| **at >= NOW - 7 * DAY).count();
    assert_eq!(recent, 7 * 3 + 1);
    let older: Vec<u64> = all
        .iter()
        .copied()
        .filter(|at| *at < NOW - 7 * DAY)
        .collect();
    let mut days: Vec<u64> = older.iter().map(|at| at / DAY).collect();
    days.dedup();
    assert_eq!(days.len(), older.len());
    assert!((722..=724).contains(&older.len()), "{}", older.len());
    assert!(older[..older.len() - 1]
        .iter()
        .all(|at| at % DAY == 20 * 3600));
    assert!(all.iter().all(|at| *at >= NOW - 730 * DAY));
    assert!(all.iter().any(|at| *at <= NOW - 365 * DAY));
    let before = fs::read(t.path().join(FILE)).unwrap();
    history::append(t.path(), &snap(NOW + 1, &["a"])).unwrap();
    assert!(fs::read(t.path().join(FILE)).unwrap().starts_with(&before));
}

#[test]
fn thinning_borders() {
    let t = tempfile::tempdir().unwrap();
    let at = [
        NOW - 730 * DAY - 1,
        NOW - 730 * DAY,
        NOW - 7 * DAY - 2,
        NOW - 7 * DAY - 1,
        NOW - 7 * DAY,
        NOW - 7 * DAY + 1,
        NOW + 5 * DAY,
    ];
    write(t.path(), &at.map(|a| json(&snap(a, &["a"]))));
    history::append(t.path(), &snap(NOW, &["a"])).unwrap();
    assert_eq!(times(t.path()), [at[1], at[3], at[4], at[5], at[6], NOW]);
}

#[test]
fn thinning_is_per_drive_set_and_source() {
    let t = tempfile::tempdir().unwrap();
    let old = NOW / DAY * DAY - 20 * DAY;
    let mut fixture = snap(old + 4, &["a"]);
    fixture.source = "fixture: x".into();
    write(
        t.path(),
        &[
            json(&snap(old, &["a", "b"])),
            json(&snap(old + 1, &["b", "a"])),
            json(&snap(old + 2, &["a"])),
            json(&snap(old + 3, &["a", "c"])),
            json(&fixture),
        ],
    );
    history::append(t.path(), &snap(NOW, &["a"])).unwrap();
    assert_eq!(times(t.path()), [old + 1, old + 2, old + 3, old + 4, NOW]);
}

#[test]
fn thinning_never_drops_lines_it_cannot_read() {
    let t = tempfile::tempdir().unwrap();
    let old = NOW / DAY * DAY - 20 * DAY;
    let bad = b"\xff\xfe broken".to_vec();
    let long = vec![b'x'; MAX_LINE * 2];
    let half = b"{\"at\":1".to_vec();
    write(
        t.path(),
        &[
            json(&snap(old, &["a"])),
            bad.clone(),
            long.clone(),
            json(&snap(old + 1, &["a"])),
            half.clone(),
        ],
    );
    history::append(t.path(), &snap(NOW, &["a"])).unwrap();
    let want: Vec<u8> = [
        bad,
        long,
        json(&snap(old + 1, &["a"])),
        half,
        json(&snap(NOW, &["a"])),
    ]
    .into_iter()
    .flat_map(|mut l| {
        l.push(b'\n');
        l
    })
    .collect();
    assert!(fs::read(t.path().join(FILE)).unwrap() == want);
    assert!(!t.path().join(format!("{FILE}.tmp")).exists());
}

#[test]
fn a_cut_off_last_line_does_not_swallow_the_next_one() {
    let t = tempfile::tempdir().unwrap();
    fs::write(t.path().join(FILE), b"{\"at\":17,\"sou").unwrap();
    history::append(t.path(), &snap(NOW, &["a"])).unwrap();
    let l = history::load(t.path()).unwrap();
    assert_eq!((l.snapshots.len(), l.skipped), (1, 1));
}
