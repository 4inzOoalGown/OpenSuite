use serde_json::{json, Map, Value};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub code: String,
    pub message: String,
    pub params: Map<String, Value>,
}

impl Error {
    pub fn new(code: &str, message: impl Into<String>) -> Error {
        Error {
            code: code.into(),
            message: message.into(),
            params: Map::new(),
        }
    }
    pub fn with(mut self, k: &str, v: impl Into<Value>) -> Error {
        self.params.insert(k.into(), v.into());
        self
    }
    pub fn to_json(&self) -> String {
        json!({ "code": self.code, "message": self.message, "params": self.params }).to_string()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::new("io", e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn parse_err(format: &str, msg: impl Into<String>) -> Error {
    Error::new("parse", msg).with("format", format)
}
