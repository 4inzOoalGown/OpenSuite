use crate::{Error, Result};
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct VinCheck {
    pub normalized: String,
    pub id_kind: String,
    pub region: Option<&'static str>,
    pub check_digit: &'static str,
    pub check_required: bool,
    pub warning: Option<&'static str>,
}

fn translit(c: u8) -> Option<u32> {
    Some(match c {
        b'0'..=b'9' => u32::from(c - b'0'),
        b'A' | b'J' => 1,
        b'B' | b'K' | b'S' => 2,
        b'C' | b'L' | b'T' => 3,
        b'D' | b'M' | b'U' => 4,
        b'E' | b'N' | b'V' => 5,
        b'F' | b'W' => 6,
        b'G' | b'P' | b'X' => 7,
        b'H' | b'Y' => 8,
        b'R' | b'Z' => 9,
        _ => return None,
    })
}

const WEIGHTS: [u32; 17] = [8, 7, 6, 5, 4, 3, 2, 10, 0, 9, 8, 7, 6, 5, 4, 3, 2];

pub fn check_digit(vin: &str) -> Option<char> {
    let b = vin.as_bytes();
    if b.len() != 17 {
        return None;
    }
    let mut sum = 0;
    for (i, c) in b.iter().enumerate() {
        sum += translit(*c)? * WEIGHTS[i];
    }
    let r = sum % 11;
    Some(if r == 10 {
        'X'
    } else {
        char::from(b'0' + r as u8)
    })
}

fn region(c: u8) -> Option<&'static str> {
    Some(match c {
        b'1'..=b'5' => "north_america",
        b'6' | b'7' => "oceania",
        b'8' | b'9' => "south_america",
        b'A'..=b'H' => "africa",
        b'J'..=b'R' => "asia",
        b'S'..=b'Z' => "europe",
        _ => return None,
    })
}

pub fn check(raw: &str, id_kind: &str) -> Result<VinCheck> {
    let n: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase();
    if id_kind == "frame" {
        let ok = (4..=30).contains(&n.len()) && n.bytes().all(|c| c.is_ascii_alphanumeric());
        if !ok {
            return Err(Error::with(
                "frame_invalid",
                "a frame number has 4 to 30 letters and digits",
                json!({ "value": raw }),
            ));
        }
        return Ok(VinCheck {
            normalized: n,
            id_kind: "frame".into(),
            region: None,
            check_digit: "not_applicable",
            check_required: false,
            warning: None,
        });
    }
    if n.len() != 17 {
        return Err(Error::with(
            "vin_length",
            format!("a VIN has 17 characters, this one has {}", n.len()),
            json!({ "len": n.len() }),
        ));
    }
    if let Some(bad) = n
        .bytes()
        .find(|c| !c.is_ascii_alphanumeric() || matches!(c, b'I' | b'O' | b'Q'))
    {
        return Err(Error::with(
            "vin_chars",
            format!(
                "a VIN cannot contain {:?} (I, O and Q are never used)",
                char::from(bad)
            ),
            json!({ "char": char::from(bad).to_string() }),
        ));
    }
    let reg = region(n.as_bytes()[0]);
    let required = reg == Some("north_america");
    let ok = check_digit(&n) == Some(char::from(n.as_bytes()[8]));
    let warning = match (ok, required) {
        (true, _) => None,
        (false, true) => Some("check_digit_mismatch"),
        (false, false) => Some("check_digit_not_used"),
    };
    Ok(VinCheck {
        normalized: n,
        id_kind: "vin".into(),
        region: reg,
        check_digit: if ok { "valid" } else { "invalid" },
        check_required: required,
        warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn north_american_check_digit() {
        let c = check("1M8GDM9AXKP042788", "vin").unwrap();
        assert_eq!(c.check_digit, "valid");
        assert!(c.check_required);
        assert_eq!(c.warning, None);
        let c = check("1M8GDM9A1KP042788", "vin").unwrap();
        assert_eq!(c.check_digit, "invalid");
        assert_eq!(c.warning, Some("check_digit_mismatch"));
        assert_eq!(check_digit("11111111111111111"), Some('1'));
    }

    #[test]
    fn european_vins_are_accepted_without_check_digit() {
        let c = check("wvw zzz1jz3w386752", "vin").unwrap();
        assert_eq!(c.normalized, "WVWZZZ1JZ3W386752");
        assert_eq!(c.region, Some("europe"));
        assert!(!c.check_required);
        if c.check_digit == "invalid" {
            assert_eq!(c.warning, Some("check_digit_not_used"));
        }
        assert!(check("ZFA31200000123456", "vin").is_ok());
    }

    #[test]
    fn rejects_bad_format() {
        assert_eq!(
            check("WVWZZZ1JZ3W38675", "vin").unwrap_err().code,
            "vin_length"
        );
        assert_eq!(
            check("WVWZZZ1JZ3W38675O", "vin").unwrap_err().code,
            "vin_chars"
        );
        assert_eq!(
            check("WVWZZZ1JZ3W3867I2", "vin").unwrap_err().code,
            "vin_chars"
        );
        assert!(check("JH2SC59", "frame").is_ok());
        assert_eq!(check("ab", "frame").unwrap_err().code, "frame_invalid");
        assert_eq!(check("AB#123", "frame").unwrap_err().code, "frame_invalid");
    }
}
