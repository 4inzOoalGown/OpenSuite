pub mod carve;
pub mod formats;
pub mod fs;
pub mod history;
pub mod imaging;
pub mod integrity;
pub mod manifest;
pub mod output;
pub mod preview;
pub mod service;
pub mod source;

pub use carve::{
    recover, recover_selected, scan, Options, Outcome, Progress, Recovered, Report, Status,
};
pub use formats::{End, Kind};
pub use integrity::Integrity;

use std::fmt;

#[derive(Debug)]
pub enum Error {
    Cancelled,
    Refused(String),
    NoSpace { needed: u64, available: u64 },
    Io(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Cancelled => write!(f, "cancelled"),
            Error::Refused(s) | Error::Io(s) => write!(f, "{s}"),
            Error::NoSpace { needed, available } => write!(
                f,
                "not enough free space in the output folder: {} needed (including a {} safety margin), {} available",
                mib(*needed),
                mib(output::MARGIN),
                mib(*available)
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

pub fn mib(n: u64) -> String {
    format!("{:.1} MiB", n as f64 / (1u64 << 20) as f64)
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn stamp_is_utc_calendar_time() {
        assert_eq!(super::stamp(0), "19700101-000000");
        assert_eq!(super::stamp(1_796_826_645), "20261209-143045");
        assert_eq!(super::stamp(951_782_400), "20000229-000000");
    }
}
