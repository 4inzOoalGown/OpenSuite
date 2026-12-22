use crate::attachments::{self, sha256_bytes};
use crate::csvio::new_file;
use crate::{db, now_ms, stamp, stock, Error, Result};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::Connection;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub path: String,
    pub bytes: u64,
    pub articles: i64,
    pub locations: i64,
    pub movements: i64,
    pub schema: i32,
    pub attachments: i64,
    pub attachments_missing: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Restored {
    pub from: String,
    pub safety_copy: String,
    pub articles: i64,
    pub locations: i64,
    pub movements: i64,
    pub attachments: i64,
    pub attachments_written: i64,
    pub attachments_missing: i64,
}

fn copy_db(from: &Connection, to: &mut Connection) -> Result<()> {
    let b = Backup::new(from, to)?;
    match b.step(-1)? {
        StepResult::Done => Ok(()),
        StepResult::Busy | StepResult::Locked => {
            Err(Error::new("busy", "the database is busy; try again"))
        }
        _ => Err(Error::new("db", "the copy did not finish")),
    }
}

fn not_database(path: &Path, e: &rusqlite::Error) -> Error {
    Error::new(
        "not_database",
        format!("{} is not a readable SQLite database: {e}", path.display()),
    )
    .with("path", path.display().to_string())
}

pub fn check(path: &Path) -> Result<Summary> {
    let c = Connection::open(path).map_err(|e| not_database(path, &e))?;
    c.busy_timeout(std::time::Duration::from_secs(10))?;
    let head = |e: rusqlite::Error| not_database(path, &e);
    let app: i32 = c
        .pragma_query_value(None, "application_id", |r| r.get(0))
        .map_err(head)?;
    let ver: i32 = c
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(head)?;
    if app != db::APP_ID || ver < 1 {
        return Err(db::not_openparts(path));
    }
    if ver > db::SCHEMA {
        return Err(Error::new(
            "newer_schema",
            format!("{} was written by a newer OpenParts", path.display()),
        ));
    }
    let problems = db::integrity(&c).map_err(|e| {
        Error::new(
            "integrity",
            format!("integrity check failed on {}: {e}", path.display()),
        )
        .with("path", path.display().to_string())
        .with("detail", e.message)
    })?;
    if !problems.is_empty() {
        return Err(Error::new(
            "integrity",
            format!(
                "integrity check failed on {}: {}",
                path.display(),
                problems.join("; ")
            ),
        )
        .with("path", path.display().to_string())
        .with("detail", problems.join("; ")));
    }
    c.pragma_update(None, "foreign_keys", true)?;
    let v = stock::verify(&c)?;
    if !v.ok {
        return Err(Error::new(
            "journal_mismatch",
            format!(
                "{}: stock does not match the movement journal ({} differences)",
                path.display(),
                v.differences.len()
            ),
        )
        .with("path", path.display().to_string())
        .with("count", v.differences.len()));
    }
    let q = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
    let (files, missing) = check_files(&c, path)?;
    Ok(Summary {
        path: path.display().to_string(),
        bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        articles: q("SELECT count(*) FROM articles")?,
        locations: q("SELECT count(*) FROM locations")?,
        movements: q("SELECT count(*) FROM movements")?,
        schema: ver,
        attachments: files,
        attachments_missing: missing,
    })
}

fn check_files(c: &Connection, path: &Path) -> Result<(i64, i64)> {
    if !db::has_table(c, "attachments")? {
        return Ok((0, 0));
    }
    let total: i64 = c.query_row("SELECT count(*) FROM attachments", [], |r| r.get(0))?;
    if !db::has_table(c, "backup_files")? {
        return Ok((total, total));
    }
    let mut st = c.prepare(
        "SELECT a.name, a.sha256, f.sha256, f.data FROM attachments a JOIN backup_files f ON f.stored = a.stored",
    )?;
    let mut rows = st.query([])?;
    let mut present = 0;
    while let Some(r) = rows.next()? {
        let name: String = r.get(0)?;
        let want: String = r.get(1)?;
        let listed: String = r.get(2)?;
        let data: Vec<u8> = r.get(3)?;
        if want != listed || sha256_bytes(&data) != want {
            return Err(Error::new(
                "backup_attachment_corrupt",
                format!(
                    "{}: the attachment {name} in the backup does not match its SHA-256",
                    path.display()
                ),
            )
            .with("path", path.display().to_string())
            .with("name", name));
        }
        present += 1;
    }
    Ok((total, total - present))
}

fn embed_files(dst: &Connection, data: &Path) -> Result<()> {
    if !db::has_table(dst, "attachments")? {
        return Ok(());
    }
    dst.execute_batch(
        "CREATE TABLE backup_files (stored TEXT PRIMARY KEY, sha256 TEXT NOT NULL, data BLOB NOT NULL)",
    )?;
    let list: Vec<(String, String)> = {
        let mut st = dst.prepare("SELECT stored, sha256 FROM attachments ORDER BY id")?;
        let r = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        r
    };
    for (stored, sha) in list {
        let Ok(p) = attachments::stored_path(data, &stored) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        if sha256_bytes(&bytes) != sha {
            continue;
        }
        dst.execute(
            "INSERT INTO backup_files (stored, sha256, data) VALUES (?1, ?2, ?3)",
            rusqlite::params![stored, sha, bytes],
        )?;
    }
    Ok(())
}

