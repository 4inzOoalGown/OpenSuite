pub mod draw;
pub mod exam;
pub mod grade;
pub mod question;
pub mod schedule;
pub mod service;
pub mod store;
pub mod study;
pub mod transfer;

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}
