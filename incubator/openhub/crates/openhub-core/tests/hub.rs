use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use openhub_core::catalog::{encode_public, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::*;
use semver::Version;
use std::io::Write;
use std::path::{Path, PathBuf};

const PLAT: &str = "test-x86_64";

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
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
        Fixture { repo, root, key: generate_key(), _dir: dir }
    }

    fn artifact(&self, name: &str, data: &[u8], kind: ArtifactKind, entry: Option<&str>) -> Artifact {
        std::fs::write(self.repo.join(name), data).unwrap();
        Artifact {
            platform: PLAT.into(),
            kind,
            url: name.into(),
            size: data.len() as u64,
            sha256: sha256_hex(data),
            entry: entry.map(Into::into),
        }
    }

    fn release(&self, v: &str, ch: Channel) -> Release {
        let data = zip_bytes(&[("bin/app.sh", format!("#!/bin/sh\necho {v}\n").as_bytes()), ("README.txt", b"hello")]);
        Release {
            version: Version::parse(v).unwrap(),
            channel: ch,
            published: Utc::now(),
            notes: format!("release {v}"),
            artifacts: vec![self.artifact(&format!("search-{v}.zip"), &data, ArtifactKind::Zip, Some("bin/app.sh"))],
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
        std::fs::write(self.repo.join("catalog.json"), serde_json::to_vec(s).unwrap()).unwrap();
    }

    fn hub(&self) -> Hub {
        if !self.root.join("config.json").exists() {
            Hub::init(
                &self.root,
                Config {
                    sources: vec![self.repo.join("catalog.json").to_string_lossy().into()],
                    trusted_keys: vec![encode_public(&self.key.verifying_key())],
                    threshold: 1,
                    channel: Channel::Stable,
                    platform: PLAT.into(),
                },
            )
            .unwrap();
        }
        Hub::open(&self.root).unwrap()
    }

    fn install(&self, hub: &mut Hub, v: Option<&str>) -> Result<Outcome> {
        hub.refresh(Utc::now())?;
        let (cat, src) = hub.catalog(Utc::now())?;
        let plan = hub.plan(&cat, "opensearch", v.map(|x| Version::parse(x).unwrap()).as_ref())?;
        hub.execute(&plan, &src, |_, _| {})
    }
}

fn policy(trusted: &[TrustedKey]) -> VerifyPolicy<'_> {
    VerifyPolicy { trusted, threshold: 1, now: Utc::now(), min_sequence: 0 }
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
    let t2 = [encode_public(&f.key.verifying_key()), encode_public(&other.verifying_key())];
    let p = VerifyPolicy { trusted: &t2, threshold: 2, now: Utc::now(), min_sequence: 0 };
    assert!(matches!(s.verify(&p), Err(Error::Signature(_))));

    let both = f.catalog(1, vec![]).sign(&[&f.key, &other]).unwrap();
    assert!(both.verify(&p).is_ok());

    let dup = SignedCatalog { payload: s.payload.clone(), signatures: vec![s.signatures[0].clone(), s.signatures[0].clone()] };
    assert!(matches!(dup.verify(&p), Err(Error::Signature(_))), "the same key must not count twice");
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
    assert!(matches!(cat.sign(&[&f.key]).unwrap().verify(&policy(&t)), Err(Error::Expired(_))));
}

