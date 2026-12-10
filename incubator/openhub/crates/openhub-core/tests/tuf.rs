use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use openhub_core::catalog::{encode_public, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::tuf::dev::{DevRepo, Options, Opts, Written};
use openhub_core::tuf::{CatalogDocument, Versions};
use openhub_core::*;
use semver::Version;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

mod support;
use support::*;

const PLAT: &str = "test-x86_64";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    File,
    Https,
}

struct Env {
    dir: tempfile::TempDir,
    mode: Mode,
    repo: DevRepo,
    site: Arc<Site>,
    pki: Pki,
    port: u16,
}

fn zip_bytes(v: &str) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        for (name, data) in [
            ("bin/app.sh", format!("#!/bin/sh\necho {v}\n").into_bytes()),
            ("README.txt", b"hello".to_vec()),
        ] {
            w.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(&data).unwrap();
        }
        w.finish().unwrap();
    }
    buf.into_inner()
}

fn v(r: u64, t: u64, s: u64, g: u64) -> Versions {
    Versions {
        root: r,
        timestamp: t,
        snapshot: s,
        targets: g,
    }
}

impl Env {
    fn new(mode: Mode) -> Env {
        Env::with(mode, Options::default())
    }

    fn with(mode: Mode, o: Options) -> Env {
        let dir = tempfile::tempdir().unwrap();
        let pki = Pki::new("OpenHub disposable test CA");
        let site = Arc::new(Site::default());
        let port = https_server(&pki.leaf(true, &[], false), site.clone());
        let public = dir.path().join("pub");
        let repo = DevRepo::create(&public, o).unwrap();
        *site.dir.lock().unwrap() = Some(public);
        std::fs::write(dir.path().join("ca.pem"), &pki.ca_pem).unwrap();
        Env {
            dir,
            mode,
            repo,
            site,
            pki,
            port,
        }
    }

    fn source(&self) -> String {
        self.source_of("repo")
    }

    fn source_of(&self, sub: &str) -> String {
        match self.mode {
            Mode::File => self.dir.path().join("pub").join(sub).display().to_string(),
            Mode::Https => format!("https://127.0.0.1:{}/{sub}", self.port),
        }
    }

    fn net(&self) -> Network {
        Network {
            proxy: "off".into(),
            ca_file: Some(self.dir.path().join("ca.pem")),
            attempts: 1,
            ..Network::default()
        }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("hub")
    }

    fn config(&self, sources: Vec<String>) -> Config {
        Config {
            platform: PLAT.into(),
            network: self.net(),
            ..Config::new(sources, vec![], 1, Channel::Stable)
        }
    }

    fn hub(&self) -> Hub {
        if self.root().join("config.json").exists() {
            return Hub::open(self.root()).unwrap();
        }
        Hub::init_tuf(
            self.root(),
            self.config(vec![self.source()]),
            &self.repo.root_bytes().unwrap(),
        )
        .unwrap()
    }

    fn release(&mut self, ver: &str) -> Release {
        let data = zip_bytes(ver);
        let name = format!("demo-{ver}.zip");
        self.repo.add_target(&name, &data).unwrap();
        Release {
            version: Version::parse(ver).unwrap(),
            channel: Channel::Stable,
            published: Utc::now(),
            notes: format!("release {ver}"),
            artifacts: vec![Artifact {
                platform: PLAT.into(),
                kind: ArtifactKind::Zip,
                url: name,
                size: data.len() as u64,
                sha256: sha256_hex(&data),
                entry: Some("bin/app.sh".into()),
                publisher: None,
            }],
        }
    }

    fn set_catalog(&mut self, releases: Vec<Release>) {
        let doc = CatalogDocument {
            schema: 2,
            issued: Utc::now() - Duration::hours(1),
            apps: vec![App {
                id: "demo".into(),
                name: "Demo".into(),
                category: "system".into(),
                summary: "test".into(),
                homepage: String::new(),
                license: "Apache-2.0".into(),
                releases,
            }],
        };
        self.repo
            .add_target("catalog.json", &serde_json::to_vec(&doc).unwrap())
            .unwrap();
    }

    fn publish(&mut self, versions: &[&str]) {
        let rels = versions.iter().map(|v| self.release(v)).collect();
        self.set_catalog(rels);
        self.repo.publish().unwrap();
    }

    fn saved(&self, role: &str) -> (Vec<u8>, Written) {
        (
            self.repo.current(role).unwrap(),
            self.repo.written[role].clone(),
        )
    }

    fn serve_old(&mut self, role: &str, old: &(Vec<u8>, Written)) {
        let name = self.repo.file_name(role, old.1.version);
        std::fs::write(self.repo.metadata_dir().join(name), &old.0).unwrap();
        self.repo.written.insert(role.into(), old.1.clone());
    }

    fn meta_file(&self, role: &str, version: u64) -> PathBuf {
        self.repo
            .metadata_dir()
            .join(self.repo.file_name(role, version))
    }

    fn catalog_file(&self) -> PathBuf {
        let t = &self.repo.targets["catalog.json"];
        let name = if self.repo.consistent {
            format!("{}.catalog.json", t.sha256)
        } else {
            "catalog.json".into()
        };
        self.repo.targets_dir().join(name)
    }
}

fn started(m: Mode) -> (Env, Hub) {
    let mut env = Env::new(m);
    env.publish(&["1.0.0"]);
    let mut hub = env.hub();
    installed(install(&mut hub, None).unwrap());
    (env, hub)
}

fn install(hub: &mut Hub, ver: Option<&str>) -> Result<Outcome> {
    hub.refresh(Utc::now())?;
    install_cached(hub, ver)
}

fn install_cached(hub: &mut Hub, ver: Option<&str>) -> Result<Outcome> {
    let v = hub.catalog(Utc::now())?;
    let plan = hub.plan(
        &v.catalog,
        "demo",
        ver.map(|x| Version::parse(x).unwrap()).as_ref(),
    )?;
    hub.execute(&plan, &v, &AtomicBool::new(false), |_, _| {})
}

