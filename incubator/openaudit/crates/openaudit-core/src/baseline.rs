use crate::obs::{catalog, Category, ObsState, Observation};
use crate::risk::{self, Risk};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const FORMAT: &str = "openaudit-baseline";
pub const BUILTIN_ID: &str = "builtin-default";
const BUILTIN: &str = include_str!("../baselines/default.json");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Text {
    pub en: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub de: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TextIn {
    Plain(String),
    Lang {
        en: String,
        #[serde(default)]
        de: Option<String>,
    },
}

impl<'de> Deserialize<'de> for TextWrap {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Ok(TextWrap(match TextIn::deserialize(d)? {
            TextIn::Plain(en) => Text { en, de: None },
            TextIn::Lang { en, de } => Text { en, de },
        }))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextWrap(pub Text);

impl Serialize for TextWrap {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl TextWrap {
    pub fn get(&self, lang: &str) -> &str {
        match (lang, &self.0.de) {
            ("de", Some(d)) if !d.is_empty() => d,
            _ => &self.0.en,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.0.en.trim().is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Low => "low",
            Severity::Medium => "medium",
            Severity::High => "high",
            Severity::Critical => "critical",
        }
    }
    pub const ALL: [Severity; 5] = [
        Severity::Critical,
        Severity::High,
        Severity::Medium,
        Severity::Low,
        Severity::Info,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exposure {
    Network,
    Local,
    Physical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Eq,
    Ne,
    In,
    NotIn,
    Gte,
    Lte,
    Range,
    SubsetOf,
    Empty,
    MaxCount,
    MaxAgeDays,
    ModeMax,
    Info,
}

pub const OPS: [&str; 13] = [
    "eq",
    "ne",
    "in",
    "not_in",
    "gte",
    "lte",
    "range",
    "subset_of",
    "empty",
    "max_count",
    "max_age_days",
    "mode_max",
    "info",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Remediation {
    #[serde(default)]
    pub text: TextWrap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub risk: TextWrap,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub check: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub op: Op,
    #[serde(default)]
    pub expected: Value,
    pub severity: Severity,
    pub exposure: Exposure,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "TextWrap::is_empty")]
    pub title: TextWrap,
    #[serde(default)]
    pub rationale: TextWrap,
    #[serde(default)]
    pub remediation: Remediation,
    #[serde(default)]
    pub references: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Baseline {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: TextWrap,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default)]
    pub updated: i64,
    pub rules: Vec<Rule>,
}

pub fn builtin() -> Baseline {
    let mut b: Baseline = serde_json::from_str(BUILTIN).expect("built-in baseline is valid");
    b.builtin = true;
    b
}

pub fn validate(b: &Baseline) -> Result<Vec<String>> {
    if b.format != FORMAT {
        return Err(
            Error::new("wrong_format", "This is not an OpenAudit baseline")
                .with("format", b.format.clone()),
        );
    }
    if b.version > 1 {
        return Err(Error::new(
            "newer_format",
            "The baseline was written by a newer OpenAudit",
        ));
    }
    let name = b.name.trim();
    if name.is_empty() {
        return Err(Error::required("name"));
    }
    if name.chars().count() > 120 {
        return Err(Error::new("too_long", "name is too long")
            .with("field", "name")
            .with("max", 120));
    }
    if b.rules.len() > 2000 {
        return Err(Error::new("too_many_rules", "too many rules").with("max", 2000));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut warnings = Vec::new();
    for r in &b.rules {
        if r.id.trim().is_empty() || r.id.len() > 64 || r.id.chars().any(|c| c.is_control()) {
            return Err(Error::new(
                "invalid_rule_id",
                "rule id must be 1 to 64 printable characters",
            )
            .with("rule", r.id.clone()));
        }
        if !seen.insert(r.id.clone()) {
            return Err(
                Error::new("duplicate_rule", "rule id used twice").with("rule", r.id.clone())
            );
        }
        let need = |ok: bool, what: &str| -> Result<()> {
            if ok {
                Ok(())
            } else {
                Err(Error::new(
                    "invalid_expected",
                    format!("rule {}: expected value must be {what}", r.id),
                )
                .with("rule", r.id.clone())
                .with("what", what))
            }
        };
        match r.op {
            Op::In | Op::NotIn | Op::SubsetOf => need(r.expected.is_array(), "a list")?,
            Op::Gte | Op::Lte | Op::MaxCount | Op::MaxAgeDays => {
                need(r.expected.is_number(), "a number")?
            }
            Op::Range => need(
                r.expected
                    .as_array()
                    .is_some_and(|a| a.len() == 2 && a.iter().all(Value::is_number)),
                "a list of two numbers",
            )?,
            Op::ModeMax => need(
                r.expected
                    .as_str()
                    .is_some_and(|s| u32::from_str_radix(s, 8).is_ok()),
                "an octal mode like \"0644\"",
            )?,
            Op::Eq | Op::Ne => need(!r.expected.is_null(), "set")?,
            Op::Empty | Op::Info => {}
        }
        if catalog(&r.check).is_none() {
            warnings.push(r.id.clone());
        }
    }
    Ok(warnings)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Fail,
    Pass,
    Info,
    Unknown,
    NeedsAdmin,
    NotApplicable,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Fail => "fail",
            Status::Pass => "pass",
            Status::Info => "info",
            Status::Unknown => "unknown",
            Status::NeedsAdmin => "needs_admin",
            Status::NotApplicable => "not_applicable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub rule: String,
    pub check: String,
    pub status: Status,
    pub severity: Severity,
    pub exposure: Exposure,
    pub category: Category,
    pub title: TextWrap,
    pub op: Op,
    pub expected: Value,
    pub value: Value,
    pub raw: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub unexpected: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<Risk>,
    pub rationale: TextWrap,
    pub remediation: Remediation,
    #[serde(default)]
    pub references: Vec<String>,
}

fn norm(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(s.trim().to_ascii_lowercase()),
        Value::Number(n) => n
            .as_f64()
            .map(|f| serde_json::json!(f))
            .unwrap_or(v.clone()),
        Value::Bool(_) => v.clone(),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        x => x.clone(),
    }
}

fn same(a: &Value, b: &Value) -> bool {
    norm(a) == norm(b)
}

fn list_items(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                Value::Object(o) if o.contains_key("port") => format!(
                    "{}:{}",
                    o.get("address").and_then(Value::as_str).unwrap_or(""),
                    o["port"]
                ),
                Value::Object(o) if o.contains_key("name") => {
                    o["name"].as_str().unwrap_or("").to_string()
                }
                other => other.to_string(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub fn compare(op: Op, value: &Value, expected: &Value, now: i64) -> Option<(bool, Vec<String>)> {
    let num = |v: &Value| v.as_f64();
    Some(match op {
        Op::Info => return None,
        Op::Eq => (same(value, expected), vec![]),
        Op::Ne => (!same(value, expected), vec![]),
        Op::In => (expected.as_array()?.iter().any(|e| same(value, e)), vec![]),
        Op::NotIn => (!expected.as_array()?.iter().any(|e| same(value, e)), vec![]),
        Op::Gte => (num(value)? >= num(expected)?, vec![]),
        Op::Lte => (num(value)? <= num(expected)?, vec![]),
        Op::Range => {
            let a = expected.as_array()?;
            let v = num(value)?;
            (v >= num(&a[0])? && v <= num(&a[1])?, vec![])
        }
        Op::SubsetOf => {
            let allowed: Vec<Value> = expected.as_array()?.iter().map(norm).collect();
            let extra: Vec<String> = list_items(value)
                .into_iter()
                .filter(|x| !allowed.contains(&norm(&Value::String(x.clone()))))
                .collect();
            (extra.is_empty(), extra)
        }
        Op::Empty => {
            let items = list_items(value);
            (value.as_array()?.is_empty(), items)
        }
        Op::MaxCount => {
            let n = value
                .as_array()
                .map(|a| a.len() as f64)
                .or_else(|| num(value))?;
            (n <= num(expected)?, list_items(value))
        }
        Op::MaxAgeDays => {
            let t = value.as_i64()?;
            let age = (now - t) as f64 / 86_400_000.0;
            (age <= num(expected)?, vec![])
        }
        Op::ModeMax => {
            let v = u32::from_str_radix(value.as_str()?, 8).ok()?;
            let max = u32::from_str_radix(expected.as_str()?, 8).ok()?;
            (v & !max & 0o7777 == 0, vec![])
        }
    })
}

pub fn evaluate(b: &Baseline, obs: &[Observation], now: i64) -> Vec<Finding> {
    let by_id: BTreeMap<&str, &Observation> = obs.iter().map(|o| (o.id.as_str(), o)).collect();
    let listeners = obs.iter().find(|o| {
        (o.id == "linux.net.listeners" || o.id == "windows.net.listeners")
            && o.state == ObsState::Ok
    });
    let mut out = Vec::new();
    for r in b.rules.iter().filter(|r| r.enabled) {
        let Some(o) = by_id.get(r.check.as_str()) else {
            continue;
        };
        let cat = catalog(&r.check);
        let title = if r.title.is_empty() {
            TextWrap(Text {
                en: cat
                    .map(|c| c.en.to_string())
                    .unwrap_or_else(|| r.check.clone()),
                de: cat.map(|c| c.de.to_string()),
            })
        } else {
            r.title.clone()
        };
        let (status, unexpected, reason, code) = match o.state {
            ObsState::NeedsAdmin => (
                Status::NeedsAdmin,
                vec![],
                o.reason.clone(),
                o.reason_code.clone(),
            ),
            ObsState::Unknown => (
                Status::Unknown,
                vec![],
                o.reason.clone(),
                o.reason_code.clone(),
            ),
            ObsState::NotApplicable => (
                Status::NotApplicable,
                vec![],
                o.reason.clone(),
                o.reason_code.clone(),
            ),
            ObsState::Ok => match compare(r.op, &o.value, &r.expected, now) {
                None if r.op == Op::Info => (Status::Info, vec![], None, None),
                None => (
                    Status::Unknown,
                    vec![],
                    Some(format!(
                        "The value read cannot be compared with operator {:?}",
                        r.op
                    )),
                    Some("type_mismatch".into()),
                ),
                Some((true, extra)) => (
                    Status::Pass,
                    if r.op == Op::MaxCount { extra } else { vec![] },
                    None,
                    None,
                ),
                Some((false, extra)) => (Status::Fail, extra, None, None),
            },
        };
        let risk = (status == Status::Fail)
            .then(|| risk::score(r.severity, r.exposure, r.port, listeners));
        out.push(Finding {
            rule: r.id.clone(),
            check: r.check.clone(),
            status,
            severity: r.severity,
            exposure: r.exposure,
            category: cat.map(|c| c.category).unwrap_or(Category::System),
            title,
            op: r.op,
            expected: r.expected.clone(),
            value: o.value.clone(),
            raw: o.raw.clone(),
            source: o.source.clone(),
            reason,
            reason_code: code,
            note: o.note.clone(),
            unexpected,
            risk,
            rationale: r.rationale.clone(),
            remediation: r.remediation.clone(),
            references: r.references.clone(),
        });
    }
    risk::sort(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn builtin_is_valid_and_complete() {
        let b = builtin();
        assert!(
            validate(&b).unwrap().is_empty(),
            "unknown checks: {:?}",
            validate(&b).unwrap()
        );
        for r in &b.rules {
            assert!(
                !r.rationale.0.en.is_empty() && r.rationale.0.de.is_some(),
                "{} rationale",
                r.id
            );
            if r.op != Op::Info {
                assert!(
                    !r.remediation.text.0.en.is_empty() && r.remediation.text.0.de.is_some(),
                    "{} remediation",
                    r.id
                );
                assert!(
                    !r.remediation.risk.0.en.is_empty() && r.remediation.risk.0.de.is_some(),
                    "{} risk",
                    r.id
                );
            }
        }
        for c in crate::obs::CATALOG {
            assert!(
                b.rules.iter().any(|r| r.check == c.id),
                "no rule for {}",
                c.id
            );
        }
    }
    #[test]
    fn operators() {
        assert_eq!(
            compare(Op::Eq, &json!("No"), &json!("no"), 0),
            Some((true, vec![]))
        );
        assert_eq!(
            compare(Op::Eq, &json!(1), &json!(1.0), 0),
            Some((true, vec![]))
        );
        assert_eq!(
            compare(
                Op::In,
                &json!("yes"),
                &json!(["no", "prohibit-password"]),
                0
            ),
            Some((false, vec![]))
        );
        assert_eq!(compare(Op::Gte, &json!("x"), &json!(1), 0), None);
        assert_eq!(
            compare(Op::Range, &json!(5), &json!([1, 10]), 0),
            Some((true, vec![]))
        );
        assert_eq!(
            compare(Op::Range, &json!(0), &json!([1, 10]), 0),
            Some((false, vec![]))
        );
        assert_eq!(
            compare(Op::SubsetOf, &json!(["root", "toor"]), &json!(["root"]), 0),
            Some((false, vec!["toor".into()]))
        );
        assert_eq!(
            compare(Op::Empty, &json!([]), &Value::Null, 0),
            Some((true, vec![]))
        );
        assert_eq!(
            compare(Op::MaxAgeDays, &json!(0), &json!(7), 8 * 86_400_000),
            Some((false, vec![]))
        );
        assert_eq!(
            compare(Op::MaxAgeDays, &json!(0), &json!(7), 6 * 86_400_000),
            Some((true, vec![]))
        );
        assert_eq!(
            compare(Op::ModeMax, &json!("0640"), &json!("0640"), 0),
            Some((true, vec![]))
        );
        assert_eq!(
            compare(Op::ModeMax, &json!("0604"), &json!("0640"), 0),
            Some((false, vec![]))
        );
        assert_eq!(
            compare(Op::ModeMax, &json!("0400"), &json!("0640"), 0),
            Some((true, vec![]))
        );
        assert_eq!(compare(Op::Info, &json!(1), &Value::Null, 0), None);
    }
}
