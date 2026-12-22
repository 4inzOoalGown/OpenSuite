use crate::playlog::Session;
use crate::{civil, civil_days, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const DAY: i64 = 86_400_000;
const MAX_OFFSETS: usize = 4096;
const MAX_DAY_BARS: i64 = 31;
const MAX_MONTH_BARS: i64 = 36;
pub const MAX_TIME: i64 = 253_402_214_400_000;
pub const TOP_GAMES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Period {
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "12m")]
    Year,
    #[serde(rename = "all")]
    All,
}

impl Period {
    pub fn parse(s: &str) -> Option<Period> {
        match s {
            "7d" => Some(Period::Week),
            "30d" => Some(Period::Month),
            "12m" => Some(Period::Year),
            "all" => Some(Period::All),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Day,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Offset {
    pub from: i64,
    pub minutes: i32,
}

#[derive(Debug, Clone)]
pub struct Zone(Vec<Offset>);

impl Zone {
    pub fn new(list: Vec<Offset>) -> Result<Zone> {
        let bad = |m: &str| Err(Error::invalid("offsets", m));
        if list.is_empty() || list.len() > MAX_OFFSETS {
            return bad("offsets: 1 to 4096 values expected");
        }
        if list.iter().any(|o| !(-1440..=1440).contains(&o.minutes)) {
            return bad("offsets: more than 24 hours");
        }
        if list.windows(2).any(|w| w[0].from >= w[1].from) {
            return bad("offsets: not in ascending order");
        }
        Ok(Zone(list))
    }

    fn shift(o: &Offset) -> i64 {
        i64::from(o.minutes) * 60_000
    }

    pub fn day(&self, ms: i64) -> i64 {
        let i = self.0.partition_point(|o| o.from <= ms).saturating_sub(1);
        (ms + Zone::shift(&self.0[i])).div_euclid(DAY)
    }

    pub fn day_start(&self, day: i64) -> i64 {
        for (i, o) in self.0.iter().enumerate() {
            let midnight = day * DAY - Zone::shift(o);
            let t = if i == 0 {
                midnight
            } else {
                midnight.max(o.from)
            };
            if self.0.get(i + 1).is_none_or(|n| t < n.from) {
                return t;
            }
        }
        day * DAY
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bucket {
    pub date: String,
    pub start: i64,
    pub end: i64,
    pub play_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Sum {
    pub play_ms: i64,
    pub sessions: u32,
    pub tracked_sessions: u32,
    pub partial_sessions: u32,
}

impl Sum {
    fn add(&mut self, play_ms: Option<i64>, partial: bool) {
        self.sessions += 1;
        if let Some(ms) = play_ms {
            self.play_ms += ms;
            self.tracked_sessions += 1;
            self.partial_sessions += u32::from(partial);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameSum {
    pub key: String,
    #[serde(flatten)]
    pub sum: Sum,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayStats {
    pub period: Period,
    pub unit: Unit,
    pub from: i64,
    pub to: i64,
    #[serde(flatten)]
    pub total: Sum,
    pub buckets: Vec<Bucket>,
    pub games: Vec<GameSum>,
    pub games_total: usize,
}

fn month_index(day: i64) -> i64 {
    let (y, m, _) = civil(day);
    y * 12 + i64::from(m) - 1
}

fn month_day(index: i64) -> i64 {
    civil_days(index.div_euclid(12), index.rem_euclid(12) as u32 + 1, 1)
}

fn bucket_days(unit: Unit, first: i64, today: i64) -> Vec<i64> {
    match unit {
        Unit::Day => (first..=today + 1).collect(),
        Unit::Month => (month_index(first)..=month_index(today) + 1)
            .map(month_day)
            .collect(),
        Unit::Year => (civil(first).0..=civil(today).0 + 1)
            .map(|y| civil_days(y, 1, 1))
            .collect(),
    }
}

pub fn compute(sessions: &[Session], period: Period, zone: &Zone, now: i64) -> PlayStats {
    let today = zone.day(now);
    let to = zone.day_start(today + 1);
    let (first, unit) = match period {
        Period::Week => (today - 6, Unit::Day),
        Period::Month => (today - 29, Unit::Day),
        Period::Year => (month_day(month_index(today) - 11), Unit::Month),
        Period::All => {
            let first = sessions
                .iter()
                .map(|s| s.start.max(0))
                .filter(|s| *s < to)
                .min()
                .map_or(today, |s| zone.day(s));
            let unit = if today - first < MAX_DAY_BARS {
                Unit::Day
            } else if month_index(today) - month_index(first) < MAX_MONTH_BARS {
                Unit::Month
            } else {
                Unit::Year
            };
            (first, unit)
        }
    };
    let days = bucket_days(unit, first, today);
    let mut buckets: Vec<Bucket> = days
        .windows(2)
        .map(|w| {
            let (y, m, d) = civil(w[0]);
            Bucket {
                date: format!("{y:04}-{m:02}-{d:02}"),
                start: zone.day_start(w[0]),
                end: zone.day_start(w[1]).min(to),
                play_ms: 0,
            }
        })
        .collect();
    let from = buckets.first().map_or(to, |b| b.start);

    let mut total = Sum::default();
    let mut games: HashMap<&str, Sum> = HashMap::new();
    for s in sessions {
        let a = s.start.max(0);
        let b = match s.duration_ms {
            Some(_) => s.end.unwrap_or(a).max(a),
            None => a,
        };
        if a >= to || (a < from && b <= from) {
            continue;
        }
        let ms = s.duration_ms.map(|_| {
            let mut sum = 0;
            for x in &mut buckets {
                let part = (b.min(x.end) - a.max(x.start)).max(0);
                x.play_ms += part;
                sum += part;
            }
            sum
        });
        let partial = s.end_reason.is_some();
        total.add(ms, partial);
        games.entry(&s.key).or_default().add(ms, partial);
    }
    let mut games: Vec<GameSum> = games
        .into_iter()
        .map(|(k, sum)| GameSum {
            key: k.to_string(),
            sum,
        })
        .collect();
    games.sort_by(|a, b| {
        (b.sum.play_ms, b.sum.sessions)
            .cmp(&(a.sum.play_ms, a.sum.sessions))
            .then_with(|| a.key.cmp(&b.key))
    });
    let games_total = games.len();
    games.truncate(TOP_GAMES);
    PlayStats {
        period,
        unit,
        from,
        to,
        total,
        buckets,
        games,
        games_total,
    }
}
