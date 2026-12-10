pub mod obj;
pub mod ply;
pub mod stl;
pub mod threemf;

use crate::error::{Error, Result};
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Stl,
    Obj,
    Ply,
    #[serde(rename = "3mf")]
    ThreeMf,
}

impl Format {
    pub fn from_path(p: &Path) -> Option<Format> {
        let e = p.extension()?.to_str()?.to_ascii_lowercase();
        Format::parse(&e)
    }
    pub fn parse(s: &str) -> Option<Format> {
        match s.to_ascii_lowercase().as_str() {
            "stl" => Some(Format::Stl),
            "obj" => Some(Format::Obj),
            "ply" => Some(Format::Ply),
            "3mf" => Some(Format::ThreeMf),
            _ => None,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Format::Stl => "stl",
            Format::Obj => "obj",
            Format::Ply => "ply",
            Format::ThreeMf => "3mf",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_file_bytes: u64,
    pub max_triangles: usize,
    pub max_vertices: usize,
    pub max_zip_entry_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_file_bytes: 2 << 30,
            max_triangles: 50_000_000,
            max_vertices: 50_000_000,
            max_zip_entry_bytes: 4 << 30,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Warning {
    pub code: String,
    pub count: usize,
}

#[derive(Default)]
pub struct Warnings(pub Vec<Warning>);

impl Warnings {
    pub fn add(&mut self, code: &str, n: usize) {
        if n == 0 {
            return;
        }
        match self.0.iter_mut().find(|w| w.code == code) {
            Some(w) => w.count += n,
            None => self.0.push(Warning {
                code: code.into(),
                count: n,
            }),
        }
    }
}

pub struct Imported {
    pub name: String,
    pub mesh: Mesh,
    pub unit: Option<String>,
    pub warnings: Vec<Warning>,
}

pub fn import_bytes(
    bytes: &[u8],
    format: Format,
    name: &str,
    lim: &Limits,
) -> Result<Vec<Imported>> {
    if bytes.len() as u64 > lim.max_file_bytes {
        return Err(
            Error::new("too_large", "File is larger than the import limit")
                .with("limit", lim.max_file_bytes),
        );
    }
    let out = match format {
        Format::Stl => {
            let (m, w) = stl::read(bytes, lim)?;
            vec![Imported {
                name: name.into(),
                mesh: m,
                unit: None,
                warnings: w,
            }]
        }
        Format::Obj => {
            let (m, w) = obj::read(bytes, lim)?;
            vec![Imported {
                name: name.into(),
                mesh: m,
                unit: None,
                warnings: w,
            }]
        }
        Format::Ply => {
            let (m, w) = ply::read(bytes, lim)?;
            vec![Imported {
                name: name.into(),
                mesh: m,
                unit: None,
                warnings: w,
            }]
        }
        Format::ThreeMf => threemf::read(bytes, name, lim)?,
    };
    for i in &out {
        i.mesh.validate()?;
        if i.mesh.nf() > lim.max_triangles {
            return Err(Error::new("too_many_triangles", "Too many triangles")
                .with("limit", lim.max_triangles));
        }
    }
    Ok(out)
}

pub fn import_file(path: &Path, lim: &Limits) -> Result<(Format, Vec<Imported>)> {
    let format = Format::from_path(path).ok_or_else(|| {
        Error::new(
            "unknown_format",
            "Unknown file extension (supported: STL, OBJ, PLY, 3MF)",
        )
    })?;
    let meta = std::fs::metadata(path)
        .map_err(|e| Error::new("io", e.to_string()).with("path", path.display().to_string()))?;
    if meta.len() > lim.max_file_bytes {
        return Err(
            Error::new("too_large", "File is larger than the import limit")
                .with("limit", lim.max_file_bytes),
        );
    }
    let bytes = std::fs::read(path)
        .map_err(|e| Error::new("io", e.to_string()).with("path", path.display().to_string()))?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("mesh")
        .to_string();
    Ok((format, import_bytes(&bytes, format, &name, lim)?))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportOpts {
    pub ascii: bool,
    pub unit: Option<String>,
}

pub fn export_bytes(
    objects: &[(&str, &Mesh, f64)],
    format: Format,
    o: &ExportOpts,
) -> Result<Vec<u8>> {
    if objects.is_empty() {
        return Err(Error::new("nothing_to_export", "No objects to export"));
    }
    let merged = || {
        let mut m = Mesh::default();
        m.parts.clear();
        for (name, x, scale) in objects {
            let mut y = (*x).clone();
            if (*scale - 1.0).abs() > 0.0 {
                y.transform(&crate::geom::scaling([*scale; 3]));
            }
            if objects.len() > 1 {
                for p in y.parts.iter_mut() {
                    if p.name.is_empty() {
                        p.name = name.to_string();
                    }
                }
            }
            m.append(&y);
        }
        if m.parts.is_empty() {
            m.parts.push(Default::default());
        }
        m
    };
    Ok(match format {
        Format::Stl => {
            let m = merged();
            if o.ascii {
                stl::write_ascii(&m, objects[0].0)
            } else {
                stl::write_binary(&m)
            }
        }
        Format::Obj => obj::write(&merged()),
        Format::Ply => ply::write(&merged(), o.ascii),
        Format::ThreeMf => threemf::write(objects, o.unit.as_deref().unwrap_or("millimeter"))?,
    })
}

pub fn unit_mm(unit: &str) -> Option<f64> {
    Some(match unit {
        "micron" => 0.001,
        "millimeter" => 1.0,
        "centimeter" => 10.0,
        "meter" => 1000.0,
        "inch" => 25.4,
        "foot" => 304.8,
        _ => return None,
    })
}

pub const UNITS: [&str; 6] = [
    "micron",
    "millimeter",
    "centimeter",
    "meter",
    "inch",
    "foot",
];
