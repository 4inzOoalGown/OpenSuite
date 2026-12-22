use crate::audit::Run;
use crate::baseline::{Severity, Status, TextWrap};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub key: String,
    pub kind: String,
    pub title: TextWrap,
    pub severity: Severity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Status>,
    #[serde(default)]
    pub before_value: Value,
    #[serde(default)]
    pub after_value: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Counts {
    pub new: usize,
    pub fixed: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub a: String,
    pub b: String,
    pub a_started: i64,
    pub b_started: i64,
    pub baseline_differs: bool,
    pub host_differs: bool,
    pub score_a: Option<u32>,
    pub score_b: Option<u32>,
    pub counts: Counts,
    pub changes: Vec<Change>,
}

fn bump(c: &mut Counts, kind: &str) {
    match kind {
        "new" => c.new += 1,
        "fixed" => c.fixed += 1,
        "changed" => c.changed += 1,
        "added" => c.added += 1,
        "removed" => c.removed += 1,
        _ => c.unchanged += 1,
    }
}

pub fn compare(a: &Run, b: &Run) -> Comparison {
    let mut changes = Vec::new();
    let mut counts = Counts::default();
    let fa: BTreeMap<&str, _> = a.findings.iter().map(|f| (f.rule.as_str(), f)).collect();
    let fb: BTreeMap<&str, _> = b.findings.iter().map(|f| (f.rule.as_str(), f)).collect();
    let keys: std::collections::BTreeSet<&str> = fa.keys().chain(fb.keys()).copied().collect();
    for k in keys {
        let (x, y) = (fa.get(k), fb.get(k));
        let kind = match (x, y) {
            (Some(x), Some(y)) => {
                let xf = x.status == Status::Fail;
                let yf = y.status == Status::Fail;
                if xf && !yf {
                    if y.status == Status::Pass {
                        "fixed"
                    } else {
                        "changed"
                    }
                } else if !xf && yf {
                    "new"
                } else if x.status != y.status || x.value != y.value {
                    "changed"
                } else {
                    "unchanged"
                }
            }
            (None, Some(y)) => {
                if y.status == Status::Fail {
                    "new"
                } else {
                    "added"
                }
            }
            (Some(_), None) => "removed",
            (None, None) => continue,
        };
        bump(&mut counts, kind);
        if kind == "unchanged" {
            continue;
        }
        let f = y.or(x).unwrap();
        changes.push(Change {
            key: k.to_string(),
            kind: kind.into(),
            title: f.title.clone(),
            severity: f.severity,
            before: x.map(|v| v.status),
            after: y.map(|v| v.status),
            before_value: x.map(|v| v.value.clone()).unwrap_or(Value::Null),
            after_value: y.map(|v| v.value.clone()).unwrap_or(Value::Null),
        });
    }
    let dk = |d: &crate::deps::DepFinding| {
        format!("{}|{}|{}|{}", d.lockfile, d.package, d.version, d.advisory)
    };
    let da: BTreeMap<String, _> = a.dependencies.findings.iter().map(|d| (dk(d), d)).collect();
    let db: BTreeMap<String, _> = b.dependencies.findings.iter().map(|d| (dk(d), d)).collect();
    for (k, d) in &db {
        if !da.contains_key(k) {
            counts.new += 1;
            changes.push(dep_change(k, d, "new"));
        } else {
            counts.unchanged += 1;
        }
    }
    for (k, d) in &da {
        if !db.contains_key(k) {
            counts.fixed += 1;
            changes.push(dep_change(k, d, "fixed"));
        }
    }
    let order = |k: &str| match k {
        "new" => 0,
        "fixed" => 1,
        "changed" => 2,
        "added" => 3,
        _ => 4,
    };
    changes.sort_by(|x, y| {
        order(&x.kind)
            .cmp(&order(&y.kind))
            .then(y.severity.cmp(&x.severity))
            .then(x.key.cmp(&y.key))
    });
    Comparison {
        a: a.id.clone(),
        b: b.id.clone(),
        a_started: a.started,
        b_started: b.started,
        baseline_differs: a.baseline.id != b.baseline.id,
        host_differs: a.host.name != b.host.name,
        score_a: a.summary.score,
        score_b: b.summary.score,
        counts,
        changes,
    }
}

fn dep_change(k: &str, d: &crate::deps::DepFinding, kind: &str) -> Change {
    Change {
        key: format!("dep:{k}"),
        kind: kind.into(),
        title: TextWrap(crate::baseline::Text {
            en: format!("{} {} {}: {}", d.package, d.version, d.advisory, d.summary),
            de: None,
        }),
        severity: d.severity,
        before: None,
        after: None,
        before_value: Value::Null,
        after_value: Value::Null,
    }
}
