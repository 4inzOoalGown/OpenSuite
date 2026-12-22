use crate::accept;
use crate::audit::Run;
use crate::baseline::{Finding, Status};
use crate::{Error, Result};
use serde_json::Value;
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Html,
    Markdown,
    Json,
    Csv,
    InventoryCsv,
}

impl Format {
    pub fn parse(s: &str) -> Result<Format> {
        Ok(match s {
            "html" => Format::Html,
            "md" | "markdown" => Format::Markdown,
            "json" => Format::Json,
            "csv" => Format::Csv,
            "inventory-csv" => Format::InventoryCsv,
            _ => return Err(Error::invalid("format", format!("unknown format {s}"))),
        })
    }
    pub fn ext(self) -> &'static str {
        match self {
            Format::Html => "html",
            Format::Markdown => "md",
            Format::Json => "json",
            Format::Csv => "csv",
            Format::InventoryCsv => "inventory.csv",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub hide_host: bool,
    pub lang: String,
    pub inventory: bool,
}

fn l(lang: &str, k: &str) -> &'static str {
    let de = lang == "de";
    macro_rules! t {
        ($($key:literal => $en:literal, $de:literal;)*) => {
            match k { $($key => if de { $de } else { $en },)* _ => "?" }
        };
    }
    t! {
        "title" => "OpenAudit configuration review", "OpenAudit Konfigurationsprüfung";
        "disclaimer" => "This report is a read-only review of configuration settings against the baseline named below. It is not a vulnerability scan, not a penetration test and not a statement of compliance with any standard. Values that could not be read are listed as unknown with the reason.", "Dieser Bericht ist eine reine Lese-Prüfung von Konfigurationseinstellungen gegen die unten genannte Baseline. Er ist kein Schwachstellenscan, kein Penetrationstest und keine Aussage über die Einhaltung einer Norm. Nicht lesbare Werte sind mit Grund als unbekannt aufgeführt.";
        "date" => "Date", "Datum";
        "host" => "Host", "Host";
        "hidden" => "(hidden)", "(verborgen)";
        "os" => "Operating system", "Betriebssystem";
        "tool" => "Tool version", "Tool-Version";
        "baseline" => "Baseline", "Baseline";
        "admin" => "Run with administrator rights", "Mit Administratorrechten ausgeführt";
        "yes" => "yes", "ja";
        "no" => "no", "nein";
        "unknownv" => "unknown", "unbekannt";
        "duration" => "Duration", "Dauer";
        "fixture" => "FIXTURE MODE: synthetic data from a test folder, not a real computer", "FIXTURE-MODUS: synthetische Daten aus einem Testordner, kein echter Computer";
        "summary" => "Summary", "Übersicht";
        "score" => "Configuration score (weighted share of passed rules)", "Konfigurationswert (gewichteter Anteil bestandener Regeln)";
        "scorewithout" => "Configuration score without the accepted findings", "Konfigurationswert ohne die akzeptierten Befunde";
        "acceptedn" => "Failed, but accepted", "Nicht bestanden, aber akzeptiert";
        "accepted" => "Accepted findings", "Akzeptierte Befunde";
        "acceptednote" => "Known and accepted for a limited time. These settings are still not as expected.", "Bekannt und für begrenzte Zeit akzeptiert. Diese Einstellungen sind weiterhin nicht wie erwartet.";
        "acceptedshort" => "accepted", "akzeptiert";
        "acceptedon" => "Accepted on", "Akzeptiert am";
        "until" => "Until", "Bis";
        "coverage" => "Coverage (rules that could be evaluated)", "Abdeckung (auswertbare Regeln)";
        "pass" => "Passed", "Bestanden";
        "fail" => "Failed", "Nicht bestanden";
        "info" => "Information", "Information";
        "unknown" => "Unknown", "Unbekannt";
        "needs_admin" => "Not checked (needs administrator)", "Nicht geprüft (Administrator nötig)";
        "not_applicable" => "Not applicable", "Nicht zutreffend";
        "prio" => "Prioritised findings", "Priorisierte Befunde";
        "scorecol" => "Priority", "Priorität";
        "severity" => "Severity", "Schweregrad";
        "check" => "Check", "Prüfung";
        "value" => "Value read", "Gelesener Wert";
        "expected" => "Expected", "Erwartet";
        "source" => "Source", "Quelle";
        "raw" => "Raw value", "Rohwert";
        "why" => "Why it matters", "Warum es wichtig ist";
        "fix" => "Recommendation (not executed by OpenAudit)", "Empfehlung (wird von OpenAudit nicht ausgeführt)";
        "command" => "Command", "Befehl";
        "path" => "Setting", "Einstellung";
        "risk" => "Risk of the change", "Risiko der Änderung";
        "refs" => "Public guidance (by name)", "Öffentliche Leitfäden (nach Name)";
        "scorewhy" => "Score", "Wert";
        "notdone" => "Checks that could not be completed", "Prüfungen, die nicht abgeschlossen werden konnten";
        "reason" => "Reason", "Grund";
        "deps" => "Dependency advisories", "Abhängigkeits-Hinweise";
        "nodb" => "No offline advisory database was imported; dependency advisories were not checked.", "Es wurde keine Offline-Hinweisdatenbank importiert; Abhängigkeiten wurden nicht geprüft.";
        "db" => "Advisory database", "Hinweisdatenbank";
        "package" => "Package", "Paket";
        "advisory" => "Advisory", "Hinweis";
        "fixedin" => "Fixed in", "Behoben in";
        "lockfile" => "Lock file", "Lock-Datei";
        "projects" => "Scanned project folders", "Geprüfte Projektordner";
        "none" => "none", "keine";
        "allchecks" => "All rules evaluated", "Alle ausgewerteten Regeln";
        "status" => "Status", "Status";
        "software" => "Software inventory", "Software-Inventar";
        "entries" => "entries", "Einträge";
        "name" => "Name", "Name";
        "version" => "Version", "Version";
        "publisher" => "Publisher / architecture", "Herausgeber / Architektur";
        "undetermined" => "Advisories that could not be evaluated", "Nicht auswertbare Hinweise";
        "note" => "Note", "Hinweis";
        "unexpected" => "Unexpected entries", "Unerwartete Einträge";
    }
}

