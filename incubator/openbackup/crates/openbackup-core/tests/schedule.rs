mod fixtures;

use fixtures::*;
use openbackup_core::backup::{backup, Options};
use openbackup_core::destination::{self, Destination, Probe};
use openbackup_core::profiles::{self, Profile};
use openbackup_core::repo::Repo;
use openbackup_core::report::Outcome;
use openbackup_core::schedule::{
    self, interval_ms, plan, tick, Ctx, Due, EventKind, Every, JobKind, Reason, Run, Schedule,
    State, VerifyMode,
};
use openbackup_core::service;
use openbackup_core::verify::{self, verify};
use std::cell::Cell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const H: i64 = 3_600_000;
const D: i64 = 24 * H;
const T0: i64 = 1_796_774_400_000;

fn prof(id: &str, s: Schedule) -> Profile {
    Profile {
        id: id.into(),
        name: format!("profile {id}"),
        source: "/src".into(),
        repo: "/repo".into(),
        schedule: s,
        ..Default::default()
    }
}

fn hourly() -> Schedule {
    Schedule {
        enabled: true,
        every: Every::Hourly,
        ..Default::default()
    }
}

fn ran(st: &mut State, id: &str, kind: JobKind, at: i64) {
    let r = Run {
        at,
        finished: at + 1000,
        reason: Reason::Scheduled,
        outcome: "completed".into(),
        message: None,
        report: None,
        snapshot: None,
    };
    let s = st.get_mut(id).unwrap();
    match kind {
        JobKind::Backup => s.last_backup = Some(r),
        JobKind::Verify => s.last_verify = Some(r),
    }
}

#[test]
fn intervals_and_next_run_follow_the_injected_clock() {
    assert_eq!(interval_ms(Every::Hourly, 0), H);
    assert_eq!(interval_ms(Every::Daily, 0), D);
    assert_eq!(interval_ms(Every::Weekly, 0), 7 * D);
    assert_eq!(interval_ms(Every::Custom, 15), 15 * 60_000);
    let ps = vec![prof("a", hourly())];
    let mut st = State::new();
    let (due, ev) = plan(T0, T0, &ps, &mut st);
    assert!(
        due.is_empty() && ev.is_empty(),
        "enabling does not run at once"
    );
    assert_eq!(
        schedule::next_backup(&ps[0].schedule, &st["a"]),
        Some(T0 + H)
    );
    assert!(plan(T0 + H - 1, T0, &ps, &mut st).0.is_empty());
    let (due, _) = plan(T0 + H, T0, &ps, &mut st);
    assert_eq!(
        due,
        vec![Due {
            profile: "a".into(),
            kind: JobKind::Backup,
            reason: Reason::Scheduled,
            slot: T0 + H
        }]
    );
    ran(&mut st, "a", JobKind::Backup, T0 + H + 5000);
    assert_eq!(
        schedule::next_backup(&ps[0].schedule, &st["a"]),
        Some(T0 + 2 * H + 5000)
    );
    assert!(plan(T0 + 2 * H, T0, &ps, &mut st).0.is_empty());
    assert_eq!(plan(T0 + 2 * H + 5000, T0, &ps, &mut st).0.len(), 1);

    let mut custom = hourly();
    custom.every = Every::Custom;
    custom.minutes = 15;
    let ps = vec![prof("a", custom)];
    assert!(
        plan(T0 + 3 * H, T0, &ps, &mut st).0.is_empty(),
        "a changed interval starts from now"
    );
    assert_eq!(
        schedule::next_backup(&ps[0].schedule, &st["a"]),
        Some(T0 + 3 * H + 15 * 60_000)
    );
    let mut off = ps[0].schedule.clone();
    off.enabled = false;
    let ps = vec![prof("a", off)];
    assert!(plan(T0 + 9 * D, T0, &ps, &mut st).0.is_empty());
    assert_eq!(schedule::next_backup(&ps[0].schedule, &st["a"]), None);
    assert!(plan(T0, T0, &[], &mut st).0.is_empty());
    assert!(st.is_empty(), "state of deleted profiles is dropped");
}

