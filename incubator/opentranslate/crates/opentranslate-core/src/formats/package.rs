use crate::xml::{self, Kind};
use crate::{Error, Result};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

const MAX_PART: u64 = 64 * 1024 * 1024;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;
const BOM: char = '\u{feff}';

pub struct Package<'a> {
    pub format: &'static str,
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    left: u64,
}

pub struct Rel {
    pub id: String,
    pub kind: String,
    pub target: String,
}

fn too_large(max: u64) -> Error {
    Error::new("too_large", "the content of the file is too large").with("max", max / 1024 / 1024)
}

fn encrypted(format: &str) -> Error {
    Error::new("encrypted", "the file is password-protected").with("format", format)
}

impl<'a> Package<'a> {
    pub fn open(bytes: &'a [u8], format: &'static str) -> Result<Package<'a>> {
        if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            return Err(encrypted(format));
        }
        let zip = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| Error::bad_file(format, format!("not a valid ZIP file: {e}")))?;
        if zip.len() > MAX_ENTRIES {
            return Err(Error::bad_file(format, "too many files in the ZIP archive"));
        }
        Ok(Package {
            format,
            zip,
            left: MAX_TOTAL,
        })
    }

    pub fn text(&mut self, name: &str) -> Result<Option<String>> {
        if self.zip.index_for_name(name).is_none() {
            return Ok(None);
        }
        let format = self.format;
        let mut f = self.zip.by_name(name).map_err(|e| match e {
            zip::result::ZipError::UnsupportedArchive(zip::result::ZipError::PASSWORD_REQUIRED) => {
                encrypted(format)
            }
            e => Error::bad_file(format, format!("{name}: {e}")),
        })?;
        let max = MAX_PART.min(self.left);
        if f.size() > max {
            return Err(too_large(max));
        }
        let mut buf = Vec::new();
        f.by_ref()
            .take(max + 1)
            .read_to_end(&mut buf)
            .map_err(|e| Error::bad_file(format, format!("{name}: {e}")))?;
        if buf.len() as u64 > max {
            return Err(too_large(max));
        }
        self.left -= buf.len() as u64;
        String::from_utf8(buf)
            .map(Some)
            .map_err(|_| Error::bad_file(format, format!("{name} is not valid UTF-8")))
    }

    pub fn need(&mut self, name: &str) -> Result<String> {
        self.text(name)?
            .ok_or_else(|| Error::bad_file(self.format, format!("{name} is missing")))
    }

    pub fn rels(&mut self, part: &str) -> Result<Vec<Rel>> {
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let name = if dir.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{dir}/_rels/{file}.rels")
        };
        let Some(s) = self.text(&name)? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        xml::walk(self.format, s.trim_start_matches(BOM), &mut |e| {
            if matches!(e.kind, Kind::Start | Kind::Empty)
                && e.local == "Relationship"
                && e.attr("TargetMode").as_deref() != Some("External")
            {
                let get = |n| e.attr(n).unwrap_or_default();
                out.push(Rel {
                    id: get("Id"),
                    kind: get("Type").rsplit('/').next().unwrap_or("").to_string(),
                    target: resolve(dir, &get("Target")),
                });
            }
            Ok(())
        })?;
        Ok(out)
    }

    pub fn main_part(&mut self) -> Result<String> {
        self.rels("")?
            .into_iter()
            .find(|r| r.kind == "officeDocument")
            .map(|r| r.target)
            .ok_or_else(|| Error::bad_file(self.format, "the main part is missing"))
    }
}

fn resolve(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        dir.split('/').filter(|p| !p.is_empty()).collect()
    };
    for p in target.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

pub fn split_bom(s: &str) -> (&str, &str) {
    match s.strip_prefix(BOM) {
        Some(r) => (&s[..BOM.len_utf8()], r),
        None => ("", s),
    }
}

pub fn repack(bytes: &[u8], format: &str, changed: &BTreeMap<String, String>) -> Result<Vec<u8>> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| Error::bad_file(format, format!("not a valid ZIP file: {e}")))?;
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let zerr = |e: zip::result::ZipError| {
        Error::new("io", format!("{format} write: {e}")).with("detail", e.to_string())
    };
    for i in 0..z.len() {
        let f = z
            .by_index_raw(i)
            .map_err(|e| Error::bad_file(format, e.to_string()))?;
        let name = f
            .name()
            .map_err(|e| Error::bad_file(format, e.to_string()))?
            .into_owned();
        if let Some(body) = changed.get(&name) {
            drop(f);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            w.start_file(name.as_str(), opts).map_err(zerr)?;
            w.write_all(body.as_bytes())
                .map_err(|e| Error::new("io", e.to_string()))?;
        } else {
            w.raw_copy_file(f).map_err(zerr)?;
        }
    }
    Ok(w.finish().map_err(zerr)?.into_inner())
}
