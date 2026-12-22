use crate::extract::Format;
use crate::{Error, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::path::{Path, PathBuf};

pub fn globs(patterns: &[String], field: &str) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        let g = GlobBuilder::new(p)
            .case_insensitive(true)
            .literal_separator(false)
            .backslash_escape(false)
            .build()
            .map_err(|e| {
                Error::new("bad_pattern", format!("{field}: {p}: {e}"))
                    .with("field", field)
                    .with("pattern", p)
            })?;
        b.add(g);
    }
    b.build()
        .map_err(|e| Error::new("bad_pattern", e.to_string()).with("field", field))
}

pub struct Rules {
    include: GlobSet,
    has_include: bool,
    exclude: GlobSet,
    pub max_bytes: u64,
    hidden: bool,
}

impl Rules {
    pub fn new(include: &[String], exclude: &[String], max_mb: u64, hidden: bool) -> Result<Rules> {
        Ok(Rules {
            include: globs(include, "include")?,
            has_include: include.iter().any(|s| !s.trim().is_empty()),
            exclude: globs(exclude, "exclude")?,
            max_bytes: max_mb.saturating_mul(1024 * 1024),
            hidden,
        })
    }
    pub fn excluded(&self, rel: &str) -> bool {
        self.exclude.is_match(rel)
    }
    pub fn included(&self, rel: &str) -> bool {
        !self.has_include || self.include.is_match(rel)
    }
    pub fn ignores(&self, rel: &str) -> bool {
        let mut end = 0;
        for name in rel.split('/') {
            if !self.hidden && name.starts_with('.') {
                return true;
            }
            end += name.len();
            let at = &rel[..end];
            if self.excluded(at) || self.excluded(&format!("{at}/.")) {
                return true;
            }
            end += 1;
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct Found {
    pub path: PathBuf,
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
    pub format: Format,
}

#[derive(Debug, Clone)]
pub struct Skipped {
    pub path: PathBuf,
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
    pub format: Option<Format>,
    pub status: &'static str,
    pub detail: String,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub found: Vec<Found>,
    pub skipped: Vec<Skipped>,
    pub excluded: usize,
    pub cancelled: bool,
}

pub fn rel_of(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn mtime_ms(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(windows)]
fn hidden_attr(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x6 != 0
}

#[cfg(not(windows))]
fn hidden_attr(_: &std::fs::Metadata) -> bool {
    false
}

fn is_hidden(name: &str, m: Option<&std::fs::Metadata>) -> bool {
    name.starts_with('.') || m.is_some_and(hidden_attr)
}

pub fn scan(root: &Path, rules: &Rules, cancel: &dyn Fn() -> bool) -> Scan {
    let mut out = Scan::default();
    let mut it = walkdir::WalkDir::new(root)
        .follow_links(false)
        .sort_by_file_name()
        .into_iter();
    loop {
        if cancel() {
            out.cancelled = true;
            break;
        }
        let e = match it.next() {
            None => break,
            Some(Ok(e)) => e,
            Some(Err(err)) => {
                let p = err
                    .path()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| root.to_path_buf());
                let detail = err
                    .io_error()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| err.to_string());
                out.skipped.push(Skipped {
                    rel: rel_of(root, &p),
                    path: p,
                    size: 0,
                    mtime: 0,
                    format: None,
                    status: "unreadable",
                    detail,
                });
                continue;
            }
        };
        if e.depth() == 0 {
            continue;
        }
        let rel = rel_of(root, e.path());
        let name = e.file_name().to_string_lossy();
        let ft = e.file_type();
        if ft.is_symlink() {
            out.excluded += 1;
            continue;
        }
        let meta = e.metadata().ok();
        if !rules.hidden && is_hidden(&name, meta.as_ref()) {
            out.excluded += 1;
            if ft.is_dir() {
                it.skip_current_dir();
            }
            continue;
        }
        if ft.is_dir() {
            if rules.excluded(&rel) || rules.excluded(&format!("{rel}/.")) {
                out.excluded += 1;
                it.skip_current_dir();
            }
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let Some(format) = Format::of(e.path()) else {
            out.excluded += 1;
            continue;
        };
        if rules.excluded(&rel) || !rules.included(&rel) {
            out.excluded += 1;
            continue;
        }
        let Some(m) = meta else {
            let detail = match std::fs::metadata(e.path()) {
                Err(err) => err.to_string(),
                Ok(_) => "metadata not readable".into(),
            };
            out.skipped.push(Skipped {
                path: e.path().to_path_buf(),
                rel,
                size: 0,
                mtime: 0,
                format: Some(format),
                status: "unreadable",
                detail,
            });
            continue;
        };
        let size = m.len();
        let mtime = mtime_ms(&m);
        if size > rules.max_bytes {
            out.skipped.push(Skipped {
                path: e.path().to_path_buf(),
                rel,
                size,
                mtime,
                format: Some(format),
                status: "too_large",
                detail: format!("larger than the limit of {} MiB", rules.max_bytes >> 20),
            });
            continue;
        }
        out.found.push(Found {
            path: e.path().to_path_buf(),
            rel,
            size,
            mtime,
            format,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_match_relative_paths_case_insensitive() {
        let r = Rules::new(
            &["*.PDF".into(), "notes/**".into()],
            &["**/drafts/**".into(), "**/~$*".into()],
            10,
            false,
        )
        .unwrap();
        assert!(r.included("a/b/report.pdf"));
        assert!(r.included("notes/x.md"));
        assert!(!r.included("x.md"));
        assert!(r.excluded("a/drafts/x.pdf"));
        assert!(r.excluded("drafts/."));
        assert!(r.excluded("a/~$lock.docx"));
        assert!(Rules::new(&["[".into()], &[], 1, false).is_err());
    }
}
