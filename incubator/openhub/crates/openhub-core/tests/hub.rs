use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use openhub_core::catalog::{encode_public, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::*;
use semver::Version;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const PLAT: &str = "test-x86_64";

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }
    buf.into_inner()
}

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
        let root = dir.path().join("hub");
        Fixture {
            repo,
            root,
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

    fn release(&self, v: &str, ch: Channel) -> Release {
        let data = zip_bytes(&[
            ("bin/app.sh", format!("#!/bin/sh\necho {v}\n").as_bytes()),
            ("README.txt", b"hello"),
        ]);
        Release {
            version: Version::parse(v).unwrap(),
            channel: ch,
            published: Utc::now(),
            notes: format!("release {v}"),
            artifacts: vec![self.artifact(
                &format!("search-{v}.zip"),
                &data,
                ArtifactKind::Zip,
                Some("bin/app.sh"),
            )],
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
        self.publish_signed(&cat.sign(&[&self.key]).unwrap());
    }

    fn publish_signed(&self, s: &SignedCatalog) {
        std::fs::write(
            self.repo.join("catalog.json"),
            serde_json::to_vec(s).unwrap(),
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
        let v2 = hub.catalog(Utc::now())?;
        let plan = hub.plan(
            &v2.catalog,
            "opensearch",
            v.map(|x| Version::parse(x).unwrap()).as_ref(),
        )?;
        hub.execute(&plan, &v2, &AtomicBool::new(false), |_, _| {})
    }
}

fn policy(trusted: &[TrustedKey]) -> VerifyPolicy<'_> {
    VerifyPolicy {
        trusted,
        threshold: 1,
        now: Utc::now(),
        min_sequence: 0,
    }
}

#[test]
fn signed_catalogue_roundtrip() {
    let f = Fixture::new();
    let cat = f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]);
    let s = cat.sign(&[&f.key]).unwrap();
    let t = [encode_public(&f.key.verifying_key())];
    let back = s.verify(&policy(&t)).unwrap();
    assert_eq!(back.apps[0].releases[0].version, Version::new(1, 0, 0));
}

#[test]
fn tampered_payload_is_rejected() {
    use base64::Engine;
    let f = Fixture::new();
    let cat = f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]);
    let mut s = cat.sign(&[&f.key]).unwrap();
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut json = String::from_utf8(b64.decode(&s.payload).unwrap()).unwrap();
    json = json.replace("Local file search", "Local file searcH");
    s.payload = b64.encode(json);
    let t = [encode_public(&f.key.verifying_key())];
    assert!(matches!(s.verify(&policy(&t)), Err(Error::Signature(_))));
}

#[test]
fn unknown_key_and_threshold_are_enforced() {
    let f = Fixture::new();
    let other = generate_key();
    let s = f.catalog(1, vec![]).sign(&[&other]).unwrap();
    let t = [encode_public(&f.key.verifying_key())];
    assert!(matches!(s.verify(&policy(&t)), Err(Error::Signature(_))));

    let s = f.catalog(1, vec![]).sign(&[&f.key]).unwrap();
    let t2 = [
        encode_public(&f.key.verifying_key()),
        encode_public(&other.verifying_key()),
    ];
    let p = VerifyPolicy {
        trusted: &t2,
        threshold: 2,
        now: Utc::now(),
        min_sequence: 0,
    };
    assert!(matches!(s.verify(&p), Err(Error::Signature(_))));

    let both = f.catalog(1, vec![]).sign(&[&f.key, &other]).unwrap();
    assert!(both.verify(&p).is_ok());

    let dup = SignedCatalog {
        payload: s.payload.clone(),
        signatures: vec![s.signatures[0].clone(), s.signatures[0].clone()],
    };
    assert!(
        matches!(dup.verify(&p), Err(Error::Signature(_))),
        "the same key must not count twice"
    );
}

#[test]
fn key_id_must_match_public_key() {
    let f = Fixture::new();
    let mut t = encode_public(&f.key.verifying_key());
    t.key_id = "0000000000000000".into();
    let s = f.catalog(1, vec![]).sign(&[&f.key]).unwrap();
    assert!(matches!(s.verify(&policy(&[t])), Err(Error::Invalid(_))));
}

#[test]
fn expired_catalogue_is_rejected() {
    let f = Fixture::new();
    let mut cat = f.catalog(1, vec![]);
    cat.issued = Utc::now() - Duration::days(10);
    cat.expires = Utc::now() - Duration::days(1);
    let t = [encode_public(&f.key.verifying_key())];
    assert!(matches!(
        cat.sign(&[&f.key]).unwrap().verify(&policy(&t)),
        Err(Error::Expired(_))
    ));
}

