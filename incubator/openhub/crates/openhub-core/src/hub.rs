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
use crate::digest::copy_verified;
use crate::error::{Error, Result};
use crate::source::Source;

const KEEP_PREVIOUS: usize = 2;
const MAX_UNPACKED: u64 = 16 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 200_000;

pub fn current_platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub sources: Vec<String>,
    pub trusted_keys: Vec<TrustedKey>,
    #[serde(default = "one")]
    pub threshold: usize,
    #[serde(default = "stable")]
    pub channel: Channel,
    #[serde(default = "current_platform")]
    pub platform: String,
    #[serde(default = "three")]
    pub keep_installers: usize,
}

impl Config {
    pub fn new(
        sources: Vec<String>,
        trusted_keys: Vec<TrustedKey>,
        threshold: usize,
        channel: Channel,
    ) -> Config {
        Config {
            sources,
            trusted_keys,
            threshold,
            channel,
            platform: current_platform(),
            keep_installers: 3,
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
        if self.trusted_keys.is_empty() {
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
        if self.threshold == 0 || self.threshold > self.trusted_keys.len() {
            return Err(Error::Invalid(format!(
                "threshold must be between 1 and the number of trusted keys ({})",
                self.trusted_keys.len()
            )));
        }
        if self.keep_installers == 0 {
            return Err(Error::Invalid("keep_installers must be at least 1".into()));
        }
        Ok(())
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
}

pub struct Verified {
    pub catalog: Catalog,
    pub source: Source,
    pub key_ids: Vec<String>,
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
    match file.try_lock() {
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
    pub installed: BTreeMap<String, Installed>,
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
    Installed { path: PathBuf },
    InstallerReady { path: PathBuf },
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
        let staging = self.root.join("staging");
        if staging.is_dir() {
            for e in fs::read_dir(&staging)?.flatten() {
                let p = e.path();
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
            self.reconcile_app(&p.app)?;
            self.log(HistoryEntry {
                at: Utc::now(),
                app: p.app.clone(),
                action: "recover".into(),
                version: p.version.clone(),
                from: None,
                ok: true,
                detail: format!(
                    "interrupted {} (process {}, started {}) was cleaned up",
                    p.op,
                    p.pid,
                    p.started.format("%Y-%m-%d %H:%M:%S UTC")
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
                    fs::remove_dir_all(e.path())?;
                }
            } else if name.starts_with('.') && name.ends_with(".tmp") {
                fs::remove_dir_all(e.path())?;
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
                fs::remove_dir_all(e.path())?;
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
        let mut last = None;
        for s in self.config.sources.clone().iter() {
            match self.refresh_from(s, now) {
                Ok(c) => return Ok(c),
                Err(e @ (Error::Signature(_) | Error::Rollback { .. } | Error::Expired(_))) => {
                    return Err(e)
                }
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| Error::Invalid("no catalogue source configured".into())))
    }

    fn refresh_from(&mut self, src: &str, now: DateTime<Utc>) -> Result<Catalog> {
        let source = Source::parse(src)?;
        let raw = source.read_small()?;
        let signed: SignedCatalog = serde_json::from_slice(&raw)?;
        let cat = signed.verify(&self.policy(now, self.state.seen_sequence))?;
        write_json_atomic(
            &self.root.join("catalog.json"),
            &CachedCatalog {
                source: src.to_string(),
                signed,
            },
        )?;
        self.state.seen_sequence = cat.sequence;
        self.save_state()?;
        Ok(cat)
    }

    pub fn catalog(&self, now: DateTime<Utc>) -> Result<Verified> {
        let cached: CachedCatalog = read_json(&self.root.join("catalog.json"))?
            .ok_or_else(|| Error::NotFound("no catalogue yet, refresh first".into()))?;
        let (catalog, key_ids) = cached
            .signed
            .verify_keys(&self.policy(now, self.state.seen_sequence))?;
        Ok(Verified {
            catalog,
            source: Source::parse(&cached.source)?,
            key_ids,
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
        let plan = self.plan(&v.catalog, &id, Some(&plan.release.version))?;
        self.start_pending(&op, &id, Some(&plan.release.version))?;
        let res = self.execute_inner(&plan, v, cancel, &mut progress);
        if res.is_err() {
            self.reload()?;
            self.reconcile_app(&id)?;
        }
        self.end_pending()?;
        let (ok, detail) = match &res {
            Ok(Outcome::Installed { .. }) => (true, String::new()),
            Ok(Outcome::InstallerReady { path }) => (
                true,
                format!("verified installer saved to {}", path.display()),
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
        let (reader, len) = src.open()?;
        if let Some(len) = len {
            if len != a.size {
                return Err(Error::Integrity(format!(
                    "server reports {len} bytes, catalogue says {}",
                    a.size
                )));
            }
        }
        let file = fs::File::create(part)?;
        let mut w = BufWriter::new(file);
        copy_verified(reader, &mut w, a.size, &a.sha256, cancel, &mut *progress)?;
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
        let part = staging.join(format!("{id}-{ver}.part"));
        let src = v.source.resolve(&plan.artifact.url)?;
        let mut attempt = 0u64;
        loop {
            attempt += 1;
            match self.download(&src, &plan.artifact, &part, cancel, progress) {
                Ok(()) => break,
                Err(e) => {
                    let _ = fs::remove_file(&part);
                    if attempt < 3 && retryable(&e, &src) && !cancel.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_secs(attempt * 2));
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
            self.prune_installers(id, &path)?;
            return Ok(Outcome::InstallerReady { path });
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
        fault("after-extract");
        let target = app_dir.join(&ver);
        let backup = app_dir.join(format!(".{ver}.bak"));
        if target.exists() {
            fs::rename(&target, &backup)?;
        }
        fs::rename(&tmp, &target)?;
        fault("after-move");

        let old = self.state.installed.get(id).cloned();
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
        Ok(Outcome::Installed { path: target })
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
        self.log(HistoryEntry {
            at: Utc::now(),
            app: id.to_string(),
            action: "rollback".into(),
            version: Some(prev.clone()),
            from: Some(inst.version),
            ok: true,
            detail: String::new(),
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
        self.end_pending()?;
        self.log(HistoryEntry {
            at: Utc::now(),
            app: id.to_string(),
            action: "uninstall".into(),
            version: None,
            from: Some(inst.version),
            ok: true,
            detail: String::new(),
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

fn load(root: &Path) -> Result<(Config, State)> {
    let config: Config = read_json(&root.join("config.json"))?.ok_or_else(|| {
        Error::NotFound(format!(
            "{} has no config.json, run init first",
            root.display()
        ))
    })?;
    if config.trusted_keys.is_empty() {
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
