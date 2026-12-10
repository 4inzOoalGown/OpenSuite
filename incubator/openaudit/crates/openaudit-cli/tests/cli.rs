use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../openaudit-core/tests/fixtures")
}

fn run(data: &Path, fixture: Option<&Path>, args: &[&str]) -> (i32, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_openaudit"));
    c.env("OPENAUDIT_DATA", data)
        .env_remove("OPENAUDIT_FIXTURE")
        .args(args);
    if let Some(f) = fixture {
        c.env("OPENAUDIT_FIXTURE", f);
    }
    let o = c.output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn cli_audits_fixture_reports_and_compares() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let host = fixtures().join("hosts/linux-weak");
    let fx = Some(host.as_path());

    let (code, out, _) = run(&data, None, &["--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("Read-only") && out.contains("baseline") && !out.contains("ipc"));

    let (code, out, err) = run(&data, fx, &["run"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("FIXTURE MODE"));
    assert!(out.contains("fixture-linux-01") && out.contains("Score 32 / 100"));
    assert!(out.contains("OA-L-012"));

    let (code, out, _) = run(&data, fx, &["run", "--json"]);
    assert_eq!(code, 0);
    let r: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(r["format"], "openaudit-run");
    assert_eq!(r["host"]["name"], "fixture-linux-01");

    let (code, _, _) = run(&data, fx, &["run", "--fail-on", "high"]);
    assert_eq!(code, 2);
    let (code, _, err) = run(&data, fx, &["run", "--fail-on", "nonsense"]);
    assert_ne!(code, 0);
    assert!(err.contains("--fail-on"));

    let (code, out, _) = run(
        &data,
        fx,
        &["findings", "--status", "needs_admin", "--json"],
    );
    assert_eq!(code, 0);
    let f: Vec<Value> = serde_json::from_str(&out).unwrap();
    assert_eq!(f.len(), 3);
    assert!(f
        .iter()
        .all(|x| x["status"] == "needs_admin" && x["reason"].is_string()));

    let (code, out, _) = run(&data, fx, &["show", "OA-L-012"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("Source:")
            && out.contains("/etc/ssh/sshd_config")
            && out.contains("not executed by OpenAudit")
    );

    let (code, out, _) = run(&data, fx, &["runs"]);
    assert_eq!(code, 0);
    let ids: Vec<String> = out
        .lines()
        .skip(1)
        .map(|l| l.split_whitespace().next().unwrap().to_string())
        .collect();
    assert_eq!(ids.len(), 3);
    let (code, out, _) = run(&data, fx, &["compare", &ids[2], &ids[0], "--json"]);
    assert_eq!(code, 0);
    let c: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(c["counts"]["new"], 0);
    assert_eq!(c["counts"]["fixed"], 0);

    let rep = d.path().join("reports");
    std::fs::create_dir(&rep).unwrap();
    let (code, out, err) = run(
        &data,
        fx,
        &[
            "report",
            "--format",
            "html",
            "--out",
            rep.to_str().unwrap(),
            "--hide-host",
            "--lang",
            "de",
        ],
    );
    assert_eq!(code, 0, "{err}");
    let html = std::fs::read_to_string(out.trim()).unwrap();
    assert!(
        !html.contains("fixture-linux-01")
            && !html.to_lowercase().contains("<script")
            && html.contains("lang=\"de\"")
    );

    let (code, out, _) = run(&data, fx, &["inventory"]);
    assert_eq!(code, 0);
    assert!(out.contains("openssh-server"));

    let (code, out, _) = run(&data, fx, &["checks"]);
    assert_eq!(code, 0);
    assert!(out.contains("linux.ssh.permit_root_login"));

    let (code, _, err) = run(&data, fx, &["show", "OA-X-999"]);
    assert_ne!(code, 0);
    assert!(err.contains("OA-X-999"));
}

#[test]
fn cli_baselines_advisories_and_projects() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let host = fixtures().join("hosts/windows-basic");
    let fx = Some(host.as_path());

    let (code, out, _) = run(&data, fx, &["baseline", "list"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("* builtin-default") && out.contains("read-only"));
    let (code, out, _) = run(
        &data,
        fx,
        &[
            "baseline",
            "duplicate",
            "builtin-default",
            "--name",
            "Office PCs",
        ],
    );
    assert_eq!(code, 0);
    let id = out.trim().to_string();
    assert!(id.starts_with("office-pcs-"));
    let (code, _, _) = run(&data, fx, &["baseline", "use", &id]);
    assert_eq!(code, 0);
    let exp = d.path().join("exp.json");
    let (code, _, _) = run(
        &data,
        fx,
        &["baseline", "export", &id, exp.to_str().unwrap()],
    );
    assert_eq!(code, 0);
    let mut b: Value = serde_json::from_str(&std::fs::read_to_string(&exp).unwrap()).unwrap();
    b["rules"][0]["check"] = Value::from("windows.future.check");
    std::fs::write(&exp, b.to_string()).unwrap();
    let (code, out, _) = run(&data, fx, &["baseline", "import", exp.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(out.contains("imported as") && out.contains("warning: rule"));
    let (code, out, _) = run(&data, fx, &["run"]);
    assert_eq!(code, 0);
    assert!(out.contains("baseline Office PCs") && out.contains("FIXTURE-WIN-01"));

    let (code, out, _) = run(&data, fx, &["deps"]);
    assert_eq!(code, 0);
    assert!(out.contains("No advisory database imported"));
    let (code, out, err) = run(
        &data,
        fx,
        &[
            "advisories",
            "import",
            fixtures().join("advisories").to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("6 advisories"));
    let (code, out, err) = run(
        &data,
        fx,
        &[
            "projects",
            "add",
            fixtures().join("projects/node-app").to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("node-app"));
    let (code, _, err) = run(
        &data,
        fx,
        &[
            "projects",
            "add",
            d.path().join("missing").to_str().unwrap(),
        ],
    );
    assert_ne!(code, 0);
    assert!(err.contains("not a folder"));
    let (code, out, _) = run(&data, fx, &["deps", "--json"]);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(!v["findings"].as_array().unwrap().is_empty());
    assert!(v["projects"][0]["unsupported"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x.as_str().unwrap().ends_with("yarn.lock")));

    let (code, out, _) = run(&data, None, &["ipc", "frobnicate", "{}"]);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v["err"].as_str().unwrap().contains("unknown_command"));
    let (code, out, _) = run(&data, fx, &["ipc", "info"]);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"]["hostname"], "FIXTURE-WIN-01");
    let (code, out, _) = run(&data, fx, &["advisories", "clear"]);
    assert_eq!(code, 0);
    assert!(out.contains("removed"));
}
