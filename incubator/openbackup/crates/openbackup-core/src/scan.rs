use crate::repo::{parse_id, Repo};
use crate::snapshot::{valid_rel, Kind};
use crate::{Error, Result};
use serde::de::{DeserializeSeed, Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

pub const MAX_PATH: usize = 32 << 10;

#[derive(Deserialize)]
struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

#[derive(Deserialize)]
struct Raw<'a> {
    #[serde(borrow)]
    path: Cow<'a, str>,
    #[serde(rename = "type")]
    kind: Kind,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    mtime_ns: i64,
    #[serde(default)]
    mode: Option<u32>,
    #[serde(borrow, default)]
    target: Option<Text<'a>>,
    #[serde(borrow, default)]
    blake3: Option<Text<'a>>,
    #[serde(default)]
    changed: bool,
}

pub struct Item<'a> {
    pub path: Cow<'a, str>,
    pub kind: Kind,
    pub size: u64,
    pub mtime_ns: i64,
    pub mode: Option<u32>,
    pub target: Option<Cow<'a, str>>,
    pub hash: Option<[u8; 32]>,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Series {
    pub host: String,
    pub source: String,
    pub profile: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub time: i64,
    pub id: String,
}

pub struct Scanned {
    pub time: i64,
    pub series: Series,
    pub skipped: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Field {
    Time,
    Host,
    Source,
    Profile,
    Entries,
    #[serde(other)]
    Other,
}

struct Walk<'c, F> {
    cancel: &'c AtomicBool,
    skipped: u64,
    each: F,
}

impl<'de, F: FnMut(Item<'de>) -> Result<()>> Walk<'_, F> {
    fn item(&mut self, r: Raw<'de>) -> Result<()> {
        let target = r.target.map(|t| t.0);
        if r.path.len() > MAX_PATH
            || target.as_ref().is_some_and(|t| t.len() > MAX_PATH)
            || !valid_rel(&r.path)
        {
            self.skipped += 1;
            return Ok(());
        }
        (self.each)(Item {
            path: r.path,
            kind: r.kind,
            size: r.size,
            mtime_ns: r.mtime_ns,
            mode: r.mode,
            target,
            hash: r.blake3.and_then(|h| parse_id(&h.0)),
            changed: r.changed,
        })
    }
}

struct Entries<'w, 'c, F>(&'w mut Walk<'c, F>, &'w mut Option<Error>);

impl<'de, F: FnMut(Item<'de>) -> Result<()>> DeserializeSeed<'de> for Entries<'_, '_, F> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> std::result::Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de, F: FnMut(Item<'de>) -> Result<()>> Visitor<'de> for Entries<'_, '_, F> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of entries")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> std::result::Result<(), A::Error> {
        while let Some(r) = s.next_element::<Raw<'de>>()? {
            let stop = if self.0.cancel.load(Ordering::Relaxed) {
                Err(Error::Cancelled)
            } else {
                self.0.item(r)
            };
            if let Err(e) = stop {
                let m = e.to_string();
                *self.1 = Some(e);
                return Err(A::Error::custom(m));
            }
        }
        Ok(())
    }
}

struct Top<'w, 'c, F>(&'w mut Walk<'c, F>, &'w mut Option<Error>);

impl<'de, F: FnMut(Item<'de>) -> Result<()>> Visitor<'de> for Top<'_, '_, F> {
    type Value = (i64, Series);
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a snapshot")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> std::result::Result<Self::Value, A::Error> {
        let (mut time, mut host, mut source, mut profile, mut entries) =
            (None, None, None, None::<Option<String>>, false);
        while let Some(k) = m.next_key::<Field>()? {
            let twice = match k {
                Field::Time => time.replace(m.next_value()?).is_some(),
                Field::Host => host.replace(m.next_value()?).is_some(),
                Field::Source => source.replace(m.next_value()?).is_some(),
                Field::Profile => profile.replace(m.next_value()?).is_some(),
                Field::Entries if entries => true,
                Field::Entries => {
                    m.next_value_seed(Entries(self.0, self.1))?;
                    entries = true;
                    false
                }
                Field::Other => {
                    m.next_value::<IgnoredAny>()?;
                    false
                }
            };
            if twice {
                return Err(A::Error::custom("duplicate field"));
            }
        }
        if !entries {
            return Err(A::Error::missing_field("entries"));
        }
        Ok((
            time.ok_or_else(|| A::Error::missing_field("time"))?,
            Series {
                host: host.ok_or_else(|| A::Error::missing_field("host"))?,
                source: source.ok_or_else(|| A::Error::missing_field("source"))?,
                profile: profile.flatten(),
            },
        ))
    }
}

pub fn scan<F>(repo: &Repo, id: &str, cancel: &AtomicBool, each: F) -> Result<Scanned>
where
    F: for<'a> FnMut(Item<'a>) -> Result<()>,
{
    let b = repo.read_meta("snapshots", b"snapshot", id)?;
    let mut walk = Walk {
        cancel,
        skipped: 0,
        each,
    };
    let mut stop = None;
    let mut de = serde_json::Deserializer::from_slice(&b);
    let r = serde::Deserializer::deserialize_map(&mut de, Top(&mut walk, &mut stop))
        .and_then(|v| de.end().map(|_| v));
    if let Some(e) = stop {
        return Err(e);
    }
    let (time, series) = r.map_err(|e| Error::Corrupt(format!("snapshots/{id}.json: {e}")))?;
    Ok(Scanned {
        time,
        series,
        skipped: walk.skipped,
    })
}

pub fn file_size(repo: &Repo, id: &str) -> u64 {
    std::fs::metadata(repo.root.join("snapshots").join(format!("{id}.json")))
        .map(|m| m.len())
        .unwrap_or(0)
}
