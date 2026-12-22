use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Linux,
    Windows,
    Macos,
    Other,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Other
        }
    }
    pub fn parse(s: &str) -> Os {
        match s {
            "linux" => Os::Linux,
            "windows" => Os::Windows,
            "macos" => Os::Macos,
            _ => Os::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadErr {
    NotFound,
    Denied,
    TooLarge(u64),
    Timeout,
    Other(String),
}

impl ReadErr {
    pub fn from_io(e: &std::io::Error) -> ReadErr {
        match e.kind() {
            std::io::ErrorKind::NotFound => ReadErr::NotFound,
            std::io::ErrorKind::PermissionDenied => ReadErr::Denied,
            _ => ReadErr::Other(e.to_string()),
        }
    }
    pub fn text(&self) -> String {
        match self {
            ReadErr::NotFound => "not found".into(),
            ReadErr::Denied => "permission denied".into(),
            ReadErr::TooLarge(n) => format!("too large ({n} bytes)"),
            ReadErr::Timeout => "timed out".into(),
            ReadErr::Other(s) => s.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Meta {
    pub path: String,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub kind: char,
    pub mtime: Option<i64>,
}

impl Meta {
    pub fn mode_str(&self) -> String {
        format!("{:04o}", self.mode & 0o7777)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Walk {
    pub entries: Vec<Meta>,
    pub visited: usize,
    pub truncated: bool,
    pub denied: usize,
}

#[derive(Debug, Clone)]
pub struct Cmd<'a> {
    pub id: &'a str,
    pub program: &'a str,
    pub args: Vec<String>,
}

impl Cmd<'_> {
    pub fn display(&self) -> String {
        let mut s = self.program.to_string();
        for a in &self.args {
            if a.len() > 80 {
                s.push_str(" <script>");
            } else if a.contains(' ') {
                s.push_str(&format!(" \"{a}\""));
            } else {
                s.push(' ');
                s.push_str(a);
            }
        }
        s
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdOut {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

pub trait Probe: Send + Sync {
    fn os(&self) -> Os;
    fn hostname(&self) -> String;
    fn is_admin(&self) -> Option<bool>;
    fn fixture(&self) -> Option<PathBuf> {
        None
    }
    fn clock(&self) -> Option<i64> {
        None
    }
    fn read(&self, path: &str) -> Result<String, ReadErr>;
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, ReadErr>;
    fn list(&self, dir: &str) -> Result<Vec<String>, ReadErr>;
    fn stat(&self, path: &str) -> Result<Meta, ReadErr>;
    fn walk(&self, root: &str, max: usize, depth: usize) -> Walk;
    fn run(&self, cmd: &Cmd) -> Result<CmdOut, ReadErr>;
}

const MAX_FILE: u64 = 16 * 1024 * 1024;

pub struct SystemProbe;

fn mtime(m: &std::fs::Metadata) -> Option<i64> {
    m.modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as i64)
}

#[cfg(unix)]
fn meta_of(path: &Path, m: &std::fs::Metadata) -> Meta {
    use std::os::unix::fs::MetadataExt;
    let kind = if m.file_type().is_symlink() {
        'l'
    } else if m.is_dir() {
        'd'
    } else if m.is_file() {
        'f'
    } else {
        'o'
    };
    Meta {
        path: path.display().to_string(),
        mode: m.mode(),
        uid: m.uid(),
        gid: m.gid(),
        kind,
        mtime: mtime(m),
    }
}

#[cfg(not(unix))]
fn meta_of(path: &Path, m: &std::fs::Metadata) -> Meta {
    let kind = if m.file_type().is_symlink() {
        'l'
    } else if m.is_dir() {
        'd'
    } else {
        'f'
    };
    Meta {
        path: path.display().to_string(),
        mode: 0,
        uid: 0,
        gid: 0,
        kind,
        mtime: mtime(m),
    }
}

#[cfg(windows)]
fn hide_window(c: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_window(_: &mut std::process::Command) {}

pub fn run_with_timeout(
    program: &str,
    args: &[String],
    timeout: Duration,
) -> Result<CmdOut, ReadErr> {
    use std::process::{Command, Stdio};
    let mut c = Command::new(program);
    c.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("LC_ALL", "C")
        .env("LANG", "C");
    hide_window(&mut c);
    let mut child = c.spawn().map_err(|e| ReadErr::from_io(&e))?;
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    let t1 = std::thread::spawn(move || {
        let mut v = Vec::new();
        if let Some(s) = so.as_mut() {
            let _ = s.take(MAX_FILE).read_to_end(&mut v);
        }
        v
    });
    let t2 = std::thread::spawn(move || {
        let mut v = Vec::new();
        if let Some(s) = se.as_mut() {
            let _ = s.take(1024 * 1024).read_to_end(&mut v);
        }
        v
    });
    let end = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(15)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ReadErr::Timeout);
            }
            Err(e) => return Err(ReadErr::Other(e.to_string())),
        }
    };
    let out = t1.join().unwrap_or_default();
    let err = t2.join().unwrap_or_default();
    Ok(CmdOut {
        code: status.code(),
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
    })
}

impl Probe for SystemProbe {
    fn os(&self) -> Os {
        Os::current()
    }
    fn hostname(&self) -> String {
        if let Ok(h) = std::env::var("COMPUTERNAME") {
            return h;
        }
        std::fs::read_to_string("/proc/sys/kernel/hostname")
            .or_else(|_| std::fs::read_to_string("/etc/hostname"))
            .map(|s| s.trim().to_string())
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| std::env::var("HOSTNAME").ok())
            .unwrap_or_else(|| "unknown".into())
    }
    fn is_admin(&self) -> Option<bool> {
        match Os::current() {
            Os::Linux => std::fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|s| crate::parse::linux::effective_uid(&s))
                .map(|u| u == 0),
            Os::Windows => {
                let script = "([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)";
                let args = vec![
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-Command".into(),
                    script.into(),
                ];
                run_with_timeout("powershell.exe", &args, Duration::from_secs(30))
                    .ok()
                    .and_then(|o| match o.stdout.trim() {
                        "True" => Some(true),
                        "False" => Some(false),
                        _ => None,
                    })
            }
            _ => None,
        }
    }
    fn read(&self, path: &str) -> Result<String, ReadErr> {
        self.read_bytes(path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, ReadErr> {
        let f = std::fs::File::open(path).map_err(|e| ReadErr::from_io(&e))?;
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len > MAX_FILE {
            return Err(ReadErr::TooLarge(len));
        }
        let mut v = Vec::new();
        f.take(MAX_FILE)
            .read_to_end(&mut v)
            .map_err(|e| ReadErr::from_io(&e))?;
        Ok(v)
    }
    fn list(&self, dir: &str) -> Result<Vec<String>, ReadErr> {
        let rd = std::fs::read_dir(dir).map_err(|e| ReadErr::from_io(&e))?;
        let mut v: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        Ok(v)
    }
    fn stat(&self, path: &str) -> Result<Meta, ReadErr> {
        std::fs::symlink_metadata(path)
            .map(|m| meta_of(Path::new(path), &m))
            .map_err(|e| ReadErr::from_io(&e))
    }
    fn walk(&self, root: &str, max: usize, depth: usize) -> Walk {
        let mut w = Walk::default();
        let mut stack = vec![(PathBuf::from(root), 0usize)];
        while let Some((dir, d)) = stack.pop() {
            let rd = match std::fs::read_dir(&dir) {
                Ok(r) => r,
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::PermissionDenied {
                        w.denied += 1;
                    }
                    continue;
                }
            };
            for e in rd.flatten() {
                if w.visited >= max {
                    w.truncated = true;
                    return w;
                }
                w.visited += 1;
                let p = e.path();
                let Ok(m) = std::fs::symlink_metadata(&p) else {
                    w.denied += 1;
                    continue;
                };
                let meta = meta_of(&p, &m);
                if meta.kind == 'd' && d + 1 < depth {
                    stack.push((p, d + 1));
                }
                w.entries.push(meta);
            }
        }
        w
    }
    fn run(&self, cmd: &Cmd) -> Result<CmdOut, ReadErr> {
        run_with_timeout(cmd.program, &cmd.args, Duration::from_secs(90))
    }
}

pub struct FixtureProbe {
    pub root: PathBuf,
    os: Os,
    hostname: String,
    admin: Option<bool>,
    clock: Option<i64>,
    metas: BTreeMap<String, Meta>,
    denied: Vec<String>,
}

impl FixtureProbe {
    pub fn open(root: &Path) -> crate::Result<FixtureProbe> {
        let host = std::fs::read_to_string(root.join("host.json"))
            .map_err(|e| crate::Error::io(&root.join("host.json"), &e))?;
        let host: serde_json::Value = serde_json::from_str(&host).map_err(|e| {
            crate::Error::new("fixture_invalid", format!("host.json: {e}"))
                .with("path", root.display().to_string())
        })?;
        let mut metas = BTreeMap::new();
        let mut denied = Vec::new();
        if let Ok(txt) = std::fs::read_to_string(root.join("meta.txt")) {
            for line in txt.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let parts: Vec<&str> = line.splitn(6, ' ').collect();
                if parts[0] == "denied" && parts.len() >= 2 {
                    denied.push(line[7..].trim().to_string());
                    continue;
                }
                if parts.len() < 6 {
                    continue;
                }
                let mode = u32::from_str_radix(parts[0], 8).unwrap_or(0);
                let kind = parts[3].chars().next().unwrap_or('f');
                let type_bits = match kind {
                    'd' => 0o040000,
                    'l' => 0o120000,
                    _ => 0o100000,
                };
                metas.insert(
                    parts[5].to_string(),
                    Meta {
                        path: parts[5].to_string(),
                        mode: mode | type_bits,
                        uid: parts[1].parse().unwrap_or(0),
                        gid: parts[2].parse().unwrap_or(0),
                        kind,
                        mtime: crate::parse_datetime_ms(parts[4]),
                    },
                );
            }
        }
        Ok(FixtureProbe {
            root: root.to_path_buf(),
            os: Os::parse(host["os"].as_str().unwrap_or("linux")),
            hostname: host["hostname"].as_str().unwrap_or("fixture-host").into(),
            admin: host["admin"].as_bool(),
            clock: host["clock"].as_str().and_then(crate::parse_datetime_ms),
            metas,
            denied,
        })
    }
    fn file(&self, path: &str) -> PathBuf {
        let rel = path.trim_start_matches('/').replace(':', "");
        self.root.join("files").join(rel)
    }
    fn is_denied(&self, path: &str) -> bool {
        self.denied.iter().any(|d| d == path)
    }
}

fn cmd_file_name(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl Probe for FixtureProbe {
    fn os(&self) -> Os {
        self.os
    }
    fn hostname(&self) -> String {
        self.hostname.clone()
    }
    fn is_admin(&self) -> Option<bool> {
        self.admin
    }
    fn fixture(&self) -> Option<PathBuf> {
        Some(self.root.clone())
    }
    fn clock(&self) -> Option<i64> {
        self.clock
    }
    fn read(&self, path: &str) -> Result<String, ReadErr> {
        self.read_bytes(path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, ReadErr> {
        if self.is_denied(path) {
            return Err(ReadErr::Denied);
        }
        std::fs::read(self.file(path)).map_err(|e| ReadErr::from_io(&e))
    }
    fn list(&self, dir: &str) -> Result<Vec<String>, ReadErr> {
        if self.is_denied(dir) {
            return Err(ReadErr::Denied);
        }
        let rd = std::fs::read_dir(self.file(dir)).map_err(|e| ReadErr::from_io(&e))?;
        let mut v: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        Ok(v)
    }
    fn stat(&self, path: &str) -> Result<Meta, ReadErr> {
        if let Some(m) = self.metas.get(path) {
            return Ok(m.clone());
        }
        let p = self.file(path);
        match std::fs::symlink_metadata(&p) {
            Ok(m) => Ok(Meta {
                path: path.to_string(),
                mode: if m.is_dir() { 0o040755 } else { 0o100644 },
                uid: 0,
                gid: 0,
                kind: if m.is_dir() { 'd' } else { 'f' },
                mtime: None,
            }),
            Err(e) => Err(ReadErr::from_io(&e)),
        }
    }
    fn walk(&self, root: &str, max: usize, depth: usize) -> Walk {
        let mut w = Walk::default();
        let base = format!("{}/", root.trim_end_matches('/'));
        for (p, m) in self.metas.range(base.clone()..) {
            if !p.starts_with(&base) {
                break;
            }
            if p[base.len()..].matches('/').count() >= depth {
                continue;
            }
            if w.visited >= max {
                w.truncated = true;
                break;
            }
            w.visited += 1;
            w.entries.push(m.clone());
        }
        w.denied = self.denied.iter().filter(|d| d.starts_with(&base)).count();
        w
    }
    fn run(&self, cmd: &Cmd) -> Result<CmdOut, ReadErr> {
        let base = self.root.join("commands").join(cmd_file_name(cmd.id));
        let out = base.with_extension("out");
        let err = base.with_extension("err");
        let code = base.with_extension("exit");
        if base.with_extension("timeout").exists() {
            return Err(ReadErr::Timeout);
        }
        if !out.exists() && !err.exists() {
            return Err(ReadErr::NotFound);
        }
        Ok(CmdOut {
            code: Some(
                std::fs::read_to_string(&code)
                    .ok()
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(0),
            ),
            stdout: std::fs::read_to_string(&out).unwrap_or_default(),
            stderr: std::fs::read_to_string(&err).unwrap_or_default(),
        })
    }
}

pub fn cmd_fixture_name(id: &str) -> String {
    cmd_file_name(id)
}
