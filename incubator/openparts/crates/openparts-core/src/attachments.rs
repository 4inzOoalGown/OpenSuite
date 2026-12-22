use crate::catalog::{check_text, get_article};
use crate::csvio::new_file;
use crate::{now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const MAX_BYTES: u64 = 50 << 20;
pub const PREVIEW_BYTES: u64 = 8 << 20;
pub const DIR: &str = "attachments";

pub fn dir(data: &Path) -> PathBuf {
    data.join(DIR)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256_bytes(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

pub fn sha256_file(p: &Path) -> std::io::Result<(String, u64)> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n = 0u64;
    loop {
        let k = f.read(&mut buf)?;
        if k == 0 {
            break;
        }
        n += k as u64;
        h.update(&buf[..k]);
    }
    Ok((hex(&h.finalize()), n))
}

#[derive(Debug, Clone, Serialize)]
pub struct Attachment {
    pub id: i64,
    pub article_id: i64,
    pub number: String,
    pub kind: String,
    pub name: String,
    pub stored: String,
    pub size: i64,
    pub sha256: String,
    pub added_at: i64,
    pub note: String,
}

const SELECT: &str = "SELECT x.id, x.article_id, a.number, x.kind, x.name, x.stored, x.size, x.sha256, x.added_at, x.note
  FROM attachments x JOIN articles a ON a.id = x.article_id";

fn row(r: &Row) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: r.get(0)?,
        article_id: r.get(1)?,
        number: r.get(2)?,
        kind: r.get(3)?,
        name: r.get(4)?,
        stored: r.get(5)?,
        size: r.get(6)?,
        sha256: r.get(7)?,
        added_at: r.get(8)?,
        note: r.get(9)?,
    })
}