#[test]
fn a_run_missed_while_the_app_was_closed_runs_once_or_is_reported() {
    let mut daily = Schedule {
        enabled: true,
        every: Every::Daily,
        ..Default::default()
    };
    let ps = vec![prof("a", daily.clone())];
    let mut st = State::new();
    plan(T0, T0, &ps, &mut st);
    let started = T0 + 3 * D + H;
    let (due, ev) = plan(started, started, &ps, &mut st);
    assert_eq!(due.len(), 1, "three missed days run once");
    assert_eq!(due[0].reason, Reason::Missed);
    assert_eq!(due[0].slot, T0 + D);
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].kind, EventKind::MissedRun);
    assert!(ev[0].notify);
    ran(&mut st, "a", JobKind::Backup, started);
    assert!(plan(started + 60_000, started, &ps, &mut st).0.is_empty());
    let (due, ev) = plan(started + D, started, &ps, &mut st);
    assert_eq!(
        due[0].reason,
        Reason::Scheduled,
        "a slot while the app runs is not missed"
    );
    assert!(ev.is_empty());

    daily.run_missed = false;
    daily.notify.missed = false;
    let ps = vec![prof("b", daily)];
    let mut st = State::new();
    plan(T0, T0, &ps, &mut st);
    let started = T0 + 2 * D;
    let (due, ev) = plan(started, started, &ps, &mut st);
    assert!(due.is_empty(), "not run when the profile says so");
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].kind, EventKind::Missed);
    assert!(!ev[0].notify, "missed notifications can be turned off");
    assert_eq!(st["b"].missed, Some(T0 + D));
    assert_eq!(
        schedule::next_backup(&ps[0].schedule, &st["b"]),
        Some(started + D)
    );
    assert!(plan(started + 1, started, &ps, &mut st).0.is_empty());
}

#[test]
fn verification_has_its_own_schedule() {
    let s = Schedule {
        enabled: true,
        every: Every::Daily,
        verify: VerifyMode::Sampled,
        verify_every: Every::Weekly,
        sample_percent: 20,
        ..Default::default()
    };
    let ps = vec![prof("a", s)];
    let mut st = State::new();
    plan(T0, T0, &ps, &mut st);
    let (due, _) = plan(T0 + D, T0, &ps, &mut st);
    assert_eq!(
        due.iter().map(|d| d.kind).collect::<Vec<_>>(),
        vec![JobKind::Backup]
    );
    ran(&mut st, "a", JobKind::Backup, T0 + D);
    let (due, _) = plan(T0 + 7 * D, T0, &ps, &mut st);
    assert_eq!(
        due.iter().map(|d| d.kind).collect::<Vec<_>>(),
        vec![JobKind::Backup, JobKind::Verify]
    );
    assert!(s_validate(Schedule {
        every: Every::Custom,
        minutes: 0,
        ..Default::default()
    }));
    assert!(s_validate(Schedule {
        sample_percent: 0,
        ..Default::default()
    }));
    assert!(!s_validate(Schedule::default()));
}

fn s_validate(s: Schedule) -> bool {
    s.validate().is_err()
}

struct Fx {
    t: T,
    data: PathBuf,
}

fn setup(encrypted: bool) -> Fx {
    let t = T::new();
    make_tree(&t.p("src"), 41);
    let pw = encrypted.then_some("pw");
    Repo::init(&t.p("repo"), pw, fast_kdf()).unwrap();
    let data = t.p("data");
    Fx { t, data }
}

fn save(fx: &Fx, repo: &Path, s: Schedule) -> Profile {
    profiles::save(
        &fx.data,
        Profile {
            name: "Docs".into(),
            source: fx.t.p("src").display().to_string(),
            repo: repo.display().to_string(),
            schedule: s,
            ..Default::default()
        },
    )
    .unwrap()
}

