use crate::{err, now};
use base64::Engine;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
pub const DIR: &str = "attachments";

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn valid_hash(h: &str) -> bool {
    h.len() == 64
        && h.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn sniff(b: &[u8]) -> Option<(&'static str, &'static str)> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("image/png", "png"))
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("image/jpeg", "jpg"))
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some(("image/gif", "gif"))
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        None
    }
}

fn ext_of(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        _ => "webp",
    }
}

pub fn file_path(data: &Path, sha: &str, mime: &str) -> PathBuf {
    data.join(DIR)
        .join(&sha[..2])
        .join(format!("{sha}.{}", ext_of(mime)))
}

pub fn decode(b64: &str, limit: usize, what: &str) -> Result<Vec<u8>, String> {
    let b64 = b64.trim();
    let b64 = b64.split_once(";base64,").map(|(_, d)| d).unwrap_or(b64);
    if b64.len() > limit / 3 * 4 + 8 {
        return Err(format!(
            "the {what} is larger than {} MB",
            limit / 1024 / 1024
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("the {what} data is not valid base64: {e}"))?;
    if bytes.len() > limit {
        return Err(format!(
            "the {what} is larger than {} MB",
            limit / 1024 / 1024
        ));
    }
    if bytes.is_empty() {
        return Err(format!("the {what} is empty"));
    }
    Ok(bytes)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("invalid attachment path")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    ));
    {
        let mut f = std::fs::File::create(&tmp)
            .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        f.write_all(bytes).map_err(err)?;
        f.sync_all().map_err(err)?;
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

pub fn add(c: &Connection, data: &Path, name: &str, b64: &str) -> Result<Value, String> {
    let bytes = decode(b64, MAX_IMAGE_BYTES, "image")?;
    let (mime, _) = sniff(&bytes).ok_or("unsupported image format (use PNG, JPEG, GIF or WebP)")?;
    let sha = sha256_hex(&bytes);
    let path = file_path(data, &sha, mime);
    let intact = std::fs::read(&path)
        .map(|b| sha256_hex(&b) == sha)
        .unwrap_or(false);
    if !intact {
        write_atomic(&path, &bytes)?;
    }
    let name: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    c.execute(
        "INSERT OR IGNORE INTO attachments(sha256, mime, size, name, created) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![sha, mime, bytes.len() as i64, name, now()],
    )
    .map_err(err)?;
    Ok(json!({ "sha256": sha, "mime": mime, "size": bytes.len(), "name": name }))
}

pub fn get(c: &Connection, data: &Path, sha: &str) -> Result<Value, String> {
    if !valid_hash(sha) {
        return Err("invalid image hash".into());
    }
    let row: Option<(String, i64, String)> = c
        .query_row(
            "SELECT mime, size, name FROM attachments WHERE sha256 = ?1",
            [sha],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(err)?;
    let (mime, size, name) =
        row.ok_or_else(|| format!("image {sha} is not in the attachment store"))?;
    let path = file_path(data, sha, &mime);
    let bytes = std::fs::read(&path)
        .map_err(|e| format!("image file {} is missing: {e}", path.display()))?;
    if sha256_hex(&bytes) != sha {
        return Err(format!(
            "image file {} is damaged (hash mismatch)",
            path.display()
        ));
    }
    Ok(json!({
        "sha256": sha,
        "mime": mime,
        "size": size,
        "name": name,
        "data_url": format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_formats() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\nrest").unwrap().0, "image/png");
        assert!(sniff(b"<svg xmlns=").is_none());
        assert!(valid_hash(&sha256_hex(b"x")));
        assert!(!valid_hash("../../etc/passwd"));
    }
}
