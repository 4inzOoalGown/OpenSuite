use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid data: {0}")]
    Invalid(String),
    #[error("signature check failed: {0}")]
    Signature(String),
    #[error("catalogue expired at {0}")]
    Expired(DateTime<Utc>),
    #[error("catalogue sequence {got} is older than the last accepted {seen} (rollback refused)")]
    Rollback { got: u64, seen: u64 },
    #[error("update metadata refused: {0}")]
    Metadata(String),
    #[error("download does not match the catalogue: {0}")]
    Integrity(String),
    #[error("publisher key not allowed: {0}")]
    Publisher(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("refused: {0}")]
    Refused(String),
    #[error("busy: {0}")]
    Busy(String),
    #[error("cancelled")]
    Cancelled,
    #[error("could not start: {0}")]
    Launch(String),
    #[error("network: {0}")]
    Network(String),
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("archive: {0}")]
    Zip(#[from] zip::result::ZipError),
}

pub type Result<T> = std::result::Result<T, Error>;

pub const CODES: [&str; 17] = [
    "OH-INVALID",
    "OH-SIGNATURE",
    "OH-EXPIRED",
    "OH-ROLLBACK",
    "OH-METADATA",
    "OH-INTEGRITY",
    "OH-PUBLISHER",
    "OH-NOT-FOUND",
    "OH-REFUSED",
    "OH-BUSY",
    "OH-CANCELLED",
    "OH-LAUNCH",
    "OH-NETWORK",
    "OH-IO",
    "OH-JSON",
    "OH-ARCHIVE",
    "OH-INTERRUPTED",
];

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Invalid(_) => "OH-INVALID",
            Error::Signature(_) => "OH-SIGNATURE",
            Error::Expired(_) => "OH-EXPIRED",
            Error::Rollback { .. } => "OH-ROLLBACK",
            Error::Metadata(_) => "OH-METADATA",
            Error::Integrity(_) => "OH-INTEGRITY",
            Error::Publisher(_) => "OH-PUBLISHER",
            Error::NotFound(_) => "OH-NOT-FOUND",
            Error::Refused(_) => "OH-REFUSED",
            Error::Busy(_) => "OH-BUSY",
            Error::Cancelled => "OH-CANCELLED",
            Error::Launch(_) => "OH-LAUNCH",
            Error::Network(_) => "OH-NETWORK",
            Error::Io(_) => "OH-IO",
            Error::Json(_) => "OH-JSON",
            Error::Zip(_) => "OH-ARCHIVE",
        }
    }

    pub fn retryable(&self) -> bool {
        matches!(self, Error::Network(_) | Error::Io(_) | Error::Busy(_))
    }

    pub fn info(&self) -> ErrorInfo {
        ErrorInfo {
            code: self.code().into(),
            message: redact(&self.to_string()),
            retryable: self.retryable(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErrorInfo {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

impl ErrorInfo {
    pub fn new(code: &str, message: impl Into<String>) -> ErrorInfo {
        ErrorInfo {
            code: code.into(),
            message: redact(&message.into()),
            retryable: false,
        }
    }
}

impl From<&Error> for ErrorInfo {
    fn from(e: &Error) -> Self {
        e.info()
    }
}

impl std::fmt::Display for ErrorInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        let (head, tail) = rest.split_at(i + 3);
        out.push_str(head);
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '"' | '\'' | ')' | ','))
            .unwrap_or(tail.len());
        let authority = &tail[..end];
        match authority.rfind('@') {
            Some(at) => {
                out.push_str("***");
                out.push_str(&authority[at..]);
            }
            None => out.push_str(authority),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    let mut clean = String::with_capacity(out.len());
    for word in out.split_inclusive(|c: char| c.is_whitespace() || c == '&' || c == '?') {
        let lower = word.to_ascii_lowercase();
        let secret = ["token=", "password=", "passwd=", "secret=", "key="]
            .iter()
            .find(|k| lower.starts_with(*k));
        match secret {
            Some(k) => {
                clean.push_str(&word[..k.len()]);
                clean.push_str("***");
                if let Some(last) = word
                    .chars()
                    .last()
                    .filter(|c| c.is_whitespace() || *c == '&')
                {
                    clean.push(last);
                }
            }
            None => clean.push_str(word),
        }
    }
    clean
}