fn custom(minutes: u32) -> Schedule {
    Schedule {
        enabled: true,
        every: Every::Custom,
        minutes,
        ..Default::default()
    }
}

fn ok_probe(_: &Path) -> io::Result<()> {
    Ok(())
}

#[test]
fn scheduler_runs_real_backups_and_retries_an_unavailable_destination_next_interval() {
    let fx = setup(false);
    let p = save(&fx, &fx.t.p("repo"), custom(30));
    let now = Cell::new(T0);
    let clock = || now.get();
    let no = AtomicBool::new(false);
    let free = |_: &Path| Ok(1u64 << 40);
    let cx = Ctx {
        data: &fx.data,
        clock: &clock,
        started: T0,
        mounts: &[],
        write_probe: &destination::probe_write,
        free: &free,
    };
    let runs = Cell::new(0);
    let mut runner = |p: &Profile, k: JobKind, _: &Due| {
        runs.set(runs.get() + 1);
        let mut sink = |_: &openbackup_core::Progress| {};
        let mut env = openbackup_core::Env {
            cancel: &no,
            free: &free,
            progress: &mut sink,
        };
        Some(service::scheduled_job(&fx.data, p, k, &mut env))
    };
    assert!(tick(&cx, &mut runner).unwrap().is_empty());
    now.set(T0 + 30 * 60_000);
    let ev = tick(&cx, &mut runner).unwrap();
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(ev[0].kind, EventKind::Success);
    let st = schedule::load_state(&fx.data);
    let last = st[&p.id].last_backup.clone().unwrap();
    assert_eq!(last.outcome, "completed");
    let repo = Repo::open(&fx.t.p("repo"), None).unwrap();
    assert_eq!(
        repo.list("snapshots").unwrap(),
        vec![last.snapshot.clone().unwrap()]
    );
    assert_eq!(st[&p.id].repo_id.as_deref(), Some(repo.config.id.as_str()));
    let h = openbackup_core::report::history(&fx.data).unwrap();
    assert!(h
        .iter()
        .any(|e| e.snapshot == last.snapshot && e.profile.as_deref() == Some("Docs")));

    fs::rename(fx.t.p("repo"), fx.t.p("repo-away")).unwrap();
    now.set(T0 + 60 * 60_000);
    let ev = tick(&cx, &mut runner).unwrap();
    assert_eq!(
        runs.get(),
        1,
        "nothing is run against an unavailable destination"
    );
    assert_eq!(ev[0].kind, EventKind::Unavailable);
    assert!(
        ev[0].message.contains("destination unavailable"),
        "{}",
        ev[0].message
    );
    assert!(!fx.t.p("repo").exists(), "nothing was created");
    let st = schedule::load_state(&fx.data);
    assert_eq!(
        st[&p.id].last_backup.as_ref().unwrap().outcome,
        "destination_unavailable"
    );
    assert_eq!(st[&p.id].destination.as_ref().unwrap().code, "missing");
    let ps = profiles::list(&fx.data).unwrap();
    assert_eq!(
        schedule::next_backup(&ps[0].schedule, &st[&p.id]),
        Some(T0 + 90 * 60_000),
        "retried at the next interval"
    );
    now.set(T0 + 89 * 60_000);
    assert!(tick(&cx, &mut runner).unwrap().is_empty());
    fs::rename(fx.t.p("repo-away"), fx.t.p("repo")).unwrap();
    now.set(T0 + 90 * 60_000);
    let ev = tick(&cx, &mut runner).unwrap();
    assert_eq!(ev[0].kind, EventKind::Success);
    assert_eq!(runs.get(), 2);

    Repo::init(&fx.t.p("other"), None, fast_kdf()).unwrap();
    let st = schedule::load_state(&fx.data);
    let mut moved = ps[0].clone();
    moved.repo = fx.t.p("other").display().to_string();
    let probe = Probe {
        mounts: &[],
        write: &ok_probe,
        free: &free,
        now: T0,
    };
    let s = destination::check(
        Path::new(&moved.repo),
        &moved.destination,
        st[&p.id].repo_id.as_deref(),
        &probe,
    );
    assert_eq!(s.code, "other_repository", "{s:?}");
}

