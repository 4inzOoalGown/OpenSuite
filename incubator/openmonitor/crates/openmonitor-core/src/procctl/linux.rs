use super::{hidden, Extra, Facts, Fail, Parent};
use crate::procs::long_name;
use crate::Avail;
use std::io::Error;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const SUPPORTED: bool = true;
pub const POLITE: bool = true;

const PF_KTHREAD: u64 = 0x0020_0000;

struct Stat {
    comm: String,
    state: char,
    parent: u32,
    flags: u64,
    threads: u32,
    start: u64,
}

fn parse_stat(s: &str) -> Option<Stat> {
    let (open, close) = (s.find('(')?, s.rfind(')')?);
    let f: Vec<&str> = s.get(close + 1..)?.split_whitespace().collect();
    Some(Stat {
        comm: s.get(open + 1..close)?.to_string(),
        state: f.first()?.chars().next()?,
        parent: f.get(1)?.parse().ok()?,
        flags: f.get(6)?.parse().ok()?,
        threads: f.get(17)?.parse().ok()?,
        start: f.get(19)?.parse().ok()?,
    })
}

fn file(pid: u32, name: &str) -> PathBuf {
    PathBuf::from(format!("/proc/{pid}/{name}"))
}

fn read(p: &Path) -> Option<String> {
    std::fs::read(p)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn stat(pid: u32) -> Option<Stat> {
    parse_stat(&read(&file(pid, "stat"))?).filter(|s| !matches!(s.state, 'Z' | 'X' | 'x'))
}

fn status(text: &str, key: &str) -> Option<u32> {
    text.lines()
        .find_map(|l| l.strip_prefix(key))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

pub fn parent_pid(pid: u32) -> Option<u32> {
    stat(pid).map(|s| s.parent).filter(|p| *p != 0)
}

fn command(pid: u32) -> std::io::Result<Vec<String>> {
    Ok(std::fs::read(file(pid, "cmdline"))?
        .split(|b| *b == 0)
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .filter(|a| !a.is_empty())
        .collect())
}

fn exe(pid: u32) -> std::io::Result<String> {
    std::fs::read_link(file(pid, "exe")).map(|p| p.to_string_lossy().into_owned())
}

fn name(pid: u32, comm: &str) -> String {
    long_name(
        comm,
        exe(pid).ok().as_deref(),
        &command(pid).unwrap_or_default(),
    )
}

fn start_ms(ticks: u64) -> Option<u64> {
    let boot: u64 = std::fs::read_to_string("/proc/stat")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    (hz > 0).then(|| boot * 1000 + ticks * 1000 / hz as u64)
}

pub fn facts(pid: u32) -> Option<Facts> {
    if pid == 0 || status(&read(&file(pid, "status"))?, "Tgid:")? != pid {
        return None;
    }
    let s = stat(pid)?;
    let full = name(pid, &s.comm);
    let mut names = vec![s.comm.clone(), full.clone()];
    if let Ok(e) = exe(pid) {
        let e = e.trim_end_matches(" (deleted)");
        names.extend(e.rsplit('/').next().map(str::to_string));
    }
    let mut ancestors = Vec::new();
    let mut up = s.parent;
    while up > 1 && ancestors.len() < 64 {
        ancestors.push(up);
        up = parent_pid(up).unwrap_or(0);
    }
    Some(Facts {
        key: Some(s.start.to_string()),
        start_ms: start_ms(s.start),
        name: full,
        names,
        parent: stat(s.parent).map(|p| Parent {
            pid: s.parent,
            name: Some(name(s.parent, &p.comm)),
        }),
        ancestors,
        threads: Some(s.threads),
        kernel: s.flags & PF_KTHREAD != 0,
        critical: false,
    })
}

fn user_name(uid: u32) -> String {
    let mut buf = vec![0 as libc::c_char; 16 * 1024];
    let mut pw = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut out = std::ptr::null_mut();
    let rc =
        unsafe { libc::getpwuid_r(uid, pw.as_mut_ptr(), buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc != 0 || out.is_null() {
        return uid.to_string();
    }
    unsafe { std::ffi::CStr::from_ptr((*out).pw_name) }
        .to_string_lossy()
        .into_owned()
}

fn quoted(args: &[String]) -> String {
    let one = |a: &String| match a.contains(char::is_whitespace) {
        true => format!("\"{a}\""),
        false => a.clone(),
    };
    args.iter().map(one).collect::<Vec<_>>().join(" ")
}

pub fn extra(pid: u32, _: &Facts) -> Extra {
    let missing = || Avail::un("proc.none", "the process does not have this value");
    let failed = |e: Error| match e.kind() {
        std::io::ErrorKind::PermissionDenied => hidden(),
        _ => missing(),
    };
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(0) as u64;
    Extra {
        path: exe(pid).map_or_else(failed, Avail::ok),
        command: match command(pid) {
            Ok(c) if c.is_empty() => missing(),
            Ok(c) => Avail::ok(quoted(&c)),
            Err(e) => failed(e),
        },
        user: read(&file(pid, "status"))
            .and_then(|s| status(&s, "Uid:"))
            .map_or_else(hidden, |u| Avail::ok(user_name(u))),
        rss: read(&file(pid, "statm"))
            .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
            .map_or_else(hidden, |p| Avail::ok(p * page)),
    }
}

fn fail(e: Error) -> Fail {
    match e.raw_os_error() {
        Some(libc::ESRCH) => Fail::Gone,
        Some(libc::EPERM) => Fail::Denied,
        _ => Fail::Other(e.to_string()),
    }
}

pub struct Target {
    pid: libc::pid_t,
    fd: Option<OwnedFd>,
}

impl Target {
    pub fn open(pid: u32) -> Result<Target, Fail> {
        let pid = libc::pid_t::try_from(pid)
            .ok()
            .filter(|p| *p > 1)
            .ok_or(Fail::Gone)?;
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        if fd >= 0 {
            let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
            return Ok(Target { pid, fd: Some(fd) });
        }
        let e = Error::last_os_error();
        match e.raw_os_error() {
            Some(libc::ENOSYS | libc::EPERM) => Ok(Target { pid, fd: None }),
            _ => Err(fail(e)),
        }
    }

    fn same(&self, key: &str) -> bool {
        stat(self.pid as u32).is_some_and(|s| s.start.to_string() == key)
    }

    pub fn end(&self, key: &str, force: bool) -> Result<(), Fail> {
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        if !self.same(key) {
            return Err(Fail::Gone);
        }
        let rc = match &self.fd {
            Some(fd) => unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    fd.as_raw_fd(),
                    sig,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            },
            None => unsafe { libc::kill(self.pid, sig) as libc::c_long },
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(fail(Error::last_os_error()))
        }
    }

    pub fn wait(&self, key: &str, ms: u32) -> bool {
        let end = Instant::now() + Duration::from_millis(ms as u64);
        while Instant::now() < end {
            if !self.same(key) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        !self.same(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_lines_with_brackets_and_spaces_in_the_name() {
        let s = parse_stat("77 (a b) (c)) S 12 77 77 0 -1 2097216 0 0 0 0 1 2 0 0 20 0 3 0 9876 0")
            .unwrap();
        assert_eq!(
            (s.comm.as_str(), s.state, s.parent, s.threads, s.start),
            ("a b) (c)", 'S', 12, 3, 9876)
        );
        assert!(s.flags & PF_KTHREAD != 0);
        assert!(parse_stat("77 (x) S 1").is_none() && parse_stat("").is_none());
    }

    #[test]
    fn threads_and_kernel_threads_are_recognised() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (done, stop) = std::sync::mpsc::channel::<()>();
        let h = std::thread::spawn(move || {
            tx.send(unsafe { libc::syscall(libc::SYS_gettid) } as u32)
                .unwrap();
            let _ = stop.recv();
        });
        let tid = rx.recv().unwrap();
        assert!(stat(tid).is_some() && facts(tid).is_none());
        drop(done);
        h.join().unwrap();
        assert!(!facts(std::process::id()).unwrap().kernel);
        if let Some(k) = facts(2).filter(|f| f.name == "kthreadd") {
            assert!(k.kernel);
        }
    }
}