fn installed(out: Outcome) -> PathBuf {
    match out {
        Outcome::Installed { path, .. } => path,
        o => panic!("{o:?}"),
    }
}

fn refused(e: Error) -> String {
    let m = match &e {
        Error::Metadata(m) | Error::Signature(m) => m.clone(),
        Error::Expired(_) => e.to_string(),
        other => panic!("expected a refusal, got {other:?}"),
    };
    eprintln!("refused: {m}");
    m
}

fn versions(hub: &Hub) -> Versions {
    hub.state.tuf.as_ref().unwrap().versions()
}

fn refuses(env: &Env, hub: &mut Hub, keep: Versions, needle: &str) -> String {
    let m = refused(hub.refresh(Utc::now()).unwrap_err());
    assert!(
        m.to_lowercase().contains(&needle.to_lowercase()),
        "{needle:?} not in {m:?}"
    );
    hub.reload().unwrap();
    assert_eq!(versions(hub), keep);
    let v = hub.catalog(Utc::now()).unwrap();
    assert_eq!(v.metadata, Some(keep));
    assert_eq!(v.catalog.sequence, keep.targets);
    let st = &hub.state.sources[&env.source()];
    assert!(st.error.is_some());
    assert!(st.verified.is_some());
    assert!(!env.root().join("tuf/work").exists());
    m
}

macro_rules! both {
    ($($name:ident),* $(,)?) => {
        mod file {
            $( #[test] fn $name() { super::$name(super::Mode::File) } )*
        }
        mod https {
            $( #[test] fn $name() { super::$name(super::Mode::Https) } )*
        }
    };
}

both!(
    installs_from_verified_metadata,
    plain_snapshots_work,
    wrong_signature_on_targets,
    wrong_signature_on_timestamp,
    wrong_signature_on_snapshot,
    targets_below_threshold,
    expired_timestamp,
    expired_snapshot,
    expired_targets,
    expired_root,
    expired_cache_is_not_used,
    rollback_of_timestamp,
    rollback_of_snapshot,
    rollback_of_targets,
    rollback_of_root,
    fast_forward_timestamp_recovers_after_key_rotation,
    fast_forward_snapshot_recovers_after_key_rotation,
    mix_and_match_targets,
    mix_and_match_without_hashes,
    mix_and_match_plain,
    invalid_metadata_keeps_last_trusted,
    tampered_cache_is_refused,
    root_rotation_chain,
    root_rotation_not_signed_by_old_root,
    root_rotation_not_signed_by_new_root,
    root_rotation_version_skip,
    oversized_metadata,
    catalogue_longer_than_signed,
    malicious_mirror_falls_back,
    catalogue_entry_differs_from_targets,
    catalogue_entry_not_in_targets,
    swapped_package_fails_checksum,
    migration_with_legacy_key,
    migration_without_legacy_signature_needs_explicit_trust,
    migration_enforces_legacy_threshold,
    consistency_snapshot_file_holds_another_version,
    consistency_targets_file_holds_another_version,
    consistency_snapshot_hash_pinned_by_timestamp,
    consistency_targets_bytes_pinned_by_snapshot,
    consistency_cached_roles_must_match_each_other,
    publisher_keys_restrict_targets_signers,
);

fn installs_from_verified_metadata(m: Mode) {
    let (env, mut hub) = started(m);
    assert_eq!(versions(&hub), v(1, 1, 1, 1));
    let st = hub.state.tuf.clone().unwrap();
    assert_eq!(st.source, env.source());
    assert!(st.consistent_snapshot);
    assert!(st.test_repository);
    assert_eq!(st.signed_by.len(), 2);
    assert_eq!(st.targets.threshold, 2);
    assert_eq!(
        std::fs::read(env.root().join("tuf/root.json")).unwrap(),
        env.repo.root_bytes().unwrap()
    );
    let rec = hub.state.installed["demo"]
        .current_artifact()
        .unwrap()
        .clone();
    assert_eq!(rec.metadata, Some(v(1, 1, 1, 1)));
    assert_eq!(rec.sequence, 1);
    assert!(rec.url.ends_with(".demo-1.0.0.zip"), "{}", rec.url);
    let again = Hub::open(env.root()).unwrap();
    let c = again.catalog(Utc::now()).unwrap();
    assert_eq!(c.catalog.apps[0].releases.len(), 1);
    assert_eq!(c.key_ids, st.signed_by);
    if m == Mode::Https {
        assert!(!env.site.requests("repo/metadata/timestamp.json").is_empty());
    }
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(1, 1, 1, 1));
}

fn plain_snapshots_work(m: Mode) {
    let mut env = Env::with(
        m,
        Options {
            consistent: false,
            ..Options::default()
        },
    );
    env.publish(&["1.0.0"]);
    let mut hub = env.hub();
    installed(install(&mut hub, None).unwrap());
    assert!(!hub.state.tuf.as_ref().unwrap().consistent_snapshot);
    let url = hub.state.installed["demo"]
        .current_artifact()
        .unwrap()
        .url
        .clone();
    assert!(
        url.replace('\\', "/").ends_with("/targets/demo-1.0.0.zip"),
        "{url}"
    );
    env.publish(&["1.0.0", "1.1.0"]);
    installed(install(&mut hub, None).unwrap());
    assert_eq!(versions(&hub), v(1, 2, 2, 2));
    assert_eq!(hub.state.installed["demo"].version, Version::new(1, 1, 0));
}

fn wrong_signature_on_targets(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.repo.new_key("attacker1");
    env.repo.new_key("attacker2");
    env.set_catalog(vec![]);
    env.repo
        .write_targets(Opts::signed_by(&["attacker1", "attacker2"]))
        .unwrap();
    env.repo.write_snapshot(Opts::default()).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "targets");
}

fn wrong_signature_on_timestamp(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.repo.new_key("attacker");
    env.publish(&["1.0.0", "1.1.0"]);
    env.repo
        .write_timestamp(Opts::signed_by(&["attacker"]))
        .unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "timestamp");
}