#[test]
fn encrypted_repositories_need_the_password_once_per_session() {
    let fx = setup(true);
    let p = save(&fx, &fx.t.p("repo"), custom(10));
    let no = AtomicBool::new(false);
    let free = |_: &Path| Ok(1u64 << 40);
    let mut sink = |_: &openbackup_core::Progress| {};
    let mut env = openbackup_core::Env {
        cancel: &no,
        free: &free,
        progress: &mut sink,
    };
    let o = service::scheduled_job(&fx.data, &p, JobKind::Backup, &mut env);
    assert_eq!(o.outcome, "failed");
    assert!(o.message.unwrap().contains("password needed"));
    let st = service::schedule_status(&fx.data, T0).unwrap();
    assert_eq!(st[0]["unlocked"], false);
    let args = serde_json::json!({ "repo": fx.t.p("repo"), "password": "pw" });
    service::dispatch(&fx.data, "session_unlock", &args, &no, &free, &mut |_| {}).unwrap();
    let st = service::schedule_status(&fx.data, T0).unwrap();
    assert_eq!(st[0]["unlocked"], true);
    assert_eq!(st[0]["next_backup"], T0 + 10 * 60_000);
    let o = service::scheduled_job(&fx.data, &p, JobKind::Backup, &mut env);
    assert_eq!(o.outcome, "completed", "{:?}", o.message);
    let mut s = p.schedule.clone();
    s.verify = VerifyMode::Sampled;
    s.sample_percent = 50;
    let mut p2 = p.clone();
    p2.schedule = s;
    let o = service::scheduled_job(&fx.data, &p2, JobKind::Verify, &mut env);
    assert_eq!(o.outcome, "completed", "{:?}", o.message);
    let repo = Repo::open(&fx.t.p("repo"), Some("pw")).unwrap();
    assert!(
        repo.verified().is_empty(),
        "a sampled verification marks nothing as verified"
    );
    p2.schedule.verify = VerifyMode::Full;
    let o = service::scheduled_job(&fx.data, &p2, JobKind::Verify, &mut env);
    assert_eq!(o.outcome, "completed");
    assert_eq!(repo.verified().len(), 1);
}

#[test]
fn sampled_verification_reads_part_of_the_packs() {
    let t = T::new();
    let repo = Repo::init(&t.p("repo"), None, fast_kdf()).unwrap();
    let mut r = Rng::new(5);
    for i in 0..5 {
        write(&t.p(&format!("src/{i}.bin")), &r.bytes(1 << 20));
        run(|e| backup(&repo, Options::new(t.p("src")), e)).unwrap();
    }
    assert_eq!(repo.all_packs().unwrap().len(), 5);
    let v = run(|e| {
        verify(
            &repo,
            &verify::Options {
                snapshots: vec![],
                read_data: true,
                sample_percent: Some(20),
            },
            e,
        )
    })
    .unwrap();
    assert_eq!(v.outcome, Outcome::Completed);
    assert_eq!(stat(&v, "packs_sampled"), 1);
    assert!(stat(&v, "chunks_checked") >= 1 && stat(&v, "chunks_checked") < 5);
    assert_eq!(stat(&v, "snapshots_verified"), 0);
}

struct Dest {
    t: T,
    repo: PathBuf,
}

fn dest() -> Dest {
    let t = T::new();
    let repo = t.p("share/backups");
    fs::create_dir_all(t.p("share")).unwrap();
    Repo::init(&repo, None, fast_kdf()).unwrap();
    Dest { t, repo }
}

