pub mod crypto;
pub mod csvio;
pub mod generator;
pub mod item;
pub mod qr;
pub mod report;
pub mod service;
pub mod store;
pub mod strength;
pub mod totp;
pub mod vault;

use serde_json::{json, Map, Value};
use std::fmt;
use zeroize::Zeroize;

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
        Error::new("io", format!("{}: {}", path.display(), e.kind()))
            .with("path", path.display().to_string())
            .with("kind", format!("{:?}", e.kind()))
    }
    pub fn locked() -> Error {
        Error::new("locked", "the vault is locked")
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

pub fn hex(b: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(b)
}

pub fn random_id() -> String {
    let mut b = [0u8; 12];
    crypto::fill_random(&mut b);
    hex(&b)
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

pub fn wipe(v: &mut Value) {
    match v {
        Value::String(s) => s.zeroize(),
        Value::Array(a) => a.iter_mut().for_each(wipe),
        Value::Object(o) => o.values_mut().for_each(wipe),
        _ => {}
    }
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

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::iso(1_796_299_200_000), "2026-12-03T12:00:00Z");
        assert_eq!(super::stamp(1_796_299_200_000), "20261203-120000");
    }

    #[test]
    fn wipe_clears_every_string() {
        let mut v = serde_json::json!({ "a": "secret", "b": ["x", { "c": "y" }], "n": 1 });
        super::wipe(&mut v);
        assert_eq!(
            v,
            serde_json::json!({ "a": "", "b": ["", { "c": "" }], "n": 1 })
        );
    }

    #[test]
    fn io_errors_carry_no_contents() {
        let e = super::Error::io(
            std::path::Path::new("/x/vault.ovault"),
            &std::io::Error::new(std::io::ErrorKind::NotFound, "secret detail"),
        );
        assert!(!e.message.contains("secret detail"));
        assert!(e.message.contains("vault.ovault"));
    }
}