fn status_label(lang: &str, s: Status) -> &'static str {
    l(lang, s.as_str())
}

pub fn value_text(v: &Value) -> String {
    match v {
        Value::Null => "–".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => "[]".into(),
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                Value::Object(o) if o.contains_key("port") => format!(
                    "{}:{}",
                    o.get("address").and_then(Value::as_str).unwrap_or(""),
                    o["port"]
                ),
                Value::Object(o) if o.contains_key("name") => {
                    o["name"].as_str().unwrap_or("").to_string()
                }
                o => o.to_string(),
            })
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(o) if o.contains_key("name") => o["name"].as_str().unwrap_or("").to_string(),
        x => x.to_string(),
    }
}

fn value_shown(f: &Finding) -> String {
    let k = crate::obs::catalog(&f.check).map(|c| c.kind).unwrap_or("");
    if k == "timestamp" {
        if let Some(t) = f.value.as_i64() {
            return crate::iso(t);
        }
    }
    let s = value_text(&f.value);
    crate::excerpt(&s, 400)
}

pub fn expected_text(f: &Finding) -> String {
    use crate::baseline::Op::*;
    let e = value_text(&f.expected);
    match f.op {
        Eq => format!("= {e}"),
        Ne => format!("≠ {e}"),
        In => format!("∈ [{e}]"),
        NotIn => format!("∉ [{e}]"),
        Gte => format!("≥ {e}"),
        Lte => format!("≤ {e}"),
        Range => format!(
            "{} … {}",
            value_text(&f.expected[0]),
            value_text(&f.expected[1])
        ),
        SubsetOf => format!("⊆ [{}]", crate::excerpt(&e, 200)),
        Empty => "∅".into(),
        MaxCount => format!("count ≤ {e}"),
        MaxAgeDays => format!("age ≤ {e} d"),
        ModeMax => format!("mode ⊆ {e}"),
        Info => "–".into(),
    }
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

fn md(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('\n', " ")
        .replace('<', "&lt;")
        .replace('`', "'")
}

pub fn csv_cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn scrub(s: String, host: &str, hide: bool) -> String {
    if hide && host.len() >= 3 && host != "unknown" {
        s.replace(host, "[host]")
    } else {
        s
    }
}

fn fmt_ms(ms: u64) -> String {
    format!("{:.1} s", ms as f64 / 1000.0)
}

fn admin_text(lang: &str, a: Option<bool>) -> &'static str {
    match a {
        Some(true) => l(lang, "yes"),
        Some(false) => l(lang, "no"),
        None => l(lang, "unknownv"),
    }
}

