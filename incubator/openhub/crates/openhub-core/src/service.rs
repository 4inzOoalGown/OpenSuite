use chrono::{DateTime, Utc};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use std::collections::BTreeMap;

use crate::authenticode::{Publisher, Signature};
use crate::catalog::{decode_public, Channel, SignedCatalog, TrustedKey, VerifyPolicy};
use crate::error::{Error, ErrorInfo, Result};
use crate::hub::{
    Config, FileCheck, Format, HistoryEntry, Hub, Launched, Outcome, SourceConfig, Stage,
};
use crate::queue;
use crate::source::Source;
use crate::view::{overview, Overview};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Progress {
    pub id: String,
    pub item: Option<u64>,
    pub stage: Stage,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Status {
    Setup {
        root: String,
    },
    Ready {
        root: String,
        overview: Box<Overview>,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct SetupArgs {
    pub source: String,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default = "one")]
    pub threshold: usize,
    pub channel: Channel,
}

fn one() -> usize {
    1
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum InstallResult {
    Installed {
        id: String,
        version: String,
        path: String,
        notes: Vec<String>,
        signature: Option<Signature>,
        publisher: Publisher,
    },
    Installer {
        id: String,
        version: String,
        path: String,
        signature: Signature,
        publisher: Publisher,
    },
}

pub fn status(root: &Path) -> Status {
    let r = root.display().to_string();
    match Hub::open(root) {
        Ok(hub) => Status::Ready {
            root: r,
            overview: Box::new(overview(&hub, Utc::now())),
        },
        Err(_) => Status::Setup { root: r },
    }
}

pub fn parse_key(text: &str) -> Result<TrustedKey> {
    let key: TrustedKey = serde_json::from_str(text.trim()).map_err(|_| {
        Error::Invalid("a public key must be the JSON file written by openhub keygen".into())
    })?;
    decode_public(&key)?;
    Ok(key)
}

pub fn setup(root: &Path, a: SetupArgs) -> Result<Status> {
    let keys = a
        .keys
        .iter()
        .filter(|k| !k.trim().is_empty())
        .map(|k| parse_key(k))
        .collect::<Result<Vec<_>>>()?;
    let config = Config::new(
        vec![a.source.trim().to_string()],
        keys,
        a.threshold,
        a.channel,
    );
    match a.root.as_deref().filter(|r| !r.trim().is_empty()) {
        Some(r) => Hub::init_tuf(
            root,
            Config {
                format: Format::Tuf,
                threshold: config.threshold.max(1),
                ..config
            },
            r.as_bytes(),
        )?,
        None => Hub::init(root, config)?,
    };
    Ok(status(root))
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UseTufArgs {
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub root: Option<String>,
}

pub fn use_tuf(root: &Path, a: UseTufArgs) -> Result<Status> {
    let file = a.root.as_deref().filter(|r| !r.trim().is_empty());
    Hub::open(root)?.use_tuf(a.source.as_deref(), file.map(str::as_bytes), Utc::now())?;
    Ok(status(root))
}

pub fn refresh(root: &Path) -> Result<Status> {
    Hub::open(root)?.refresh(Utc::now())?;
    Ok(status(root))
}

pub fn install(
    root: &Path,
    id: &str,
    version: Option<&str>,
    cancel: &AtomicBool,
    progress: impl FnMut(Stage, u64, u64),
) -> Result<InstallResult> {
    let mut hub = Hub::open(root)?;
    let v = hub.catalog(Utc::now())?;
    let want = version
        .map(Version::parse)
        .transpose()
        .map_err(|e| Error::Invalid(format!("version: {e}")))?;
    let plan = hub.plan(&v.catalog, id, want.as_ref())?;
    let version = plan.release.version.to_string();
    Ok(match hub.execute_staged(&plan, &v, cancel, progress)? {
        Outcome::Installed {
            path,
            notes,
            signature,
            publisher,
        } => InstallResult::Installed {
            id: id.into(),
            version,
            path: path.display().to_string(),
            notes,
            signature,
            publisher,
        },
        Outcome::InstallerReady {
            path,
            signature,
            publisher,
        } => InstallResult::Installer {
            id: id.into(),
            version,
            path: path.display().to_string(),
            signature,
            publisher,
        },
    })
}

pub fn rollback(root: &Path, id: &str) -> Result<String> {
    Ok(Hub::open(root)?.rollback(id)?.to_string())
}

pub fn uninstall(root: &Path, id: &str) -> Result<()> {
    Hub::open(root)?.uninstall(id)
}

pub fn launch(root: &Path, id: &str) -> Result<Launched> {
    Hub::open(root)?.launch(id, std::time::Duration::from_millis(1500))
}

pub fn local_apps() -> crate::local::LocalApps {
    crate::local::local_apps()
}

pub fn launch_local(root: &Path, name: &str) -> Result<Launched> {
    let res = crate::local::launch_local(name, std::time::Duration::from_millis(1500));
    let (shown, version, out) = match res {
        Ok((app, l)) => (app.name, app.version, Ok(l)),
        Err(e) => (name.to_string(), None, Err(e)),
    };
    if let Ok(hub) = Hub::open(root) {
        let _ = hub.log_local_launch(&shown, version.as_deref(), &out);
    }
    out
}

pub fn history(root: &Path) -> Result<Vec<HistoryEntry>> {
    Hub::open(root)?.history()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Settings {
    pub channel: Option<Channel>,
    pub keep_installers: Option<usize>,
    pub threshold: Option<usize>,
    pub add_key: Option<String>,
    pub remove_key: Option<String>,
    pub proxy: Option<String>,
    pub roots: Option<crate::net::Roots>,
    pub ca_file: Option<Option<PathBuf>>,
    pub start_menu: Option<bool>,
    pub sources: Option<Vec<SourceConfig>>,
    pub publisher_keys: Option<BTreeMap<String, Vec<String>>>,
}

pub fn configure(root: &Path, s: Settings) -> Result<Status> {
    let add = s.add_key.as_deref().map(parse_key).transpose()?;
    Hub::open(root)?.update_config("change settings", |c| {
        if let Some(ch) = s.channel {
            c.channel = ch;
        }
        if let Some(n) = s.keep_installers {
            c.keep_installers = n;
        }
        if let Some(k) = add {
            if c.trusted_keys.iter().any(|t| t.key_id == k.key_id) {
                return Err(Error::Invalid(format!(
                    "key {} is already trusted",
                    k.key_id
                )));
            }
            c.trusted_keys.push(k);
        }
        if let Some(id) = &s.remove_key {
            let before = c.trusted_keys.len();
            c.trusted_keys.retain(|t| &t.key_id != id);
            if c.trusted_keys.len() == before {
                return Err(Error::NotFound(format!("key {id} is not trusted")));
            }
            let want = s.threshold.unwrap_or(c.threshold);
            if c.trusted_keys.len() < want {
                return Err(Error::Refused(format!(
                    "removing key {id} would leave {} trusted key(s) for a threshold of {want}; lower the threshold first",
                    c.trusted_keys.len()
                )));
            }
        }
        if let Some(t) = s.threshold {
            c.threshold = t;
        }
        if let Some(p) = &s.proxy {
            c.network.proxy = p.trim().to_string();
        }
        if let Some(r) = &s.roots {
            c.network.roots = r.clone();
        }
        if let Some(f) = &s.ca_file {
            c.network.ca_file = f.clone();
        }
        if let Some(b) = s.start_menu {
            c.start_menu = b;
        }
        if let Some(list) = &s.sources {
            c.sources = list
                .iter()
                .map(|x| SourceConfig {
                    name: x.name.trim().to_string(),
                    url: x.url.trim().to_string(),
                    enabled: x.enabled,
                })
                .collect();
        }
        if let Some(p) = &s.publisher_keys {
            c.publisher_keys = p
                .iter()
                .map(|(k, v)| {
                    let mut keys: Vec<String> = v.iter().map(|x| x.trim().to_lowercase()).collect();
                    keys.sort();
                    keys.dedup();
                    (k.trim().to_string(), keys)
                })
                .collect();
        }
        Ok(())
    })?;
    Ok(status(root))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Probe {
    pub url: String,
    pub ok: bool,
    pub format: Format,
    pub detail: String,
    pub apps: usize,
    pub millis: u64,
    pub error: Option<ErrorInfo>,
}

fn probe_signed(hub: &Hub, url: &str, now: DateTime<Utc>) -> Result<(String, usize)> {
    let raw = Source::parse(url)?.read_small(&hub.config.network)?;
    let signed: SignedCatalog = serde_json::from_slice(&raw)?;
    let (cat, keys) = signed.verify_keys(&VerifyPolicy {
        trusted: &hub.config.trusted_keys,
        threshold: hub.config.threshold,
        now,
        min_sequence: hub.state.seen_sequence,
    })?;
    Ok((
        format!(
            "signed catalogue, sequence {}, signed by {}, valid until {}",
            cat.sequence,
            keys.join(", "),
            cat.expires.format("%Y-%m-%d %H:%M UTC")
        ),
        cat.apps.len(),
    ))
}

fn probe_into(hub: &Hub, dir: &Path, url: &str, now: DateTime<Utc>) -> Result<(String, usize)> {
    let live = crate::tuf::Store::new(hub.root());
    std::fs::create_dir_all(dir.join("datastore"))?;
    std::fs::write(dir.join("root.json"), live.anchor()?)?;
    if let Ok(rd) = std::fs::read_dir(live.dir().join("datastore")) {
        for e in rd.flatten() {
            if e.file_type()?.is_file() {
                std::fs::copy(e.path(), dir.join("datastore").join(e.file_name()))?;
            }
        }
    }
    let l = crate::tuf::Store::at(dir.to_path_buf()).update(
        url,
        &hub.config.network,
        hub.state.tuf.as_ref(),
        now,
    )?;
    Ok((
        format!(
            "TUF repository, {}, valid until {}",
            l.state.versions(),
            l.state.expires().format("%Y-%m-%d %H:%M UTC")
        ),
        l.catalog.apps.len(),
    ))
}

fn probe_tuf(hub: &Hub, url: &str, now: DateTime<Utc>) -> Result<(String, usize)> {
    let dir = hub.root().join(format!(
        "probe-{}-{}",
        std::process::id(),
        now.timestamp_nanos_opt().unwrap_or_default()
    ));
    let out = probe_into(hub, &dir, url, now);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

pub fn test_source(root: &Path, url: &str) -> Result<Probe> {
    let hub = Hub::open(root)?;
    let url = url.trim().to_string();
    Source::parse(&url)?;
    let started = std::time::Instant::now();
    let now = Utc::now();
    let res = match hub.config.format {
        Format::Signed => probe_signed(&hub, &url, now),
        Format::Tuf => probe_tuf(&hub, &url, now),
    };
    let millis = started.elapsed().as_millis() as u64;
    Ok(match res {
        Ok((detail, apps)) => Probe {
            url,
            ok: true,
            format: hub.config.format,
            detail,
            apps,
            millis,
            error: None,
        },
        Err(e) => Probe {
            url,
            ok: false,
            format: hub.config.format,
            detail: String::new(),
            apps: 0,
            millis,
            error: Some(e.info()),
        },
    })
}

pub fn folder_to_open(root: &Path, path: &str) -> Result<PathBuf> {
    let downloads = root
        .join("downloads")
        .canonicalize()
        .map_err(|_| Error::NotFound("no verified installer has been downloaded yet".into()))?;
    let p = PathBuf::from(path.trim());
    let p = p
        .canonicalize()
        .map_err(|_| Error::NotFound(format!("{} does not exist", p.display())))?;
    let dir = if p.is_dir() {
        p
    } else {
        p.parent().map(Path::to_path_buf).unwrap_or_default()
    };
    if dir != downloads {
        return Err(Error::Refused(
            "only the folder of verified installers can be opened".into(),
        ));
    }
    Ok(dir)
}

pub fn verify_files(root: &Path, id: &str) -> Result<FileCheck> {
    Hub::open(root)?.verify_files(id, Utc::now())
}

fn arg<T: for<'de> Deserialize<'de>>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|e| Error::Invalid(format!("argument {name}: {e}")))
}

pub fn dispatch(
    root: &Path,
    cmd: &str,
    args: &Value,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&Progress),
) -> Result<Value> {
    let item = || arg::<u64>(args, "item");
    Ok(match cmd {
        "get_status" => json!(status(root)),
        "setup_hub" => json!(setup(root, arg(args, "args")?)?),
        "refresh" => json!(refresh(root)?),
        "install" => {
            let id: String = arg(args, "id")?;
            let version: Option<String> = arg(args, "version")?;
            json!(install(
                root,
                &id,
                version.as_deref(),
                cancel,
                |stage, done, total| {
                    progress(&Progress {
                        id: id.clone(),
                        item: None,
                        stage,
                        done,
                        total,
                    })
                }
            )?)
        }
        "test_source" => json!(test_source(root, &arg::<String>(args, "url")?)?),
        "verify_files" => json!(verify_files(root, &arg::<String>(args, "id")?)?),
        "open_folder" => json!(folder_to_open(root, &arg::<String>(args, "path")?)?),
        "queue_list" => json!(queue::read(root)?),
        "queue_add" => {
            let id: String = arg(args, "id")?;
            let version: Option<String> = arg(args, "version")?;
            let v = version
                .as_deref()
                .map(semver::Version::parse)
                .transpose()
                .map_err(|e| Error::Invalid(format!("version: {e}")))?;
            queue::add(root, &id, v.as_ref(), Utc::now())?;
            json!(queue::read(root)?)
        }
        "queue_cancel" => json!(queue::cancel(root, item()?, Utc::now())?),
        "queue_retry" => json!(queue::retry(root, item()?)?),
        "queue_clear" => json!(queue::clear(root)?),
        "queue_pause" => json!(queue::pause(root, arg(args, "paused")?)?),
        "queue_restore" => json!(queue::restore(root, Utc::now())?),
        "queue_run" => json!(queue::run_next(root, cancel, Utc::now, |i| {
            if let Some(stage) = i.stage {
                progress(&Progress {
                    id: i.app.clone(),
                    item: Some(i.item),
                    stage,
                    done: i.done,
                    total: i.total,
                })
            }
        })?),
        "rollback" => json!(rollback(root, &arg::<String>(args, "id")?)?),
        "uninstall" => {
            uninstall(root, &arg::<String>(args, "id")?)?;
            Value::Null
        }
        "launch" => json!(launch(root, &arg::<String>(args, "id")?)?),
        "local_apps" => json!(local_apps()),
        "launch_local" => json!(launch_local(root, &arg::<String>(args, "name")?)?),
        "history" => json!(history(root)?),
        "configure" => json!(configure(root, arg(args, "settings")?)?),
        "use_tuf" => json!(use_tuf(root, arg(args, "args")?)?),
        other => return Err(Error::NotFound(format!("unknown command {other}"))),
    })
}
