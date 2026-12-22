use crate::fsutil::write_atomic;
use crate::{random_id, Error, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const WARN_DAYS: u32 = 7;
pub const MAX_WARN_DAYS: u32 = 3650;

fn default_warn_days() -> Option<u32> {
    Some(WARN_DAYS)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub source: String,
    pub repo: String,
    #[serde(default)]
    pub excludes: Vec<String>,
    #[serde(default)]
    pub keep_last: Option<u32>,
    #[serde(default)]
    pub schedule: crate::schedule::Schedule,
    #[serde(default)]
    pub destination: crate::destination::Destination,
    #[serde(default = "default_warn_days")]
    pub warn_days: Option<u32>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            id: String::new(),
            name: String::new(),
            source: String::new(),
            repo: String::new(),
            excludes: Vec::new(),
            keep_last: None,
            schedule: Default::default(),
            destination: Default::default(),
            warn_days: default_warn_days(),
        }
    }
}

pub fn list(data: &Path) -> Result<Vec<Profile>> {
    let p = data.join("profiles.json");
    match crate::fsutil::read_limited(&p, 16 << 20) {
        Ok(b) => serde_json::from_slice(&b)
            .map_err(|e| Error::Corrupt(format!("{} is damaged: {e}", p.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Error::Io(format!("cannot read {}: {e}", p.display()))),
    }
}

fn store(data: &Path, all: &[Profile]) -> Result<()> {
    fs::create_dir_all(data)?;
    write_atomic(
        &data.join("profiles.json"),
        &serde_json::to_vec_pretty(all).unwrap(),
    )
    .map_err(|e| Error::Io(format!("cannot save profiles: {e}")))
}

pub fn save(data: &Path, mut p: Profile) -> Result<Profile> {
    p.name = p.name.trim().to_string();
    if p.name.is_empty() {
        return Err(Error::Refused("enter a profile name".into()));
    }
    p.excludes = p
        .excludes
        .iter()
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty())
        .collect();
    crate::backup::Excludes::new(&p.excludes)?;
    p.schedule.validate()?;
    if p.warn_days
        .is_some_and(|d| !(1..=MAX_WARN_DAYS).contains(&d))
    {
        return Err(Error::Refused(format!(
            "the warning limit must be between 1 and {MAX_WARN_DAYS} days"
        )));
    }
    if p.schedule.enabled && (p.source.trim().is_empty() || p.repo.trim().is_empty()) {
        return Err(Error::Refused(
            "a scheduled profile needs a source folder and a repository folder".into(),
        ));
    }
    crate::destination::prepare(
        &mut p.destination,
        p.repo.trim(),
        &crate::destination::mounts(),
    )?;
    let mut all = list(data)?;
    if all
        .iter()
        .any(|o| o.name.eq_ignore_ascii_case(&p.name) && o.id != p.id)
    {
        return Err(Error::Refused(format!(
            "a profile named {} already exists",
            p.name
        )));
    }
    if p.id.is_empty() {
        p.id = random_id(6);
        all.push(p.clone());
    } else if let Some(o) = all.iter_mut().find(|o| o.id == p.id) {
        *o = p.clone();
    } else {
        all.push(p.clone());
    }
    store(data, &all)?;
    Ok(p)
}

pub fn delete(data: &Path, id: &str) -> Result<()> {
    let mut all = list(data)?;
    let n = all.len();
    all.retain(|p| p.id != id);
    if all.len() == n {
        return Err(Error::Refused(format!("no profile {id}")));
    }
    store(data, &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crud() {
        let d = tempfile::tempdir().unwrap();
        let a = save(
            d.path(),
            Profile {
                name: " Docs ".into(),
                source: "/s".into(),
                repo: "/r".into(),
                excludes: vec!["*.tmp".into(), " ".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(a.name, "Docs");
        assert_eq!(a.excludes, vec!["*.tmp"]);
        assert!(save(
            d.path(),
            Profile {
                name: "docs".into(),
                ..Default::default()
            }
        )
        .is_err());
        assert!(save(
            d.path(),
            Profile {
                name: "x".into(),
                excludes: vec!["a[".into()],
                ..Default::default()
            }
        )
        .is_err());
        let mut b = a.clone();
        b.source = "/t".into();
        save(d.path(), b).unwrap();
        assert_eq!(list(d.path()).unwrap()[0].source, "/t");
        delete(d.path(), &a.id).unwrap();
        assert!(list(d.path()).unwrap().is_empty());
    }
}