#[test]
fn older_catalogue_sequence_is_refused() {
    let f = Fixture::new();
    f.publish(&f.catalog(5, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    f.publish(&f.catalog(4, vec![f.release("0.9.0", Channel::Stable)]));
    assert!(matches!(
        hub.refresh(Utc::now()),
        Err(Error::Rollback { got: 4, seen: 5 })
    ));
    let hub2 = Hub::open(&f.root).unwrap();
    assert_eq!(
        hub2.state.seen_sequence, 5,
        "accepted sequence is persisted"
    );
}

#[test]
fn validation_rejects_bad_entries() {
    let f = Fixture::new();
    let mut r = f.release("1.0.0", Channel::Stable);
    r.artifacts[0].sha256 = "ABC".into();
    assert!(f.catalog(1, vec![r]).validate().is_err());

    let mut r = f.release("1.0.0", Channel::Stable);
    r.artifacts[0].url = "http://example.org/x.zip".into();
    assert!(f.catalog(1, vec![r]).validate().is_err());

    let mut r = f.release("1.0.0", Channel::Stable);
    r.artifacts[0].entry = Some("../../evil.exe".into());
    assert!(f.catalog(1, vec![r]).validate().is_err());

    let mut r = f.release("1.0.0", Channel::Stable);
    r.artifacts[0].url = "../outside.zip".into();
    assert!(f.catalog(1, vec![r]).validate().is_err());

    let mut c = f.catalog(1, vec![]);
    c.apps.push(c.apps[0].clone());
    assert!(c.validate().is_err());

    let mut c = f.catalog(1, vec![]);
    c.apps[0].id = "Open Search".into();
    assert!(c.validate().is_err());
}

#[test]
fn install_update_rollback_uninstall() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    let out = f.install(&mut hub, None).unwrap();
    let Outcome::Installed { path, notes, .. } = out else {
        panic!()
    };
    assert!(path.join("bin/app.sh").is_file());
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(
        hub.state.installed["opensearch"].version,
        Version::new(1, 0, 0)
    );

    f.publish(&f.catalog(
        2,
        vec![
            f.release("1.0.0", Channel::Stable),
            f.release("1.1.0", Channel::Stable),
        ],
    ));
    hub.refresh(Utc::now()).unwrap();
    let cat = hub.catalog(Utc::now()).unwrap().catalog;
    let ups = hub.updates(&cat);
    assert_eq!(ups.len(), 1);
    assert_eq!(ups[0].available, Version::new(1, 1, 0));
    let plan = hub.plan(&cat, "opensearch", None).unwrap();
    assert_eq!(plan.action, Action::Update);
    f.install(&mut hub, None).unwrap();
    assert_eq!(
        hub.state.installed["opensearch"].version,
        Version::new(1, 1, 0)
    );
    assert_eq!(
        hub.state.installed["opensearch"].previous,
        vec![Version::new(1, 0, 0)]
    );
    assert!(hub
        .updates(&hub.catalog(Utc::now()).unwrap().catalog)
        .is_empty());

    let entry = hub.entry_path("opensearch").unwrap();
    assert!(entry.ends_with("1.1.0/bin/app.sh"));

    assert_eq!(hub.rollback("opensearch").unwrap(), Version::new(1, 0, 0));
    assert!(hub
        .entry_path("opensearch")
        .unwrap()
        .ends_with("1.0.0/bin/app.sh"));
    assert_eq!(
        hub.state.installed["opensearch"].previous,
        vec![Version::new(1, 1, 0)]
    );

    let reopened = Hub::open(&f.root).unwrap();
    assert_eq!(
        reopened.state.installed["opensearch"].version,
        Version::new(1, 0, 0)
    );

    hub.uninstall("opensearch").unwrap();
    assert!(!f.root.join("apps/opensearch").exists());
    assert!(hub.state.installed.is_empty());

    let actions: Vec<_> = hub
        .history()
        .unwrap()
        .into_iter()
        .map(|e| (e.action, e.ok))
        .collect();
    assert_eq!(
        actions,
        vec![
            ("install".into(), true),
            ("update".into(), true),
            ("rollback".into(), true),
            ("uninstall".into(), true)
        ]
    );
}

#[test]
fn corrupted_download_installs_nothing() {
    let f = Fixture::new();
    let rel = f.release("1.0.0", Channel::Stable);
    f.publish(&f.catalog(1, vec![rel.clone()]));
    let p = f.repo.join(&rel.artifacts[0].url);
    let mut data = std::fs::read(&p).unwrap();
    let last = data.len() - 1;
    data[last] ^= 0xff;
    std::fs::write(&p, data).unwrap();
    let mut hub = f.hub();
    let err = f.install(&mut hub, None).unwrap_err();
    assert!(matches!(err, Error::Integrity(_)), "{err}");
    assert!(hub.state.installed.is_empty());
    assert!(!f.root.join("apps/opensearch/1.0.0").exists());
    assert_eq!(
        std::fs::read_dir(f.root.join("staging")).unwrap().count(),
        0,
        "partial download removed"
    );
    let h = hub.history().unwrap();
    assert_eq!(h.len(), 1);
    assert!(!h[0].ok);
}

#[test]
fn size_mismatch_is_rejected() {
    let f = Fixture::new();
    let mut rel = f.release("1.0.0", Channel::Stable);
    rel.artifacts[0].size += 1;
    f.publish(&f.catalog(1, vec![rel]));
    let mut hub = f.hub();
    assert!(matches!(
        f.install(&mut hub, None),
        Err(Error::Integrity(_))
    ));
}

#[test]
fn zip_slip_archive_is_refused() {
    let f = Fixture::new();
    let data = zip_bytes(&[("ok.txt", b"ok"), ("../../escaped.txt", b"bad")]);
    let rel = Release {
        version: Version::new(1, 0, 0),
        channel: Channel::Stable,
        published: Utc::now(),
        notes: String::new(),
        artifacts: vec![f.artifact("evil.zip", &data, ArtifactKind::Zip, None)],
    };
    f.publish(&f.catalog(1, vec![rel]));
    let mut hub = f.hub();
    assert!(matches!(f.install(&mut hub, None), Err(Error::Refused(_))));
    assert!(
        !f.root.join("escaped.txt").exists()
            && !f.root.parent().unwrap().join("escaped.txt").exists()
    );
    assert!(hub.state.installed.is_empty());
}

#[test]
fn missing_entry_is_refused() {
    let f = Fixture::new();
    let data = zip_bytes(&[("README.txt", b"x")]);
    let rel = Release {
        version: Version::new(1, 0, 0),
        channel: Channel::Stable,
        published: Utc::now(),
        notes: String::new(),
        artifacts: vec![f.artifact("a.zip", &data, ArtifactKind::Zip, Some("bin/app.exe"))],
    };
    f.publish(&f.catalog(1, vec![rel]));
    let mut hub = f.hub();
    assert!(matches!(
        f.install(&mut hub, None),
        Err(Error::Integrity(_))
    ));
    assert!(!f.root.join("apps/opensearch/1.0.0").exists());
}

#[test]
fn installer_artifacts_are_only_downloaded() {
    let f = Fixture::new();
    let rel = Release {
        version: Version::new(2, 0, 0),
        channel: Channel::Stable,
        published: Utc::now(),
        notes: String::new(),
        artifacts: vec![f.artifact("setup.msi", b"not really an msi", ArtifactKind::Msi, None)],
    };
    f.publish(&f.catalog(1, vec![rel]));
    let mut hub = f.hub();
    let out = f.install(&mut hub, None).unwrap();
    let Outcome::InstallerReady {
        path, signature, ..
    } = out
    else {
        panic!("{out:?}")
    };
    assert_eq!(std::fs::read(path).unwrap(), b"not really an msi");
    if cfg!(windows) {
        assert!(
            !matches!(
                signature,
                openhub_core::authenticode::Signature::Valid { .. }
            ),
            "{signature:?}"
        );
    } else {
        assert!(matches!(
            signature,
            openhub_core::authenticode::Signature::Unavailable { .. }
        ));
    }
    assert!(
        hub.state.installed.is_empty(),
        "an installer that was not run is not recorded as installed"
    );
    assert_eq!(hub.history().unwrap()[0].action, "download");
}

#[test]
fn channels_filter_releases() {
    let f = Fixture::new();
    f.publish(&f.catalog(
        1,
        vec![
            f.release("1.0.0", Channel::Stable),
            f.release("1.1.0-beta.1", Channel::Experimental),
        ],
    ));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    let cat = hub.catalog(Utc::now()).unwrap().catalog;
    assert_eq!(
        hub.plan(&cat, "opensearch", None).unwrap().release.version,
        Version::new(1, 0, 0)
    );
    hub.config.channel = Channel::Experimental;
    assert_eq!(
        hub.plan(&cat, "opensearch", None).unwrap().release.version,
        Version::parse("1.1.0-beta.1").unwrap()
    );
    hub.config.platform = "other-arm64".into();
    assert!(matches!(
        hub.plan(&cat, "opensearch", None),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn only_two_previous_versions_are_kept() {
    let f = Fixture::new();
    let mut rels = vec![];
    let mut hub = f.hub();
    for (i, v) in ["1.0.0", "1.1.0", "1.2.0", "1.3.0"].iter().enumerate() {
        rels.push(f.release(v, Channel::Stable));
        f.publish(&f.catalog(i as u64 + 1, rels.clone()));
        f.install(&mut hub, None).unwrap();
    }
    let inst = &hub.state.installed["opensearch"];
    assert_eq!(inst.version, Version::new(1, 3, 0));
    assert_eq!(
        inst.previous,
        vec![Version::new(1, 1, 0), Version::new(1, 2, 0)]
    );
    let dirs: Vec<_> = std::fs::read_dir(f.root.join("apps/opensearch"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(dirs.len(), 3);
    assert!(!f.root.join("apps/opensearch/1.0.0").exists());
}

#[test]
fn unsigned_source_schemes_are_refused() {
    assert!(Source::parse("http://example.org/catalog.json").is_err());
    assert!(Source::parse("ftp://example.org/catalog.json").is_err());
    let base =
        Source::parse("https://github.com/o/r/releases/download/catalog/catalog.json").unwrap();
    assert_eq!(
        base.resolve("app-1.0.0.zip").unwrap(),
        Source::Https("https://github.com/o/r/releases/download/catalog/app-1.0.0.zip".into())
    );
    assert!(base.resolve("http://evil/x.zip").is_err());
    let local = Source::parse("/media/usb/catalog.json").unwrap();
    assert_eq!(
        local.resolve("a.zip").unwrap(),
        Source::Local(Path::new("/media/usb/a.zip").into())
    );
}

#[test]
fn tampered_cached_catalogue_is_not_trusted() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    assert!(hub.catalog(Utc::now()).is_ok());
    let p = f.root.join("catalog.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    let mut other = f
        .catalog(1, vec![f.release("9.9.9", Channel::Stable)])
        .sign(&[&generate_key()])
        .unwrap();
    other.signatures = v["signed"]["signatures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| serde_json::from_value(s.clone()).unwrap())
        .collect();
    v["signed"] = serde_json::to_value(&other).unwrap();
    std::fs::write(&p, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(matches!(
        Hub::open(&f.root).unwrap().catalog(Utc::now()),
        Err(Error::Signature(_))
    ));
}

#[test]
fn overview_reflects_installed_state_and_updates() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    let o = view::overview(&hub, Utc::now());
    assert_eq!(o.sequence, None);
    assert!(o.apps.is_empty());
    f.install(&mut hub, None).unwrap();
    f.publish(&f.catalog(
        2,
        vec![
            f.release("1.0.0", Channel::Stable),
            f.release("1.1.0", Channel::Stable),
        ],
    ));
    hub.refresh(Utc::now()).unwrap();
    let o = view::overview(&hub, Utc::now());
    assert_eq!(o.sequence, Some(2));
    assert!(o.error.is_none());
    let a = &o.apps[0];
    assert_eq!(a.installed.as_ref().unwrap().version, Version::new(1, 0, 0));
    assert_eq!(a.latest.as_ref().unwrap().version, Version::new(1, 1, 0));
    assert!(a.update && a.can_launch && !a.can_rollback);
    assert_eq!(
        a.releases
            .iter()
            .map(|r| r.version.to_string())
            .collect::<Vec<_>>(),
        ["1.1.0", "1.0.0"]
    );
}

fn installed_version(f: &Fixture) -> Option<String> {
    Hub::open(&f.root)
        .unwrap()
        .state
        .installed
        .get("opensearch")
        .map(|i| i.version.to_string())
}

fn assert_consistent(f: &Fixture) {
    let hub = Hub::open(&f.root).unwrap();
    let dir = f.root.join("apps/opensearch");
    match hub.state.installed.get("opensearch") {
        Some(i) => {
            assert!(
                dir.join(i.version.to_string()).join("bin/app.sh").is_file(),
                "current version folder exists"
            );
            let mut keep: Vec<String> = i.previous.iter().map(|v| v.to_string()).collect();
            keep.push(i.version.to_string());
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                assert!(keep.contains(&n), "unexpected folder {n}");
            }
            assert!(
                i.current_artifact().is_some(),
                "verified metadata for the current version"
            );
        }
        None => assert!(
            !dir.exists() || std::fs::read_dir(&dir).unwrap().next().is_none(),
            "no files left after uninstall"
        ),
    }
    let staging = f.root.join("staging");
    assert!(
        !staging.exists() || std::fs::read_dir(&staging).unwrap().next().is_none(),
        "staging is empty"
    );
    assert!(!f.root.join("pending.json").exists());
}

#[test]
fn held_lock_makes_changes_fail_with_busy() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    let lock = acquire_lock(&f.root, "test holds the lock").unwrap();
    match hub.refresh(Utc::now()) {
        Err(Error::Busy(m)) => assert!(m.contains("test holds the lock"), "{m}"),
        other => panic!("expected busy, got {other:?}"),
    }
    assert!(matches!(hub.uninstall("opensearch"), Err(Error::Busy(_))));
    drop(lock);
    assert!(!f.root.join("lock-owner.json").exists());
    f.install(&mut hub, None).unwrap();
    assert_consistent(&f);
}

#[test]
fn concurrent_operations_never_corrupt_state() {
    let f = Fixture::new();
    f.publish(&f.catalog(
        1,
        vec![
            f.release("1.0.0", Channel::Stable),
            f.release("1.1.0", Channel::Stable),
            f.release("1.2.0", Channel::Stable),
        ],
    ));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    let root = f.root.clone();
    let busy = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for t in 0..6 {
            let root = root.clone();
            let busy = &busy;
            s.spawn(move || {
                for i in 0..25 {
                    let mut hub = Hub::open(&root).unwrap();
                    let r = match (t + i) % 4 {
                        0 | 1 => {
                            let v = hub.catalog(Utc::now()).unwrap();
                            let ver =
                                Version::parse(["1.0.0", "1.1.0", "1.2.0"][(t + i) % 3]).unwrap();
                            let plan = hub.plan(&v.catalog, "opensearch", Some(&ver)).unwrap();
                            hub.execute(&plan, &v, &AtomicBool::new(false), |_, _| {})
                                .map(|_| ())
                        }
                        2 => hub.uninstall("opensearch"),
                        _ => hub.rollback("opensearch").map(|_| ()),
                    };
                    match r {
                        Ok(()) | Err(Error::NotFound(_)) => {}
                        Err(Error::Busy(_)) => {
                            busy.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                        Err(e) => panic!("unexpected error: {e}"),
                    }
                }
            });
        }
    });
    assert_consistent(&f);
    let h = Hub::open(&f.root).unwrap().history().unwrap();
    assert!(!h.is_empty());
    eprintln!(
        "busy refusals: {}",
        busy.load(std::sync::atomic::Ordering::Relaxed)
    );
}

#[test]
fn cancelled_install_leaves_nothing_behind() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    let v = hub.catalog(Utc::now()).unwrap();
    let plan = hub.plan(&v.catalog, "opensearch", None).unwrap();
    let cancel = AtomicBool::new(true);
    assert!(matches!(
        hub.execute(&plan, &v, &cancel, |_, _| {}),
        Err(Error::Cancelled)
    ));
    assert_eq!(installed_version(&f), None);
    assert_consistent(&f);
    let last = hub.history().unwrap().pop().unwrap();
    assert!(!last.ok && last.detail == "cancelled");
}

#[test]
fn interrupted_install_is_recovered_on_next_lock() {
    let f = Fixture::new();
    f.publish(&f.catalog(
        1,
        vec![
            f.release("1.0.0", Channel::Stable),
            f.release("1.1.0", Channel::Stable),
        ],
    ));
    let mut hub = f.hub();
    f.install(&mut hub, Some("1.0.0")).unwrap();
    std::fs::create_dir_all(f.root.join("apps/opensearch/1.1.0/bin")).unwrap();
    std::fs::create_dir_all(f.root.join("apps/opensearch/.1.1.0.tmp")).unwrap();
    std::fs::create_dir_all(f.root.join("staging")).unwrap();
    std::fs::write(f.root.join("staging/opensearch-1.1.0.part"), b"half").unwrap();
    std::fs::write(
        f.root.join("pending.json"),
        r#"{"op":"install opensearch 1.1.0","app":"opensearch","version":"1.1.0","pid":1,"started":"2026-12-09T10:00:00Z"}"#,
    )
    .unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert_consistent(&f);
    assert_eq!(installed_version(&f).as_deref(), Some("1.0.0"));
    let h = hub.history().unwrap();
    assert!(h.iter().any(|e| e.action == "recover" && e.ok));
}

#[test]
fn reinstall_interrupted_after_backup_restores_the_old_folder() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    f.install(&mut hub, None).unwrap();
    let dir = f.root.join("apps/opensearch");
    std::fs::rename(dir.join("1.0.0"), dir.join(".1.0.0.bak")).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert!(dir.join("1.0.0/bin/app.sh").is_file());
    assert_consistent(&f);
}

#[test]
fn installed_metadata_differs_from_latest_and_survives_catalogue_removal() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    f.install(&mut hub, None).unwrap();
    let inst = Hub::open(&f.root).unwrap().state.installed["opensearch"].clone();
    let a = inst.current_artifact().unwrap().clone();
    assert_eq!(a.sequence, 1);
    assert_eq!(
        a.key_ids,
        vec![encode_public(&f.key.verifying_key()).key_id]
    );
    let first_sha = a.sha256.clone();

    let newer = f.release("1.1.0", Channel::Stable);
    let newer_sha = newer.artifacts[0].sha256.clone();
    f.publish(&f.catalog(2, vec![newer]));
    hub.refresh(Utc::now()).unwrap();
    let o = view::overview(&hub, Utc::now());
    let app = &o.apps[0];
    assert_eq!(
        app.latest.as_ref().unwrap().sha256.as_deref(),
        Some(newer_sha.as_str())
    );
    let i = app.installed.as_ref().unwrap();
    assert_eq!(i.version, Version::new(1, 0, 0));
    assert_eq!(i.current_artifact().unwrap().sha256, first_sha);
    assert_ne!(first_sha, newer_sha);
    assert!(
        app.releases
            .iter()
            .all(|r| r.version != Version::new(1, 0, 0)),
        "1.0.0 is gone from the catalogue"
    );

    f.install(&mut hub, None).unwrap();
    let i = Hub::open(&f.root).unwrap().state.installed["opensearch"].clone();
    assert_eq!(i.current_artifact().unwrap().sha256, newer_sha);
    assert_eq!(i.current_artifact().unwrap().sequence, 2);
    assert_eq!(
        i.artifacts["1.0.0"].sha256, first_sha,
        "kept version keeps its metadata"
    );
    hub.rollback("opensearch").unwrap();
    let i = Hub::open(&f.root).unwrap().state.installed["opensearch"].clone();
    assert_eq!(i.current_artifact().unwrap().sha256, first_sha);
}

#[test]
fn threshold_two_needs_two_distinct_signatures() {
    let f = Fixture::new();
    let second = generate_key();
    let cat = f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]);
    let cfg = Config {
        platform: PLAT.into(),
        ..Config::new(
            vec![f.repo.join("catalog.json").to_string_lossy().into()],
            vec![
                encode_public(&f.key.verifying_key()),
                encode_public(&second.verifying_key()),
            ],
            2,
            Channel::Stable,
        )
    };
    let mut hub = Hub::init(&f.root, cfg).unwrap();
    f.publish_signed(&cat.sign(&[&f.key, &f.key]).unwrap());
    assert!(matches!(hub.refresh(Utc::now()), Err(Error::Signature(_))));
    f.publish_signed(&cat.sign(&[&f.key, &second]).unwrap());
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(hub.catalog(Utc::now()).unwrap().key_ids.len(), 2);
}

