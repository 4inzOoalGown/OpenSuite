use crate::baseline::{Exposure, Finding, Severity, Status};
use crate::obs::Observation;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Risk {
    pub score: f64,
    pub weight: u32,
    pub factor: f64,
    pub basis: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub band: String,
}

pub fn weight(s: Severity) -> u32 {
    match s {
        Severity::Critical => 10,
        Severity::High => 7,
        Severity::Medium => 4,
        Severity::Low => 2,
        Severity::Info => 0,
    }
}

pub fn band(score: f64) -> &'static str {
    if score >= 10.0 {
        "urgent"
    } else if score >= 6.0 {
        "high"
    } else if score >= 3.0 {
        "medium"
    } else if score > 0.0 {
        "low"
    } else {
        "none"
    }
}

pub fn score(
    sev: Severity,
    exp: Exposure,
    port: Option<u16>,
    listeners: Option<&Observation>,
) -> Risk {
    let (factor, basis, detail) = match (exp, port) {
        (Exposure::Network, Some(p)) => match listeners {
            Some(l) => {
                let hits: Vec<String> = l
                    .value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|x| x["port"].as_u64() == Some(p as u64))
                    .map(|x| format!("{}:{}", x["address"].as_str().unwrap_or(""), p))
                    .collect();
                if hits.is_empty() {
                    (0.8, "network_not_listening", Some(format!("port {p}")))
                } else {
                    (1.5, "network_listening", Some(hits.join(", ")))
                }
            }
            None => (1.2, "network_unknown", Some(format!("port {p}"))),
        },
        (Exposure::Network, None) => (1.5, "network", None),
        (Exposure::Local, _) => (1.0, "local", None),
        (Exposure::Physical, _) => (0.7, "physical", None),
    };
    dependency_like(sev, factor, basis, detail)
}

pub fn dependency_like(sev: Severity, factor: f64, basis: &str, detail: Option<String>) -> Risk {
    let w = weight(sev);
    let score = (w as f64 * factor * 10.0).round() / 10.0;
    Risk {
        score,
        weight: w,
        factor,
        basis: basis.into(),
        detail,
        band: band(score).into(),
    }
}

pub fn sort(f: &mut [Finding]) {
    let rank = |s: Status| match s {
        Status::Fail => 0,
        Status::NeedsAdmin => 1,
        Status::Unknown => 2,
        Status::Info => 3,
        Status::Pass => 4,
        Status::NotApplicable => 5,
    };
    f.sort_by(|a, b| {
        let sa = a.risk.as_ref().map(|r| r.score).unwrap_or(-1.0);
        let sb = b.risk.as_ref().map(|r| r.score).unwrap_or(-1.0);
        rank(a.status)
            .cmp(&rank(b.status))
            .then(sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal))
            .then(b.severity.cmp(&a.severity))
            .then(a.rule.cmp(&b.rule))
    });
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Summary {
    pub score: Option<u32>,
    pub coverage: Option<u32>,
    pub pass: usize,
    pub fail: usize,
    pub info: usize,
    pub unknown: usize,
    pub needs_admin: usize,
    pub not_applicable: usize,
    pub fail_by_severity: std::collections::BTreeMap<String, usize>,
    pub by_band: std::collections::BTreeMap<String, usize>,
}

pub fn summarize(f: &[Finding]) -> Summary {
    let mut s = Summary::default();
    let (mut ok_w, mut all_w) = (0u32, 0u32);
    for x in f {
        match x.status {
            Status::Pass => {
                s.pass += 1;
                ok_w += weight(x.severity);
                all_w += weight(x.severity);
            }
            Status::Fail => {
                s.fail += 1;
                all_w += weight(x.severity);
                *s.fail_by_severity
                    .entry(x.severity.as_str().into())
                    .or_default() += 1;
                if let Some(r) = &x.risk {
                    *s.by_band.entry(r.band.clone()).or_default() += 1;
                }
            }
            Status::Info => s.info += 1,
            Status::Unknown => s.unknown += 1,
            Status::NeedsAdmin => s.needs_admin += 1,
            Status::NotApplicable => s.not_applicable += 1,
        }
    }
    if all_w > 0 {
        s.score = Some(((ok_w as f64 / all_w as f64) * 100.0).round() as u32);
    }
    let checked = s.pass + s.fail;
    let tot = checked + s.unknown + s.needs_admin;
    if tot > 0 {
        s.coverage = Some(((checked as f64 / tot as f64) * 100.0).round() as u32);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exposure_factors() {
        let l = Observation::ok(
            "linux.net.listeners",
            json!([{ "address": "0.0.0.0", "port": 22 }]),
            "",
            "x",
        );
        let r = score(Severity::High, Exposure::Network, Some(22), Some(&l));
        assert_eq!(
            (r.score, r.basis.as_str(), r.band.as_str()),
            (10.5, "network_listening", "urgent")
        );
        assert_eq!(r.detail.as_deref(), Some("0.0.0.0:22"));
        let r = score(Severity::High, Exposure::Network, Some(3389), Some(&l));
        assert_eq!((r.score, r.basis.as_str()), (5.6, "network_not_listening"));
        assert_eq!(
            score(Severity::High, Exposure::Network, Some(22), None).score,
            8.4
        );
        assert_eq!(
            score(Severity::Medium, Exposure::Local, None, None).score,
            4.0
        );
        assert_eq!(
            score(Severity::Medium, Exposure::Physical, None, None).score,
            2.8
        );
        assert_eq!(
            score(Severity::Critical, Exposure::Network, None, None).band,
            "urgent"
        );
        assert_eq!(
            score(Severity::Info, Exposure::Network, None, None).band,
            "none"
        );
    }
}
