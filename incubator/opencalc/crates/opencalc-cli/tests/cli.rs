use std::path::Path;
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_opencalc")
}

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(bin())
        .arg("--data")
        .arg(data)
        .args(args)
        .env_remove("RUST_BACKTRACE")
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

#[test]
fn list_shows_all_groups_and_the_unavailable_features() {
    let d = tempfile::tempdir().unwrap();
    let o = run(d.path(), &["list"]);
    assert!(o.status.success());
    let s = stdout(&o);
    for id in [
        "ohm",
        "power",
        "resistors",
        "frequency",
        "ac1",
        "ac3",
        "impedance",
        "reactance",
        "pf",
        "conductor",
        "vdrop",
        "shortcircuit",
        "energy",
        "cost",
        "transformer",
        "motor",
        "colorcode",
        "led",
        "divider",
        "standby",
        "battery",
        "evcharge",
        "solar",
    ] {
        assert!(s.contains(&format!("  {id} ")), "{id}");
    }
    assert!(
        s.contains("Not available in this version: Cable sizing, Protective device coordination")
    );
}

#[test]
fn calc_prints_every_section() {
    let d = tempfile::tempdir().unwrap();
    let o = run(
        d.path(),
        &[
            "--lang",
            "de",
            "calc",
            "ac3",
            "U=0.4kV",
            "I=16A",
            "cosphi=0,85",
            "connection=delta",
        ],
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    for needle in [
        "Drehstromleistung",
        "Gegebene Werte",
        "Gesucht",
        "Einheitenumrechnung",
        "U = 0.4 kV = 400 V",
        "S = √3 · U · I",
        "S = √3 · 400 V · 16 A",
        "P ≈ 9.422 kW",
        "I_ph ≈ 9.238 A",
        "Annahmen",
        "NIN (SN 411000)",
    ] {
        assert!(s.contains(needle), "missing {needle}\n{s}");
    }
}

#[test]
fn calc_json_and_list_values() {
    let d = tempfile::tempdir().unwrap();
    let o = run(
        d.path(),
        &[
            "--digits",
            "5",
            "calc",
            "resistors",
            "--mode",
            "parallel",
            "--json",
            "R=100",
            "R=220Ohm",
            "R=0.33kOhm",
        ],
    );
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["results"][0]["text"], "56.897 Ω");
    assert_eq!(v["given"].as_array().unwrap().len(), 3);
}

#[test]
fn invalid_input_exits_with_code_2() {
    let d = tempfile::tempdir().unwrap();
    let o = run(d.path(), &["calc", "ohm", "U=0", "R=10"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("Voltage must be greater than 0."));
    let o = run(d.path(), &["calc", "ohm", "U=230A", "R=10"]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("mV, V, kV"));
    let o = run(d.path(), &["calc", "cable_sizing"]);
    assert!(!o.status.success());
}

#[test]
fn project_workflow_and_pdf_export() {
    let d = tempfile::tempdir().unwrap();
    let o = run(d.path(), &["project", "new", "Werkstatt"]);
    assert!(o.status.success());
    let id = stdout(&o).trim().to_string();
    let o = run(
        d.path(),
        &[
            "project",
            "add",
            &id,
            "cost",
            "--name",
            "Monat",
            "E=250kWh",
            "tariff=32ct/kWh",
        ],
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = run(d.path(), &["project", "show", &id]);
    assert!(stdout(&o).contains("Monat"));
    assert!(stdout(&run(d.path(), &["project", "list"])).contains("Werkstatt  (1 calculations"));
    let pdf = d.path().join("w.pdf");
    let o = run(
        d.path(),
        &[
            "--lang",
            "de",
            "project",
            "export",
            &id,
            "--out",
            pdf.to_str().unwrap(),
        ],
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let doc = lopdf::Document::load(&pdf).unwrap();
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let text = doc
        .extract_text(&pages)
        .unwrap()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("80.00 EUR") && text.contains("Stromkosten"),
        "{text}"
    );
    let again = run(
        d.path(),
        &["project", "export", &id, "--out", pdf.to_str().unwrap()],
    );
    assert!(!again.status.success());
    assert!(run(
        d.path(),
        &[
            "project",
            "export",
            &id,
            "--out",
            pdf.to_str().unwrap(),
            "--force"
        ]
    )
    .status
    .success());
}

#[test]
fn ipc_uses_the_service_dispatch() {
    let d = tempfile::tempdir().unwrap();
    let o = run(
        d.path(),
        &[
            "ipc",
            "calculate",
            r#"{"calc":"ohm","mode":"U","inputs":{"R":{"value":"10","unit":"Ω"},"I":{"value":"2.5","unit":"A"}}}"#,
        ],
    );
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["results"][0]["text"], "25.00 V");
    let o = run(d.path(), &["ipc", "project_get", r#"{"id":"../etc"}"#]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v["err"].as_str().unwrap().contains("invalid project id"));
}
