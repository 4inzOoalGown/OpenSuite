use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    File,
    Dir,
    Symlink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Incremental,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime_ns: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inode: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chunks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blake3: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Summary {
    pub files: u64,
    pub dirs: u64,
    pub symlinks: u64,
    pub bytes: u64,
    pub files_read: u64,
    pub files_unchanged: u64,
    pub bytes_read: u64,
    pub chunks: u64,
    pub new_chunks: u64,
    pub new_bytes: u64,
    pub stored_bytes_added: u64,
    pub packs_written: u64,
    pub warnings: u64,
    pub changed_during_backup: u64,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub time: i64,
    pub finished: i64,
    pub host: String,
    pub source: String,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
    pub mode: Mode,
    #[serde(default)]
    pub excludes: Vec<String>,
    pub summary: Summary,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Head {
    pub time: i64,
    pub finished: i64,
    pub host: String,
    pub source: String,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
    pub mode: Mode,
    #[serde(default)]
    pub excludes: Vec<String>,
    pub summary: Summary,
}

pub fn valid_rel(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains('\0')
        && p.split('/').all(|c| {
            !c.is_empty() && c != "." && c != ".." && !(c.len() >= 2 && c.as_bytes()[1] == b':')
        })
}

pub fn selected(path: &str, sel: &[String]) -> bool {
    sel.is_empty()
        || sel.iter().any(|s| {
            let s = s.trim_matches('/');
            s.is_empty()
                || path == s
                || (path.len() > s.len() && path.starts_with(s) && path.as_bytes()[s.len()] == b'/')
        })
}

#[derive(Debug, Clone, Serialize)]
pub struct Child {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub size: u64,
    pub files: u64,
    pub mtime_ns: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub changed: bool,
}

pub fn children(entries: &[Entry], dir: &str) -> Vec<Child> {
    let dir = dir.trim_matches('/');
    let prefix = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    let mut out: Vec<Child> = Vec::new();
    let mut idx = std::collections::HashMap::new();
    for e in entries {
        let Some(rest) = e.path.strip_prefix(&prefix) else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        match rest.split_once('/') {
            None => {
                let i = *idx.entry(rest.to_string()).or_insert_with(|| {
                    out.push(Child {
                        name: rest.into(),
                        path: e.path.clone(),
                        kind: e.kind,
                        size: 0,
                        files: 0,
                        mtime_ns: e.mtime_ns,
                        target: None,
                        changed: false,
                    });
                    out.len() - 1
                });
                let c = &mut out[i];
                c.kind = e.kind;
                c.mtime_ns = e.mtime_ns;
                c.target = e.target.clone();
                if e.kind == Kind::File {
                    c.size = e.size;
                    c.files = 1;
                    c.changed = e.changed;
                }
            }
            Some((top, _)) => {
                let i = *idx.entry(top.to_string()).or_insert_with(|| {
                    out.push(Child {
                        name: top.into(),
                        path: format!("{prefix}{top}"),
                        kind: Kind::Dir,
                        size: 0,
                        files: 0,
                        mtime_ns: 0,
                        target: None,
                        changed: false,
                    });
                    out.len() - 1
                });
                if e.kind == Kind::File {
                    out[i].size += e.size;
                    out[i].files += 1;
                    out[i].changed |= e.changed;
                }
            }
        }
    }
    out.sort_by(|a, b| {
        (a.kind != Kind::Dir)
            .cmp(&(b.kind != Kind::Dir))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(p: &str, k: Kind, size: u64) -> Entry {
        Entry {
            path: p.into(),
            kind: k,
            size,
            mtime_ns: 0,
            mode: None,
            inode: None,
            target: None,
            chunks: vec![],
            blake3: None,
            changed: false,
        }
    }

    #[test]
    fn rel_paths_are_validated() {
        for ok in ["a", "a/b.txt", "x y/ü.txt"] {
            assert!(valid_rel(ok), "{ok}");
        }
        for bad in ["", "/etc", "a/../b", "..", "a//b", "a\\b", "C:/x", "./a"] {
            assert!(!valid_rel(bad), "{bad}");
        }
    }

    #[test]
    fn selection_and_children() {
        let s = vec!["docs".to_string()];
        assert!(selected("docs", &s) && selected("docs/a", &s));
        assert!(!selected("docs2/a", &s) && !selected("doc", &s));
        assert!(selected("anything", &[]));
        let es = vec![
            e("docs", Kind::Dir, 0),
            e("docs/a.txt", Kind::File, 5),
            e("docs/sub", Kind::Dir, 0),
            e("docs/sub/b", Kind::File, 7),
            e("z.txt", Kind::File, 1),
        ];
        let root = children(&es, "");
        assert_eq!(
            root.iter()
                .map(|c| (c.name.as_str(), c.size, c.files))
                .collect::<Vec<_>>(),
            vec![("docs", 12, 2), ("z.txt", 1, 1)]
        );
        let d = children(&es, "docs/");
        assert_eq!(
            d.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            vec!["sub", "a.txt"]
        );
        assert_eq!(d[0].path, "docs/sub");
    }
}
