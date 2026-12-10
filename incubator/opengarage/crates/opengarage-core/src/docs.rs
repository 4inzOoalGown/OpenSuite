use crate::db::ATTACH_DIR;
use crate::records::{self, Document, DOC_CATEGORIES};
use crate::{hex, Date, Error, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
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
    pub cost_id: Option<i64>,
    pub part_id: Option<i64>,
    pub expires: Option<Date>,
    pub note: String,
    pub today: Date,
}

fn check_link(c: &Connection, table: &str, id: Option<i64>, vid: i64) -> Result<()> {
    if let Some(id) = id {
        let owner: Option<i64> = rusqlite::OptionalExtension::optional(c.query_row(
            &format!("SELECT vehicle_id FROM {table} WHERE id = ?1"),
            [id],
            |r| r.get(0),
        ))?;
        match owner {
            None => return Err(Error::not_found(table, id)),
            Some(o) if o != vid => {
                return Err(Error::with(
                    "link_other_vehicle",
                    format!("{table} {id} belongs to another vehicle"),
                    json!({ "what": table }),
                ))
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_links(
    c: &Connection,
    vid: i64,
    service: Option<i64>,
    cost: Option<i64>,
    part: Option<i64>,
) -> Result<()> {
    check_link(c, "services", service, vid)?;
    check_link(c, "costs", cost, vid)?;
    check_link(c, "parts", part, vid)
}

fn clean_note(note: &str) -> Result<String> {
    let n = note.trim();
    if n.chars().count() > 2000 {
        return Err(Error::with(
            "too_long",
            "note is longer than 2000 characters",
            json!({ "field": "note", "max": 2000 }),
        ));
    }
    Ok(n.to_string())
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
    let note = clean_note(&d.note)?;
    check_links(c, d.vehicle_id, d.service_id, d.cost_id, d.part_id)?;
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
        check_links(&tx, d.vehicle_id, d.service_id, d.cost_id, d.part_id)?;
        tx.execute(
            "INSERT INTO documents (vehicle_id, name, original_name, stored, size, sha256, added, category, service_id, note, expires, cost_id, part_id) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            rusqlite::params![d.vehicle_id, name, original, stored, size as i64, sha, d.today.to_string(), category, d.service_id, note, d.expires.map(|x| x.to_string()), d.cost_id, d.part_id],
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

#[derive(Debug, Clone, Deserialize)]
pub struct DocUpdate {
    pub id: i64,
    pub name: String,
    #[serde(default = "other")]
    pub category: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub expires: Option<Date>,
    #[serde(default)]
    pub service_id: Option<i64>,
    #[serde(default)]
    pub cost_id: Option<i64>,
    #[serde(default)]
    pub part_id: Option<i64>,
}

fn other() -> String {
    "other".into()
}

pub fn update(c: &mut Connection, u: &DocUpdate) -> Result<Document> {
    let name = u.name.trim();
    if name.is_empty() {
        return Err(Error::with(
            "required",
            "name is required",
            json!({ "field": "name" }),
        ));
    }
    if name.chars().count() > 200 {
        return Err(Error::with(
            "too_long",
            "name is longer than 200 characters",
            json!({ "field": "name", "max": 200 }),
        ));
    }
    if !DOC_CATEGORIES.contains(&u.category.as_str()) {
        return Err(Error::invalid(format!(
            "unknown document category {:?}",
            u.category
        )));
    }
    let note = clean_note(&u.note)?;
    let tx = c.transaction()?;
    let d = records::document(&tx, u.id)?;
    check_links(&tx, d.vehicle_id, u.service_id, u.cost_id, u.part_id)?;
    tx.execute(
        "UPDATE documents SET name = ?1, category = ?2, note = ?3, expires = ?4, service_id = ?5, cost_id = ?6, part_id = ?7 WHERE id = ?8",
        rusqlite::params![name, u.category, note, u.expires.map(|x| x.to_string()), u.service_id, u.cost_id, u.part_id, u.id],
    )?;
    tx.commit()?;
    records::document(c, u.id)
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Filter {
    #[serde(default)]
    pub vehicle_id: Option<i64>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub expiring_within: Option<i64>,
    #[serde(default)]
    pub linked: Option<String>,
}

pub fn matches(d: &Document, f: &Filter, today: Date) -> bool {
    if f.vehicle_id.is_some_and(|v| v != d.vehicle_id) {
        return false;
    }
    if let Some(c) = f.category.as_deref().filter(|c| !c.is_empty()) {
        if d.category != c {
            return false;
        }
    }
    if let Some(n) = f.expiring_within {
        if !d.expires.is_some_and(|e| today.days_until(e) <= n) {
            return false;
        }
    }
    match f.linked.as_deref() {
        Some("service") if d.service_id.is_none() => return false,
        Some("cost") if d.cost_id.is_none() => return false,
        Some("part") if d.part_id.is_none() => return false,
        Some("none") if d.service_id.is_some() || d.cost_id.is_some() || d.part_id.is_some() => {
            return false
        }
        _ => {}
    }
    if let Some(q) = f.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        let q = q.to_lowercase();
        let hay = [&d.name, &d.original_name, &d.note, &d.category];
        if !hay.iter().any(|h| h.to_lowercase().contains(&q)) && !d.sha256.starts_with(&q) {
            return false;
        }
    }
    true
}

pub fn find(c: &Connection, f: &Filter, today: Date) -> Result<Vec<Document>> {
    let mut s = c.prepare(&format!(
        "SELECT {} FROM documents ORDER BY vehicle_id, added, id",
        records::DOC_COLS
    ))?;
    let all = s
        .query_map([], records::doc_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(all.into_iter().filter(|d| matches(d, f, today)).collect())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Verified {
    pub id: i64,
    pub vehicle_id: i64,
    pub name: String,
    pub stored: String,
    pub expected_sha256: String,
    pub actual_sha256: Option<String>,
    pub expected_size: i64,
    pub actual_size: Option<u64>,
    pub ok: bool,
    pub problem: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    pub checked: usize,
    pub ok: usize,
    pub missing: usize,
    pub changed: usize,
    pub files: usize,
    pub bytes: u64,
    pub documents: Vec<Verified>,
}

pub fn verify_all(c: &Connection, data: &Path, vehicle: Option<i64>) -> Result<VerifyReport> {
    let docs = find(
        c,
        &Filter {
            vehicle_id: vehicle,
            ..Default::default()
        },
        Date::from_days(0),
    )?;
    let mut cache: std::collections::HashMap<String, Option<(String, u64)>> =
        std::collections::HashMap::new();
    let mut out = Vec::new();
    for d in docs {
        let got = cache
            .entry(d.stored.clone())
            .or_insert_with(|| {
                stored_path(data, &d.stored)
                    .and_then(|p| crate::sha256_file(&p))
                    .ok()
            })
            .clone();
        let problem = match &got {
            None => Some("missing"),
            Some((sha, size)) if *sha != d.sha256 || *size as i64 != d.size => Some("changed"),
            _ => None,
        };
        out.push(Verified {
            id: d.id,
            vehicle_id: d.vehicle_id,
            name: d.name,
            stored: d.stored,
            expected_sha256: d.sha256,
            actual_sha256: got.as_ref().map(|g| g.0.clone()),
            expected_size: d.size,
            actual_size: got.as_ref().map(|g| g.1),
            ok: problem.is_none(),
            problem,
        });
    }
    let files = cache.len();
    let bytes = cache.values().flatten().map(|v| v.1).sum();
    Ok(VerifyReport {
        checked: out.len(),
        ok: out.iter().filter(|v| v.ok).count(),
        missing: out.iter().filter(|v| v.problem == Some("missing")).count(),
        changed: out.iter().filter(|v| v.problem == Some("changed")).count(),
        files,
        bytes,
        documents: out,
    })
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
