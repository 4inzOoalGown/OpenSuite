use super::cvss;
use super::lockfiles::pep503;
use super::versions::{self, Scheme};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::Path;

pub const FORMAT: &str = "openaudit-advisories";
const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_FILES: usize = 400_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub kind: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Range {
    pub kind: String,
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Affected {
    pub ecosystem: String,
    pub name: String,
    #[serde(default)]
    pub ranges: Vec<Range>,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patched: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unaffected: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Advisory {
    pub id: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    pub severity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vector: Option<String>,
    pub severity_source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub informational: Option<String>,
    pub affected: Vec<Affected>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Index {
    pub format: String,
    pub version: u32,
    pub source: String,
    pub imported_at: i64,
    pub files_read: usize,
    pub withdrawn: usize,
    pub problems: Vec<String>,
    pub problem_count: usize,
    pub by_ecosystem: BTreeMap<String, usize>,
    pub advisories: Vec<Advisory>,
}

fn severity_from(
    cvss_vec: Option<&str>,
    label: Option<&str>,
) -> (String, Option<f64>, Option<String>, String) {
    if let Some(v) = cvss_vec {
        if let Some(s) = cvss::base_score_v3(v) {
            return (
                cvss::severity_of(s).into(),
                Some(s),
                Some(v.into()),
                "cvss_v3".into(),
            );
        }
    }
    if let Some(l) = label {
        let s = match l.to_ascii_lowercase().as_str() {
            "critical" => "critical",
            "high" => "high",
            "moderate" | "medium" => "medium",
            "low" => "low",
            _ => "unknown",
        };
        if s != "unknown" {
            return (s.into(), None, cvss_vec.map(String::from), "label".into());
        }
    }
    (
        "unknown".into(),
        None,
        cvss_vec.map(String::from),
        "none".into(),
    )
}

pub fn from_osv(v: &Value, file: &str) -> std::result::Result<Option<Advisory>, String> {
    let id = v["id"].as_str().ok_or("OSV entry without id")?.to_string();
    if v["withdrawn"].is_string() {
        return Ok(None);
    }
    let mut affected = Vec::new();
    for a in v["affected"].as_array().into_iter().flatten() {
        let eco = a["package"]["ecosystem"]
            .as_str()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .to_string();
        let name = a["package"]["name"].as_str().unwrap_or("").to_string();
        if eco.is_empty() || name.is_empty() {
            continue;
        }
        let ranges = a["ranges"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| Range {
                kind: r["type"].as_str().unwrap_or("").to_string(),
                events: r["events"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| {
                        e.as_object()?.iter().next().and_then(|(k, v)| {
                            Some(Event {
                                kind: k.clone(),
                                version: v.as_str()?.to_string(),
                            })
                        })
                    })
                    .collect(),
            })
            .collect();
        let versions = a["versions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        affected.push(Affected {
            ecosystem: eco,
            name,
            ranges,
            versions,
            patched: None,
            unaffected: None,
        });
    }
    let cv = v["severity"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| s["type"].as_str().is_some_and(|t| t.starts_with("CVSS_V3")))
        .and_then(|s| s["score"].as_str());
    let label = v["database_specific"]["severity"].as_str();
    let (severity, score, vector, src) = severity_from(cv, label);
    let informational = v["affected"][0]["database_specific"]["informational"]
        .as_str()
        .map(String::from);
    Ok(Some(Advisory {
        id,
        aliases: v["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .collect(),
        summary: v["summary"]
            .as_str()
            .or_else(|| v["details"].as_str())
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(300)
            .collect(),
        published: v["published"].as_str().map(String::from),
        severity,
        score,
        vector,
        severity_source: src,
        informational,
        affected,
        url: v["references"]
            .as_array()
            .and_then(|r| r.iter().find_map(|x| x["url"].as_str().map(String::from))),
        file: file.into(),
    }))
}

pub fn from_rustsec(text: &str, file: &str) -> std::result::Result<Option<Advisory>, String> {
    let t = text.trim_start_matches('\u{feff}');
    let body = t.strip_prefix("```toml").ok_or("no ```toml front matter")?;
    let end = body.find("\n```").ok_or("front matter not closed")?;
    let front: toml::Value = toml::from_str(&body[..end]).map_err(|e| e.to_string())?;
    let rest = &body[end + 4..];
    let title = rest
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("# "))
        .map(|l| l[2..].to_string())
        .unwrap_or_default();
    let adv = front.get("advisory").ok_or("no [advisory] table")?;
    let s = |k: &str| adv.get(k).and_then(|x| x.as_str()).map(String::from);
    let id = s("id").ok_or("no advisory id")?;
    if adv.get("withdrawn").is_some() {
        return Ok(None);
    }
    let package = s("package").ok_or("no package")?;
    let list = |t: Option<&toml::Value>, k: &str| -> Vec<String> {
        t.and_then(|x| x.get(k))
            .and_then(|x| x.as_array())
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .collect()
    };
    let versions = front.get("versions");
    let cv = s("cvss");
    let informational = s("informational");
    let (mut severity, score, vector, mut src) = severity_from(cv.as_deref(), None);
    if severity == "unknown" {
        if let Some(i) = &informational {
            severity = if i == "unsound" {
                "low".into()
            } else {
                "info".into()
            };
            src = "informational".into();
        }
    }
    Ok(Some(Advisory {
        id,
        aliases: list(Some(adv), "aliases"),
        summary: title,
        published: s("date"),
        severity,
        score,
        vector,
        severity_source: src,
        informational,
        affected: vec![Affected {
            ecosystem: "crates.io".into(),
            name: package,
            ranges: vec![],
            versions: vec![],
            patched: Some(list(versions, "patched")),
            unaffected: Some(list(versions, "unaffected")),
        }],
        url: s("url"),
        file: file.into(),
    }))
}

pub fn import(path: &Path, now: i64) -> Result<Index> {
    let meta = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
    let mut idx = Index {
        format: FORMAT.into(),
        version: 1,
        source: path.display().to_string(),
        imported_at: now,
        ..Default::default()
    };
    let mut files = Vec::new();
    if meta.is_file() {
        files.push(path.to_path_buf());
    } else {
        let mut stack = vec![(path.to_path_buf(), 0usize)];
        while let Some((d, depth)) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                let Ok(ft) = e.file_type() else { continue };
                let name = e.file_name().to_string_lossy().into_owned();
                if ft.is_dir() && depth < 12 && !name.starts_with('.') {
                    stack.push((p, depth + 1));
                } else if ft.is_file()
                    && (name.ends_with(".json")
                        || (name.ends_with(".md") && name.starts_with("RUSTSEC-")))
                {
                    files.push(p);
                    if files.len() > MAX_FILES {
                        return Err(Error::new(
                            "too_many_files",
                            "too many files in the advisory folder",
                        )
                        .with("max", MAX_FILES as u64));
                    }
                }
            }
        }
    }
    files.sort();
    let problem = |idx: &mut Index, s: String| {
        idx.problem_count += 1;
        if idx.problems.len() < 50 {
            idx.problems.push(s);
        }
    };
    for f in files {
        let fname = f.display().to_string();
        match std::fs::metadata(&f) {
            Ok(m) if m.len() > MAX_FILE => {
                problem(&mut idx, format!("{fname}: larger than 4 MiB, skipped"));
                continue;
            }
            Err(e) => {
                problem(&mut idx, format!("{fname}: {e}"));
                continue;
            }
            _ => {}
        }
        let Ok(text) = std::fs::read_to_string(&f) else {
            problem(&mut idx, format!("{fname}: not readable as UTF-8"));
            continue;
        };
        idx.files_read += 1;
        let parsed: Vec<std::result::Result<Option<Advisory>, String>> = if fname.ends_with(".md") {
            vec![from_rustsec(&text, &fname)]
        } else {
            match serde_json::from_str::<Value>(&text) {
                Ok(Value::Array(a)) => a.iter().map(|x| from_osv(x, &fname)).collect(),
                Ok(v) if v["vulns"].is_array() => v["vulns"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|x| from_osv(x, &fname))
                    .collect(),
                Ok(v) if v["id"].is_string() => vec![from_osv(&v, &fname)],
                Ok(_) => vec![Err("not an OSV advisory".into())],
                Err(e) => vec![Err(format!("not JSON: {e}"))],
            }
        };
        for r in parsed {
            match r {
                Ok(Some(a)) => idx.advisories.push(a),
                Ok(None) => idx.withdrawn += 1,
                Err(e) => problem(&mut idx, format!("{fname}: {e}")),
            }
        }
    }
    idx.advisories.sort_by(|a, b| a.id.cmp(&b.id));
    idx.advisories.dedup_by(|a, b| a.id == b.id);
    for a in &idx.advisories {
        for e in a
            .affected
            .iter()
            .map(|x| x.ecosystem.clone())
            .collect::<std::collections::BTreeSet<_>>()
        {
            *idx.by_ecosystem.entry(e).or_default() += 1;
        }
    }
    if idx.advisories.is_empty() {
        return Err(
            Error::new("no_advisories", "No OSV or RustSec advisories were found")
                .with("path", path.display().to_string())
                .with("problems", idx.problem_count as u64),
        );
    }
    Ok(idx)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Affected,
    NotAffected,
    Undetermined(String),
}

