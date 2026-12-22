pub mod cost;
pub mod discovery;
pub mod drivers;
pub mod gcode;
pub mod net;
pub mod preview;
pub mod printer;
pub mod secrets;
pub mod service;
pub mod stats;
pub mod store;

use serde_json::{json, Map, Value};
use std::fmt;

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
    pub fn unsupported(op: &str, reason: &str) -> Error {
        Error::new(
            "unsupported",
            format!("{op} is not offered by this printer API"),
        )
        .with("op", op)
        .with("reason", reason)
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