fn wrong_signature_on_snapshot(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.repo.new_key("attacker");
    env.set_catalog(vec![]);
    env.repo.write_targets(Opts::default()).unwrap();
    env.repo
        .write_snapshot(Opts::signed_by(&["attacker"]))
        .unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "snapshot");
}

fn targets_below_threshold(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.set_catalog(vec![]);
    env.repo
        .write_targets(Opts::signed_by(&["targets1"]))
        .unwrap();
    env.repo.write_snapshot(Opts::default()).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "signature threshold");
    let mut dup = Opts::signed_by(&["targets1", "targets1"]);
    dup.version = Some(3);
    env.repo.write_targets(dup).unwrap();
    env.repo.write_snapshot(Opts::default()).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "targets");
}

fn expired_timestamp(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.publish(&["1.0.0", "1.1.0"]);
    env.repo
        .write_timestamp(Opts::expires(Utc::now() - Duration::hours(1)))
        .unwrap();
    refuses(
        &env,
        &mut hub,
        v(1, 1, 1, 1),
        "timestamp metadata is expired",
    );
}

fn expired_snapshot(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.set_catalog(vec![]);
    env.repo.write_targets(Opts::default()).unwrap();
    env.repo
        .write_snapshot(Opts::expires(Utc::now() - Duration::hours(1)))
        .unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(
        &env,
        &mut hub,
        v(1, 1, 1, 1),
        "snapshot metadata is expired",
    );
}

fn expired_targets(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.set_catalog(vec![]);
    env.repo
        .write_targets(Opts::expires(Utc::now() - Duration::hours(1)))
        .unwrap();
    env.repo.write_snapshot(Opts::default()).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "targets metadata is expired");
}

fn expired_root(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.repo.root_version = 2;
    env.repo
        .write_root(None, Some(Utc::now() - Duration::hours(1)))
        .unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "root metadata is expired");
}

fn expired_cache_is_not_used(m: Mode) {
    let (_env, mut hub) = started(m);
    let later = Utc::now() + Duration::days(2);
    match hub.catalog(later) {
        Err(Error::Expired(t)) => assert!(t < later),
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("expired metadata was used"),
    }
    hub.catalog(Utc::now()).unwrap();
    hub.refresh(Utc::now()).unwrap();
}

fn rollback_of_timestamp(m: Mode) {
    let (mut env, mut hub) = started(m);
    let old = env.saved("timestamp");
    env.publish(&["1.0.0", "1.1.0"]);
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(1, 2, 2, 2));
    env.serve_old("timestamp", &old);
    refuses(&env, &mut hub, v(1, 2, 2, 2), "version 1 of timestamp");
    std::fs::remove_dir_all(env.root().join("tuf/datastore")).unwrap();
    refuses(&env, &mut hub, v(1, 2, 2, 2), "rollback refused");
}

fn rollback_of_snapshot(m: Mode) {
    let (mut env, mut hub) = started(m);
    let old = env.saved("snapshot");
    env.publish(&["1.0.0", "1.1.0"]);
    hub.refresh(Utc::now()).unwrap();
    env.serve_old("snapshot", &old);
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(&env, &mut hub, v(1, 2, 2, 2), "snapshot version 1");
    std::fs::remove_dir_all(env.root().join("tuf/datastore")).unwrap();
    refuses(&env, &mut hub, v(1, 2, 2, 2), "rollback refused");
}

fn rollback_of_targets(m: Mode) {
    let (mut env, mut hub) = started(m);
    let old = env.saved("targets");
    env.publish(&["1.0.0", "1.1.0"]);
    hub.refresh(Utc::now()).unwrap();
    env.serve_old("targets", &old);
    env.repo.write_snapshot(Opts::default()).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(&env, &mut hub, v(1, 2, 2, 2), "targets.json version 2");
    std::fs::remove_dir_all(env.root().join("tuf/datastore")).unwrap();
    refuses(&env, &mut hub, v(1, 2, 2, 2), "rollback refused");
}

fn rollback_of_root(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.repo.rotate("root", 3, 2, None).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(2, 1, 1, 1));
    std::fs::copy(env.repo.root_file(1), env.repo.root_file(3)).unwrap();
    refuses(&env, &mut hub, v(2, 1, 1, 1), "root");
}

fn fast_forward_timestamp_recovers_after_key_rotation(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.repo.write_timestamp(Opts::version(1000)).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(1, 1000, 1, 1));
    env.repo.write_timestamp(Opts::version(2)).unwrap();
    refuses(&env, &mut hub, v(1, 1000, 1, 1), "version 2 of timestamp");
    env.repo.rotate("timestamp", 1, 1, None).unwrap();
    env.repo.write_timestamp(Opts::version(1)).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(2, 1, 1, 1));
    assert!(hub.state.sources[&env.source()].error.is_none());
    installed(install_cached(&mut hub, Some("1.0.0")).unwrap());
}

fn fast_forward_snapshot_recovers_after_key_rotation(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.repo.write_snapshot(Opts::version(1000)).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(1, 2, 1000, 1));
    env.repo.write_snapshot(Opts::version(3)).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    refuses(&env, &mut hub, v(1, 2, 1000, 1), "snapshot version 3");
    env.repo.rotate("snapshot", 1, 1, None).unwrap();
    env.repo.write_snapshot(Opts::version(1)).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(2, 4, 1, 1));
}

fn mix_and_match_targets(m: Mode) {
    let (mut env, mut hub) = started(m);
    let old = env.saved("targets");
    env.publish(&["1.0.0", "1.1.0"]);
    std::fs::write(env.meta_file("targets", 2), &old.0).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "targets");
}

