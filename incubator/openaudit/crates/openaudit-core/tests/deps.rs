mod common;
use common::{copy_dir, fixtures};
use openaudit_core::baseline::Severity;
use openaudit_core::deps::{self, advisories};

fn db() -> advisories::Index {
    advisories::import(&fixtures().join("advisories"), 1).unwrap()
}

#[test]
fn import_osv_and_rustsec_folder() {
    let i = db();
    let ids: Vec<&str> = i.advisories.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "RUSTSEC-0000-0001",
            "RUSTSEC-0000-0002",
            "TEST-OSV-2026-0001",
            "TEST-OSV-2026-0002",
            "TEST-OSV-2026-0003",
            "TEST-OSV-2026-0005"
        ]
    );
    assert_eq!(i.withdrawn, 2);
    assert_eq!(i.problem_count, 1);
    assert!(i.problems[0].contains("broken.json"));
    assert_eq!(i.by_ecosystem["crates.io"], 3);
    let a = i
        .advisories
        .iter()
        .find(|a| a.id == "TEST-OSV-2026-0001")
        .unwrap();
    assert_eq!((a.severity.as_str(), a.score), ("critical", Some(9.8)));
    let b = i
        .advisories
        .iter()
        .find(|a| a.id == "TEST-OSV-2026-0002")
        .unwrap();
    assert_eq!(
        (b.severity.as_str(), b.severity_source.as_str()),
        ("medium", "label")
    );
    let r = i
        .advisories
        .iter()
        .find(|a| a.id == "RUSTSEC-0000-0001")
        .unwrap();
    assert_eq!(
        (r.severity.as_str(), r.score, r.summary.as_str()),
        (
            "high",
            Some(7.5),
            "Synthetic: stack exhaustion when parsing nested documents"
        )
    );
    let u = i
        .advisories
        .iter()
        .find(|a| a.id == "RUSTSEC-0000-0002")
        .unwrap();
    assert_eq!(
        (u.severity.as_str(), u.informational.as_deref()),
        ("info", Some("unmaintained"))
    );
    let one = advisories::import(
        &fixtures().join("advisories/osv/TEST-OSV-2026-0002.json"),
        1,
    )
    .unwrap();
    assert_eq!(one.advisories.len(), 1);
    let dir = tempfile::tempdir().unwrap();
    let e = advisories::import(dir.path(), 1).unwrap_err();
    assert_eq!(e.code, "no_advisories");
}

#[test]
fn project_scan_matches_versions_correctly() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("projects");
    copy_dir(&fixtures().join("projects"), &root);
    let nm = root.join("node-app/node_modules/fixture-inner");
    std::fs::create_dir_all(&nm).unwrap();
    std::fs::write(nm.join("package-lock.json"), "{}").unwrap();
    let projects: Vec<String> = [
        "rust-app",
        "node-app",
        "node-legacy",
        "py-app",
        "py-poetry",
        "py-pipenv",
        "broken",
        "missing",
    ]
    .iter()
    .map(|p| root.join(p).display().to_string())
    .collect();
    let i = db();
    let r = deps::scan(&projects, Some(&i));
    let hits: Vec<String> = r
        .findings
        .iter()
        .map(|f| format!("{} {} {}", f.package, f.version, f.advisory))
        .collect();
    let mut sorted = hits.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        [
            "fixture-http 1.0.2 TEST-OSV-2026-0001",
            "fixture-merge 2.0.0 TEST-OSV-2026-0002",
            "fixture-merge 2.1.0 TEST-OSV-2026-0002",
            "fixture-merge 2.3.1 TEST-OSV-2026-0002",
            "fixture-unmaintained 0.2.0 RUSTSEC-0000-0002",
            "fixture-yaml 5.4.1 TEST-OSV-2026-0003",
            "fixture-yaml 6.0b2 TEST-OSV-2026-0003",
            "fixture-yaml-rs 0.5.1 RUSTSEC-0000-0001",
        ],
        "{hits:?}"
    );
    assert_eq!(r.findings[0].advisory, "TEST-OSV-2026-0001");
    assert_eq!(r.findings[0].severity, Severity::Critical);
    assert_eq!(r.findings[0].fixed, ["0.14.2", "1.0.3"]);
    assert_eq!(r.findings[0].risk.basis, "dependency");
    let node = r
        .projects
        .iter()
        .find(|p| p.path.ends_with("node-app"))
        .unwrap();
    assert_eq!(node.lockfiles.len(), 1, "node_modules is skipped");
    assert_eq!(node.lockfiles[0].packages, 4);
    assert!(node.lockfiles[0].skipped.iter().any(|s| s.contains("link")));
    assert!(node.unsupported[0].ends_with("yarn.lock"));
    let rust = r
        .projects
        .iter()
        .find(|p| p.path.ends_with("rust-app"))
        .unwrap();
    assert_eq!(rust.lockfiles[0].packages, 3);
    assert_eq!(rust.lockfiles[0].skipped.len(), 2);
    let py = r
        .projects
        .iter()
        .find(|p| p.path.ends_with("py-app"))
        .unwrap();
    assert_eq!(py.lockfiles[0].packages, 2);
    assert_eq!(py.lockfiles[0].skipped.len(), 2);
    let broken = r
        .projects
        .iter()
        .find(|p| p.path.ends_with("broken"))
        .unwrap();
    assert!(broken.lockfiles[0].error.is_some());
    assert_eq!(
        r.projects
            .iter()
            .find(|p| p.path.ends_with("missing"))
            .unwrap()
            .error
            .as_deref(),
        Some("folder not found")
    );
    let no_db = deps::scan(&projects, None);
    assert!(no_db.findings.is_empty() && no_db.packages == r.packages && no_db.db.is_none());
}