fn risk_text(f: &Finding, lang: &str) -> String {
    match &f.risk {
        Some(r) => format!(
            "{} = {} {} × {} ({}{})",
            r.score,
            sev(lang, f.severity),
            r.weight,
            r.factor,
            r.basis,
            r.detail
                .as_ref()
                .map(|d| format!(": {d}"))
                .unwrap_or_default()
        ),
        None => "–".into(),
    }
}

fn sev(lang: &str, s: crate::baseline::Severity) -> &'static str {
    let de = lang == "de";
    match s {
        crate::baseline::Severity::Critical => {
            if de {
                "Kritisch"
            } else {
                "Critical"
            }
        }
        crate::baseline::Severity::High => {
            if de {
                "Hoch"
            } else {
                "High"
            }
        }
        crate::baseline::Severity::Medium => {
            if de {
                "Mittel"
            } else {
                "Medium"
            }
        }
        crate::baseline::Severity::Low => {
            if de {
                "Niedrig"
            } else {
                "Low"
            }
        }
        crate::baseline::Severity::Info => "Info",
    }
}

pub fn render(run: &Run, acc: &accept::View, f: Format, o: &Options) -> Result<String> {
    let lang = if o.lang == "de" { "de" } else { "en" };
    let host = if o.hide_host {
        l(lang, "hidden").to_string()
    } else {
        run.host.name.clone()
    };
    let out = match f {
        Format::Json => {
            let mut v = serde_json::to_value(run).map_err(|e| Error::new("io", e.to_string()))?;
            if !o.inventory {
                v["software"] = Value::Array(vec![]);
                v["software_omitted"] = Value::from(run.software.len());
            }
            v["score_without_accepted"] = Value::from(acc.score_without);
            v["accepted"] = accepted_rows(run, acc)
                .iter()
                .map(|(f, a)| {
                    serde_json::json!({
                        "rule": f.rule,
                        "check": f.check,
                        "title": f.title,
                        "severity": f.severity,
                        "value": f.value,
                        "reason": scrub(a.reason.clone(), &run.host.name, o.hide_host),
                        "accepted_at": crate::iso(a.created),
                        "until": a.until,
                    })
                })
                .collect();
            v["report"] = serde_json::json!({ "generated": crate::iso(crate::now_ms()), "tool_version": crate::VERSION, "host_hidden": o.hide_host, "disclaimer": l("en", "disclaimer") });
            if o.hide_host {
                v["host"]["name"] = Value::from("[hidden]");
            }
            serde_json::to_string_pretty(&v).map_err(|e| Error::new("io", e.to_string()))?
        }
        Format::Csv => csv(run, acc, lang),
        Format::InventoryCsv => {
            let mut s = String::from("name,version,publisher,architecture,source,installed\n");
            for i in &run.software {
                let _ = writeln!(
                    s,
                    "{},{},{},{},{},{}",
                    csv_cell(&i.name),
                    csv_cell(&i.version),
                    csv_cell(&i.publisher),
                    csv_cell(&i.arch),
                    csv_cell(&i.source),
                    csv_cell(i.installed.as_deref().unwrap_or(""))
                );
            }
            s
        }
        Format::Markdown => markdown(run, acc, lang, &host, o),
        Format::Html => html(run, acc, lang, &host, o),
    };
    Ok(if f == Format::Json {
        out
    } else {
        scrub(out, &run.host.name, o.hide_host)
    })
}

fn csv(run: &Run, acc: &accept::View, lang: &str) -> String {
    let mut s = String::from("kind,priority,band,severity,status,rule,title,category,value,expected,source,reason,remediation,command,accepted,accepted_until,accepted_reason\n");
    for f in &run.findings {
        let r = f.risk.as_ref();
        let a = acc.accepted(f);
        let _ = writeln!(
            s,
            "check,{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            r.map(|x| x.score.to_string()).unwrap_or_default(),
            r.map(|x| x.band.clone()).unwrap_or_default(),
            f.severity.as_str(),
            f.status.as_str(),
            csv_cell(&f.rule),
            csv_cell(f.title.get(lang)),
            f.category.as_str(),
            csv_cell(&value_shown(f)),
            csv_cell(&expected_text(f)),
            csv_cell(&f.source),
            csv_cell(f.reason.as_deref().unwrap_or("")),
            csv_cell(f.remediation.text.get(lang)),
            csv_cell(f.remediation.command.as_deref().unwrap_or("")),
            if a.is_some() { "yes" } else { "" },
            a.map(|a| a.until.as_str()).unwrap_or(""),
            csv_cell(a.map(|a| a.reason.as_str()).unwrap_or(""))
        );
    }
    for d in &run.dependencies.findings {
        let _ = writeln!(
            s,
            "dependency,{},{},{},fail,{},{},dependencies,{},{},{},,{},,,,",
            d.risk.score,
            d.risk.band,
            d.severity.as_str(),
            csv_cell(&d.advisory),
            csv_cell(&format!("{} {}: {}", d.package, d.version, d.summary)),
            csv_cell(&d.version),
            csv_cell(&d.fixed.join(" | ")),
            csv_cell(&d.lockfile),
            csv_cell(
                &d.fixed
                    .first()
                    .map(|v| format!("update {} to {v}", d.package))
                    .unwrap_or_default()
            )
        );
    }
    s
}

