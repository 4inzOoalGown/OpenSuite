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

fn day(offset: i64) -> String {
    openaudit_core::iso(openaudit_core::now_ms() + offset * 86_400_000)[..10].to_string()
}

fn state_of(v: &Value, rule: &str) -> Option<String> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["rule"] == rule)
        .map(|i| i["state"].as_str().unwrap().to_string())
}

fn write_sshd(t: &T, text: &str) {
    std::fs::write(t.dir.path().join("host/files/etc/ssh/sshd_config"), text).unwrap();
}

fn accept(t: &T, run: &Value, rule: &str) -> Value {
    call(
        t,
        "accept",
        json!({ "id": run["id"], "rule": rule, "reason": "Only <reachable> at home", "until": day(30) }),
    )
}

#[test]
fn accepting_needs_a_failed_finding_a_reason_and_an_end_date_within_a_year() {
    let t = host_with("linux-weak");
    let r = call(&t, "run_audit", json!({}));
    let id = &r["id"];
    let with = |rule: &str, reason: &str, until: &str| json!({ "id": id, "rule": rule, "reason": reason, "until": until });
    let code = |a: Value| err(&t, "accept", a);
    assert_eq!(code(with("OA-L-012", "  ", &day(3))), "required");
    assert_eq!(code(with("OA-L-012", "x", "")), "required");
    assert_eq!(
        code(json!({ "id": id, "rule": "OA-L-012", "until": day(3) })),
        "required"
    );
    assert_eq!(code(with("OA-L-012", "x", "soon")), "invalid");
    assert_eq!(code(with("OA-L-012", "x", &day(-1))), "until_range");
    assert_eq!(code(with("OA-L-012", "x", &day(367))), "until_range");
    assert_eq!(
        code(with("OA-L-012", &"x".repeat(501), &day(3))),
        "too_long"
    );
    assert_eq!(code(with("OA-L-999", "x", &day(3))), "not_found");
    for status in ["pass", "needs_admin", "info"] {
        let f = r["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["status"] == status)
            .unwrap();
        assert_eq!(
            code(with(f["rule"].as_str().unwrap(), "x", &day(3))),
            "not_failed"
        );
    }
    assert_eq!(
        call(&t, "acceptances", json!({ "id": id }))["items"],
        json!([])
    );
}

#[test]
fn accepted_findings_leave_the_score_and_come_back_when_the_value_changes() {
    let t = host_with("linux-weak");
    let r = call(&t, "run_audit", json!({}));
    let v = accept(&t, &r, "OA-L-012");
    assert_eq!(state_of(&v, "OA-L-012").as_deref(), Some("active"));
    assert_eq!(v["score"], r["summary"]["score"]);
    assert!(v["score_without"].as_u64() > v["score"].as_u64());
    accept(&t, &r, "OA-L-012");
    let r2 = call(&t, "run_audit", json!({}));
    let v = call(&t, "acceptances", json!({ "id": r2["id"] }));
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    assert_eq!(v["active"], 1);

    let original =
        std::fs::read_to_string(t.dir.path().join("host/files/etc/ssh/sshd_config")).unwrap();
    write_sshd(
        &t,
        &original.replace("PermitRootLogin yes", "PermitRootLogin maybe"),
    );
    let r3 = call(&t, "run_audit", json!({}));
    let f = r3["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["rule"] == "OA-L-012")
        .unwrap();
    assert_eq!(f["status"], "fail");
    let v = call(&t, "acceptances", json!({ "id": r3["id"] }));
    assert_eq!(state_of(&v, "OA-L-012").as_deref(), Some("changed"));
    assert_eq!(v["score_without"], v["score"]);

    write_sshd(&t, &original);
    let r4 = call(&t, "run_audit", json!({}));
    let v = call(&t, "acceptances", json!({ "id": r4["id"] }));
    assert_eq!(state_of(&v, "OA-L-012").as_deref(), Some("changed"));

    accept(&t, &r4, "OA-L-012");
    let args =
        json!({ "id": r4["id"], "rule": "OA-L-012", "check": "linux.ssh.permit_root_login" });
    let v = call(&t, "revoke_acceptance", args.clone());
    assert_eq!(v["active"], 0);
    assert_eq!(err(&t, "revoke_acceptance", args), "not_found");
}

#[test]
fn acceptance_ends_with_its_date_and_a_damaged_list_accepts_nothing() {
    let t = host_with("linux-weak");
    let r = call(&t, "run_audit", json!({}));
    accept(&t, &r, "OA-L-012");
    let p = t.dir.path().join("data/acceptances.json");
    let text = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, text.replace(&day(30), &day(-2))).unwrap();
    let v = call(&t, "acceptances", json!({ "id": r["id"] }));
    assert_eq!(state_of(&v, "OA-L-012").as_deref(), Some("expired"));
    assert_eq!(v["active"], 0);
    let md = call(
        &t,
        "render_report",
        json!({ "id": r["id"], "format": "md" }),
    );
    assert!(!md.as_str().unwrap().contains("Accepted findings"));

    std::fs::write(&p, "{ broken").unwrap();
    let r = call(&t, "run_audit", json!({}));
    assert_eq!(
        err(&t, "acceptances", json!({ "id": r["id"] })),
        "corrupt_file"
    );
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ broken");
    std::fs::write(
        &p,
        r#"{"format":"openaudit-acceptances","version":2,"items":[]}"#,
    )
    .unwrap();
    assert_eq!(
        err(&t, "acceptances", json!({ "id": r["id"] })),
        "newer_format"
    );
}

#[test]
fn unreadable_value_keeps_the_acceptance_but_is_not_accepted() {
    let t = host_with("linux-weak");
    let r = call(&t, "run_audit", json!({}));
    accept(&t, &r, "OA-L-012");
    let p = t
        .dir
        .path()
        .join(format!("data/runs/{}.json", r["id"].as_str().unwrap()));
    let mut stored: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    for f in stored["findings"].as_array_mut().unwrap() {
        if f["rule"] == "OA-L-012" {
            f["status"] = json!("needs_admin");
        }
    }
    std::fs::write(&p, stored.to_string()).unwrap();
    let v = call(&t, "acceptances", json!({ "id": r["id"] }));
    assert_eq!(state_of(&v, "OA-L-012").as_deref(), Some("not_checked"));
    assert_eq!(v["active"], 0);
}

#[test]
fn reports_list_accepted_findings_with_reason_and_date() {
    let t = host_with("linux-weak");
    let r = call(&t, "run_audit", json!({}));
    call(
        &t,
        "accept",
        json!({ "id": r["id"], "rule": "OA-L-012", "reason": "Only <reachable> on fixture-linux-01", "until": day(30) }),
    );
    let render = |fmt: &str, lang: &str| {
        call(
            &t,
            "render_report",
            json!({ "id": r["id"], "format": fmt, "lang": lang, "hide_host": true }),
        )
        .as_str()
        .unwrap()
        .to_string()
    };
    for (fmt, lang, title) in [
        ("md", "en", "Accepted findings"),
        ("html", "de", "Akzeptierte Befunde"),
    ] {
        let s = render(fmt, lang);
        assert!(s.contains(title) && s.contains(&day(30)), "{fmt}");
        assert!(
            s.contains("Only &lt;reachable&gt; on [host]")
                || s.contains("Only &lt;reachable> on [host]"),
            "{fmt}"
        );
        assert!(!s.contains("fixture-linux-01"), "{fmt}");
        assert!(!s.contains("### OA-L-012") && !s.contains("<h3 id=\"OA-L-012\">"));
    }
    let v: Value = serde_json::from_str(&render("json", "en")).unwrap();
    assert_eq!(v["accepted"][0]["rule"], "OA-L-012");
    assert_eq!(v["accepted"][0]["reason"], "Only <reachable> on [host]");
    assert_eq!(v["accepted"][0]["until"], json!(day(30)));
    assert!(v["score_without_accepted"].as_u64() > v["summary"]["score"].as_u64());
    let csv = render("csv", "en");
    let width = csv.lines().next().unwrap().split(',').count();
    assert_eq!(width, 17);
    let row = csv.lines().find(|l| l.contains(",fail,OA-L-012,")).unwrap();
    assert!(row.ends_with(&format!(",yes,{},Only <reachable> on [host]", day(30))));
}

#[test]
fn recheck_reads_one_finding_again_and_leaves_the_run_alone() {
    let t = host_with("linux-weak");
    let r = call(&t, "run_audit", json!({}));
    let again = |rule: &str| call(&t, "recheck", json!({ "id": r["id"], "rule": rule }));
    let a = again("OA-L-012");
    assert_eq!(a["finding"]["status"], "fail");
    assert_eq!(
        a["finding"]["risk"],
        r["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["rule"] == "OA-L-012")
            .unwrap()["risk"]
    );
    write_sshd(&t, "PermitRootLogin no\n");
    let a = again("OA-L-012");
    assert_eq!(a["finding"]["status"], "pass");
    assert!(a["checked_at"].is_i64());
    assert_eq!(call(&t, "run", json!({ "id": r["id"] })), r);
    assert_eq!(
        err(&t, "recheck", json!({ "id": r["id"], "rule": "nope" })),
        "not_found"
    );
    std::fs::remove_file(t.dir.path().join("host/files/etc/ssh/sshd_config")).unwrap();
    assert_ne!(again("OA-L-012")["finding"]["status"], "pass");
}

#[test]
fn settings_pages_come_from_the_fixed_list() {
    let t = host_with("windows-basic");
    assert_eq!(
        call(&t, "info", json!({}))["can_open_settings"],
        cfg!(windows)
    );
    for bad in [
        "ms-settings:windowsupdate",
        "calc.exe",
        "https://example.org",
    ] {
        assert_eq!(
            err(&t, "open_settings_page", json!({ "page": bad })),
            "not_found"
        );
    }
    #[cfg(not(windows))]
    assert_eq!(
        err(&t, "open_settings_page", json!({ "page": "firewall" })),
        "windows_only"
    );
}
