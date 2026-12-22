use crate::error::Result;
use crate::extract;
use crate::index::{ext_of, Index, Root};
use rusqlite::params;
use serde::Serialize;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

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
const STATE_SKIPPED: i64 = -2;
const STATE_CLOUD: i64 = -3;
const BATCH: usize = 256;
const FLUSH_BYTES: usize = 16 << 20;
const FLUSH_AFTER: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ContentReport {
    pub indexed: u64,
    pub binary: u64,
    pub no_text: u64,
    pub skipped: u64,
    pub cloud: u64,
    pub removed: u64,
    pub errors: u64,
    pub bytes: u64,
    pub error_samples: Vec<String>,
    pub skipped_samples: Vec<String>,
    pub cancelled: bool,
}

pub fn size_limit(ext: &str, content_max: i64) -> Option<i64> {
    if EXTENSIONS.contains(&ext) {
        Some(content_max)
    } else {
        extract::EXTENSIONS
            .contains(&ext)
            .then_some(extract::MAX_FILE)
    }
}

fn eligible_sql() -> String {
    let list = |exts: &[&str]| {
        exts.iter()
            .map(|e| format!("'{e}'"))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "(e.kind = 0 AND ((e.ext IN ({}) AND e.size <= ?2) OR (e.ext IN ({}) AND e.size <= {})))",
        list(EXTENSIONS),
        list(extract::EXTENSIONS),
        extract::MAX_FILE
    )
}

enum Body {
    Text(String),
    Binary,
    TooLarge,
    NoText,
    Skipped(String),
    Cloud,
}

// OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn cloud_attributes(a: u32) -> bool {
    a & (0x1000 | 0x4_0000 | 0x40_0000) != 0
}

