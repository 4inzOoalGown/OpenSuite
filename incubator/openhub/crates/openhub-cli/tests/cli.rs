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
