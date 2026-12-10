use crate::index::{meta_dir, mtime_ns};
use crate::{now_ms, parse_stamp, stamp, sync_dir, Error, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Version {
    pub id: String,
    pub path: String,
    pub at: i64,
    pub size: u64,
    pub mtime: i64,
}

pub fn dir(root: &Path) -> PathBuf {
    meta_dir(root).join("versions")
}

pub fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

fn target(root: &Path, rel: &str, at: i64) -> (PathBuf, String) {
    let (parent, name) = match rel.rfind('/') {
        Some(i) => (&rel[..i + 1], &rel[i + 1..]),
        None => ("", rel),
    };
    let (stem, ext) = split_ext(name);
    let base = format!("{parent}{stem}~{}", stamp(at));
    let mut n = 0;
    loop {
        let id = if n == 0 {
            format!("{base}{ext}")
        } else {
            format!("{base}-{n}{ext}")
        };
        let p = dir(root).join(&id);
        if !p.exists() {
            return (p, id);
        }
        n += 1;
    }
}

fn prepare(p: &Path) -> Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
    }
    Ok(())
}

pub fn archive_move(root: &Path, rel: &str) -> Result<String> {
    let (to, id) = target(root, rel, now_ms());
    prepare(&to)?;
    let from = root.join(rel);
    std::fs::rename(&from, &to).map_err(|e| Error::io(&from, &e))?;
    if let Some(d) = from.parent() {
        sync_dir(d);
    }
    Ok(id)
}

pub fn archive_copy(root: &Path, rel: &str) -> Result<String> {
    let (to, id) = target(root, rel, now_ms());
    prepare(&to)?;
    copy_with_time(&root.join(rel), &to)?;
    Ok(id)
}

pub fn archive_link(root: &Path, rel: &str) -> Result<PathBuf> {
    let (to, _) = target(root, rel, now_ms());
    prepare(&to)?;
    let from = root.join(rel);
    if std::fs::hard_link(&from, &to).is_err() {
        copy_with_time(&from, &to)?;
    }
    Ok(to)
}

fn copy_with_time(from: &Path, to: &Path) -> Result<()> {
    std::fs::copy(from, to).map_err(|e| Error::io(from, &e))?;
    let m = std::fs::metadata(from).map_err(|e| Error::io(from, &e))?;
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(to) {
        let _ = f.set_modified(crate::index::system_time(mtime_ns(&m)));
        let _ = f.sync_all();
    }
    Ok(())
}

pub fn parse(id: &str) -> Option<(String, i64)> {
    let (parent, name) = match id.rfind('/') {
        Some(i) => (&id[..i + 1], &id[i + 1..]),
        None => ("", id),
    };
    let tilde = name.rfind('~')?;
    let stem = &name[..tilde];
    let rest = &name[tilde + 1..];
    let st = rest.get(..15)?;
    let at = parse_stamp(st)?;
    let mut tail = &rest[15..];
    if let Some(t) = tail.strip_prefix('-') {
        let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        tail = &t[digits..];
    }
    if !tail.is_empty() && !tail.starts_with('.') {
        return None;
    }
    if stem.is_empty() {
        return None;
    }
    Some((format!("{parent}{stem}{tail}"), at))
}

pub fn list(root: &Path) -> Result<Vec<Version>> {
    let base = dir(root);
    let mut out = vec![];
    let mut stack = vec![(base.clone(), String::new())];
    while let Some((d, rel)) = stack.pop() {
        let rd = match std::fs::read_dir(&d) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(Error::io(&d, &e)),
        };
        for ent in rd.flatten() {
            let Some(name) = ent.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let id = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let Ok(ft) = ent.file_type() else { continue };
            if ft.is_dir() {
                stack.push((ent.path(), id));
            } else if ft.is_file() {
                if let (Some((path, at)), Ok(m)) = (parse(&id), ent.metadata()) {
                    out.push(Version {
                        id,
                        path,
                        at,
                        size: m.len(),
                        mtime: mtime_ns(&m),
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then(b.at.cmp(&a.at))
            .then(b.id.cmp(&a.id))
    });
    Ok(out)
}

pub fn prune(root: &Path, keep: u32, days: u32, now: i64) -> Result<u64> {
    let mut by: BTreeMap<String, Vec<Version>> = BTreeMap::new();
    for v in list(root)? {
        by.entry(v.path.clone()).or_default().push(v);
    }
    let mut removed = 0;
    for vs in by.values() {
        for (i, v) in vs.iter().enumerate() {
            let too_many = keep > 0 && i >= keep as usize;
            let too_old = days > 0 && now - v.at > i64::from(days) * 86_400_000;
            if too_many || too_old {
                let p = dir(root).join(&v.id);
                if std::fs::remove_file(&p).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    Ok(removed)
}

pub fn restore(root: &Path, id: &str) -> Result<String> {
    let (path, _) = parse(id).ok_or_else(|| Error::not_found("version", id))?;
    if !crate::select::remote_ok(&path) || id.split('/').any(|c| c == ".." || c.is_empty()) {
        return Err(Error::not_found("version", id));
    }
    let src = dir(root).join(id);
    if !src.is_file() {
        return Err(Error::not_found("version", id));
    }
    let dst = root.join(&path);
    prepare(&dst)?;
    let tmp = meta_dir(root)
        .join("tmp")
        .join(format!("restore-{}", now_ms()));
    prepare(&tmp)?;
    copy_with_time(&src, &tmp)?;
    if dst.exists() {
        archive_copy(root, &path)?;
    }
    std::fs::rename(&tmp, &dst).map_err(|e| Error::io(&dst, &e))?;
    if let Some(d) = dst.parent() {
        sync_dir(d);
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_roundtrip() {
        assert_eq!(
            parse("a/b/report~20261203-120000.pdf"),
            Some(("a/b/report.pdf".into(), 1_796_299_200_000))
        );
        assert_eq!(
            parse("Makefile~20261203-120000-2"),
            Some(("Makefile".into(), 1_796_299_200_000))
        );
        assert_eq!(
            parse(".bashrc~20261203-120000"),
            Some((".bashrc".into(), 1_796_299_200_000))
        );
        assert_eq!(parse("x~2026"), None);
        assert_eq!(parse("~20261203-120000.txt"), None);
    }

    #[test]
    fn archive_list_prune_restore() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/a.txt"), "v1").unwrap();
        archive_copy(root, "docs/a.txt").unwrap();
        std::fs::write(root.join("docs/a.txt"), "v2").unwrap();
        archive_copy(root, "docs/a.txt").unwrap();
        std::fs::write(root.join("docs/a.txt"), "v3").unwrap();
        let vs = list(root).unwrap();
        assert_eq!(vs.len(), 2);
        assert!(vs.iter().all(|v| v.path == "docs/a.txt"));
        let oldest = vs
            .iter()
            .find(|v| std::fs::read(dir(root).join(&v.id)).unwrap() == b"v1")
            .unwrap();
        restore(root, &oldest.id).unwrap();
        assert_eq!(std::fs::read(root.join("docs/a.txt")).unwrap(), b"v1");
        assert_eq!(list(root).unwrap().len(), 3);
        assert_eq!(prune(root, 1, 0, now_ms()).unwrap(), 2);
        assert_eq!(list(root).unwrap().len(), 1);
        assert_eq!(prune(root, 0, 1, now_ms() + 2 * 86_400_000).unwrap(), 1);
        assert!(restore(root, "../../etc~20261203-120000").is_err());
    }
}
