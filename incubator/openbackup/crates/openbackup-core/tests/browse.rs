mod fixtures;

use fixtures::*;
use openbackup_core::compare::{self, Change, Filter};
use openbackup_core::repo::Repo;
use openbackup_core::search::{search, Limits};
use openbackup_core::snapshot::{Entry, Kind, Mode, Snapshot, Summary};
use openbackup_core::{backup, health, profiles, report, Env, Error, Progress};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const DAY: i64 = 86_400_000;

fn file(path: &str, content: &str, mtime_ms: i64) -> Entry {
    Entry {
        path: path.into(),
        kind: Kind::File,
        size: content.len() as u64,
        mtime_ns: mtime_ms * 1_000_000,
        mode: Some(0o644),
        inode: None,
        target: None,
        chunks: vec![],
        blake3: Some(blake3::hash(content.as_bytes()).to_hex().to_string()),
        changed: false,
    }
}

fn dir(path: &str) -> Entry {
    Entry {
        kind: Kind::Dir,
        size: 0,
        blake3: None,
        ..file(path, "", 0)
    }
}

fn link(path: &str, target: &str) -> Entry {
    Entry {
        kind: Kind::Symlink,
        target: Some(target.into()),
        ..dir(path)
    }
}

fn snap(profile: Option<&str>, source: &str, time: i64, entries: Vec<Entry>) -> Snapshot {
    Snapshot {
        version: 1,
        time,
        finished: time + 1,
        host: "pc".into(),
        source: source.into(),
        profile: profile.map(String::from),
        parent: None,
        mode: Mode::Incremental,
        excludes: vec![],
        summary: Summary::default(),
        entries,
    }
}

fn repo(t: &T, pw: Option<&str>) -> Repo {
    Repo::init(&t.p("repo"), pw, fast_kdf()).unwrap()
}

fn bytes_of(root: &Path) -> BTreeMap<String, String> {
    snapshot_of(root)
        .into_iter()
        .map(|(k, v)| (k, format!("{v:?}")))
        .collect()
}

#[test]
fn search_groups_versions_across_snapshots_and_marks_deleted_files() {
    let t = T::new();
    let r = repo(&t, Some("pw"));
    let save = |time, entries| {
        r.save_snapshot(&snap(Some("Docs"), "/s", time, entries))
            .unwrap()
    };
    let s1 = save(
        1000,
        vec![
            dir("docs"),
            file("docs/Report.txt", "one", 1),
            file("docs/old.txt", "x", 1),
        ],
    );
    let s2 = save(2000, vec![dir("docs"), file("docs/Report.txt", "two!", 2)]);
    let s3 = save(3000, vec![dir("docs"), file("docs/Report.txt", "one", 1)]);
    let s4 = save(4000, vec![dir("docs"), file("docs/Report.txt", "one", 1)]);
    let other = r
        .save_snapshot(&snap(
            Some("Other"),
            "/o",
            5000,
            vec![file("docs/old.txt", "x", 1)],
        ))
        .unwrap();
    let before = bytes_of(&r.root);

    let f = run(|e| search(&r, "REPORT", Limits::default(), e)).unwrap();
    assert_eq!((f.snapshots, f.groups.len(), f.truncated), (5, 1, false));
    let g = &f.groups[0];
    assert_eq!(g.path, "docs/Report.txt");
    assert!(g.deleted_since.is_none());
    assert_eq!(g.versions.len(), 2);
    let v = &g.versions[0];
    assert_eq!((v.size, v.snapshots), (3, 3));
    assert_eq!((v.first.id.as_str(), v.last.id.as_str()), (&*s1, &*s4));
    let v = &g.versions[1];
    assert_eq!((v.size, v.first.id.as_str(), v.snapshots), (4, &*s2, 1));
    assert_ne!(s3, s4);

    let f = run(|e| search(&r, "old.*", Limits::default(), e)).unwrap();
    assert_eq!(f.groups.len(), 2);
    for g in &f.groups {
        let s = &f.series[g.series].series;
        match s.profile.as_deref() {
            Some("Docs") => {
                let d = g.deleted_since.as_ref().unwrap();
                assert_eq!((d.id.as_str(), d.time), (&*s2, 2000));
            }
            Some("Other") => {
                assert!(g.deleted_since.is_none());
                assert_eq!(g.versions[0].last.id, other);
            }
            x => panic!("{x:?}"),
        }
    }
    assert!(run(|e| search(&r, "docs", Limits::default(), e))
        .unwrap()
        .groups
        .iter()
        .all(|g| g.path != "docs"));
    assert_eq!(bytes_of(&r.root), before);
}