#[test]
fn trust_changes_are_validated_and_revocation_takes_effect() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    assert!(matches!(
        hub.update_config("t", |c| {
            c.threshold = 2;
            Ok(())
        }),
        Err(Error::Invalid(_))
    ));
    let own = encode_public(&f.key.verifying_key());
    assert!(matches!(
        hub.update_config("t", |c| {
            c.trusted_keys.push(own.clone());
            Ok(())
        }),
        Err(Error::Invalid(_))
    ));
    let next = generate_key();
    hub.update_config("rotate", |c| {
        c.trusted_keys.push(encode_public(&next.verifying_key()));
        Ok(())
    })
    .unwrap();
    hub.update_config("revoke", |c| {
        c.trusted_keys.retain(|k| k.key_id != own.key_id);
        Ok(())
    })
    .unwrap();
    assert!(
        matches!(hub.catalog(Utc::now()), Err(Error::Signature(_))),
        "cached catalogue signed by the revoked key is no longer trusted"
    );
    f.publish(&f.catalog(2, vec![f.release("1.0.0", Channel::Stable)]));
    assert!(matches!(hub.refresh(Utc::now()), Err(Error::Signature(_))));
    f.publish_signed(
        &f.catalog(2, vec![f.release("1.0.0", Channel::Stable)])
            .sign(&[&next])
            .unwrap(),
    );
    hub.refresh(Utc::now()).unwrap();
}

