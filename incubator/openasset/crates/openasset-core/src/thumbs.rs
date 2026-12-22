use crate::db::Asset;
use crate::meta::{self, mesh};
use crate::{now_ms, raster, Error, Result};
use image::{DynamicImage, ImageDecoder, ImageReader};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const SIZE: u32 = 256;
const VERSION: &str = "v1";
const DECODE_LIMIT: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Thumb {
    pub png: Vec<u8>,
    pub error: Option<String>,
    pub cached: bool,
}

pub fn encode_png(img: &image::RgbaImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| Error::new("other", e.to_string()))?;
    Ok(out)
}

pub fn placeholder() -> Vec<u8> {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| encode_png(&raster::render_error(SIZE)).unwrap_or_default())
        .clone()
}

fn err_thumb(e: impl Into<String>, cached: bool) -> Thumb {
    Thumb {
        png: placeholder(),
        error: Some(e.into()),
        cached,
    }
}

fn decoder(bytes: &[u8]) -> std::result::Result<impl ImageDecoder + '_, String> {
    let r = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let dec = r.into_decoder().map_err(|e| e.to_string())?;
    if dec.total_bytes() > DECODE_LIMIT {
        return Err(format!(
            "image needs more than {} MiB when decoded",
            DECODE_LIMIT >> 20
        ));
    }
    Ok(dec)
}

pub(crate) fn decoded_size(bytes: &[u8]) -> std::result::Result<u64, String> {
    Ok(decoder(bytes)?.total_bytes())
}

pub(crate) fn decode_image(bytes: &[u8]) -> std::result::Result<DynamicImage, String> {
    let mut dec = decoder(bytes)?;
    let o = dec.orientation().map_err(|e| e.to_string())?;
    let mut img = DynamicImage::from_decoder(dec).map_err(|e| e.to_string())?;
    img.apply_orientation(o);
    Ok(img)
}

pub fn render(
    path: &Path,
    kind: &str,
    format: &str,
    size: u64,
) -> std::result::Result<image::RgbaImage, String> {
    let r = std::panic::catch_unwind(|| -> std::result::Result<image::RgbaImage, String> {
        match kind {
            "image" => {
                if size > 1024 * 1024 * 1024 {
                    return Err("image file is larger than 1 GiB".into());
                }
                let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                let img = decode_image(&bytes)?;
                if img.width() <= SIZE && img.height() <= SIZE {
                    return Ok(img.to_rgba8());
                }
                Ok(img.thumbnail(SIZE, SIZE).to_rgba8())
            }
            "audio" => {
                let src = meta::read_src(path, size).map_err(|e| e.to_string())?;
                let p = meta::audio::peaks(format, &src, SIZE as usize)?;
                Ok(raster::render_wave(&p, SIZE, SIZE / 2))
            }
            "model" => {
                if size > meta::IN_MEMORY_LIMIT {
                    return Err(format!(
                        "model is larger than {} MiB",
                        meta::IN_MEMORY_LIMIT >> 20
                    ));
                }
                let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                let tris = mesh::load_triangles(path, format, &bytes)?;
                Ok(raster::render_mesh(&tris, SIZE, format == "stl"))
            }
            _ => Err(format!("no preview for {kind}")),
        }
    });
    match r {
        Ok(x) => x,
        Err(p) => Err(format!(
            "preview renderer panicked: {}",
            p.downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_default()
        )),
    }
}

pub fn preview_png(path: &Path, max_pixels: u64) -> std::result::Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let img = decode_image(&bytes)?;
    let img = if img.width() as u64 * img.height() as u64 > max_pixels {
        let k = (max_pixels as f64 / (img.width() as f64 * img.height() as f64)).sqrt();
        img.thumbnail(
            (img.width() as f64 * k) as u32,
            (img.height() as f64 * k) as u32,
        )
    } else {
        img
    };
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn log(data: &Path, line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data.join("openasset.log"))
    {
        let _ = writeln!(f, "{} {line}", now_ms());
    }
}

pub struct Cache {
    pub dir: PathBuf,
    pub limit: u64,
    pub log_dir: PathBuf,
}

fn touch(c: &Connection, key: &str) -> Result<()> {
    c.execute(
        "UPDATE thumbs SET last_used = MAX(?2, (SELECT COALESCE(MAX(last_used), 0) + 1 FROM thumbs)) WHERE key=?1",
        params![key, now_ms()],
    )?;
    Ok(())
}

impl Cache {
    fn file_for(&self, key: &str) -> PathBuf {
        self.dir
            .join(&key[..2.min(key.len())])
            .join(format!("{key}.png"))
    }

