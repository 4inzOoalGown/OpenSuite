use chrono::{DateTime, Utc};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::catalog::{
    App, Artifact, ArtifactKind, Catalog, Channel, Release, SignedCatalog, TrustedKey, VerifyPolicy,
};
use crate::error::{Error, Result};
use crate::net::Network;
use crate::source::Source;
use crate::tuf::{TufState, Versions};

const KEEP_PREVIOUS: usize = 2;
const MAX_UNPACKED: u64 = 16 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 200_000;
const KEEP_PARTIAL: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

pub fn current_platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Signed,
    Tuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub format: Format,
    pub sources: Vec<String>,
    #[serde(default)]
    pub trusted_keys: Vec<TrustedKey>,
    #[serde(default = "one")]
    pub threshold: usize,
    #[serde(default = "stable")]
    pub channel: Channel,
    #[serde(default = "current_platform")]
    pub platform: String,
    #[serde(default = "three")]
    pub keep_installers: usize,
    #[serde(default)]
    pub network: Network,
    #[serde(default)]
    pub start_menu: bool,
    #[serde(default)]
    pub shortcut_dir: Option<PathBuf>,
}

impl Config {
    pub fn new(
        sources: Vec<String>,
        trusted_keys: Vec<TrustedKey>,
        threshold: usize,
        channel: Channel,
    ) -> Config {
        Config {
            format: Format::Signed,
            sources,
            trusted_keys,
            threshold,
            channel,
            platform: current_platform(),
            keep_installers: 3,
            network: Network::default(),
            start_menu: false,
            shortcut_dir: None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.sources.is_empty() {
            return Err(Error::Invalid(
                "at least one catalogue source is required".into(),
            ));
        }
        for s in &self.sources {
            Source::parse(s)?;
        }
        if self.trusted_keys.is_empty() && self.format == Format::Signed {
            return Err(Error::Invalid(
                "at least one trusted key is required".into(),
            ));
        }
        for k in &self.trusted_keys {
            crate::catalog::decode_public(k)?;
        }
        let distinct: std::collections::BTreeSet<_> =
            self.trusted_keys.iter().map(|k| &k.key_id).collect();
        if distinct.len() != self.trusted_keys.len() {
            return Err(Error::Invalid("a trusted key is listed twice".into()));
        }
        if !self.trusted_keys.is_empty()
            && (self.threshold == 0 || self.threshold > self.trusted_keys.len())
        {
            return Err(Error::Invalid(format!(
                "threshold must be between 1 and the number of trusted keys ({})",
                self.trusted_keys.len()
            )));
        }
        if self.keep_installers == 0 {
            return Err(Error::Invalid("keep_installers must be at least 1".into()));
        }
        self.network.validate()
    }

    pub fn shortcut_folder(&self) -> Option<PathBuf> {
        if !self.start_menu || !cfg!(windows) {
            return None;
        }
        self.shortcut_dir
            .clone()
            .or_else(crate::shortcut::start_menu_folder)
    }
}

fn one() -> usize {
    1
}
fn three() -> usize {
    3
}
fn stable() -> Channel {
    Channel::Stable
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Installed {
    pub version: Version,
    pub channel: Channel,
    pub installed_at: DateTime<Utc>,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub previous: Vec<Version>,
    #[serde(default)]
    pub artifacts: BTreeMap<String, InstalledArtifact>,
    #[serde(default)]
    pub shortcut: Option<PathBuf>,
}

impl Installed {
    pub fn current_artifact(&self) -> Option<&InstalledArtifact> {
        self.artifacts.get(&self.version.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InstalledArtifact {
    pub kind: ArtifactKind,
    pub platform: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    pub sequence: u64,
    pub key_ids: Vec<String>,
    pub verified_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Versions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authenticode: Option<crate::authenticode::Signature>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<crate::authenticode::Publisher>,
}

pub struct Verified {
    pub catalog: Catalog,
    pub source: Source,
    pub key_ids: Vec<String>,
    pub metadata: Option<Versions>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SourceStatus {
    pub attempted: DateTime<Utc>,
    #[serde(default)]
    pub verified: Option<DateTime<Utc>>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub sequence: Option<u64>,
    #[serde(default)]
    pub metadata: Option<Versions>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Switched {
    pub source: String,
    pub root_version: u64,
    pub root_sha256: String,
    pub accepted_by: Vec<String>,
    pub explicit: bool,
    pub versions: Versions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LockOwner {
    pid: u32,
    op: String,
    since: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pending {
    op: String,
    app: String,
    version: Option<Version>,
    pid: u32,
    started: DateTime<Utc>,
}

pub struct HubLock {
    _file: fs::File,
    owner: PathBuf,
}

impl Drop for HubLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.owner);
    }
}

pub fn acquire_lock(root: &Path, op: &str) -> Result<HubLock> {
    fs::create_dir_all(root)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(root.join("openhub.lock"))?;
    let owner = root.join("lock-owner.json");
    let mut tries = 0;
    let got = loop {
        match file.try_lock() {
            Err(fs::TryLockError::WouldBlock) if tries < 5 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            other => break other,
        }
    };
    match got {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            let who: Option<LockOwner> = fs::read(&owner)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok());
            return Err(Error::Busy(match who {
                Some(o) => format!(
                    "{} (process {}, since {})",
                    o.op,
                    o.pid,
                    o.since.format("%Y-%m-%d %H:%M:%S UTC")
                ),
                None => "another OpenHub process is changing this data folder".into(),
            }));
        }
        Err(fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    write_json_atomic(
        &owner,
        &LockOwner {
            pid: std::process::id(),
            op: op.to_string(),
            since: Utc::now(),
        },
    )?;
    Ok(HubLock { _file: file, owner })
}

#[cfg(feature = "fault-injection")]
fn fault(point: &str) {
    if std::env::var("OPENHUB_FAULT").as_deref() == Ok(point) {
        std::process::abort();
    }
}

#[cfg(not(feature = "fault-injection"))]
fn fault(_: &str) {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub seen_sequence: u64,
    #[serde(default)]
    pub seen_payload: Option<String>,
    pub installed: BTreeMap<String, Installed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tuf: Option<TufState>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, SourceStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryEntry {
    pub at: DateTime<Utc>,
    pub app: String,
    pub action: String,
    pub version: Option<Version>,
    pub from: Option<Version>,
    pub ok: bool,
    #[serde(default)]
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Install,
    Update,
    Reinstall,
    Downgrade,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub app: App,
    pub release: Release,
    pub artifact: Artifact,
    pub action: Action,
    pub from: Option<Version>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Installed {
        path: PathBuf,
        notes: Vec<String>,
        signature: Option<crate::authenticode::Signature>,
        publisher: crate::authenticode::Publisher,
    },
    InstallerReady {
        path: PathBuf,
        signature: crate::authenticode::Signature,
        publisher: crate::authenticode::Publisher,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub id: String,
    pub name: String,
    pub installed: Version,
    pub available: Version,
}

pub struct Hub {
    root: PathBuf,
    pub config: Config,
    pub state: State,
}

impl Hub {
    pub fn open(root: impl Into<PathBuf>) -> Result<Hub> {
        let root = root.into();
        let (config, state) = load(&root)?;
        Ok(Hub {
            root,
            config,
            state,
        })
    }

    pub fn init(root: impl Into<PathBuf>, config: Config) -> Result<Hub> {
        let root = root.into();
        config.validate()?;
        let _g = acquire_lock(&root, "initialise")?;
        if root.join("config.json").exists() {
            return Err(Error::Refused(format!(
                "{} is already initialised",
                root.display()
            )));
        }
        if config.format == Format::Tuf {
            return Err(Error::Invalid(
                "a TUF data folder needs a trusted root file".into(),
            ));
        }
        write_json_atomic(&root.join("config.json"), &config)?;
        Hub::open(root)
    }

    pub fn init_tuf(root: impl Into<PathBuf>, config: Config, anchor: &[u8]) -> Result<Hub> {
        let root = root.into();
        let config = Config {
            format: Format::Tuf,
            ..config
        };
        config.validate()?;
        crate::tuf::parse_root(anchor)?;
        let _g = acquire_lock(&root, "initialise")?;
        if root.join("config.json").exists() {
            return Err(Error::Refused(format!(
                "{} is already initialised",
                root.display()
            )));
        }
        crate::tuf::Store::new(&root).reset(anchor)?;
        write_json_atomic(&root.join("config.json"), &config)?;
        Hub::open(root)
    }

    pub fn reload(&mut self) -> Result<()> {
        (self.config, self.state) = load(&self.root)?;
        Ok(())
    }

    fn begin(&mut self, op: &str) -> Result<HubLock> {
        let g = acquire_lock(&self.root, op)?;
        self.reload()?;
        self.recover()?;
        Ok(g)
    }

    pub fn recover(&mut self) -> Result<()> {
        crate::tuf::Store::new(&self.root).recover()?;
        let _ = remove_any(&self.root.join("tuf.new"));
        let staging = self.root.join("staging");
        if staging.is_dir() {
            for e in fs::read_dir(&staging)?.flatten() {
                let p = e.path();
                let fresh = e.metadata().ok().filter(|m| m.is_file()).and_then(|m| {
                    m.modified()
                        .ok()?
                        .elapsed()
                        .ok()
                        .map(|age| age < KEEP_PARTIAL)
                });
                if fresh == Some(true) && resumable(&p) {
                    continue;
                }
                let _ = if p.is_dir() {
                    fs::remove_dir_all(&p)
                } else {
                    fs::remove_file(&p)
                };
            }
        }
        let pending_path = self.root.join("pending.json");
        let pending: Option<Pending> = read_json(&pending_path).unwrap_or(None);
        let apps = self.root.join("apps");
        if apps.is_dir() {
            for e in fs::read_dir(&apps)?.flatten() {
                let id = e.file_name().to_string_lossy().to_string();
                self.restore_backups(&id)?;
            }
        }
        if let Some(p) = pending {
            let cleaned = self.reconcile_app(&p.app);
            self.log(HistoryEntry {
                at: Utc::now(),
                app: p.app.clone(),
                action: "recover".into(),
                version: p.version.clone(),
                from: None,
                ok: cleaned.is_ok(),
                detail: format!(
                    "interrupted {} (process {}, started {}) {}",
                    p.op,
                    p.pid,
                    p.started.format("%Y-%m-%d %H:%M:%S UTC"),
                    match &cleaned {
                        Ok(()) => "was cleaned up".to_string(),
                        Err(e) => format!("could not be fully cleaned up: {e}; leftover files stay in the app folder"),
                    }
                ),
            })?;
            fs::remove_file(&pending_path)?;
        }
        Ok(())
    }

    fn restore_backups(&self, id: &str) -> Result<()> {
        let dir = self.root.join("apps").join(id);
        let Ok(rd) = fs::read_dir(&dir) else {
            return Ok(());
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(ver) = name.strip_prefix('.').and_then(|n| n.strip_suffix(".bak")) {
                let target = dir.join(ver);
                if !target.exists() {
                    fs::rename(e.path(), &target)?;
                } else {
                    remove_any(&e.path())?;
                }
            } else if name.starts_with('.') && name.ends_with(".tmp") {
                remove_any(&e.path())?;
            }
        }
        Ok(())
    }

    fn reconcile_app(&self, id: &str) -> Result<()> {
        let dir = self.root.join("apps").join(id);
        if !dir.is_dir() {
            return Ok(());
        }
        self.restore_backups(id)?;
        let keep: Vec<String> = match self.state.installed.get(id) {
            Some(i) => std::iter::once(&i.version)
                .chain(i.previous.iter())
                .map(|v| v.to_string())
                .collect(),
            None => vec![],
        };
        if keep.is_empty() {
            fs::remove_dir_all(&dir)?;
            return Ok(());
        }
        for e in fs::read_dir(&dir)?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !keep.contains(&name) {
                remove_any(&e.path())?;
            }
        }
        Ok(())
    }

    fn start_pending(&self, op: &str, app: &str, version: Option<&Version>) -> Result<()> {
        write_json_atomic(
            &self.root.join("pending.json"),
            &Pending {
                op: op.into(),
                app: app.into(),
                version: version.cloned(),
                pid: std::process::id(),
                started: Utc::now(),
            },
        )
    }

    fn end_pending(&self) -> Result<()> {
        match fs::remove_file(self.root.join("pending.json")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    pub fn update_config(
        &mut self,
        op: &str,
        f: impl FnOnce(&mut Config) -> Result<()>,
    ) -> Result<()> {
        let _g = self.begin(op)?;
        let mut c = self.config.clone();
        f(&mut c)?;
        c.validate()?;
        write_json_atomic(&self.root.join("config.json"), &c)?;
        self.config = c;
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn policy(&self, now: DateTime<Utc>, min_sequence: u64) -> VerifyPolicy<'_> {
        VerifyPolicy {
            trusted: &self.config.trusted_keys,
            threshold: self.config.threshold,
            now,
            min_sequence,
        }
    }

    pub fn refresh(&mut self, now: DateTime<Utc>) -> Result<Catalog> {
        let _g = self.begin("refresh the catalogue")?;
        let (mut refused, mut last) = (None, None);
        for s in self.config.sources.clone().iter() {
            let res = match self.config.format {
                Format::Signed => self.refresh_from(s, now),
                Format::Tuf => self.refresh_tuf(s, now),
            };
            let status = SourceStatus {
                attempted: now,
                verified: res.is_ok().then_some(now),
                error: res.as_ref().err().map(|e| e.to_string()),
                sequence: res.as_ref().ok().map(|c| c.sequence),
                metadata: match (&res, &self.state.tuf) {
                    (Ok(_), Some(t)) if self.config.format == Format::Tuf => Some(t.versions()),
                    _ => None,
                },
            };
            let keep = self.state.sources.get(s).and_then(|o| o.verified);
            self.state.sources.insert(
                s.clone(),
                SourceStatus {
                    verified: status.verified.or(keep),
                    ..status
                },
            );
            match res {
                Ok(c) => {
                    self.save_state()?;
                    return Ok(c);
                }
                Err(
                    e @ (Error::Signature(_)
                    | Error::Rollback { .. }
                    | Error::Expired(_)
                    | Error::Metadata(_)),
                ) => {
                    refused.get_or_insert(e);
                }
                Err(e) => last = Some(e),
            }
        }
        self.state
            .sources
            .retain(|k, _| self.config.sources.contains(k));
        self.save_state()?;
        Err(refused
            .or(last)
            .unwrap_or_else(|| Error::Invalid("no catalogue source configured".into())))
    }

    fn refresh_tuf(&mut self, src: &str, now: DateTime<Utc>) -> Result<Catalog> {
        let store = crate::tuf::Store::new(&self.root);
        let loaded = store.update(src, &self.config.network, self.state.tuf.as_ref(), now)?;
        self.state.tuf = Some(loaded.state);
        self.save_state()?;
        Ok(loaded.catalog)
    }

    pub fn use_tuf(
        &mut self,
        source: Option<&str>,
        root: Option<&[u8]>,
        now: DateTime<Utc>,
    ) -> Result<Switched> {
        let _g = self.begin("switch to TUF update metadata")?;
        let source = match source.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => s.to_string(),
            None if self.config.format == Format::Tuf => self
                .config
                .sources
                .first()
                .cloned()
                .ok_or_else(|| Error::Invalid("no repository configured".into()))?,
            None => {
                return Err(Error::Invalid(
                    "give the address of the TUF repository".into(),
                ))
            }
        };
        Source::parse(&source)?;
        match self.switch_to(&source, root, now) {
            Ok(out) => Ok(out),
            Err(e) => {
                self.state.sources.insert(
                    source.clone(),
                    SourceStatus {
                        attempted: now,
                        verified: None,
                        error: Some(e.to_string()),
                        sequence: None,
                        metadata: None,
                    },
                );
                self.save_state()?;
                Err(e)
            }
        }
    }

    fn switch_to(
        &mut self,
        source: &str,
        root: Option<&[u8]>,
        now: DateTime<Utc>,
    ) -> Result<Switched> {
        let source = source.to_string();
        let legacy = self.config.format == Format::Signed;
        let (anchor, accepted_by, explicit) = match root {
            Some(b) => {
                crate::tuf::parse_root(b)?;
                let by = if legacy {
                    crate::tuf::verify_with_legacy(b, &self.config.trusted_keys, self.config.threshold)
                        .unwrap_or_default()
                } else {
                    vec![]
                };
                (b.to_vec(), by, true)
            }
            None if legacy => {
                let b = crate::tuf::fetch_first_root(&source, &self.config.network)?;
                let by = crate::tuf::verify_with_legacy(
                    &b,
                    &self.config.trusted_keys,
                    self.config.threshold,
                )?;
                (b, by, false)
            }
            None => {
                return Err(Error::Refused(
                    "this data folder already uses TUF metadata; give a root file to trust it explicitly".into(),
                ))
            }
        };
        let staged = crate::tuf::Store::at(self.root.join("tuf.new"));
        let loaded = staged
            .reset(&anchor)
            .and_then(|_| staged.update(&source, &self.config.network, None, now));
        let loaded = match loaded {
            Ok(l) => l,
            Err(e) => {
                let _ = remove_any(staged.dir());
                return Err(e);
            }
        };
        crate::tuf::Store::new(&self.root).adopt(&staged)?;
        let mut c = self.config.clone();
        c.format = Format::Tuf;
        if legacy {
            c.sources = vec![source.clone()];
        } else {
            c.sources.retain(|s| *s != source);
            c.sources.insert(0, source.clone());
        }
        c.validate()?;
        write_json_atomic(&self.root.join("config.json"), &c)?;
        self.config = c;
        let st = loaded.state;
        let out = Switched {
            source: source.clone(),
            root_version: crate::tuf::parse_root(&anchor)?.signed.version.get(),
            root_sha256: crate::digest::sha256_hex(&anchor),
            accepted_by,
            explicit,
            versions: st.versions(),
        };
        self.state
            .sources
            .retain(|k, _| self.config.sources.contains(k));
        self.state.sources.insert(
            source.clone(),
            SourceStatus {
                attempted: now,
                verified: Some(now),
                error: None,
                sequence: Some(st.targets.version),
                metadata: Some(st.versions()),
            },
        );
        self.state.tuf = Some(st);
        self.save_state()?;
        self.log(HistoryEntry {
            at: now,
            app: "openhub".into(),
            action: "trust".into(),
            version: None,
            from: None,
            ok: true,
            detail: format!(
                "update metadata now from the TUF repository {source}; root version {} (SHA-256 {}) {}; verified {}",
                out.root_version,
                &out.root_sha256[..16],
                if out.explicit {
                    "trusted explicitly".to_string()
                } else {
                    format!("accepted by catalogue keys {}", out.accepted_by.join(", "))
                },
                out.versions
            ),
        })?;
        Ok(out)
    }

    pub fn accepted_sequence(&self) -> u64 {
        match self.config.format {
            Format::Signed => self.state.seen_sequence,
            Format::Tuf => self
                .state
                .tuf
                .as_ref()
                .map(|t| t.targets.version)
                .unwrap_or(0),
        }
    }

    fn refresh_from(&mut self, src: &str, now: DateTime<Utc>) -> Result<Catalog> {
        let source = Source::parse(src)?;
        let raw = source.read_small(&self.config.network)?;
        let signed: SignedCatalog = serde_json::from_slice(&raw)?;
        let cat = signed.verify(&self.policy(now, self.state.seen_sequence))?;
        let digest = crate::digest::sha256_hex(signed.payload.as_bytes());
        if cat.sequence == self.state.seen_sequence
            && self
                .state
                .seen_payload
                .as_ref()
                .is_some_and(|d| *d != digest)
        {
            return Err(Error::Signature(format!(
                "catalogue sequence {} was already accepted with different content; a new catalogue needs a higher sequence (refused)",
                cat.sequence
            )));
        }
        write_json_atomic(
            &self.root.join("catalog.json"),
            &CachedCatalog {
                source: src.to_string(),
                signed,
            },
        )?;
        self.state.seen_sequence = cat.sequence;
        self.state.seen_payload = Some(digest);
        self.save_state()?;
        Ok(cat)
    }

    pub fn catalog(&self, now: DateTime<Utc>) -> Result<Verified> {
        if self.config.format == Format::Tuf {
            let st = self.state.tuf.as_ref().ok_or_else(|| {
                Error::NotFound("no verified update metadata yet, refresh first".into())
            })?;
            let l = crate::tuf::Store::new(&self.root).load(st, now)?;
            return Ok(Verified {
                catalog: l.catalog,
                source: l.base,
                key_ids: l.state.signed_by.clone(),
                metadata: Some(l.state.versions()),
            });
        }
        let cached: CachedCatalog = read_json(&self.root.join("catalog.json"))?
            .ok_or_else(|| Error::NotFound("no catalogue yet, refresh first".into()))?;
        let (catalog, key_ids) = cached
            .signed
            .verify_keys(&self.policy(now, self.state.seen_sequence))?;
        Ok(Verified {
            catalog,
            source: Source::parse(&cached.source)?,
            key_ids,
            metadata: None,
        })
    }

    pub fn plan(&self, cat: &Catalog, id: &str, version: Option<&Version>) -> Result<Plan> {
        let app = cat
            .app(id)
            .ok_or_else(|| Error::NotFound(format!("app {id} is not in the catalogue")))?;
        let platform = &self.config.platform;
        let release = match version {
            Some(v) => app
                .release(v)
                .ok_or_else(|| Error::NotFound(format!("{id} {v} is not in the catalogue")))?,
            None => app.latest(self.config.channel, platform).ok_or_else(|| {
                Error::NotFound(format!(
                    "{id} has no {:?} release for {platform}",
                    self.config.channel
                ))
            })?,
        };
        let artifact = release.artifact_for(platform).ok_or_else(|| {
            Error::NotFound(format!(
                "{id} {} has no build for {platform}",
                release.version
            ))
        })?;
        let from = self.state.installed.get(id).map(|i| i.version.clone());
        let action = match &from {
            None => Action::Install,
            Some(v) if v < &release.version => Action::Update,
            Some(v) if v == &release.version => Action::Reinstall,
            Some(_) => Action::Downgrade,
        };
        Ok(Plan {
            app: app.clone(),
            release: release.clone(),
            artifact: artifact.clone(),
            action,
            from,
        })
    }

    pub fn execute(
        &mut self,
        plan: &Plan,
        v: &Verified,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<Outcome> {
        let id = plan.app.id.clone();
        let op = format!("install {id} {}", plan.release.version);
        let _g = self.begin(&op)?;
        if v.catalog.sequence != self.accepted_sequence()
            || v.metadata.is_some() != (self.config.format == Format::Tuf)
        {
            return Err(Error::Invalid(format!(
                "the catalogue changed since this was planned (sequence {} now {}); plan again",
                v.catalog.sequence,
                self.accepted_sequence()
            )));
        }
        let plan = self.plan(&v.catalog, &id, Some(&plan.release.version))?;
        self.start_pending(&op, &id, Some(&plan.release.version))?;
        let mut res = self.execute_inner(&plan, v, cancel, &mut progress);
        if let Err(e) = &res {
            if let Err(r) = self.reload().and_then(|_| self.reconcile_app(&id)) {
                res = Err(Error::Invalid(format!(
                    "{e}; cleaning up afterwards also failed: {r}"
                )));
            }
        }
        self.end_pending()?;
        let (ok, detail) = match &res {
            Ok(Outcome::Installed { notes, .. }) => (true, notes.join("; ")),
            Ok(Outcome::InstallerReady {
                path,
                signature,
                publisher,
            }) => (
                true,
                format!(
                    "verified installer saved to {} ({signature}; {publisher}); not started",
                    path.display()
                ),
            ),
            Err(e) => (false, e.to_string()),
        };
        let action = match (&res, plan.action) {
            (Ok(Outcome::InstallerReady { .. }), _) => "download".to_string(),
            (_, a) => format!("{a:?}").to_lowercase(),
        };
        self.log(HistoryEntry {
            at: Utc::now(),
            app: id,
            action,
            version: Some(plan.release.version.clone()),
            from: plan.from.clone(),
            ok,
            detail,
        })?;
        res
    }

    fn download(
        &self,
        src: &Source,
        a: &Artifact,
        part: &Path,
        cancel: &AtomicBool,
        progress: &mut impl FnMut(u64, u64),
    ) -> Result<()> {
        let mut have = match fs::metadata(part) {
            Ok(m) if m.is_file() && m.len() <= a.size => m.len(),
            Ok(_) => {
                fs::remove_file(part)?;
                0
            }
            Err(_) => 0,
        };
        if have == a.size {
            let (h, _) = crate::digest::hash_prefix(fs::File::open(part)?)?;
            use sha2::Digest;
            if hex::encode(h.finalize()) == a.sha256 {
                progress(have, a.size);
                return Ok(());
            }
            fs::remove_file(part)?;
            have = 0;
        }
        let resp = src.open(&self.config.network, have)?;
        if resp.offset != have {
            have = 0;
        }
        if let Some(len) = resp.length {
            if len != a.size - have {
                return Err(Error::Integrity(format!(
                    "server reports {} bytes, catalogue says {}",
                    len + have,
                    a.size
                )));
            }
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(part)?;
        file.set_len(have)?;
        let (hasher, n) = crate::digest::hash_prefix((&mut file).take(have))?;
        if n != have {
            return Err(Error::Integrity("the partial download changed".into()));
        }
        use std::io::{Seek, SeekFrom};
        file.seek(SeekFrom::Start(have))?;
        let mut w = BufWriter::new(file);
        progress(have, a.size);
        crate::digest::copy_verified_from(
            resp.reader,
            &mut w,
            hasher,
            have,
            a.size,
            &a.sha256,
            cancel,
            &mut *progress,
        )?;
        w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        Ok(())
    }

    fn execute_inner(
        &mut self,
        plan: &Plan,
        v: &Verified,
        cancel: &AtomicBool,
        progress: &mut impl FnMut(u64, u64),
    ) -> Result<Outcome> {
        let id = &plan.app.id;
        let ver = plan.release.version.to_string();
        let staging = self.root.join("staging");
        fs::create_dir_all(&staging)?;
        let part = staging.join(format!(
            "{id}-{ver}-{}.part",
            &plan.artifact.sha256[..plan.artifact.sha256.len().min(16)]
        ));
        let src = v.source.resolve(&plan.artifact.url)?;
        let attempts = self.config.network.attempts.max(1) as u64;
        let mut attempt = 0u64;
        loop {
            attempt += 1;
            let resumed = part.exists();
            match self.download(&src, &plan.artifact, &part, cancel, progress) {
                Ok(()) => break,
                Err(e) => {
                    let keep = matches!(e, Error::Network(_) | Error::Io(_));
                    if !keep {
                        let _ = fs::remove_file(&part);
                    }
                    let again =
                        retryable(&e, &src) || (resumed && matches!(e, Error::Integrity(_)));
                    if attempt < attempts && again && !cancel.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(attempt.min(3) * 1000));
                        continue;
                    }
                    return Err(e);
                }
            }
        }
        fault("after-download");
        if plan.artifact.kind != ArtifactKind::Zip {
            let dir = self.root.join("downloads");
            fs::create_dir_all(&dir)?;
            let ext = if plan.artifact.kind == ArtifactKind::Msi {
                "msi"
            } else {
                "exe"
            };
            let path = dir.join(format!("{id}-{ver}.{ext}"));
            fs::rename(&part, &path)?;
            let signature = crate::authenticode::check(&path);
            let publisher =
                crate::authenticode::publisher(plan.artifact.publisher.as_deref(), &signature);
            if publisher.refused() {
                let _ = fs::remove_file(&path);
                return Err(Error::Refused(format!(
                    "Authenticode check of the installer failed: {publisher}; the file was deleted"
                )));
            }
            self.prune_installers(id, &path)?;
            return Ok(Outcome::InstallerReady {
                path,
                signature,
                publisher,
            });
        }
        let app_dir = self.root.join("apps").join(id);
        fs::create_dir_all(&app_dir)?;
        let tmp = app_dir.join(format!(".{ver}.tmp"));
        if tmp.exists() {
            fs::remove_dir_all(&tmp)?;
        }
        if let Err(e) = extract_zip(&part, &tmp, cancel) {
            let _ = fs::remove_dir_all(&tmp);
            let _ = fs::remove_file(&part);
            return Err(e);
        }
        fs::remove_file(&part)?;
        if let Some(entry) = &plan.artifact.entry {
            if !tmp.join(entry).is_file() {
                fs::remove_dir_all(&tmp)?;
                return Err(Error::Integrity(format!(
                    "entry {entry} is missing in the archive"
                )));
            }
        }
        let signature = plan
            .artifact
            .entry
            .as_ref()
            .filter(|e| e.to_ascii_lowercase().ends_with(".exe"))
            .map(|e| crate::authenticode::check(&tmp.join(e)));
        let publisher = match &signature {
            Some(sig) => crate::authenticode::publisher(plan.artifact.publisher.as_deref(), sig),
            None => match &plan.artifact.publisher {
                Some(p) => crate::authenticode::Publisher::Unchecked {
                    expected: p.clone(),
                    reason: "the package declares no .exe entry program".into(),
                },
                None => crate::authenticode::Publisher::Unconfigured,
            },
        };
        if publisher.refused() {
            fs::remove_dir_all(&tmp)?;
            return Err(Error::Refused(format!(
                "Authenticode check of the entry program failed: {publisher}"
            )));
        }
        fault("after-extract");
        let target = app_dir.join(&ver);
        let backup = app_dir.join(format!(".{ver}.bak"));
        if target.exists() {
            fs::rename(&target, &backup)?;
        }
        fs::rename(&tmp, &target)?;
        fault("after-move");

        let old = self.state.installed.get(id).cloned();
        let old_shortcut = old.as_ref().and_then(|i| i.shortcut.clone());
        let mut previous = old.as_ref().map(|i| i.previous.clone()).unwrap_or_default();
        if let Some(from) = &plan.from {
            if from != &plan.release.version {
                previous.retain(|v| v != from);
                previous.push(from.clone());
            }
        }
        previous.retain(|v| v != &plan.release.version);
        let mut dropped = vec![];
        while previous.len() > KEEP_PREVIOUS {
            dropped.push(previous.remove(0));
        }
        let mut artifacts = old.map(|i| i.artifacts).unwrap_or_default();
        artifacts.insert(
            ver.clone(),
            InstalledArtifact {
                kind: plan.artifact.kind.clone(),
                platform: plan.artifact.platform.clone(),
                url: src.to_string(),
                size: plan.artifact.size,
                sha256: plan.artifact.sha256.clone(),
                sequence: v.catalog.sequence,
                key_ids: v.key_ids.clone(),
                verified_at: Utc::now(),
                metadata: v.metadata,
                authenticode: signature.clone(),
                publisher: Some(publisher.clone()),
            },
        );
        artifacts.retain(|k, _| *k == ver || previous.iter().any(|p| p.to_string() == *k));
        self.state.installed.insert(
            id.clone(),
            Installed {
                version: plan.release.version.clone(),
                channel: plan.release.channel,
                installed_at: Utc::now(),
                entry: plan.artifact.entry.clone(),
                previous,
                artifacts,
                shortcut: old_shortcut,
            },
        );
        self.save_state()?;
        fault("after-state");
        if backup.exists() {
            fs::remove_dir_all(&backup)?;
        }
        for gone in dropped {
            let _ = fs::remove_dir_all(app_dir.join(gone.to_string()));
        }
        let mut notes = vec![];
        if let Err(e) = self.update_shortcut(id, &plan.app.name) {
            notes.push(format!("Start menu entry not updated: {e}"));
        }
        Ok(Outcome::Installed {
            path: target,
            notes,
            signature,
            publisher,
        })
    }

    fn update_shortcut(&mut self, id: &str, name: &str) -> Result<()> {
        let Some(dir) = self.config.shortcut_folder() else {
            return Ok(());
        };
        let Some(inst) = self.state.installed.get(id) else {
            return Ok(());
        };
        if inst.entry.is_none() {
            return Ok(());
        }
        let target = self.entry_path(id)?;
        fs::create_dir_all(&dir)?;
        let lnk = dir.join(crate::shortcut::file_name(name));
        if let Some(old) = &inst.shortcut {
            if old != &lnk && old.starts_with(&dir) {
                let _ = fs::remove_file(old);
            }
        }
        let workdir = target.parent().unwrap_or(Path::new(".")).to_path_buf();
        crate::shortcut::create(&lnk, &target, &workdir, name)?;
        if let Some(i) = self.state.installed.get_mut(id) {
            i.shortcut = Some(lnk);
        }
        self.save_state()
    }

    fn remove_shortcut(&self, inst: &Installed) -> Option<String> {
        let lnk = inst.shortcut.as_ref()?;
        let dir = self
            .config
            .shortcut_dir
            .clone()
            .or_else(crate::shortcut::start_menu_folder)?;
        if !lnk.starts_with(&dir) || lnk.extension().is_none_or(|x| x != "lnk") {
            return Some(format!("Start menu entry {} left in place", lnk.display()));
        }
        match fs::remove_file(lnk) {
            Ok(()) => None,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => Some(format!("Start menu entry not removed: {e}")),
        }
    }

    fn prune_installers(&self, id: &str, keep: &Path) -> Result<()> {
        let dir = self.root.join("downloads");
        let prefix = format!("{id}-");
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(&dir)?
            .flatten()
            .filter(|e| e.path() != keep && installer_of(&e.file_name().to_string_lossy(), &prefix))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        files.sort_by_key(|f| std::cmp::Reverse(f.0));
        for (_, p) in files
            .into_iter()
            .skip(self.config.keep_installers.saturating_sub(1))
        {
            fs::remove_file(p)?;
        }
        Ok(())
    }

    pub fn updates(&self, cat: &Catalog) -> Vec<UpdateInfo> {
        self.state
            .installed
            .iter()
            .filter_map(|(id, inst)| {
                let app = cat.app(id)?;
                let latest = app.latest(self.config.channel, &self.config.platform)?;
                (latest.version > inst.version).then(|| UpdateInfo {
                    id: id.clone(),
                    name: app.name.clone(),
                    installed: inst.version.clone(),
                    available: latest.version.clone(),
                })
            })
            .collect()
    }

    pub fn rollback(&mut self, id: &str) -> Result<Version> {
        let _g = self.begin(&format!("roll back {id}"))?;
        let inst = self
            .state
            .installed
            .get(id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("{id} is not installed")))?;
        let app_dir = self.root.join("apps").join(id);
        let Some(prev) = inst
            .previous
            .iter()
            .rev()
            .find(|v| app_dir.join(v.to_string()).is_dir())
            .cloned()
        else {
            return Err(Error::NotFound(format!(
                "no earlier version of {id} is kept"
            )));
        };
        let mut previous: Vec<Version> = inst
            .previous
            .iter()
            .filter(|v| **v != prev)
            .cloned()
            .collect();
        previous.push(inst.version.clone());
        self.state.installed.insert(
            id.to_string(),
            Installed {
                version: prev.clone(),
                installed_at: Utc::now(),
                previous,
                ..inst.clone()
            },
        );
        self.start_pending("rollback", id, Some(&prev))?;
        self.save_state()?;
        self.end_pending()?;
        let name = inst
            .shortcut
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string());
        let note = match name {
            Some(n) => self
                .update_shortcut(id, &n)
                .err()
                .map(|e| format!("Start menu entry not updated: {e}")),
            None => None,
        };
        self.log(HistoryEntry {
            at: Utc::now(),
            app: id.to_string(),
            action: "rollback".into(),
            version: Some(prev.clone()),
            from: Some(inst.version),
            ok: true,
            detail: note.unwrap_or_default(),
        })?;
        Ok(prev)
    }

    pub fn uninstall(&mut self, id: &str) -> Result<()> {
        let _g = self.begin(&format!("uninstall {id}"))?;
        let inst = self
            .state
            .installed
            .remove(id)
            .ok_or_else(|| Error::NotFound(format!("{id} is not installed")))?;
        self.start_pending("uninstall", id, Some(&inst.version))?;
        self.save_state()?;
        fault("uninstall-after-state");
        let dir = self.root.join("apps").join(id);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        let note = self.remove_shortcut(&inst);
        self.end_pending()?;
        self.log(HistoryEntry {
            at: Utc::now(),
            app: id.to_string(),
            action: "uninstall".into(),
            version: None,
            from: Some(inst.version),
            ok: true,
            detail: note.unwrap_or_default(),
        })
    }

    pub fn entry_path(&self, id: &str) -> Result<PathBuf> {
        let inst = self
            .state
            .installed
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("{id} is not installed")))?;
        let entry = inst
            .entry
            .as_ref()
            .ok_or_else(|| Error::NotFound(format!("{id} declares no program to start")))?;
        let base = self
            .root
            .join("apps")
            .join(id)
            .join(inst.version.to_string())
            .canonicalize()?;
        let p = base.join(entry).canonicalize()?;
        if !p.starts_with(&base) {
            return Err(Error::Refused(format!(
                "{entry} points outside the install folder"
            )));
        }
        Ok(p)
    }

    pub fn launch(&self, id: &str, watch: std::time::Duration) -> Result<Launched> {
        let version = self.state.installed.get(id).map(|i| i.version.clone());
        let res = self.launch_inner(id, watch);
        let (ok, detail) = match &res {
            Ok(l) if l.running => (true, format!("started, process {}", l.pid)),
            Ok(l) => (
                true,
                format!("process {} ended right away with code 0", l.pid),
            ),
            Err(e) => (false, e.to_string()),
        };
        self.log(HistoryEntry {
            at: Utc::now(),
            app: id.to_string(),
            action: "launch".into(),
            version,
            from: None,
            ok,
            detail,
        })?;
        res
    }

    fn launch_inner(&self, id: &str, watch: std::time::Duration) -> Result<Launched> {
        use std::process::{Command, Stdio};
        let path = self.entry_path(id)?;
        let mut child = Command::new(&path)
            .current_dir(path.parent().unwrap_or(Path::new(".")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| Error::Launch(format!("{}: {}", path.display(), spawn_reason(&e))))?;
        let pid = child.id();
        let until = std::time::Instant::now() + watch;
        loop {
            if let Some(st) = child.try_wait()? {
                if st.success() {
                    return Ok(Launched {
                        path,
                        pid,
                        running: false,
                    });
                }
                return Err(Error::Launch(format!(
                    "{} {}",
                    path.display(),
                    exit_reason(&st)
                )));
            }
            if std::time::Instant::now() >= until {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(Launched {
            path,
            pid,
            running: true,
        })
    }

    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        let p = self.root.join("history.jsonl");
        if !p.exists() {
            return Ok(vec![]);
        }
        Ok(fs::read_to_string(p)?
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect())
    }

    fn log(&self, e: HistoryEntry) -> Result<()> {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("history.jsonl"))?;
        writeln!(f, "{}", serde_json::to_string(&e)?)?;
        Ok(())
    }

    fn save_state(&self) -> Result<()> {
        write_json_atomic(&self.root.join("state.json"), &self.state)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Launched {
    pub path: PathBuf,
    pub pid: u32,
    pub running: bool,
}

fn resumable(p: &Path) -> bool {
    p.extension().is_some_and(|x| x == "part")
        && p.file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.rsplit_once('-'))
            .is_some_and(|(_, h)| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn spawn_reason(e: &std::io::Error) -> String {
    match (e.kind(), e.raw_os_error()) {
        (_, Some(740)) if cfg!(windows) => {
            "the program asks for administrator rights; OpenHub does not elevate".into()
        }
        (_, Some(193)) | (_, Some(216)) if cfg!(windows) => {
            "the program is not valid for this version of Windows".into()
        }
        (_, Some(225)) if cfg!(windows) => "the program was blocked by antivirus software".into(),
        (std::io::ErrorKind::PermissionDenied, _) => {
            "permission denied (not executable or blocked)".into()
        }
        (std::io::ErrorKind::NotFound, _) => "the program file is missing".into(),
        _ => e.to_string(),
    }
}

fn exit_reason(st: &std::process::ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = st.signal() {
            return format!("stopped right after starting (signal {sig})");
        }
    }
    let Some(code) = st.code() else {
        return "stopped right after starting".into();
    };
    let hint = match code as u32 {
        0xC000_0135 => " (a required DLL is missing)",
        0xC000_007B => " (the program is for another architecture or damaged)",
        0xC000_0142 => " (a DLL failed to initialise)",
        0xC000_0005 => " (it crashed: access violation)",
        0xC000_0409 => " (it crashed: stack buffer overrun)",
        _ => "",
    };
    if cfg!(windows) && code < 0 {
        format!(
            "exited right after starting with code 0x{:08X}{hint}",
            code as u32
        )
    } else {
        format!("exited right after starting with code {code}{hint}")
    }
}

fn load(root: &Path) -> Result<(Config, State)> {
    let config: Config = read_json(&root.join("config.json"))?.ok_or_else(|| {
        Error::NotFound(format!(
            "{} has no config.json, run init first",
            root.display()
        ))
    })?;
    if config.trusted_keys.is_empty() && config.format == Format::Signed {
        return Err(Error::Invalid("config.json lists no trusted keys".into()));
    }
    let state = read_json(&root.join("state.json"))?.unwrap_or_default();
    Ok((config, state))
}

fn retryable(e: &Error, src: &Source) -> bool {
    matches!(src, Source::Https(_)) && matches!(e, Error::Network(_) | Error::Io(_))
}

#[derive(Serialize, Deserialize)]
struct CachedCatalog {
    source: String,
    signed: SignedCatalog,
}

fn read_json<T: for<'de> Deserialize<'de>>(p: &Path) -> Result<Option<T>> {
    match fs::read(p) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn write_json_atomic<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    let tmp = p.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(v)?)?;
        f.sync_all()?;
    }
    fs::rename(tmp, p)?;
    Ok(())
}

pub fn extract_zip(archive: &Path, dest: &Path, cancel: &AtomicBool) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    if zip.len() > MAX_ENTRIES {
        return Err(Error::Refused(format!(
            "archive has {} entries, limit {MAX_ENTRIES}",
            zip.len()
        )));
    }
    fs::create_dir_all(dest)?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let mut f = zip.by_index(i)?;
        let rel = f.enclosed_name().ok_or_else(|| {
            Error::Refused(format!(
                "archive entry {:?} escapes the install folder",
                f.name()
            ))
        })?;
        let out = dest.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut w = fs::File::create(&out)?;
        let n = std::io::copy(&mut (&mut f).take(MAX_UNPACKED - total + 1), &mut w)?;
        total += n;
        if total > MAX_UNPACKED {
            return Err(Error::Refused("archive unpacks to more than 16 GiB".into()));
        }
        #[cfg(unix)]
        if let Some(mode) = f.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&out, fs::Permissions::from_mode(mode & 0o755))?;
        }
    }
    Ok(())
}

use std::io::Read as _;

fn installer_of(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|r| r.strip_suffix(".msi").or_else(|| r.strip_suffix(".exe")))
        .is_some_and(|v| semver::Version::parse(v).is_ok())
}

fn remove_any(p: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(p),
        Ok(_) => fs::remove_file(p),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
