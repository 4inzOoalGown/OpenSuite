use chrono::Utc;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::catalog::{decode_public, Channel, TrustedKey};
use crate::error::{Error, Result};
use crate::hub::{Config, HistoryEntry, Hub, Outcome};
use crate::view::{overview, Overview};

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
    pub keys: Vec<String>,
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
    },
    Installer {
        id: String,
        version: String,
        path: String,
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
    Hub::init(
        root,
        Config::new(
            vec![a.source.trim().to_string()],
            keys,
            a.threshold,
            a.channel,
        ),
    )?;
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
    progress: impl FnMut(u64, u64),
) -> Result<InstallResult> {
    let mut hub = Hub::open(root)?;
    let v = hub.catalog(Utc::now())?;
    let want = version
        .map(Version::parse)
        .transpose()
        .map_err(|e| Error::Invalid(format!("version: {e}")))?;
    let plan = hub.plan(&v.catalog, id, want.as_ref())?;
    let version = plan.release.version.to_string();
    Ok(match hub.execute(&plan, &v, cancel, progress)? {
        Outcome::Installed { path } => InstallResult::Installed {
            id: id.into(),
            version,
            path: path.display().to_string(),
        },
        Outcome::InstallerReady { path } => InstallResult::Installer {
            id: id.into(),
            version,
            path: path.display().to_string(),
        },
    })
}

pub fn rollback(root: &Path, id: &str) -> Result<String> {
    Ok(Hub::open(root)?.rollback(id)?.to_string())
}

pub fn uninstall(root: &Path, id: &str) -> Result<()> {
    Hub::open(root)?.uninstall(id)
}

pub fn launch(root: &Path, id: &str) -> Result<PathBuf> {
    let p = Hub::open(root)?.entry_path(id)?;
    std::process::Command::new(&p)
        .current_dir(p.parent().unwrap_or(Path::new(".")))
        .spawn()?;
    Ok(p)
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
            c.threshold = c.threshold.min(c.trusted_keys.len().max(1));
        }
        if let Some(t) = s.threshold {
            c.threshold = t;
        }
        Ok(())
    })?;
    Ok(status(root))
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
    progress: &mut dyn FnMut(&str, u64, u64),
) -> Result<Value> {
    Ok(match cmd {
        "get_status" => json!(status(root)),
        "setup_hub" => json!(setup(root, arg(args, "args")?)?),
        "refresh" => json!(refresh(root)?),
        "install" => {
            let id: String = arg(args, "id")?;
            let version: Option<String> = arg(args, "version")?;
            json!(install(root, &id, version.as_deref(), cancel, |d, t| {
                progress(&id, d, t)
            })?)
        }
        "rollback" => json!(rollback(root, &arg::<String>(args, "id")?)?),
        "uninstall" => {
            uninstall(root, &arg::<String>(args, "id")?)?;
            Value::Null
        }
        "launch" => json!(launch(root, &arg::<String>(args, "id")?)?
            .display()
            .to_string()),
        "history" => json!(history(root)?),
        "configure" => json!(configure(root, arg(args, "settings")?)?),
        other => return Err(Error::NotFound(format!("unknown command {other}"))),
    })
}
