pub mod advisories;
pub mod cvss;
pub mod lockfiles;
pub mod versions;

use crate::baseline::Severity;
use crate::risk::{self, Risk};
use advisories::{Index, Verdict};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    ".hg",
    ".svn",
    ".venv",
    "venv",
    "__pycache__",
    ".tox",
    ".cargo",
    ".npm",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LockScan {
    pub path: String,
    pub kind: String,
    pub packages: usize,
    #[serde(default)]
    pub skipped: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProjectScan {
    pub path: String,
    pub lockfiles: Vec<LockScan>,
    #[serde(default)]
    pub unsupported: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepFinding {
    pub project: String,
    pub lockfile: String,
    pub ecosystem: String,
    pub package: String,
    pub version: String,
    pub advisory: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub summary: String,
    pub severity: Severity,
    pub advisory_severity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vector: Option<String>,
    pub severity_source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub informational: Option<String>,
    pub fixed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub advisory_file: String,
    pub risk: Risk,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DbInfo {
    pub source: String,
    pub imported_at: i64,
    pub advisories: usize,
    pub by_ecosystem: std::collections::BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DepReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db: Option<DbInfo>,
    pub projects: Vec<ProjectScan>,
    pub packages: usize,
    pub findings: Vec<DepFinding>,
    pub undetermined: Vec<String>,
    pub ms: u64,
}

pub fn find_lockfiles(root: &Path) -> (Vec<PathBuf>, Vec<String>, bool) {
    let mut found = Vec::new();
    let mut unsupported = Vec::new();
    let mut visited = 0usize;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            visited += 1;
            if visited > 50_000 {
                return (found, unsupported, true);
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 6 && !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push((e.path(), depth + 1));
                }
            } else if ft.is_file() {
                if lockfiles::SUPPORTED.contains(&name.as_str())
                    || (name.starts_with("requirements") && name.ends_with(".txt"))
                {
                    found.push(e.path());
                } else if lockfiles::UNSUPPORTED.contains(&name.as_str()) {
                    unsupported.push(e.path().display().to_string());
                }
            }
        }
    }
    found.sort();
    (found, unsupported, false)
}

fn map_severity(s: &str) -> Severity {
    match s {
        "critical" => Severity::Critical,
        "high" => Severity::High,
        "medium" | "unknown" => Severity::Medium,
        "low" => Severity::Low,
        _ => Severity::Info,
    }
}

pub fn scan(projects: &[String], db: Option<&Index>) -> DepReport {
    let t = std::time::Instant::now();
    let mut rep = DepReport {
        db: db.map(|d| DbInfo {
            source: d.source.clone(),
            imported_at: d.imported_at,
            advisories: d.advisories.len(),
            by_ecosystem: d.by_ecosystem.clone(),
        }),
        ..Default::default()
    };
    for p in projects {
        let root = Path::new(p);
        let mut ps = ProjectScan {
            path: p.clone(),
            ..Default::default()
        };
        if !root.is_dir() {
            ps.error = Some("folder not found".into());
            rep.projects.push(ps);
            continue;
        }
        let (files, unsupported, truncated) = find_lockfiles(root);
        ps.unsupported = unsupported;
        ps.truncated = truncated;
        for f in files {
            let name = f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut ls = LockScan {
                path: f.display().to_string(),
                kind: name.clone(),
                ..Default::default()
            };
            let text = match std::fs::metadata(&f) {
                Ok(m) if m.len() > 64 * 1024 * 1024 => Err("larger than 64 MiB".to_string()),
                _ => std::fs::read_to_string(&f).map_err(|e| e.to_string()),
            };
            match text.and_then(|t| lockfiles::parse(&name, &t)) {
                Ok(parsed) => {
                    ls.packages = parsed.deps.len();
                    ls.skipped = parsed.skipped;
                    rep.packages += parsed.deps.len();
                    if let Some(db) = db {
                        for d in &parsed.deps {
                            for a in &db.advisories {
                                for af in a
                                    .affected
                                    .iter()
                                    .filter(|x| advisories::same_package(&d.ecosystem, x, &d.name))
                                {
                                    match advisories::affects(af, &d.version) {
                                        Verdict::Affected => {
                                            let sev = map_severity(&a.severity);
                                            rep.findings.push(DepFinding {
                                                project: p.clone(),
                                                lockfile: ls.path.clone(),
                                                ecosystem: d.ecosystem.clone(),
                                                package: d.name.clone(),
                                                version: d.version.clone(),
                                                advisory: a.id.clone(),
                                                aliases: a.aliases.clone(),
                                                summary: a.summary.clone(),
                                                severity: sev,
                                                advisory_severity: a.severity.clone(),
                                                score: a.score,
                                                vector: a.vector.clone(),
                                                severity_source: a.severity_source.clone(),
                                                informational: a.informational.clone(),
                                                fixed: advisories::fixed_versions(af),
                                                url: a.url.clone(),
                                                advisory_file: a.file.clone(),
                                                risk: risk::dependency_like(
                                                    sev,
                                                    1.0,
                                                    "dependency",
                                                    None,
                                                ),
                                            });
                                        }
                                        Verdict::Undetermined(why) => {
                                            rep.undetermined.push(format!(
                                                "{} {} {} / {}: {why}",
                                                d.ecosystem, d.name, d.version, a.id
                                            ))
                                        }
                                        Verdict::NotAffected => {}
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => ls.error = Some(e),
            }
            ps.lockfiles.push(ls);
        }
        rep.projects.push(ps);
    }
    rep.findings.sort_by(|a, b| {
        b.risk
            .score
            .partial_cmp(&a.risk.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.package.cmp(&b.package))
            .then(a.advisory.cmp(&b.advisory))
    });
    rep.findings.dedup_by(|a, b| {
        a.lockfile == b.lockfile
            && a.package == b.package
            && a.version == b.version
            && a.advisory == b.advisory
    });
    rep.ms = t.elapsed().as_millis() as u64;
    rep
}
