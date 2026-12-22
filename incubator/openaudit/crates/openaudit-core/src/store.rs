use crate::accept;
use crate::audit::{Run, RunSummary};
use crate::baseline::{self, Baseline};
use crate::deps::advisories::Index;
use crate::{write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SETTINGS_FORMAT: &str = "openaudit-settings";

fn keep_default() -> usize {
    50
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub format: String,
    pub version: u32,
    pub active_baseline: String,
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default)]
    pub hide_host: bool,
    #[serde(default = "keep_default")]
    pub keep_runs: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            format: SETTINGS_FORMAT.into(),
            version: 1,
            active_baseline: baseline::BUILTIN_ID.into(),
            projects: vec![],
            hide_host: false,
            keep_runs: 50,
        }
    }
}

pub struct Store {
    pub dir: PathBuf,
}

fn read_json<T: for<'de> Deserialize<'de>>(p: &Path) -> Result<Option<T>> {
    match std::fs::read(p) {
        Ok(b) => serde_json::from_slice(&b).map(Some).map_err(|e| {
            Error::new("corrupt_file", format!("{}: {e}", p.display()))
                .with("path", p.display().to_string())
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(p, &e)),
    }
}

fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    let b = serde_json::to_vec_pretty(v).map_err(|e| Error::new("io", e.to_string()))?;
    write_atomic(p, &b)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir }
    }
    pub fn settings(&self) -> Result<Settings> {
        Ok(read_json(&self.dir.join("settings.json"))?.unwrap_or_default())
    }
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        write_json(&self.dir.join("settings.json"), s)
    }
    fn runs_dir(&self) -> PathBuf {
        self.dir.join("runs")
    }
    pub fn save_run(&self, r: &Run, keep: usize) -> Result<()> {
        write_json(&self.runs_dir().join(format!("{}.json", r.id)), r)?;
        write_json(
            &self.runs_dir().join(format!("{}.summary.json", r.id)),
            &r.summary_view(),
        )?;
        let list = self.runs()?;
        for old in list.iter().skip(keep.max(1)) {
            let _ = self.delete_run(&old.id);
        }
        Ok(())
    }
    pub fn runs(&self) -> Result<Vec<RunSummary>> {
        let mut v = Vec::new();
        let rd = match std::fs::read_dir(self.runs_dir()) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(v),
            Err(e) => return Err(Error::io(&self.runs_dir(), &e)),
        };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.ends_with(".summary.json") {
                if let Ok(Some(s)) = read_json::<RunSummary>(&e.path()) {
                    v.push(s);
                }
            }
        }
        v.sort_by(|a, b| b.started.cmp(&a.started).then(b.id.cmp(&a.id)));
        Ok(v)
    }
    pub fn run(&self, id: &str) -> Result<Run> {
        let id = if id == "latest" {
            self.runs()?
                .first()
                .map(|r| r.id.clone())
                .ok_or_else(|| Error::new("no_runs", "No audit has been run yet"))?
        } else {
            id.to_string()
        };
        if !valid_id(&id) {
            return Err(Error::invalid("id", "invalid run id"));
        }
        read_json(&self.runs_dir().join(format!("{id}.json")))?
            .ok_or_else(|| Error::not_found("run", &id))
    }
    pub fn delete_run(&self, id: &str) -> Result<()> {
        if !valid_id(id) {
            return Err(Error::invalid("id", "invalid run id"));
        }
        let p = self.runs_dir().join(format!("{id}.json"));
        if !p.exists() {
            return Err(Error::not_found("run", id));
        }
        std::fs::remove_file(&p).map_err(|e| Error::io(&p, &e))?;
        let _ = std::fs::remove_file(self.runs_dir().join(format!("{id}.summary.json")));
        Ok(())
    }
    fn baselines_dir(&self) -> PathBuf {
        self.dir.join("baselines")
    }
    pub fn baselines(&self) -> Result<Vec<Baseline>> {
        let mut v = vec![baseline::builtin()];
        if let Ok(rd) = std::fs::read_dir(self.baselines_dir()) {
            let mut files: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect();
            files.sort();
            for f in files {
                if let Ok(Some(mut b)) = read_json::<Baseline>(&f) {
                    b.builtin = false;
                    v.push(b);
                }
            }
        }
        Ok(v)
    }
    pub fn baseline(&self, id: &str) -> Result<Baseline> {
        if id == baseline::BUILTIN_ID {
            return Ok(baseline::builtin());
        }
        if !valid_id(id) {
            return Err(Error::invalid("id", "invalid baseline id"));
        }
        let mut b: Baseline = read_json(&self.baselines_dir().join(format!("{id}.json")))?
            .ok_or_else(|| Error::not_found("baseline", id))?;
        b.builtin = false;
        Ok(b)
    }
    pub fn save_baseline(&self, b: &Baseline) -> Result<()> {
        if b.id == baseline::BUILTIN_ID {
            return Err(Error::new(
                "builtin_readonly",
                "The built-in baseline cannot be changed; duplicate it first",
            ));
        }
        if !valid_id(&b.id) {
            return Err(Error::invalid("id", "invalid baseline id"));
        }
        write_json(&self.baselines_dir().join(format!("{}.json", b.id)), b)
    }
    pub fn delete_baseline(&self, id: &str) -> Result<()> {
        if id == baseline::BUILTIN_ID {
            return Err(Error::new(
                "builtin_readonly",
                "The built-in baseline cannot be deleted",
            ));
        }
        if !valid_id(id) {
            return Err(Error::invalid("id", "invalid baseline id"));
        }
        let p = self.baselines_dir().join(format!("{id}.json"));
        if !p.exists() {
            return Err(Error::not_found("baseline", id));
        }
        std::fs::remove_file(&p).map_err(|e| Error::io(&p, &e))
    }
    pub fn advisories(&self) -> Result<Option<Index>> {
        read_json(&self.dir.join("advisories.json"))
    }
    pub fn save_advisories(&self, i: &Index) -> Result<()> {
        let b = serde_json::to_vec(i).map_err(|e| Error::new("io", e.to_string()))?;
        write_atomic(&self.dir.join("advisories.json"), &b)
    }
    pub fn acceptances(&self) -> Result<accept::File> {
        let p = self.dir.join("acceptances.json");
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > 32 * 1024 * 1024) {
            return Err(Error::new("too_large", "file too large").with("max", 32));
        }
        let f: accept::File = read_json(&p)?.unwrap_or_default();
        if f.format != accept::FORMAT || f.version > 1 {
            return Err(Error::new(
                "newer_format",
                "The list of accepted findings was written by a newer OpenAudit",
            ));
        }
        Ok(f)
    }
    pub fn save_acceptances(&self, f: &accept::File) -> Result<()> {
        write_json(&self.dir.join("acceptances.json"), f)
    }
    pub fn clear_advisories(&self) -> Result<()> {
        let p = self.dir.join("advisories.json");
        match std::fs::remove_file(&p) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(Error::io(&p, &e)),
        }
    }
}