#[test]
fn search_limits_keep_the_first_paths_with_all_their_versions() {
    let t = T::new();
    let r = repo(&t, None);
    for s in 0..4i64 {
        let mut es: Vec<Entry> = (0..30)
            .map(|i| file(&format!("f{i:02}"), &format!("{s}"), s + 1))
            .collect();
        if s % 2 == 0 {
            es.reverse();
        }
        r.save_snapshot(&snap(None, "/s", 1000 + s, es)).unwrap();
    }
    let paths = |f: &openbackup_core::search::Found| {
        f.groups.iter().map(|g| g.path.clone()).collect::<Vec<_>>()
    };
    let l = Limits {
        paths: 5,
        versions: 1000,
    };
    let f = run(|e| search(&r, "f*", l, e)).unwrap();
    assert!(f.truncated);
    assert_eq!(paths(&f), ["f00", "f01", "f02", "f03", "f04"]);
    assert!(f.groups.iter().all(|g| g.versions.len() == 4));
    let l = Limits {
        paths: 1000,
        versions: 9,
    };
    let f = run(|e| search(&r, "f*", l, e)).unwrap();
    assert!(f.truncated);
    assert_eq!(paths(&f), ["f00", "f01"]);
    assert!(f.groups.iter().all(|g| g.versions.len() == 4));
    let f = run(|e| search(&r, "f", Limits::default(), e)).unwrap();
    assert_eq!((f.groups.len(), f.truncated), (30, false));
}

#[test]
fn search_survives_damaged_and_hostile_snapshots_and_can_be_cancelled() {
    let t = T::new();
    let r = repo(&t, None);
    r.save_snapshot(&snap(None, "/s", 1, vec![file("a.txt", "a", 1)]))
        .unwrap();
    r.save_snapshot(&snap(
        None,
        "/s",
        2,
        vec![
            file("../a.txt", "a", 1),
            file(&"a".repeat(40_000), "a", 1),
            file("a.txt", "a", 1),
            file("a.txt", "b", 1),
        ],
    ))
    .unwrap();
    for bad in [
        &b"{\"time\":1}"[..],
        b"{",
        b"[]",
        b"{\"time\":1,\"host\":\"\",\"source\":\"\",\"entries\":[{\"path\":1}]}",
        b"{\"time\":1,\"host\":\"\",\"source\":\"\",\"entries\":[],\"entries\":[]}",
    ] {
        r.write_meta("snapshots", b"snapshot", bad).unwrap();
    }
    let renamed = "00".repeat(16);
    fs::write(
        r.root.join("snapshots").join(format!("{renamed}.json")),
        b"{}",
    )
    .unwrap();
    let f = run(|e| search(&r, "a", Limits::default(), e)).unwrap();
    assert_eq!((f.snapshots, f.unreadable_total, f.skipped), (2, 6, 2));
    assert_eq!(f.groups.len(), 1);
    assert_eq!(f.groups[0].versions.len(), 1);
    assert_eq!(f.groups[0].versions[0].snapshots, 2);

    let stop = AtomicBool::new(false);
    let mut seen = 0;
    let mut tick = |p: &Progress| {
        seen += 1;
        assert_eq!((p.op.as_str(), p.files_total), ("search", 8));
        assert!(p.current.is_empty());
        stop.store(true, Ordering::SeqCst);
    };
    let mut env = Env {
        cancel: &stop,
        free: &big_free,
        progress: &mut tick,
    };
    let e = search(&r, "a", Limits::default(), &mut env).unwrap_err();
    assert_eq!((e, seen), (Error::Cancelled, 1));
}

