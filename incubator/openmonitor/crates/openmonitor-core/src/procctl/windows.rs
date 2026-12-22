use super::{hidden, Extra, Facts, Fail, Parent};
use crate::Avail;
use std::collections::HashMap;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows::core::{Owned, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, STILL_ACTIVE, WAIT_OBJECT_0,
};
use windows::Win32::Security::{
    GetTokenInformation, LookupAccountSidW, TokenUser, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, IsProcessCritical, OpenProcess, OpenProcessToken,
    TerminateProcess, WaitForSingleObject, PROCESS_ACCESS_RIGHTS,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};

pub const SUPPORTED: bool = true;
pub const POLITE: bool = false;

const EPOCH_MS: u64 = 11_644_473_600_000;

struct Entry {
    name: String,
    parent: u32,
    threads: u32,
}

fn snapshot() -> HashMap<u32, Entry> {
    let mut out = HashMap::new();
    let Ok(h) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return out;
    };
    let h = unsafe { Owned::new(h) };
    let mut e = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(*h, &mut e) }.is_ok();
    while more {
        let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
        out.insert(
            e.th32ProcessID,
            Entry {
                name: String::from_utf16_lossy(&e.szExeFile[..len]),
                parent: e.th32ParentProcessID,
                threads: e.cntThreads,
            },
        );
        more = unsafe { Process32NextW(*h, &mut e) }.is_ok();
    }
    out
}

fn open(pid: u32, rights: PROCESS_ACCESS_RIGHTS) -> Result<Owned<HANDLE>, Fail> {
    unsafe { OpenProcess(rights, false, pid).map(|h| Owned::new(h)) }.map_err(fail)
}

fn fail(e: windows::core::Error) -> Fail {
    if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
        Fail::Denied
    } else if e.code() == ERROR_INVALID_PARAMETER.to_hresult() {
        Fail::Gone
    } else {
        Fail::Other(e.message())
    }
}

fn running(h: HANDLE) -> bool {
    let mut code = 0;
    unsafe { GetExitCodeProcess(h, &mut code) }.is_err() || code == STILL_ACTIVE.0 as u32
}

fn created(h: HANDLE) -> Option<u64> {
    let (mut c, mut x, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe { GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u) }.ok()?;
    let t = (c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64;
    (t > 0).then_some(t)
}

fn started(pid: u32) -> Option<u64> {
    created(*open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?)
}

pub fn parent_pid(pid: u32) -> Option<u32> {
    snapshot()
        .get(&pid)
        .map(|e| e.parent)
        .filter(|p| *p != 0 && *p != pid)
}

pub fn facts(pid: u32) -> Option<Facts> {
    let all = snapshot();
    let e = all.get(&pid)?;
    let h = match open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
        Ok(h) => Some(h),
        Err(Fail::Gone) if pid != 0 => return None,
        Err(_) => None,
    };
    if h.as_ref().is_some_and(|h| !running(**h)) {
        return None;
    }
    let start = h.as_ref().and_then(|h| created(**h));
    let critical = h.as_ref().is_some_and(|h| {
        let mut b = BOOL(0);
        unsafe { IsProcessCritical(**h, &mut b) }.is_ok() && b.as_bool()
    });
    let mut ancestors = Vec::new();
    let mut up = e.parent;
    while up != 0 && !ancestors.contains(&up) && ancestors.len() < 64 {
        ancestors.push(up);
        up = all.get(&up).map_or(0, |e| e.parent);
    }
    let older = |p: u32| match (started(p), start) {
        (Some(p), Some(c)) => p <= c,
        _ => true,
    };
    Some(Facts {
        key: start.map(|s| s.to_string()),
        start_ms: start.map(|s| (s / 10_000).saturating_sub(EPOCH_MS)),
        name: e.name.clone(),
        names: vec![e.name.clone()],
        parent: all
            .get(&e.parent)
            .filter(|_| e.parent != pid && older(e.parent))
            .map(|p| Parent {
                pid: e.parent,
                name: Some(p.name.clone()),
            }),
        ancestors,
        threads: Some(e.threads),
        kernel: false,
        critical,
    })
}

fn user(pid: u32) -> Option<String> {
    let h = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(*h, TOKEN_QUERY, &mut token) }.ok()?;
    let token = unsafe { Owned::new(token) };
    let mut len = 0;
    let _ = unsafe { GetTokenInformation(*token, TokenUser, None, 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    unsafe {
        GetTokenInformation(
            *token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            (buf.len() * 8) as u32,
            &mut len,
        )
    }
    .ok()?;
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let (mut name, mut domain) = ([0u16; 260], [0u16; 260]);
    let (mut n, mut d) = (name.len() as u32, domain.len() as u32);
    let mut kind = SID_NAME_USE::default();
    unsafe {
        LookupAccountSidW(
            PCWSTR::null(),
            sid,
            Some(PWSTR(name.as_mut_ptr())),
            &mut n,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut d,
            &mut kind,
        )
    }
    .ok()?;
    let name = String::from_utf16_lossy(&name[..n as usize]);
    let domain = String::from_utf16_lossy(&domain[..d as usize]);
    Some(if domain.is_empty() {
        name
    } else {
        format!("{domain}\\{name}")
    })
}

pub fn extra(pid: u32, _: &Facts) -> Extra {
    let id = Pid::from_u32(pid);
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing()
            .with_memory()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let p = sys.process(id);
    let quoted = |a: &std::ffi::OsString| {
        let a = a.to_string_lossy();
        match a.contains(char::is_whitespace) {
            true => format!("\"{a}\""),
            false => a.into_owned(),
        }
    };
    Extra {
        path: p
            .and_then(|p| p.exe())
            .map_or_else(hidden, |e| Avail::ok(e.display().to_string())),
        command: p.filter(|p| !p.cmd().is_empty()).map_or_else(hidden, |p| {
            Avail::ok(p.cmd().iter().map(quoted).collect::<Vec<_>>().join(" "))
        }),
        user: user(pid).map_or_else(hidden, Avail::ok),
        rss: p
            .filter(|p| p.memory() > 0)
            .map_or_else(hidden, |p| Avail::ok(p.memory())),
    }
}

pub struct Target {
    h: Owned<HANDLE>,
}

impl Target {
    pub fn open(pid: u32) -> Result<Target, Fail> {
        let rights = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        let h = open(pid, rights)?;
        if running(*h) {
            Ok(Target { h })
        } else {
            Err(Fail::Gone)
        }
    }

    pub fn end(&self, key: &str, _: bool) -> Result<(), Fail> {
        if created(*self.h).map(|c| c.to_string()).as_deref() != Some(key) {
            return Err(Fail::Gone);
        }
        unsafe { TerminateProcess(*self.h, 1) }.map_err(|e| match running(*self.h) {
            true => fail(e),
            false => Fail::Gone,
        })
    }

    pub fn wait(&self, _: &str, ms: u32) -> bool {
        unsafe { WaitForSingleObject(*self.h, ms) == WAIT_OBJECT_0 }
    }
}
