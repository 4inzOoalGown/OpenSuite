use crate::catalog::{self, NewFile};
use crate::decode;
use crate::edit::{Edit, OutSpace};
use crate::export::jpeg_bytes;
use crate::meta;
use crate::pipeline::render_fit;
use crate::xmp::{self, Sidecar};
use crate::{Error, Result};
use rayon::prelude::*;
use rusqlite::Connection;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const THUMB: usize = 400;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Failed {
    pub path: String,
    pub code: String,
    pub message: String,
    pub params: serde_json::Map<String, serde_json::Value>,
}

impl Failed {
    pub fn new(path: &Path, e: Error) -> Failed {
        Failed {
            path: path.display().to_string(),
            code: e.code.to_string(),
            message: e.message,
            params: e.params,
        }
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Report {
    pub folder_id: i64,
    pub found: usize,
    pub added: Vec<i64>,
    pub known: usize,
    pub unsupported: usize,
    pub failed: Vec<Failed>,
    pub sidecars: usize,
    pub sidecar_issues: Vec<Failed>,
    pub cancelled: bool,
}

pub fn scan(dir: &Path, recursive: bool) -> Result<(Vec<PathBuf>, usize)> {
    let mut out = Vec::new();
    let mut unsupported = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let rd = match std::fs::read_dir(&d) {
            Ok(r) => r,
            Err(e) if d == dir => return Err(Error::io(&d, &e)),
            Err(_) => continue,
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if recursive {
                    stack.push(p);
                }
            } else if ft.is_file() {
                if decode::supported(&p) {
                    out.push(p);
                } else if decode::ext(&p) != "xmp" {
                    unsupported += 1;
                }
            }
        }
    }
    out.sort();
    Ok((out, unsupported))
}

pub fn thumbs_dir(data: &Path) -> PathBuf {
    data.join("thumbs")
}

pub fn thumb_path(data: &Path, photo: i64) -> PathBuf {
    thumbs_dir(data).join(format!("{photo}.jpg"))
}

struct Prepared {
    path: PathBuf,
    size: i64,
    mtime: i64,
    w: usize,
    h: usize,
    raw: bool,
    bits: u8,
    exif: Option<meta::Exif>,
    thumb: Vec<u8>,
    sidecar: Option<(PathBuf, Result<Sidecar>)>,
}

fn prepare(path: &Path, read_xmp: bool) -> Result<Prepared> {
    let md = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let d = decode::decode(path)?;
    let full = (d.img.w, d.img.h);
    let small = d.img.fit_down(THUMB * 2);
    let t = render_fit(&small, full, &Edit::default(), THUMB);
    Ok(Prepared {
        path: path.to_path_buf(),
        size: md.len() as i64,
        mtime,
        w: full.0,
        h: full.1,
        raw: d.raw,
        bits: d.bits,
        exif: meta::read(path),
        thumb: jpeg_bytes(&t, OutSpace::Srgb, 82),
        sidecar: read_xmp
            .then(|| xmp::find(path))
            .flatten()
            .map(|s| (s.clone(), xmp::read(&s))),
    })
}

pub fn import_folder(
    c: &mut Connection,
    data: &Path,
    dir: &Path,
    recursive: bool,
    read_xmp: bool,
    progress: &dyn Fn(usize, usize, &str),
    cancel: &AtomicBool,
) -> Result<Report> {
    if !dir.is_absolute() {
        return Err(Error::new(
            "not_absolute",
            format!("{} is not an absolute path", dir.display()),
        )
        .with("path", dir.display().to_string()));
    }
    if !dir.is_dir() {
        return Err(
            Error::new("not_a_folder", format!("{} is not a folder", dir.display()))
                .with("path", dir.display().to_string()),
        );
    }
    let (files, unsupported) = scan(dir, recursive)?;
    let folder_id = catalog::folder_id(c, &dir.display().to_string(), recursive)?;
    let mut rep = Report {
        folder_id,
        found: files.len(),
        unsupported,
        ..Report::default()
    };
    let todo: Vec<PathBuf> = files
        .into_iter()
        .filter(|p| !catalog::file_known(c, &p.display().to_string()).unwrap_or(false))
        .collect();
    rep.known = rep.found - todo.len();
    std::fs::create_dir_all(thumbs_dir(data)).map_err(|e| Error::io(&thumbs_dir(data), &e))?;
    let total = todo.len();
    let mut done = 0;
    progress(0, total, "");
    for chunk in todo.chunks(8) {
        if cancel.load(Ordering::Relaxed) {
            rep.cancelled = true;
            break;
        }
        let prepared: Vec<(PathBuf, Result<Prepared>)> = chunk
            .par_iter()
            .map(|p| (p.clone(), prepare(p, read_xmp)))
            .collect();
        for (p, r) in prepared {
            done += 1;
            match r {
                Ok(pr) => {
                    let path = pr.path.display().to_string();
                    let name = pr
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let ext = decode::ext(&pr.path);
                    let tx = c.transaction()?;
                    let id = catalog::insert_file(
                        &tx,
                        &NewFile {
                            folder_id,
                            path: &path,
                            name: &name,
                            ext: &ext,
                            size: pr.size,
                            mtime: pr.mtime,
                            width: pr.w as i64,
                            height: pr.h as i64,
                            raw: pr.raw,
                            bits: pr.bits as i64,
                            exif: pr.exif.as_ref(),
                        },
                    )?;
                    match pr.sidecar {
                        Some((_, Ok(s))) => {
                            catalog::apply_sidecar(&tx, id, &s)?;
                            rep.sidecars += 1;
                            rep.sidecar_issues.extend(s.issues());
                        }
                        Some((s, Err(e))) => rep.sidecar_issues.push(Failed::new(&s, e)),
                        None => {}
                    }
                    tx.commit()?;
                    crate::write_atomic(&thumb_path(data, id), &pr.thumb)?;
                    rep.added.push(id);
                }
                Err(e) => rep.failed.push(Failed::new(&p, e)),
            }
            progress(done, total, &p.display().to_string());
        }
    }
    Ok(rep)
}
