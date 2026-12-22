use crate::db::{self, Asset};
use crate::{now_ms, plain_canonical, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

const LIST_LIMIT: usize = 300;
const HERE_LIMIT: usize = 20;
const HISTORY: i64 = 1000;

const PRESENT: &str = "status IN ('ok', 'error')";

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    id: i64,
    path: String,
    hash: Option<String>,
    status: String,
    size: i64,
    seen_run: i64,
    first_run: i64,
    rating: i64,
    texture: Option<i64>,
    licence: [String; 3],
}

impl Entry {
    fn licensed(&self) -> bool {
        self.licence.iter().any(|v| !v.is_empty())
    }

    fn contradicts(&self, o: &Entry) -> bool {
        let differ =
            |a: Option<i64>, b: Option<i64>| matches!((a, b), (Some(a), Some(b)) if a != b);
        let rating = |e: &Entry| (e.rating > 0).then_some(e.rating);
        differ(rating(self), rating(o))
            || differ(self.texture, o.texture)
            || (self.licensed() && o.licensed() && self.licence != o.licence)
    }
}

fn entry(c: &Connection, id: i64) -> Result<Entry> {
    c.query_row(
        "SELECT id, path, hash, status, size, seen_run, first_run, rating, texture_override, licence, source_url, attribution
         FROM assets WHERE id=?1",
        [id],
        |r| {
            Ok(Entry {
                id: r.get(0)?,
                path: r.get(1)?,
                hash: r.get(2)?,
                status: r.get(3)?,
                size: r.get(4)?,
                seen_run: r.get(5)?,
                first_run: r.get(6)?,
                rating: r.get(7)?,
                texture: r.get(8)?,
                licence: [r.get(9)?, r.get(10)?, r.get(11)?],
            })
        },
    )
    .optional()?
    .ok_or_else(|| Error::not_found("asset", id))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Verdict {
    Clear(i64),
    Several,
    Known,
    Edits,
    Unsure,
}

impl Verdict {
    fn code(self) -> &'static str {
        match self {
            Verdict::Clear(_) => "clear",
            Verdict::Several => "several",
            Verdict::Known => "known",
            Verdict::Edits => "edits",
            Verdict::Unsure => "unsure",
        }
    }
}

fn still_there(gone: &Entry, now: &Entry) -> bool {
    let p = Path::new(&gone.path);
    match std::fs::symlink_metadata(p) {
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        Ok(_) => plain_canonical(p).map_or(true, |c| c.display().to_string() != now.path),
    }
}

