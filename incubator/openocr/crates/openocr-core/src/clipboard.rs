use crate::pages::{self, Kind};
use crate::store::DocRow;
use crate::{export, Error, Result};
use base64::Engine as _;
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const MAX_BYTES: usize = 64 * 1024 * 1024;
const PREFIX_EN: &str = "Clipboard";
const PREFIX_DE: &str = "Zwischenablage";
const EXTENSIONS: [&str; 3] = ["png", "jpg", "tif"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

pub fn decode(image: &str) -> Result<(Kind, Vec<u8>)> {
    let too_large = || {
        let max = MAX_BYTES >> 20;
        Error::new("too_large", format!("the picture is larger than {max} MiB")).with("max", max)
    };
    if image.len() > MAX_BYTES.div_ceil(3) * 4 {
        return Err(too_large());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(image)
        .map_err(|e| Error::invalid("image", format!("image: {e}")))?;
    if bytes.len() > MAX_BYTES {
        return Err(too_large());
    }
    let kind = pages::sniff(&bytes)
        .filter(|k| *k != Kind::Pdf)
        .ok_or_else(|| {
            Error::new(
                "clipboard_format",
                "the clipboard picture is not a PNG, JPEG or TIFF image",
            )
        })?;
    pages::load(kind, &bytes, 0)?;
    Ok((kind, bytes))
}

pub fn base_name(lang: &str, t: LocalTime) -> Result<String> {
    if !(1970..=9999).contains(&t.year)
        || !(1..=12).contains(&t.month)
        || !(1..=31).contains(&t.day)
        || t.hour > 23
        || t.minute > 59
    {
        return Err(Error::invalid("time", "time is not a valid date and time"));
    }
    let prefix = if lang == "de" { PREFIX_DE } else { PREFIX_EN };
    Ok(format!(
        "{prefix} {:02}.{:02}.{:04} {:02}.{:02}",
        t.day, t.month, t.year, t.hour, t.minute
    ))
}

fn is_own_name(name: &str) -> bool {
    let Some((base, ext)) = name.rsplit_once('.') else {
        return false;
    };
    let Some(rest) = base
        .strip_prefix(PREFIX_EN)
        .or_else(|| base.strip_prefix(PREFIX_DE))
    else {
        return false;
    };
    if !EXTENSIONS.contains(&ext) || !rest.is_ascii() || rest.len() < 17 {
        return false;
    }
    let (stamp, number) = rest.split_at(17);
    let stamp_ok = stamp
        .bytes()
        .zip(b" 00.00.0000 00.00".iter())
        .all(|(c, p)| {
            if *p == b'0' {
                c.is_ascii_digit()
            } else {
                c == *p
            }
        });
    let number_ok = number.is_empty()
        || number
            .strip_prefix(" (")
            .and_then(|n| n.strip_suffix(')'))
            .is_some_and(|n| (1..=3).contains(&n.len()) && n.bytes().all(|c| c.is_ascii_digit()));
    stamp_ok && number_ok
}

fn folder(data: &Path) -> Result<PathBuf> {
    Ok(std::path::absolute(data)
        .map_err(|e| Error::io(data, &e))?
        .join("clipboard"))
}

fn is_real_dir(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir())
}

pub fn store(data: &Path, base: &str, kind: Kind, bytes: &[u8]) -> Result<PathBuf> {
    let dir = folder(data)?;
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, &e))?;
    if !is_real_dir(&dir) {
        return Err(
            Error::new("not_a_folder", format!("not a folder: {}", dir.display()))
                .with("path", dir.display().to_string()),
        );
    }
    let ext = match kind {
        Kind::Jpeg => "jpg",
        Kind::Tiff => "tif",
        _ => "png",
    };
    export::write_new(&dir, base, ext, bytes)
}

pub fn mtime_ms(meta: &std::fs::Metadata) -> Option<i64> {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
}

fn is_own_file(data: &Path, doc: &DocRow) -> bool {
    let path = Path::new(&doc.path);
    let Ok(dir) = folder(data) else {
        return false;
    };
    let same_dir = match (path.parent().map(std::fs::canonicalize), dir.canonicalize()) {
        (Some(Ok(a)), Ok(b)) => a == b,
        _ => false,
    };
    let name_ok = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(is_own_name);
    doc.clipboard
        && path.is_absolute()
        && is_real_dir(&dir)
        && same_dir
        && name_ok
        && std::fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_file() && m.len() as i64 == doc.size && mtime_ms(&m) == doc.mtime)
}

pub fn remove(data: &Path, doc: &DocRow, shared: bool) -> &'static str {
    if std::fs::symlink_metadata(&doc.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        "missing"
    } else if !shared && is_own_file(data, doc) && std::fs::remove_file(&doc.path).is_ok() {
        "removed"
    } else {
        "kept"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: LocalTime = LocalTime {
        year: 2026,
        month: 12,
        day: 22,
        hour: 14,
        minute: 5,
    };

    #[test]
    fn names_carry_the_local_time() {
        assert_eq!(base_name("en", T).unwrap(), "Clipboard 22.12.2026 14.05");
        assert_eq!(
            base_name("de", T).unwrap(),
            "Zwischenablage 22.12.2026 14.05"
        );
        for bad in [
            LocalTime { month: 13, ..T },
            LocalTime { day: 0, ..T },
            LocalTime { hour: 24, ..T },
            LocalTime { minute: 60, ..T },
            LocalTime { year: 0, ..T },
        ] {
            assert_eq!(base_name("en", bad).unwrap_err().code, "invalid");
        }
    }

    #[test]
    fn only_names_written_by_the_app_are_recognised() {
        for ok in [
            "Clipboard 22.12.2026 14.05.png",
            "Clipboard 22.12.2026 14.05 (2).jpg",
            "Zwischenablage 01.01.2027 00.00 (999).tif",
        ] {
            assert!(is_own_name(ok), "{ok}");
        }
        for bad in [
            "",
            "Clipboard",
            "Clipboard.png",
            "Clipboard 22.12.2026 14.05",
            "Clipboard 22.12.2026 14.05.pdf",
            "Clipboard 22.12.2026 14.05.PNG",
            "Clipboard 22.12.2026 14.05 copy.png",
            "Clipboard 22.12.2026 14.05 (2.png",
            "Clipboard 22.12.2026 14.05 ().png",
            "Clipboard 22.12.2026 14.05 (1234).png",
            "Clipboard 2.12.2026 14.05.png",
            "Clipboard ä2.12.2026 14.0.png",
            "clipboard 22.12.2026 14.05.png",
            "My Clipboard 22.12.2026 14.05.png",
            "../Clipboard 22.12.2026 14.05.png",
        ] {
            assert!(!is_own_name(bad), "{bad}");
        }
    }
}