fn header_rows(run: &Run, lang: &str, host: &str) -> Vec<(&'static str, String)> {
    vec![
        (l(lang, "date"), crate::iso(run.started)),
        (l(lang, "host"), host.to_string()),
        (l(lang, "os"), run.host.os_name.clone()),
        (l(lang, "tool"), format!("OpenAudit {}", run.tool_version)),
        (
            l(lang, "baseline"),
            format!("{} ({})", run.baseline.name, run.baseline.id),
        ),
        (l(lang, "admin"), admin_text(lang, run.host.admin).into()),
        (l(lang, "duration"), fmt_ms(run.duration_ms)),
    ]
}

fn summary_rows(run: &Run, acc: &accept::View, lang: &str) -> Vec<(String, String)> {
    let s = &run.summary;
    let mut v = vec![
        (
            l(lang, "score").to_string(),
            s.score
                .map(|x| format!("{x} / 100"))
                .unwrap_or_else(|| "–".into()),
        ),
        (
            l(lang, "coverage").to_string(),
            s.coverage
                .map(|x| format!("{x} %"))
                .unwrap_or_else(|| "–".into()),
        ),
        (l(lang, "fail").to_string(), s.fail.to_string()),
        (l(lang, "pass").to_string(), s.pass.to_string()),
        (l(lang, "info").to_string(), s.info.to_string()),
        (l(lang, "unknown").to_string(), s.unknown.to_string()),
        (
            l(lang, "needs_admin").to_string(),
            s.needs_admin.to_string(),
        ),
        (
            l(lang, "not_applicable").to_string(),
            s.not_applicable.to_string(),
        ),
    ];
    if acc.active > 0 {
        v.insert(
            1,
            (
                l(lang, "scorewithout").to_string(),
                acc.score_without
                    .map(|x| format!("{x} / 100"))
                    .unwrap_or_else(|| "–".into()),
            ),
        );
        v.insert(
            4,
            (l(lang, "acceptedn").to_string(), acc.active.to_string()),
        );
    }
    for sv in crate::baseline::Severity::ALL {
        if let Some(n) = s.fail_by_severity.get(sv.as_str()) {
            v.push((
                format!("{} – {}", l(lang, "fail"), sev(lang, sv)),
                n.to_string(),
            ));
        }
    }
    v
}

fn accepted_rows<'a>(
    run: &'a Run,
    acc: &'a accept::View,
) -> Vec<(&'a Finding, &'a accept::Acceptance)> {
    run.findings
        .iter()
        .filter_map(|f| acc.accepted(f).map(|a| (f, a)))
        .collect()
}

fn status_text(lang: &str, f: &Finding, acc: &accept::View) -> String {
    let s = status_label(lang, f.status);
    if acc.accepted(f).is_some() {
        format!("{s} ({})", l(lang, "acceptedshort"))
    } else {
        s.to_string()
    }
}

