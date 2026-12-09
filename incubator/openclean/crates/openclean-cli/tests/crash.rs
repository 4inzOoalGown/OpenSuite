#![cfg(feature = "fault-injection")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

fn run(data: &Path, env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_openclean"));
    c.arg("--data").arg(data).args(args);
    for (k, v) in env {
        c.env(k, v);
    }
    c.output().unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn files_under(p: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                let q = e.path();
                if q.is_dir() {
                    stack.push(q);
                } else {
                    out.push(q);
                }
            }
        }
    }
    out
}

fn old(p: &Path) {
    let t = SystemTime::now() - Duration::from_secs(9 * 86400);
    fs::File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(t)
        .unwrap();
}

struct Case {
    _t: tempfile::TempDir,
    data: PathBuf,
    tmp: PathBuf,
}

fn setup() -> Case {
    let t = tempfile::tempdir().unwrap();
    let tmp = t.path().join("tmp");
    let data = t.path().join("data");
    fs::create_dir_all(tmp.join("job")).unwrap();
    for n in 0..3 {
        let p = tmp.join("job").join(format!("part{n}.bin"));
        fs::write(&p, vec![n as u8 + 1; 40_000]).unwrap();
        old(&p);
    }
    let o = run(
        &data,
        &[],
        &["analyze", "--no-cache", "--temp-dir", tmp.to_str().unwrap()],
    );
    assert!(o.status.success(), "{}", text(&o));
    Case { _t: t, data, tmp }
}

fn intact_somewhere(c: &Case) {
    let here = files_under(&c.tmp.join("job"));
    let held = files_under(&c.data.join("quarantine"))
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "bin"))
        .collect::<Vec<_>>();
    for p in files_under(&c.tmp).into_iter().chain(files_under(&c.data)) {
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            !n.starts_with(".partial") && !n.starts_with(".openclean-restore"),
            "leftover {p:?}"
        );
    }
    for n in 0..3u8 {
        let name = format!("part{n}.bin");
        let found: Vec<_> = here
            .iter()
            .chain(held.iter())
            .filter(|p| p.file_name().unwrap().to_string_lossy() == name)
            .collect();
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        assert_eq!(fs::read(found[0]).unwrap(), vec![n + 1; 40_000]);
    }
}

fn states(c: &Case) -> Vec<String> {
    let mut out = vec![];
    for b in fs::read_dir(c.data.join("quarantine")).unwrap().flatten() {
        let m: serde_json::Value =
            serde_json::from_slice(&fs::read(b.path().join("manifest.json")).unwrap()).unwrap();
        for e in m["entries"].as_array().unwrap() {
            out.push(e["state"].as_str().unwrap().to_string());
        }
    }
    out
}

fn crash_clean(point: &str, copy: bool) -> Case {
    crash_clean_with(point, copy, &[])
}

fn crash_clean_with(point: &str, copy: bool, extra: &[(&str, &str)]) -> Case {
    let c = setup();
    let mut env = vec![("OPENCLEAN_FAULT", point)];
    if copy {
        env.push(("OPENCLEAN_COPY_ALWAYS", "1"));
    }
    env.extend_from_slice(extra);
    let o = run(&c.data, &env, &["clean", "1", "--yes"]);
    aborted(&o, point);
    c
}

fn aborted(o: &Output, point: &str) {
    assert!(!o.status.success(), "{point}: did not stop: {}", text(o));
    assert!(
        !text(o).contains("Error") && !text(o).contains("moved "),
        "{point}: stopped for another reason: {}",
        text(o)
    );
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(o.status.signal(), Some(6), "{point}");
    }
}

fn in_quarantine(c: &Case) -> bool {
    !text(&run(&c.data, &[], &["quarantine"])).trim().is_empty()
}

fn recovers(c: &Case) {
    let o = run(&c.data, &[], &["quarantine"]);
    assert!(o.status.success(), "{}", text(&o));
    intact_somewhere(c);
    assert!(states(c).iter().all(|s| s == "moved"), "{:?}", states(c));
    if let Some(batch) = text(&o).split_whitespace().next() {
        let r = run(&c.data, &[], &["restore", batch]);
        assert!(r.status.success(), "{}", text(&r));
    }
    for n in 0..3u8 {
        assert_eq!(
            fs::read(c.tmp.join("job").join(format!("part{n}.bin"))).unwrap(),
            vec![n + 1; 40_000]
        );
    }
}

#[test]
fn interrupted_rename_before_and_after_the_move() {
    for (point, moved) in [("after-pending", false), ("after-moved", true)] {
        let c = crash_clean(point, false);
        assert_eq!(in_quarantine(&c), moved, "{point}");
        assert_eq!(c.tmp.join("job").exists(), !moved, "{point}");
        recovers(&c);
    }
}