fn sort_events(scheme: Scheme, evs: &[Event]) -> std::result::Result<Vec<Event>, String> {
    for e in evs {
        if !(e.version == "0" || versions::valid(scheme, &e.version)) {
            return Err(format!(
                "advisory version '{}' cannot be compared",
                e.version
            ));
        }
    }
    let mut v = evs.to_vec();
    v.sort_by(|a, b| match (a.version == "0", b.version == "0") {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => versions::cmp(scheme, &a.version, &b.version).unwrap_or(Ordering::Equal),
    });
    Ok(v)
}

pub fn range_affects(scheme: Scheme, r: &Range, version: &str) -> Verdict {
    if !versions::valid(scheme, version) {
        return Verdict::Undetermined(format!("installed version '{version}' cannot be compared"));
    }
    let evs = match sort_events(scheme, &r.events) {
        Ok(v) => v,
        Err(e) => return Verdict::Undetermined(e),
    };
    let ge = |x: &str| {
        x == "0" || versions::cmp(scheme, version, x).is_some_and(|o| o != Ordering::Less)
    };
    let gt = |x: &str| versions::cmp(scheme, version, x) == Some(Ordering::Greater);
    let mut affected = false;
    for e in &evs {
        match e.kind.as_str() {
            "introduced" if ge(&e.version) => affected = true,
            "fixed" if ge(&e.version) => affected = false,
            "last_affected" if gt(&e.version) => affected = false,
            _ => {}
        }
    }
    if affected {
        Verdict::Affected
    } else {
        Verdict::NotAffected
    }
}

