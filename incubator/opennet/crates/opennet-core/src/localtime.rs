const DAY_MS: i64 = 86_400_000;

pub type Offset<'a> = &'a dyn Fn(i64) -> i64;

#[cfg(unix)]
pub fn system_offset(ms: i64) -> i64 {
    let t = ms.div_euclid(1000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return 0;
    }
    tm.tm_gmtoff as i64
}

#[cfg(windows)]
pub fn system_offset(ms: i64) -> i64 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx,
    };
    const EPOCH: i64 = 116_444_736_000_000_000;
    let secs = ms.div_euclid(1000);
    let ticks = secs.saturating_mul(10_000_000).saturating_add(EPOCH);
    if ticks < 0 {
        return 0;
    }
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local, mut back): (SYSTEMTIME, SYSTEMTIME, FILETIME) =
        unsafe { std::mem::zeroed() };
    let ok = unsafe {
        FileTimeToSystemTime(&ft, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &utc, &mut local) != 0
            && SystemTimeToFileTime(&local, &mut back) != 0
    };
    if !ok {
        return 0;
    }
    let l = (i64::from(back.dwHighDateTime) << 32) | i64::from(back.dwLowDateTime);
    (l - ticks) / 10_000_000
}

#[cfg(not(any(unix, windows)))]
pub fn system_offset(_: i64) -> i64 {
    0
}

pub fn day_of(ms: i64, tz: Offset) -> i64 {
    (ms + tz(ms) * 1000).div_euclid(DAY_MS)
}

pub fn day_start(day: i64, tz: Offset) -> i64 {
    let mid = day * DAY_MS;
    let (mut lo, mut hi) = (mid - 26 * 3_600_000, mid + 26 * 3_600_000);
    while hi - lo > 1 {
        let m = lo + (hi - lo) / 2;
        if day_of(m, tz) >= day {
            hi = m;
        } else {
            lo = m;
        }
    }
    hi
}

pub fn date(day: i64) -> String {
    let (y, m, d) = crate::civil(day);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn clock(ms: i64, tz: Offset) -> String {
    crate::iso(ms + tz(ms) * 1000)
        .replace('T', " ")
        .trim_end_matches('Z')
        .to_string()
}

pub fn offset_text(ms: i64, tz: Offset) -> String {
    let o = tz(ms) / 60;
    format!(
        "{}{:02}:{:02}",
        if o < 0 { '-' } else { '+' },
        o.abs() / 60,
        o.abs() % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_starts_follow_the_offset() {
        let cet = |_: i64| 3600;
        let d = day_of(1_796_299_200_000, &cet);
        assert_eq!(date(d), "2026-12-03");
        assert_eq!(crate::iso(day_start(d, &cet)), "2026-12-02T23:00:00Z");
        assert_eq!(clock(1_796_299_200_000, &cet), "2026-12-03 13:00:00");
        assert_eq!(offset_text(0, &|_| -12_600), "-03:30");
        assert_eq!(offset_text(0, &cet), "+01:00");
    }

    #[test]
    fn system_offset_is_plausible() {
        let o = system_offset(1_796_299_200_000);
        assert!((-50_400..=50_400).contains(&o), "{o}");
        assert_eq!(o % 900, 0);
    }
}
