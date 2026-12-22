use crate::Avail;
use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod sys;
#[cfg(windows)]
#[path = "windows.rs"]
mod sys;
#[cfg(not(any(target_os = "linux", windows)))]
#[path = "other.rs"]
mod sys;

pub const POLITE: bool = sys::POLITE;

const WAIT_MS: u32 = 1500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    pub code: String,
    pub reason: String,
}

fn why(code: &str, reason: impl Into<String>) -> Reason {
    Reason {
        code: code.into(),
        reason: reason.into(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parent {
    pub pid: u32,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcDetails {
    pub pid: u32,
    pub key: String,
    pub name: String,
    pub path: Avail<String>,
    pub command: Avail<String>,
    pub parent: Avail<Parent>,
    pub start_ms: Avail<u64>,
    pub user: Avail<String>,
    pub threads: Avail<u32>,
    pub rss: Avail<u64>,
    pub cpu: Avail<f32>,
    pub polite: bool,
    pub blocked: Option<Reason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EndState {
    Ended,
    Running,
    Refused,
    Denied,
    Gone,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EndResult {
    pub state: EndState,
    pub reason: Option<Reason>,
}

impl EndResult {
    fn plain(state: EndState) -> EndResult {
        EndResult {
            state,
            reason: None,
        }
    }

    fn with(state: EndState, reason: Reason) -> EndResult {
        EndResult {
            state,
            reason: Some(reason),
        }
    }

    pub(crate) fn ask_first() -> EndResult {
        EndResult::with(
            EndState::Refused,
            why(
                "proc.ask_first",
                "the program must be asked to quit before it can be forced",
            ),
        )
    }
}

enum Fail {
    Gone,
    Denied,
    Other(String),
}

struct Facts {
    key: Option<String>,
    start_ms: Option<u64>,
    name: String,
    names: Vec<String>,
    parent: Option<Parent>,
    ancestors: Vec<u32>,
    threads: Option<u32>,
    kernel: bool,
    critical: bool,
}

struct Extra {
    path: Avail<String>,
    command: Avail<String>,
    user: Avail<String>,
    rss: Avail<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
}

const THIS_OS: Os = if cfg!(windows) {
    Os::Windows
} else {
    Os::Linux
};

#[derive(Debug, Clone, Default)]
pub struct Subject<'a> {
    pub pid: u32,
    pub names: Vec<&'a str>,
    pub ancestors: Vec<u32>,
    pub kernel: bool,
    pub critical: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Me {
    pub pid: u32,
    pub parent: Option<u32>,
}

const WINDOWS_CRITICAL: &[&str] = &[
    "[system process]",
    "system idle process",
    "system interrupts",
    "system",
    "secure system",
    "registry",
    "memory compression",
    "memcompression",
    "vmmem",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "logonui",
    "services",
    "lsass",
    "lsaiso",
    "lsm",
    "svchost",
    "dwm",
    "fontdrvhost",
    "wudfhost",
];

const LINUX_CRITICAL: &[&str] = &[
    "init",
    "systemd",
    "(sd-pam)",
    "openrc-init",
    "runit",
    "runsvdir",
    "s6-svscan",
    "dbus-daemon",
    "dbus-broker",
    "dbus-broker-launch",
    "dbus-broker-lau",
    "xorg",
    "gnome-shell",
    "kwin_wayland",
    "kwin_x11",
];

const WEB_VIEW: &[&str] = &["msedgewebview2", "webkit"];

fn plain_name(n: &str) -> String {
    let n = n.trim().to_lowercase();
    n.strip_suffix(".exe").unwrap_or(&n).to_string()
}

pub fn refusal(os: Os, s: &Subject, me: Me) -> Option<Reason> {
    if s.pid == me.pid {
        return Some(why("proc.own", "this is OpenMonitor itself"));
    }
    if Some(s.pid) == me.parent {
        return Some(why("proc.own_parent", "this process started OpenMonitor"));
    }
    if matches!(s.pid, 0 | 1 | 4) {
        return Some(why(
            "proc.system",
            "this process belongs to the operating system",
        ));
    }
    if s.kernel {
        return Some(why("proc.kernel", "this is a kernel thread"));
    }
    let names: Vec<String> = s.names.iter().map(|n| plain_name(n)).collect();
    let system = |n: &String| match os {
        Os::Windows => WINDOWS_CRITICAL.contains(&n.as_str()),
        Os::Linux => LINUX_CRITICAL.contains(&n.as_str()) || n.starts_with("systemd-"),
    };
    if s.critical || names.iter().any(system) {
        return Some(why(
            "proc.system",
            "this process belongs to the operating system",
        ));
    }
    let web = |n: &String| WEB_VIEW.iter().any(|w| n.starts_with(w));
    if s.ancestors.contains(&me.pid) && names.iter().any(web) {
        return Some(why("proc.own_view", "this process draws OpenMonitor"));
    }
    if names.iter().all(|n| n.is_empty()) {
        return Some(why("proc.identity", "the process could not be identified"));
    }
    None
}

fn me() -> Me {
    let pid = std::process::id();
    Me {
        pid,
        parent: sys::parent_pid(pid),
    }
}

fn blocked(pid: u32, f: &Facts) -> Option<Reason> {
    let s = Subject {
        pid,
        names: f.names.iter().map(String::as_str).collect(),
        ancestors: f.ancestors.clone(),
        kernel: f.kernel,
        critical: f.critical,
    };
    refusal(THIS_OS, &s, me()).or_else(|| {
        f.key
            .is_none()
            .then(|| why("proc.identity", "the process could not be identified"))
    })
}

pub(crate) fn hidden<T>() -> Avail<T> {
    Avail::un("proc.denied", "not readable with the rights of this user")
}

pub fn details(pid: u32, key: Option<&str>) -> Result<Option<ProcDetails>, String> {
    if !sys::SUPPORTED {
        return Err("process details are not read on this operating system".into());
    }
    let Some(f) = sys::facts(pid) else {
        return Ok(None);
    };
    let found = f.key.clone().unwrap_or_default();
    if key.is_some_and(|k| k != found) {
        return Ok(None);
    }
    let x = sys::extra(pid, &f);
    if sys::facts(pid).and_then(|n| n.key).unwrap_or_default() != found {
        return Ok(None);
    }
    Ok(Some(ProcDetails {
        pid,
        key: found,
        blocked: blocked(pid, &f),
        path: x.path,
        command: x.command,
        user: x.user,
        rss: x.rss,
        parent: match f.parent {
            Some(p) => Avail::ok(p),
            None => Avail::un("proc.no_parent", "the parent process is not running"),
        },
        start_ms: f.start_ms.map_or_else(hidden, Avail::ok),
        threads: f.threads.map_or_else(hidden, Avail::ok),
        cpu: Avail::un("proc.pending", "waiting for the process list"),
        polite: POLITE,
        name: f.name,
    }))
}

pub fn end(pid: u32, key: &str, force: bool) -> EndResult {
    if !sys::SUPPORTED {
        return EndResult::with(
            EndState::Failed,
            why(
                "proc.unsupported",
                "ending processes is not supported on this operating system",
            ),
        );
    }
    if !force && !POLITE {
        return EndResult::with(
            EndState::Refused,
            why(
                "proc.only_force",
                "this system can only end a process at once",
            ),
        );
    }
    let fixed = Subject {
        pid,
        names: vec!["?"],
        ..Subject::default()
    };
    if let Some(r) = refusal(THIS_OS, &fixed, me()) {
        return EndResult::with(EndState::Refused, r);
    }
    let gone = || {
        EndResult::with(
            EndState::Gone,
            why("proc.gone", "the process has already ended"),
        )
    };
    let failed = |f: Fail| match f {
        Fail::Gone => gone(),
        Fail::Denied => EndResult::with(
            EndState::Denied,
            why("proc.access", "the operating system denied access"),
        ),
        Fail::Other(e) => EndResult::with(EndState::Failed, why("", e)),
    };
    let check = || {
        let f = sys::facts(pid).ok_or_else(gone)?;
        if let Some(r) = blocked(pid, &f) {
            return Err(EndResult::with(EndState::Refused, r));
        }
        if key.is_empty() || f.key.as_deref() != Some(key) {
            return Err(EndResult::with(
                EndState::Gone,
                why("proc.changed", "another process has this PID now"),
            ));
        }
        Ok(())
    };
    if let Err(r) = check() {
        return r;
    }
    let target = match sys::Target::open(pid) {
        Ok(t) => t,
        Err(e) => return failed(e),
    };
    if let Err(r) = check() {
        return r;
    }
    if let Err(e) = target.end(key, force) {
        return failed(e);
    }
    EndResult::plain(if target.wait(key, WAIT_MS) {
        EndState::Ended
    } else {
        EndState::Running
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: Me = Me {
        pid: 500,
        parent: Some(400),
    };

    fn code(os: Os, s: Subject) -> Option<String> {
        refusal(os, &s, ME).map(|r| r.code)
    }

    fn named(pid: u32, name: &str) -> Subject<'_> {
        Subject {
            pid,
            names: vec![name],
            ..Subject::default()
        }
    }

    #[test]
    fn refuses_itself_its_parent_and_fixed_pids() {
        for os in [Os::Linux, Os::Windows] {
            assert_eq!(code(os, named(500, "a")).unwrap(), "proc.own");
            assert_eq!(code(os, named(400, "a")).unwrap(), "proc.own_parent");
            for pid in [0, 1, 4] {
                assert_eq!(code(os, named(pid, "a")).unwrap(), "proc.system");
            }
            assert_eq!(code(os, named(600, "")).unwrap(), "proc.identity");
            assert_eq!(code(os, Subject::default()).unwrap(), "proc.system");
            assert_eq!(code(os, named(600, "notepad.exe")), None);
        }
    }

    #[test]
    fn refuses_windows_system_processes_in_any_spelling() {
        for n in [
            "System",
            "Registry",
            "Memory Compression",
            "smss.exe",
            "csrss.exe",
            "wininit.exe",
            "winlogon.exe",
            "services.exe",
            "lsass.exe",
            "svchost.exe",
            "SvcHost.EXE",
            "dwm.exe",
            "fontdrvhost.exe",
            "LsaIso.exe",
            "Secure System",
        ] {
            let c = code(Os::Windows, named(600, n));
            assert_eq!(c.as_deref(), Some("proc.system"), "{n}");
        }
        for n in ["explorer.exe", "systemtool.exe", "services-ui.exe", "init"] {
            assert_eq!(code(Os::Windows, named(600, n)), None, "{n}");
        }
        let s = Subject {
            critical: true,
            ..named(600, "renamed.exe")
        };
        assert_eq!(code(Os::Windows, s).unwrap(), "proc.system");
    }

    #[test]
    fn refuses_linux_init_services_and_kernel_threads() {
        for n in ["init", "systemd", "systemd-logind", "(sd-pam)", "Xorg"] {
            let c = code(Os::Linux, named(600, n));
            assert_eq!(c.as_deref(), Some("proc.system"), "{n}");
        }
        for n in ["sleep", "initdb", "svchost.exe", "system"] {
            assert_eq!(code(Os::Linux, named(600, n)), None, "{n}");
        }
        let k = Subject {
            kernel: true,
            ..named(600, "kworker/0:1")
        };
        assert_eq!(code(Os::Linux, k).unwrap(), "proc.kernel");
        let renamed = Subject {
            names: vec!["harmless", "systemd"],
            ..named(600, "")
        };
        assert_eq!(code(Os::Linux, renamed).unwrap(), "proc.system");
    }

    #[test]
    fn refuses_only_its_own_web_view() {
        let view = |ancestors: Vec<u32>, name| Subject {
            ancestors,
            ..named(600, name)
        };
        for (os, n) in [
            (Os::Windows, "msedgewebview2.exe"),
            (Os::Linux, "WebKitWebProcess"),
        ] {
            assert_eq!(
                code(os, view(vec![550, 500, 400], n)).unwrap(),
                "proc.own_view"
            );
            assert_eq!(code(os, view(vec![550, 400], n)), None);
            assert_eq!(code(os, view(vec![500], "sleep")), None);
        }
    }

    #[test]
    fn fixed_refusals_hold_without_touching_a_process() {
        let me = std::process::id();
        let parent = sys::parent_pid(me).unwrap_or(0);
        for pid in [0, 1, 4, me, parent] {
            let r = end(pid, "x", true);
            assert_eq!(r.state, EndState::Refused, "{pid}");
            assert!(r.reason.is_some());
        }
        for pid in [u32::MAX, u32::MAX - 1, 1 << 31] {
            assert!(details(pid, None).unwrap().is_none());
            assert_eq!(end(pid, "x", true).state, EndState::Gone, "{pid}");
        }
    }
}