#[test]
fn installer_retention_keeps_the_newest() {
    let f = Fixture::new();
    let msi = |v: &str| {
        let data = format!("msi {v}").into_bytes();
        Release {
            version: Version::parse(v).unwrap(),
            channel: Channel::Stable,
            published: Utc::now(),
            notes: String::new(),
            artifacts: vec![f.artifact(&format!("setup-{v}.msi"), &data, ArtifactKind::Msi, None)],
        }
    };
    f.publish(&f.catalog(1, vec![msi("1.0.0"), msi("1.1.0"), msi("1.2.0")]));
    let mut hub = f.hub();
    hub.update_config("keep one", |c| {
        c.keep_installers = 1;
        Ok(())
    })
    .unwrap();
    std::fs::create_dir_all(f.root.join("downloads")).unwrap();
    std::fs::write(
        f.root.join("downloads/opensearch-tools-1.0.0.msi"),
        b"other",
    )
    .unwrap();
    for v in ["1.0.0", "1.1.0", "1.2.0"] {
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(matches!(
            f.install(&mut hub, Some(v)).unwrap(),
            Outcome::InstallerReady { .. }
        ));
    }
    let mut files: Vec<String> = std::fs::read_dir(f.root.join("downloads"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into())
        .collect();
    files.sort();
    assert_eq!(
        files,
        vec!["opensearch-1.2.0.msi", "opensearch-tools-1.0.0.msi"]
    );
}

#[cfg(windows)]
#[test]
fn start_menu_entry_follows_install_rollback_and_uninstall() {
    let f = Fixture::new();
    f.publish(&f.catalog(
        1,
        vec![
            f.release("1.0.0", Channel::Stable),
            f.release("1.1.0", Channel::Stable),
        ],
    ));
    let menu = f.root.parent().unwrap().join("menu");
    let mut hub = f.hub();
    hub.update_config("test", |c| {
        c.start_menu = true;
        c.shortcut_dir = Some(menu.clone());
        Ok(())
    })
    .unwrap();
    let out = f.install(&mut hub, Some("1.0.0")).unwrap();
    let Outcome::Installed { notes, .. } = out else {
        panic!()
    };
    assert!(notes.is_empty(), "{notes:?}");
    let lnk = menu.join("OpenSearch.lnk");
    let target = |hub: &Hub| {
        openhub_core::shortcut::target_of(&lnk)
            .unwrap()
            .to_string_lossy()
            .to_lowercase()
            .replace("\\\\?\\", "")
            == hub
                .entry_path("opensearch")
                .unwrap()
                .to_string_lossy()
                .to_lowercase()
                .replace("\\\\?\\", "")
    };
    assert!(target(&hub));
    f.install(&mut hub, Some("1.1.0")).unwrap();
    assert!(target(&hub));
    hub.rollback("opensearch").unwrap();
    assert!(target(&hub));
    hub.uninstall("opensearch").unwrap();
    assert!(!lnk.exists());
}

#[test]
fn a_different_catalogue_with_the_same_sequence_is_refused() {
    let f = Fixture::new();
    let first = f.catalog(3, vec![f.release("1.0.0", Channel::Stable)]);
    f.publish(&first);
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    f.publish(&first);
    hub.refresh(Utc::now()).unwrap();
    let mut other = f.catalog(3, vec![f.release("1.0.0", Channel::Stable)]);
    other.apps[0].summary = "changed".into();
    f.publish(&other);
    let e = hub.refresh(Utc::now()).unwrap_err();
    assert!(
        matches!(&e, Error::Signature(m) if m.contains("already accepted with different content")),
        "{e:?}"
    );
    assert_eq!(
        hub.catalog(Utc::now()).unwrap().catalog.apps[0].summary,
        "Local file search"
    );
    let mut next = other.clone();
    next.sequence = 4;
    f.publish(&next);
    hub.refresh(Utc::now()).unwrap();
}

#[test]
fn removing_a_key_never_lowers_the_threshold_silently() {
    use openhub_core::service::{configure, setup, Settings, SetupArgs};
    let f = Fixture::new();
    let second = generate_key();
    let k1 = encode_public(&f.key.verifying_key());
    let k2 = encode_public(&second.verifying_key());
    setup(
        &f.root,
        SetupArgs {
            source: f.repo.join("catalog.json").to_string_lossy().into(),
            keys: vec![
                serde_json::to_string(&k1).unwrap(),
                serde_json::to_string(&k2).unwrap(),
            ],
            root: None,
            threshold: 2,
            channel: Channel::Stable,
        },
    )
    .unwrap();
    let remove = || Settings {
        remove_key: Some(k2.key_id.clone()),
        ..Default::default()
    };
    let e = configure(&f.root, remove()).unwrap_err();
    assert!(
        matches!(&e, Error::Refused(m) if m.contains("lower the threshold first")),
        "{e:?}"
    );
    let hub = Hub::open(&f.root).unwrap();
    assert_eq!(
        (hub.config.trusted_keys.len(), hub.config.threshold),
        (2, 2)
    );
    configure(
        &f.root,
        Settings {
            threshold: Some(1),
            ..Default::default()
        },
    )
    .unwrap();
    configure(&f.root, remove()).unwrap();
    let hub = Hub::open(&f.root).unwrap();
    assert_eq!(
        (hub.config.trusted_keys.len(), hub.config.threshold),
        (1, 1)
    );
}

#[test]
fn a_bad_mirror_does_not_stop_the_next_source() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let bad = f.repo.join("mirror.json");
    let forged = f.catalog(9, vec![]).sign(&[&generate_key()]).unwrap();
    std::fs::write(&bad, serde_json::to_vec(&forged).unwrap()).unwrap();
    let sources = |order: [&Path; 2]| {
        order
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    };
    Hub::init(
        &f.root,
        Config {
            platform: PLAT.into(),
            ..Config::new(
                sources([&bad, &f.repo.join("catalog.json")]),
                vec![encode_public(&f.key.verifying_key())],
                1,
                Channel::Stable,
            )
        },
    )
    .unwrap();
    let mut hub = Hub::open(&f.root).unwrap();
    let cat = hub.refresh(Utc::now()).unwrap();
    assert_eq!(cat.sequence, 1);
    std::fs::remove_file(f.repo.join("catalog.json")).unwrap();
    let e = hub.refresh(Utc::now()).unwrap_err();
    assert!(matches!(e, Error::Signature(_)), "{e}");
}