pub fn affects(a: &Affected, version: &str) -> Verdict {
    let scheme = versions::scheme(&a.ecosystem);
    if a.versions.iter().any(|v| {
        v == version
            || (scheme == Scheme::Semver
                && versions::cmp(scheme, v, version) == Some(Ordering::Equal))
    }) {
        return Verdict::Affected;
    }
    if a.patched.is_some() || a.unaffected.is_some() {
        let Ok(v) = semver::Version::parse(version) else {
            return Verdict::Undetermined(format!("installed version '{version}' is not semver"));
        };
        for req in a
            .patched
            .iter()
            .flatten()
            .chain(a.unaffected.iter().flatten())
        {
            match semver::VersionReq::parse(req) {
                Ok(r) if r.matches(&v) => return Verdict::NotAffected,
                Ok(_) => {}
                Err(e) => return Verdict::Undetermined(format!("requirement '{req}': {e}")),
            }
        }
        return Verdict::Affected;
    }
    let mut undetermined = None;
    for r in &a.ranges {
        let sch = match r.kind.as_str() {
            "SEMVER" => Scheme::Semver,
            "ECOSYSTEM"
                if ["crates.io", "npm", "pypi"]
                    .contains(&a.ecosystem.to_ascii_lowercase().as_str()) =>
            {
                scheme
            }
            "GIT" => continue,
            k => {
                undetermined = Some(format!(
                    "range type {k} for {} is not supported",
                    a.ecosystem
                ));
                continue;
            }
        };
        match range_affects(sch, r, version) {
            Verdict::Affected => return Verdict::Affected,
            Verdict::Undetermined(s) => undetermined = Some(s),
            Verdict::NotAffected => {}
        }
    }
    match undetermined {
        Some(s) => Verdict::Undetermined(s),
        None => Verdict::NotAffected,
    }
}

pub fn fixed_versions(a: &Affected) -> Vec<String> {
    if let Some(p) = &a.patched {
        return p.clone();
    }
    a.ranges
        .iter()
        .flat_map(|r| {
            r.events
                .iter()
                .filter(|e| e.kind == "fixed")
                .map(|e| e.version.clone())
        })
        .collect()
}