#[test]
fn interrupted_copy_at_every_step() {
    for (point, moved) in [
        ("after-pending", false),
        ("mid-copy", false),
        ("after-copied", true),
        ("mid-source-removal", true),
        ("after-moved", true),
    ] {
        let c = crash_clean(point, true);
        intact_somewhere_after_recovery(&c, point);
        assert_eq!(in_quarantine(&c), moved, "{point}");
        assert_eq!(c.tmp.join("job").exists(), !moved, "{point}");
        if point == "mid-source-removal" {
            let h = text(&run(&c.data, &[], &["history"]));
            assert!(h.contains("recover"), "{h}");
        }
        recovers(&c);
    }
}

#[test]
fn interrupted_at_the_identity_check_comparison_and_rollback() {
    for (point, copy, extra) in [
        ("after-rename", false, vec![]),
        ("before-source-removal", true, vec![]),
        ("mid-rollback", true, vec![("OPENCLEAN_INJECT", "unlink:2")]),
    ] {
        let c = crash_clean_with(point, copy, &extra);
        intact_somewhere_after_recovery(&c, point);
        assert!(in_quarantine(&c), "{point}");
        assert!(!c.tmp.join("job").exists(), "{point}");
        recovers(&c);
    }
}

#[test]
fn a_removal_failure_without_a_crash_puts_everything_back() {
    let c = setup();
    let o = run(
        &c.data,
        &[
            ("OPENCLEAN_COPY_ALWAYS", "1"),
            ("OPENCLEAN_INJECT", "unlink:2"),
        ],
        &["clean", "1", "--yes"],
    );
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("put back"), "{}", text(&o));
    assert!(!in_quarantine(&c));
    intact_somewhere(&c);
    for n in 0..3u8 {
        assert_eq!(
            fs::read(c.tmp.join("job").join(format!("part{n}.bin"))).unwrap(),
            vec![n + 1; 40_000]
        );
    }
}

fn intact_somewhere_after_recovery(c: &Case, point: &str) {
    let o = run(&c.data, &[], &["history"]);
    assert!(o.status.success(), "{point}: {}", text(&o));
    intact_somewhere(c);
}

#[test]
fn interrupted_restore_is_finished_or_undone() {
    for (point, copy) in [
        ("restore-after-rename", false),
        ("restore-after-copy", true),
        ("restore-after-rename", true),
    ] {
        let c = setup();
        let env: Vec<(&str, &str)> = if copy {
            vec![("OPENCLEAN_COPY_ALWAYS", "1")]
        } else {
            vec![]
        };
        let o = run(&c.data, &env, &["clean", "1", "--yes"]);
        assert!(o.status.success(), "{}", text(&o));
        let batch = text(&run(&c.data, &[], &["quarantine"]))
            .split_whitespace()
            .next()
            .unwrap()
            .to_string();
        let mut env2 = env.clone();
        env2.push(("OPENCLEAN_FAULT", point));
        let o = run(&c.data, &env2, &["restore", &batch]);
        aborted(&o, point);
        let o = run(&c.data, &[], &["quarantine"]);
        assert!(o.status.success(), "{}", text(&o));
        intact_somewhere(&c);
        for n in 0..3u8 {
            assert_eq!(
                fs::read(c.tmp.join("job").join(format!("part{n}.bin"))).unwrap(),
                vec![n + 1; 40_000],
                "{point}"
            );
        }
        assert!(text(&o).trim().is_empty(), "{point}: {}", text(&o));
    }
}

#[cfg(unix)]
#[test]
fn a_folder_swapped_for_a_link_during_removal_never_reaches_the_target() {
    use std::fs;
    let t = tempfile::tempdir().unwrap();
    let victim = t.path().join("victim");
    let outside = t.path().join("outside");
    for d in ["a", "b", "c"] {
        fs::create_dir_all(victim.join(d)).unwrap();
        fs::write(victim.join(d).join("f"), d).unwrap();
    }
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("f"), b"keep").unwrap();
    let mut swapped = 0;
    openclean_core::fsx::remove_tree(&victim, &mut |_| {
        for d in ["a", "b", "c"] {
            let p = victim.join(d);
            if fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
                fs::remove_dir_all(&p).unwrap();
                std::os::unix::fs::symlink(&outside, &p).unwrap();
                swapped += 1;
            }
        }
    })
    .unwrap();
    assert!(swapped > 0);
    assert!(!victim.exists());
    assert_eq!(fs::read(outside.join("f")).unwrap(), b"keep");
}