fn mix_and_match_without_hashes(m: Mode) {
    let (mut env, mut hub) = started(m);
    let old = env.saved("targets");
    env.set_catalog(vec![]);
    env.repo.write_targets(Opts::default()).unwrap();
    env.repo
        .write_snapshot(Opts {
            no_hashes: true,
            ..Opts::default()
        })
        .unwrap();
    env.repo
        .write_timestamp(Opts {
            no_hashes: true,
            ..Opts::default()
        })
        .unwrap();
    std::fs::write(env.meta_file("targets", 2), &old.0).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "version");
}

fn mix_and_match_plain(m: Mode) {
    let mut env = Env::with(
        m,
        Options {
            consistent: false,
            ..Options::default()
        },
    );
    env.publish(&["1.0.0"]);
    let mut hub = env.hub();
    installed(install(&mut hub, None).unwrap());
    let old_snapshot = env.saved("snapshot");
    env.publish(&["1.0.0", "1.1.0"]);
    std::fs::write(env.meta_file("snapshot", 2), &old_snapshot.0).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "snapshot");
}

fn invalid_metadata_keeps_last_trusted(m: Mode) {
    let (mut env, mut hub) = started(m);
    let first = hub.state.sources[&env.source()].verified.unwrap();
    env.publish(&["1.0.0", "1.1.0"]);
    std::fs::write(env.meta_file("snapshot", 2), b"{ not json").unwrap();
    let msg = refuses(&env, &mut hub, v(1, 1, 1, 1), "snapshot");
    let st = hub.state.sources[&env.source()].clone();
    assert_eq!(
        st.error.as_deref(),
        Some(format!("update metadata refused: {msg}").as_str())
    );
    assert_eq!(st.verified, Some(first));
    let c = hub.catalog(Utc::now()).unwrap();
    assert_eq!(c.catalog.apps[0].releases.len(), 1);
    assert!(hub
        .plan(&c.catalog, "demo", Some(&Version::new(1, 1, 0)))
        .is_err());
    hub.uninstall("demo").unwrap();
    installed(install_cached(&mut hub, None).unwrap());
    env.repo.write_snapshot(Opts::default()).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    installed(install(&mut hub, None).unwrap());
    assert_eq!(versions(&hub), v(1, 3, 3, 2));
    assert_eq!(hub.state.installed["demo"].version, Version::new(1, 1, 0));
    let st = &hub.state.sources[&env.source()];
    assert!(st.error.is_none());
    assert_eq!(st.metadata, Some(v(1, 3, 3, 2)));
}

fn tampered_cache_is_refused(m: Mode) {
    let (env, mut hub) = started(m);
    let cached = env.root().join("tuf/current/metadata");
    let f = std::fs::read_dir(&cached)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().ends_with("targets.json"))
        .unwrap();
    let text = std::fs::read_to_string(&f)
        .unwrap()
        .replace("demo-1.0.0.zip", "demo-6.6.6.zip");
    std::fs::write(&f, text).unwrap();
    let e = hub.catalog(Utc::now()).err().unwrap();
    refused(e);
    hub.refresh(Utc::now()).unwrap();
    hub.catalog(Utc::now()).unwrap();
    let tdir = env.root().join("tuf/current/targets");
    for e in std::fs::read_dir(&tdir).unwrap().flatten() {
        std::fs::write(
            e.path(),
            br#"{"schema":2,"issued":"2026-01-01T00:00:00Z","apps":[]}"#,
        )
        .unwrap();
    }
    refused(hub.catalog(Utc::now()).err().unwrap());
}

fn root_rotation_chain(m: Mode) {
    let (mut env, mut hub) = started(m);
    let before = hub.state.tuf.clone().unwrap().root.keys;
    env.repo.rotate("root", 3, 2, None).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(2, 1, 1, 1));
    let after = hub.state.tuf.clone().unwrap().root.keys;
    assert!(after.iter().all(|k| !before.contains(k)));
    env.repo.rotate("targets", 2, 2, None).unwrap();
    env.publish(&["1.0.0", "1.1.0"]);
    installed(install(&mut hub, None).unwrap());
    assert_eq!(versions(&hub), v(3, 2, 2, 2));
    assert_eq!(
        std::fs::read(env.root().join("tuf/root.json")).unwrap(),
        env.repo.read("root", 3).unwrap()
    );
    let fresh = env.dir.path().join("fresh");
    let mut other = Hub::init_tuf(
        &fresh,
        env.config(vec![env.source()]),
        &env.repo.root_bytes().unwrap(),
    )
    .unwrap();
    other.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&other), v(3, 2, 2, 2));
}

fn root_rotation_not_signed_by_old_root(m: Mode) {
    let (mut env, mut hub) = started(m);
    let new = env.repo.rotate("root", 3, 2, None).unwrap();
    env.repo.write_root(Some(new), None).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "root");
}

fn root_rotation_not_signed_by_new_root(m: Mode) {
    let (mut env, mut hub) = started(m);
    let old = env.repo.role_keys("root");
    env.repo.rotate("root", 3, 2, None).unwrap();
    env.repo.write_root(Some(old), None).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "root");
}

fn root_rotation_version_skip(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.repo.root_version = 3;
    env.repo.write_root(None, None).unwrap();
    std::fs::rename(env.repo.root_file(3), env.repo.root_file(2)).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "root");
}

fn oversized_metadata(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.publish(&["1.0.0", "1.1.0"]);
    let mut big = env.repo.current("timestamp").unwrap();
    big.extend(std::iter::repeat_n(b' ', 2 * 1024 * 1024));
    std::fs::write(env.meta_file("timestamp", 0), big).unwrap();
    let m = refused(hub.refresh(Utc::now()).unwrap_err());
    assert!(m.contains("Maximum size"), "{m}");
    assert_eq!(versions(&hub), v(1, 1, 1, 1));
}

