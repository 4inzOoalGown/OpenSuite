use openclean_core::disk::{file_type, scan, scan_with, Limits, LEVEL_ROWS};
use openclean_core::{analyze, service, Confirm, DiskTree, Error, FileType, Missed, Options};
use serde_json::json;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

fn write(p: &Path, len: usize) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, vec![b'x'; len]).unwrap();
}

fn at(p: &Path, secs: u64) {
    fs::File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn run(p: &Path) -> DiskTree {
    scan(p, &never(), &mut |_, _| {}).unwrap()
}

fn root(t: &tempfile::TempDir) -> PathBuf {
    let r = t.path().join("files");
    fs::create_dir_all(&r).unwrap();
    r
}

type Snapshot = BTreeMap<PathBuf, (bool, u64, SystemTime, Vec<u8>)>;

fn snapshot(p: &Path) -> Snapshot {
    openclean_core::fsx::walk_files(p)
        .unwrap()
        .into_iter()
        .map(|(p, m)| {
            let data = if m.is_file() {
                fs::read(&p).unwrap()
            } else {
                vec![]
            };
            (p, (m.is_dir(), m.len(), m.modified().unwrap(), data))
        })
        .collect()
}

#[test]
fn sums_every_level_and_sorts_by_size() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("photos/2024/a.jpg"), 5000);
    write(&r.join("photos/b.PNG"), 1000);
    write(&r.join("video.mkv"), 9000);
    write(&r.join("notes.txt"), 10);
    fs::create_dir(r.join("empty")).unwrap();
    at(&r.join("photos/2024/a.jpg"), 2_000_000);
    at(&r.join("photos/b.PNG"), 1_000_000);
    let d = run(&r);
    assert_eq!((d.scan.bytes, d.scan.files, d.scan.folders), (15010, 4, 3));

    let l = d.level(0, LEVEL_ROWS).unwrap();
    let got: Vec<_> = l
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.bytes, e.files, e.folder.is_some()))
        .collect();
    assert_eq!(
        got,
        [
            ("video.mkv", 9000, 1, false),
            ("photos", 6000, 2, true),
            ("notes.txt", 10, 1, false),
            ("empty", 0, 0, true),
        ]
    );
    assert_eq!((l.bytes, l.files), (15010, 4));
    assert!(!l.changed && l.problem.is_none() && l.more.is_none() && l.folded.is_none());
    assert_eq!(l.entries[1].modified, 2_000_000);

    let l = d.level(l.entries[1].folder.unwrap(), LEVEL_ROWS).unwrap();
    assert_eq!(l.crumbs.len(), 2);
    assert_eq!(
        (l.crumbs[0].folder, l.crumbs[1].name.as_str()),
        (0, "photos")
    );
    assert_eq!(l.entries[0].name, "2024");
    assert!(l.path.ends_with("photos"));

    let kinds: Vec<_> = d
        .scan
        .types
        .iter()
        .map(|k| (k.kind, k.files, k.bytes))
        .collect();
    assert_eq!(
        kinds,
        [
            (FileType::Videos, 1, 9000),
            (FileType::Pictures, 2, 6000),
            (FileType::Documents, 1, 10),
        ]
    );
    assert!(d.scan.largest[0].path.ends_with("video.mkv"));
    assert_eq!(d.scan.largest.len(), 4);
    assert!(matches!(d.level(99, 10), Err(Error::NotFound(_))));
}

#[test]
fn file_types_come_from_the_extension() {
    for (n, k) in [
        ("a.JPG", FileType::Pictures),
        ("a.mp3", FileType::Music),
        ("a.tar.gz", FileType::Archives),
        ("setup.exe", FileType::Programs),
        ("a.pdf", FileType::Documents),
        ("README", FileType::Other),
        (".jpg", FileType::Other),
    ] {
        assert_eq!(file_type(OsStr::new(n)), k, "{n}");
    }
}

