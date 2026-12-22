pub mod analysis;
pub mod capture;
pub mod export;
pub mod gpu;
pub mod live;
pub mod mangohud;
pub mod perm;
pub mod presentmon;
pub mod service;
pub mod sources;
pub mod stats;
pub mod store;
pub mod telemetry;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Avail<T> {
    Available {
        value: T,
    },
    Unavailable {
        #[serde(default)]
        code: String,
        reason: String,
    },
}

impl<T> Avail<T> {
    pub fn un(code: &str, reason: impl Into<String>) -> Avail<T> {
        Avail::Unavailable {
            code: code.into(),
            reason: reason.into(),
        }
    }

    pub fn ok(value: T) -> Avail<T> {
        Avail::Available { value }
    }

    pub fn get(&self) -> Option<&T> {
        match self {
            Avail::Available { value } => Some(value),
            Avail::Unavailable { .. } => None,
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Avail<U> {
        match self {
            Avail::Available { value } => Avail::Available { value: f(value) },
            Avail::Unavailable { code, reason } => Avail::Unavailable { code, reason },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
    pub params: Map<String, Value>,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Error {
        Error {
            code,
            message: message.into(),
            params: Map::new(),
        }
    }
    pub fn with(mut self, key: &str, v: impl Into<Value>) -> Error {
        self.params.insert(key.into(), v.into());
        self
    }
    pub fn to_json(&self) -> String {
        json!({ "code": self.code, "message": self.message, "params": self.params }).to_string()
    }
    pub fn invalid(field: &str, message: impl Into<String>) -> Error {
        Error::new("invalid", message).with("field", field)
    }
    pub fn required(field: &str) -> Error {
        Error::new("required", format!("{field} is required")).with("field", field)
    }
    pub fn not_found(what: &str, key: impl fmt::Display) -> Error {
        Error::new("not_found", format!("{what} {key} not found"))
            .with("what", what)
            .with("key", key.to_string())
    }
    pub fn io(path: &std::path::Path, e: &std::io::Error) -> Error {
        Error::new("io", format!("{}: {e}", path.display()))
            .with("path", path.display().to_string())
    }
    pub fn db(e: rusqlite::Error) -> Error {
        Error::new("db", format!("database: {e}"))
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        Error::db(e)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn stamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (y, m, d) = civil(secs.div_euclid(86400));
    let rem = secs.rem_euclid(86400);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (y, m, d) = civil(secs.div_euclid(86400));
    let rem = secs.rem_euclid(86400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, &e))?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::io(path, &e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::iso(1_796_299_200_000), "2026-12-03T12:00:00Z");
        assert_eq!(super::stamp(1_796_299_200_000), "20261203-120000");
    }
}