fn catalogue_longer_than_signed(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.publish(&["1.0.0", "1.1.0"]);
    let f = env.catalog_file();
    let mut data = std::fs::read(&f).unwrap();
    data.extend_from_slice(b"                ");
    std::fs::write(&f, data).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "catalog.json");
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &to.join(e.file_name()));
        } else {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

fn malicious_mirror_falls_back(m: Mode) {
    let mut env = Env::new(m);
    env.publish(&["1.0.0"]);
    let mirror = env.dir.path().join("pub/mirror");
    copy_tree(&env.repo.repo_dir(), &mirror);
    let name = env.catalog_file().file_name().unwrap().to_owned();
    std::fs::write(
        mirror.join("targets").join(name),
        br#"{"schema":2,"issued":"2026-01-01T00:00:00Z","apps":[]}"#,
    )
    .unwrap();
    let mut hub = Hub::init_tuf(
        env.root(),
        env.config(vec![env.source_of("mirror"), env.source()]),
        &env.repo.root_bytes().unwrap(),
    )
    .unwrap();
    installed(install(&mut hub, None).unwrap());
    assert_eq!(hub.state.tuf.as_ref().unwrap().source, env.source());
    let bad = &hub.state.sources[&env.source_of("mirror")];
    eprintln!("mirror: {:?}", bad.error);
    assert!(bad.error.is_some());
    assert!(bad.verified.is_none());
    assert!(hub.state.sources[&env.source()].error.is_none());
}

fn catalogue_entry_differs_from_targets(m: Mode) {
    let (mut env, mut hub) = started(m);
    let mut r = env.release("1.1.0");
    r.artifacts[0].sha256 = sha256_hex(b"something else");
    let ok = env.release("1.0.0");
    env.set_catalog(vec![ok, r]);
    env.repo.publish().unwrap();
    refuses(
        &env,
        &mut hub,
        v(1, 1, 1, 1),
        "differs between the catalogue and the signed targets",
    );
}

fn catalogue_entry_not_in_targets(m: Mode) {
    let (mut env, mut hub) = started(m);
    let mut r = env.release("1.1.0");
    r.artifacts[0].url = "demo-unlisted.zip".into();
    env.set_catalog(vec![r]);
    env.repo.publish().unwrap();
    refuses(
        &env,
        &mut hub,
        v(1, 1, 1, 1),
        "is not listed in the signed targets",
    );
}

fn swapped_package_fails_checksum(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.publish(&["1.0.0", "1.1.0"]);
    let t = env.repo.targets["demo-1.1.0.zip"].clone();
    let f = env
        .repo
        .targets_dir()
        .join(format!("{}.demo-1.1.0.zip", t.sha256));
    let mut evil = zip_bytes("6.6.6");
    evil.resize(t.length as usize, 0);
    std::fs::write(&f, evil).unwrap();
    let e = install(&mut hub, None).unwrap_err();
    eprintln!("swapped: {e}");
    assert!(matches!(e, Error::Integrity(_)), "{e:?}");
    assert_eq!(hub.state.installed["demo"].version, Version::new(1, 0, 0));
}

struct Legacy {
    keys: Vec<SigningKey>,
}

impl Legacy {
    fn new(n: usize) -> Legacy {
        Legacy {
            keys: (0..n).map(|_| generate_key()).collect(),
        }
    }

    fn hub(&self, env: &Env, threshold: usize) -> Hub {
        let dir = env.dir.path().join("legacy");
        std::fs::create_dir_all(&dir).unwrap();
        let data = zip_bytes("1.0.0");
        std::fs::write(dir.join("demo-1.0.0.zip"), &data).unwrap();
        let cat = Catalog {
            schema: 1,
            sequence: 7,
            issued: Utc::now() - Duration::hours(1),
            expires: Utc::now() + Duration::days(30),
            apps: vec![App {
                id: "demo".into(),
                name: "Demo".into(),
                category: "system".into(),
                summary: "test".into(),
                homepage: String::new(),
                license: "Apache-2.0".into(),
                releases: vec![Release {
                    version: Version::new(1, 0, 0),
                    channel: Channel::Stable,
                    published: Utc::now(),
                    notes: String::new(),
                    artifacts: vec![Artifact {
                        platform: PLAT.into(),
                        kind: ArtifactKind::Zip,
                        url: "demo-1.0.0.zip".into(),
                        size: data.len() as u64,
                        sha256: sha256_hex(&data),
                        entry: Some("bin/app.sh".into()),
                        publisher: None,
                    }],
                }],
            }],
        };
        let refs: Vec<&SigningKey> = self.keys.iter().collect();
        std::fs::write(
            dir.join("catalog.json"),
            serde_json::to_vec(&cat.sign(&refs).unwrap()).unwrap(),
        )
        .unwrap();
        let mut hub = Hub::init(
            env.root(),
            Config {
                platform: PLAT.into(),
                network: env.net(),
                ..Config::new(
                    vec![dir.join("catalog.json").display().to_string()],
                    self.keys
                        .iter()
                        .map(|k| encode_public(&k.verifying_key()))
                        .collect(),
                    threshold,
                    Channel::Stable,
                )
            },
        )
        .unwrap();
        installed(install(&mut hub, None).unwrap());
        assert_eq!(hub.accepted_sequence(), 7);
        hub
    }

    fn options(&self, n: usize) -> Options {
        Options {
            root_keys: self.keys.iter().take(n).cloned().collect(),
            ..Options::default()
        }
    }
}

fn migration_with_legacy_key(m: Mode) {
    let legacy = Legacy::new(1);
    let mut env = Env::with(m, legacy.options(1));
    let mut hub = legacy.hub(&env, 1);
    let records = hub.state.installed.clone();
    env.repo.rotate("root", 3, 2, None).unwrap();
    env.publish(&["1.0.0", "2.0.0"]);
    let sw = hub.use_tuf(Some(&env.source()), None, Utc::now()).unwrap();
    assert!(!sw.explicit);
    assert_eq!(sw.root_version, 1);
    assert_eq!(
        sw.accepted_by,
        vec![encode_public(&legacy.keys[0].verifying_key()).key_id]
    );
    assert_eq!(sw.versions, v(2, 1, 1, 1));
    hub.reload().unwrap();
    assert_eq!(hub.config.format, Format::Tuf);
    assert_eq!(hub.config.urls(), vec![env.source()]);
    assert_eq!(hub.state.installed, records);
    assert!(!env.root().join("tuf.new").exists());
    let c = hub.catalog(Utc::now()).unwrap();
    assert_eq!(c.catalog.sequence, 1);
    installed(install_cached(&mut hub, None).unwrap());
    let inst = hub.state.installed["demo"].clone();
    assert_eq!(inst.version, Version::new(2, 0, 0));
    assert_eq!(inst.artifacts["1.0.0"], records["demo"].artifacts["1.0.0"]);
    assert_eq!(inst.artifacts["1.0.0"].metadata, None);
    assert_eq!(inst.artifacts["2.0.0"].metadata, Some(v(2, 1, 1, 1)));
    assert_eq!(hub.rollback("demo").unwrap(), Version::new(1, 0, 0));
    assert!(hub.entry_path("demo").unwrap().exists());
    let h = hub.history().unwrap();
    assert!(h.iter().any(|e| e.action == "trust" && e.ok), "{h:?}");
}

fn migration_without_legacy_signature_needs_explicit_trust(m: Mode) {
    let legacy = Legacy::new(1);
    let mut env = Env::new(m);
    let mut hub = legacy.hub(&env, 1);
    let config = std::fs::read(env.root().join("config.json")).unwrap();
    env.publish(&["1.0.0"]);
    let e = hub
        .use_tuf(Some(&env.source()), None, Utc::now())
        .unwrap_err();
    let msg = refused(e);
    assert!(msg.contains("trust the root file explicitly"), "{msg}");
    hub.reload().unwrap();
    assert_eq!(
        std::fs::read(env.root().join("config.json")).unwrap(),
        config
    );
    assert_eq!(hub.config.format, Format::Signed);
    assert!(hub.state.tuf.is_none());
    assert!(!env.root().join("tuf").exists());
    assert!(!env.root().join("tuf.new").exists());
    hub.catalog(Utc::now()).unwrap();
    let mut fake = env.repo.root_bytes().unwrap();
    fake[10] ^= 1;
    assert!(hub
        .use_tuf(Some(&env.source()), Some(&fake), Utc::now())
        .is_err());
    let sw = hub
        .use_tuf(
            Some(&env.source()),
            Some(&env.repo.root_bytes().unwrap()),
            Utc::now(),
        )
        .unwrap();
    assert!(sw.explicit);
    assert!(sw.accepted_by.is_empty());
    assert_eq!(hub.config.format, Format::Tuf);
}

fn migration_enforces_legacy_threshold(m: Mode) {
    let legacy = Legacy::new(2);
    let mut env = Env::with(m, legacy.options(1));
    let mut hub = legacy.hub(&env, 2);
    env.publish(&["1.0.0"]);
    let msg = refused(
        hub.use_tuf(Some(&env.source()), None, Utc::now())
            .unwrap_err(),
    );
    assert!(msg.contains("not signed by 2"), "{msg}");
    drop(hub);
    let mut env2 = Env::with(m, legacy.options(2));
    let mut hub2 = legacy.hub(&env2, 2);
    env2.publish(&["1.0.0"]);
    let sw = hub2
        .use_tuf(Some(&env2.source()), None, Utc::now())
        .unwrap();
    assert_eq!(sw.accepted_by.len(), 2);
    assert!(env.root().join("config.json").exists());
}

#[test]
fn https_with_an_unknown_ca_is_refused() {
    let mut env = Env::new(Mode::Https);
    env.publish(&["1.0.0"]);
    let mut hub = Hub::init_tuf(
        env.root(),
        Config {
            network: Network {
                ca_file: None,
                roots: Roots::System,
                ..env.net()
            },
            ..env.config(vec![env.source()])
        },
        &env.repo.root_bytes().unwrap(),
    )
    .unwrap();
    let e = hub.refresh(Utc::now()).unwrap_err();
    eprintln!("unknown CA: {e}");
    assert!(matches!(e, Error::Network(_)), "{e:?}");
    assert!(hub.state.tuf.is_none());
    assert!(env.site.log.lock().unwrap().is_empty());
}

#[test]
fn migration_over_https_with_an_unknown_ca_is_refused() {
    let legacy = Legacy::new(1);
    let mut env = Env::with(Mode::Https, legacy.options(1));
    env.publish(&["1.0.0"]);
    let mut hub = legacy.hub(&env, 1);
    hub.update_config("test", |c| {
        c.network.ca_file = None;
        Ok(())
    })
    .unwrap();
    let e = hub
        .use_tuf(Some(&env.source()), None, Utc::now())
        .unwrap_err();
    assert!(matches!(e, Error::Network(_)), "{e:?}");
    assert_eq!(hub.config.format, Format::Signed);
}

#[test]
fn tuf_metadata_through_a_connect_proxy() {
    let mut env = Env::new(Mode::Https);
    env.publish(&["1.0.0"]);
    let (pport, log) = proxy(None, false);
    let mut hub = Hub::init_tuf(
        env.root(),
        Config {
            network: Network {
                proxy: format!("http://127.0.0.1:{pport}"),
                ..env.net()
            },
            ..env.config(vec![env.source()])
        },
        &env.repo.root_bytes().unwrap(),
    )
    .unwrap();
    installed(install(&mut hub, None).unwrap());
    let seen = log.lock().unwrap().clone();
    assert!(!seen.is_empty());
    assert!(seen.iter().all(|t| *t == format!("127.0.0.1:{}", env.port)));
    let _ = &env.pki;
}

#[test]
fn a_non_tuf_address_is_reported() {
    let mut env = Env::new(Mode::Https);
    env.publish(&["1.0.0"]);
    let legacy = Legacy::new(1);
    let mut hub = legacy.hub(&env, 1);
    let e = hub
        .use_tuf(Some(&env.source_of("nothing")), None, Utc::now())
        .unwrap_err();
    assert!(matches!(e, Error::NotFound(_)), "{e:?}");
    assert!(e.to_string().contains("is this a TUF repository"), "{e}");
    assert!(hub.state.sources[&env.source_of("nothing")].error.is_some());
}

#[test]
fn signed_format_cannot_be_initialised_without_root() {
    let env = Env::new(Mode::File);
    let mut c = env.config(vec![env.source()]);
    c.format = Format::Tuf;
    assert!(Hub::init(env.root(), c).is_err());
    let bad = Hub::init_tuf(env.root(), env.config(vec![env.source()]), b"{}");
    assert!(bad.is_err());
    assert!(!env.root().join("config.json").exists());
}

fn consistency_snapshot_file_holds_another_version(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.set_catalog(vec![]);
    env.repo.write_targets(Opts::default()).unwrap();
    env.repo.write_snapshot(Opts::version(2)).unwrap();
    env.repo
        .write_timestamp(Opts {
            no_hashes: true,
            ..Opts::default()
        })
        .unwrap();
    env.repo.write_snapshot(Opts::version(3)).unwrap();
    let three = std::fs::read(env.meta_file("snapshot", 3)).unwrap();
    std::fs::write(env.meta_file("snapshot", 2), three).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "version");
}