#[cfg(test)]
thread_local! {
    static CLOUD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn cloud_only(path: &Path) -> std::io::Result<bool> {
    #[cfg(test)]
    if CLOUD.get() {
        return Ok(true);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        Ok(cloud_attributes(
            std::fs::symlink_metadata(path)?.file_attributes(),
        ))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(false)
    }
}

fn read(job: &Job, cancel: &AtomicBool) -> std::io::Result<Option<Body>> {
    let path = Path::new(&job.path);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let ext = ext_of(&name);
    let document = extract::EXTENSIONS.contains(&ext.as_str());
    if (document && name.starts_with("~$")) || !std::fs::metadata(path)?.is_file() {
        return Ok(Some(Body::Binary));
    }
    if cloud_only(path)? {
        return Ok(Some(Body::Cloud));
    }
    let mut buf = Vec::new();
    std::fs::File::open(path)?
        .take(job.max as u64 + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as i64 > job.max {
        return Ok(Some(Body::TooLarge));
    }
    if document {
        return Ok(extract::extract(&ext, buf, cancel).map(|r| match r {
            Ok(s) if s.is_empty() => Body::NoText,
            Ok(s) => Body::Text(s),
            Err(e) => Body::Skipped(e),
        }));
    }
    let text = extract::utf16(&buf);
    if text.as_ref().map_or(buf.contains(&0), |t| t.contains('\0')) {
        return Ok(Some(Body::Binary));
    }
    let body = buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf);
    Ok(Some(Body::Text(text.unwrap_or_else(|| {
        String::from_utf8_lossy(body).into_owned()
    }))))
}

pub(crate) struct Job {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub max: i64,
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
        let eligible = eligible_sql();
        let stale = format!(
            "SELECT s.id FROM content_state s JOIN entries e ON e.id = s.id
             WHERE e.root = ?1 AND NOT {eligible}"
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
            tx.execute(
                "DELETE FROM content_state WHERE indexed = ?2
                 AND id IN (SELECT id FROM entries WHERE root = ?1)",
                params![root.id, STATE_CLOUD],
            )?;
            tx.commit()?;
        }
        let pick = format!(
            "SELECT e.id, e.path, e.size, e.mtime, e.ext FROM entries e LEFT JOIN content_state s ON s.id = e.id
             WHERE e.root = ?1 AND {eligible}
               AND (s.id IS NULL OR s.size != e.size OR s.mtime != e.mtime)
             LIMIT {BATCH}"
        );
        while !rep.cancelled {
            let jobs: Vec<Job> = self
                .conn
                .prepare(&pick)?
                .query_map(params![root.id, root.content_max], |r| {
                    Ok(Job {
                        id: r.get(0)?,
                        path: r.get(1)?,
                        size: r.get(2)?,
                        mtime: r.get(3)?,
                        max: size_limit(&r.get::<_, String>(4)?, root.content_max).unwrap_or(0),
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            if jobs.is_empty() {
                break;
            }
            self.store_content(&jobs, cancel, &mut rep)?;
        }
        Ok(rep)
    }

    pub(crate) fn store_content(
        &self,
        jobs: &[Job],
        cancel: &AtomicBool,
        rep: &mut ContentReport,
    ) -> Result<()> {
        let mut read_jobs = Vec::new();
        let (mut held, mut since) = (0, Instant::now());
        for job in jobs {
            let body = if cancel.load(Ordering::Relaxed) {
                None
            } else {
                read(job, cancel).transpose()
            };
            let Some(body) = body else {
                rep.cancelled = true;
                break;
            };
            if let Ok(Body::Text(t)) = &body {
                held += t.len();
            }
            read_jobs.push((job, body));
            if held >= FLUSH_BYTES || since.elapsed() >= FLUSH_AFTER {
                self.write_content(std::mem::take(&mut read_jobs), rep)?;
                (held, since) = (0, Instant::now());
            }
        }
        self.write_content(read_jobs, rep)
    }

    fn write_content(
        &self,
        read_jobs: Vec<(&Job, std::io::Result<Body>)>,
        rep: &mut ContentReport,
    ) -> Result<()> {
        if read_jobs.is_empty() {
            return Ok(());
        }
        let sample = |list: &mut Vec<String>, s: String| {
            if list.len() < 20 {
                list.push(s);
            }
        };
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
            for (job, r) in read_jobs {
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
                    Ok(Body::NoText) => {
                        rep.no_text += 1;
                        STATE_BINARY
                    }
                    Ok(Body::Skipped(e)) => {
                        rep.skipped += 1;
                        sample(&mut rep.skipped_samples, format!("{}: {e}", job.path));
                        STATE_SKIPPED
                    }
                    Ok(Body::Cloud) => {
                        rep.cloud += 1;
                        STATE_CLOUD
                    }
                    Err(e) => {
                        rep.errors += 1;
                        sample(&mut rep.error_samples, format!("{}: {e}", job.path));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_only_attributes() {
        for a in [0x1000, 0x4_0000, 0x40_0000, 0x40_0020] {
            assert!(cloud_attributes(a), "{a:x}");
        }
        for a in [0, 0x20, 0x80, 0x400, 0x8_0000] {
            assert!(!cloud_attributes(a), "{a:x}");
        }
    }

    #[test]
    fn cloud_only_files_are_left_alone_until_they_are_local() {
        let t = tempfile::tempdir().unwrap();
        let tree = t.path().join("tree");
        std::fs::create_dir(&tree).unwrap();
        std::fs::write(tree.join("a.txt"), "zitrone").unwrap();
        std::fs::write(tree.join("b.txt"), "zitrone").unwrap();
        let mut ix = Index::open(&t.path().join("data")).unwrap();
        let id = ix.add_root(&tree).unwrap().id;
        ix.set_root_options(id, true, None).unwrap();
        let never = AtomicBool::new(false);
        let root = ix.root(id).unwrap();
        ix.scan(&root, &never, &mut |_| {}).unwrap();
        let hits = |ix: &Index| -> i64 {
            ix.conn
                .query_row("SELECT count(*) FROM content_fts", [], |r| r.get(0))
                .unwrap()
        };
        CLOUD.set(true);
        for _ in 0..2 {
            let r = ix.index_content(&root, &never).unwrap();
            assert_eq!(
                (r.cloud, r.indexed, r.errors, r.cancelled),
                (2, 0, 0, false)
            );
            assert_eq!(hits(&ix), 0);
        }
        CLOUD.set(false);
        let r = ix.index_content(&root, &never).unwrap();
        assert_eq!((r.cloud, r.indexed), (0, 2));
        assert_eq!(hits(&ix), 2);
        CLOUD.set(true);
        let r = ix.index_content(&root, &never).unwrap();
        assert_eq!((r.cloud, r.indexed), (0, 0));
        assert_eq!(hits(&ix), 2);
        CLOUD.set(false);
    }
}