#[test]
fn missing_destination_folder_is_reported() {
    let d = dest();
    let free = |_: &Path| Ok(1u64 << 30);
    let probe = Probe {
        mounts: &[],
        write: &destination::probe_write,
        free: &free,
        now: T0,
    };
    let s = destination::check(
        &d.t.p("nowhere/repo"),
        &Destination::default(),
        None,
        &probe,
    );
    assert!(!s.available);
    assert_eq!(s.code, "missing");
    assert!(s.message.starts_with("destination unavailable"));
    let s = destination::check(&d.t.p("share"), &Destination::default(), None, &probe);
    assert_eq!(s.code, "not_repository", "{s:?}");
    let s = destination::check(&d.repo, &Destination::default(), None, &probe);
    assert!(s.available, "{s:?}");
    assert_eq!(s.free, Some(1 << 30));
    assert!(
        fs::read_dir(d.repo.join("tmp")).unwrap().next().is_none(),
        "the probe file is removed"
    );
}

#[cfg(unix)]
fn make_read_only(dir: &Path, on: bool) -> bool {
    use std::os::unix::fs::PermissionsExt;
    if !on {
        let _ = std::process::Command::new("chattr")
            .arg("-i")
            .arg(dir)
            .status();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
        return false;
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
    if destination::probe_write(dir).is_err() {
        return true;
    }
    let st = std::process::Command::new("chattr")
        .arg("+i")
        .arg(dir)
        .status();
    st.is_ok_and(|s| s.success()) && destination::probe_write(dir).is_err()
}

#[cfg(not(unix))]
fn make_read_only(_: &Path, _: bool) -> bool {
    false
}

#[test]
fn read_only_destination_is_reported() {
    let d = dest();
    let free = |_: &Path| Ok(1u64 << 30);
    let tmp = d.repo.join("tmp");
    let real = make_read_only(&tmp, true);
    let injected = |_: &Path| -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Read-only file system (os error 30)",
        ))
    };
    let probe = Probe {
        mounts: &[],
        write: if real {
            &destination::probe_write
        } else {
            &injected
        },
        free: &free,
        now: T0,
    };
    eprintln!(
        "read-only destination: {}",
        if real {
            "real read-only folder"
        } else {
            "write error injected (no way to make the folder read-only here)"
        }
    );
    let s = destination::check(&d.repo, &Destination::default(), None, &probe);
    make_read_only(&tmp, false);
    assert!(!s.available);
    assert_eq!(s.code, "read_only", "{s:?}");
    assert!(s.message.contains("not writable"), "{}", s.message);
}

#[cfg(unix)]
#[test]
fn an_unmounted_network_share_is_detected_and_never_written_to() {
    use openbackup_core::destination::Mount;
    let d = dest();
    let share = fs::canonicalize(d.t.p("share")).unwrap();
    let root = Mount {
        point: PathBuf::from("/"),
        fs_type: "ext4".into(),
        source: "/dev/sda1".into(),
    };
    let nas = Mount {
        point: share.clone(),
        fs_type: "cifs".into(),
        source: "//nas/backups".into(),
    };
    let repo_s = d.repo.display().to_string();
    let mut dst = Destination {
        network: true,
        ..Default::default()
    };
    destination::prepare(&mut dst, &repo_s, &[root.clone(), nas.clone()]).unwrap();
    assert_eq!(dst.mount_point.as_deref(), Some(share.to_str().unwrap()));
    assert_eq!(dst.fs_type.as_deref(), Some("cifs"));
    assert!(dst.repo_id.is_some());
    let e =
        destination::prepare(&mut dst.clone(), &repo_s, std::slice::from_ref(&root)).unwrap_err();
    assert!(
        e.to_string().contains("not on a mounted network share"),
        "{e}"
    );

    let free = |_: &Path| Ok(1u64 << 30);
    let writes = Cell::new(0);
    let counting = |p: &Path| {
        writes.set(writes.get() + 1);
        destination::probe_write(p)
    };
    let probe = |m: &'static [Mount]| Probe {
        mounts: m,
        write: &counting,
        free: &free,
        now: T0,
    };
    let mounted: &'static [Mount] = Box::leak(vec![root.clone(), nas].into_boxed_slice());
    let s = destination::check(&d.repo, &dst, None, &probe(mounted));
    assert!(s.available, "{s:?}");
    assert_eq!(s.fs_type.as_deref(), Some("cifs"));
    assert_eq!(writes.get(), 1);

    let unmounted: &'static [Mount] = Box::leak(vec![root.clone()].into_boxed_slice());
    let s = destination::check(&d.repo, &dst, None, &probe(unmounted));
    assert!(!s.available);
    assert_eq!(s.code, "not_mounted", "{s:?}");
    assert!(s.message.contains("not mounted"), "{}", s.message);
    assert_eq!(writes.get(), 1, "nothing is written into the mount point");

    let other = Mount {
        point: share,
        fs_type: "ext4".into(),
        source: "/dev/sdb1".into(),
    };
    let wrong: &'static [Mount] = Box::leak(vec![root, other].into_boxed_slice());
    let s = destination::check(&d.repo, &dst, None, &probe(wrong));
    assert_eq!(
        s.code, "not_mounted",
        "a different file system at the mount point: {s:?}"
    );
    assert_eq!(writes.get(), 1);

    let unc = Destination {
        network: true,
        ..Default::default()
    };
    let s = destination::check(
        Path::new(r"\\no-such-server-obk\share\backups"),
        &unc,
        None,
        &probe(&[]),
    );
    assert_eq!(s.code, "unreachable", "{s:?}");
    assert!(
        s.message.contains(r"\\no-such-server-obk\share"),
        "{}",
        s.message
    );
}

