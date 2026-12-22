use crate::carve::{Report, Status};
use crate::output::write_new;
use crate::{Error, Kind, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const JSON: &str = "manifest.json";
pub const CSV: &str = "manifest.csv";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub offset: u64,
    pub length: u64,
    #[serde(rename = "type")]
    pub kind: Kind,
}

// what the user chose before the recovery
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub by_type: bool,
    pub files: usize,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<u64>,
}

pub fn csv(r: &Report) -> String {
    let mut s = String::from("offset,offset_hex,length,type,status,end,sha256,file,integrity\n");
    for f in &r.files {
        s.push_str(&format!(
            "{},0x{:x},{},{},{},{},{},{},{}\n",
            f.offset,
            f.offset,
            f.length,
            f.kind.id(),
            match f.status {
                Status::Complete => "complete",
                Status::Truncated => "truncated",
            },
            f.end.id(),
            f.sha256,
            f.file,
            f.integrity.map(|i| i.id()).unwrap_or("")
        ));
    }
    s
}

pub fn write(dir: &Path, r: &Report) -> Result<()> {
    let json = serde_json::to_vec_pretty(r).map_err(|e| Error::Io(e.to_string()))?;
    write_new(dir, JSON, &json)?;
    write_new(dir, CSV, csv(r).as_bytes())?;
    Ok(())
}

pub fn read(dir: &Path) -> Result<Report> {
    let p = dir.join(JSON);
    let b =
        std::fs::read(&p).map_err(|e| Error::Io(format!("cannot read {}: {e}", p.display())))?;
    serde_json::from_slice(&b).map_err(|e| Error::Io(format!("{}: {e}", p.display())))
}