#[test]
fn hard_links_are_counted_once() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("a/one.bin"), 4000);
    fs::create_dir(r.join("b")).unwrap();
    fs::hard_link(r.join("a/one.bin"), r.join("a/two.bin")).unwrap();
    fs::hard_link(r.join("a/one.bin"), r.join("b/three.bin")).unwrap();
    let d = run(&r);
    assert_eq!((d.scan.bytes, d.scan.files), (4000, 1));
    assert_eq!((d.scan.hard_links, d.scan.hard_link_bytes), (2, 8000));
    assert_eq!(d.scan.largest.len(), 1);
    let top = d.level(0, LEVEL_ROWS).unwrap();
    assert_eq!(top.bytes, 4000);
    let mut linked = 0;
    for e in &top.entries {
        let l = d.level(e.folder.unwrap(), LEVEL_ROWS).unwrap();
        assert_eq!(l.bytes, e.bytes, "{}", e.name);
        assert!(!l.changed);
        linked += l.entries.iter().filter(|e| e.linked).count();
    }
    assert_eq!(linked, 2);

    let few = Limits {
        links: 0,
        ..Limits::default()
    };
    let d = scan_with(&r, &few, &never(), &mut |_, _| {}).unwrap();
    assert!(d.scan.hard_links_over);
    assert_eq!(d.scan.bytes, 12000);
}

#[cfg(unix)]
#[test]
fn links_and_special_files_are_never_followed() {
    use std::os::unix::fs::symlink;
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    let outside = t.path().join("outside");
    write(&outside.join("big.bin"), 50_000);
    write(&r.join("in.bin"), 100);
    symlink(&outside, r.join("folder-link")).unwrap();
    symlink(outside.join("big.bin"), r.join("file-link")).unwrap();
    symlink(&r, r.join("loop")).unwrap();
    let _sock = std::os::unix::net::UnixListener::bind(r.join("sock")).unwrap();
    let d = run(&r);
    assert_eq!((d.scan.bytes, d.scan.files, d.scan.folders), (100, 1, 0));
    assert_eq!((d.scan.links, d.scan.special), (3, 1));
    assert_eq!(d.level(0, LEVEL_ROWS).unwrap().entries.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_folder_replaced_by_a_link_after_the_scan_is_not_followed() {
    use std::os::unix::fs::symlink;
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    let outside = t.path().join("outside");
    write(&outside.join("secret.bin"), 50_000);
    write(&r.join("sub/in.bin"), 100);
    let d = run(&r);
    fs::rename(r.join("sub"), t.path().join("moved")).unwrap();
    symlink(&outside, r.join("sub")).unwrap();
    let l = d.level(1, LEVEL_ROWS).unwrap();
    assert!(l.entries.is_empty());
    assert!(l.problem.is_some());
}

#[cfg(target_os = "linux")]
#[test]
fn other_volumes_are_listed_and_not_entered() {
    use openclean_core::fsx::volume_of;
    let (dev, pts) = (Path::new("/dev"), Path::new("/dev/pts"));
    if !pts.is_dir() || volume_of(dev) == volume_of(pts) {
        return;
    }
    let d = run(dev);
    assert!(d.scan.volumes >= 1);
    assert!(d
        .scan
        .notes
        .iter()
        .any(|n| n.kind == Missed::Volume && n.path == "/dev/pts"));
}

#[cfg(unix)]
#[test]
fn unreadable_folders_are_counted_and_listed_with_the_reason() {
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc_geteuid() } == 0 {
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("ok/a.bin"), 100);
    write(&r.join("ok/closed/b.bin"), 100);
    let closed = r.join("ok/closed");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let d = run(&r);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!((d.scan.unreadable, d.scan.bytes), (1, 100));
    assert!(d.scan.notes[0].path.ends_with("ok/closed"));
    assert!(d.scan.notes[0].reason.starts_with("permission denied"));
    let top = d.level(0, LEVEL_ROWS).unwrap();
    assert_eq!(top.entries[0].missed, 1);
}

#[cfg(unix)]
extern "C" {
    #[link_name = "geteuid"]
    fn libc_geteuid() -> u32;
}

#[test]
fn cancelling_stops_the_scan() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("a.bin"), 100);
    let stop = never();
    let mut calls = 0;
    let e = scan(&r, &stop, &mut |_, _| {
        calls += 1;
        stop.store(true, Ordering::Relaxed);
    });
    assert!(matches!(e, Err(Error::Cancelled)));
    assert_eq!(calls, 1);

    let data = t.path().join("data");
    let kept = service::disk_scan(&data, &s(&r), &never(), &mut |_, _| {}).unwrap();
    let e = service::disk_scan(&data, &s(&r), &stop, &mut |_, _| {});
    assert!(matches!(e, Err(Error::Cancelled)));
    assert_eq!(service::disk_last(&data).unwrap().scan, kept.scan);
}

