#![cfg(any(target_os = "linux", windows))]

use openmonitor_core::procctl::{EndResult, EndState, ProcDetails, POLITE};
use openmonitor_core::service::Service;
use serde_json::json;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Own(Child);

impl Drop for Own {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Own {
    fn spawn(cmd: &mut Command) -> Own {
        Own(cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap())
    }

    fn sleeper() -> Own {
        if cfg!(windows) {
            Own::spawn(Command::new("ping").args(["-n", "60", "127.0.0.1"]))
        } else {
            Own::spawn(Command::new("sleep").arg("60"))
        }
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }

    fn alive(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
}

fn eventually<T>(mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < end, "condition not met");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn details(s: &Service, p: &Own, name: &str) -> ProcDetails {
    eventually(|| {
        s.process_details(p.pid(), None)
            .unwrap()
            .filter(|d| d.name.starts_with(name) && d.command.get().is_some())
    })
}

fn code(r: &EndResult) -> &str {
    r.reason.as_ref().map_or("", |r| r.code.as_str())
}

#[test]
fn details_describe_a_running_process() {
    let s = Service::new(None);
    let p = Own::sleeper();
    let name = if cfg!(windows) { "PING" } else { "sleep" };
    let d = eventually(|| {
        s.process_details(p.pid(), None)
            .unwrap()
            .filter(|d| d.name.to_lowercase().starts_with(&name.to_lowercase()))
            .filter(|d| d.command.get().is_some())
    });
    assert_eq!(d.pid, p.pid());
    assert!(!d.key.is_empty() && d.blocked.is_none(), "{d:?}");
    assert!(d.path.get().unwrap().to_lowercase().contains("/sleep") || cfg!(windows));
    assert!(d.command.get().unwrap().contains("60"));
    assert_eq!(d.parent.get().unwrap().pid, std::process::id());
    assert!(!d.user.get().unwrap().is_empty());
    assert!(*d.threads.get().unwrap() >= 1 && *d.rss.get().unwrap() > 0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert!(now.abs_diff(*d.start_ms.get().unwrap()) < 60_000);
    assert!(d.cpu.get().is_none());
    s.set_processes(true, Some(500));
    let cpu = eventually(|| {
        let d = s.process_details(p.pid(), Some(&d.key)).unwrap().unwrap();
        d.cpu.get().copied()
    });
    assert!((0.0..=100.5).contains(&cpu));
    s.set_processes(false, None);
    assert!(s.process_details(p.pid(), Some("1")).unwrap().is_none());
}

#[test]
fn ends_only_the_confirmed_process() {
    let s = Service::new(None);
    let mut p = Own::sleeper();
    let mut other = Own::sleeper();
    let d = eventually(|| s.process_details(p.pid(), None).unwrap());
    for key in ["", "1", "x"] {
        let r = s.end_process(p.pid(), key, !POLITE);
        assert_eq!((r.state, code(&r)), (EndState::Gone, "proc.changed"));
    }
    assert!(p.alive());
    let r = s.end_process(p.pid(), &d.key, !POLITE);
    assert_eq!(r.state, EndState::Ended, "{r:?}");
    assert!(!eventually(|| (!p.alive()).then_some(false)));
    assert!(other.alive());
    let r = s.end_process(p.pid(), &d.key, !POLITE);
    assert_eq!((r.state, code(&r)), (EndState::Gone, "proc.gone"));
    assert!(s.process_details(p.pid(), None).unwrap().is_none());
}

#[test]
fn refuses_itself_and_its_parent_through_the_service() {
    let s = Service::new(None);
    let me = std::process::id();
    let d = s.process_details(me, None).unwrap().unwrap();
    assert_eq!(d.blocked.unwrap().code, "proc.own");
    for force in [false, true] {
        let r = s
            .dispatch(
                "end_process",
                &json!({"pid": me, "key": "x", "force": force}),
            )
            .unwrap();
        assert_eq!(r["state"], "refused", "{r}");
    }
    let parent = d.parent.get().unwrap().pid;
    let d = s.process_details(parent, None).unwrap().unwrap();
    assert_eq!(d.blocked.unwrap().code, "proc.own_parent");
    let r = s.end_process(parent, "x", !POLITE);
    assert_eq!(code(&r), "proc.own_parent");
    assert!(s.dispatch("end_process", &json!({"pid": me})).is_err());
    assert!(s.dispatch("end_process", &json!({"key": "1"})).is_err());
}

#[cfg(windows)]
#[test]
fn windows_needs_the_forced_end() {
    let s = Service::new(None);
    let mut p = Own::sleeper();
    let d = details(&s, &p, "");
    assert!(!d.polite);
    let r = s.end_process(p.pid(), &d.key, false);
    assert_eq!((r.state, code(&r)), (EndState::Refused, "proc.only_force"));
    assert!(p.alive());
}

#[cfg(target_os = "linux")]
#[test]
fn forcing_needs_a_polite_request_first() {
    let s = Service::new(None);
    let dir = tempfile::tempdir().unwrap();
    let ready = dir.path().join("ready");
    let script = "trap '' TERM; : > \"$1\"; while :; do sleep 0.1; done";
    let mut p = Own::spawn(Command::new("sh").args(["-c", script, "sh"]).arg(&ready));
    eventually(|| ready.exists().then_some(()));
    let d = details(&s, &p, "sh");
    assert!(d.polite);
    let r = s.end_process(p.pid(), &d.key, true);
    assert_eq!((r.state, code(&r)), (EndState::Refused, "proc.ask_first"));
    assert!(p.alive());
    let r = s.end_process(p.pid(), &d.key, false);
    assert_eq!(r.state, EndState::Running, "{r:?}");
    assert!(p.alive());
    let r = s.end_process(p.pid(), "1", true);
    assert_eq!(code(&r), "proc.ask_first");
    let r = s.end_process(p.pid(), &d.key, true);
    assert_eq!(r.state, EndState::Ended, "{r:?}");
    eventually(|| (!p.alive()).then_some(()));
}

#[cfg(target_os = "linux")]
#[test]
fn access_denied_is_reported() {
    if unsafe { libc::geteuid() } != 0 {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("ask");
    let me = std::env::current_exe().unwrap();
    std::fs::copy(me, &exe).unwrap();
    use std::os::unix::{fs::PermissionsExt, process::CommandExt};
    std::fs::set_permissions(dir.path(), PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::set_permissions(&exe, PermissionsExt::from_mode(0o755)).unwrap();
    let mut p = Own::sleeper();
    let d = details(&Service::new(None), &p, "sleep");
    let mut ask = Command::new(&exe);
    ask.args(["--exact", "helper_other_user", "--ignored", "--nocapture"])
        .env("OM_TARGET", format!("{} {}", p.pid(), d.key))
        .current_dir("/")
        .uid(65534)
        .gid(65534);
    let o = eventually(|| match ask.output() {
        Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => None,
        r => Some(r.unwrap()),
    });
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains("state=Denied code=proc.access"), "{text}");
    assert!(text.contains("path=proc.denied"), "{text}");
    assert!(p.alive());
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "helper"]
fn helper_other_user() {
    let Ok(t) = std::env::var("OM_TARGET") else {
        return;
    };
    let (pid, key) = t.split_once(' ').unwrap();
    let pid = pid.parse().unwrap();
    let s = Service::new(None);
    let d = s.process_details(pid, None).unwrap().unwrap();
    if let openmonitor_core::Avail::Unavailable { code, .. } = d.path {
        println!("path={code}");
    }
    let r = s.end_process(pid, key, false);
    println!("state={:?} code={}", r.state, code(&r));
}
