use crate::audit::Run;
use crate::baseline::{Finding, Severity, Status, TextWrap};
use crate::{civil, days_from_civil, risk, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FORMAT: &str = "openaudit-acceptances";
pub const REASON_MAX: usize = 500;
pub const ITEMS_MAX: usize = 5000;
const DAY: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Acceptance {
    pub host: String,
    pub rule: String,
    pub check: String,
    pub title: TextWrap,
    pub severity: Severity,
    pub value: Value,
    pub reason: String,
    pub created: i64,
    pub until: String,
    #[serde(default)]
    pub utc_offset_min: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub format: String,
    pub version: u32,
    pub items: Vec<Acceptance>,
}

impl Default for File {
    fn default() -> Self {
        File {
            format: FORMAT.into(),
            version: 1,
            items: vec![],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Active,
    Expired,
    Changed,
    Fixed,
    NotChecked,
    NotInRun,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    #[serde(flatten)]
    pub acceptance: Acceptance,
    pub state: State,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub score: Option<u32>,
    pub score_without: Option<u32>,
    pub active: usize,
    pub items: Vec<Item>,
}

fn parse_day(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !b
        .iter()
        .enumerate()
        .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return None;
    }
    let (y, m, d) = (
        s[..4].parse().ok()?,
        s[5..7].parse().ok()?,
        s[8..].parse().ok()?,
    );
    if !(1970..=9998).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(y, m, d);
    (civil(days) == (y, m, d)).then_some(days)
}

fn local_day(ms: i64, offset_min: i32) -> i64 {
    ms.saturating_add(i64::from(offset_min) * 60_000)
        .div_euclid(DAY)
}

fn last_day(today: i64) -> i64 {
    let (y, m, d) = civil(today);
    if (m, d) == (2, 29) {
        days_from_civil(y + 1, 2, 28)
    } else {
        days_from_civil(y + 1, m, d)
    }
}

pub fn create(
    run: &Run,
    rule: &str,
    reason: &str,
    until: &str,
    utc_offset_min: i32,
    now: i64,
) -> Result<Acceptance> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(Error::required("reason"));
    }
    if reason.chars().count() > REASON_MAX {
        return Err(Error::new("too_long", "reason is too long")
            .with("field", "reason")
            .with("max", REASON_MAX));
    }
    if reason.chars().any(|c| c.is_control() && c != '\n') {
        return Err(Error::invalid("reason", "reason has control characters"));
    }
    if until.is_empty() {
        return Err(Error::required("until"));
    }
    if !(-14 * 60..=14 * 60).contains(&utc_offset_min) {
        return Err(Error::invalid("until", "invalid time zone offset"));
    }
    let day = parse_day(until).ok_or_else(|| Error::invalid("until", "invalid end date"))?;
    let today = local_day(now, utc_offset_min);
    if day < today || day > last_day(today) {
        return Err(Error::new(
            "until_range",
            "the end date must be between today and one year from today",
        ));
    }
    let f = run
        .findings
        .iter()
        .find(|f| f.rule == rule)
        .ok_or_else(|| Error::not_found("rule", rule))?;
    if f.status != Status::Fail {
        return Err(Error::new(
            "not_failed",
            "only a failed finding can be accepted",
        ));
    }
    Ok(Acceptance {
        host: run.host.name.clone(),
        rule: f.rule.clone(),
        check: f.check.clone(),
        title: f.title.clone(),
        severity: f.severity,
        value: f.value.clone(),
        reason: reason.into(),
        created: now,
        until: until.into(),
        utc_offset_min,
        ended: None,
    })
}

fn expired(a: &Acceptance, now: i64) -> bool {
    let today = local_day(now, a.utc_offset_min.clamp(-14 * 60, 14 * 60));
    let created = local_day(a.created, a.utc_offset_min.clamp(-14 * 60, 14 * 60));
    match parse_day(&a.until) {
        Some(d) => created > today + 1 || today > d.min(last_day(created)),
        None => true,
    }
}