#[test]
fn compare_finds_changes_and_only_unique_renames() {
    let t = T::new();
    let r = repo(&t, None);
    let touched = Entry {
        mode: Some(0o600),
        ..file("touched", "same", 9)
    };
    let a = r
        .save_snapshot(&snap(
            Some("P"),
            "/s",
            1000,
            vec![
                dir("d"),
                dir("gone"),
                file("same", "s", 1),
                file("touched", "same", 1),
                file("edit", "v1", 1),
                file("gone/x", "bye", 1),
                file("d/move-me", "unique content", 1),
                file("twin1", "twin", 1),
                file("twin2", "twin", 1),
                file("orig", "copied", 1),
                file("orig2", "copied", 1),
                file("empty-old", "", 1),
                link("l", "a"),
                file("becomes-dir", "f", 1),
            ],
        ))
        .unwrap();
    let b = r
        .save_snapshot(&snap(
            Some("P"),
            "/s",
            2000,
            vec![
                dir("d"),
                dir("new"),
                dir("becomes-dir"),
                file("same", "s", 1),
                touched,
                file("edit", "v2", 2),
                file("new/moved", "unique content", 1),
                file("twin3", "twin", 1),
                file("orig", "copied", 1),
                file("copy", "copied", 1),
                file("empty-new", "", 1),
                link("l", "b"),
            ],
        ))
        .unwrap();
    for (x, y) in [(&a, &b), (&b, &a)] {
        let c = run(|e| compare::compare(&r, x, y, e)).unwrap();
        assert_eq!((&c.older.id, &c.newer.id), (&a, &b));
        let of = |k: Change| {
            c.rows
                .iter()
                .filter(|r| r.change == k)
                .map(|r| r.path.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(of(Change::Added), ["copy", "empty-new", "twin3"]);
        assert_eq!(
            of(Change::Removed),
            [
                "becomes-dir",
                "empty-old",
                "gone/x",
                "orig2",
                "twin1",
                "twin2"
            ]
        );
        assert_eq!(of(Change::Changed), ["edit", "l"]);
        assert_eq!(of(Change::Renamed), ["new/moved"]);
        let m = c.rows.iter().find(|r| r.change == Change::Renamed).unwrap();
        assert_eq!(m.from.as_deref(), Some("d/move-me"));
        let t = &c.totals;
        assert_eq!((t.added, t.removed, t.changed, t.renamed), (3, 6, 2, 1));
        assert_eq!((t.unchanged, t.attributes_only), (3, 1));
        assert_eq!((t.dirs_added, t.dirs_removed), (2, 1));
        assert_eq!((c.older.files, c.newer.files), (11, 8));
    }
}

#[test]
fn compare_refuses_other_profiles_the_same_snapshot_and_huge_snapshots() {
    let t = T::new();
    let r = repo(&t, None);
    let add = |p: Option<&str>, src: &str, time| {
        r.save_snapshot(&snap(
            p,
            src,
            time,
            vec![file("a", "a", 1), file("b", "b", 1)],
        ))
        .unwrap()
    };
    let a = add(Some("P"), "/s", 1);
    let moved = add(Some("P"), "/t", 2);
    let q = add(Some("Q"), "/s", 3);
    let (n1, n2, n3) = (add(None, "/s", 4), add(None, "/s", 5), add(None, "/t", 6));
    let go = |x: &str, y: &str| run(|e| compare::compare(&r, x, y, e));
    assert!(go(&a, &moved).is_ok());
    assert!(go(&n1, &n2).is_ok());
    for (x, y) in [(&a, &q), (&a, &n1), (&n1, &n3), (&a, &a)] {
        assert!(matches!(go(x, y), Err(Error::Refused(_))), "{x} {y}");
    }
    let e = run(|e| compare::compare_limited(&r, &a, &moved, 1, e)).unwrap_err();
    assert!(e.to_string().contains("too large to compare"), "{e}");
}

#[test]
fn csv_export_never_overwrites_and_is_refused_for_encrypted_repositories() {
    let t = T::new();
    let make = |r: &Repo| {
        let a = r
            .save_snapshot(&snap(Some("P"), "/s", 1000, vec![file("x;y.txt", "a", 1)]))
            .unwrap();
        let b = r
            .save_snapshot(&snap(
                Some("P"),
                "/s",
                2000,
                vec![file("=cmd", "bb", 1), file("Ünï.txt", "c", 1)],
            ))
            .unwrap();
        run(|e| compare::compare(r, &a, &b, e)).unwrap()
    };
    let r = repo(&t, None);
    let c = make(&r);
    let out = t.p("out");
    let all = Filter::default();
    let go = |r: &Repo, c: &compare::Comparison, f: &Filter, d: &Path, de| {
        run(|e| compare::export_csv(r, c, f, d, de, e))
    };
    assert!(go(&r, &c, &all, &out, true).is_err());
    fs::create_dir(&out).unwrap();
    let x = go(&r, &c, &all, &out, true).unwrap();
    assert_eq!(x.rows, 3);
    let text = fs::read_to_string(&x.path).unwrap();
    assert!(text.starts_with("\u{feff}Änderung;Pfad;"));
    assert!(text.contains("neu;'=cmd;;;2;;1970-01-01 00:00:00 UTC\r\n"));
    assert!(text.contains("entfernt;\"x;y.txt\";;1;;1970-01-01 00:00:00 UTC;\r\n"));
    let f = Filter {
        change: Some(Change::Added),
        text: "ünÏ".into(),
    };
    let y = go(&r, &c, &f, &out, false).unwrap();
    assert_eq!(y.rows, 1);
    assert!(y.path.ends_with(" (2).csv"), "{}", y.path);
    assert_eq!(fs::read_to_string(&x.path).unwrap(), text);
    assert!(go(&r, &c, &all, &r.root.join("packs"), true).is_err());
    assert_eq!(fs::read_dir(&out).unwrap().count(), 2);

    let t2 = T::new();
    let r = repo(&t2, Some("pw"));
    let c = make(&r);
    let e = go(&r, &c, &all, &out, true).unwrap_err();
    assert!(e.to_string().contains("encrypted"), "{e}");
    assert_eq!(fs::read_dir(&out).unwrap().count(), 2);
}

#[test]
fn real_backups_can_be_searched_compared_and_restored_from_a_version() {
    let t = T::new();
    make_tree(&t.p("src"), 3);
    let r = repo(&t, Some("pw"));
    let go = || {
        let mut o = backup::Options::new(t.p("src"));
        o.profile = Some("P".into());
        let rep = run(|e| backup::backup(&r, o, e)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        rep.snapshot.unwrap()
    };
    let a = go();
    let old = fs::read(t.p("src/docs/notes/a.md")).unwrap();
    fs::rename(t.p("src/docs/notes/b.md"), t.p("src/b-moved.md")).unwrap();
    fs::write(t.p("src/docs/notes/a.md"), "short").unwrap();
    fs::remove_file(t.p("src/empty.txt")).unwrap();
    let b = go();
    let before = bytes_of(&r.root);
    let c = run(|e| compare::compare(&r, &a, &b, e)).unwrap();
    let k = &c.totals;
    assert_eq!((k.added, k.removed, k.changed, k.renamed), (0, 1, 1, 1));
    let f = run(|e| search(&r, "notes/?.md", Limits::default(), e)).unwrap();
    assert_eq!(bytes_of(&r.root), before);
    assert_eq!(f.groups.len(), 2);
    assert_eq!(f.groups[0].versions.len(), 2);
    assert_eq!(f.groups[1].deleted_since.as_ref().unwrap().id, b);

    fs::create_dir_all(t.p("out/docs/notes")).unwrap();
    fs::write(t.p("out/docs/notes/a.md"), "mine").unwrap();
    let v = &f.groups[0].versions[1];
    let o = |conflict| openbackup_core::restore::Options {
        snapshot: v.last.id.clone(),
        target: t.p("out"),
        paths: vec![f.groups[0].path.clone()],
        conflict,
        decisions: Default::default(),
    };
    use openbackup_core::Conflict;
    for c in [Conflict::Skip, Conflict::Rename] {
        run(|e| openbackup_core::restore::restore(&r, o(c), e, Default::default())).unwrap();
        assert_eq!(fs::read(t.p("out/docs/notes/a.md")).unwrap(), b"mine");
    }
    assert_eq!(
        fs::read(t.p("out/docs/notes/a (restored 1).md")).unwrap(),
        old
    );
}

#[test]
fn health_uses_the_recorded_history_of_the_right_repository() {
    let t = T::new();
    let data = t.p("data");
    fs::create_dir_all(&data).unwrap();
    make_tree(&t.p("src"), 5);
    let r = repo(&t, None);
    fs::write(
        data.join("profiles.json"),
        serde_json::to_vec(&serde_json::json!([
            { "id": "a", "name": "Docs", "source": t.p("src"), "repo": t.p("repo") },
            { "id": "b", "name": "New", "source": t.p("src"), "repo": t.p("nowhere"), "warn_days": null }
        ]))
        .unwrap(),
    )
    .unwrap();
    let ps = profiles::list(&data).unwrap();
    assert_eq!((ps[0].warn_days, ps[1].warn_days), (Some(7), None));
    let h = health::list(&data).unwrap();
    assert!(h[0].backup.is_none() && h[0].verify.is_none());

    let mut o = backup::Options::new(t.p("src"));
    o.profile = Some("Docs".into());
    let mut b = run(|e| backup::backup(&r, o, e)).unwrap();
    let start = b.started - 10 * DAY;
    b.started = start;
    report::save(&data, &b).unwrap();
    let mut failed = b.clone();
    failed.started = start + DAY;
    failed.outcome = openbackup_core::Outcome::Failed;
    failed.snapshot = None;
    report::save(&data, &failed).unwrap();
    let mut foreign = b.clone();
    foreign.started = start + 2 * DAY;
    foreign.repo_id = "f".repeat(32);
    report::save(&data, &foreign).unwrap();
    let h = health::list(&data).unwrap();
    assert_eq!(h[0].backup.as_ref().unwrap().at, start);
    assert!(h[1].backup.is_none());

    let check = |read: bool| {
        let o = openbackup_core::verify::Options {
            snapshots: vec![],
            read_data: read,
            sample_percent: None,
        };
        run(|e| openbackup_core::verify::verify(&r, &o, e)).unwrap()
    };
    let full = check(true);
    report::save(&data, &full).unwrap();
    let v = |d: &Path| health::list(d).unwrap()[0].verify.clone().unwrap();
    assert_eq!(v(&data).scope, Some(health::Scope::Full));
    assert_eq!(v(&data).snapshots, Some(1));
    let mut meta = check(false);
    meta.started = full.started + 1;
    report::save(&data, &meta).unwrap();
    assert_eq!(v(&data).scope, Some(health::Scope::Metadata));
    let mut cancelled = full.clone();
    cancelled.started = full.started + 2;
    cancelled.outcome = openbackup_core::Outcome::Cancelled;
    report::save(&data, &cancelled).unwrap();
    assert_eq!(v(&data).at, meta.started);

    let mut p = ps[0].clone();
    for bad in [0, 3651] {
        p.warn_days = Some(bad);
        assert!(profiles::save(&data, p.clone()).is_err());
    }
    p.warn_days = Some(30);
    profiles::save(&data, p).unwrap();
    assert_eq!(profiles::list(&data).unwrap()[0].warn_days, Some(30));

    fs::rename(t.p("repo"), t.p("unplugged")).unwrap();
    assert_eq!(
        health::list(&data).unwrap()[0].backup.as_ref().unwrap().at,
        start
    );
}
