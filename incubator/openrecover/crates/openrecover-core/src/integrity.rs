use crate::formats::{self, Kind, LOOKAHEAD, SIGNATURES};
use crate::fs::{Entry, Layout, Note, Overwrite};
use crate::source::{read_full_at, Reader};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Integrity {
    Verified,
    StructureValid,
    Unverified,
    Partial,
    FragmentedUnknown,
}

impl Integrity {
    pub fn id(self) -> &'static str {
        match self {
            Integrity::Verified => "verified",
            Integrity::StructureValid => "structure_valid",
            Integrity::Unverified => "unverified",
            Integrity::Partial => "partial",
            Integrity::FragmentedUnknown => "fragmented_unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatCheck {
    pub kind: Kind,
    pub complete: bool,
    pub length: u64,
}

pub fn has_checksum(k: Kind) -> bool {
    k == Kind::Png
}

pub fn carved(kind: Kind, complete: bool) -> Integrity {
    match (complete, has_checksum(kind)) {
        (true, true) => Integrity::Verified,
        (true, false) => Integrity::StructureValid,
        _ => Integrity::Partial,
    }
}

pub fn check_file(path: &Path, cancel: &AtomicBool) -> Result<Option<FormatCheck>> {
    let f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut head = vec![0u8; LOOKAHEAD];
    let n = read_full_at(&f, &mut head, 0)?;
    head.truncate(n);
    let Some(kind) = SIGNATURES
        .iter()
        .find(|(k, sig)| head.starts_with(sig) && formats::plausible(*k, &head))
        .map(|(k, _)| *k)
    else {
        return Ok(None);
    };
    let mut r = Reader::new(&f, len, cancel);
    Ok(Some(match formats::carve(kind, &mut r, 0, len)? {
        Some(found) => FormatCheck {
            kind,
            complete: found.complete,
            length: found.len,
        },
        None => FormatCheck {
            kind,
            complete: false,
            length: 0,
        },
    }))
}

pub fn fs_file(e: &Entry, check: Option<&FormatCheck>) -> Integrity {
    if let Some(c) = check {
        if c.complete && c.length == e.size && has_checksum(c.kind) {
            return Integrity::Verified;
        }
        if !c.complete {
            return Integrity::Partial;
        }
    }
    if e.overwritten != Overwrite::None {
        return Integrity::Partial;
    }
    let assumed = (e.layout == Layout::ContiguousAssumed && e.clusters > 1)
        || e.layout == Layout::ChainLost
        || e.notes.contains(&Note::RunsIncomplete)
        || e.notes.contains(&Note::ChecksumMismatch);
    if assumed {
        return Integrity::FragmentedUnknown;
    }
    match check {
        Some(c) if c.complete => Integrity::StructureValid,
        _ => Integrity::Unverified,
    }
}
