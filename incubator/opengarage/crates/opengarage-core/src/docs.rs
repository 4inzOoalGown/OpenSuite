use crate::db::ATTACH_DIR;
use crate::records::{self, Document, DOC_CATEGORIES};
use crate::{hex, Date, Error, Result};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const MAX_SIZE: u64 = 1 << 30;

fn ext(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_else(|| "bin".into())
}

pub fn stored_path(data: &Path, stored: &str) -> Result<PathBuf> {
    let ok = stored.split('/').count() == 3
        && stored.starts_with("attachments/")
        && stored.split('/').all(|s| {
            !s.is_empty()
                && s != ".."
                && s != "."
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
        });
    if !ok {
        return Err(Error::invalid(format!(
            "unexpected attachment path {stored:?}"
        )));
    }
    Ok(stored.split('/').fold(data.to_path_buf(), |p, s| p.join(s)))
}

pub struct NewDoc<'a> {
    pub vehicle_id: i64,
    pub source: &'a Path,
    pub name: Option<String>,
    pub category: Option<String>,
    pub service_id: Option<i64>,
    pub note: String,
    pub today: Date,
}

pub fn add(c: &mut Connection, data: &Path, d: NewDoc) -> Result<Document> {
    records::vehicle(c, d.vehicle_id)?;
    let meta = std::fs::metadata(d.source).map_err(|e| {
        Error::with(
            "source_missing",
            format!("cannot read {}: {e}", d.source.display()),
            json!({ "path": d.source }),
        )
    })?;
    if !meta.is_file() {
        return Err(Error::with(
            "source_not_file",
            format!("{} is not a file", d.source.display()),
            json!({ "path": d.source }),
        ));
    }
    if meta.len() > MAX_SIZE {
        return Err(Error::with(
            "source_too_large",
            format!("{} is larger than 1 GiB", d.source.display()),
            json!({ "path": d.source }),
        ));
    }
    let category = d.category.unwrap_or_else(|| "other".into());
    if !DOC_CATEGORIES.contains(&category.as_str()) {
        return Err(Error::invalid(format!(
            "unknown document category {category:?}"
        )));
    }
    let original = d
        .source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let name = d
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| original.clone());
    let dir = data.join(ATTACH_DIR);
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!(
        ".incoming-{}-{}",
        std::process::id(),
        crate::now_secs()
    ));
    let (sha, size) = copy_hashing(d.source, &tmp).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    let stored = format!("{ATTACH_DIR}/{}/{sha}.{}", &sha[..2], ext(d.source));
    let dest = stored_path(data, &stored)?;
    let created = if dest.exists() {
        std::fs::remove_file(&tmp)?;
        false
    } else {
        std::fs::create_dir_all(dest.parent().unwrap_or(&dir))?;
        std::fs::rename(&tmp, &dest).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
        true
    };
    let res = (|| -> Result<i64> {
        let tx = c.transaction()?;
        if let Some(s) = d.service_id {
            let vid: i64 = tx
                .query_row("SELECT vehicle_id FROM services WHERE id = ?1", [s], |r| {
                    r.get(0)
                })
                .map_err(|_| Error::not_found("service", s))?;
            if vid != d.vehicle_id {
                return Err(Error::invalid("the service belongs to another vehicle"));
            }
        }
        tx.execute(
            "INSERT INTO documents (vehicle_id, name, original_name, stored, size, sha256, added, category, service_id, note) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            rusqlite::params![d.vehicle_id, name, original, stored, size as i64, sha, d.today.to_string(), category, d.service_id, d.note.trim()],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    })();
    match res {
        Ok(id) => records::document(c, id),
        Err(e) => {
            if created {
                let _ = std::fs::remove_file(&dest);
            }
            Err(e)
        }
    }
}

fn copy_hashing(src: &Path, dst: &Path) -> Result<(String, u64)> {
    let mut f = std::fs::File::open(src)
        .map_err(|e| Error::io(format!("cannot read {}: {e}", src.display())))?;
    let mut o = std::fs::File::create_new(dst)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n = 0u64;
    loop {
        let k = f.read(&mut buf)?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        o.write_all(&buf[..k])?;
        n += k as u64;
    }
    o.sync_all()?;
    Ok((hex(&h.finalize()), n))
}

pub fn update(c: &Connection, id: i64, name: &str, category: &str, note: &str) -> Result<Document> {
    records::document(c, id)?;
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::with(
            "required",
            "name is required",
            json!({ "field": "name" }),
        ));
    }
    if !DOC_CATEGORIES.contains(&category) {
        return Err(Error::invalid(format!(
            "unknown document category {category:?}"
        )));
    }
    c.execute(
        "UPDATE documents SET name = ?1, category = ?2, note = ?3 WHERE id = ?4",
        rusqlite::params![name, category, note.trim(), id],
    )?;
    records::document(c, id)
}

pub fn delete(c: &mut Connection, data: &Path, id: i64) -> Result<()> {
    let d = records::document(c, id)?;
    c.execute("DELETE FROM documents WHERE id = ?1", [id])?;
    let others: i64 = c.query_row(
        "SELECT COUNT(*) FROM documents WHERE stored = ?1",
        [&d.stored],
        |r| r.get(0),
    )?;
    if others == 0 {
        let p = stored_path(data, &d.stored)?;
        if p.exists() {
            std::fs::remove_file(p)?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Check {
    pub id: i64,
    pub ok: bool,
    pub problem: Option<&'static str>,
}

pub fn check(data: &Path, d: &Document) -> Check {
    let problem = match stored_path(data, &d.stored).and_then(|p| crate::sha256_file(&p)) {
        Ok((sha, size)) if sha == d.sha256 && size as i64 == d.size => None,
        Ok(_) => Some("changed"),
        Err(_) => Some("missing"),
    };
    Check {
        id: d.id,
        ok: problem.is_none(),
        problem,
    }
}

pub fn verified_path(c: &Connection, data: &Path, id: i64) -> Result<PathBuf> {
    let d = records::document(c, id)?;
    let ch = check(data, &d);
    match ch.problem {
        None => stored_path(data, &d.stored),
        Some(p) => Err(Error::with(
            if p == "missing" {
                "document_missing"
            } else {
                "document_changed"
            },
            format!(
                "the stored copy of {:?} is {p}; restore it from a backup",
                d.name
            ),
            json!({ "name": d.name }),
        )),
    }
}

pub fn collect_garbage(c: &Connection, data: &Path) -> Result<usize> {
    let mut s = c.prepare("SELECT DISTINCT stored FROM documents")?;
    let keep: HashSet<String> = s
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let root = data.join(ATTACH_DIR);
    let mut removed = 0;
    let Ok(dirs) = std::fs::read_dir(&root) else {
        return Ok(0);
    };
    for sub in dirs.flatten() {
        if !sub.path().is_dir() {
            continue;
        }
        for f in std::fs::read_dir(sub.path())?.flatten() {
            let rel = format!(
                "{ATTACH_DIR}/{}/{}",
                sub.file_name().to_string_lossy(),
                f.file_name().to_string_lossy()
            );
            if f.path().is_file() && !keep.contains(&rel) {
                std::fs::remove_file(f.path())?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}
