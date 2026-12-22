use crate::baseline::{self, Baseline, Finding, Rule};
use crate::checks::{self, GroupTiming, SoftwareItem};
use crate::deps::{self, advisories::Index, DepReport};
use crate::obs::{ObsState, Observation};
use crate::probe::Probe;
use crate::risk::{self, Summary};
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "openaudit-run";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostInfo {
    pub name: String,
    pub os: String,
    pub os_name: String,
    pub admin: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixture: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BaselineRef {
    pub id: String,
    pub name: String,
    pub rules: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub started: i64,
    pub finished: i64,
    pub evaluated_at: i64,
    pub duration_ms: u64,
    pub tool_version: String,
    pub host: HostInfo,
    pub baseline: BaselineRef,
    pub summary: Summary,
    pub findings: Vec<Finding>,
    pub observations: Vec<Observation>,
    pub software: Vec<SoftwareItem>,
    pub dependencies: DepReport,
    pub timings: Vec<GroupTiming>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSummary {
    pub id: String,
    pub started: i64,
    pub duration_ms: u64,
    pub host: HostInfo,
    pub baseline: BaselineRef,
    pub summary: Summary,
    pub dependency_findings: usize,
    pub software: usize,
}

impl Run {
    pub fn summary_view(&self) -> RunSummary {
        RunSummary {
            id: self.id.clone(),
            started: self.started,
            duration_ms: self.duration_ms,
            host: self.host.clone(),
            baseline: self.baseline.clone(),
            summary: self.summary.clone(),
            dependency_findings: self.dependencies.findings.len(),
            software: self.software.len(),
        }
    }
}

pub fn os_name(obs: &[Observation]) -> String {
    obs.iter()
        .find(|o| {
            (o.id == "linux.os.release" || o.id == "windows.os.version") && o.state == ObsState::Ok
        })
        .and_then(|o| o.value["name"].as_str().map(String::from))
        .unwrap_or_else(|| "unknown".into())
}

pub fn evaluate(run: &Run, b: &Baseline) -> (Vec<Finding>, Summary) {
    let f = baseline::evaluate(b, &run.observations, run.evaluated_at);
    let s = risk::summarize(&f);
    (f, s)
}

pub fn run(
    probe: &dyn Probe,
    b: &Baseline,
    projects: &[String],
    db: Option<&Index>,
    progress: &dyn Fn(&str),
) -> Run {
    let t = std::time::Instant::now();
    let started = crate::now_ms();
    let c = checks::collect(probe, progress);
    progress("dependencies");
    let deps = deps::scan(projects, db);
    let finished = crate::now_ms();
    let evaluated_at = probe.clock().unwrap_or(finished);
    let findings = baseline::evaluate(b, &c.observations, evaluated_at);
    let summary = risk::summarize(&findings);
    let mut timings = c.timings;
    timings.push(GroupTiming {
        group: "dependencies".into(),
        ms: deps.ms,
    });
    Run {
        format: FORMAT.into(),
        version: 1,
        id: crate::stamp(started),
        started,
        finished,
        evaluated_at,
        duration_ms: t.elapsed().as_millis() as u64,
        tool_version: crate::VERSION.into(),
        host: HostInfo {
            name: probe.hostname(),
            os: format!("{:?}", probe.os()).to_lowercase(),
            os_name: os_name(&c.observations),
            admin: probe.is_admin(),
            fixture: probe.fixture().map(|p| p.display().to_string()),
        },
        baseline: BaselineRef {
            id: b.id.clone(),
            name: b.name.clone(),
            rules: b.rules.iter().filter(|r| r.enabled).count(),
        },
        summary,
        findings,
        observations: c.observations,
        software: c.software,
        dependencies: deps,
        timings,
    }
}

pub fn recheck(probe: &dyn Probe, run: &Run, rule: &str) -> crate::Result<Finding> {
    let old = run
        .findings
        .iter()
        .find(|f| f.rule == rule)
        .ok_or_else(|| crate::Error::not_found("rule", rule))?;
    if run.host.name != probe.hostname() || run.host.fixture.is_some() != probe.fixture().is_some()
    {
        return Err(crate::Error::new(
            "other_host",
            "the stored run is from another computer",
        ));
    }
    let mut obs = checks::collect_for(probe, &old.check);
    if obs.is_empty() {
        obs.push(Observation::unknown(
            &old.check,
            "no_data",
            "The check returned no result",
            old.source.clone(),
        ));
    }
    let b = Baseline {
        format: baseline::FORMAT.into(),
        version: 1,
        id: String::new(),
        name: String::new(),
        description: Default::default(),
        builtin: false,
        updated: 0,
        rules: vec![Rule {
            id: old.rule.clone(),
            check: old.check.clone(),
            enabled: true,
            op: old.op,
            expected: old.expected.clone(),
            severity: old.severity,
            exposure: old.exposure,
            port: None,
            title: old.title.clone(),
            rationale: old.rationale.clone(),
            remediation: old.remediation.clone(),
            references: old.references.clone(),
        }],
    };
    let now = probe.clock().unwrap_or_else(crate::now_ms);
    let mut f = baseline::evaluate(&b, &obs, now)
        .into_iter()
        .next()
        .ok_or_else(|| crate::Error::not_found("rule", rule))?;
    if f.risk.is_some() && old.risk.is_some() {
        f.risk = old.risk.clone();
    }
    Ok(f)
}