#[test]
fn a_stray_file_in_the_app_folder_does_not_block_recovery() {
    let f = Fixture::new();
    f.publish(&f.catalog(
        1,
        vec![
            f.release("1.0.0", Channel::Stable),
            f.release("1.1.0", Channel::Stable),
        ],
    ));
    let mut hub = f.hub();
    f.install(&mut hub, Some("1.0.0")).unwrap();
    std::fs::write(f.root.join("apps/opensearch/.DS_Store"), b"x").unwrap();
    std::fs::write(f.root.join("apps/opensearch/.1.1.0.tmp"), b"x").unwrap();
    std::fs::write(
        f.root.join("pending.json"),
        r#"{"op":"install opensearch 1.1.0","app":"opensearch","version":"1.1.0","pid":1,"started":"2026-12-09T10:00:00Z"}"#,
    )
    .unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert!(!f.root.join("pending.json").exists());
    assert!(!f.root.join("apps/opensearch/.DS_Store").exists());
    assert_eq!(installed_version(&f).as_deref(), Some("1.0.0"));
    f.install(&mut hub, Some("1.1.0")).unwrap();
    assert_eq!(installed_version(&f).as_deref(), Some("1.1.0"));
}

#[test]
fn a_plan_from_an_older_catalogue_is_not_executed() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    let old = hub.catalog(Utc::now()).unwrap();
    let plan = hub.plan(&old.catalog, "opensearch", None).unwrap();
    f.publish(&f.catalog(2, vec![]));
    let mut other = Hub::open(&f.root).unwrap();
    other.refresh(Utc::now()).unwrap();
    let e = hub
        .execute(&plan, &old, &AtomicBool::new(false), |_, _| {})
        .unwrap_err();
    assert!(e.to_string().contains("plan again"), "{e}");
    assert_eq!(installed_version(&f), None);
}
