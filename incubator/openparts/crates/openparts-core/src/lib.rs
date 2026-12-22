pub mod attachments;
pub mod backup;
pub mod catalog;
pub mod code128;
pub mod csvio;
pub mod db;
pub mod ean;
pub mod labels;
pub mod pdf;
pub mod picking;
pub mod purchasing;
pub mod qty;
pub mod reports;
pub mod service;
pub mod sheets;
pub mod stock;
pub mod stocktake;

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
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        if let rusqlite::Error::SqliteFailure(f, _) = &e {
            if f.code == rusqlite::ErrorCode::DatabaseBusy
                || f.code == rusqlite::ErrorCode::DatabaseLocked
            {
                return Error::new("busy", format!("the database is busy: {e}"));
            }
        }
        Error::new("db", format!("database error: {e}"))
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::new("io", e.to_string())
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn stamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil(days);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn day(ms: i64) -> (i64, u32, u32) {
    civil(ms.div_euclid(86_400_000))
}

pub fn fmt_date(ms: i64, lang: &str) -> String {
    let (y, m, d) = day(ms);
    if lang == "de" {
        format!("{d:02}.{m:02}.{y:04}")
    } else {
        format!("{d:02}/{m:02}/{y:04}")
    }
}

pub fn fmt_num(v: f64, decimals: usize, lang: &str) -> String {
    let s = format!("{:.*}", decimals, v.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let sep = if lang == "de" { '’' } else { ',' };
    let mut out = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(ch);
    }
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    if v < 0.0 && out.chars().any(|c| c.is_ascii_digit() && c != '0') {
        out.insert(0, '-');
    }
    out
}

pub fn fmt_qty(v: f64, lang: &str) -> String {
    let s = fmt_num(v, 3, lang);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

pub fn fmt_money(v: f64, currency: &str, lang: &str) -> String {
    format!("{currency} {}", fmt_num(v, 2, lang))
}

pub fn date_ms(s: &str) -> Option<i64> {
    if !purchasing::valid_date(s) {
        return None;
    }
    let y: i64 = s[..4].parse().ok()?;
    let m: i64 = s[5..7].parse().ok()?;
    let d: i64 = s[8..10].parse().ok()?;
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146097 + doe - 719468) * 86_400_000)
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
        assert_eq!(super::fmt_date(1_796_299_200_000, "de"), "03.12.2026");
        assert_eq!(super::fmt_date(1_796_299_200_000, "en"), "03/12/2026");
        assert_eq!(super::fmt_num(1234.5, 2, "de"), "1’234.50");
        assert_eq!(super::fmt_num(-1234567.0, 0, "en"), "-1,234,567");
        assert_eq!(super::fmt_qty(2.5, "de"), "2.5");
        assert_eq!(super::fmt_qty(1000.0, "de"), "1’000");
        assert_eq!(super::fmt_money(0.08, "CHF", "en"), "CHF 0.08");
        assert_eq!(super::date_ms("2026-12-03"), Some(1_796_256_000_000));
        assert_eq!(super::date_ms("1970-01-01"), Some(0));
        assert_eq!(
            super::day(super::date_ms("2000-02-29").unwrap()),
            (2000, 2, 29)
        );
        assert_eq!(super::date_ms("2026-02-29"), None);
    }
}
