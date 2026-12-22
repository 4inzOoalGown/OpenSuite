use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(data: &Path, args: &[&str], stdin: Option<&str>) -> (bool, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_opentranslate"))
        .env("OPENTRANSLATE_DATA", data)
        .env("OPENTRANSLATE_NO_KEYCHAIN", "1")
        .env_remove("OPENTRANSLATE_TEST_CLOUD_BASE")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut si = c.stdin.take().unwrap();
    if let Some(s) = stdin {
        si.write_all(s.as_bytes()).unwrap();
    }
    drop(si);
    let o = c.wait_with_output().unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn cli_translates_text_documents_and_memory() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let (ok, out, err) = run(
        &data,
        &["translate", "--from", "en", "--to", "de"],
        Some("Good morning."),
    );
    assert!(ok, "{err}");
    assert_eq!(out.trim(), "Good morning.");
    assert!(err.contains("1 of 1 segments have no translation"), "{err}");

    let tmx = d.path().join("m.tmx");
    std::fs::write(&tmx, r#"<tmx version="1.4"><header/><body><tu><tuv xml:lang="en"><seg>Good morning.</seg></tuv><tuv xml:lang="de"><seg>Guten Morgen.</seg></tuv></tu></body></tmx>"#).unwrap();
    let (ok, out, err) = run(
        &data,
        &[
            "tm-import",
            tmx.to_str().unwrap(),
            "--from",
            "en",
            "--to",
            "de",
        ],
        None,
    );
    assert!(ok, "{err}");
    assert_eq!(out.trim(), "1 units read, 1 added, 0 skipped");
    let (ok, out, _) = run(
        &data,
        &[
            "translate",
            "--from",
            "en",
            "--to",
            "de",
            "--segments",
            "Good morning. Bye.",
        ],
        None,
    );
    assert!(ok);
    assert!(
        out.contains("translated tm         100% | Good morning. | Guten Morgen."),
        "{out}"
    );
    assert!(out.contains("new"), "{out}");

    let md = d.path().join("doc.md");
    std::fs::write(&md, "# Good morning.\n\n`code` stays.\n").unwrap();
    let (ok, out, err) = run(
        &data,
        &[
            "document",
            md.to_str().unwrap(),
            "--from",
            "en",
            "--to",
            "de",
        ],
        None,
    );
    assert!(ok, "{err}");
    assert!(
        out.starts_with("markdown: 2 segments, 1 translated by builtin, 1 untranslated"),
        "{out}"
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("doc.de.md")).unwrap(),
        "# Guten Morgen.\n\n`code` stays.\n"
    );
    let (ok, _, err) = run(
        &data,
        &[
            "document",
            md.to_str().unwrap(),
            "--from",
            "en",
            "--to",
            "de",
        ],
        None,
    );
    assert!(!ok && err.contains("(exists)"), "{err}");

    let (ok, _, err) = run(
        &data,
        &[
            "translate",
            "--from",
            "en",
            "--to",
            "de",
            "--engine",
            "deepl",
            "Hi",
        ],
        None,
    );
    assert!(!ok && err.contains("--send-to-cloud"), "{err}");
    let (ok, out, _) = run(&data, &["engines"], None);
    assert!(ok);
    assert!(
        out.contains(
            "deepl    cloud    not available: disabled (online: text leaves this computer)"
        ),
        "{out}"
    );
    assert!(
        out.contains("command  local    not available: not_configured"),
        "{out}"
    );
    let (ok, out, _) = run(&data, &["formats"], None);
    assert!(ok && out.contains("docx") && out.contains("Other file types are refused."));
    let (ok, out, _) = run(&data, &["history"], None);
    assert!(ok && out.lines().count() == 2, "{out}");

    let (ok, out, _) = run(&data, &["ipc", "settings", "{}"], None);
    assert!(ok);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"]["engine"], "builtin");
    let (_, out, _) = run(&data, &["ipc", "nope", "{}"], None);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v["err"].as_str().unwrap().contains("unknown_command"));
}