pub fn backup(live: &Connection, data: &Path, dir: &Path) -> Result<Summary> {
    let (final_path, reserved) = new_file(
        dir,
        &format!("openparts-backup-{}", stamp(now_ms())),
        "sqlite",
    )?;
    drop(reserved);
    let partial = final_path.with_extension("sqlite.partial");
    let r = (|| -> Result<Summary> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)?;
        {
            let mut dst = Connection::open(&partial)?;
            copy_db(live, &mut dst)?;
            dst.pragma_update(None, "journal_mode", "DELETE")?;
            embed_files(&dst, data)?;
        }
        check(&partial)?;
        std::fs::rename(&partial, &final_path)?;
        let mut s = check(&final_path)?;
        s.path = final_path.display().to_string();
        Ok(s)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&partial);
        let _ = std::fs::remove_file(&final_path);
    }
    r
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

pub fn restore(data: &Path, src: &Path) -> Result<Restored> {
    let live_path = db::path(data);
    let meta = std::fs::metadata(src).map_err(|e| {
        Error::new("io", format!("cannot read {}: {e}", src.display()))
            .with("path", src.display().to_string())
    })?;
    if !meta.is_file() {
        return Err(
            Error::new("not_a_file", format!("{} is not a file", src.display()))
                .with("path", src.display().to_string()),
        );
    }
    if same_file(src, &live_path) {
        return Err(Error::new(
            "same_file",
            "this is the database in use; choose a backup file",
        ));
    }
    std::fs::create_dir_all(data)?;
    let (temp, f) = new_file(data, &format!("restore-{}", stamp(now_ms())), "partial")?;
    drop(f);
    let r = restore_from(data, src, &temp);
    let _ = std::fs::remove_file(&temp);
    for ext in ["partial-journal", "partial-wal", "partial-shm"] {
        let _ = std::fs::remove_file(temp.with_extension(ext));
    }
    r
}

fn restore_from(data: &Path, src: &Path, temp: &Path) -> Result<Restored> {
    std::fs::copy(src, temp).map_err(|e| {
        Error::new("io", format!("cannot copy {}: {e}", src.display()))
            .with("path", src.display().to_string())
    })?;
    check(temp).map_err(|mut e| {
        if let Some(p) = e.params.get_mut("path") {
            *p = src.display().to_string().into();
        }
        e.message = e
            .message
            .replace(&temp.display().to_string(), &src.display().to_string());
        e
    })?;
    let t = Connection::open(temp)?;
    t.pragma_update(None, "journal_mode", "DELETE")?;
    let mut live = db::open(data)?;
    let dir = data.join("backups");
    std::fs::create_dir_all(&dir)?;
    let safety = backup(&live, data, &dir)?;
    let written = extract_files(&t, data)?;
    if db::has_table(&t, "backup_files")? {
        t.execute_batch("DROP TABLE backup_files; VACUUM;")?;
    }
    let ps_live: i64 = live.pragma_query_value(None, "page_size", |r| r.get(0))?;
    let ps_src: i64 = t.pragma_query_value(None, "page_size", |r| r.get(0))?;
    if ps_live != ps_src {
        t.pragma_update(None, "page_size", ps_live)?;
        t.execute_batch("VACUUM")?;
    }
    copy_db(&t, &mut live)?;
    drop(t);
    drop(live);
    let checked = db::open(data).and_then(|c| {
        let v = stock::verify(&c)?;
        Ok((c, v))
    });
    let live = match checked {
        Ok((c, v)) if v.ok => c,
        _ => {
            let s = Connection::open(&safety.path)?;
            let mut live = Connection::open(db::path(data))?;
            live.busy_timeout(std::time::Duration::from_secs(10))?;
            copy_db(&s, &mut live)?;
            if db::has_table(&live, "backup_files")? {
                live.execute_batch("DROP TABLE backup_files")?;
            }
            return Err(Error::new(
                "restore_failed",
                "the restored database failed its check; the previous state was put back",
            ));
        }
    };
    let files = attachments::verify(&live, data, None)?;
    let q = |sql: &str| -> Result<i64> { Ok(live.query_row(sql, [], |r| r.get(0))?) };
    Ok(Restored {
        from: src.display().to_string(),
        safety_copy: safety.path,
        articles: q("SELECT count(*) FROM articles")?,
        locations: q("SELECT count(*) FROM locations")?,
        movements: q("SELECT count(*) FROM movements")?,
        attachments: files.checked as i64,
        attachments_written: written,
        attachments_missing: (files.missing + files.changed) as i64,
    })
}

fn extract_files(t: &Connection, data: &Path) -> Result<i64> {
    if !db::has_table(t, "backup_files")? {
        return Ok(0);
    }
    let d = attachments::dir(data);
    std::fs::create_dir_all(&d)?;
    let mut st = t.prepare("SELECT stored, sha256, data FROM backup_files")?;
    let mut rows = st.query([])?;
    let mut n = 0;
    while let Some(r) = rows.next()? {
        let stored: String = r.get(0)?;
        let sha: String = r.get(1)?;
        let bytes: Vec<u8> = r.get(2)?;
        let target = attachments::stored_path(data, &stored)?;
        if attachments::sha256_file(&target).is_ok_and(|(h, _)| h == sha) {
            continue;
        }
        let part = d.join(format!(".{stored}.partial"));
        let mut w = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&part)?;
        std::io::Write::write_all(&mut w, &bytes)?;
        w.sync_all()?;
        drop(w);
        std::fs::rename(&part, &target)?;
        n += 1;
    }
    Ok(n)
}
