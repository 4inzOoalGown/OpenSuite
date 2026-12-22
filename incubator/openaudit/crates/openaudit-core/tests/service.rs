mod common;
use common::{copy_dir, fixtures};
use openaudit_core::probe::FixtureProbe;
use openaudit_core::service::Host;
use serde_json::{json, Value};
use std::sync::Arc;

struct T {
    dir: tempfile::TempDir,
    host: Host,
}

fn host_with(fixture: &str) -> T {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path().join("host");
    copy_dir(&fixtures().join("hosts").join(fixture), &h);
    let host = Host::new(
        dir.path().join("data"),
        Arc::new(FixtureProbe::open(&h).unwrap()),
    );
    T { dir, host }
}

fn call(t: &T, cmd: &str, args: Value) -> Value {
    t.host
        .dispatch(cmd, &args)
        .unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn err(t: &T, cmd: &str, args: Value) -> String {
    let e = t.host.dispatch(cmd, &args).unwrap_err();
    serde_json::from_str::<Value>(&e).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn audit_history_compare_and_delete() {
    let t = host_with("linux-weak");
    let info = call(&t, "info", json!({}));
    assert_eq!(info["hostname"], "fixture-linux-01");
    assert!(info["fixture"].is_string());
    let steps = std::cell::RefCell::new(Vec::new());
    let a = t
        .host
        .run("run_audit", &json!({}), &|s| {
            steps.borrow_mut().push(s.to_string())
        })
        .unwrap();
    assert!(
        steps.borrow().contains(&"permissions".to_string())
            && steps.borrow().contains(&"dependencies".to_string())
    );
    assert_eq!(a["baseline"]["id"], "builtin-default");
    let h = t.dir.path().join("host");
    std::fs::write(
        h.join("files/etc/ssh/sshd_config"),
        "PermitRootLogin no\nPasswordAuthentication no\n",
    )
    .unwrap();
    std::fs::write(h.join("files/etc/passwd"), "root:x:0:0:root:/root:/bin/bash\nalice:x:1000:1000::/home/alice:/bin/bash\nnobody::65534:65534::/:/bin/sh\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let b = call(&t, "run_audit", json!({}));
    let runs = call(&t, "runs", json!({}));
    assert_eq!(runs.as_array().unwrap().len(), 2);
    assert_eq!(runs[0]["id"], b["id"]);
    let latest = call(&t, "run", json!({ "id": "latest" }));
    assert_eq!(latest["id"], b["id"]);
    let c = call(&t, "compare", json!({ "a": a["id"], "b": b["id"] }));
    let kind = |rule: &str| {
        c["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["key"] == rule)
            .map(|x| x["kind"].as_str().unwrap().to_string())
    };
    assert_eq!(kind("OA-L-012").as_deref(), Some("fixed"));
    assert_eq!(kind("OA-L-019").as_deref(), Some("fixed"));
    assert_eq!(kind("OA-L-020").as_deref(), Some("changed"));
    assert_eq!(kind("OA-L-021").as_deref(), Some("changed"));
    assert!(c["counts"]["fixed"].as_u64().unwrap() >= 3);
    assert_eq!(c["counts"]["new"], 0);
    assert_eq!(c["baseline_differs"], false);
    call(&t, "delete_run", json!({ "id": a["id"] }));
    assert_eq!(call(&t, "runs", json!({})).as_array().unwrap().len(), 1);
    assert_eq!(err(&t, "run", json!({ "id": a["id"] })), "not_found");
    assert_eq!(err(&t, "run", json!({ "id": "../x" })), "invalid");
    assert_eq!(err(&t, "frobnicate", json!({})), "unknown_command");
}

#[test]
fn own_baseline_edit_evaluate_and_activate() {
    let t = host_with("linux-weak");
    let r = call(&t, "run_audit", json!({}));
    assert_eq!(
        err(
            &t,
            "save_baseline",
            json!({ "baseline": call(&t, "baseline", json!({ "id": "builtin-default" })) })
        ),
        "builtin_readonly"
    );
    let dup = call(
        &t,
        "duplicate_baseline",
        json!({ "id": "builtin-default", "name": "Server policy" }),
    );
    let id = dup["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("server-policy-"));
    let mut b = call(&t, "baseline", json!({ "id": id }));
    for rule in b["rules"].as_array_mut().unwrap() {
        if rule["id"] == "OA-L-028" {
            rule["expected"]
                .as_array_mut()
                .unwrap()
                .push(json!("/usr/bin/find"));
        }
        if rule["id"] == "OA-L-012" {
            rule["enabled"] = json!(false);
        }
        if rule["id"] == "OA-L-022" {
            rule["severity"] = json!("high");
            rule["expected"] = json!(100000);
        }
    }
    let saved = call(&t, "save_baseline", json!({ "baseline": b }));
    assert_eq!(saved["unknown_checks"], json!([]));
    let e = call(&t, "evaluate", json!({ "id": r["id"], "baseline": id }));
    let find = |rule: &str| {
        e["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["rule"] == rule)
            .cloned()
    };
    assert!(find("OA-L-012").is_none());
    assert_eq!(
        find("OA-L-028").unwrap()["unexpected"],
        json!(["/usr/local/bin/fixture-backup-helper"])
    );
    assert_eq!(find("OA-L-022").unwrap()["status"], "pass");
    let mut bad = call(&t, "baseline", json!({ "id": id }));
    bad["rules"][0]["op"] = json!("in");
    bad["rules"][0]["expected"] = json!("x");
    assert_eq!(
        err(&t, "save_baseline", json!({ "baseline": bad })),
        "invalid_expected"
    );
    let mut unknown = call(&t, "baseline", json!({ "id": id }));
    unknown["rules"][0]["check"] = json!("linux.future.check");
    assert_eq!(
        call(&t, "save_baseline", json!({ "baseline": unknown }))["unknown_checks"],
        json!(["OA-L-001"])
    );
    call(&t, "save_settings", json!({ "active_baseline": id }));
    let r2 = call(&t, "run_audit", json!({}));
    assert_eq!(r2["baseline"]["id"], id);
    let out = t.dir.path().join("exp");
    std::fs::create_dir(&out).unwrap();
    let p = call(&t, "export_baseline", json!({ "id": id, "path": out }))["path"]
        .as_str()
        .unwrap()
        .to_string();
    let imp = call(&t, "import_baseline", json!({ "path": p }));
    assert_ne!(imp["baseline"]["id"], json!(id));
    assert_eq!(
        call(&t, "baselines", json!({})).as_array().unwrap().len(),
        3
    );
    call(&t, "delete_baseline", json!({ "id": id }));
    assert_eq!(
        call(&t, "settings", json!({}))["active_baseline"],
        "builtin-default"
    );
    assert_eq!(
        err(&t, "delete_baseline", json!({ "id": "builtin-default" })),
        "builtin_readonly"
    );
}

#[test]
fn reports_in_all_formats() {
    let t = host_with("windows-basic");
    let r = call(&t, "run_audit", json!({}));
    let out = t.dir.path().join("reports");
    std::fs::create_dir(&out).unwrap();
    for fmt in ["html", "md", "json", "csv", "inventory-csv"] {
        for hide in [false, true] {
            let p = call(&t, "export_report", json!({ "id": r["id"], "format": fmt, "path": out, "hide_host": hide, "lang": if hide { "de" } else { "en" }, "inventory": true }))["path"].as_str().unwrap().to_string();
            let text = std::fs::read_to_string(&p).unwrap();
            assert_eq!(
                text.contains("FIXTURE-WIN-01"),
                !hide && !fmt.ends_with("csv"),
                "{fmt} hide={hide}"
            );
            if hide {
                assert!(
                    !p.contains("FIXTURE-WIN-01") && !p.to_lowercase().contains("fixture-win-01")
                );
            }
            match fmt {
                "html" => {
                    assert!(!text.to_lowercase().contains("<script"));
                    assert!(text.contains("default-src 'none'"));
                    assert!(text.contains(if hide {
                        "Nicht geprüft (Administrator nötig)"
                    } else {
                        "Not checked (needs administrator)"
                    }));
                    assert!(
                        text.contains("OA-W-006")
                            && text.contains("netsh advfirewall set publicprofile state on")
                    );
                    assert!(text.contains("FIXTURE MODE") || text.contains("FIXTURE-MODUS"));
                    assert!(text.contains("Fixture Chat Ü"));
                }
                "md" => {
                    assert!(text.contains(if hide {
                        "## Priorisierte Befunde"
                    } else {
                        "## Prioritised findings"
                    }));
                    assert!(text.contains("| 10.5 |"));
                }
                "json" => {
                    let v: Value = serde_json::from_str(&text).unwrap();
                    assert_eq!(
                        v["findings"].as_array().unwrap().len(),
                        r["findings"].as_array().unwrap().len()
                    );
                    assert_eq!(v["software"].as_array().unwrap().len(), 3);
                    assert!(v["report"]["tool_version"].is_string());
                }
                "csv" => {
                    let lines: Vec<&str> = text.lines().collect();
                    assert!(lines[0].starts_with("kind,priority,band,severity,status,rule"));
                    assert_eq!(lines.len(), 1 + r["findings"].as_array().unwrap().len());
                }
                _ => {
                    assert!(text.starts_with("name,version,publisher"));
                    assert_eq!(text.lines().count(), 4);
                }
            }
        }
    }
    let file = out.join("named.md");
    let p = call(
        &t,
        "export_report",
        json!({ "id": "latest", "format": "md", "path": file }),
    );
    assert_eq!(p["path"], json!(file.display().to_string()));
    assert_eq!(
        err(
            &t,
            "export_report",
            json!({ "id": "latest", "format": "pdf", "path": out })
        ),
        "invalid"
    );
    assert_eq!(
        err(
            &t,
            "export_report",
            json!({ "id": "latest", "format": "md", "path": "relative/x.md" })
        ),
        "not_absolute"
    );
    assert_eq!(
        err(
            &t,
            "export_report",
            json!({ "id": "latest", "format": "md", "path": out.join("nope/x.md") })
        ),
        "not_a_folder"
    );
}

#[test]
fn advisories_and_projects_through_service() {
    let t = host_with("linux-weak");
    assert_eq!(call(&t, "advisory_info", json!({})), Value::Null);
    let imp = call(
        &t,
        "advisory_import",
        json!({ "path": fixtures().join("advisories") }),
    );
    assert_eq!(imp["advisories"], 6);
    assert_eq!(imp["problem_count"], 1);
    let proj = fixtures().join("projects/rust-app").display().to_string();
    assert_eq!(
        err(
            &t,
            "save_settings",
            json!({ "projects": ["relative/path"] })
        ),
        "not_absolute"
    );
    call(&t, "save_settings", json!({ "projects": [proj, proj] }));
    assert_eq!(
        call(&t, "settings", json!({}))["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let d = call(&t, "scan_dependencies", json!({}));
    assert_eq!(d["findings"].as_array().unwrap().len(), 3);
    let r = call(&t, "run_audit", json!({}));
    assert_eq!(r["dependencies"]["findings"].as_array().unwrap().len(), 3);
    let csv = call(
        &t,
        "render_report",
        json!({ "id": r["id"], "format": "csv" }),
    );
    assert!(csv
        .as_str()
        .unwrap()
        .contains("dependency,10,urgent,critical,fail,TEST-OSV-2026-0001"));
    call(&t, "advisory_clear", json!({}));
    assert_eq!(call(&t, "advisory_info", json!({})), Value::Null);
    let cat = call(&t, "catalog", json!({}));
    assert!(cat.as_array().unwrap().len() > 70);
}