#[test]
fn older_catalogue_sequence_is_refused() {
    let f = Fixture::new();
    f.publish(&f.catalog(5, vec![f.release("1.0.0", Channel::Stable)]));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    f.publish(&f.catalog(4, vec![f.release("0.9.0", Channel::Stable)]));
    assert!(matches!(hub.refresh(Utc::now()), Err(Error::Rollback { got: 4, seen: 5 })));
    let hub2 = Hub::open(&f.root).unwrap();
    assert_eq!(hub2.state.seen_sequence, 5, "accepted sequence is persisted");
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
    let Outcome::Installed { path } = out else { panic!() };
    assert!(path.join("bin/app.sh").is_file());
    assert_eq!(hub.state.installed["opensearch"].version, Version::new(1, 0, 0));

    f.publish(&f.catalog(2, vec![f.release("1.0.0", Channel::Stable), f.release("1.1.0", Channel::Stable)]));
    hub.refresh(Utc::now()).unwrap();
    let (cat, _) = hub.catalog(Utc::now()).unwrap();
    let ups = hub.updates(&cat);
    assert_eq!(ups.len(), 1);
    assert_eq!(ups[0].available, Version::new(1, 1, 0));
    let plan = hub.plan(&cat, "opensearch", None).unwrap();
    assert_eq!(plan.action, Action::Update);
    f.install(&mut hub, None).unwrap();
    assert_eq!(hub.state.installed["opensearch"].version, Version::new(1, 1, 0));
    assert_eq!(hub.state.installed["opensearch"].previous, vec![Version::new(1, 0, 0)]);
    assert!(hub.updates(&hub.catalog(Utc::now()).unwrap().0).is_empty());

    let entry = hub.entry_path("opensearch").unwrap();
    assert!(entry.ends_with("1.1.0/bin/app.sh"));

    assert_eq!(hub.rollback("opensearch").unwrap(), Version::new(1, 0, 0));
    assert!(hub.entry_path("opensearch").unwrap().ends_with("1.0.0/bin/app.sh"));
    assert_eq!(hub.state.installed["opensearch"].previous, vec![Version::new(1, 1, 0)]);

    let reopened = Hub::open(&f.root).unwrap();
    assert_eq!(reopened.state.installed["opensearch"].version, Version::new(1, 0, 0));

    hub.uninstall("opensearch").unwrap();
    assert!(!f.root.join("apps/opensearch").exists());
    assert!(hub.state.installed.is_empty());

    let actions: Vec<_> = hub.history().unwrap().into_iter().map(|e| (e.action, e.ok)).collect();
    assert_eq!(
        actions,
        vec![("install".into(), true), ("update".into(), true), ("rollback".into(), true), ("uninstall".into(), true)]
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
    assert_eq!(std::fs::read_dir(f.root.join("staging")).unwrap().count(), 0, "partial download removed");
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
    assert!(matches!(f.install(&mut hub, None), Err(Error::Integrity(_))));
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
    assert!(!f.root.join("escaped.txt").exists() && !f.root.parent().unwrap().join("escaped.txt").exists());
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
    assert!(matches!(f.install(&mut hub, None), Err(Error::Integrity(_))));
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
    let Outcome::InstallerReady { path } = out else { panic!("{out:?}") };
    assert_eq!(std::fs::read(path).unwrap(), b"not really an msi");
    assert!(hub.state.installed.is_empty(), "an installer that was not run is not recorded as installed");
    assert_eq!(hub.history().unwrap()[0].action, "download");
}

#[test]
fn channels_filter_releases() {
    let f = Fixture::new();
    f.publish(&f.catalog(1, vec![f.release("1.0.0", Channel::Stable), f.release("1.1.0-beta.1", Channel::Experimental)]));
    let mut hub = f.hub();
    hub.refresh(Utc::now()).unwrap();
    let (cat, _) = hub.catalog(Utc::now()).unwrap();
    assert_eq!(hub.plan(&cat, "opensearch", None).unwrap().release.version, Version::new(1, 0, 0));
    hub.config.channel = Channel::Experimental;
    assert_eq!(hub.plan(&cat, "opensearch", None).unwrap().release.version, Version::parse("1.1.0-beta.1").unwrap());
    hub.config.platform = "other-arm64".into();
    assert!(matches!(hub.plan(&cat, "opensearch", None), Err(Error::NotFound(_))));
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
    assert_eq!(inst.previous, vec![Version::new(1, 1, 0), Version::new(1, 2, 0)]);
    let dirs: Vec<_> = std::fs::read_dir(f.root.join("apps/opensearch")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(dirs.len(), 3);
    assert!(!f.root.join("apps/opensearch/1.0.0").exists());
}

#[test]
fn unsigned_source_schemes_are_refused() {
    assert!(Source::parse("http://example.org/catalog.json").is_err());
    assert!(Source::parse("ftp://example.org/catalog.json").is_err());
    let base = Source::parse("https://github.com/o/r/releases/download/catalog/catalog.json").unwrap();
    assert_eq!(
        base.resolve("app-1.0.0.zip").unwrap(),
        Source::Https("https://github.com/o/r/releases/download/catalog/app-1.0.0.zip".into())
    );
    assert!(base.resolve("http://evil/x.zip").is_err());
    let local = Source::parse("/media/usb/catalog.json").unwrap();
    assert_eq!(local.resolve("a.zip").unwrap(), Source::Local(Path::new("/media/usb/a.zip").into()));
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
    let mut other = f.catalog(1, vec![f.release("9.9.9", Channel::Stable)]).sign(&[&generate_key()]).unwrap();
    other.signatures = v["signed"]["signatures"].as_array().unwrap().iter().map(|s| serde_json::from_value(s.clone()).unwrap()).collect();
    v["signed"] = serde_json::to_value(&other).unwrap();
    std::fs::write(&p, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(matches!(Hub::open(&f.root).unwrap().catalog(Utc::now()), Err(Error::Signature(_))));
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
    f.publish(&f.catalog(2, vec![f.release("1.0.0", Channel::Stable), f.release("1.1.0", Channel::Stable)]));
    hub.refresh(Utc::now()).unwrap();
    let o = view::overview(&hub, Utc::now());
    assert_eq!(o.sequence, Some(2));
    assert!(o.error.is_none());
    let a = &o.apps[0];
    assert_eq!(a.installed.as_ref().unwrap().version, Version::new(1, 0, 0));
    assert_eq!(a.latest.as_ref().unwrap().version, Version::new(1, 1, 0));
    assert!(a.update && a.can_launch && !a.can_rollback);
    assert_eq!(a.releases.iter().map(|r| r.version.to_string()).collect::<Vec<_>>(), ["1.1.0", "1.0.0"]);
}