#[test]
fn profiles_keep_schedule_and_destination() {
    let fx = setup(false);
    let mut bad = custom(0);
    bad.minutes = 0;
    let e = profiles::save(
        &fx.data,
        Profile {
            name: "x".into(),
            source: "/s".into(),
            repo: "/r".into(),
            schedule: bad,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(e.to_string().contains("minutes"), "{e}");
    let p = save(&fx, &fx.t.p("repo"), custom(45));
    let back = &profiles::list(&fx.data).unwrap()[0];
    assert_eq!(back.schedule.minutes, 45);
    assert!(back.schedule.enabled);
    assert_eq!(back.destination.repo_id, p.destination.repo_id);
    assert!(back.destination.repo_id.is_some());
    let old =
        r#"[{"id":"a1","name":"Old","source":"/s","repo":"/r","excludes":[],"keep_last":null}]"#;
    fs::write(fx.data.join("profiles.json"), old).unwrap();
    let ps = profiles::list(&fx.data).unwrap();
    assert!(
        !ps[0].schedule.enabled,
        "profiles from version 0.1 load without a schedule"
    );
    assert!(!ps[0].destination.network);
}

#[test]
fn a_job_deferred_while_the_app_is_busy_runs_at_the_next_tick() {
    let fx = setup(false);
    let p = save(&fx, &fx.t.p("repo"), custom(30));
    let now = Cell::new(T0);
    let clock = || now.get();
    let free = |_: &Path| Ok(1u64 << 40);
    let cx = Ctx {
        data: &fx.data,
        clock: &clock,
        started: T0,
        mounts: &[],
        write_probe: &ok_probe,
        free: &free,
    };
    let busy = Cell::new(true);
    let runs = Cell::new(0);
    let mut runner = |_: &Profile, _: JobKind, _: &Due| {
        if busy.get() {
            return None;
        }
        runs.set(runs.get() + 1);
        Some(schedule::Outcome {
            outcome: "completed".into(),
            ..Default::default()
        })
    };
    assert!(tick(&cx, &mut runner).unwrap().is_empty());
    now.set(T0 + 30 * 60_000);
    assert!(tick(&cx, &mut runner).unwrap().is_empty());
    assert_eq!(runs.get(), 0);
    assert!(schedule::load_state(&fx.data)[&p.id].last_backup.is_none());
    busy.set(false);
    now.set(T0 + 30 * 60_000 + 30_000);
    let ev = tick(&cx, &mut runner).unwrap();
    assert_eq!(runs.get(), 1);
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].kind, EventKind::Success);
}
