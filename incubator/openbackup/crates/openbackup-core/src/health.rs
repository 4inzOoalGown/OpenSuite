use crate::profiles::{self, Profile};
use crate::repo::read_config;
use crate::report::{self, HistoryEntry, Op, Outcome};
use crate::schedule;
use crate::Result;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Metadata,
    Sample,
    Full,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LastBackup {
    pub at: i64,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LastVerify {
    pub at: i64,
    pub outcome: Outcome,
    pub scope: Option<Scope>,
    pub snapshots: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Health {
    pub id: String,
    pub name: String,
    pub warn_days: Option<u32>,
    pub backup: Option<LastBackup>,
    pub verify: Option<LastVerify>,
}

fn plain(p: &str) -> String {
    let p = match p.strip_prefix(r"\\?\UNC\") {
        Some(r) => format!(r"\\{r}"),
        None => p.strip_prefix(r"\\?\").unwrap_or(p).to_string(),
    };
    let t = p.trim_end_matches(['/', '\\']);
    if t.is_empty() {
        p
    } else {
        t.to_string()
    }
}

fn stat(h: &HistoryEntry, key: &str) -> Option<u64> {
    h.stats.iter().find(|s| s.key == key).map(|s| s.value)
}

fn scope(h: &HistoryEntry) -> Option<Scope> {
    let (all, read) = (stat(h, "chunks")?, stat(h, "chunks_checked")?);
    Some(if read >= all {
        Scope::Full
    } else if read == 0 {
        Scope::Metadata
    } else {
        Scope::Sample
    })
}

pub fn of(p: &Profile, repo_id: Option<&str>, history: &[HistoryEntry]) -> Health {
    let path = plain(p.repo.trim());
    let same = |h: &&HistoryEntry| match repo_id {
        Some(id) => h.repo_id == id,
        None => !path.is_empty() && plain(&h.repo) == path,
    };
    let backup = history
        .iter()
        .filter(same)
        .filter(|h| {
            h.op == Op::Backup
                && h.profile.as_deref() == Some(&p.name)
                && h.snapshot.is_some()
                && matches!(h.outcome, Outcome::Completed | Outcome::Warnings)
        })
        .max_by_key(|h| h.at)
        .map(|h| LastBackup {
            at: h.at,
            outcome: h.outcome,
        });
    let verify = history
        .iter()
        .filter(same)
        .filter(|h| h.op == Op::Verify && h.outcome != Outcome::Cancelled)
        .max_by_key(|h| h.at)
        .map(|h| LastVerify {
            at: h.at,
            outcome: h.outcome,
            scope: scope(h),
            snapshots: stat(h, "snapshots"),
        });
    Health {
        id: p.id.clone(),
        name: p.name.clone(),
        warn_days: p.warn_days,
        backup,
        verify,
    }
}

pub fn list(data: &Path) -> Result<Vec<Health>> {
    let history = report::history(data)?;
    let state = schedule::load_state(data);
    Ok(profiles::list(data)?
        .iter()
        .map(|p| {
            let id = read_config(Path::new(p.repo.trim()))
                .ok()
                .map(|c| c.id)
                .or_else(|| p.destination.repo_id.clone())
                .or_else(|| state.get(&p.id).and_then(|s| s.repo_id.clone()));
            of(p, id.as_deref(), &history)
        })
        .collect())
}
