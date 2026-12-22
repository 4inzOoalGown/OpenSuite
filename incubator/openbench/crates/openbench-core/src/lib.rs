pub mod compare;
pub mod cpu;
pub mod export;
pub mod facts;
pub mod history;
pub mod memory;
pub mod pending;
pub mod rng;
pub mod run;
pub mod service;
pub mod stats;
pub mod storage;
pub mod system;
pub mod tests;
pub mod then_now;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub use run::{Config, Outcome, Progress, RunResult, TestResult};
pub use tests::{Category, TestId};

pub const METHODOLOGY_VERSION: &str = "1.1";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const METHODOLOGY: &str = include_str!("../../../METHODOLOGY.md");

pub fn build_profile() -> &'static str {
    if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Cancelled,
    Thermal(f32),
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Cancelled => write!(f, "cancelled"),
            Error::Thermal(c) => write!(
                f,
                "stopped by the thermal safeguard: CPU temperature {c:.1} °C is above the limit"
            ),
            Error::Failed(m) => write!(f, "{m}"),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Failed(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub struct Stop<'a> {
    pub cancel: &'a AtomicBool,
    pub thermal: AtomicBool,
    pub thermal_c: std::sync::Mutex<Option<f32>>,
}

impl<'a> Stop<'a> {
    pub fn new(cancel: &'a AtomicBool) -> Self {
        Stop {
            cancel,
            thermal: AtomicBool::new(false),
            thermal_c: std::sync::Mutex::new(None),
        }
    }
    pub fn hit(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.thermal.load(Ordering::Relaxed)
    }
    pub fn check(&self) -> Result<()> {
        if self.thermal.load(Ordering::Relaxed) {
            return Err(Error::Thermal(
                self.thermal_c.lock().ok().and_then(|c| *c).unwrap_or(0.0),
            ));
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        Ok(())
    }
    pub fn trip(&self, c: f32) {
        if let Ok(mut g) = self.thermal_c.lock() {
            *g = Some(c);
        }
        self.thermal.store(true, Ordering::SeqCst);
    }
}

pub fn stamp(ms: u64) -> String {
    let secs = ms / 1000;
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    let (y, mo, d) = civil(secs / 86400);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02} UTC")
}

pub fn civil(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
