use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VinInfo {
    pub vin: String,
    pub valid: bool,
    pub problem: Option<&'static str>,
    pub wmi: Option<String>,
    pub region: Option<&'static str>,
    pub small_manufacturer: bool,
    pub manufacturer: Option<String>,
    pub north_american: bool,
    pub check_digit: &'static str,
    pub check_expected: Option<char>,
    pub model_years: Vec<u16>,
    pub model_year_rule: &'static str,
}

const YEARS: &str = "ABCDEFGHJKLMNPRSTVWXY123456789";
const WEIGHTS: [u32; 17] = [8, 7, 6, 5, 4, 3, 2, 10, 0, 9, 8, 7, 6, 5, 4, 3, 2];

fn value(c: char) -> Option<u32> {
    if let Some(d) = c.to_digit(10) {
        return Some(d);
    }
    Some(match c {
        'A' | 'J' => 1,
        'B' | 'K' | 'S' => 2,
        'C' | 'L' | 'T' => 3,
        'D' | 'M' | 'U' => 4,
        'E' | 'N' | 'V' => 5,
        'F' | 'W' => 6,
        'G' | 'P' | 'X' => 7,
        'H' | 'Y' => 8,
        'R' | 'Z' => 9,
        _ => return None,
    })
}

pub fn check_digit(vin: &str) -> Option<char> {
    let cs: Vec<char> = vin.chars().collect();
    if cs.len() != 17 {
        return None;
    }
    let mut sum = 0;
    for (i, c) in cs.iter().enumerate() {
        sum += value(*c)? * WEIGHTS[i];
    }
    let r = sum % 11;
    Some(if r == 10 {
        'X'
    } else {
        char::from_digit(r, 10)?
    })
}

pub fn region(c: char) -> Option<&'static str> {
    Some(match c {
        'A'..='H' => "africa",
        'J'..='R' => "asia",
        'S'..='Z' => "europe",
        '1'..='5' => "north_america",
        '6' | '7' => "oceania",
        '8' | '9' => "south_america",
        _ => return None,
    })
}

pub fn decode(raw: &str) -> VinInfo {
    let vin: String = raw.trim().to_ascii_uppercase();
    let mut info = VinInfo {
        vin: vin.clone(),
        valid: false,
        problem: None,
        wmi: None,
        region: None,
        small_manufacturer: false,
        manufacturer: None,
        north_american: false,
        check_digit: "not_checked",
        check_expected: None,
        model_years: vec![],
        model_year_rule: "none",
    };
    if vin.chars().count() != 17 {
        info.problem = Some("length");
        return info;
    }
    if !vin.chars().all(|c| c.is_ascii_alphanumeric()) {
        info.problem = Some("characters");
        return info;
    }
    if vin.chars().any(|c| matches!(c, 'I' | 'O' | 'Q')) {
        info.problem = Some("ioq");
        return info;
    }
    info.valid = true;
    let cs: Vec<char> = vin.chars().collect();
    info.wmi = Some(cs[..3].iter().collect());
    info.region = region(cs[0]);
    info.small_manufacturer = cs[2] == '9';
    info.north_american = matches!(cs[0], '1'..='5');
    info.check_expected = check_digit(&vin);
    let ok = info.check_expected == Some(cs[8]);
    info.check_digit = match (info.north_american, ok) {
        (true, true) => "valid",
        (true, false) => "invalid",
        (false, true) => "matches",
        (false, false) => "not_used",
    };
    if let Some(i) = YEARS.find(cs[9]) {
        let a = 1980 + i as u16;
        let b = 2010 + i as u16;
        if info.north_american {
            info.model_years = vec![if cs[6].is_ascii_digit() { a } else { b }];
            info.model_year_rule = "na_position7";
        } else {
            info.model_years = vec![a, b];
            info.model_year_rule = "ambiguous";
        }
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_digits() {
        assert_eq!(check_digit("1M8GDM9AXKP042788"), Some('X'));
        let d = decode("1m8gdm9axkp042788");
        assert!(d.valid);
        assert_eq!(d.check_digit, "valid");
        assert_eq!(d.region, Some("north_america"));
        assert_eq!(d.model_years, vec![1989]);
        let bad = decode("1M8GDM9A1KP042788");
        assert_eq!(bad.check_digit, "invalid");
        assert_eq!(bad.check_expected, Some('X'));
    }

    #[test]
    fn europe_and_errors() {
        let d = decode("VX9DSL00055000042");
        assert!(d.valid);
        assert_eq!(d.region, Some("europe"));
        assert!(d.small_manufacturer);
        assert_eq!(d.model_years, vec![2005, 2035]);
        assert!(matches!(d.check_digit, "not_used" | "matches"));
        assert_eq!(decode("SHORT").problem, Some("length"));
        assert_eq!(decode("VX9DSL0I055000042").problem, Some("ioq"));
        assert_eq!(decode("VX9DSL0-055000042").problem, Some("characters"));
    }
}
