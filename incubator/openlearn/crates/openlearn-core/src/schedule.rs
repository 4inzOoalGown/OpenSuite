use serde::{Deserialize, Serialize};

pub const ALGORITHM: &str = "Leitner system, 5 boxes";
pub const INTERVALS: [i64; 5] = [1, 2, 4, 8, 16];
pub const BOXES: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub bx: u8,
    pub due: i64,
    pub reps: u32,
    pub lapses: u32,
    pub last: Option<i64>,
}

impl Card {
    pub fn new_card() -> Card {
        Card {
            bx: 0,
            due: i64::MIN,
            reps: 0,
            lapses: 0,
            last: None,
        }
    }

    pub fn is_new(&self) -> bool {
        self.bx == 0
    }

    pub fn is_due(&self, today: i64) -> bool {
        self.bx > 0 && self.due <= today
    }
}

pub fn interval(bx: u8) -> i64 {
    INTERVALS[(bx.clamp(1, BOXES) - 1) as usize]
}

pub fn review(card: Card, correct: bool, today: i64) -> Card {
    let bx = if correct {
        if card.bx == 0 {
            2
        } else {
            (card.bx + 1).min(BOXES)
        }
    } else {
        1
    };
    Card {
        bx,
        due: today + interval(bx),
        reps: card.reps + 1,
        lapses: card.lapses + u32::from(!correct && card.bx > 0),
        last: Some(today),
    }
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn parse_day(s: &str) -> Option<i64> {
    if !crate::question::valid_date(s) {
        return None;
    }
    Some(days_from_civil(
        s[0..4].parse().ok()?,
        s[5..7].parse().ok()?,
        s[8..10].parse().ok()?,
    ))
}

pub fn format_day(d: i64) -> String {
    let (y, m, dd) = civil_from_days(d);
    format!("{y:04}-{m:02}-{dd:02}")
}

pub fn today_utc() -> i64 {
    crate::now() / 86_400_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_conversion_round_trips() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(parse_day("2026-12-09"), Some(days_from_civil(2026, 12, 9)));
        for d in [-1000, 0, 59, 60, 11_000, 20_796, 40_000] {
            assert_eq!(parse_day(&format_day(d)), Some(d));
        }
    }
}
