use crate::history::{self, Loaded, Snapshot};
use crate::report::{self, Format};
use crate::{assess, inventory, Inventory};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, String>;

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| format!("{key}: {e}")),
    }
}

pub struct Refreshed {
    pub inventory: Inventory,
    pub skipped: usize,
    pub truncated: bool,
    pub error: Option<String>,
}

fn assessed(dir: &Path, fixture: Option<&Path>) -> (Inventory, Result<Loaded>) {
    let mut inv = inventory(fixture);
    let past = history::load(dir);
    if let Ok(p) = &past {
        assess::apply(&mut inv, &p.snapshots);
    }
    (inv, past)
}

pub fn assessed_inventory(dir: &Path, fixture: Option<&Path>) -> Inventory {
    assessed(dir, fixture).0
}

pub fn refresh(dir: &Path, fixture: Option<&Path>) -> Refreshed {
    let (inventory, past) = assessed(dir, fixture);
    let saved = history::append(dir, &history::snapshot(&inventory)).err();
    let (skipped, truncated, unread) = match past {
        Ok(p) => (p.skipped, p.truncated, None),
        Err(e) => (0, false, Some(e)),
    };
    Refreshed {
        inventory,
        skipped,
        truncated,
        error: saved.or(unread),
    }
}

pub fn history(dir: &Path, source: Option<&str>) -> Result<Vec<Snapshot>> {
    let all = history::read(dir)?;
    Ok(match source {
        Some(s) => all.into_iter().filter(|h| h.source == s).collect(),
        None => all,
    })
}

const DEVICE_PREFIXES: &[&str] = &[
    "/dev/", "/proc/", "/sys/", "\\\\.\\", "\\\\?\\", "//./", "//?/",
];

pub fn check_report_path(path: &Path, format: Format) -> Result<PathBuf> {
    let s = path.to_string_lossy();
    if DEVICE_PREFIXES
        .iter()
        .any(|p| s.to_ascii_lowercase().starts_with(p))
    {
        return Err(format!(
            "{s} is a device path; reports are written to files only"
        ));
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !format.extensions().contains(&ext.as_str()) {
        return Err(format!(
            "the file name must end with .{}",
            format.extensions()[0]
        ));
    }
    if let Ok(m) = std::fs::symlink_metadata(path) {
        if !m.file_type().is_file() {
            return Err(format!("{s} exists and is not a regular file"));
        }
    }
    match path.parent() {
        Some(p) if p.as_os_str().is_empty() || p.is_dir() => Ok(path.to_path_buf()),
        _ => Err(format!("the folder for {s} does not exist")),
    }
}

pub fn export_report(inv: &Inventory, path: &Path, format: Format) -> Result<u64> {
    let path = check_report_path(path, format)?;
    let body = report::render(inv, format);
    std::fs::write(&path, &body).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(body.len() as u64)
}

pub fn dispatch(dir: &Path, cmd: &str, args: &Value) -> Result<Value> {
    let fixture: Option<PathBuf> = arg(args, "fixture")?;
    let fixture = fixture.as_deref();
    Ok(match cmd {
        "get_inventory" => {
            let r = refresh(dir, fixture);
            let mut v = json!(r.inventory);
            v["history_skipped"] = json!(r.skipped);
            v["history_truncated"] = json!(r.truncated);
            if let Some(e) = r.error {
                v["history_error"] = json!(e);
            }
            v
        }
        "history" => {
            let source: Option<String> = arg(args, "source")?;
            json!(history(dir, source.as_deref())?)
        }
        "report" => {
            let f = Format::parse(&arg::<String>(args, "format")?.unwrap_or("text".into()))?;
            json!(report::render(&assessed_inventory(dir, fixture), f))
        }
        "export_report" => {
            let path: PathBuf = arg(args, "path")?.ok_or("path: missing")?;
            let f = match arg::<String>(args, "format")? {
                Some(f) => Format::parse(&f)?,
                None => Format::from_path(&path),
            };
            let n = export_report(&assessed_inventory(dir, fixture), &path, f)?;
            json!({ "path": path.display().to_string(), "bytes": n })
        }
        other => return Err(format!("unknown command {other}")),
    })
}
