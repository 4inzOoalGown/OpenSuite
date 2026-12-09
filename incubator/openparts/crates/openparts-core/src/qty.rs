use crate::{Error, Result};
use serde_json::Value;

pub const QTY_SCALE: u32 = 3;
pub const MONEY_SCALE: u32 = 2;
const LIMIT: i64 = 1_000_000_000_000_000;

pub fn parse_decimal(s: &str, scale: u32) -> Option<i64> {
    let mut t: String = s
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | '\u{2009}' | '\u{202f}' | '_' | ' '))
        .collect();
    if let (Some(d), Some(c)) = (t.rfind('.'), t.rfind(',')) {
        let (group, dec) = if d > c { (',', '.') } else { ('.', ',') };
        t = t.replace(group, "");
        t = t.replace(dec, ".");
    } else {
        t = t.replace(',', ".");
    }
    let (neg, body) = match t.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, t.strip_prefix('+').unwrap_or(&t)),
    };
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    if (int.is_empty() && frac.is_empty())
        || !int.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
        || frac.len() > scale as usize
        || int.len() > 15
    {
        return None;
    }
    let mut v: i64 = if int.is_empty() { 0 } else { int.parse().ok()? };
    v = v.checked_mul(10i64.pow(scale))?;
    if !frac.is_empty() {
        let f: i64 = frac.parse().ok()?;
        v += f * 10i64.pow(scale - frac.len() as u32);
    }
    if v > LIMIT {
        return None;
    }
    Some(if neg { -v } else { v })
}

pub fn from_value(v: &Value, field: &str, scale: u32) -> Result<Option<i64>> {
    let bad = || {
        Error::new(
            "invalid_number",
            format!("{field}: not a number with at most {scale} decimals"),
        )
        .with("field", field)
        .with("scale", scale)
    };
    match v {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => parse_decimal(s, scale).map(Some).ok_or_else(bad),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                return i
                    .checked_mul(10i64.pow(scale))
                    .filter(|x| x.abs() <= LIMIT)
                    .map(Some)
                    .ok_or_else(bad);
            }
            let f = n.as_f64().ok_or_else(bad)?;
            let scaled = f * 10f64.powi(scale as i32);
            if !scaled.is_finite() || scaled.abs() > LIMIT as f64 {
                return Err(bad());
            }
            let r = scaled.round();
            if (scaled - r).abs() > 1e-6 * scaled.abs().max(1.0) {
                return Err(bad());
            }
            Ok(Some(r as i64))
        }
        _ => Err(bad()),
    }
}

pub fn to_f64(v: i64, scale: u32) -> f64 {
    v as f64 / 10f64.powi(scale as i32)
}

pub fn fmt(v: i64, scale: u32) -> String {
    let p = 10i64.pow(scale);
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    let int = a / p as u64;
    let frac = a % p as u64;
    if scale == MONEY_SCALE {
        return format!("{sign}{int}.{frac:02}");
    }
    if frac == 0 {
        return format!("{sign}{int}");
    }
    let s = format!("{frac:0width$}", width = scale as usize);
    format!("{sign}{int}.{}", s.trim_end_matches('0'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decimals() {
        assert_eq!(parse_decimal("12", 3), Some(12000));
        assert_eq!(parse_decimal("1.5", 3), Some(1500));
        assert_eq!(parse_decimal("1,5", 3), Some(1500));
        assert_eq!(parse_decimal("1’234.50", 2), Some(123450));
        assert_eq!(parse_decimal("1'234,50", 2), Some(123450));
        assert_eq!(parse_decimal("1,234.50", 2), Some(123450));
        assert_eq!(parse_decimal("1.234,50", 2), Some(123450));
        assert_eq!(parse_decimal("-0.25", 2), Some(-25));
        assert_eq!(parse_decimal("0.001", 3), Some(1));
        assert_eq!(parse_decimal("0.0001", 3), None);
        assert_eq!(parse_decimal("1.005", 2), None);
        assert_eq!(parse_decimal("abc", 2), None);
        assert_eq!(parse_decimal("", 2), None);
        assert_eq!(parse_decimal("1e5", 2), None);
        assert_eq!(parse_decimal("99999999999999999", 3), None);
        assert_eq!(from_value(&json!(2.5), "q", 3).unwrap(), Some(2500));
        assert_eq!(from_value(&json!(3), "q", 3).unwrap(), Some(3000));
        assert_eq!(from_value(&json!("4,25"), "q", 3).unwrap(), Some(4250));
        assert!(from_value(&json!(0.0005), "q", 3).is_err());
        assert!(from_value(&json!(true), "q", 3).is_err());
        assert_eq!(from_value(&json!(null), "q", 3).unwrap(), None);
        assert_eq!(fmt(1500, 3), "1.5");
        assert_eq!(fmt(2000, 3), "2");
        assert_eq!(fmt(-125, 3), "-0.125");
        assert_eq!(fmt(123450, 2), "1234.50");
    }
}