fn markdown(run: &Run, acc: &accept::View, lang: &str, host: &str, o: &Options) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# {}\n", l(lang, "title"));
    if run.host.fixture.is_some() {
        let _ = writeln!(s, "> **{}**\n", l(lang, "fixture"));
    }
    let _ = writeln!(s, "> {}\n", l(lang, "disclaimer"));
    let _ = writeln!(s, "| | |\n|---|---|");
    for (k, v) in header_rows(run, lang, host) {
        let _ = writeln!(s, "| {k} | {} |", md(&v));
    }
    let _ = writeln!(s, "\n## {}\n\n| | |\n|---|---|", l(lang, "summary"));
    for (k, v) in summary_rows(run, acc, lang) {
        let _ = writeln!(s, "| {} | {v} |", md(&k));
    }
    let fails: Vec<&Finding> = run
        .findings
        .iter()
        .filter(|f| f.status == Status::Fail && acc.accepted(f).is_none())
        .collect();
    let _ = writeln!(s, "\n## {}\n", l(lang, "prio"));
    if fails.is_empty() {
        let _ = writeln!(s, "{}", l(lang, "none"));
    } else {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} |\n|---:|---|---|---|---|",
            l(lang, "scorecol"),
            l(lang, "severity"),
            l(lang, "check"),
            l(lang, "value"),
            l(lang, "expected")
        );
        for f in &fails {
            let _ = writeln!(
                s,
                "| {} | {} | {} ({}) | {} | {} |",
                f.risk.as_ref().map(|r| r.score).unwrap_or(0.0),
                sev(lang, f.severity),
                md(f.title.get(lang)),
                f.rule,
                md(&value_shown(f)),
                md(&expected_text(f))
            );
        }
        for f in &fails {
            let _ = writeln!(s, "\n### {} – {}\n", f.rule, md(f.title.get(lang)));
            let _ = writeln!(
                s,
                "- **{}:** {}",
                l(lang, "scorewhy"),
                md(&risk_text(f, lang))
            );
            let _ = writeln!(s, "- **{}:** {}", l(lang, "source"), md(&f.source));
            let _ = writeln!(s, "- **{}:** {}", l(lang, "value"), md(&value_shown(f)));
            if !f.unexpected.is_empty() {
                let _ = writeln!(
                    s,
                    "- **{}:** {}",
                    l(lang, "unexpected"),
                    md(&f.unexpected.join(", "))
                );
            }
            let _ = writeln!(s, "- **{}:** {}", l(lang, "why"), md(f.rationale.get(lang)));
            let _ = writeln!(
                s,
                "- **{}:** {}",
                l(lang, "fix"),
                md(f.remediation.text.get(lang))
            );
            if let Some(c) = &f.remediation.command {
                let _ = writeln!(s, "- **{}:** `{}`", l(lang, "command"), c.replace('`', "'"));
            }
            if let Some(p) = &f.remediation.path {
                let _ = writeln!(s, "- **{}:** {}", l(lang, "path"), md(p));
            }
            let _ = writeln!(
                s,
                "- **{}:** {}",
                l(lang, "risk"),
                md(f.remediation.risk.get(lang))
            );
            if let Some(n) = &f.note {
                let _ = writeln!(s, "- **{}:** {}", l(lang, "note"), md(n));
            }
            if !f.raw.is_empty() {
                let _ = writeln!(
                    s,
                    "\n```text\n{}\n```",
                    crate::excerpt(&f.raw, 1500).replace("```", "'''")
                );
            }
        }
    }
    let ar = accepted_rows(run, acc);
    if !ar.is_empty() {
        let _ = writeln!(
            s,
            "\n## {}\n\n{}\n\n| {} | {} | {} | {} | {} | {} |\n|---|---|---|---|---|---|",
            l(lang, "accepted"),
            l(lang, "acceptednote"),
            l(lang, "check"),
            l(lang, "severity"),
            l(lang, "value"),
            l(lang, "reason"),
            l(lang, "acceptedon"),
            l(lang, "until")
        );
        for (f, a) in ar {
            let _ = writeln!(
                s,
                "| {} ({}) | {} | {} | {} | {} | {} |",
                md(f.title.get(lang)),
                f.rule,
                sev(lang, f.severity),
                md(&value_shown(f)),
                md(&a.reason),
                crate::iso(a.created),
                a.until
            );
        }
    }
    let nd: Vec<&Finding> = run
        .findings
        .iter()
        .filter(|f| matches!(f.status, Status::Unknown | Status::NeedsAdmin))
        .collect();
    let _ = writeln!(s, "\n## {}\n", l(lang, "notdone"));
    if nd.is_empty() {
        let _ = writeln!(s, "{}", l(lang, "none"));
    } else {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} |\n|---|---|---|---|",
            l(lang, "check"),
            l(lang, "status"),
            l(lang, "reason"),
            l(lang, "source")
        );
        for f in nd {
            let _ = writeln!(
                s,
                "| {} ({}) | {} | {} | {} |",
                md(f.title.get(lang)),
                f.rule,
                status_label(lang, f.status),
                md(f.reason.as_deref().unwrap_or("")),
                md(&f.source)
            );
        }
    }
    let d = &run.dependencies;
    let _ = writeln!(s, "\n## {}\n", l(lang, "deps"));
    match &d.db {
        None => {
            let _ = writeln!(s, "{}", l(lang, "nodb"));
        }
        Some(db) => {
            let _ = writeln!(
                s,
                "{}: {} ({} {})\n",
                l(lang, "db"),
                md(&db.source),
                db.advisories,
                l(lang, "entries")
            );
            if d.findings.is_empty() {
                let _ = writeln!(s, "{}", l(lang, "none"));
            } else {
                let _ = writeln!(
                    s,
                    "| {} | {} | {} | {} | {} |\n|---|---|---|---|---|",
                    l(lang, "package"),
                    l(lang, "advisory"),
                    l(lang, "severity"),
                    l(lang, "fixedin"),
                    l(lang, "lockfile")
                );
                for x in &d.findings {
                    let _ = writeln!(
                        s,
                        "| {} {} ({}) | {}: {} | {} | {} | {} |",
                        md(&x.package),
                        md(&x.version),
                        x.ecosystem,
                        md(&x.advisory),
                        md(&x.summary),
                        sev(lang, x.severity),
                        md(&x.fixed.join(", ")),
                        md(&x.lockfile)
                    );
                }
            }
        }
    }
    if !d.projects.is_empty() {
        let _ = writeln!(
            s,
            "\n{}: {}",
            l(lang, "projects"),
            md(&d
                .projects
                .iter()
                .map(|p| p.path.clone())
                .collect::<Vec<_>>()
                .join(", "))
        );
    }
    let _ = writeln!(
        s,
        "\n## {}\n\n| {} | {} | {} | {} |\n|---|---|---|---|",
        l(lang, "allchecks"),
        l(lang, "check"),
        l(lang, "status"),
        l(lang, "value"),
        l(lang, "source")
    );
    for f in &run.findings {
        let _ = writeln!(
            s,
            "| {} ({}) | {} | {} | {} |",
            md(f.title.get(lang)),
            f.rule,
            status_text(lang, f, acc),
            md(&value_shown(f)),
            md(&f.source)
        );
    }
    let _ = writeln!(
        s,
        "\n## {}\n\n{} {}",
        l(lang, "software"),
        run.software.len(),
        l(lang, "entries")
    );
    if o.inventory && !run.software.is_empty() {
        let _ = writeln!(
            s,
            "\n| {} | {} | {} |\n|---|---|---|",
            l(lang, "name"),
            l(lang, "version"),
            l(lang, "publisher")
        );
        for i in &run.software {
            let _ = writeln!(
                s,
                "| {} | {} | {} |",
                md(&i.name),
                md(&i.version),
                md(format!("{} {}", i.publisher, i.arch).trim())
            );
        }
    }
    s
}

