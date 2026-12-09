#![cfg(unix)]

use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use openhub_core::catalog::{encode_public, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::*;
use semver::Version;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

const PLAT: &str = "test-x86_64";

struct Fixture {
    _dir: tempfile::TempDir,
    repo: PathBuf,
    root: PathBuf,
    key: SigningKey,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        Fixture {
            root: dir.path().join("hub"),
            repo,
            key: generate_key(),
            _dir: dir,
        }
    }

    fn artifact(
        &self,
        name: &str,
        data: &[u8],
        kind: ArtifactKind,
        entry: Option<&str>,
    ) -> Artifact {
        std::fs::write(self.repo.join(name), data).unwrap();
        Artifact {
            platform: PLAT.into(),
            kind,
            url: name.into(),
            size: data.len() as u64,
            sha256: sha256_hex(data),
            entry: entry.map(Into::into),
            publisher: None,
        }
    }

    fn catalog(&self, seq: u64, releases: Vec<Release>) -> Catalog {
        Catalog {
            schema: 1,
            sequence: seq,
            issued: Utc::now() - Duration::hours(1),
            expires: Utc::now() + Duration::days(30),
            apps: vec![App {
                id: "opensearch".into(),
                name: "OpenSearch".into(),
                category: "system".into(),
                summary: "Local file search".into(),
                homepage: String::new(),
                license: "Apache-2.0".into(),
                releases,
            }],
        }
    }

    fn publish(&self, cat: &Catalog) {
        std::fs::write(
            self.repo.join("catalog.json"),
            serde_json::to_vec(&cat.sign(&[&self.key]).unwrap()).unwrap(),
        )
        .unwrap();
    }

    fn hub(&self) -> Hub {
        if !self.root.join("config.json").exists() {
            Hub::init(
                &self.root,
                Config {
                    platform: PLAT.into(),
                    ..Config::new(
                        vec![self.repo.join("catalog.json").to_string_lossy().into()],
                        vec![encode_public(&self.key.verifying_key())],
                        1,
                        Channel::Stable,
                    )
                },
            )
            .unwrap();
        }
        Hub::open(&self.root).unwrap()
    }

    fn install(&self, hub: &mut Hub, v: Option<&str>) -> Result<Outcome> {
        hub.refresh(Utc::now())?;
        let c = hub.catalog(Utc::now())?;
        let plan = hub.plan(
            &c.catalog,
            "opensearch",
            v.map(|x| Version::parse(x).unwrap()).as_ref(),
        )?;
        hub.execute(&plan, &c, &AtomicBool::new(false), |_, _| {})
    }
}

#[test]
fn a_program_that_fails_at_start_is_reported_and_logged() {
    let f = Fixture::new();
    let script = |body: &str| {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            w.start_file(
                "bin/app.sh",
                zip::write::SimpleFileOptions::default().unix_permissions(0o755),
            )
            .unwrap();
            w.write_all(body.as_bytes()).unwrap();
            w.finish().unwrap();
        }
        buf.into_inner()
    };
    let release = |v: &str, body: &str| Release {
        version: Version::parse(v).unwrap(),
        channel: Channel::Stable,
        published: Utc::now(),
        notes: String::new(),
        artifacts: vec![f.artifact(
            &format!("s-{v}.zip"),
            &script(body),
            ArtifactKind::Zip,
            Some("bin/app.sh"),
        )],
    };
    f.publish(&f.catalog(
        1,
        vec![
            release("1.0.0", "#!/bin/sh\nexit 3\n"),
            release("1.1.0", "#!/bin/sh\nsleep 5\n"),
        ],
    ));
    let mut hub = f.hub();
    f.install(&mut hub, Some("1.0.0")).unwrap();
    let e = hub
        .launch("opensearch", std::time::Duration::from_secs(3))
        .unwrap_err();
    let msg = e.to_string();
    assert!(
        msg.starts_with("could not start: ")
            && msg.contains("exited right after starting with code 3"),
        "{msg}"
    );
    f.install(&mut hub, Some("1.1.0")).unwrap();
    let l = hub
        .launch("opensearch", std::time::Duration::from_millis(300))
        .unwrap();
    assert!(l.running && l.pid > 0);
    let h = hub.history().unwrap();
    let launches: Vec<_> = h.iter().filter(|e| e.action == "launch").collect();
    assert_eq!(launches.len(), 2);
    assert!(!launches[0].ok && launches[0].detail.contains("code 3"));
    assert!(launches[1].ok && launches[1].detail.starts_with("started, process"));
    let e = hub
        .launch("missing", std::time::Duration::from_millis(100))
        .unwrap_err();
    assert!(e.to_string().contains("not installed"));
}
