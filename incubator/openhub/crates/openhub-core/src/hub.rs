use chrono::{DateTime, Utc};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::catalog::{App, Artifact, ArtifactKind, Catalog, Channel, Release, SignedCatalog, TrustedKey, VerifyPolicy};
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
}

fn one() -> usize {
    1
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
}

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
        let config: Config = read_json(&root.join("config.json"))?
            .ok_or_else(|| Error::NotFound(format!("{} has no config.json, run init first", root.display())))?;
        if config.trusted_keys.is_empty() {
            return Err(Error::Invalid("config.json lists no trusted keys".into()));
        }
        let state = read_json(&root.join("state.json"))?.unwrap_or_default();
        Ok(Hub { root, config, state })
    }

    pub fn init(root: impl Into<PathBuf>, config: Config) -> Result<Hub> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        if root.join("config.json").exists() {
            return Err(Error::Refused(format!("{} is already initialised", root.display())));
        }
        write_json_atomic(&root.join("config.json"), &config)?;
        Hub::open(root)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn policy(&self, now: DateTime<Utc>, min_sequence: u64) -> VerifyPolicy<'_> {
        VerifyPolicy { trusted: &self.config.trusted_keys, threshold: self.config.threshold, now, min_sequence }
    }

    pub fn refresh(&mut self, now: DateTime<Utc>) -> Result<Catalog> {
        let mut last = None;
        for s in self.config.sources.clone().iter() {
            match self.refresh_from(s, now) {
                Ok(c) => return Ok(c),
                Err(e @ (Error::Signature(_) | Error::Rollback { .. } | Error::Expired(_))) => return Err(e),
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
        write_json_atomic(&self.root.join("catalog.json"), &CachedCatalog { source: src.to_string(), signed })?;
        self.state.seen_sequence = cat.sequence;
        self.save_state()?;
        Ok(cat)
    }

    pub fn catalog(&self, now: DateTime<Utc>) -> Result<(Catalog, Source)> {
        let cached: CachedCatalog = read_json(&self.root.join("catalog.json"))?
            .ok_or_else(|| Error::NotFound("no catalogue yet, refresh first".into()))?;
        let cat = cached.signed.verify(&self.policy(now, self.state.seen_sequence))?;
        Ok((cat, Source::parse(&cached.source)?))
    }

    pub fn plan(&self, cat: &Catalog, id: &str, version: Option<&Version>) -> Result<Plan> {
        let app = cat.app(id).ok_or_else(|| Error::NotFound(format!("app {id} is not in the catalogue")))?;
        let platform = &self.config.platform;
        let release = match version {
            Some(v) => app.release(v).ok_or_else(|| Error::NotFound(format!("{id} {v} is not in the catalogue")))?,
            None => app
                .latest(self.config.channel, platform)
                .ok_or_else(|| Error::NotFound(format!("{id} has no {:?} release for {platform}", self.config.channel)))?,
        };
        let artifact = release
            .artifact_for(platform)
            .ok_or_else(|| Error::NotFound(format!("{id} {} has no build for {platform}", release.version)))?;
        let from = self.state.installed.get(id).map(|i| i.version.clone());
        let action = match &from {
            None => Action::Install,
            Some(v) if v < &release.version => Action::Update,
            Some(v) if v == &release.version => Action::Reinstall,
            Some(_) => Action::Downgrade,
        };
        Ok(Plan { app: app.clone(), release: release.clone(), artifact: artifact.clone(), action, from })
    }

    pub fn execute(&mut self, plan: &Plan, source: &Source, mut progress: impl FnMut(u64, u64)) -> Result<Outcome> {
        let id = plan.app.id.clone();
        let res = self.execute_inner(plan, source, &mut progress);
        let (ok, detail) = match &res {
            Ok(Outcome::Installed { .. }) => (true, String::new()),
            Ok(Outcome::InstallerReady { path }) => (true, format!("verified installer saved to {}", path.display())),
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

    fn execute_inner(&mut self, plan: &Plan, source: &Source, progress: &mut impl FnMut(u64, u64)) -> Result<Outcome> {
        let id = &plan.app.id;
        let ver = plan.release.version.to_string();
        let staging = self.root.join("staging");
        fs::create_dir_all(&staging)?;
        let part = staging.join(format!("{id}-{ver}.part"));
        let src = source.resolve(&plan.artifact.url)?;
        {
            let (reader, len) = src.open()?;
            if let Some(len) = len {
                if len != plan.artifact.size {
                    return Err(Error::Integrity(format!("server reports {len} bytes, catalogue says {}", plan.artifact.size)));
                }
            }
            let file = fs::File::create(&part)?;
            let r = copy_verified(reader, BufWriter::new(file), plan.artifact.size, &plan.artifact.sha256, &mut *progress);
            if let Err(e) = r {
                let _ = fs::remove_file(&part);
                return Err(e);
            }
        }
        if plan.artifact.kind != ArtifactKind::Zip {
            let dir = self.root.join("downloads");
            fs::create_dir_all(&dir)?;
            let ext = if plan.artifact.kind == ArtifactKind::Msi { "msi" } else { "exe" };
            let path = dir.join(format!("{id}-{ver}.{ext}"));
            fs::rename(&part, &path)?;
            return Ok(Outcome::InstallerReady { path });
        }
        let app_dir = self.root.join("apps").join(id);
        fs::create_dir_all(&app_dir)?;
        let tmp = app_dir.join(format!(".{ver}.tmp"));
        if tmp.exists() {
            fs::remove_dir_all(&tmp)?;
        }
        if let Err(e) = extract_zip(&part, &tmp) {
            let _ = fs::remove_dir_all(&tmp);
            let _ = fs::remove_file(&part);
            return Err(e);
        }
        fs::remove_file(&part)?;
        if let Some(entry) = &plan.artifact.entry {
            if !tmp.join(entry).is_file() {
                fs::remove_dir_all(&tmp)?;
                return Err(Error::Integrity(format!("entry {entry} is missing in the archive")));
            }
        }
        let target = app_dir.join(&ver);
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        fs::rename(&tmp, &target)?;

        let mut previous = self.state.installed.get(id).map(|i| i.previous.clone()).unwrap_or_default();
        if let Some(old) = &plan.from {
            if old != &plan.release.version {
                previous.retain(|v| v != old);
                previous.push(old.clone());
            }
        }
        previous.retain(|v| v != &plan.release.version);
        while previous.len() > KEEP_PREVIOUS {
            let gone = previous.remove(0);
            let _ = fs::remove_dir_all(app_dir.join(gone.to_string()));
        }
        self.state.installed.insert(
            id.clone(),
            Installed {
                version: plan.release.version.clone(),
                channel: plan.release.channel,
                installed_at: Utc::now(),
                entry: plan.artifact.entry.clone(),
                previous,
            },
        );
        self.save_state()?;
        Ok(Outcome::Installed { path: target })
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
        let inst = self.state.installed.get(id).cloned().ok_or_else(|| Error::NotFound(format!("{id} is not installed")))?;
        let app_dir = self.root.join("apps").join(id);
        let Some(prev) = inst.previous.iter().rev().find(|v| app_dir.join(v.to_string()).is_dir()).cloned() else {
            return Err(Error::NotFound(format!("no earlier version of {id} is kept")));
        };
        let mut previous: Vec<Version> = inst.previous.iter().filter(|v| **v != prev).cloned().collect();
        previous.push(inst.version.clone());
        self.state.installed.insert(
            id.to_string(),
            Installed { version: prev.clone(), installed_at: Utc::now(), previous, ..inst.clone() },
        );
        self.save_state()?;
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
        let inst = self.state.installed.remove(id).ok_or_else(|| Error::NotFound(format!("{id} is not installed")))?;
        let dir = self.root.join("apps").join(id);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        self.save_state()?;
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
        let inst = self.state.installed.get(id).ok_or_else(|| Error::NotFound(format!("{id} is not installed")))?;
        let entry = inst.entry.as_ref().ok_or_else(|| Error::NotFound(format!("{id} declares no program to start")))?;
        let base = self.root.join("apps").join(id).join(inst.version.to_string()).canonicalize()?;
        let p = base.join(entry).canonicalize()?;
        if !p.starts_with(&base) {
            return Err(Error::Refused(format!("{entry} points outside the install folder")));
        }
        Ok(p)
    }

    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        let p = self.root.join("history.jsonl");
        if !p.exists() {
            return Ok(vec![]);
        }
        fs::read_to_string(p)?.lines().filter(|l| !l.trim().is_empty()).map(|l| Ok(serde_json::from_str(l)?)).collect()
    }

    fn log(&self, e: HistoryEntry) -> Result<()> {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(self.root.join("history.jsonl"))?;
        writeln!(f, "{}", serde_json::to_string(&e)?)?;
        Ok(())
    }

    fn save_state(&self) -> Result<()> {
        write_json_atomic(&self.root.join("state.json"), &self.state)
    }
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

pub fn extract_zip(archive: &Path, dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    if zip.len() > MAX_ENTRIES {
        return Err(Error::Refused(format!("archive has {} entries, limit {MAX_ENTRIES}", zip.len())));
    }
    fs::create_dir_all(dest)?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let rel = f
            .enclosed_name()
            .ok_or_else(|| Error::Refused(format!("archive entry {:?} escapes the install folder", f.name())))?;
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
