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
}

#[derive(Debug, Clone, Serialize)]
pub struct Restored {
    pub from: String,
    pub safety_copy: String,
    pub articles: i64,
    pub locations: i64,
    pub movements: i64,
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
    Ok(Summary {
        path: path.display().to_string(),
        bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        articles: q("SELECT count(*) FROM articles")?,
        locations: q("SELECT count(*) FROM locations")?,
        movements: q("SELECT count(*) FROM movements")?,
    })
}

pub fn backup(live: &Connection, dir: &Path) -> Result<Summary> {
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
    {
        let t = Connection::open(temp)?;
        t.pragma_update(None, "journal_mode", "DELETE")?;
        let mut live = db::open(data)?;
        let ps_live: i64 = live.pragma_query_value(None, "page_size", |r| r.get(0))?;
        let ps_src: i64 = t.pragma_query_value(None, "page_size", |r| r.get(0))?;
        if ps_live != ps_src {
            t.pragma_update(None, "page_size", ps_live)?;
            t.execute_batch("VACUUM")?;
        }
        let dir = data.join("backups");
        std::fs::create_dir_all(&dir)?;
        let safety = backup(&live, &dir)?;
        copy_db(&t, &mut live)?;
        let after = stock::verify(&live)?;
        if !after.ok {
            let s = Connection::open(&safety.path)?;
            copy_db(&s, &mut live)?;
            return Err(Error::new(
                "restore_failed",
                "the restored database failed its check; the previous state was put back",
            ));
        }
        let q = |sql: &str| -> Result<i64> { Ok(live.query_row(sql, [], |r| r.get(0))?) };
        Ok(Restored {
            from: src.display().to_string(),
            safety_copy: safety.path,
            articles: q("SELECT count(*) FROM articles")?,
            locations: q("SELECT count(*) FROM locations")?,
            movements: q("SELECT count(*) FROM movements")?,
        })
    }
}
