pub mod calc;
pub mod calcs;
pub mod eseries;
pub mod num;
pub mod pdf;
pub mod project;
pub mod service;
pub mod study;
pub mod text;
pub mod units;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    De,
}

impl Lang {
    pub fn parse(s: &str) -> Option<Lang> {
        match s.to_ascii_lowercase().as_str() {
            "en" | "en-gb" => Some(Lang::En),
            "de" | "de-ch" => Some(Lang::De),
            _ => None,
        }
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn civil(secs: u64) -> (i64, u32, u32) {
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

pub fn date(secs: u64, lang: Lang) -> String {
    let (y, m, d) = civil(secs);
    match lang {
        Lang::De => format!("{d:02}.{m:02}.{y}"),
        Lang::En => format!("{d:02}/{m:02}/{y}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_in_swiss_and_british_format() {
        assert_eq!(date(1_796_826_645, Lang::De), "09.12.2026");
        assert_eq!(date(1_796_826_645, Lang::En), "09/12/2026");
        assert_eq!(date(951_782_400, Lang::De), "29.02.2000");
        assert_eq!(date(0, Lang::En), "01/01/1970");
    }
}
