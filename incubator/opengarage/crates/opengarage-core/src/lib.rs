pub mod backup;
pub mod consumption;
pub mod costs;
pub mod date;
pub mod db;
pub mod docs;
pub mod export;
pub mod maintenance;
pub mod money;
pub mod obd;
pub mod odo;
pub mod pdf;
pub mod records;
pub mod reminders;
pub mod service;
pub mod vin;

pub use date::Date;
pub use money::Currency;

use serde_json::{json, Value};
use std::fmt;

#[derive(Debug, Clone)]
pub struct Error {
    pub code: &'static str,
    pub msg: String,
    pub params: Value,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(code: &'static str, msg: impl Into<String>) -> Error {
        Error {
            code,
            msg: msg.into(),
            params: json!({}),
        }
    }
    pub fn with(code: &'static str, msg: impl Into<String>, params: Value) -> Error {
        Error {
            code,
            msg: msg.into(),
            params,
        }
    }
    pub fn invalid(msg: impl Into<String>) -> Error {
        Error::new("invalid", msg)
    }
    pub fn not_found(what: &str, id: i64) -> Error {
        Error::with(
            "not_found",
            format!("{what} {id} does not exist"),
            json!({ "what": what, "id": id }),
        )
    }
    pub fn io(e: impl fmt::Display) -> Error {
        Error::new("io", e.to_string())
    }
    pub fn to_json(&self) -> String {
        json!({ "code": self.code, "msg": self.msg, "params": self.params }).to_string()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.msg)
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::new("db", format!("database error: {e}"))
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::io(e)
    }
}

// WebAssembly kennt keine Prozessnummer
pub(crate) fn pid() -> u32 {
    if cfg!(target_family = "wasm") {
        0
    } else {
        std::process::id()
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn stamp(secs: u64) -> String {
    let d = Date::from_days((secs / 86_400) as i32);
    let (y, m, dd) = d.ymd();
    let rem = secs % 86_400;
    format!(
        "{y:04}{m:02}{dd:02}-{:02}{:02}{:02}",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256_file(p: &std::path::Path) -> Result<(String, u64)> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(p)
        .map_err(|e| Error::io(format!("cannot read {}: {e}", p.display())))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n = 0u64;
    loop {
        let k = f.read(&mut buf)?;
        if k == 0 {
            break;
        }
        n += k as u64;
        h.update(&buf[..k]);
    }
    Ok((hex(&h.finalize()), n))
}

pub fn sha256_bytes(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(b))
}

#[cfg(test)]
mod tests {
    #[test]
    fn stamp_is_utc() {
        assert_eq!(super::stamp(0), "19700101-000000");
        assert_eq!(super::stamp(1_796_826_645), "20261209-143045");
    }
}