#[test]
fn progress_reports_files_and_bytes() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("a.bin"), 100);
    write(&r.join("b/c.bin"), 50);
    let mut seen = vec![];
    scan(&r, &never(), &mut |n, b| seen.push((n, b))).unwrap();
    assert_eq!(seen.first(), Some(&(0, 0)));
    assert_eq!(seen.last(), Some(&(2, 150)));
}

#[test]
fn folders_beyond_the_limit_are_summed_and_reported() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    for i in 0..30 {
        write(&r.join(format!("d{i}/deep/x.bin")), 10);
        write(&r.join(format!("d{i}/y.bin")), 1);
    }
    let few = Limits {
        folders: 11,
        ..Limits::default()
    };
    let d = scan_with(&r, &few, &never(), &mut |_, _| {}).unwrap();
    assert_eq!((d.scan.bytes, d.scan.files, d.scan.folders), (330, 60, 60));
    let l = d.level(0, LEVEL_ROWS).unwrap();
    assert_eq!(l.entries.len(), 10);
    assert_eq!(l.folded.unwrap().bytes, 20 * 11);
    assert_eq!(l.folded.unwrap().count, 40);
    assert_eq!(l.bytes, 330);
    assert!(!l.changed);

    let deep = Limits {
        depth: 1,
        ..Limits::default()
    };
    let d = scan_with(&r, &deep, &never(), &mut |_, _| {}).unwrap();
    assert_eq!((d.scan.limited, d.scan.bytes), (30, 30));
    assert_eq!(d.scan.notes[0].kind, Missed::Limit);

    let narrow = Limits {
        folders: 1,
        pending: 5,
        notes: 3,
        ..Limits::default()
    };
    let d = scan_with(&r, &narrow, &never(), &mut |_, _| {}).unwrap();
    assert_eq!(d.scan.limited, 25);
    assert_eq!(d.scan.notes.len(), 3);
}

#[test]
fn a_level_shows_a_limited_number_of_rows_and_sums_the_rest() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    for i in 0..1300 {
        write(&r.join(format!("f{i:04}.bin")), i);
    }
    let d = run(&r);
    assert_eq!(d.scan.largest.len(), 100);
    assert_eq!(d.scan.largest[0].bytes, 1299);
    assert_eq!(d.scan.largest[99].bytes, 1200);
    let l = d.level(0, 50).unwrap();
    assert_eq!(l.entries.len(), 50);
    assert_eq!(l.entries[0].bytes, 1299);
    assert_eq!(l.entries[49].bytes, 1250);
    let more = l.more.unwrap();
    assert_eq!(more.count, 1250);
    assert_eq!(more.bytes, (0..1250).sum::<u64>());
    assert_eq!(l.bytes, (0..1300).sum::<u64>());
}

#[test]
fn the_saved_result_holds_folders_and_not_every_file() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    for i in 0..400 {
        write(&r.join(format!("d{}/file-{i:03}.bin", i % 4)), i);
    }
    let d = run(&r);
    let file = t.path().join("disk.json");
    d.save(&file).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("file-399.bin"));
    assert_eq!(text.matches("file-").count(), 100);
    let back = DiskTree::load(&file).unwrap();
    assert_eq!(back.scan, d.scan);
    assert_eq!(
        back.level(1, LEVEL_ROWS).unwrap(),
        d.level(1, LEVEL_ROWS).unwrap()
    );
}

#[test]
fn a_damaged_saved_result_is_ignored() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("a/b.bin"), 10);
    let data = t.path().join("data");
    service::disk_scan(&data, &s(&r), &never(), &mut |_, _| {}).unwrap();
    let file = data.join("disk-usage.json");
    let good: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let broken = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v = good.clone();
        edit(&mut v);
        fs::write(&file, v.to_string()).unwrap();
        assert!(service::disk_last(&data).is_none(), "{v}");
        let st = service::dispatch(&data, "disk_status", &json!({}), &never(), &mut |_| {});
        assert_eq!(st.unwrap(), serde_json::Value::Null);
    };
    broken(&|v| v["folders"][1][1] = json!(1));
    broken(&|v| v["folders"][1][1] = json!(77));
    broken(&|v| v["folders"][1][0] = json!("../../etc"));
    broken(&|v| v["folders"] = json!([]));
    broken(&|v| v["folded"] = json!({"9": {"count": 1, "files": 1, "bytes": 1, "modified": 1}}));
    broken(&|v| v["real"] = json!("files"));
    broken(&|v| *v = json!("x"));
    fs::write(&file, good.to_string()).unwrap();
    assert!(service::disk_last(&data).is_some());
}

