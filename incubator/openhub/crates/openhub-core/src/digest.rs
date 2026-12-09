use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, Result};

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub fn copy_verified<R: Read, W: Write>(
    mut src: R,
    mut dst: W,
    expected_size: u64,
    expected_sha256: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<()> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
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
