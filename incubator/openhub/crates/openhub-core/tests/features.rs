use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use openhub_core::catalog::{encode_public, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::queue::{self, ItemState};
use openhub_core::service::{self, Settings};
use openhub_core::view::{overview, Fresh};
use openhub_core::*;
use semver::Version;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

const PLAT: &str = "test-x86_64";

fn zip_bytes(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        for (name, data) in files {
            w.start_file(
                *name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }
    buf.into_inner()
}

struct Fx {
    dir: tempfile::TempDir,
    repo: PathBuf,
    root: PathBuf,
    key: SigningKey,
    seq: u64,
}

impl Fx {
    fn new() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        Fx {
            root: dir.path().join("hub"),
            repo,
            dir,
            key: generate_key(),
            seq: 0,
        }
    }

    fn release(&self, id: &str, v: &str, big: bool) -> Release {
        let mut files = vec![
            ("bin/app.sh", format!("#!/bin/sh\necho {v}\n").into_bytes()),
            ("README.txt", format!("readme {v}").into_bytes()),
            ("data/a.txt", b"aaaa".to_vec()),
        ];
        if big {
            files.push((
                "data/big.bin",
                (0..2_000_000u32).map(|i| (i % 251) as u8).collect(),
            ));
        }
        let data = zip_bytes(&files);
        let name = format!("{id}-{v}.zip");
        std::fs::write(self.repo.join(&name), &data).unwrap();
        Release {
            version: Version::parse(v).unwrap(),
            channel: Channel::Stable,
            published: Utc::now() - Duration::days(1),
            notes: format!("notes {v}"),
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

    fn publish(&mut self, apps: &[(&str, &[&str])]) {
        self.publish_with(apps, false)
    }

    fn publish_with(&mut self, apps: &[(&str, &[&str])], big: bool) {
        self.seq += 1;
        let cat = Catalog {
            schema: 1,
            sequence: self.seq,
            issued: Utc::now() - Duration::hours(1),
            expires: Utc::now() + Duration::days(30),
            apps: apps
                .iter()
                .map(|(id, vs)| App {
                    id: id.to_string(),
                    name: format!("App {id}"),
                    category: "system".into(),
                    summary: "test".into(),
                    homepage: String::new(),
                    license: "MIT".into(),
                    releases: vs.iter().map(|v| self.release(id, v, big)).collect(),
                })
                .collect(),
        };
        std::fs::write(
            self.repo.join("catalog.json"),
            serde_json::to_vec(&cat.sign(&[&self.key]).unwrap()).unwrap(),
        )
        .unwrap();
    }

    fn source(&self) -> String {
        self.repo.join("catalog.json").to_string_lossy().into()
    }

    fn hub(&self) -> Hub {
        if !self.root.join("config.json").exists() {
            Hub::init(
                &self.root,
                Config {
                    platform: PLAT.into(),
                    ..Config::new(
                        vec![self.source()],
                        vec![encode_public(&self.key.verifying_key())],
                        1,
                        Channel::Stable,
                    )
                },
            )
            .unwrap();
        }
        let mut h = Hub::open(&self.root).unwrap();
        h.refresh(Utc::now()).unwrap();
        h
    }

    fn key_id(&self) -> String {
        encode_public(&self.key.verifying_key()).key_id
    }
}

fn install(hub: &mut Hub, id: &str, v: Option<&str>) -> Result<Outcome> {
    let c = hub.catalog(Utc::now())?;
    let plan = hub.plan(
        &c.catalog,
        id,
        v.map(|x| Version::parse(x).unwrap()).as_ref(),
    )?;
    hub.execute(&plan, &c, &AtomicBool::new(false), |_, _| {})
}

#[test]
fn error_codes_are_unique_and_explained_without_secrets() {
    let mut seen = std::collections::BTreeSet::new();
    for c in openhub_core::error::CODES {
        assert!(c.starts_with("OH-"), "{c}");
        assert!(seen.insert(c), "duplicate {c}");
    }
    let samples = [
        Error::Invalid("x".into()),
        Error::Signature("x".into()),
        Error::Expired(Utc::now()),
        Error::Rollback { got: 1, seen: 2 },
        Error::Metadata("x".into()),
        Error::Integrity("x".into()),
        Error::Publisher("x".into()),
        Error::NotFound("x".into()),
        Error::Refused("x".into()),
        Error::Busy("x".into()),
        Error::Cancelled,
        Error::Launch("x".into()),
        Error::Network("x".into()),
        Error::Io(std::io::Error::other("x")),
    ];
    for e in &samples {
        assert!(seen.contains(e.code()), "{} not listed", e.code());
    }
    let e = Error::Invalid(
        "proxy must be system, off or an http:// address, got ftp://alice:s3cret@proxy.example:3128"
            .into(),
    );
    let i = e.info();
    assert_eq!(i.code, "OH-INVALID");
    assert!(
        !i.message.contains("s3cret") && !i.message.contains("alice"),
        "{}",
        i.message
    );
    assert!(
        i.message.contains("ftp://***@proxy.example:3128"),
        "{}",
        i.message
    );
    let t = openhub_core::error::redact("GET https://host/x?token=abc123&a=1 failed");
    assert!(!t.contains("abc123"), "{t}");
    assert!(Error::Network("x".into()).info().retryable);
    assert!(!Error::Integrity("x".into()).info().retryable);
}

#[test]
fn proxy_credentials_never_reach_the_overview_error_or_source_status() {
    let mut f = Fx::new();
    f.publish(&[("demo", &["1.0.0"])]);
    let _ = f.hub();
    let mut c: Config =
        serde_json::from_slice(&std::fs::read(f.root.join("config.json")).unwrap()).unwrap();
    c.sources = vec![SourceConfig::new(
        "remote",
        "https://127.0.0.1:1/catalog.json",
    )];
    c.network.proxy = "http://bob:hunter2@127.0.0.1:1".into();
    c.network.attempts = 1;
    c.network.connect_timeout_secs = 2;
    std::fs::write(f.root.join("config.json"), serde_json::to_vec(&c).unwrap()).unwrap();
    let mut hub = Hub::open(&f.root).unwrap();
    let e = hub.refresh(Utc::now()).unwrap_err();
    assert!(
        !e.info().message.contains("hunter2"),
        "{}",
        e.info().message
    );
    let o = overview(&hub, Utc::now());
    let text = serde_json::to_string(&o.freshness).unwrap()
        + &serde_json::to_string(&o.source_status).unwrap();
    assert!(!text.contains("hunter2"), "{text}");
    let state = std::fs::read_to_string(f.root.join("state.json")).unwrap();
    assert!(!state.contains("hunter2"), "{state}");
    let history = std::fs::read_to_string(f.root.join("history.jsonl")).unwrap_or_default();
    assert!(!history.contains("hunter2"), "{history}");
}

#[test]
fn sources_have_names_enabled_flags_and_clear_validation_errors() {
    let mut f = Fx::new();
    f.publish(&[("demo", &["1.0.0"])]);
    let _ = f.hub();
    let set = |list: Vec<SourceConfig>| {
        service::configure(
            &f.root,
            Settings {
                sources: Some(list),
                ..Default::default()
            },
        )
    };
    let ok = SourceConfig::new("Primary", &f.source());
    let msg = |e: Error| e.info().message;
    let e = set(vec![SourceConfig {
        name: "  ".into(),
        ..ok.clone()
    }])
    .unwrap_err();
    assert_eq!(e.code(), "OH-INVALID");
    assert!(msg(e).contains("source 1"));
    let e = set(vec![
        ok.clone(),
        SourceConfig::new("Mirror", "http://example.org/c.json"),
    ])
    .unwrap_err();
    assert!(msg(e).contains("source \"Mirror\": only https://"));
    let e = set(vec![
        ok.clone(),
        SourceConfig::new("primary", "https://example.org/c.json"),
    ])
    .unwrap_err();
    assert!(msg(e).contains("two sources are named"));
    let e = set(vec![ok.clone(), SourceConfig::new("Copy", &f.source())]).unwrap_err();
    assert!(msg(e).contains("already used by another source"));
    let e = set(vec![SourceConfig {
        enabled: false,
        ..ok.clone()
    }])
    .unwrap_err();
    assert!(msg(e).contains("at least one source must be enabled"));
    let e = set(vec![]).unwrap_err();
    assert!(msg(e).contains("at least one catalogue source"));

    let dead = SourceConfig {
        enabled: false,
        ..SourceConfig::new(
            "Dead mirror",
            &f.dir.path().join("missing.json").to_string_lossy(),
        )
    };
    set(vec![dead.clone(), ok.clone()]).unwrap();
    let mut hub = Hub::open(&f.root).unwrap();
    hub.refresh(Utc::now()).unwrap();
    assert!(
        !hub.state.sources.contains_key(&dead.url),
        "a disabled source is not contacted"
    );
    let o = overview(&hub, Utc::now());
    assert_eq!(o.source_status[0].name, "Dead mirror");
    assert!(!o.source_status[0].enabled);
    assert_eq!(o.freshness.state, Fresh::Current);

    let old = r#"{"sources":["/a/catalog.json","/b/catalog.json"],"trusted_keys":[]}"#;
    let c: Config = serde_json::from_str(old).unwrap();
    assert_eq!(c.sources[0].name, "catalog.json");
    assert!(c.sources.iter().all(|s| s.enabled));
}

#[test]
fn test_connection_verifies_without_changing_state() {
    let mut f = Fx::new();
    f.publish(&[("demo", &["1.0.0"])]);
    let hub = f.hub();
    let before = std::fs::read(f.root.join("state.json")).unwrap();
    let p = service::test_source(&f.root, &f.source()).unwrap();
    assert!(p.ok, "{p:?}");
    assert_eq!(p.apps, 1);
    assert!(p.detail.contains("sequence 1"), "{}", p.detail);
    let bad = f.dir.path().join("nothing.json");
    let p = service::test_source(&f.root, &bad.to_string_lossy()).unwrap();
    assert!(!p.ok);
    assert_eq!(p.error.unwrap().code, "OH-NOT-FOUND");
    let p = service::test_source(&f.root, "http://example.org/catalog.json").unwrap_err();
    assert_eq!(p.code(), "OH-REFUSED");
    assert_eq!(std::fs::read(f.root.join("state.json")).unwrap(), before);
    drop(hub);
}

#[test]
fn installed_files_are_checked_against_the_integrity_record() {
    let mut f = Fx::new();
    f.publish(&[("demo", &["1.0.0"])]);
    let mut hub = f.hub();
    install(&mut hub, "demo", None).unwrap();
    hub.reload().unwrap();
    let rec = hub.state.installed["demo"]
        .current_artifact()
        .unwrap()
        .clone();
    assert_eq!(rec.files, Some(3));
    let now = Utc::now();
    let c = hub.check_files("demo", true, now).unwrap();
    assert_eq!(c.state, FilesState::Intact, "{c:?}");
    assert_eq!(c.files, 3);
    let dir = f.root.join("apps/demo/1.0.0");

    std::fs::write(dir.join("data/a.txt"), b"bbbb").unwrap();
    assert_eq!(
        hub.check_files("demo", false, now).unwrap().state,
        FilesState::Intact,
        "same size: the quick check cannot see it"
    );
    let c = hub.check_files("demo", true, now).unwrap();
    assert_eq!(c.state, FilesState::Changed);
    assert_eq!(c.modified, vec!["data/a.txt"]);

    std::fs::remove_file(dir.join("README.txt")).unwrap();
    std::fs::write(dir.join("extra.txt"), b"x").unwrap();
    let c = service::verify_files(&f.root, "demo").unwrap();
    assert_eq!(c.state, FilesState::Changed);
    assert_eq!(c.missing, vec!["README.txt"]);
    assert_eq!(c.added, vec!["extra.txt"]);
    assert!(
        c.detail.contains("1 missing, 1 changed, 1 added"),
        "{}",
        c.detail
    );
    let h = hub.history().unwrap();
    let last = h.last().unwrap();
    assert_eq!((last.action.as_str(), last.ok), ("verify", false));

    let m = hub.manifest_path("demo", "1.0.0");
    let mut text = std::fs::read_to_string(&m).unwrap();
    text = text.replace("README.txt", "README.TXT");
    std::fs::write(&m, text).unwrap();
    assert_eq!(
        hub.check_files("demo", true, now).unwrap().state,
        FilesState::Tampered
    );
    std::fs::remove_file(&m).unwrap();
    assert_eq!(
        hub.check_files("demo", false, now).unwrap().state,
        FilesState::Tampered
    );

    hub.uninstall("demo").unwrap();
    assert!(!f.root.join("integrity/demo").exists());
    assert_eq!(
        hub.check_files("demo", true, now).unwrap_err().code(),
        "OH-NOT-FOUND"
    );
}

#[test]
fn records_without_a_file_list_are_reported_as_unrecorded() {
    let mut f = Fx::new();
    f.publish(&[("demo", &["1.0.0"])]);
    let mut hub = f.hub();
    install(&mut hub, "demo", None).unwrap();
    let p = f.root.join("state.json");
    let mut st: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    let a = &mut st["installed"]["demo"]["artifacts"]["1.0.0"];
    a.as_object_mut().unwrap().remove("manifest_sha256");
    std::fs::write(&p, serde_json::to_vec(&st).unwrap()).unwrap();
    hub.reload().unwrap();
    let c = hub.check_files("demo", true, Utc::now()).unwrap();
    assert_eq!(c.state, FilesState::Unrecorded);
}

#[test]
fn install_reports_download_verify_extract_commit_in_order() {
    let mut f = Fx::new();
    f.publish(&[("demo", &["1.0.0"])]);
    let _ = f.hub();
    let mut stages: Vec<(Stage, u64, u64)> = vec![];
    service::install(&f.root, "demo", None, &AtomicBool::new(false), |s, d, t| {
        stages.push((s, d, t))
    })
    .unwrap();
    let mut order: Vec<Stage> = stages.iter().map(|s| s.0).collect();
    order.dedup();
    assert_eq!(
        order,
        vec![
            Stage::Download,
            Stage::Verify,
            Stage::Extract,
            Stage::Commit
        ]
    );
    let last = |s: Stage| stages.iter().rev().find(|x| x.0 == s).copied().unwrap();
    for s in [
        Stage::Download,
        Stage::Verify,
        Stage::Extract,
        Stage::Commit,
    ] {
        let (_, d, t) = last(s);
        assert_eq!(d, t, "{s:?} ends complete");
    }
    assert_eq!(last(Stage::Extract).2, 3);
}

#[test]
fn publisher_key_allowlist_refuses_unlisted_signers() {
    let mut f = Fx::new();
    f.publish(&[("demo", &["1.0.0"]), ("other", &["1.0.0"])]);
    let _ = f.hub();
    let stranger = encode_public(&generate_key().verifying_key()).key_id;
    let rules = |m: &[(&str, &str)]| {
        let mut b: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (a, k) in m {
            b.entry(a.to_string()).or_default().push(k.to_string());
        }
        service::configure(
            &f.root,
            Settings {
                publisher_keys: Some(b),
                ..Default::default()
            },
        )
    };
    let e = rules(&[("Demo!", &stranger)]).unwrap_err();
    assert!(e.info().message.contains("not an application id"));
    let e = rules(&[("demo", "xyz")]).unwrap_err();
    assert!(e.info().message.contains("is not a key id"));

    rules(&[("demo", &stranger)]).unwrap();
    let mut hub = Hub::open(&f.root).unwrap();
    let o = overview(&hub, Utc::now());
    let demo = o.apps.iter().find(|a| a.id == "demo").unwrap();
    assert!(
        matches!(demo.publisher_keys, PublisherKeys::Refused { .. }),
        "{:?}",
        demo.publisher_keys
    );
    let e = install(&mut hub, "demo", None).unwrap_err();
    assert_eq!(e.code(), "OH-PUBLISHER");
    assert!(e.to_string().contains(&f.key_id()), "{e}");
    assert!(!f.root.join("apps/demo").exists());
    assert!(!f
        .root
        .join("staging")
        .read_dir()
        .map(|mut d| d.next().is_some())
        .unwrap_or(false));
    let e = queue::add(&f.root, "demo", None, Utc::now()).unwrap_err();
    assert_eq!(e.code(), "OH-PUBLISHER");
    install(&mut hub, "other", None).unwrap();
    hub.reload().unwrap();
    assert_eq!(
        hub.state.installed["other"]
            .current_artifact()
            .unwrap()
            .publisher_keys,
        Some(PublisherKeys::Unrestricted)
    );

    rules(&[("demo", &stranger), ("demo", &f.key_id())]).unwrap();
    hub.reload().unwrap();
    install(&mut hub, "demo", None).unwrap();
    hub.reload().unwrap();
    match &hub.state.installed["demo"]
        .current_artifact()
        .unwrap()
        .publisher_keys
    {
        Some(PublisherKeys::Allowed { keys, rule }) => {
            assert_eq!(keys, &vec![f.key_id()]);
            assert_eq!(rule, "demo");
        }
        o => panic!("{o:?}"),
    }

    rules(&[("*", &stranger)]).unwrap();
    hub.reload().unwrap();
    assert_eq!(
        install(&mut hub, "other", None).unwrap_err().code(),
        "OH-PUBLISHER"
    );
}

#[test]
fn queue_runs_items_one_after_another_and_cancels_and_retries() {
    let mut f = Fx::new();
    f.publish_with(
        &[
            ("a", &["1.0.0"]),
            ("b", &["1.0.0", "1.1.0"]),
            ("c", &["1.0.0"]),
        ],
        true,
    );
    let _ = f.hub();
    let now = Utc::now();
    queue::add(&f.root, "a", None, now).unwrap();
    queue::add(&f.root, "b", Some(&Version::new(1, 0, 0)), now).unwrap();
    let c = queue::add(&f.root, "c", None, now).unwrap();
    assert_eq!(
        queue::add(&f.root, "a", None, now).unwrap_err().code(),
        "OH-REFUSED"
    );
    assert_eq!(
        queue::add(&f.root, "zzz", None, now).unwrap_err().code(),
        "OH-NOT-FOUND"
    );
    let q = queue::cancel(&f.root, c.item, now).unwrap();
    assert_eq!(q.items[2].state, ItemState::Cancelled);
    assert_eq!(q.pending(), 2);

    let cancel = AtomicBool::new(false);
    let mut stages = vec![];
    let ran = queue::run_next(&f.root, &cancel, Utc::now, |i| {
        stages.push((i.item, i.stage))
    })
    .unwrap();
    let first = ran.item.unwrap();
    assert_eq!((first.app.as_str(), first.state), ("a", ItemState::Done));
    assert!(stages.iter().all(|(i, _)| *i == first.item));
    assert!(f.root.join("apps/a/1.0.0/README.txt").exists());

    let mut asked = false;
    let ran = queue::run_next(&f.root, &cancel, Utc::now, |i| {
        if !asked {
            asked = true;
            queue::cancel(&f.root, i.item, Utc::now()).unwrap();
        }
    })
    .unwrap();
    let second = ran.item.unwrap();
    assert_eq!(
        (second.app.as_str(), second.state),
        ("b", ItemState::Cancelled)
    );
    assert_eq!(second.error.as_ref().unwrap().code, "OH-CANCELLED");
    assert!(!f.root.join("apps/b").exists());
    assert!(!f.root.join("pending.json").exists());

    let q = queue::retry(&f.root, second.item).unwrap();
    assert_eq!(q.pending(), 1);
    assert_eq!(
        queue::retry(&f.root, first.item).unwrap_err().code(),
        "OH-REFUSED"
    );
    let ran = queue::run_next(&f.root, &cancel, Utc::now, |_| {}).unwrap();
    assert_eq!(ran.item.unwrap().state, ItemState::Done);
    let hub = Hub::open(&f.root).unwrap();
    assert_eq!(hub.state.installed["b"].version, Version::new(1, 0, 0));
    assert!(queue::run_next(&f.root, &cancel, Utc::now, |_| {})
        .unwrap()
        .item
        .is_none());
    let q = queue::clear(&f.root).unwrap();
    assert!(q.items.is_empty());
}

#[test]
fn queue_failure_is_recorded_with_its_code() {
    let mut f = Fx::new();
    f.publish(&[("a", &["1.0.0"])]);
    let _ = f.hub();
    queue::add(&f.root, "a", None, Utc::now()).unwrap();
    std::fs::write(f.repo.join("a-1.0.0.zip"), b"swapped").unwrap();
    let ran = queue::run_next(&f.root, &AtomicBool::new(false), Utc::now, |_| {}).unwrap();
    let i = ran.item.unwrap();
    assert_eq!(i.state, ItemState::Failed);
    assert_eq!(i.error.unwrap().code, "OH-INTEGRITY");
}

#[test]
fn queue_survives_a_restart_only_while_the_metadata_is_unchanged() {
    let mut f = Fx::new();
    f.publish(&[("a", &["1.0.0"]), ("b", &["1.0.0"])]);
    let _ = f.hub();
    queue::add(&f.root, "a", None, Utc::now()).unwrap();
    queue::add(&f.root, "b", None, Utc::now()).unwrap();
    queue::with(&f.root, |q| {
        q.items[1].state = ItemState::Running;
        q.items[1].pid = Some(1);
        Ok(())
    })
    .unwrap();
    let r = queue::restore(&f.root, Utc::now()).unwrap();
    assert_eq!((r.kept, r.dropped, r.interrupted), (1, 0, 1));
    assert!(r.queue.paused, "a restored queue waits for the user");
    assert_eq!(r.queue.items[1].state, ItemState::Interrupted);
    assert_eq!(
        r.queue.items[1].error.as_ref().unwrap().code,
        "OH-INTERRUPTED"
    );
    assert!(
        queue::run_next(&f.root, &AtomicBool::new(false), Utc::now, |_| {})
            .unwrap()
            .item
            .is_none()
    );

    f.publish(&[("a", &["1.0.0", "1.1.0"]), ("b", &["1.0.0"])]);
    Hub::open(&f.root).unwrap().refresh(Utc::now()).unwrap();
    let r = queue::restore(&f.root, Utc::now()).unwrap();
    assert_eq!((r.kept, r.dropped), (0, 1));
    assert!(r.reason.unwrap().contains("changed"));
    assert_eq!(r.queue.items[0].state, ItemState::Cancelled);

    queue::retry(&f.root, r.queue.items[0].item).unwrap();
    let r = queue::restore(&f.root, Utc::now() + Duration::days(40)).unwrap();
    assert_eq!(r.dropped, 1);
    assert!(r.reason.unwrap().contains("expired"));
}

#[test]
fn offline_uses_the_last_verified_catalogue_and_expired_metadata_blocks_installs() {
    let mut f = Fx::new();
    f.publish(&[("demo", &["1.0.0", "1.1.0"])]);
    let mut hub = f.hub();
    install(&mut hub, "demo", Some("1.0.0")).unwrap();
    let o = overview(&hub, Utc::now());
    assert_eq!(o.freshness.state, Fresh::Current);
    assert!(o.freshness.can_install);
    let demo = o.apps.iter().find(|a| a.id == "demo").unwrap();
    assert!(demo.update, "update from 1.0.0 to 1.1.0 is shown");
    assert_eq!(demo.files.as_ref().unwrap().state, FilesState::Intact);

    std::fs::rename(f.repo.join("catalog.json"), f.repo.join("gone.json")).unwrap();
    let e = hub.refresh(Utc::now()).unwrap_err();
    assert_eq!(e.code(), "OH-NOT-FOUND");
    let later = Utc::now() + Duration::hours(2);
    let o = overview(&hub, later);
    assert_eq!(o.freshness.state, Fresh::Offline);
    assert!(o.freshness.age_seconds.unwrap() >= 7200);
    assert_eq!(o.freshness.error.as_ref().unwrap().code, "OH-NOT-FOUND");
    assert!(o.freshness.can_install);
    assert_eq!(o.apps.len(), 1);
    install(&mut hub, "demo", None).unwrap();

    let expired = Utc::now() + Duration::days(31);
    let o = overview(&hub, expired);
    assert_eq!(o.freshness.state, Fresh::Expired);
    assert!(!o.freshness.can_install);
    assert_eq!(o.freshness.error.as_ref().unwrap().code, "OH-EXPIRED");
    let demo = o.apps.iter().find(|a| a.id == "demo").unwrap();
    assert!(!demo.in_catalog);
    assert_eq!(demo.name, "App demo");
    assert_eq!(
        demo.installed.as_ref().unwrap().version,
        Version::new(1, 1, 0)
    );
    assert_eq!(
        hub.catalog(expired).err().map(|e| e.code()),
        Some("OH-EXPIRED")
    );
}

#[test]
fn installers_are_only_shown_in_their_folder_never_started() {
    let f = Fx::new();
    std::fs::create_dir_all(f.root.join("downloads")).unwrap();
    let inst = f.root.join("downloads/app-1.0.0.msi");
    std::fs::write(&inst, b"x").unwrap();
    let dir = service::folder_to_open(&f.root, &inst.to_string_lossy()).unwrap();
    assert_eq!(dir, f.root.join("downloads").canonicalize().unwrap());
    let e = service::folder_to_open(&f.root, &f.root.to_string_lossy()).unwrap_err();
    assert_eq!(e.code(), "OH-REFUSED");
    let e =
        service::folder_to_open(&f.root, &f.dir.path().join("nope").to_string_lossy()).unwrap_err();
    assert_eq!(e.code(), "OH-NOT-FOUND");
}

#[test]
fn other_open_apps_are_matched_by_name_and_only_on_windows() {
    use openhub_core::detect::{external, match_entries, matches_name, UninstallEntry};
    assert!(matches_name("OpenSearch", "OpenSearch"));
    assert!(matches_name("OpenSearch 0.4.0 (x64)", "OpenSearch"));
    assert!(!matches_name("OpenSearch Helper Tools", "OpenSearch"));
    assert!(!matches_name("Open", "OpenSearch"));
    let e = |n: &str, scope: &str| UninstallEntry {
        key: n.into(),
        display_name: n.into(),
        version: Some("0.4.0".into()),
        publisher: Some("Open ecosystem".into()),
        location: None,
        scope: scope.into(),
        icon: None,
        uninstaller: None,
    };
    let apps = vec![("opensearch".to_string(), "OpenSearch".to_string())];
    let m = match_entries(
        &[e("OpenSearch", "user"), e("Other Tool", "machine")],
        &apps,
    );
    assert_eq!(m.len(), 1);
    assert_eq!(
        (m[0].id.as_str(), m[0].scope.as_str()),
        ("opensearch", "user")
    );
    let x = external(&apps);
    assert_eq!(x.supported, cfg!(windows));
    if !cfg!(windows) {
        assert!(x.reason.unwrap().contains("only exists on Windows"));
    }
}