const CSS: &str = "body{font:13px/1.45 system-ui,-apple-system,'Segoe UI',sans-serif;color:#1d2228;background:#fff;margin:24px;max-width:1200px}h1{font-size:20px;margin:0 0 8px}h2{font-size:16px;margin:24px 0 8px;border-bottom:1px solid #d5d9de;padding-bottom:4px}h3{font-size:14px;margin:16px 0 4px}table{border-collapse:collapse;width:100%;margin:6px 0}th,td{border:1px solid #d5d9de;padding:3px 6px;text-align:left;vertical-align:top}th{background:#f1f3f5;font-weight:600}td.n{text-align:right;font-variant-numeric:tabular-nums}pre{background:#f6f7f8;border:1px solid #d5d9de;padding:6px;white-space:pre-wrap;word-break:break-all;font-size:12px}code{font-size:12px}.note{border:1px solid #c9a227;background:#fff8e1;padding:6px 10px}.fx{border:1px solid #b42318;background:#fdecea;padding:6px 10px;font-weight:600}.s-critical{color:#a4161a;font-weight:600}.s-high{color:#b54708;font-weight:600}.s-medium{color:#8a6100}.s-low{color:#3b5b8c}dl{display:grid;grid-template-columns:max-content 1fr;gap:2px 12px;margin:4px 0}dt{font-weight:600}dd{margin:0}@media print{body{margin:0}}";

