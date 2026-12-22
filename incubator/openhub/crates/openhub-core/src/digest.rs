use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, Result};

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub fn copy_verified<R: Read, W: Write>(
    src: R,
    dst: W,
    expected_size: u64,
    expected_sha256: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<()> {
    copy_verified_from(
        src,
        dst,
        Sha256::new(),
        0,
        expected_size,
        expected_sha256,
        cancel,
        progress,
    )
}

pub fn hash_prefix<R: Read>(mut src: R) -> Result<(Sha256, u64)> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            return Ok((hasher, total));
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn copy_verified_from<R: Read, W: Write>(
    mut src: R,
    mut dst: W,
    mut hasher: Sha256,
    start: u64,
    expected_size: u64,
    expected_sha256: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<()> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = start;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > expected_size {
            return Err(Error::Integrity(format!(
                "more than the expected {expected_size} bytes"
            )));
        }
        hasher.update(&buf[..n]);
        dst.write_all(&buf[..n])?;
        progress(total, expected_size);
    }
    dst.flush()?;
    if total != expected_size {
        return Err(Error::Integrity(format!(
            "size {total} bytes, expected {expected_size}"
        )));
    }
    let got = hex::encode(hasher.finalize());
    if got != expected_sha256 {
        return Err(Error::Integrity(format!(
            "sha256 {got}, expected {expected_sha256}"
        )));
    }
    Ok(())
}