fn judge(c: &Connection, gone: &Entry) -> Result<Verdict> {
    let missing: i64 = c.query_row(
        "SELECT COUNT(*) FROM assets WHERE hash=?1 AND status='missing'",
        [&gone.hash],
        |r| r.get(0),
    )?;
    let new: Vec<i64> = {
        let mut st = c.prepare_cached(&format!(
            "SELECT id FROM assets WHERE hash=?1 AND {PRESENT} AND first_run > ?2 LIMIT 2"
        ))?;
        let r = st
            .query_map(params![gone.hash, gone.seen_run], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        r
    };
    Ok(match new[..] {
        [] => Verdict::Known,
        [id] if missing == 1 => {
            let now = entry(c, id)?;
            if gone.contradicts(&now) {
                Verdict::Edits
            } else if gone.size == 0 {
                Verdict::Unsure
            } else {
                Verdict::Clear(id)
            }
        }
        _ => Verdict::Several,
    })
}

fn join(t: &Connection, gone: &Entry, now: &Entry, auto: bool) -> Result<()> {
    for (table, key) in [
        ("tags", "tag"),
        ("collection_assets", "collection_id"),
        ("project_assets", "project_id"),
    ] {
        let extra = if table == "tags" { "" } else { ", added_at" };
        t.execute(
            &format!("INSERT OR IGNORE INTO {table}(asset_id, {key}{extra}) SELECT ?1, {key}{extra} FROM {table} WHERE asset_id=?2"),
            params![gone.id, now.id],
        )?;
    }
    let licence = if gone.licensed() { gone } else { now };
    t.execute(
        "UPDATE assets SET rating=?2, texture_override=?3, licence=?4, source_url=?5, attribution=?6 WHERE id=?1",
        params![
            gone.id,
            if gone.rating > 0 { gone.rating } else { now.rating },
            gone.texture.or(now.texture),
            licence.licence[0],
            licence.licence[1],
            licence.licence[2],
        ],
    )?;
    const FILE: &str = "library_id, rel, name, ext, kind, format, size, mtime, status, error, width, height, duration_ms,
        sample_rate, channels, vertices, triangles, meta, fields, auto_texture, indexed_at, seen_scan, seen_run";
    t.execute(
        &format!(
            "UPDATE assets SET ({FILE}) = (SELECT {FILE} FROM assets WHERE id=?2) WHERE id=?1"
        ),
        params![gone.id, now.id],
    )?;
    t.execute("DELETE FROM assets WHERE id=?1", [now.id])?;
    t.execute("DELETE FROM asset_fts WHERE rowid=?1", [now.id])?;
    t.execute(
        "UPDATE assets SET path=?2 WHERE id=?1",
        params![gone.id, now.path],
    )?;
    db::fts_update(t, gone.id)?;
    t.execute(
        "INSERT INTO moves(asset_id, from_path, to_path, at, auto) VALUES(?1, ?2, ?3, ?4, ?5)",
        params![gone.id, gone.path, now.path, now_ms(), auto],
    )?;
    Ok(())
}

pub fn missing_ids(c: &Connection) -> Result<HashSet<i64>> {
    let mut st = c.prepare("SELECT id FROM assets WHERE status='missing'")?;
    let r = st
        .query_map([], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Joined {
    pub moved: u64,
    pub was_new: u64,
    pub was_missing: u64,
}

pub fn join_clear(c: &mut Connection, before: &HashSet<i64>, run: i64) -> Result<Joined> {
    let gone: Vec<i64> = {
        let mut st = c.prepare(&format!(
            "SELECT MIN(m.id) FROM assets m WHERE m.status='missing' AND m.hash IS NOT NULL
             AND EXISTS(SELECT 1 FROM assets p WHERE p.hash=m.hash AND p.{PRESENT})
             GROUP BY m.hash HAVING COUNT(*)=1"
        ))?;
        let r = st
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        r
    };
    let mut pairs = Vec::new();
    for id in gone {
        let g = entry(c, id)?;
        if let Verdict::Clear(n) = judge(c, &g)? {
            let n = entry(c, n)?;
            let size = std::fs::metadata(&n.path).map(|m| m.len() as i64);
            if size.is_ok_and(|s| s == n.size) && !still_there(&g, &n) {
                pairs.push((g, n));
            }
        }
    }
    let mut out = Joined::default();
    let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for (g, n) in pairs {
        let (Ok(g), Ok(n)) = (entry(&t, g.id), entry(&t, n.id)) else {
            continue;
        };
        if g.status != "missing" || judge(&t, &g)? != Verdict::Clear(n.id) {
            continue;
        }
        join(&t, &g, &n, true)?;
        out.moved += 1;
        out.was_new += u64::from(n.first_run == run);
        out.was_missing += u64::from(!before.contains(&g.id));
    }
    t.execute(
        "DELETE FROM moves WHERE id <= (SELECT COALESCE(MAX(id), 0) FROM moves) - ?1",
        [HISTORY],
    )?;
    t.commit()?;
    Ok(out)
}

pub fn join_by_hand(c: &mut Connection, missing: i64, present: i64) -> Result<()> {
    let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (g, n) = (entry(&t, missing)?, entry(&t, present)?);
    if g.status != "missing" || !matches!(n.status.as_str(), "ok" | "error") {
        return Err(Error::new(
            "not_a_move",
            "one file must be missing and the other one present",
        ));
    }
    if g.hash.is_none() || g.hash != n.hash {
        return Err(Error::new(
            "other_content",
            "the two files do not have the same content",
        ));
    }
    join(&t, &g, &n, false)?;
    t.commit()?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Open {
    pub missing: Asset,
    pub reason: &'static str,
    pub present: Vec<Asset>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Move {
    pub asset_id: i64,
    pub from: String,
    pub to: String,
    pub at: i64,
    pub auto: bool,
    pub known: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub total: i64,
    pub open: Vec<Open>,
    pub recent: Vec<Move>,
}

const OPEN: &str = "FROM assets m WHERE m.status='missing' AND m.hash IS NOT NULL
 AND EXISTS(SELECT 1 FROM assets p WHERE p.hash=m.hash AND p.status IN ('ok', 'error'))";

pub fn open_count(c: &Connection) -> Result<i64> {
    Ok(c.query_row(&format!("SELECT COUNT(*) {OPEN}"), [], |r| r.get(0))?)
}

pub fn overview(c: &Connection) -> Result<Overview> {
    let ids: Vec<i64> = {
        let mut st = c.prepare(&format!(
            "SELECT m.id {OPEN} ORDER BY m.path LIMIT {LIST_LIMIT}"
        ))?;
        let r = st
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        r
    };
    let mut open = Vec::with_capacity(ids.len());
    for id in ids {
        let missing = db::asset(c, id)?;
        let mut present = db::by_hash(c, missing.hash.as_deref().unwrap_or_default())?;
        present.retain(|p| p.status == "ok" || p.status == "error");
        present.sort_by_key(|p| p.name != missing.name);
        present.truncate(HERE_LIMIT);
        open.push(Open {
            reason: judge(c, &entry(c, id)?)?.code(),
            missing,
            present,
        });
    }
    let mut st = c.prepare(
        "SELECT v.asset_id, v.from_path, v.to_path, v.at, v.auto, EXISTS(SELECT 1 FROM assets a WHERE a.id=v.asset_id AND a.path=v.to_path)
         FROM moves v ORDER BY v.id DESC LIMIT 200",
    )?;
    let recent = st
        .query_map([], |r| {
            Ok(Move {
                asset_id: r.get(0)?,
                from: r.get(1)?,
                to: r.get(2)?,
                at: r.get(3)?,
                auto: r.get(4)?,
                known: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(Overview {
        total: open_count(c)?,
        open,
        recent,
    })
}
