use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextMatch {
    Exact,
    Normalised,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Answer {
    Single {
        choices: Vec<String>,
        correct: usize,
    },
    Multiple {
        choices: Vec<String>,
        correct: Vec<usize>,
    },
    TrueFalse {
        correct: bool,
    },
    Numeric {
        value: f64,
        tolerance: f64,
        unit: String,
    },
    Text {
        accepted: Vec<String>,
        #[serde(rename = "match")]
        mode: TextMatch,
    },
}

impl Answer {
    pub fn kind(&self) -> &'static str {
        match self {
            Answer::Single { .. } => "single",
            Answer::Multiple { .. } => "multiple",
            Answer::TrueFalse { .. } => "true_false",
            Answer::Numeric { .. } => "numeric",
            Answer::Text { .. } => "text",
        }
    }

    pub fn public(&self) -> Value {
        match self {
            Answer::Single { choices, .. } | Answer::Multiple { choices, .. } => {
                serde_json::json!({ "type": self.kind(), "choices": choices })
            }
            Answer::Numeric { unit, .. } => serde_json::json!({ "type": "numeric", "unit": unit }),
            _ => serde_json::json!({ "type": self.kind() }),
        }
    }

    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        match self {
            Answer::Single { choices, correct } => {
                check_choices(choices, &mut e);
                if *correct >= choices.len() {
                    e.push(format!("correct choice {} does not exist", correct + 1));
                }
            }
            Answer::Multiple { choices, correct } => {
                check_choices(choices, &mut e);
                if correct.is_empty() {
                    e.push("at least one choice must be correct".into());
                }
                let mut seen = std::collections::BTreeSet::new();
                for c in correct {
                    if *c >= choices.len() {
                        e.push(format!("correct choice {} does not exist", c + 1));
                    }
                    if !seen.insert(*c) {
                        e.push(format!("correct choice {} is listed twice", c + 1));
                    }
                }
            }
            Answer::TrueFalse { .. } => {}
            Answer::Numeric {
                value, tolerance, ..
            } => {
                if !value.is_finite() {
                    e.push("the numeric answer is not a number".into());
                }
                if !tolerance.is_finite() || *tolerance < 0.0 {
                    e.push("the tolerance must be 0 or more".into());
                }
            }
            Answer::Text { accepted, .. } => {
                if accepted.iter().all(|a| a.trim().is_empty()) {
                    e.push("at least one accepted answer is needed".into());
                }
            }
        }
        e
    }

    pub fn check(&self, response: &Value) -> Result<bool, String> {
        if response.is_null() {
            return Ok(false);
        }
        match self {
            Answer::Single { correct, .. } => {
                let r = response.as_u64().ok_or("expected the number of a choice")?;
                Ok(r as usize == *correct)
            }
            Answer::Multiple { correct, .. } => {
                let arr = response.as_array().ok_or("expected a list of choices")?;
                let mut got: Vec<usize> = arr
                    .iter()
                    .map(|v| v.as_u64().map(|n| n as usize))
                    .collect::<Option<_>>()
                    .ok_or("expected a list of choice numbers")?;
                got.sort_unstable();
                got.dedup();
                let mut want = correct.clone();
                want.sort_unstable();
                Ok(got == want)
            }
            Answer::TrueFalse { correct } => {
                Ok(response.as_bool().ok_or("expected true or false")? == *correct)
            }
            Answer::Numeric {
                value,
                tolerance,
                unit,
            } => {
                let s = match response {
                    Value::Number(n) => n.to_string(),
                    Value::String(s) => s.clone(),
                    _ => return Err("expected a number".into()),
                };
                if s.trim().is_empty() {
                    return Ok(false);
                }
                let Some(x) = parse_number(&s, unit) else {
                    return Ok(false);
                };
                Ok((x - value).abs() <= tolerance + 1e-9 * value.abs().max(1.0))
            }
            Answer::Text { accepted, mode } => {
                let s = response.as_str().ok_or("expected text")?;
                Ok(accepted.iter().any(|a| match mode {
                    TextMatch::Exact => a.trim() == s.trim(),
                    TextMatch::Normalised => {
                        normalise(a) == normalise(s) && !normalise(s).is_empty()
                    }
                }))
            }
        }
    }

    pub fn share(&self, response: &Value) -> Result<f64, String> {
        if self.check(response)? {
            return Ok(1.0);
        }
        let (Answer::Multiple { correct, .. }, Some(ticks)) = (self, response.as_array()) else {
            return Ok(0.0);
        };
        let ticks: std::collections::BTreeSet<usize> = ticks
            .iter()
            .filter_map(|v| v.as_u64().map(|n| n as usize))
            .collect();
        let right = ticks.iter().filter(|i| correct.contains(i)).count() as f64;
        let wrong = ticks.len() as f64 - right;
        Ok(((right - wrong) / correct.len() as f64).max(0.0))
    }

    pub fn choices(&self) -> Option<&[String]> {
        match self {
            Answer::Single { choices, .. } | Answer::Multiple { choices, .. } => Some(choices),
            _ => None,
        }
    }

    pub fn correct_choices(&self) -> Option<Vec<usize>> {
        match self {
            Answer::Single { correct, .. } => Some(vec![*correct]),
            Answer::Multiple { correct, .. } => Some(correct.clone()),
            _ => None,
        }
    }

    pub fn display(&self) -> String {
        match self {
            Answer::Single { choices, correct } => {
                choices.get(*correct).cloned().unwrap_or_default()
            }
            Answer::Multiple { choices, correct } => correct
                .iter()
                .filter_map(|c| choices.get(*c).cloned())
                .collect::<Vec<_>>()
                .join("; "),
            Answer::TrueFalse { correct } => (if *correct { "true" } else { "false" }).into(),
            Answer::Numeric {
                value,
                tolerance,
                unit,
            } => {
                let u = if unit.is_empty() {
                    String::new()
                } else {
                    format!(" {unit}")
                };
                if *tolerance > 0.0 {
                    format!(
                        "{}{u} ± {}{u}",
                        crate::grade::trim(*value),
                        crate::grade::trim(*tolerance)
                    )
                } else {
                    format!("{}{u}", crate::grade::trim(*value))
                }
            }
            Answer::Text { accepted, .. } => accepted.join(" / "),
        }
    }
}