#[test]
fn only_a_full_path_to_a_folder_is_measured() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("a.bin"), 10);
    let fails = |p: &Path| scan(p, &never(), &mut |_, _| {}).unwrap_err();
    assert!(matches!(fails(Path::new("files")), Error::Invalid(_)));
    assert!(matches!(fails(&r.join("a.bin")), Error::Invalid(_)));
    assert!(matches!(fails(&r.join("missing")), Error::NotFound(_)));
}

#[test]
fn changes_after_the_scan_are_reported() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("a.bin"), 10);
    let d = run(&r);
    assert!(!d.level(0, 10).unwrap().changed);
    write(&r.join("b.bin"), 10);
    assert!(d.level(0, 10).unwrap().changed);
    fs::remove_file(r.join("b.bin")).unwrap();
    fs::create_dir(r.join("new")).unwrap();
    assert!(d.level(0, 10).unwrap().changed);
}

#[test]
fn only_paths_below_the_measured_folder_are_known() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("a/b.bin"), 10);
    let d = run(&r);
    let top = PathBuf::from(&d.scan.root);
    for p in ["", "a", "a/b.bin"] {
        assert!(d.contains(&s(&top.join(p))), "{p}");
    }
    assert!(!d.contains(&s(&top.join("a/../../x"))));
    assert!(!d.contains(&s(&top.join("missing/x"))));
    assert!(!d.contains(&s(t.path())));
    assert!(!d.contains("a/b.bin"));
}

#[test]
fn measuring_changes_nothing_and_never_reaches_the_clean_command() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("movie.mkv"), 3000);
    write(&r.join("copy/movie.mkv"), 3000);
    write(&r.join(".ssh/id_test"), 500);
    let data = t.path().join("data");
    let opts = Options {
        temp: false,
        cache: false,
        dupe_roots: vec![s(&r)],
        dupe_min: 1,
        ..Options::default()
    };
    let a = service::run_analysis(&data, &opts, &never(), &mut |_, _| {}).unwrap();
    assert_eq!(a.items.len(), 2);
    let before = snapshot(&r);
    let own = snapshot(&data);

    let call = |cmd: &str, args| service::dispatch(&data, cmd, &args, &never(), &mut |_| {});
    let d = call("disk_scan", json!({"root": s(&r)})).unwrap();
    let id = d["id"].as_str().unwrap().to_string();
    assert_eq!(d["bytes"], 6500);
    let l = call("disk_level", json!({"scan": id, "folder": 0})).unwrap();
    let ssh = l["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == ".ssh")
        .unwrap();
    assert_eq!(
        (ssh["bytes"].as_u64(), ssh["system"].as_bool()),
        (Some(500), Some(true))
    );
    assert!(call("disk_level", json!({"scan": "old", "folder": 0})).is_err());

    assert_eq!(snapshot(&r), before);
    let mut now = snapshot(&data);
    assert!(now.remove(&data.join("disk-usage.json")).is_some());
    assert_eq!(now, own);

    for item in [0, 1, 2] {
        let e = service::clean(
            &data,
            &id,
            &[item],
            &Confirm { network: true },
            &never(),
            &mut |_, _| {},
        );
        assert!(
            matches!(e, Err(Error::Refused(_) | Error::Invalid(_))),
            "{e:?}"
        );
    }
    assert_eq!(snapshot(&r), before);

    let large = Options {
        temp: false,
        cache: false,
        large_roots: vec![s(&r.join(".ssh"))],
        large_min: 1,
        ..Options::default()
    };
    let a = analyze(&large, &never(), &mut |_, _| {}).unwrap();
    assert!(a.items.is_empty());
}

#[test]
fn a_measurement_alone_gives_the_clean_command_nothing() {
    let t = tempfile::tempdir().unwrap();
    let r = root(&t);
    write(&r.join("a.bin"), 10);
    let data = t.path().join("data");
    let d = service::disk_scan(&data, &s(&r), &never(), &mut |_, _| {}).unwrap();
    let e = service::clean(
        &data,
        &d.scan.id,
        &[0],
        &Confirm::default(),
        &never(),
        &mut |_, _| {},
    );
    assert!(e.is_err());
    assert!(r.join("a.bin").exists());
    assert!(service::status(&data).unwrap().analysis.is_none());
}