pub fn same_package(eco: &str, a: &Affected, name: &str) -> bool {
    if !a.ecosystem.eq_ignore_ascii_case(eco) {
        return false;
    }
    if eco.eq_ignore_ascii_case("pypi") {
        pep503(&a.name) == pep503(name)
    } else {
        a.name == name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(kind: &str, ev: &[(&str, &str)]) -> Range {
        Range {
            kind: kind.into(),
            events: ev
                .iter()
                .map(|(k, v)| Event {
                    kind: (*k).into(),
                    version: (*v).into(),
                })
                .collect(),
        }
    }
    #[test]
    fn semver_ranges() {
        let x = r(
            "SEMVER",
            &[
                ("introduced", "0"),
                ("fixed", "1.2.3"),
                ("introduced", "2.0.0"),
                ("fixed", "2.0.5"),
            ],
        );
        for (v, want) in [
            ("0.1.0", true),
            ("1.2.2", true),
            ("1.2.3", false),
            ("1.9.0", false),
            ("2.0.0-rc.1", false),
            ("2.0.0", true),
            ("2.0.4", true),
            ("2.0.5", false),
            ("3.0.0", false),
        ] {
            assert_eq!(
                range_affects(Scheme::Semver, &x, v) == Verdict::Affected,
                want,
                "{v}"
            );
        }
        let y = r(
            "SEMVER",
            &[("introduced", "1.0.0"), ("last_affected", "1.4.0")],
        );
        assert_eq!(
            range_affects(Scheme::Semver, &y, "1.4.0"),
            Verdict::Affected
        );
        assert_eq!(
            range_affects(Scheme::Semver, &y, "1.4.1"),
            Verdict::NotAffected
        );
        assert_eq!(
            range_affects(Scheme::Semver, &y, "0.9.0"),
            Verdict::NotAffected
        );
        let pre = r(
            "SEMVER",
            &[("introduced", "1.0.0-beta.1"), ("fixed", "1.0.0")],
        );
        assert_eq!(
            range_affects(Scheme::Semver, &pre, "1.0.0-beta.2"),
            Verdict::Affected
        );
        assert_eq!(
            range_affects(Scheme::Semver, &pre, "1.0.0-alpha"),
            Verdict::NotAffected
        );
        assert!(matches!(
            range_affects(Scheme::Semver, &x, "latest"),
            Verdict::Undetermined(_)
        ));
    }
    #[test]
    fn pypi_ranges() {
        let x = r("ECOSYSTEM", &[("introduced", "0"), ("fixed", "2.0.0rc1")]);
        assert_eq!(
            range_affects(Scheme::Pep440, &x, "2.0.0b3"),
            Verdict::Affected
        );
        assert_eq!(
            range_affects(Scheme::Pep440, &x, "2.0.0rc1"),
            Verdict::NotAffected
        );
        assert_eq!(
            range_affects(Scheme::Pep440, &x, "1.9.post2"),
            Verdict::Affected
        );
    }
    #[test]
    fn rustsec_requirements() {
        let a = Affected {
            ecosystem: "crates.io".into(),
            name: "x".into(),
            patched: Some(vec![">= 1.2.3, < 2.0.0".into(), ">= 2.1.0".into()]),
            unaffected: Some(vec!["< 0.5.0".into()]),
            ..Default::default()
        };
        for (v, want) in [
            ("0.4.9", Verdict::NotAffected),
            ("0.5.0", Verdict::Affected),
            ("1.2.2", Verdict::Affected),
            ("1.2.3", Verdict::NotAffected),
            ("2.0.1", Verdict::Affected),
            ("2.1.0", Verdict::NotAffected),
        ] {
            assert_eq!(affects(&a, v), want, "{v}");
        }
        let all = Affected {
            ecosystem: "crates.io".into(),
            name: "x".into(),
            patched: Some(vec![]),
            unaffected: Some(vec![]),
            ..Default::default()
        };
        assert_eq!(affects(&all, "9.9.9"), Verdict::Affected);
    }
    #[test]
    fn explicit_versions_and_names() {
        let a = Affected {
            ecosystem: "PyPI".into(),
            name: "Foo_Bar".into(),
            versions: vec!["1.0".into()],
            ..Default::default()
        };
        assert_eq!(affects(&a, "1.0"), Verdict::Affected);
        assert!(same_package("pypi", &a, "foo-bar"));
        assert!(!same_package("npm", &a, "foo-bar"));
    }
}
