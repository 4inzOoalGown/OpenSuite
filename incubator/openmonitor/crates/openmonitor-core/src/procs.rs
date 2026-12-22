use crate::rate;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::time::Instant;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcRow {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub rss: u64,
    pub read_bps: f64,
    pub write_bps: f64,
    pub io: bool,
    #[serde(skip)]
    pub start: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProcSort {
    #[default]
    Cpu,
    Memory,
    Name,
    Pid,
    Read,
    Write,
}

pub fn sort_rows(rows: &mut [ProcRow], key: ProcSort, desc: bool) {
    let f = |a: &ProcRow, b: &ProcRow| -> Ordering {
        let o = match key {
            ProcSort::Cpu => a.cpu.total_cmp(&b.cpu),
            ProcSort::Memory => a.rss.cmp(&b.rss),
            ProcSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            ProcSort::Pid => a.pid.cmp(&b.pid),
            ProcSort::Read => a.read_bps.total_cmp(&b.read_bps),
            ProcSort::Write => a.write_bps.total_cmp(&b.write_bps),
        };
        let o = if desc { o.reverse() } else { o };
        o.then(a.pid.cmp(&b.pid))
    };
    rows.sort_by(f);
}

pub struct ProcMonitor {
    sys: System,
    ncpu: f32,
    last: Instant,
    me: Option<sysinfo::Uid>,
    root: bool,
}

impl Default for ProcMonitor {
    fn default() -> Self {
        Self::new()
    }
}

fn kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .with_disk_usage()
        .with_user(UpdateKind::OnlyIfNotSet)
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet)
}

pub(crate) fn long_name(short: &str, exe: Option<&str>, cmd: &[String]) -> String {
    if short.len() < 15 {
        return short.into();
    }
    let base = |s: &str| {
        std::path::Path::new(s)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
    };
    exe.and_then(base)
        .into_iter()
        .chain(cmd.iter().take(2).filter_map(|c| base(c)))
        .find(|n| n.len() > short.len() && n.starts_with(short))
        .unwrap_or(short.into())
}

fn full_name(p: &sysinfo::Process) -> String {
    let short = p.name().to_string_lossy();
    if short.len() < 15 {
        return short.into_owned();
    }
    let cmd: Vec<String> = p
        .cmd()
        .iter()
        .take(2)
        .map(|c| c.to_string_lossy().into_owned())
        .collect();
    long_name(
        &short,
        p.exe().map(|e| e.to_string_lossy()).as_deref(),
        &cmd,
    )
}

impl ProcMonitor {
    pub fn new() -> ProcMonitor {
        let mut sys = System::new();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind());
        let ncpu = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1) as f32;
        let me = sysinfo::get_current_pid()
            .ok()
            .and_then(|p| sys.process(p))
            .and_then(|p| p.user_id().cloned());
        #[cfg(unix)]
        let root = unsafe { libc::geteuid() } == 0;
        #[cfg(not(unix))]
        let root = false;
        ProcMonitor {
            sys,
            ncpu,
            last: Instant::now(),
            me,
            root,
        }
    }

    pub fn refresh(&mut self) -> Vec<ProcRow> {
        let secs = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        self.sys
            .refresh_processes_specifics(ProcessesToUpdate::All, true, kind());
        self.sys
            .processes()
            .iter()
            .filter(|(_, p)| p.thread_kind().is_none())
            .map(|(pid, p)| {
                let d = p.disk_usage();
                let io = cfg!(not(target_os = "linux"))
                    || self.root
                    || (self.me.is_some() && p.user_id() == self.me.as_ref());
                ProcRow {
                    pid: pid.as_u32(),
                    name: full_name(p),
                    cpu: p.cpu_usage() / self.ncpu,
                    rss: p.memory(),
                    read_bps: if io { rate(d.read_bytes, secs) } else { 0.0 },
                    write_bps: if io { rate(d.written_bytes, secs) } else { 0.0 },
                    io,
                    start: p.start_time(),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, name: &str, cpu: f32, rss: u64, r: f64) -> ProcRow {
        ProcRow {
            pid,
            name: name.into(),
            cpu,
            rss,
            read_bps: r,
            write_bps: 0.0,
            io: true,
            start: 0,
        }
    }

    #[test]
    fn sorts_by_each_key_with_pid_as_tie_breaker() {
        let mut v = vec![
            row(3, "beta", 5.0, 100, 0.0),
            row(1, "Alpha", 50.0, 10, 9.0),
            row(2, "gamma", 5.0, 1000, 1.0),
        ];
        sort_rows(&mut v, ProcSort::Cpu, true);
        assert_eq!(v.iter().map(|r| r.pid).collect::<Vec<_>>(), [1, 2, 3]);
        sort_rows(&mut v, ProcSort::Memory, true);
        assert_eq!(v.iter().map(|r| r.pid).collect::<Vec<_>>(), [2, 3, 1]);
        sort_rows(&mut v, ProcSort::Name, false);
        assert_eq!(v.iter().map(|r| r.pid).collect::<Vec<_>>(), [1, 3, 2]);
        sort_rows(&mut v, ProcSort::Pid, true);
        assert_eq!(v.iter().map(|r| r.pid).collect::<Vec<_>>(), [3, 2, 1]);
        sort_rows(&mut v, ProcSort::Read, true);
        assert_eq!(v[0].pid, 1);
        assert_eq!(
            serde_json::from_str::<ProcSort>("\"memory\"").unwrap(),
            ProcSort::Memory
        );
    }

    #[test]
    fn lists_this_process() {
        let mut m = ProcMonitor::new();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let rows = m.refresh();
        let me = std::process::id();
        let r = rows
            .iter()
            .find(|r| r.pid == me)
            .expect("own process listed");
        assert!(r.rss > 0 && r.io);
        assert!(rows.iter().all(|r| r.cpu >= 0.0 && r.cpu <= 100.5));
    }
}