fn html(run: &Run, acc: &accept::View, lang: &str, host: &str, o: &Options) -> String {
    let mut s = String::new();
    let _ = write!(s, "<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\"><title>{}</title><style>{CSS}</style></head><body>\n", esc(l(lang, "title")));
    let _ = writeln!(s, "<h1>{}</h1>", esc(l(lang, "title")));
    if run.host.fixture.is_some() {
        let _ = writeln!(s, "<p class=\"fx\">{}</p>", esc(l(lang, "fixture")));
    }
    let _ = writeln!(
        s,
        "<p class=\"note\">{}</p>\n<table>",
        esc(l(lang, "disclaimer"))
    );
    for (k, v) in header_rows(run, lang, host) {
        let _ = writeln!(s, "<tr><th>{}</th><td>{}</td></tr>", esc(k), esc(&v));
    }
    let _ = writeln!(s, "</table>\n<h2>{}</h2><table>", esc(l(lang, "summary")));
    for (k, v) in summary_rows(run, acc, lang) {
        let _ = writeln!(
            s,
            "<tr><th>{}</th><td class=\"n\">{}</td></tr>",
            esc(&k),
            esc(&v)
        );
    }
    let _ = writeln!(s, "</table>\n<h2>{}</h2>", esc(l(lang, "prio")));
    let fails: Vec<&Finding> = run
        .findings
        .iter()
        .filter(|f| f.status == Status::Fail && acc.accepted(f).is_none())
        .collect();
    if fails.is_empty() {
        let _ = writeln!(s, "<p>{}</p>", esc(l(lang, "none")));
    } else {
        let _ = writeln!(
            s,
            "<table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
            esc(l(lang, "scorecol")),
            esc(l(lang, "severity")),
            esc(l(lang, "check")),
            esc(l(lang, "value")),
            esc(l(lang, "expected"))
        );
        for f in &fails {
            let _ = writeln!(s, "<tr><td class=\"n\">{}</td><td class=\"s-{}\">{}</td><td><a href=\"#{}\">{}</a></td><td>{}</td><td>{}</td></tr>", f.risk.as_ref().map(|r| r.score).unwrap_or(0.0), f.severity.as_str(), esc(sev(lang, f.severity)), esc(&f.rule), esc(f.title.get(lang)), esc(&value_shown(f)), esc(&expected_text(f)));
        }
        let _ = writeln!(s, "</table>");
        for f in &fails {
            let _ = writeln!(
                s,
                "<h3 id=\"{}\">{} – {}</h3><dl>",
                esc(&f.rule),
                esc(&f.rule),
                esc(f.title.get(lang))
            );
            let mut dd = |k: &str, v: &str| {
                let _ = writeln!(s, "<dt>{}</dt><dd>{}</dd>", esc(l(lang, k)), esc(v));
            };
            dd("scorewhy", &risk_text(f, lang));
            dd("source", &f.source);
            dd("value", &value_shown(f));
            if !f.unexpected.is_empty() {
                dd("unexpected", &f.unexpected.join(", "));
            }
            dd("why", f.rationale.get(lang));
            dd("fix", f.remediation.text.get(lang));
            if let Some(p) = &f.remediation.path {
                dd("path", p);
            }
            dd("risk", f.remediation.risk.get(lang));
            if let Some(n) = &f.note {
                dd("note", n);
            }
            if !f.references.is_empty() {
                dd("refs", &f.references.join("; "));
            }
            let _ = writeln!(s, "</dl>");
            if let Some(c) = &f.remediation.command {
                let _ = writeln!(
                    s,
                    "<p>{}:</p><pre>{}</pre>",
                    esc(l(lang, "command")),
                    esc(c)
                );
            }
            if !f.raw.is_empty() {
                let _ = writeln!(
                    s,
                    "<p>{}:</p><pre>{}</pre>",
                    esc(l(lang, "raw")),
                    esc(&crate::excerpt(&f.raw, 1500))
                );
            }
        }
    }
    let ar = accepted_rows(run, acc);
    if !ar.is_empty() {
        let _ = writeln!(
            s,
            "<h2>{}</h2><p>{}</p><table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
            esc(l(lang, "accepted")),
            esc(l(lang, "acceptednote")),
            esc(l(lang, "check")),
            esc(l(lang, "severity")),
            esc(l(lang, "value")),
            esc(l(lang, "reason")),
            esc(l(lang, "acceptedon")),
            esc(l(lang, "until"))
        );
        for (f, a) in ar {
            let _ = writeln!(
                s,
                "<tr><td>{} ({})</td><td class=\"s-{}\">{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(f.title.get(lang)),
                esc(&f.rule),
                f.severity.as_str(),
                esc(sev(lang, f.severity)),
                esc(&value_shown(f)),
                esc(&a.reason),
                esc(&crate::iso(a.created)),
                esc(&a.until)
            );
        }
        let _ = writeln!(s, "</table>");
    }
    let _ = writeln!(s, "<h2>{}</h2>", esc(l(lang, "notdone")));
    let nd: Vec<&Finding> = run
        .findings
        .iter()
        .filter(|f| matches!(f.status, Status::Unknown | Status::NeedsAdmin))
        .collect();
    if nd.is_empty() {
        let _ = writeln!(s, "<p>{}</p>", esc(l(lang, "none")));
    } else {
        let _ = writeln!(
            s,
            "<table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
            esc(l(lang, "check")),
            esc(l(lang, "status")),
            esc(l(lang, "reason")),
            esc(l(lang, "source"))
        );
        for f in nd {
            let _ = writeln!(
                s,
                "<tr><td>{} ({})</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(f.title.get(lang)),
                esc(&f.rule),
                esc(status_label(lang, f.status)),
                esc(f.reason.as_deref().unwrap_or("")),
                esc(&f.source)
            );
        }
        let _ = writeln!(s, "</table>");
    }
    let d = &run.dependencies;
    let _ = writeln!(s, "<h2>{}</h2>", esc(l(lang, "deps")));
    match &d.db {
        None => {
            let _ = writeln!(s, "<p>{}</p>", esc(l(lang, "nodb")));
        }
        Some(db) => {
            let _ = writeln!(
                s,
                "<p>{}: {} ({} {})</p>",
                esc(l(lang, "db")),
                esc(&db.source),
                db.advisories,
                esc(l(lang, "entries"))
            );
            if d.findings.is_empty() {
                let _ = writeln!(s, "<p>{}</p>", esc(l(lang, "none")));
            } else {
                let _ = writeln!(
                    s,
                    "<table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
                    esc(l(lang, "package")),
                    esc(l(lang, "advisory")),
                    esc(l(lang, "severity")),
                    esc(l(lang, "fixedin")),
                    esc(l(lang, "lockfile"))
                );
                for x in &d.findings {
                    let _ = writeln!(s, "<tr><td>{} {} ({})</td><td>{}: {}</td><td class=\"s-{}\">{}</td><td>{}</td><td>{}</td></tr>", esc(&x.package), esc(&x.version), esc(&x.ecosystem), esc(&x.advisory), esc(&x.summary), x.severity.as_str(), esc(sev(lang, x.severity)), esc(&x.fixed.join(", ")), esc(&x.lockfile));
                }
                let _ = writeln!(s, "</table>");
            }
            if !d.undetermined.is_empty() {
                let _ = writeln!(
                    s,
                    "<h3>{}</h3><pre>{}</pre>",
                    esc(l(lang, "undetermined")),
                    esc(&d.undetermined.join("\n"))
                );
            }
        }
    }
    if !d.projects.is_empty() {
        let _ = writeln!(
            s,
            "<p>{}: {}</p>",
            esc(l(lang, "projects")),
            esc(&d
                .projects
                .iter()
                .map(|p| p.path.clone())
                .collect::<Vec<_>>()
                .join(", "))
        );
    }
    let _ = writeln!(
        s,
        "<h2>{}</h2><table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
        esc(l(lang, "allchecks")),
        esc(l(lang, "check")),
        esc(l(lang, "status")),
        esc(l(lang, "value")),
        esc(l(lang, "source"))
    );
    for f in &run.findings {
        let _ = writeln!(
            s,
            "<tr><td>{} ({})</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(f.title.get(lang)),
            esc(&f.rule),
            esc(&status_text(lang, f, acc)),
            esc(&value_shown(f)),
            esc(&f.source)
        );
    }
    let _ = writeln!(
        s,
        "</table>\n<h2>{}</h2><p>{} {}</p>",
        esc(l(lang, "software")),
        run.software.len(),
        esc(l(lang, "entries"))
    );
    if o.inventory && !run.software.is_empty() {
        let _ = writeln!(
            s,
            "<table><tr><th>{}</th><th>{}</th><th>{}</th></tr>",
            esc(l(lang, "name")),
            esc(l(lang, "version")),
            esc(l(lang, "publisher"))
        );
        for i in &run.software {
            let _ = writeln!(
                s,
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&i.name),
                esc(&i.version),
                esc(format!("{} {}", i.publisher, i.arch).trim())
            );
        }
        let _ = writeln!(s, "</table>");
    }
    s.push_str("</body></html>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaping() {
        assert_eq!(esc("<a href='x'>&"), "&lt;a href=&#39;x&#39;&gt;&amp;");
        assert_eq!(csv_cell("=1+1"), "'=1+1");
        assert_eq!(csv_cell("a,b"), "\"a,b\"");
        assert_eq!(csv_cell("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(md("a|b\nc"), "a\\|b c");
    }
}