pub fn state(a: &Acceptance, run: &Run, now: i64) -> State {
    if let Some(e) = a.ended {
        return e;
    }
    if expired(a, now) {
        return State::Expired;
    }
    match run
        .findings
        .iter()
        .find(|f| f.rule == a.rule && f.check == a.check)
    {
        None => State::NotInRun,
        Some(f) => match f.status {
            Status::Fail if f.value == a.value => State::Active,
            Status::Fail | Status::NotApplicable => State::Changed,
            Status::Unknown | Status::NeedsAdmin => State::NotChecked,
            Status::Pass | Status::Info => State::Fixed,
        },
    }
}

pub fn settle(items: &mut [Acceptance], run: &Run, now: i64) -> bool {
    let mut any = false;
    for a in items
        .iter_mut()
        .filter(|a| a.host == run.host.name && a.ended.is_none())
    {
        let s = state(a, run, now);
        if matches!(s, State::Expired | State::Changed | State::Fixed) {
            a.ended = Some(s);
            any = true;
        }
    }
    any
}

pub fn view(items: &[Acceptance], run: &Run, now: i64) -> View {
    let items: Vec<Item> = items
        .iter()
        .filter(|a| a.host == run.host.name)
        .map(|a| Item {
            acceptance: a.clone(),
            state: state(a, run, now),
        })
        .collect();
    let v = View {
        score: run.summary.score,
        score_without: None,
        active: items.iter().filter(|i| i.state == State::Active).count(),
        items,
    };
    let rest: Vec<Finding> = run
        .findings
        .iter()
        .filter(|f| v.accepted(f).is_none())
        .cloned()
        .collect();
    View {
        score_without: risk::summarize(&rest).score,
        ..v
    }
}

impl View {
    pub fn accepted(&self, f: &Finding) -> Option<&Acceptance> {
        self.items
            .iter()
            .find(|i| {
                i.state == State::Active
                    && i.acceptance.rule == f.rule
                    && i.acceptance.check == f.check
            })
            .map(|i| &i.acceptance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_796_299_200_000;
    #[test]
    fn days() {
        assert_eq!(parse_day("2026-12-03"), Some(NOW.div_euclid(DAY)));
        for bad in [
            "2026-02-30",
            "2026-13-01",
            "2026-1-01",
            "+026-01-01",
            "20ä6-01-1",
            "",
            "9999-12-31",
        ] {
            assert_eq!(parse_day(bad), None, "{bad}");
        }
        let leap = days_from_civil(2028, 2, 29);
        assert_eq!(civil(last_day(leap)), (2029, 2, 28));
        assert_eq!(civil(last_day(NOW / DAY)), (2027, 12, 3));
        assert_eq!(local_day(NOW, 13 * 60), NOW / DAY + 1);
    }
    #[test]
    fn expiry_is_the_end_of_the_local_day_and_never_later_than_a_year() {
        let mut a = Acceptance {
            host: "h".into(),
            rule: "r".into(),
            check: "c".into(),
            title: TextWrap::default(),
            severity: Severity::High,
            value: Value::Null,
            reason: "x".into(),
            created: NOW,
            until: "2026-12-04".into(),
            utc_offset_min: 60,
            ended: None,
        };
        let end = days_from_civil(2026, 12, 5) * DAY - 3_600_000;
        assert!(!expired(&a, end - 1));
        assert!(expired(&a, end));
        a.until = "2099-01-01".into();
        assert!(!expired(&a, NOW + 364 * DAY));
        assert!(expired(&a, NOW + 367 * DAY));
        a.created = NOW + 30 * DAY;
        assert!(expired(&a, NOW));
        a.created = i64::MAX;
        assert!(expired(&a, NOW));
        a.created = NOW;
        a.until = "never".into();
        assert!(expired(&a, NOW));
    }
}
