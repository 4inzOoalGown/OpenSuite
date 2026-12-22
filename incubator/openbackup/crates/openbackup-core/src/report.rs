use crate::fsutil::write_atomic;
use crate::{now_ms, random_id, stamp, Error, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Completed,
    Warnings,
    Damaged,
    Cancelled,
    NoSpace,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Init,
    Backup,
    Restore,
    Verify,
    Forget,
    Prune,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Progress {
    pub op: String,
    pub phase: String,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub new_bytes: u64,
    pub current: String,
    pub elapsed_ms: i64,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Stat {
    pub key: String,
    pub value: u64,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Problem {
    pub kind: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub id: String,
    pub op: Op,
    pub repo: String,
    pub repo_id: String,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub snapshot: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    pub started: i64,
    pub finished: i64,
    pub duration_ms: i64,
    pub outcome: Outcome,
    pub error: Option<String>,
    pub stats: Vec<Stat>,
    pub problems: Vec<Problem>,
    #[serde(default)]
    pub problems_total: u64,
    #[serde(default)]
    pub details: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_error: Option<String>,
}

pub const MAX_PROBLEMS: usize = 2000;

impl Report {
    pub fn new(op: Op, repo: &str, repo_id: &str) -> Report {
        let now = now_ms();
        Report {
            id: format!("{}-{}", crate::compact(now), random_id(3)),
            op,
            repo: repo.into(),
            repo_id: repo_id.into(),
            profile: None,
            snapshot: None,
            source: None,
            target: None,
            started: now,
            finished: now,
            duration_ms: 0,
            outcome: Outcome::Completed,
            error: None,
            stats: Vec::new(),
            problems: Vec::new(),
            problems_total: 0,
            details: serde_json::Value::Null,
            history_error: None,
        }
    }

    pub fn stat(&mut self, key: &str, value: u64, unit: &str) {
        self.stats.push(Stat {
            key: key.into(),
            value,
            unit: unit.into(),
        });
    }

    pub fn get(&self, key: &str) -> Option<u64> {
        self.stats.iter().find(|s| s.key == key).map(|s| s.value)
    }

    pub fn problem(&mut self, kind: &str, path: &str, message: impl Into<String>) {
        self.problems_total += 1;
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(Problem {
                kind: kind.into(),
                path: path.into(),
                message: message.into(),
            });
        }
    }

    pub fn fail(&mut self, e: &Error) {
        self.outcome = match e {
            Error::Cancelled => Outcome::Cancelled,
            Error::NoSpace { .. } => Outcome::NoSpace,
            _ => Outcome::Failed,
        };
        if !matches!(e, Error::Cancelled) {
            self.error = Some(e.to_string());
        }
    }

    pub fn finish(&mut self) {
        self.finished = now_ms();
        self.duration_ms = self.finished - self.started;
    }

    pub fn text(&self) -> String {
        let mut s = String::new();
        let op = format!("{:?}", self.op).to_lowercase();
        s.push_str(&format!("OpenBackup {op} report\n\n"));
        let mut line = |k: &str, v: &str| s.push_str(&format!("{k:<13}{v}\n"));
        line("Report:", &self.id);
        line("Repository:", &format!("{} ({})", self.repo, self.repo_id));
        if let Some(p) = &self.profile {
            line("Profile:", p);
        }
        if let Some(p) = &self.source {
            line("Source:", p);
        }
        if let Some(p) = &self.target {
            line("Target:", p);
        }
        if let Some(p) = &self.snapshot {
            line("Snapshot:", p);
        }
        line("Started:", &stamp(self.started));
        line("Finished:", &stamp(self.finished));
        line(
            "Duration:",
            &format!("{:.2} s", self.duration_ms as f64 / 1000.0),
        );
        line("Outcome:", &format!("{:?}", self.outcome).to_lowercase());
        if let Some(e) = &self.error {
            line("Error:", e);
        }
        s.push_str("\nStatistics\n");
        for st in &self.stats {
            let v = match st.unit.as_str() {
                "bytes" => format!("{} ({} bytes)", crate::mib(st.value), st.value),
                "ms" => format!("{:.2} s", st.value as f64 / 1000.0),
                _ => st.value.to_string(),
            };
            s.push_str(&format!("  {:<34}{v}\n", label(&st.key)));
        }
        s.push_str(&format!("\nProblems ({})\n", self.problems_total));
        if self.problems.is_empty() {
            s.push_str("  none\n");
        }
        for p in &self.problems {
            s.push_str(&format!(
                "  [{}] {}{}{}\n",
                p.kind,
                p.path,
                if p.path.is_empty() { "" } else { ": " },
                p.message
            ));
        }
        if self.problems_total as usize > self.problems.len() {
            s.push_str(&format!(
                "  ... {} more not listed\n",
                self.problems_total as usize - self.problems.len()
            ));
        }
        s
    }
}

pub fn label(key: &str) -> &str {
    match key {
        "files" => "Files",
        "dirs" => "Folders",
        "symlinks" => "Symbolic links",
        "bytes" => "Size of the files",
        "files_read" => "Files read",
        "files_unchanged" => "Files unchanged (not read)",
        "bytes_read" => "Bytes read",
        "chunks" => "Chunks referenced",
        "new_chunks" => "New chunks",
        "new_bytes" => "New data (before encryption)",
        "stored_bytes_added" => "Added to the repository",
        "packs_written" => "Pack files written",
        "excluded" => "Excluded by rules",
        "changed_during_backup" => "Changed during backup",
        "skipped" => "Skipped (errors)",
        "files_restored" => "Files restored",
        "bytes_restored" => "Bytes restored",
        "conflicts" => "Conflicts",
        "skipped_conflicts" => "Skipped (already exist)",
        "renamed" => "Restored under a new name",
        "overwritten" => "Overwritten (confirmed)",
        "failed" => "Failed",
        "dirs_created" => "Folders created",
        "snapshots" => "Snapshots checked",
        "snapshots_damaged" => "Damaged snapshots",
        "packs" => "Pack files",
        "chunks_checked" => "Chunks re-read and re-hashed",
        "bytes_checked" => "Bytes re-read",
        "chunks_damaged" => "Damaged chunks",
        "chunks_missing" => "Missing chunks",
        "files_affected" => "Affected files",
        "snapshots_verified" => "Snapshots marked verified",
        "snapshots_removed" => "Snapshots removed",
        "packs_deleted" => "Pack files deleted",
        "packs_repacked" => "Pack files repacked",
        "bytes_freed" => "Space freed",
        "chunks_kept" => "Chunks kept",
        "chunks_removed" => "Chunks removed",
        _ => key,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub op: Op,
    pub at: i64,
    pub repo: String,
    pub repo_id: String,
    pub profile: Option<String>,
    pub snapshot: Option<String>,
    pub outcome: Outcome,
    pub error: Option<String>,
    pub duration_ms: i64,
    pub problems: u64,
    pub stats: Vec<Stat>,
}

pub fn save(data: &Path, r: &Report) -> std::result::Result<(), String> {
    let dir = data.join("reports");
    let go = || -> std::io::Result<()> {
        fs::create_dir_all(&dir)?;
        write_atomic(
            &dir.join(format!("{}.json", r.id)),
            &serde_json::to_vec_pretty(r).unwrap(),
        )?;
        write_atomic(&dir.join(format!("{}.txt", r.id)), r.text().as_bytes())?;
        let h = HistoryEntry {
            id: r.id.clone(),
            op: r.op,
            at: r.started,
            repo: r.repo.clone(),
            repo_id: r.repo_id.clone(),
            profile: r.profile.clone(),
            snapshot: r.snapshot.clone(),
            outcome: r.outcome,
            error: r.error.clone(),
            duration_ms: r.duration_ms,
            problems: r.problems_total,
            stats: r.stats.iter().take(6).cloned().collect(),
        };
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(data.join("history.jsonl"))?;
        f.write_all(format!("{}\n", serde_json::to_string(&h).unwrap()).as_bytes())?;
        f.sync_all()
    };
    go().map_err(|e| format!("the report could not be saved in {}: {e}", data.display()))
}

pub fn history(data: &Path) -> Result<Vec<HistoryEntry>> {
    let p = data.join("history.jsonl");
    let s = match fs::read_to_string(&p) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::Io(format!("cannot read {}: {e}", p.display()))),
    };
    Ok(s.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect())
}

pub fn load(data: &Path, id: &str) -> Result<(Report, String)> {
    if id.is_empty() || id.contains(['/', '\\', '.']) {
        return Err(Error::Refused(format!("invalid report id {id}")));
    }
    let dir = data.join("reports");
    let j = fs::read(dir.join(format!("{id}.json")))
        .map_err(|e| Error::Refused(format!("report {id} not found: {e}")))?;
    let r: Report =
        serde_json::from_slice(&j).map_err(|e| Error::Corrupt(format!("report {id}: {e}")))?;
    let t = fs::read_to_string(dir.join(format!("{id}.txt"))).unwrap_or_else(|_| r.text());
    Ok((r, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_history_and_text() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Report::new(Op::Backup, "/r", "abc");
        r.stat("files", 3, "count");
        r.stat("new_bytes", 3 << 20, "bytes");
        r.problem("changed_during_backup", "a.txt", "size changed");
        r.finish();
        save(d.path(), &r).unwrap();
        save(d.path(), &r).unwrap();
        assert_eq!(history(d.path()).unwrap().len(), 2);
        let (back, txt) = load(d.path(), &r.id).unwrap();
        assert_eq!(back.get("files"), Some(3));
        assert!(txt.contains("OpenBackup backup report"));
        assert!(txt.contains("New data (before encryption)") && txt.contains("3.0 MiB"));
        assert!(txt.contains("[changed_during_backup] a.txt: size changed"));
        assert!(load(d.path(), "../x").is_err());
    }
}
