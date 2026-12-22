use crate::db::{self, ATTACH_DIR, DB_FILE, SCHEMA_VERSION};
use crate::{docs, hex, now_secs, stamp, Error, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "opengarage-backup";
pub const MANIFEST: &str = "manifest.json";
pub const TABLES: &[&str] = &[
    "vehicles",
    "odometer",
    "fuel",
    "services",
    "service_items",
    "items",
    "costs",
    "parts",
    "documents",
    "item_events",
    "diagnostics",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub created: u64,
    pub app_version: String,
    pub schema_version: i64,
    pub files: Vec<FileEntry>,
    pub counts: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Created {
    pub path: PathBuf,
    pub size: u64,
    pub manifest: Manifest,
    pub warnings: Vec<String>,
}

pub fn counts(c: &Connection) -> Result<BTreeMap<String, i64>> {
    let mut m = BTreeMap::new();
    for t in TABLES {
        let exists: i64 = c.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [t],
            |r| r.get(0),
        )?;
        if exists == 0 {
            continue;
        }
        m.insert(
            t.to_string(),
            c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?,
        );
    }
    Ok(m)
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp_in(parent: &Path, tag: &str) -> Result<TempDir> {
    for i in 0..100 {
        let p = parent.join(format!(".{tag}-{}-{}-{i}", crate::pid(), now_secs()));
        if std::fs::create_dir(&p).is_ok() {
            return Ok(TempDir(p));
        }
    }
    Err(Error::io(format!(
        "cannot create a temporary folder in {}",
        parent.display()
    )))
}

fn hash_file(p: &Path) -> Result<FileEntry> {
    let (sha, size) = crate::sha256_file(p)?;
    Ok(FileEntry {
        path: String::new(),
        size,
        sha256: sha,
    })
}

pub fn create(data: &Path, dest: &Path) -> Result<Created> {
    if dest.exists() {
        return Err(Error::with(
            "exists",
            format!("{} already exists; choose a new file name", dest.display()),
            json!({ "path": dest }),
        ));
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(Error::with(
            "no_folder",
            format!("the folder {} does not exist", parent.display()),
            json!({ "path": parent }),
        ));
    }
    let c = db::open(data)?;
    let tmp = temp_in(data, "backup")?;
    let snap = tmp.0.join(DB_FILE);
    c.execute("VACUUM INTO ?1", [snap.to_string_lossy()])?;
    let snapc = db::open_existing_readonly(&snap)?;
    let mut warnings = Vec::new();
    let mut stored: Vec<(String, String, String)> = {
        let mut s =
            snapc.prepare("SELECT DISTINCT stored, sha256, name FROM documents ORDER BY stored")?;
        let v = s
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        v
    };
    stored.dedup_by(|a, b| a.0 == b.0);
    let mut files = vec![FileEntry {
        path: DB_FILE.into(),
        ..hash_file(&snap)?
    }];
    let mut sources = vec![snap.clone()];
    for (rel, sha, name) in &stored {
        let p = docs::stored_path(data, rel)?;
        match hash_file(&p) {
            Ok(e) => {
                if &e.sha256 != sha {
                    warnings.push(format!(
                        "{name}: the stored copy no longer matches its recorded SHA-256"
                    ));
                }
                files.push(FileEntry {
                    path: rel.clone(),
                    ..e
                });
                sources.push(p);
            }
            Err(_) => warnings.push(format!(
                "{name}: the stored copy is missing and is not in the backup"
            )),
        }
    }
    let manifest = Manifest {
        format: FORMAT.into(),
        version: 1,
        created: now_secs(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        schema_version: db::version(&snapc)?,
        files,
        counts: counts(&snapc)?,
    };
    drop(snapc);
    let part = parent.join(format!(
        ".{}.part",
        dest.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let res = (|| -> Result<()> {
        let f = File::create_new(&part)?;
        let mut z = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        z.start_file(MANIFEST, opts).map_err(Error::io)?;
        z.write_all(
            serde_json::to_string_pretty(&manifest)
                .map_err(Error::io)?
                .as_bytes(),
        )?;
        for (e, src) in manifest.files.iter().zip(&sources) {
            z.start_file(e.path.as_str(), opts).map_err(Error::io)?;
            let mut h = Sha256::new();
            let mut r = File::open(src)?;
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let k = r.read(&mut buf)?;
                if k == 0 {
                    break;
                }
                h.update(&buf[..k]);
                z.write_all(&buf[..k])?;
            }
            if hex(&h.finalize()) != e.sha256 {
                return Err(Error::io(format!(
                    "{} changed while the backup was written",
                    e.path
                )));
            }
        }
        let f = z.finish().map_err(Error::io)?;
        f.sync_all()?;
        crate::service::publish_new(&part, dest)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    let size = std::fs::metadata(dest)?.len();
    Ok(Created {
        path: dest.to_path_buf(),
        size,
        manifest,
        warnings,
    })
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Step {
    pub key: &'static str,
    pub status: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Inspection {
    pub path: PathBuf,
    pub ok: bool,
    pub manifest: Option<Manifest>,
    pub problems: Vec<String>,
    pub attachments: usize,
    pub bytes: u64,
    pub archive_size: u64,
    pub archive_sha256: String,
    pub db_counts: Option<BTreeMap<String, i64>>,
    pub documents_checked: usize,
    pub checks: Vec<Step>,
}

fn step(checks: &mut Vec<Step>, key: &'static str, ok: bool, detail: String) {
    checks.push(Step {
        key,
        status: if ok { "ok" } else { "failed" },
        detail,
    });
}

fn skip(checks: &mut Vec<Step>, keys: &[&'static str]) {
    for k in keys {
        checks.push(Step {
            key: k,
            status: "skipped",
            detail: String::new(),
        });
    }
}

fn safe_name(n: &str) -> bool {
    !n.is_empty()
        && !n.starts_with('/')
        && !n.contains('\\')
        && !n.contains(':')
        && n.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
        && (n == DB_FILE
            || n == MANIFEST
            || (n.starts_with(&format!("{ATTACH_DIR}/")) && n.split('/').count() == 3))
}

fn open_zip(p: &Path) -> Result<zip::ZipArchive<File>> {
    let f = File::open(p).map_err(|e| {
        Error::with(
            "archive_unreadable",
            format!("cannot read {}: {e}", p.display()),
            json!({ "path": p }),
        )
    })?;
    zip::ZipArchive::new(f).map_err(|e| {
        Error::with(
            "archive_invalid",
            format!("{} is not a valid backup archive: {e}", p.display()),
            json!({ "path": p }),
        )
    })
}

fn read_manifest(z: &mut zip::ZipArchive<File>) -> Result<Manifest> {
    let mut s = String::new();
    z.by_name(MANIFEST)
        .map_err(|_| {
            Error::new(
                "archive_invalid",
                "the archive has no manifest.json; it is not an OpenGarage backup",
            )
        })?
        .take(16 << 20)
        .read_to_string(&mut s)?;
    let m: Manifest = serde_json::from_str(&s).map_err(|e| {
        Error::new(
            "archive_invalid",
            format!("manifest.json cannot be read: {e}"),
        )
    })?;
    if m.format != FORMAT || m.version != 1 {
        return Err(Error::new(
            "archive_invalid",
            "manifest.json is not an OpenGarage backup manifest of version 1",
        ));
    }
    Ok(m)
}

fn extract_entry(
    z: &mut zip::ZipArchive<File>,
    e: &FileEntry,
    to: Option<&Path>,
) -> std::result::Result<(), String> {
    let mut r = z
        .by_name(&e.path)
        .map_err(|_| format!("{} is listed in the manifest but missing", e.path))?;
    let mut out = match to {
        Some(p) => {
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|x| x.to_string())?;
            }
            Some(File::create_new(p).map_err(|x| format!("cannot write {}: {x}", p.display()))?)
        }
        None => None,
    };
    let mut h = Sha256::new();
    let mut n = 0u64;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let k = r.read(&mut buf).map_err(|x| format!("{}: {x}", e.path))?;
        if k == 0 {
            break;
        }
        n += k as u64;
        if n > e.size {
            return Err(format!("{} is larger than the manifest says", e.path));
        }
        h.update(&buf[..k]);
        if let Some(o) = out.as_mut() {
            o.write_all(&buf[..k]).map_err(|x| x.to_string())?;
        }
    }
    if let Some(o) = out {
        o.sync_all().map_err(|x| x.to_string())?;
    }
    if n != e.size || hex(&h.finalize()) != e.sha256 {
        return Err(format!(
            "{} does not match its SHA-256 in the manifest",
            e.path
        ));
    }
    Ok(())
}

fn rel_path(root: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(root.to_path_buf(), |p, s| p.join(s))
}

pub fn inspect(archive: &Path, scratch: &Path) -> Result<Inspection> {
    let (archive_sha256, archive_size) = crate::sha256_file(archive).map_err(|e| {
        Error::with(
            "archive_unreadable",
            format!("cannot read {}: {e}", archive.display()),
            json!({ "path": archive }),
        )
    })?;
    let mut z = open_zip(archive)?;
    let m = read_manifest(&mut z)?;
    let mut checks = Vec::new();
    step(
        &mut checks,
        "archive",
        true,
        format!("{} entries, {archive_size} bytes", z.len()),
    );
    step(
        &mut checks,
        "manifest",
        m.schema_version <= SCHEMA_VERSION,
        format!(
            "{} {}, OpenGarage {}, schema {}",
            m.format, m.version, m.app_version, m.schema_version
        ),
    );
    let mut problems = Vec::new();
    let listed: HashMap<&str, &FileEntry> = m.files.iter().map(|e| (e.path.as_str(), e)).collect();
    if listed.len() != m.files.len() {
        problems.push("the manifest lists a file twice".to_string());
    }
    for i in 0..z.len() {
        let name = z
            .by_index_raw(i)
            .ok()
            .and_then(|f| f.name().ok().map(|n| n.to_string()))
            .unwrap_or_default();
        if !safe_name(&name) {
            problems.push(format!("unsafe or unexpected entry {name:?}"));
        } else if name != MANIFEST && !listed.contains_key(name.as_str()) {
            problems.push(format!("{name} is not listed in the manifest"));
        }
    }
    for e in &m.files {
        if !safe_name(&e.path) || e.path == MANIFEST {
            problems.push(format!("unsafe path {:?} in the manifest", e.path));
        }
    }
    if !listed.contains_key(DB_FILE) {
        problems.push("the archive has no database".to_string());
    }
    if m.schema_version > SCHEMA_VERSION {
        problems.push(format!("the backup was made by a newer OpenGarage (schema {}, this version reads up to {SCHEMA_VERSION})", m.schema_version));
    }
    step(
        &mut checks,
        "entries",
        problems.is_empty(),
        if problems.is_empty() {
            format!("{} files listed, all paths safe", m.files.len())
        } else {
            problems.join("; ")
        },
    );
    let bytes: u64 = m.files.iter().map(|e| e.size).sum();
    let mut db_counts = None;
    let mut documents_checked = 0;
    if problems.is_empty() {
        let tmp = temp_in(scratch, "inspect")?;
        let before = problems.len();
        for e in &m.files {
            let to = (e.path == DB_FILE).then(|| tmp.0.join(DB_FILE));
            if let Err(p) = extract_entry(&mut z, e, to.as_deref()) {
                problems.push(p);
            }
        }
        step(
            &mut checks,
            "files",
            problems.len() == before,
            if problems.len() == before {
                format!(
                    "size and SHA-256 of {} files match ({bytes} bytes)",
                    m.files.len()
                )
            } else {
                problems[before..].join("; ")
            },
        );
        if problems.is_empty() {
            match check_db(&tmp.0.join(DB_FILE), &m, &listed) {
                Ok(r) => {
                    step(
                        &mut checks,
                        "database",
                        r.integrity == "ok",
                        format!("PRAGMA integrity_check: {}", r.integrity),
                    );
                    step(
                        &mut checks,
                        "counts",
                        r.counts_ok,
                        r.counts
                            .iter()
                            .map(|(k, v)| format!("{k} {v}"))
                            .collect::<Vec<_>>()
                            .join(", "),
                    );
                    step(
                        &mut checks,
                        "documents",
                        r.doc_problems.is_empty(),
                        if r.doc_problems.is_empty() {
                            format!("{} document hashes match the archive", r.documents)
                        } else {
                            r.doc_problems.join("; ")
                        },
                    );
                    documents_checked = r.documents;
                    db_counts = Some(r.counts.clone());
                    problems.extend(r.problems);
                }
                Err(e) => {
                    problems.push(format!("the database cannot be read: {e}"));
                    step(
                        &mut checks,
                        "database",
                        false,
                        format!("the database cannot be read: {e}"),
                    );
                    skip(&mut checks, &["counts", "documents"]);
                }
            }
        } else {
            skip(&mut checks, &["database", "counts", "documents"]);
        }
    } else {
        skip(&mut checks, &["files", "database", "counts", "documents"]);
    }
    Ok(Inspection {
        path: archive.to_path_buf(),
        ok: problems.is_empty(),
        attachments: m.files.iter().filter(|f| f.path != DB_FILE).count(),
        bytes,
        manifest: Some(m),
        problems,
        archive_size,
        archive_sha256,
        db_counts,
        documents_checked,
        checks,
    })
}

pub fn verify(archive: &Path, scratch: &Path) -> Inspection {
    match inspect(archive, scratch) {
        Ok(i) => i,
        Err(e) => {
            let mut checks = vec![Step {
                key: "archive",
                status: "failed",
                detail: e.msg.clone(),
            }];
            skip(
                &mut checks,
                &[
                    "manifest",
                    "entries",
                    "files",
                    "database",
                    "counts",
                    "documents",
                ],
            );
            Inspection {
                path: archive.to_path_buf(),
                ok: false,
                manifest: None,
                problems: vec![e.msg],
                attachments: 0,
                bytes: 0,
                archive_size: std::fs::metadata(archive).map(|m| m.len()).unwrap_or(0),
                archive_sha256: String::new(),
                db_counts: None,
                documents_checked: 0,
                checks,
            }
        }
    }
}

struct DbCheck {
    integrity: String,
    counts: BTreeMap<String, i64>,
    counts_ok: bool,
    documents: usize,
    doc_problems: Vec<String>,
    problems: Vec<String>,
}

fn check_db(p: &Path, m: &Manifest, listed: &HashMap<&str, &FileEntry>) -> Result<DbCheck> {
    let c = db::open_existing_readonly(p)?;
    let mut problems = Vec::new();
    let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if ic != "ok" {
        problems.push(format!("database integrity check: {ic}"));
    }
    if db::version(&c)? != m.schema_version {
        problems.push("the database schema does not match the manifest".into());
    }
    let counts = counts(&c)?;
    let counts_ok = counts == m.counts;
    if !counts_ok {
        problems.push("the record counts do not match the manifest".into());
    }
    let mut s = c.prepare("SELECT name, stored, sha256 FROM documents")?;
    let docs = s
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut doc_problems = Vec::new();
    for (name, stored, sha) in &docs {
        match listed.get(stored.as_str()) {
            None => doc_problems.push(format!("attachment of {name:?} is not in the archive")),
            Some(e) if &e.sha256 != sha => doc_problems.push(format!(
                "attachment of {name:?} does not match its recorded SHA-256"
            )),
            _ => {}
        }
    }
    problems.extend(doc_problems.iter().cloned());
    Ok(DbCheck {
        integrity: ic,
        counts,
        counts_ok,
        documents: docs.len(),
        doc_problems,
        problems,
    })
}

fn refuse(i: &Inspection) -> Error {
    Error::with(
        "backup_invalid",
        format!(
            "the backup did not pass validation: {}",
            i.problems.join("; ")
        ),
        json!({ "problems": i.problems }),
    )
}

fn extract_all(archive: &Path, m: &Manifest, root: &Path) -> Result<()> {
    let mut z = open_zip(archive)?;
    for e in &m.files {
        extract_entry(&mut z, e, Some(&rel_path(root, &e.path)))
            .map_err(|p| Error::with("backup_invalid", p.clone(), json!({ "problems": [p] })))?;
    }
    let mut c = Connection::open(root.join(DB_FILE))?;
    db::configure(&c)?;
    db::migrate(&mut c)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Restored {
    pub data: PathBuf,
    pub kept: Option<PathBuf>,
    pub counts: BTreeMap<String, i64>,
}

pub fn restore_into_new(archive: &Path, target: &Path) -> Result<Restored> {
    if target.exists() && std::fs::read_dir(target)?.next().is_some() {
        return Err(Error::with(
            "target_not_empty",
            format!(
                "{} is not empty; restore into a new or empty folder",
                target.display()
            ),
            json!({ "path": target }),
        ));
    }
    let created = !target.exists();
    std::fs::create_dir_all(target)?;
    let res = inspect(archive, target).and_then(|i| {
        if !i.ok {
            return Err(refuse(&i));
        }
        let m = i.manifest.clone().expect("manifest");
        extract_all(archive, &m, target)?;
        Ok(m)
    });
    let m = match res {
        Ok(m) => m,
        Err(e) => {
            if created {
                let _ = std::fs::remove_dir_all(target);
            }
            return Err(e);
        }
    };
    Ok(Restored {
        data: target.to_path_buf(),
        kept: None,
        counts: m.counts.clone(),
    })
}

pub fn restore_replace(archive: &Path, data: &Path, confirmed: bool) -> Result<Restored> {
    if !confirmed {
        return Err(Error::new(
            "confirm_required",
            "replacing the current data needs an explicit confirmation",
        ));
    }
    std::fs::create_dir_all(data)?;
    let i = inspect(archive, data)?;
    if !i.ok {
        return Err(refuse(&i));
    }
    let m = i.manifest.as_ref().expect("manifest");
    let staging = temp_in(data, "restore")?;
    extract_all(archive, m, &staging.0)?;
    let mut kept = data.join(format!("replaced-{}", stamp(now_secs())));
    let mut n = 1;
    while kept.exists() {
        kept = data.join(format!("replaced-{}-{n}", stamp(now_secs())));
        n += 1;
    }
    std::fs::create_dir(&kept)?;
    let names = [DB_FILE, ATTACH_DIR];
    let mut moved = Vec::new();
    for n in names {
        let from = data.join(n);
        if from.exists() {
            if let Err(e) = std::fs::rename(&from, kept.join(n)) {
                for m in &moved {
                    let _ = std::fs::rename(kept.join(m), data.join(m));
                }
                return Err(Error::io(format!(
                    "cannot move the current data aside: {e}"
                )));
            }
            moved.push(n);
        }
    }
    for n in names {
        let from = staging.0.join(n);
        if from.exists() {
            std::fs::rename(&from, data.join(n)).map_err(|e| {
                Error::io(format!(
                    "cannot move the restored data into place: {e}; the previous data is in {}",
                    kept.display()
                ))
            })?;
        }
    }
    Ok(Restored {
        data: data.to_path_buf(),
        kept: Some(kept),
        counts: m.counts.clone(),
    })
}
