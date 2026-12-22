use crate::run::{Outcome, Profile, RunResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const DIR: &str = "results";
pub const KEEP: usize = 500;
pub const REFERENCES: &str = "references.json";
const MAX_REFERENCES: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub id: String,
    pub label: Option<String>,
    pub started: u64,
    pub duration_ms: u64,
    pub profile: Profile,
    pub outcome: Outcome,
    pub cpu_model: String,
    pub threads: usize,
    pub tests: usize,
    pub repetitions: u32,
    pub methodology_version: String,
    pub app_version: String,
    pub build: String,
    #[serde(default)]
    pub reference: bool,
}

pub fn summary(r: &RunResult) -> Summary {
    Summary {
        id: r.id.clone(),
        label: r.label.clone(),
        started: r.started,
        duration_ms: r.duration_ms,
        profile: r.config.profile,
        outcome: r.outcome,
        cpu_model: r.system.cpu_model.clone(),
        threads: r.threads,
        tests: r.tests.len(),
        repetitions: r.config.repetitions,
        methodology_version: r.methodology_version.clone(),
        app_version: r.app_version.clone(),
        build: r.build.clone(),
        reference: false,
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn dir(data: &Path) -> PathBuf {
    data.join(DIR)
}

fn file(data: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err(format!("invalid run id {id:?}"));
    }
    Ok(dir(data).join(format!("{id}.json")))
}

pub fn save(data: &Path, r: &RunResult) -> Result<(), String> {
    let d = dir(data);
    fs::create_dir_all(&d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    let p = file(data, &r.id)?;
    let tmp = p.with_extension("json.tmp");
    let mut clean = r.clone();
    clean.history_error = None;
    let body = serde_json::to_vec_pretty(&clean).map_err(|e| e.to_string())?;
    fs::write(&tmp, body).map_err(|e| format!("cannot write history: {e}"))?;
    fs::rename(&tmp, &p).map_err(|e| format!("cannot write history: {e}"))?;
    let all = list(data)?;
    for old in all.iter().skip(KEEP).filter(|s| !s.reference) {
        let _ = fs::remove_file(file(data, &old.id)?);
    }
    Ok(())
}

pub fn load(data: &Path, id: &str) -> Result<RunResult, String> {
    let p = file(data, id)?;
    let b = fs::read(&p).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("unknown run {id}")
        } else {
            format!("cannot read {}: {e}", p.display())
        }
    })?;
    serde_json::from_slice(&b).map_err(|e| format!("{} is damaged: {e}", p.display()))
}

pub fn references(data: &Path) -> Vec<String> {
    let mut body = Vec::new();
    let read = fs::File::open(data.join(REFERENCES))
        .and_then(|f| f.take(64 * 1024).read_to_end(&mut body));
    let mut ids: Vec<String> = match read {
        Ok(_) => serde_json::from_slice(&body).unwrap_or_default(),
        Err(_) => vec![],
    };
    ids.retain(|id| valid_id(id));
    ids.truncate(MAX_REFERENCES);
    ids
}

pub fn save_references(data: &Path, ids: &[String]) -> Result<(), String> {
    let ids = &ids[ids.len().saturating_sub(MAX_REFERENCES)..];
    let fail = |e: std::io::Error| format!("cannot save the reference: {e}");
    let body = serde_json::to_vec(ids).map_err(|e| e.to_string())?;
    let p = data.join(REFERENCES);
    let tmp = p.with_extension("json.tmp");
    fs::create_dir_all(data).map_err(fail)?;
    fs::write(&tmp, body).map_err(fail)?;
    fs::rename(&tmp, &p).map_err(fail)
}

pub fn list(data: &Path) -> Result<Vec<Summary>, String> {
    let refs = references(data);
    Ok(load_all(data)?
        .iter()
        .map(|r| Summary {
            reference: refs.contains(&r.id),
            ..summary(r)
        })
        .collect())
}

pub fn load_all(data: &Path) -> Result<Vec<RunResult>, String> {
    let rd = match fs::read_dir(dir(data)) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("cannot read history: {e}")),
    };
    let mut v: Vec<RunResult> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| fs::read(e.path()).ok())
        .filter_map(|b| serde_json::from_slice::<RunResult>(&b).ok())
        .collect();
    v.sort_by(|a, b| b.started.cmp(&a.started).then(b.id.cmp(&a.id)));
    Ok(v)
}

pub fn delete(data: &Path, id: &str) -> Result<(), String> {
    let p = file(data, id)?;
    fs::remove_file(&p).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("unknown run {id}")
        } else {
            format!("cannot delete {}: {e}", p.display())
        }
    })?;
    let mut refs = references(data);
    if refs.iter().any(|x| x == id) {
        refs.retain(|x| x != id);
        save_references(data, &refs)?;
    }
    Ok(())
}

pub fn set_label(data: &Path, id: &str, label: Option<String>) -> Result<RunResult, String> {
    let mut r = load(data, id)?;
    r.label = label
        .map(|l| l.trim().chars().take(120).collect::<String>())
        .filter(|l| !l.is_empty());
    save(data, &r)?;
    Ok(r)
}