fn consistency_targets_file_holds_another_version(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.set_catalog(vec![]);
    env.repo.write_targets(Opts::version(2)).unwrap();
    env.repo
        .write_snapshot(Opts {
            no_hashes: true,
            ..Opts::default()
        })
        .unwrap();
    env.repo
        .write_timestamp(Opts {
            no_hashes: true,
            ..Opts::default()
        })
        .unwrap();
    env.repo.write_targets(Opts::version(3)).unwrap();
    let three = std::fs::read(env.meta_file("targets", 3)).unwrap();
    std::fs::write(env.meta_file("targets", 2), three).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "version");
}

fn consistency_snapshot_hash_pinned_by_timestamp(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.publish(&["1.0.0", "1.1.0"]);
    let pinned = env.saved("snapshot");
    env.repo
        .write_snapshot(Opts {
            version: Some(pinned.1.version),
            expires: Some(Utc::now() + Duration::days(3)),
            ..Opts::default()
        })
        .unwrap();
    let other = std::fs::read(env.meta_file("snapshot", pinned.1.version)).unwrap();
    assert_ne!(
        other, pinned.0,
        "a validly signed snapshot with the same version"
    );
    env.repo.written.insert("snapshot".into(), pinned.1.clone());
    refuses(&env, &mut hub, v(1, 1, 1, 1), "snapshot");
}

