use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn hub(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_openhub"))
        .arg("--root")
        .arg(root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn ok(o: &Output) -> String {
    assert!(
        o.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut w = zip::ZipWriter::new(&mut buf);
    for (n, d) in files {
        w.start_file(*n, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(d).unwrap();
    }
    w.finish().unwrap();
    buf.into_inner()
}

#[test]
fn publish_sign_install_update_with_the_binary() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let root = d.join("hub");
    let repo = d.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let s = |p: &Path| p.to_string_lossy().into_owned();

    ok(&hub(
        &root,
        &[
            "keygen",
            "--secret",
            &s(&d.join("k.secret")),
            "--public",
            &s(&d.join("k.pub")),
        ],
    ));
    assert!(!hub(
        &root,
        &[
            "keygen",
            "--secret",
            &s(&d.join("k.secret")),
            "--public",
            &s(&d.join("x.pub"))
        ]
    )
    .status
    .success());
    ok(&hub(
        &root,
        &[
            "keygen",
            "--secret",
            &s(&d.join("other.secret")),
            "--public",
            &s(&d.join("other.pub")),
        ],
    ));

    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let mut releases = vec![];
    for v in ["0.1.0", "0.2.0"] {
        let data = zip(&[("app.txt", v.as_bytes())]);
        let name = format!("demo-{v}.zip");
        std::fs::write(repo.join(&name), &data).unwrap();
        let line = ok(&hub(&root, &["hash", &s(&repo.join(&name))]));
        let sha = line.split_whitespace().next().unwrap().to_string();
        releases.push(serde_json::json!({
            "version": v, "channel": "stable", "published": "2026-12-01T00:00:00Z", "notes": format!("demo {v}"),
            "artifacts": [{"platform": platform, "kind": "zip", "url": name, "size": data.len(), "sha256": sha, "entry": "app.txt"}]
        }));
        let cat = serde_json::json!({
            "schema": 1, "sequence": releases.len(), "issued": "2026-12-01T00:00:00Z", "expires": "2099-01-01T00:00:00Z",
            "apps": [{"id": "demo", "name": "Demo", "category": "system", "summary": "Test app", "releases": releases}]
        });
        std::fs::write(
            d.join("catalog.json"),
            serde_json::to_vec_pretty(&cat).unwrap(),
        )
        .unwrap();
        ok(&hub(
            &root,
            &[
                "sign",
                "--key",
                &s(&d.join("k.secret")),
                &s(&d.join("catalog.json")),
                "--out",
                &s(&repo.join("catalog.json")),
            ],
        ));
        if v == "0.1.0" {
            assert!(!hub(
                &root,
                &[
                    "verify",
                    &s(&repo.join("catalog.json")),
                    "--trust",
                    &s(&d.join("other.pub"))
                ]
            )
            .status
            .success());
            ok(&hub(
                &root,
                &[
                    "verify",
                    &s(&repo.join("catalog.json")),
                    "--trust",
                    &s(&d.join("k.pub")),
                ],
            ));
            ok(&hub(
                &root,
                &[
                    "init",
                    "--source",
                    &s(&repo.join("catalog.json")),
                    "--trust",
                    &s(&d.join("k.pub")),
                ],
            ));
            let list = ok(&hub(&root, &["list"]));
            assert!(list.contains("demo") && list.contains("0.1.0"), "{list}");
            let refused = hub(&root, &["install", "demo"]);
            assert!(
                !refused.status.success(),
                "install without --yes and without a terminal must not proceed"
            );
            assert!(String::from_utf8_lossy(&refused.stderr).contains("--yes"));
            ok(&hub(&root, &["install", "demo", "--yes"]));
        }
    }
    ok(&hub(&root, &["refresh"]));
    let ups = ok(&hub(&root, &["updates"]));
    assert!(ups.contains("0.1.0 -> 0.2.0"), "{ups}");
    ok(&hub(&root, &["update", "--all", "--yes"]));
    assert_eq!(
        std::fs::read_to_string(root.join("apps/demo/0.2.0/app.txt")).unwrap(),
        "0.2.0"
    );
    ok(&hub(&root, &["rollback", "demo", "--yes"]));
    let hist: serde_json::Value =
        serde_json::from_str(&ok(&hub(&root, &["history", "--json"]))).unwrap();
    let actions: Vec<_> = hist
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(actions, ["install", "update", "rollback"]);
    ok(&hub(&root, &["uninstall", "demo", "--yes"]));
    assert!(!root.join("apps/demo").exists());
}

fn dev(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_openhub"))
        .arg("--root")
        .arg(root)
        .arg("dev")
        .args(args)
        .env("OPENHUB_DEV_TOOLS", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn tuf_test_repository_migration_and_root_trust_with_the_binary() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let root = d.join("hub");
    let repo = d.join("tuf");
    let signed = d.join("signed");
    std::fs::create_dir_all(&signed).unwrap();
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);

    let blocked = hub(&root, &["dev", "tuf-init", &s(&repo)]);
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("OPENHUB_DEV_TOOLS=1"));
    assert!(!repo.exists());

    ok(&hub(
        &root,
        &[
            "keygen",
            "--secret",
            &s(&d.join("k.secret")),
            "--public",
            &s(&d.join("k.pub")),
        ],
    ));
    let data = zip(&[("app.txt", b"0.1.0")]);
    std::fs::write(signed.join("demo-0.1.0.zip"), &data).unwrap();
    let art = |v: &str, b: &[u8]| {
        let f = d.join(format!("demo-{v}.zip"));
        std::fs::write(&f, b).unwrap();
        let line = ok(&hub(&root, &["hash", &s(&f)]));
        let sha = line.split_whitespace().next().unwrap().to_string();
        serde_json::json!({"platform": platform, "kind": "zip", "url": format!("demo-{v}.zip"), "size": b.len(), "sha256": sha, "entry": "app.txt"})
    };
    let rel = |v: &str, b: &[u8]| serde_json::json!({"version": v, "channel": "stable", "published": "2026-12-01T00:00:00Z", "notes": "", "artifacts": [art(v, b)]});
    let cat = serde_json::json!({
        "schema": 1, "sequence": 5, "issued": "2026-12-01T00:00:00Z", "expires": "2099-01-01T00:00:00Z",
        "apps": [{"id": "demo", "name": "Demo", "category": "system", "summary": "Test app", "releases": [rel("0.1.0", &data)]}]
    });
    std::fs::write(d.join("catalog.json"), serde_json::to_vec(&cat).unwrap()).unwrap();
    ok(&hub(
        &root,
        &[
            "sign",
            "--key",
            &s(&d.join("k.secret")),
            &s(&d.join("catalog.json")),
            "--out",
            &s(&signed.join("catalog.json")),
        ],
    ));
    ok(&hub(
        &root,
        &[
            "init",
            "--source",
            &s(&signed.join("catalog.json")),
            "--trust",
            &s(&d.join("k.pub")),
        ],
    ));
    ok(&hub(&root, &["install", "demo", "--yes"]));

    let out = ok(&dev(
        &root,
        &["tuf-init", &s(&repo), "--root-key", &s(&d.join("k.secret"))],
    ));
    assert!(out.contains("Never use these keys"), "{out}");
    let data2 = zip(&[("app.txt", b"0.2.0")]);
    let doc = serde_json::json!({
        "schema": 2, "issued": "2026-12-01T00:00:00Z",
        "apps": [{"id": "demo", "name": "Demo", "category": "system", "summary": "Test app", "releases": [rel("0.1.0", &data), rel("0.2.0", &data2)]}]
    });
    std::fs::write(d.join("doc.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
    let out = ok(&dev(
        &root,
        &[
            "tuf-publish",
            &s(&repo),
            "--catalog",
            &s(&d.join("doc.json")),
            "--target",
            &s(&d.join("demo-0.1.0.zip")),
            "--target",
            &s(&d.join("demo-0.2.0.zip")),
        ],
    ));
    assert!(
        out.contains("published targets 1, snapshot 1, timestamp 1"),
        "{out}"
    );
    let source = s(&repo.join("repo"));

    let refused = hub(&root, &["trust", "tuf", "--source", &source]);
    assert!(!refused.status.success());
    let out = ok(&hub(&root, &["trust", "tuf", "--source", &source, "--yes"]));
    assert!(out.contains("root accepted by catalogue keys"), "{out}");
    let list = ok(&hub(&root, &["trust"]));
    assert!(list.contains("update metadata: TUF repository"), "{list}");
    assert!(list.contains("test repository"), "{list}");
    assert!(list.contains("targets    version 1"), "{list}");
    let out = ok(&hub(&root, &["update", "--all", "--yes"]));
    assert!(
        out.contains("update metadata verified (TUF root 1, timestamp 1, snapshot 1, targets 1)"),
        "{out}"
    );
    assert!(out.contains("package checksum verified"), "{out}");
    assert_eq!(
        std::fs::read_to_string(root.join("apps/demo/0.2.0/app.txt")).unwrap(),
        "0.2.0"
    );
    ok(&hub(&root, &["rollback", "demo", "--yes"]));

    let out = ok(&dev(
        &root,
        &["tuf-rotate", &s(&repo), "--role", "timestamp"],
    ));
    assert!(out.contains("root version 2"), "{out}");
    ok(&hub(&root, &["refresh"]));
    let ov: serde_json::Value = serde_json::from_str(&ok(&hub(&root, &["overview"]))).unwrap();
    assert_eq!(ov["tuf"]["root"]["version"], 2);
    assert_eq!(ov["format"], "tuf");

    let other = d.join("hub2");
    let anchor = s(&repo.join("repo/metadata/1.root.json"));
    ok(&hub(
        &other,
        &["init", "--source", &source, "--root-file", &anchor],
    ));
    ok(&hub(&other, &["refresh"]));
    let list = ok(&hub(&other, &["list"]));
    assert!(list.contains("0.2.0"), "{list}");
    ok(&dev(&root, &["tuf-timestamp", &s(&repo)]));
    ok(&hub(&other, &["refresh"]));
    let ov: serde_json::Value = serde_json::from_str(&ok(&hub(&other, &["overview"]))).unwrap();
    assert_eq!(ov["tuf"]["timestamp"]["version"], 3);
}

#[test]
fn controlled_catalogue_served_over_https_with_queue_sources_and_file_check() {
    use std::io::BufRead;
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let root = d.join("hub");
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let dev = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_openhub"))
            .args(["--root", &s(&d.join("dev-hub")), "dev"])
            .args(args)
            .env("OPENHUB_DEV_TOOLS", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let refused = Command::new(env!("CARGO_BIN_EXE_openhub"))
        .args(["dev", "test-catalogue", &s(&d.join("x"))])
        .env_remove("OPENHUB_DEV_TOOLS")
        .output()
        .unwrap();
    assert!(!refused.status.success());
    let info: serde_json::Value =
        serde_json::from_str(&ok(&dev(&["test-catalogue", &s(&d.join("cat"))]))).unwrap();
    assert_eq!(info["apps"].as_array().unwrap().len(), 5);
    struct Server(std::process::Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_openhub"))
            .args([
                "dev",
                "serve",
                &s(&d.join("cat")),
                "--state",
                &s(&d.join("server")),
            ])
            .env("OPENHUB_DEV_TOOLS", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    std::io::BufReader::new(server.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let base = line.trim().to_string();
    assert!(base.starts_with("https://127.0.0.1:"), "{base}");
    let repo = format!("{base}/valid/repo");
    ok(&hub(
        &root,
        &[
            "init",
            "--source",
            &repo,
            "--root-file",
            info["root_file"].as_str().unwrap(),
        ],
    ));
    let o = hub(&root, &["refresh"]);
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("error [OH-NETWORK]"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    ok(&hub(
        &root,
        &["config", "--ca-file", &s(&d.join("server/ca.pem"))],
    ));
    assert!(ok(&hub(&root, &["refresh"])).contains("(test repository)"));
    let out = ok(&hub(
        &root,
        &[
            "sources",
            "add",
            "https://127.0.0.1:1/repo",
            "--name",
            "Dead mirror",
            "--disabled",
        ],
    ));
    assert!(
        out.contains("Dead mirror") && out.contains("disabled"),
        "{out}"
    );
    let bad = hub(
        &root,
        &[
            "sources",
            "add",
            "http://example.org/repo",
            "--name",
            "Plain",
        ],
    );
    assert!(String::from_utf8_lossy(&bad.stderr)
        .contains("error [OH-INVALID]: invalid data: source \"Plain\""));
    assert!(ok(&hub(&root, &["sources", "test", &repo])).contains("TUF repository"));
    let t = hub(&root, &["sources", "test", "Dead mirror"]);
    assert_eq!(t.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&t.stdout).contains("[OH-NETWORK]"));

    ok(&hub(
        &root,
        &["queue", "add", "sample-notes", "--version", "1.0.0"],
    ));
    ok(&hub(&root, &["queue", "add", "sample-tampered"]));
    ok(&hub(&root, &["queue", "add", "sample-tools"]));
    let q = ok(&hub(&root, &["queue", "cancel", "3"]));
    assert!(q.contains("cancelled"), "{q}");
    let q = ok(&hub(&root, &["queue", "run"]));
    assert!(q.contains("sample-notes 1.0.0: done"), "{q}");
    assert!(
        q.contains("sample-tampered 1.0.0: Failed [OH-INTEGRITY]"),
        "{q}"
    );
    assert!(ok(&hub(&root, &["updates"])).contains("sample-notes     1.0.0 -> 1.1.0"));
    assert!(ok(&hub(&root, &["verify-files", "sample-notes"])).contains("Intact"));
    std::fs::write(root.join("apps/sample-notes/1.0.0/README.txt"), "changed").unwrap();
    let v = hub(&root, &["verify-files", "sample-notes"]);
    assert_eq!(v.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&v.stdout).contains("changed  README.txt"));
    let ipc: serde_json::Value =
        serde_json::from_str(&ok(&hub(&root, &["ipc", "install", r#"{"id":"nope"}"#]))).unwrap();
    assert_eq!(ipc["code"], "OH-NOT-FOUND");
    drop(server);
}