    pub fn get(&self, c: &Connection, a: &Asset) -> Result<Thumb> {
        if a.status == "missing" {
            return Ok(err_thumb("file is missing", false));
        }
        if a.status == "unreadable" {
            return Ok(err_thumb(
                a.error
                    .clone()
                    .unwrap_or_else(|| "file is not readable".into()),
                false,
            ));
        }
        let Some(hash) = a.hash.as_ref() else {
            return Ok(err_thumb("file is not indexed yet", false));
        };
        let key = format!("{hash}-{VERSION}");
        let row: Option<(Option<String>, Option<String>)> = c
            .query_row("SELECT file, error FROM thumbs WHERE key=?1", [&key], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        if let Some((file, error)) = row {
            if let Some(e) = error {
                touch(c, &key)?;
                return Ok(err_thumb(e, true));
            }
            if let Some(f) = file {
                if let Ok(png) = std::fs::read(self.dir.join(&f)) {
                    touch(c, &key)?;
                    return Ok(Thumb {
                        png,
                        error: None,
                        cached: true,
                    });
                }
            }
            c.execute("DELETE FROM thumbs WHERE key=?1", [&key])?;
        }
        let rendered = render(Path::new(&a.path), &a.kind, &a.format, a.size as u64);
        match rendered.and_then(|img| encode_png(&img).map_err(|e| e.message)) {
            Ok(png) => {
                let file = self.file_for(&key);
                let rel = file
                    .strip_prefix(&self.dir)
                    .unwrap_or(&file)
                    .to_string_lossy()
                    .replace('\\', "/");
                if let Some(d) = file.parent() {
                    std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
                }
                let tmp = file.with_extension(format!("tmp{}", std::process::id()));
                std::fs::write(&tmp, &png).map_err(|e| Error::io(&tmp, &e))?;
                std::fs::rename(&tmp, &file).map_err(|e| Error::io(&file, &e))?;
                c.execute(
                    "INSERT OR REPLACE INTO thumbs(key, file, bytes, last_used, error) VALUES(?1, ?2, ?3, 0, NULL)",
                    params![key, rel, png.len() as i64],
                )?;
                touch(c, &key)?;
                self.evict(c, Some(&key))?;
                Ok(Thumb {
                    png,
                    error: None,
                    cached: false,
                })
            }
            Err(e) => {
                log(&self.log_dir, &format!("preview failed {}: {e}", a.path));
                c.execute(
                    "INSERT OR REPLACE INTO thumbs(key, file, bytes, last_used, error) VALUES(?1, NULL, 0, 0, ?2)",
                    params![key, e],
                )?;
                touch(c, &key)?;
                Ok(err_thumb(e, false))
            }
        }
    }

    pub fn evict(&self, c: &Connection, keep: Option<&str>) -> Result<u64> {
        let mut total: i64 =
            c.query_row("SELECT COALESCE(SUM(bytes), 0) FROM thumbs", [], |r| {
                r.get(0)
            })?;
        let mut removed = 0;
        while total as u64 > self.limit {
            let victims: Vec<(String, Option<String>, i64)> = {
                let mut st = c.prepare(
                    "SELECT key, file, bytes FROM thumbs WHERE bytes > 0 AND key != ?1 ORDER BY last_used ASC LIMIT 64",
                )?;
                let r = st
                    .query_map([keep.unwrap_or("")], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                r
            };
            if victims.is_empty() {
                break;
            }
            for (k, f, b) in victims {
                if total as u64 <= self.limit {
                    break;
                }
                if let Some(f) = f {
                    let _ = std::fs::remove_file(self.dir.join(f));
                }
                c.execute("DELETE FROM thumbs WHERE key=?1", [&k])?;
                total -= b;
                removed += 1;
            }
        }
        Ok(removed)
    }

    pub fn stats(&self, c: &Connection) -> Result<CacheStats> {
        Ok(c.query_row(
            "SELECT COALESCE(SUM(bytes),0), COUNT(file), COUNT(error) FROM thumbs",
            [],
            |r| {
                Ok(CacheStats {
                    bytes: r.get(0)?,
                    files: r.get(1)?,
                    errors: r.get(2)?,
                    limit: self.limit as i64,
                    dir: self.dir.display().to_string(),
                })
            },
        )?)
    }

    pub fn clear(&self, c: &Connection) -> Result<()> {
        let files: Vec<String> = {
            let mut st = c.prepare("SELECT file FROM thumbs WHERE file IS NOT NULL")?;
            let r = st
                .query_map([], |r| r.get(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            r
        };
        for f in files {
            let _ = std::fs::remove_file(self.dir.join(f));
        }
        c.execute("DELETE FROM thumbs", [])?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CacheStats {
    pub bytes: i64,
    pub files: i64,
    pub errors: i64,
    pub limit: i64,
    pub dir: String,
}