fn check_choices(choices: &[String], e: &mut Vec<String>) {
    if choices.len() < 2 {
        e.push("at least 2 choices are needed".into());
    }
    if choices.len() > 10 {
        e.push("at most 10 choices are allowed".into());
    }
    if choices.iter().any(|c| c.trim().is_empty()) {
        e.push("a choice is empty".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for c in choices {
        if !seen.insert(c.trim()) && !c.trim().is_empty() {
            e.push(format!("choice \"{}\" appears twice", c.trim()));
        }
    }
}

pub fn parse_number(input: &str, unit: &str) -> Option<f64> {
    let mut s: String = input.trim().to_string();
    let u = unit.trim();
    if !u.is_empty() {
        if let Some(rest) = s.strip_suffix(u) {
            s = rest.trim_end().to_string();
        }
    }
    let s: String = s
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | ' ' | '\u{a0}' | '\u{202f}'))
        .collect();
    let s = if s.contains(',') && !s.contains('.') {
        s.replace(',', ".")
    } else {
        s
    };
    if s.is_empty()
        || !s
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
    {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn normalise(s: &str) -> String {
    let folded: String = s
        .nfkd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .flat_map(|c| c.to_lowercase())
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Origin {
    User,
    Imported { source: String },
    Ai { model: String, date: String },
}

impl Origin {
    pub fn kind(&self) -> &'static str {
        match self {
            Origin::User => "user",
            Origin::Imported { .. } => "imported",
            Origin::Ai { .. } => "ai",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub id: i64,
    pub topic_id: i64,
    pub subject: String,
    pub topic: String,
    pub prompt: String,
    pub answer: Answer,
    pub explanation: String,
    pub source: String,
    pub points: f64,
    pub origin: Origin,
    pub created: i64,
    pub updated: i64,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub reference: Option<SourceRef>,
    #[serde(default)]
    pub keep_order: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceRef {
    pub title: String,
    pub sha256: String,
    pub page: i64,
    #[serde(default)]
    pub excerpt: String,
}

impl Question {
    pub fn public(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "topic_id": self.topic_id,
            "subject": self.subject,
            "topic": self.topic,
            "prompt": self.prompt,
            "answer": self.answer.public(),
            "points": self.points,
            "origin": self.origin,
            "images": self.images,
        })
    }
}

pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| s[r].parse::<u32>().ok();
    match (num(0..4), num(5..7), num(8..10)) {
        (Some(y), Some(m), Some(d)) => {
            let days = match m {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
                2 => 28,
                _ => return false,
            };
            (1900..=9999).contains(&y) && d >= 1 && d <= days
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_in_swiss_and_english_formats() {
        assert_eq!(parse_number("1'234.5", ""), Some(1234.5));
        assert_eq!(parse_number("1’234.5", ""), Some(1234.5));
        assert_eq!(parse_number("2,5", ""), Some(2.5));
        assert_eq!(parse_number("12 V", "V"), Some(12.0));
        assert_eq!(parse_number("12 mA", "V"), None);
        assert_eq!(parse_number("abc", ""), None);
    }

    #[test]
    fn numeric_tolerance() {
        let a = Answer::Numeric {
            value: 2.0,
            tolerance: 0.05,
            unit: "A".into(),
        };
        assert!(a.check(&json!("2.05")).unwrap());
        assert!(a.check(&json!("1.95 A")).unwrap());
        assert!(!a.check(&json!("2.06")).unwrap());
        assert!(!a.check(&json!("")).unwrap());
        let exact = Answer::Numeric {
            value: 0.3,
            tolerance: 0.0,
            unit: String::new(),
        };
        assert!(exact.check(&json!("0.3")).unwrap());
        assert!(exact.check(&json!(0.1 + 0.2)).unwrap());
    }

    #[test]
    fn text_matching() {
        let n = Answer::Text {
            accepted: vec!["Zürich".into()],
            mode: TextMatch::Normalised,
        };
        assert!(n.check(&json!("  zurich ")).unwrap());
        assert!(n.check(&json!("ZÜRICH.")).unwrap());
        assert!(!n.check(&json!("Zug")).unwrap());
        let e = Answer::Text {
            accepted: vec!["Zürich".into()],
            mode: TextMatch::Exact,
        };
        assert!(e.check(&json!(" Zürich")).unwrap());
        assert!(!e.check(&json!("zürich")).unwrap());
        assert!(!e.check(&json!("Zurich")).unwrap());
    }

    #[test]
    fn choices() {
        let m = Answer::Multiple {
            choices: vec!["a".into(), "b".into(), "c".into()],
            correct: vec![0, 2],
        };
        assert!(m.check(&json!([2, 0])).unwrap());
        assert!(!m.check(&json!([0])).unwrap());
        assert!(!m.check(&json!([0, 1, 2])).unwrap());
        assert!(!m.check(&Value::Null).unwrap());
        let s = Answer::Single {
            choices: vec!["a".into(), "b".into()],
            correct: 1,
        };
        assert!(s.check(&json!(1)).unwrap());
        assert!(s.check(&json!("x")).is_err());
        assert_eq!(
            s.public(),
            json!({ "type": "single", "choices": ["a", "b"] })
        );
    }

    #[test]
    fn partial_share() {
        let m = Answer::Multiple {
            choices: ["a", "b", "c", "d", "e"].map(String::from).to_vec(),
            correct: vec![0, 2, 4],
        };
        let share = |v: Value| m.share(&v).unwrap();
        assert_eq!(share(json!([4, 2, 0])), 1.0);
        assert_eq!(share(json!([0, 2])), 2.0 / 3.0);
        assert_eq!(share(json!([0, 2, 1])), 1.0 / 3.0);
        assert_eq!(share(json!([0, 0, 2])), 2.0 / 3.0);
        assert_eq!(share(json!([0, 2, 4, 1])), 2.0 / 3.0);
        assert_eq!(share(json!([0, 1])), 0.0);
        assert_eq!(share(json!([0, 1, 3])), 0.0);
        assert_eq!(share(json!([0, 1, 2, 3, 4])), 1.0 / 3.0);
        assert_eq!(share(json!([0, 2, 9])), 1.0 / 3.0);
        assert_eq!(share(json!([])), 0.0);
        assert_eq!(share(Value::Null), 0.0);
        assert!(m.share(&json!("x")).is_err());
        let s = Answer::Single {
            choices: vec!["a".into(), "b".into()],
            correct: 1,
        };
        assert_eq!(s.share(&json!(1)).unwrap(), 1.0);
        assert_eq!(s.share(&json!(0)).unwrap(), 0.0);
    }

    #[test]
    fn dates() {
        assert!(valid_date("2024-02-29"));
        assert!(!valid_date("2023-02-29"));
        assert!(!valid_date("2026-13-01"));
        assert!(!valid_date("26-01-01"));
    }
}
