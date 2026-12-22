use crate::error::Result;
use crate::index::{Index, Root};
use rusqlite::params;
use serde::Serialize;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub const EXTENSIONS: &[&str] = &[
    "txt", "md", "json", "xml", "csv", "rs", "ts", "tsx", "js", "py", "c", "h", "cpp", "cs",
    "java", "go", "toml", "yaml", "yml", "ini", "sh", "ps1",
];
pub const DEFAULT_MAX: i64 = 1 << 20;
pub const MIN_MAX: i64 = 1 << 10;
pub const MAX_MAX: i64 = 64 << 20;

const STATE_TEXT: i64 = 1;
const STATE_BINARY: i64 = 0;
const STATE_ERROR: i64 = -1;
const BATCH: usize = 256;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ContentReport {
    pub indexed: u64,
    pub binary: u64,
    pub removed: u64,
    pub errors: u64,
    pub bytes: u64,
    pub error_samples: Vec<String>,
    pub cancelled: bool,
}

pub fn eligible_ext(ext: &str) -> bool {
    EXTENSIONS.contains(&ext)
}

fn ext_list() -> String {
    EXTENSIONS
        .iter()
        .map(|e| format!("'{e}'"))
        .collect::<Vec<_>>()
        .join(",")
}

pub(crate) enum Body {
    Text(String),
    Binary,
    TooLarge,
}

pub(crate) fn read_text(path: &Path, max: i64) -> std::io::Result<Body> {
    let mut buf = Vec::new();
    std::fs::File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as i64 > max {
        return Ok(Body::TooLarge);
    }
    if buf.contains(&0) {
        return Ok(Body::Binary);
    }
    let body = buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf);
    Ok(Body::Text(String::from_utf8_lossy(body).into_owned()))
}

pub(crate) struct Job {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub mtime: i64,
}

impl Index {
    pub fn clear_content(&self, root: i64) -> Result<u64> {
        let sel =
            "SELECT s.id FROM content_state s JOIN entries e ON e.id = s.id WHERE e.root = ?1";
        self.conn.execute(
            &format!("DELETE FROM content_fts WHERE rowid IN ({sel})"),
            [root],
        )?;
        Ok(self.conn.execute(
            &format!("DELETE FROM content_state WHERE id IN ({sel})"),
            [root],
        )? as u64)
    }

    pub fn index_content(&mut self, root: &Root, cancel: &AtomicBool) -> Result<ContentReport> {
        let mut rep = ContentReport::default();
        if !root.content {
            rep.removed = self.clear_content(root.id)?;
            return Ok(rep);
        }
        let exts = ext_list();
        let stale = format!(
            "SELECT s.id FROM content_state s JOIN entries e ON e.id = s.id
             WHERE e.root = ?1 AND (e.kind != 0 OR e.size > ?2 OR e.ext NOT IN ({exts}))"
        );
        {
            let tx = self.conn.transaction()?;
            tx.execute(
                &format!("DELETE FROM content_fts WHERE rowid IN ({stale})"),
                params![root.id, root.content_max],
            )?;
            rep.removed = tx.execute(
                &format!("DELETE FROM content_state WHERE id IN ({stale})"),
                params![root.id, root.content_max],
            )? as u64;
            tx.commit()?;
        }
        let pick = format!(
            "SELECT e.id, e.path, e.size, e.mtime FROM entries e LEFT JOIN content_state s ON s.id = e.id
             WHERE e.root = ?1 AND e.kind = 0 AND e.size <= ?2 AND e.ext IN ({exts})
               AND (s.id IS NULL OR s.size != e.size OR s.mtime != e.mtime)
             LIMIT {BATCH}"
        );
        loop {
            if cancel.load(Ordering::Relaxed) {
                rep.cancelled = true;
                break;
            }
            let jobs: Vec<Job> = self
                .conn
                .prepare(&pick)?
                .query_map(params![root.id, root.content_max], |r| {
                    Ok(Job {
                        id: r.get(0)?,
                        path: r.get(1)?,
                        size: r.get(2)?,
                        mtime: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            if jobs.is_empty() {
                break;
            }
            self.store_content(&jobs, root.content_max, &mut rep)?;
        }
        Ok(rep)
    }

    pub(crate) fn store_content(
        &self,
        jobs: &[Job],
        max: i64,
        rep: &mut ContentReport,
    ) -> Result<()> {
        let read: Vec<(i64, std::io::Result<Body>)> = jobs
            .iter()
            .map(|j| (j.id, read_text(Path::new(&j.path), max)))
            .collect();
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        let res = (|| -> Result<()> {
            let mut del = self
                .conn
                .prepare_cached("DELETE FROM content_fts WHERE rowid = ?1")?;
            let mut ins = self
                .conn
                .prepare_cached("INSERT INTO content_fts(rowid, body) VALUES (?1, ?2)")?;
            let mut state = self.conn.prepare_cached(
                "INSERT OR REPLACE INTO content_state(id, size, mtime, indexed) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (job, (_, r)) in jobs.iter().zip(read) {
                del.execute([job.id])?;
                let flag = match r {
                    Ok(Body::Text(body)) => {
                        rep.indexed += 1;
                        rep.bytes += body.len() as u64;
                        ins.execute(params![job.id, body])?;
                        STATE_TEXT
                    }
                    Ok(Body::Binary) => {
                        rep.binary += 1;
                        STATE_BINARY
                    }
                    Ok(Body::TooLarge) => STATE_BINARY,
                    Err(e) => {
                        rep.errors += 1;
                        if rep.error_samples.len() < 20 {
                            rep.error_samples.push(format!("{}: {e}", job.path));
                        }
                        STATE_ERROR
                    }
                };
                state.execute(params![job.id, job.size, job.mtime, flag])?;
            }
            Ok(())
        })();
        match res {
            Ok(()) => {
                self.conn.execute_batch("COMMIT")?;
                Ok(())
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }
}
