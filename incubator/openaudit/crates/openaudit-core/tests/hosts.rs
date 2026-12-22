mod common;
use common::{copy_dir, fixtures};
use openaudit_core::audit;
use openaudit_core::baseline::{self, Status};
use openaudit_core::obs::{ObsState, CATALOG};
use openaudit_core::probe::{FixtureProbe, Probe, SystemProbe};
use serde_json::json;

fn run(host: &std::path::Path) -> audit::Run {
    let p = FixtureProbe::open(host).unwrap();
    audit::run(&p, &baseline::builtin(), &[], None, &|_| {})
}

fn f<'a>(r: &'a audit::Run, rule: &str) -> &'a baseline::Finding {
    r.findings
        .iter()
        .find(|x| x.rule == rule)
        .unwrap_or_else(|| panic!("no finding {rule}"))
}

#[test]
fn linux_fixture_findings_carry_source_raw_and_score() {
    let r = run(&fixtures().join("hosts/linux-weak"));
    assert_eq!(r.host.name, "fixture-linux-01");
    assert!(r.host.fixture.is_some());
    assert_eq!(r.host.os_name, "Debian GNU/Linux 12 (bookworm)");
    let x = f(&r, "OA-L-012");
    assert_eq!((x.status, x.value.clone()), (Status::Fail, json!("yes")));
    assert_eq!(x.source, "file /etc/ssh/sshd_config");
    assert!(
        x.raw
            .contains("/etc/ssh/sshd_config:3: permitrootlogin yes"),
        "{}",
        x.raw
    );
    let risk = x.risk.as_ref().unwrap();
    assert_eq!(
        (risk.score, risk.basis.as_str(), risk.detail.as_deref()),
        (10.5, "network_listening", Some("0.0.0.0:22"))
    );
    assert!(x.note.as_deref().unwrap().contains("1 Match blocks"));
    let x = f(&r, "OA-L-013");
    assert_eq!(x.value, json!("yes"));
    assert_eq!(x.source, "file /etc/ssh/sshd_config.d/10-fixture.conf");
    let x = f(&r, "OA-L-014");
    assert_eq!((x.status, x.value.clone()), (Status::Pass, json!("no")));
    assert!(x.note.as_deref().unwrap().contains("default"));
    assert_eq!(f(&r, "OA-L-019").unexpected, vec!["toor"]);
    assert_eq!(f(&r, "OA-L-020").value, json!(["svc-legacy"]));
    let suid = f(&r, "OA-L-028");
    assert_eq!(
        suid.unexpected,
        vec!["/usr/bin/find", "/usr/local/bin/fixture-backup-helper"]
    );
    let ww = f(&r, "OA-L-027");
    assert_eq!(
        ww.value,
        json!([
            "/etc/crontab",
            "/etc/fixture-app/settings.conf",
            "/usr/bin/fixture-share"
        ])
    );
    assert_eq!(f(&r, "OA-L-030").value, json!("0644"));
    assert_eq!(f(&r, "OA-L-030").status, Status::Fail);
    assert_eq!(f(&r, "OA-L-031").status, Status::Pass);
    assert_eq!(f(&r, "OA-L-003").value, json!(2));
    assert_eq!(f(&r, "OA-L-005").status, Status::Pass);
    assert_eq!(f(&r, "OA-L-006").status, Status::Fail);
    assert_eq!(f(&r, "OA-L-007").value, json!(true));
    assert_eq!(f(&r, "OA-L-008").value, json!(false));
    for rule in ["OA-L-009", "OA-L-010", "OA-L-018"] {
        let x = f(&r, rule);
        assert_eq!(x.status, Status::NeedsAdmin, "{rule}");
        assert!(
            x.reason.as_deref().unwrap().contains("administrator"),
            "{rule}"
        );
        assert!(x.risk.is_none());
    }
    assert!(f(&r, "OA-L-009").raw.contains("Operation not permitted"));
    assert_eq!(f(&r, "OA-L-011").value, json!(false));
    assert_eq!(f(&r, "OA-L-042").value, json!("apparmor"));
    assert_eq!(f(&r, "OA-L-043").value, json!(false));
    assert_eq!(f(&r, "OA-L-044").value, json!(3));
    assert_eq!(r.software.len(), 3);
    assert_eq!(
        f(&r, "OA-L-017").value,
        json!([{ "address": "0.0.0.0", "port": 22 }, { "address": "::", "port": 80 }])
    );
    assert_eq!(r.summary.needs_admin, 3);
    assert!(r.summary.score.unwrap() < 50);
    let scores: Vec<f64> = r
        .findings
        .iter()
        .filter_map(|x| x.risk.as_ref().map(|r| r.score))
        .collect();
    assert!(
        scores.windows(2).all(|w| w[0] >= w[1]),
        "sorted by priority"
    );
    for c in CATALOG.iter().filter(|c| c.os == "linux") {
        assert!(
            r.observations.iter().any(|o| o.id == c.id),
            "missing observation {}",
            c.id
        );
    }
}

