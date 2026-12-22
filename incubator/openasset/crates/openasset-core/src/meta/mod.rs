pub mod audio;
pub mod image;
pub mod mesh;

use serde::Serialize;
use serde_json::{Map, Value};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const IN_MEMORY_LIMIT: u64 = 256 * 1024 * 1024;

pub const FORMATS: &[(&str, &str, &str)] = &[
    ("png", "image", "png"),
    ("jpg", "image", "jpeg"),
    ("jpeg", "image", "jpeg"),
    ("webp", "image", "webp"),
    ("tif", "image", "tiff"),
    ("tiff", "image", "tiff"),
    ("wav", "audio", "wav"),
    ("mp3", "audio", "mp3"),
    ("flac", "audio", "flac"),
    ("obj", "model", "obj"),
    ("stl", "model", "stl"),
    ("gltf", "model", "gltf"),
    ("glb", "model", "glb"),
];

pub fn format_of(path: &Path) -> Option<(&'static str, &'static str)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    FORMATS
        .iter()
        .find(|(e, _, _)| *e == ext)
        .map(|(_, k, f)| (*k, *f))
}

#[derive(Clone)]
pub struct Shared(pub Arc<Vec<u8>>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Clone)]
pub enum Src {
    Mem(Arc<Vec<u8>>),
    File(PathBuf),
}

impl Src {
    pub fn cursor(&self) -> Option<Cursor<Shared>> {
        match self {
            Src::Mem(b) => Some(Cursor::new(Shared(b.clone()))),
            Src::File(_) => None,
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Extracted {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<i64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub vertices: Option<u64>,
    pub triangles: Option<u64>,
    pub meta: Map<String, Value>,
    pub fields: Vec<String>,
}

pub fn extract(path: &Path, format: &str, src: &Src) -> Result<Extracted, String> {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match format {
        "png" | "jpeg" | "webp" | "tiff" => image::extract(format, src),
        "wav" | "mp3" | "flac" => audio::extract(format, src),
        "obj" | "stl" | "gltf" | "glb" => match src {
            Src::Mem(b) => mesh::extract(path, format, b),
            Src::File(_) => Err(format!(
                "file is larger than {} MiB; mesh metadata is not read",
                IN_MEMORY_LIMIT >> 20
            )),
        },
        _ => Err(format!("unsupported format {format}")),
    }));
    match r {
        Ok(x) => x,
        Err(p) => Err(format!(
            "parser panicked: {}",
            p.downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_default()
        )),
    }
}

pub fn read_src(path: &Path, size: u64) -> std::io::Result<Src> {
    if size <= IN_MEMORY_LIMIT {
        Ok(Src::Mem(Arc::new(std::fs::read(path)?)))
    } else {
        std::fs::File::open(path)?;
        Ok(Src::File(path.to_path_buf()))
    }
}

pub const TEXTURE_SUFFIXES: &[&str] = &[
    "albedo",
    "basecolor",
    "base_color",
    "diffuse",
    "diff",
    "normal",
    "nrm",
    "norm",
    "roughness",
    "rough",
    "metallic",
    "metalness",
    "ao",
    "occlusion",
    "height",
    "disp",
    "displacement",
    "bump",
    "spec",
    "specular",
    "gloss",
    "emissive",
    "emission",
    "orm",
    "arm",
    "mask",
    "opacity",
];

pub const TEXTURE_FOLDERS: &[&str] = &["texture", "textures", "tex", "materials", "maps"];

pub fn texture_rule(rel: &str, folders: &[String], suffixes: &[String]) -> bool {
    let rel = rel.replace('\\', "/").to_lowercase();
    let mut parts: Vec<&str> = rel.split('/').collect();
    let file = parts.pop().unwrap_or("");
    if parts
        .iter()
        .any(|p| folders.iter().any(|f| f.eq_ignore_ascii_case(p)))
    {
        return true;
    }
    let stem = file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file);
    stem.rsplit(['_', '-', '.', ' '])
        .next()
        .filter(|last| *last != stem)
        .is_some_and(|last| suffixes.iter().any(|s| s.eq_ignore_ascii_case(last)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn formats_by_extension() {
        assert_eq!(format_of(Path::new("a/B.JPG")), Some(("image", "jpeg")));
        assert_eq!(format_of(Path::new("x.glb")), Some(("model", "glb")));
        assert_eq!(format_of(Path::new("x.txt")), None);
        assert_eq!(format_of(Path::new("noext")), None);
    }

    #[test]
    fn texture_rules() {
        let f = s(TEXTURE_FOLDERS);
        let x = s(TEXTURE_SUFFIXES);
        assert!(texture_rule("props/Textures/wood.png", &f, &x));
        assert!(texture_rule("brick_Normal.png", &f, &x));
        assert!(texture_rule("a/rock-albedo.tif", &f, &x));
        assert!(!texture_rule("photos/holiday.jpg", &f, &x));
        assert!(!texture_rule("normal.png", &f, &x));
        assert!(!texture_rule("textures.png", &f, &x));
    }
}