fn consistency_targets_bytes_pinned_by_snapshot(m: Mode) {
    let (mut env, mut hub) = started(m);
    env.publish(&["1.0.0", "1.1.0"]);
    let f = env.meta_file("targets", 2);
    let mut bytes = std::fs::read(&f).unwrap();
    bytes.extend_from_slice(b"\n\n");
    std::fs::write(&f, bytes).unwrap();
    refuses(&env, &mut hub, v(1, 1, 1, 1), "targets");
}

fn consistency_cached_roles_must_match_each_other(m: Mode) {
    let (mut env, mut hub) = started(m);
    let old_targets = std::fs::read(
        env.root()
            .join("tuf/current/metadata")
            .join(env.repo.file_name("targets", 1)),
    )
    .unwrap();
    env.publish(&["1.0.0", "1.1.0"]);
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(1, 2, 2, 2));
    let cached = env
        .root()
        .join("tuf/current/metadata")
        .join(env.repo.file_name("targets", 2));
    std::fs::write(&cached, &old_targets).unwrap();
    let e = hub.catalog(Utc::now()).err().unwrap();
    assert!(matches!(e, Error::Metadata(_)), "{e:?}");
    let o = openhub_core::view::overview(&hub, Utc::now());
    assert!(!o.freshness.can_install);
    assert!(install_cached(&mut hub, Some("1.1.0")).is_err());
    hub.refresh(Utc::now()).unwrap();
    assert_eq!(versions(&hub), v(1, 2, 2, 2));
    let c = hub.catalog(Utc::now()).unwrap();
    assert_eq!(c.catalog.apps[0].releases.len(), 2);
}

fn publisher_keys_restrict_targets_signers(m: Mode) {
    let (mut env, mut hub) = started(m);
    let st = hub.state.tuf.clone().unwrap();
    assert_eq!(st.signed_by.len(), 2);
    let spare: Vec<String> = st
        .targets
        .keys
        .iter()
        .filter(|k| !st.signed_by.contains(k))
        .cloned()
        .collect();
    assert_eq!(spare.len(), 1);
    hub.update_config("test", |c| {
        c.publisher_keys
            .insert("demo".into(), vec![spare[0].clone()]);
        Ok(())
    })
    .unwrap();
    env.publish(&["1.0.0", "1.1.0"]);
    let e = install(&mut hub, Some("1.1.0")).unwrap_err();
    assert_eq!(e.code(), "OH-PUBLISHER", "{e}");
    assert_eq!(hub.state.installed["demo"].version, Version::new(1, 0, 0));
    let names = env.repo.role_keys("targets");
    env.repo
        .write_targets(Opts::signed_by(&[&names[0], &names[2]]))
        .unwrap();
    env.repo.write_snapshot(Opts::default()).unwrap();
    env.repo.write_timestamp(Opts::default()).unwrap();
    installed(install(&mut hub, Some("1.1.0")).unwrap());
    let rec = hub.state.installed["demo"].current_artifact().unwrap();
    match &rec.publisher_keys {
        Some(PublisherKeys::Allowed { keys, .. }) => assert_eq!(keys, &spare),
        o => panic!("{o:?}"),
    }
}

