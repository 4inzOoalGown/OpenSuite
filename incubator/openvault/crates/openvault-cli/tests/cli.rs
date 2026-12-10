use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_openvault");
const PW: &str = "Synthetic-CLI-Master-1";

fn run(vault: &Path, args: &[&str], stdin: &str) -> Output {
    let mut c = Command::new(BIN)
        .arg("--vault")
        .arg(vault)
        .arg("--password-stdin")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    c.wait_with_output().unwrap()
}

fn ok(vault: &Path, args: &[&str], stdin: &str) -> String {
    let o = run(vault, args, stdin);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}

fn init(dir: &Path) -> std::path::PathBuf {
    let v = dir.join("cli.ovault");
    let out = ok(
        &v,
        &[
            "init",
            "--kdf-memory",
            "8",
            "--kdf-passes",
            "1",
            "--allow-weak-kdf",
        ],
        &format!("{PW}\n"),
    );
    assert!(
        out.contains("created") && out.contains("Argon2id 8 MiB"),
        "{out}"
    );
    v
}

#[test]
fn init_add_list_get_totp() {
    let dir = tempfile::tempdir().unwrap();
    let v = init(dir.path());
    let id = ok(
        &v,
        &[
            "add",
            "Synthetic Mail",
            "--username",
            "ann",
            "--url",
            "https://mail.example.test",
            "--totp",
            "JBSWY3DPEHPK3PXP",
        ],
        &format!("{PW}\nitem-SECRET-pw-1\n"),
    )
    .trim()
    .to_string();
    assert_eq!(id.len(), 24);
    let list = ok(&v, &["list"], &format!("{PW}\n"));
    assert!(
        list.contains("Synthetic Mail") && list.contains("ann") && !list.contains("item-SECRET"),
        "{list}"
    );
    let j: Value = serde_json::from_str(&ok(&v, &["list", "--json"], &format!("{PW}\n"))).unwrap();
    assert_eq!(j[0]["has_totp"], true);
    assert_eq!(
        ok(&v, &["get", &id], &format!("{PW}\n")).trim(),
        "item-SECRET-pw-1"
    );
    let code = ok(&v, &["totp", &id], &format!("{PW}\n"));
    assert_eq!(code.trim().len(), 6);
    let gen_id = ok(
        &v,
        &["add", "Generated", "--length", "30"],
        &format!("{PW}\n"),
    )
    .trim()
    .to_string();
    assert_eq!(
        ok(&v, &["get", &gen_id], &format!("{PW}\n"))
            .trim()
            .chars()
            .count(),
        30
    );
    let show = ok(&v, &["show", &id], &format!("{PW}\n"));
    assert!(show.contains("\"has_password\": true") && !show.contains("SECRET"));
}

#[test]
fn wrong_password_and_damage_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let v = init(dir.path());
    let o = run(&v, &["list"], "not-the-password\n");
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("wrong_password_or_damaged") && !err.contains("not-the-password"),
        "{err}"
    );
    let mut b = std::fs::read(&v).unwrap();
    let n = b.len();
    b[n - 1] ^= 1;
    std::fs::write(&v, b).unwrap();
    let err = String::from_utf8_lossy(&run(&v, &["list"], &format!("{PW}\n")).stderr).to_string();
    assert!(err.contains("(damaged)"), "{err}");
    let st: Value = serde_json::from_str(&ok(&v, &["status"], "")).unwrap();
    assert_eq!(st["kdf"]["m_kib"], 8192);
}

#[test]
fn passwd_backup_import_export_report() {
    let dir = tempfile::tempdir().unwrap();
    let v = init(dir.path());
    let csv = dir.path().join("in.csv");
    std::fs::write(&csv, "name,username,password,url\nWeak,u1,123456,https://a.example.test\nReuse A,u2,Same-Long-Phrase-Here-55,https://b.example.test\nReuse B,u3,Same-Long-Phrase-Here-55,http://c.example.test\n").unwrap();
    let p = ok(&v, &["import", csv.to_str().unwrap()], &format!("{PW}\n"));
    assert!(
        p.contains("format generic, 3 items") && p.contains("nothing written"),
        "{p}"
    );
    let c = ok(
        &v,
        &["import", csv.to_str().unwrap(), "--commit"],
        &format!("{PW}\n"),
    );
    assert!(c.contains("imported 3"), "{c}");
    let r = ok(&v, &["report"], &format!("{PW}\n"));
    assert!(
        r.contains("weak: 1")
            && r.contains("reused: 1 groups")
            && r.contains("Reuse A, Reuse B")
            && r.contains("http:// addresses: 1"),
        "{r}"
    );
    ok(&v, &["passwd"], &format!("{PW}\nNew-CLI-Master-2\n"));
    assert!(!run(&v, &["list"], &format!("{PW}\n")).status.success());
    let bak = dir.path().join("b.ovault");
    let out = ok(&v, &["backup", bak.to_str().unwrap()], "New-CLI-Master-2\n");
    assert!(out.contains("3 items"));
    assert!(ok(&bak, &["list"], "New-CLI-Master-2\n").contains("Reuse B"));
    let plain = dir.path().join("out.csv");
    let o = run(
        &v,
        &["export-csv", plain.to_str().unwrap()],
        "New-CLI-Master-2\n",
    );
    assert!(!o.status.success() && !plain.exists());
    ok(
        &v,
        &[
            "export-csv",
            plain.to_str().unwrap(),
            "--i-understand-plaintext",
        ],
        "New-CLI-Master-2\n",
    );
    assert!(std::fs::read_to_string(&plain)
        .unwrap()
        .contains("Same-Long-Phrase-Here-55"));
}

#[test]
fn generate_and_ipc() {
    let dir = tempfile::tempdir().unwrap();
    let v = dir.path().join("none.ovault");
    let g = ok(&v, &["generate", "--length", "40", "--no-symbols"], "");
    assert_eq!(g.trim().len(), 40);
    assert!(g.trim().chars().all(|c| c.is_ascii_alphanumeric()));
    let w = ok(&v, &["generate", "--words", "5"], "");
    assert_eq!(w.trim().split('-').count(), 5);
    let o = Command::new(BIN)
        .arg("--vault")
        .arg(&v)
        .args(["ipc", "status"])
        .output()
        .unwrap();
    let j: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(j["ok"]["exists"], false);
    let o = Command::new(BIN)
        .arg("--vault")
        .arg(&v)
        .args(["ipc", "list"])
        .output()
        .unwrap();
    let j: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(j["err"].as_str().unwrap().contains("\"locked\""));
}

#[test]
fn ipc_serve_keeps_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let v = dir.path().join("s.ovault");
    let mut c = Command::new(BIN)
        .arg("--vault")
        .arg(&v)
        .arg("ipc-serve")
        .env("OPENVAULT_TEST_MODE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = c.stdin.take().unwrap();
    let reqs = [
        r#"{"id":1,"cmd":"create","args":{"password":"x","kdf":{"m_kib":8192,"t":1,"p":1},"allow_weak":true}}"#,
        r#"{"id":2,"cmd":"add","args":{"item":{"title":"T","password":"clip-me"}}}"#,
        r#"{"id":3,"cmd":"list","args":{}}"#,
    ];
    for r in reqs {
        writeln!(input, "{r}").unwrap();
    }
    drop(input);
    let out = c.wait_with_output().unwrap();
    let lines: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[2]["id"], 3);
    assert_eq!(lines[2]["ok"]["items"][0]["title"], "T");
}
