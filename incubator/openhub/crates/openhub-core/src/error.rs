use chrono::{DateTime, Utc};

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