#[test]
fn offline_over_https_keeps_the_last_verified_metadata() {
    let (env, mut hub) = started(Mode::Https);
    hub.update_config("test", |c| {
        c.sources = vec![
            SourceConfig::new("Unreachable", "https://127.0.0.1:1/repo"),
            SourceConfig {
                enabled: false,
                ..SourceConfig::new("Primary", &env.source())
            },
        ];
        Ok(())
    })
    .unwrap();
    let e = hub.refresh(Utc::now()).unwrap_err();
    assert_eq!(e.code(), "OH-NETWORK", "{e}");
    let o = openhub_core::view::overview(&hub, Utc::now());
    assert_eq!(o.freshness.state, openhub_core::view::Fresh::Offline);
    assert!(o.freshness.can_install);
    assert_eq!(
        o.freshness.verified_at,
        Some(hub.state.tuf.as_ref().unwrap().verified_at)
    );
    assert_eq!(o.apps.len(), 1);
    assert_eq!(
        o.source_status[0].status.as_ref().unwrap().code.as_deref(),
        Some("OH-NETWORK")
    );
    let later = Utc::now() + Duration::days(2);
    let o = openhub_core::view::overview(&hub, later);
    assert_eq!(o.freshness.state, openhub_core::view::Fresh::Expired);
    assert!(!o.freshness.can_install);
    assert!(o.apps[0].installed.is_some() && !o.apps[0].in_catalog);
}

#[test]
fn controlled_test_catalogue_over_https() {
    use openhub_core::tuf::sample;
    let dir = tempfile::tempdir().unwrap();
    let info = sample::build(&dir.path().join("cat")).unwrap();
    assert_eq!(info.apps.len(), 5);
    let pki = Pki::new("OpenHub disposable test CA");
    let site = Arc::new(Site::default());
    let port = https_server(&pki.leaf(true, &[], false), site.clone());
    *site.dir.lock().unwrap() = Some(dir.path().join("cat"));
    std::fs::write(dir.path().join("ca.pem"), &pki.ca_pem).unwrap();
    let net = Network {
        proxy: "off".into(),
        ca_file: Some(dir.path().join("ca.pem")),
        attempts: 1,
        ..Network::default()
    };
    let hub_at = |name: &str, repo: &str, root_file: &str| {
        Hub::init_tuf(
            dir.path().join(name),
            Config {
                network: net.clone(),
                ..Config::new(
                    vec![format!("https://127.0.0.1:{port}/{repo}")],
                    vec![],
                    1,
                    Channel::Stable,
                )
            },
            &std::fs::read(root_file).unwrap(),
        )
        .unwrap()
    };
    let mut hub = hub_at("hub", "valid/repo", &info.root_file);
    let cat = hub.refresh(Utc::now()).unwrap();
    assert_eq!(cat.apps.len(), 5);
    assert!(hub.state.tuf.as_ref().unwrap().test_repository);
    let v = hub.catalog(Utc::now()).unwrap();
    let run = |hub: &mut Hub, id: &str, ver: Option<&str>| {
        let v = hub.catalog(Utc::now()).unwrap();
        let plan = hub
            .plan(
                &v.catalog,
                id,
                ver.map(|x| Version::parse(x).unwrap()).as_ref(),
            )
            .unwrap();
        hub.execute(&plan, &v, &AtomicBool::new(false), |_, _| {})
    };
    installed(run(&mut hub, "sample-notes", Some("1.0.0")).unwrap());
    assert_eq!(hub.updates(&v.catalog).len(), 1);
    assert_eq!(hub.updates(&v.catalog)[0].available, Version::new(1, 1, 0));
    let c = hub.check_files("sample-notes", true, Utc::now()).unwrap();
    assert_eq!((c.state, c.files), (FilesState::Intact, 3));
    let e = run(&mut hub, "sample-tampered", None).unwrap_err();
    assert_eq!(e.code(), "OH-INTEGRITY", "{e}");
    assert!(!hub.state.installed.contains_key("sample-tampered"));
    match run(&mut hub, "sample-installer", None).unwrap() {
        Outcome::InstallerReady { path, .. } => {
            assert!(path.starts_with(dir.path().join("hub/downloads")));
            assert!(!dir.path().join("hub/apps/sample-installer").exists());
        }
        o => panic!("{o:?}"),
    }
    sample::publish_update(&dir.path().join("cat"), "sample-tools", "0.3.0").unwrap();
    let cat = hub.refresh(Utc::now()).unwrap();
    let tools = cat.app("sample-tools").unwrap();
    assert_eq!(
        tools
            .latest(Channel::Stable, &hub.config.platform)
            .unwrap()
            .version,
        Version::new(0, 3, 0)
    );
    let until = sample::expire_timestamp(&dir.path().join("cat"), 2).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert!(hub.catalog(Utc::now()).is_ok());
    while Utc::now() <= until {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let later = Utc::now();
    assert_eq!(
        hub.catalog(later).err().map(|e| e.code()),
        Some("OH-EXPIRED")
    );
    let e = hub.refresh(later).unwrap_err();
    assert!(e.to_string().contains("expired"), "{e}");
    assert_eq!(
        hub.catalog(Utc::now()).err().map(|e| e.code()),
        Some("OH-EXPIRED")
    );
    let o = openhub_core::view::overview(&hub, Utc::now());
    assert_eq!(o.freshness.state, openhub_core::view::Fresh::Expired);
    assert!(!o.freshness.can_install);

    let mut old = hub_at("hub-expired", "expired/repo", &info.expired_root_file);
    let e = old.refresh(Utc::now()).unwrap_err();
    assert_eq!(e.code(), "OH-METADATA", "{e}");
    assert!(e.to_string().to_lowercase().contains("expired"), "{e}");
    assert!(old.catalog(Utc::now()).is_err());
    let size: u64 = walk(&dir.path().join("cat"));
    assert!(size < 1024 * 1024, "controlled catalogue is {size} bytes");
}

fn walk(p: &Path) -> u64 {
    std::fs::read_dir(p)
        .unwrap()
        .flatten()
        .map(|e| {
            if e.file_type().unwrap().is_dir() {
                walk(&e.path())
            } else {
                e.metadata().unwrap().len()
            }
        })
        .sum()
}