pub fn list(c: &Connection, article: Option<i64>) -> Result<Vec<Attachment>> {
    let mut st = c.prepare(&format!(
        "{SELECT} WHERE (?1 IS NULL OR x.article_id = ?1) ORDER BY a.number COLLATE NOCASE, x.kind, x.name COLLATE NOCASE, x.id"
    ))?;
    let rows = st
        .query_map([article], row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn get(c: &Connection, id: i64) -> Result<Attachment> {
    c.query_row(&format!("{SELECT} WHERE x.id = ?1"), [id], row)
        .optional()?
        .ok_or_else(|| Error::not_found("attachment", id))
}

pub fn guess_kind(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "datasheet",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => "image",
        _ => "other",
    }
}

pub fn mime(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

fn safe_stem(name: &str) -> String {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let s: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    if s.is_empty() {
        "file".into()
    } else {
        s
    }
}

fn safe_ext(name: &str) -> String {
    let e: String = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase();
    if e.is_empty() {
        "bin".into()
    } else {
        e
    }
}

pub fn stored_path(data: &Path, stored: &str) -> Result<PathBuf> {
    if stored.is_empty()
        || stored.contains(['/', '\\', ':'])
        || stored.starts_with('.')
        || stored.contains("..")
    {
        return Err(Error::new(
            "attachment_name",
            format!("invalid stored attachment name {stored}"),
        ));
    }
    Ok(dir(data).join(stored))
}

fn io_err(code: &'static str, p: &Path, e: std::io::Error) -> Error {
    Error::new(code, format!("{}: {e}", p.display())).with("path", p.display().to_string())
}

pub fn add(
    c: &mut Connection,
    data: &Path,
    article: i64,
    src: &Path,
    kind: Option<&str>,
    note: &str,
) -> Result<Attachment> {
    check_text("note", note, 2000, true)?;
    let a = get_article(c, article)?;
    let meta = std::fs::metadata(src).map_err(|e| io_err("io", src, e))?;
    if !meta.is_file() {
        return Err(
            Error::new("not_a_file", format!("{} is not a file", src.display()))
                .with("path", src.display().to_string()),
        );
    }
    if meta.len() > MAX_BYTES {
        return Err(Error::new(
            "attachment_too_big",
            format!("{} is larger than {} MiB", src.display(), MAX_BYTES >> 20),
        )
        .with("path", src.display().to_string())
        .with("max", MAX_BYTES >> 20));
    }
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| "file".into());
    check_text("name", &name, 255, false)?;
    let kind = match kind.map(str::trim).filter(|k| !k.is_empty()) {
        None => guess_kind(&name),
        Some("datasheet") => "datasheet",
        Some("image") => "image",
        Some("other") => "other",
        Some(k) => {
            return Err(Error::invalid(
                "kind",
                format!("kind must be datasheet, image or other, not {k}"),
            ))
        }
    };
    let d = dir(data);
    std::fs::create_dir_all(&d)?;
    let (dest, mut out) = new_file(
        &d,
        &format!("a{article}-{}", safe_stem(&name)),
        &safe_ext(&name),
    )?;
    let copied = (|| -> Result<(String, u64)> {
        let mut f = std::fs::File::open(src).map_err(|e| io_err("io", src, e))?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        let mut n = 0u64;
        loop {
            let k = f.read(&mut buf)?;
            if k == 0 {
                break;
            }
            n += k as u64;
            if n > MAX_BYTES {
                return Err(Error::new(
                    "attachment_too_big",
                    format!("{} is larger than {} MiB", src.display(), MAX_BYTES >> 20),
                )
                .with("path", src.display().to_string())
                .with("max", MAX_BYTES >> 20));
            }
            h.update(&buf[..k]);
            out.write_all(&buf[..k])?;
        }
        out.sync_all()?;
        let sha = hex(&h.finalize());
        let (again, m) = sha256_file(&dest)?;
        if again != sha || m != n {
            return Err(Error::new(
                "attachment_copy",
                format!("the copy of {} does not match the original", src.display()),
            ));
        }
        Ok((sha, n))
    })();
    drop(out);
    let r = copied.and_then(|(sha, size)| {
        let dup: Option<String> = c
            .query_row(
                "SELECT name FROM attachments WHERE article_id = ?1 AND sha256 = ?2",
                params![article, sha],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(n) = dup {
            return Err(Error::new(
                "duplicate_attachment",
                format!("{} already has this file as {n}", a.number),
            )
            .with("number", a.number.clone())
            .with("name", n));
        }
        let stored = dest
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        c.execute(
            "INSERT INTO attachments (article_id, kind, name, stored, size, sha256, added_at, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![article, kind, name, stored, size as i64, sha, now_ms(), note.trim()],
        )?;
        get(c, c.last_insert_rowid())
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&dest);
    }
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_documents_and_images_are_openable() {
        for ok in [
            "a1-sheet.pdf",
            "a1-photo.JPG",
            "a1-x.png",
            "a1-list.csv",
            "a1-n.txt",
        ] {
            assert!(super::openable(ok), "{ok}");
        }
        for no in [
            "a1-setup.exe",
            "a1-run.bat",
            "a1-run.cmd",
            "a1-x.ps1",
            "a1-x.lnk",
            "a1-x.msi",
            "a1-x.js",
            "a1-x.vbs",
            "a1-x.hta",
            "a1-x.scr",
            "a1-x.svg",
            "a1-x.html",
            "a1-x.bin",
            "a1-x",
        ] {
            assert!(!super::openable(no), "{no}");
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub status: &'static str,
    pub expected_sha256: String,
    pub actual_sha256: Option<String>,
}

pub fn check_one(data: &Path, a: &Attachment) -> Check {
    let p = stored_path(data, &a.stored);
    let actual = p.ok().and_then(|p| sha256_file(&p).ok());
    let status = match &actual {
        None => "missing",
        Some((sha, size)) if *sha != a.sha256 || *size as i64 != a.size => "changed",
        Some(_) => "ok",
    };
    Check {
        id: a.id,
        number: a.number.clone(),
        name: a.name.clone(),
        status,
        expected_sha256: a.sha256.clone(),
        actual_sha256: actual.map(|x| x.0),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub ok: bool,
    pub checked: usize,
    pub missing: usize,
    pub changed: usize,
    pub items: Vec<Check>,
}

pub fn verify(c: &Connection, data: &Path, article: Option<i64>) -> Result<Report> {
    let items: Vec<Check> = list(c, article)?
        .iter()
        .map(|a| check_one(data, a))
        .collect();
    let missing = items.iter().filter(|i| i.status == "missing").count();
    let changed = items.iter().filter(|i| i.status == "changed").count();
    Ok(Report {
        ok: missing == 0 && changed == 0,
        checked: items.len(),
        missing,
        changed,
        items,
    })
}

fn verified_path(c: &Connection, data: &Path, id: i64) -> Result<(Attachment, PathBuf)> {
    let a = get(c, id)?;
    let ch = check_one(data, &a);
    if ch.status != "ok" {
        return Err(Error::new(
            if ch.status == "missing" {
                "attachment_missing"
            } else {
                "attachment_changed"
            },
            format!(
                "the stored copy of {} is {}; it does not match the SHA-256 recorded when it was added",
                a.name, ch.status
            ),
        )
        .with("name", a.name.clone()));
    }
    let p = stored_path(data, &a.stored)?;
    Ok((a, p))
}

pub const OPENABLE: [&str; 9] = [
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "txt", "csv",
];

pub fn openable(stored: &str) -> bool {
    Path::new(stored)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OPENABLE.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn path(c: &Connection, data: &Path, id: i64) -> Result<PathBuf> {
    let (a, p) = verified_path(c, data, id)?;
    if !openable(&a.stored) {
        return Err(Error::new(
            "attachment_not_openable",
            format!(
                "{} is not opened by OpenParts; only PDF, image, text and CSV files are opened, so a program or script attached by mistake is never started",
                a.name
            ),
        )
        .with("name", a.name.clone()));
    }
    Ok(p)
}

pub fn read(c: &Connection, data: &Path, id: i64) -> Result<(Attachment, Vec<u8>)> {
    let (a, p) = verified_path(c, data, id)?;
    if a.size as u64 > PREVIEW_BYTES {
        return Err(Error::new(
            "attachment_too_big",
            format!("{} is too large for a preview", a.name),
        )
        .with("max", PREVIEW_BYTES >> 20));
    }
    let b = std::fs::read(&p)?;
    if sha256_bytes(&b) != a.sha256 {
        return Err(Error::new(
            "attachment_changed",
            format!("the stored copy of {} changed while it was read", a.name),
        )
        .with("name", a.name.clone()));
    }
    Ok((a, b))
}

pub fn remove(c: &mut Connection, data: &Path, id: i64) -> Result<Attachment> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let a = get(&tx, id)?;
    let p = stored_path(data, &a.stored)?;
    tx.execute("DELETE FROM attachments WHERE id = ?1", [id])?;
    tx.commit()?;
    match std::fs::remove_file(&p) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_err("io", &p, e)),
    }
    Ok(a)
}
