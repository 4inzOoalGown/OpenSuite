#[cfg(unix)]
pub fn cpu_time_ns() -> Option<u64> {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let r = unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut ts) };
    (r == 0).then(|| ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64)
}

#[cfg(windows)]
pub fn cpu_time_ns() -> Option<u64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut c, mut e, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }.ok()?;
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) * 100;
    Some(t(k) + t(u))
}

#[cfg(not(any(unix, windows)))]
pub fn cpu_time_ns() -> Option<u64> {
    None
}

#[cfg(target_os = "linux")]
pub fn peak_rss() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_status_kb(&s, "VmHWM:").map(|kb| kb * 1024)
}

#[cfg(target_os = "linux")]
pub fn current_rss() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_status_kb(&s, "VmRSS:").map(|kb| kb * 1024)
}

#[cfg(windows)]
fn memory_counters() -> Option<windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS> {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut m = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) }.ok()?;
    Some(m)
}

#[cfg(windows)]
pub fn peak_rss() -> Option<u64> {
    memory_counters().map(|m| m.PeakWorkingSetSize as u64)
}

#[cfg(windows)]
pub fn current_rss() -> Option<u64> {
    memory_counters().map(|m| m.WorkingSetSize as u64)
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn peak_rss() -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn current_rss() -> Option<u64> {
    None
}

pub fn parse_status_kb(status: &str, key: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|l| l.strip_prefix(key))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
}

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (p / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_and_percentiles() {
        let s = "Name:\tx\nVmHWM:\t   12345 kB\nVmRSS:\t  999 kB\n";
        assert_eq!(parse_status_kb(s, "VmHWM:"), Some(12345));
        assert_eq!(parse_status_kb(s, "VmSwap:"), None);
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&v, 95.0), 95.0);
        assert_eq!(percentile(&v, 50.0), 50.0);
        assert_eq!(percentile(&[3.0], 95.0), 3.0);
        assert_eq!(percentile(&[], 95.0), 0.0);
        assert!(cpu_time_ns().is_some());
    }
}
