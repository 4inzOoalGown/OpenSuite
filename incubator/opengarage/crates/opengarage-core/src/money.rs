use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Currency {
    #[serde(rename = "CHF")]
    Chf,
    #[serde(rename = "EUR")]
    Eur,
}

impl Currency {
    pub fn code(self) -> &'static str {
        match self {
            Currency::Chf => "CHF",
            Currency::Eur => "EUR",
        }
    }
    pub fn parse(s: &str) -> Option<Currency> {
        match s.trim().to_ascii_uppercase().as_str() {
            "CHF" => Some(Currency::Chf),
            "EUR" => Some(Currency::Eur),
            _ => None,
        }
    }
}

pub fn parse_amount(s: &str) -> Option<i64> {
    let t: String = s
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | ' ' | '\u{a0}' | '_'))
        .collect();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r.to_string()),
        None => (false, t),
    };
    let t = t.replace(',', ".");
    let (int, frac) = match t.split_once('.') {
        Some((a, b)) => (a, b),
        None => (t.as_str(), ""),
    };
    if int.is_empty() && frac.is_empty() || frac.len() > 2 || frac.contains('.') {
        return None;
    }
    if !int.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let i: i64 = if int.is_empty() { 0 } else { int.parse().ok()? };
    let f: i64 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<2}").parse().ok()?
    };
    let v = i.checked_mul(100)?.checked_add(f)?;
    Some(if neg { -v } else { v })
}

pub fn format_minor(v: i64) -> String {
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

pub type Totals = BTreeMap<Currency, i64>;

pub fn add(t: &mut Totals, c: Currency, v: i64) {
    *t.entry(c).or_insert(0) += v;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_amounts_without_float() {
        assert_eq!(parse_amount("1234.5"), Some(123_450));
        assert_eq!(parse_amount("1’234.50"), Some(123_450));
        assert_eq!(parse_amount("1'234,05"), Some(123_405));
        assert_eq!(parse_amount("0.1"), Some(10));
        assert_eq!(parse_amount("-12"), Some(-1200));
        assert_eq!(parse_amount(".5"), Some(50));
        assert_eq!(parse_amount("12.345"), None);
        assert_eq!(parse_amount("1.2.3"), None);
        assert_eq!(parse_amount("abc"), None);
        assert_eq!(parse_amount(""), None);
        assert_eq!(format_minor(123_405), "1234.05");
        assert_eq!(format_minor(-5), "-0.05");
    }
}