#[test]
fn linux_variants_admin_denied_and_missing_sshd() {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path().join("h");
    copy_dir(&fixtures().join("hosts/linux-weak"), &h);
    std::fs::write(h.join("host.json"), r#"{"os":"linux","hostname":"fixture-linux-01","admin":true,"clock":"2026-12-01T12:00:00Z"}"#).unwrap();
    std::fs::remove_file(h.join("files/etc/ssh/sshd_config")).unwrap();
    std::fs::write(h.join("commands/apt-sim.exit"), "100").unwrap();
    std::fs::remove_file(h.join("commands/lsblk.out")).unwrap();
    let r = run(&h);
    let x = f(&r, "OA-L-009");
    assert_eq!(
        (x.status, x.reason_code.as_deref()),
        (Status::Unknown, Some("denied_as_admin"))
    );
    for rule in ["OA-L-012", "OA-L-013", "OA-L-014"] {
        assert_eq!(f(&r, rule).status, Status::NotApplicable, "{rule}");
    }
    assert_eq!(
        f(&r, "OA-L-003").reason_code.as_deref(),
        Some("command_failed")
    );
    let x = f(&r, "OA-L-011");
    assert_eq!(
        (x.status, x.reason_code.as_deref()),
        (Status::Unknown, Some("not_found"))
    );
}

#[test]
fn windows_fixture_findings() {
    let r = run(&fixtures().join("hosts/windows-basic"));
    assert_eq!(
        r.host.os_name,
        "Microsoft Windows 11 Pro 24H2 (build 26100.440)"
    );
    let x = f(&r, "OA-W-006");
    assert_eq!((x.status, x.value.clone()), (Status::Fail, json!(false)));
    assert_eq!(f(&r, "OA-W-004").status, Status::Pass);
    assert_eq!(f(&r, "OA-W-009").value, json!("NotConfigured"));
    let x = f(&r, "OA-W-002");
    assert_eq!(x.status, Status::Fail);
    assert!(x.raw.contains("KB5000002"));
    assert_eq!(f(&r, "OA-W-003").value, json!(true));
    assert!(f(&r, "OA-W-003").raw.contains("RebootPending"));
    assert_eq!(f(&r, "OA-W-010").status, Status::Pass);
    assert_eq!(f(&r, "OA-W-011").status, Status::Pass);
    for rule in ["OA-W-012", "OA-W-016"] {
        assert_eq!(f(&r, rule).status, Status::NeedsAdmin, "{rule}");
    }
    assert_eq!(f(&r, "OA-W-013").status, Status::Pass);
    assert_eq!(f(&r, "OA-W-014").value, json!(0));
    assert_eq!(f(&r, "OA-W-014").source, "registry HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System\\ConsentPromptBehaviorAdmin");
    let x = f(&r, "OA-W-018");
    assert_eq!(x.risk.as_ref().unwrap().basis, "network_listening");
    assert_eq!(f(&r, "OA-W-019").value, json!(true));
    assert_eq!(f(&r, "OA-W-020").value, json!(false));
    assert_eq!(f(&r, "OA-W-021").value, json!(["Guest", "kiosk"]));
    assert_eq!(f(&r, "OA-W-023").value, json!(0));
    assert_eq!(f(&r, "OA-W-024").value, json!(0));
    assert_eq!(f(&r, "OA-W-025").value, json!(42));
    assert_eq!(f(&r, "OA-W-026").value, json!(true));
    let x = f(&r, "OA-W-027");
    assert_eq!(x.value, json!(0x91));
    assert!(x.note.as_deref().unwrap().contains("default"));
    assert_eq!(r.software.len(), 3);
    assert!(r.software.iter().any(|s| s.name == "Fixture Chat Ü"
        && s.arch == "HKCU"
        && s.installed.as_deref() == Some("2026-11-01")));
    for c in CATALOG.iter().filter(|c| c.os == "windows") {
        assert!(
            r.observations.iter().any(|o| o.id == c.id),
            "missing observation {}",
            c.id
        );
    }
}

#[test]
fn windows_without_powershell_falls_back_to_netsh() {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path().join("h");
    copy_dir(&fixtures().join("hosts/windows-basic"), &h);
    std::fs::remove_file(h.join("commands/powershell-audit.out")).unwrap();
    std::fs::copy(
        fixtures().join("parsers/netsh-allprofiles.txt"),
        h.join("commands/netsh-firewall.out"),
    )
    .unwrap();
    let r = run(&h);
    let x = f(&r, "OA-W-006");
    assert_eq!(x.status, Status::Fail);
    assert!(x.source.contains("netsh advfirewall show allprofiles"));
    assert_eq!(f(&r, "OA-W-009").value, json!("Allow"));
    assert_eq!(f(&r, "OA-W-010").status, Status::Unknown);
    assert_eq!(f(&r, "OA-W-010").reason_code.as_deref(), Some("not_found"));
    assert_eq!(f(&r, "OA-W-001").status, Status::Info);
    assert!(f(&r, "OA-W-001").value["name"]
        .as_str()
        .unwrap()
        .starts_with("Windows 10 Pro 24H2"));
    let x = f(&r, "OA-W-018");
    assert_eq!(x.risk.as_ref().unwrap().basis, "network_unknown");
}

#[test]
fn real_system_audit_is_read_only_and_complete() {
    let dir = tempfile::tempdir().unwrap();
    let p = SystemProbe;
    let r = audit::run(&p, &baseline::builtin(), &[], None, &|_| {});
    let os = match p.os() {
        openaudit_core::probe::Os::Linux => "linux",
        openaudit_core::probe::Os::Windows => "windows",
        _ => "macos",
    };
    for c in CATALOG.iter().filter(|c| c.os == os) {
        let o = r
            .observations
            .iter()
            .find(|o| o.id == c.id)
            .unwrap_or_else(|| panic!("missing {}", c.id));
        assert!(!o.source.is_empty(), "{} has no source", c.id);
        if o.state != ObsState::Ok {
            assert!(o.reason.is_some(), "{} unknown without reason", c.id);
        }
    }
    assert!(!r.findings.is_empty());
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
    eprintln!(
        "real audit: {} ms, {} findings, summary {:?}",
        r.duration_ms,
        r.findings.len(),
        r.summary
    );
}

#[test]
fn a_single_check_reads_the_same_as_the_full_run() {
    for name in ["linux-weak", "windows-basic"] {
        let p = FixtureProbe::open(&fixtures().join("hosts").join(name)).unwrap();
        let all = openaudit_core::checks::collect(&p, &|_| {}).observations;
        assert!(all.len() > 25);
        for o in &all {
            let one = openaudit_core::checks::collect_for(&p, &o.id);
            assert_eq!(one, vec![o.clone()], "{name} {}", o.id);
        }
    }
}
