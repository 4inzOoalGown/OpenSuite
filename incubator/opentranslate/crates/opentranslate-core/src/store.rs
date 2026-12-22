use crate::text::{norm_key, Fuzzy};
use crate::{now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DB_FILE: &str = "opentranslate.sqlite";
const VERSION: i64 = 2;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS history(
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, src TEXT NOT NULL, tgt TEXT NOT NULL, engine TEXT NOT NULL,
  source TEXT NOT NULL, target TEXT NOT NULL, segments INTEGER NOT NULL, translated INTEGER NOT NULL, segs TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS history_at ON history(at);
CREATE TABLE IF NOT EXISTS tm(
  id INTEGER PRIMARY KEY, src TEXT NOT NULL, tgt TEXT NOT NULL, source TEXT NOT NULL, target TEXT NOT NULL,
  norm TEXT NOT NULL, origin TEXT NOT NULL, created INTEGER NOT NULL, updated INTEGER NOT NULL, UNIQUE(src, tgt, norm, target));
CREATE INDEX IF NOT EXISTS tm_pair ON tm(src, tgt, norm);
CREATE TABLE IF NOT EXISTS terms(
  id INTEGER PRIMARY KEY, src TEXT NOT NULL, tgt TEXT NOT NULL, source TEXT NOT NULL, target TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '', case_sensitive INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, updated INTEGER NOT NULL,
  UNIQUE(src, tgt, source, target));
CREATE TABLE IF NOT EXISTS dicts(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, src TEXT NOT NULL, tgt TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS dict_entries(
  id INTEGER PRIMARY KEY, dict INTEGER NOT NULL REFERENCES dicts(id) ON DELETE CASCADE, source TEXT NOT NULL, target TEXT NOT NULL,
  norm TEXT NOT NULL, UNIQUE(dict, norm, target));
CREATE INDEX IF NOT EXISTS dict_norm ON dict_entries(norm);
CREATE TABLE IF NOT EXISTS docs(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL, format TEXT NOT NULL, src TEXT NOT NULL, tgt TEXT NOT NULL,
  created INTEGER NOT NULL, updated INTEGER NOT NULL, original BLOB NOT NULL, exported TEXT, cloud_ok TEXT);
CREATE TABLE IF NOT EXISTS segs(
  doc INTEGER NOT NULL REFERENCES docs(id) ON DELETE CASCADE, n INTEGER NOT NULL, unit INTEGER NOT NULL, lead TEXT NOT NULL,
  source TEXT NOT NULL, trail TEXT NOT NULL, target TEXT NOT NULL DEFAULT '', status TEXT NOT NULL, engine TEXT NOT NULL DEFAULT '',
  score INTEGER, context TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', PRIMARY KEY(doc, n));
CREATE TABLE IF NOT EXISTS seg_undo(
  id INTEGER PRIMARY KEY, doc INTEGER NOT NULL REFERENCES docs(id) ON DELETE CASCADE, kind TEXT NOT NULL, n INTEGER NOT NULL,
  before TEXT NOT NULL, after TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS seg_undo_doc ON seg_undo(doc, id);
CREATE TABLE IF NOT EXISTS quality_ignored(
  doc INTEGER NOT NULL REFERENCES docs(id) ON DELETE CASCADE, key TEXT NOT NULL, PRIMARY KEY(doc, key));
"#;

pub fn open(data: &Path) -> Result<Connection> {
    static SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _setup = SETUP.lock().unwrap_or_else(|e| e.into_inner());
    let mut tries = 0;
    loop {
        match open_unlocked(data) {
            Err(e) if tries < 50 && format!("{e:?}").contains("database is locked") => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            r => return r,
        }
    }
}

fn open_unlocked(data: &Path) -> Result<Connection> {
    std::fs::create_dir_all(data).map_err(|e| Error::io(data, &e))?;
    let path = data.join(DB_FILE);
    let c = Connection::open(&path)?;
    c.busy_timeout(std::time::Duration::from_secs(10))?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v > VERSION {
        return Err(Error::new(
            "db_newer",
            "the database was written by a newer OpenTranslate",
        )
        .with("path", path.display().to_string()));
    }
    if v < VERSION {
        c.execute_batch(SCHEMA)?;
        c.execute_batch(&format!("PRAGMA user_version={VERSION}"))?;
    }
    Ok(c)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct History {
    pub id: i64,
    pub at: i64,
    pub src: String,
    pub tgt: String,
    pub engine: String,
    pub source: String,
    pub target: String,
    pub segments: i64,
    pub translated: i64,
}

fn history_row(r: &Row) -> rusqlite::Result<History> {
    Ok(History {
        id: r.get(0)?,
        at: r.get(1)?,
        src: r.get(2)?,
        tgt: r.get(3)?,
        engine: r.get(4)?,
        source: r.get(5)?,
        target: r.get(6)?,
        segments: r.get(7)?,
        translated: r.get(8)?,
    })
}

pub fn history_add(c: &Connection, h: &History, segs: &str) -> Result<i64> {
    c.execute(
        "INSERT INTO history(at,src,tgt,engine,source,target,segments,translated,segs) VALUES(?,?,?,?,?,?,?,?,?)",
        params![h.at, h.src, h.tgt, h.engine, h.source, h.target, h.segments, h.translated, segs],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn history_update(
    c: &Connection,
    id: i64,
    target: &str,
    translated: i64,
    segs: &str,
) -> Result<()> {
    let n = c.execute(
        "UPDATE history SET target=?, translated=?, segs=? WHERE id=?",
        params![target, translated, segs, id],
    )?;
    if n == 0 {
        return Err(Error::not_found("history", id));
    }
    Ok(())
}

pub fn history_list(c: &Connection, q: &str, limit: i64) -> Result<(Vec<History>, i64)> {
    let like = format!(
        "%{}%",
        q.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let mut st = c.prepare(
        "SELECT id,at,src,tgt,engine,source,target,segments,translated FROM history
         WHERE ?1 = '' OR source LIKE ?2 ESCAPE '\\' OR target LIKE ?2 ESCAPE '\\' ORDER BY at DESC, id DESC LIMIT ?3",
    )?;
    let rows = st
        .query_map(params![q, like, limit], history_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let total: i64 = c.query_row("SELECT count(*) FROM history", [], |r| r.get(0))?;
    Ok((rows, total))
}

pub fn history_get(c: &Connection, id: i64) -> Result<(History, String)> {
    c.query_row(
        "SELECT id,at,src,tgt,engine,source,target,segments,translated,segs FROM history WHERE id=?",
        [id],
        |r| Ok((history_row(r)?, r.get::<_, String>(9)?)),
    )
    .optional()?
    .ok_or_else(|| Error::not_found("history", id))
}

pub fn history_delete(c: &Connection, id: Option<i64>) -> Result<usize> {
    Ok(match id {
        Some(id) => c.execute("DELETE FROM history WHERE id=?", [id])?,
        None => c.execute("DELETE FROM history", [])?,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TmEntry {
    pub id: i64,
    pub src: String,
    pub tgt: String,
    pub source: String,
    pub target: String,
    pub origin: String,
    pub updated: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TmMatch {
    #[serde(flatten)]
    pub entry: TmEntry,
    pub score: u8,
}

fn tm_row(r: &Row) -> rusqlite::Result<TmEntry> {
    Ok(TmEntry {
        id: r.get(0)?,
        src: r.get(1)?,
        tgt: r.get(2)?,
        source: r.get(3)?,
        target: r.get(4)?,
        origin: r.get(5)?,
        updated: r.get(6)?,
    })
}

pub fn tm_add(
    c: &Connection,
    src: &str,
    tgt: &str,
    source: &str,
    target: &str,
    origin: &str,
) -> Result<bool> {
    let source = source.trim();
    let target = target.trim();
    if source.is_empty() || target.is_empty() {
        return Ok(false);
    }
    let now = now_ms();
    let n = c.execute(
        "INSERT INTO tm(src,tgt,source,target,norm,origin,created,updated) VALUES(?,?,?,?,?,?,?,?)
         ON CONFLICT(src,tgt,norm,target) DO UPDATE SET updated=excluded.updated, source=excluded.source",
        params![src, tgt, source, target, norm_key(source), origin, now, now],
    )?;
    Ok(n > 0)
}

pub struct TmIndex(Vec<(i64, Fuzzy)>);

pub fn tm_index(c: &Connection, src: &str, tgt: &str) -> Result<TmIndex> {
    let mut st = c.prepare_cached(
        "SELECT id,norm FROM tm WHERE src=?1 AND tgt=?2 ORDER BY updated DESC LIMIT 5000",
    )?;
    let rows = st
        .query_map(params![src, tgt], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .filter_map(|r| r.ok())
        .map(|(id, n)| (id, Fuzzy::new(&n)))
        .collect();
    Ok(TmIndex(rows))
}

pub fn tm_lookup(
    c: &Connection,
    src: &str,
    tgt: &str,
    text: &str,
    min: u8,
    limit: usize,
) -> Result<Vec<TmMatch>> {
    tm_lookup_in(c, src, tgt, text, min, limit, None)
}

pub fn tm_lookup_in(
    c: &Connection,
    src: &str,
    tgt: &str,
    text: &str,
    min: u8,
    limit: usize,
    index: Option<&TmIndex>,
) -> Result<Vec<TmMatch>> {
    let key = norm_key(text);
    let len = key.chars().count() as i64;
    let mut st = c.prepare_cached(
        "SELECT id,src,tgt,source,target,origin,updated FROM tm WHERE src=?1 AND tgt=?2 AND norm=?3 ORDER BY updated DESC LIMIT 5",
    )?;
    let mut out: Vec<TmMatch> = st
        .query_map(params![src, tgt, key], tm_row)?
        .filter_map(|r| r.ok())
        .map(|e| TmMatch {
            score: if e.source.trim() == text.trim() {
                100
            } else {
                99
            },
            entry: e,
        })
        .collect();
    let room = limit.saturating_sub(out.len());
    if min < 100 && room > 0 {
        let loaded;
        let pool: &[(i64, Fuzzy)] = match index {
            Some(ix) => &ix.0,
            None => {
                let lo = len * i64::from(min) / 100;
                let hi = if min == 0 {
                    i64::MAX
                } else {
                    len * 100 / i64::from(min.max(1)) + 1
                };
                let mut st = c.prepare_cached(
                    "SELECT id,norm FROM tm WHERE src=?1 AND tgt=?2 AND norm<>?3
                     AND length(norm) BETWEEN ?4 AND ?5 ORDER BY updated DESC LIMIT 5000",
                )?;
                loaded = st
                    .query_map(params![src, tgt, key, lo, hi], |r| {
                        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                    })?
                    .filter_map(|r| r.ok())
                    .map(|(id, n)| (id, Fuzzy::new(&n)))
                    .collect::<Vec<_>>();
                &loaded
            }
        };
        let fz = Fuzzy::new(&key);
        let mut hits: Vec<(i64, u8)> = Vec::new();
        let mut need = min;
        for (id, cand) in pool {
            if cand.key() == key {
                continue;
            }
            let Some(s) = fz.score(cand, need) else {
                continue;
            };
            hits.push((*id, s));
            if hits.len() >= room {
                let mut best: Vec<u8> = hits.iter().map(|h| h.1).collect();
                best.sort_unstable_by(|a, b| b.cmp(a));
                need = best[room - 1].saturating_add(1);
                hits.retain(|h| h.1 >= best[room - 1]);
                if need >= 100 {
                    break;
                }
            }
        }
        let mut one =
            c.prepare_cached("SELECT id,src,tgt,source,target,origin,updated FROM tm WHERE id=?1")?;
        for (id, s) in hits {
            if let Ok(e) = one.query_row([id], tm_row) {
                out.push(TmMatch { entry: e, score: s });
            }
        }
    }
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(b.entry.updated.cmp(&a.entry.updated))
    });
    out.truncate(limit);
    Ok(out)
}

pub fn tm_list(
    c: &Connection,
    src: &str,
    tgt: &str,
    q: &str,
    limit: i64,
) -> Result<(Vec<TmEntry>, i64)> {
    let like = format!(
        "%{}%",
        q.to_lowercase()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let mut st = c.prepare(
        "SELECT id,src,tgt,source,target,origin,updated FROM tm WHERE (?1='' OR src=?1) AND (?2='' OR tgt=?2)
         AND (?3='' OR norm LIKE ?4 ESCAPE '\\' OR lower(target) LIKE ?4 ESCAPE '\\') ORDER BY updated DESC, id DESC LIMIT ?5",
    )?;
    let rows = st
        .query_map(params![src, tgt, q, like, limit], tm_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let total: i64 = c.query_row(
        "SELECT count(*) FROM tm WHERE (?1='' OR src=?1) AND (?2='' OR tgt=?2)",
        params![src, tgt],
        |r| r.get(0),
    )?;
    Ok((rows, total))
}

pub fn tm_all(c: &Connection, src: &str, tgt: &str) -> Result<Vec<TmEntry>> {
    let mut st = c.prepare(
        "SELECT id,src,tgt,source,target,origin,updated FROM tm WHERE src=? AND tgt=? ORDER BY id",
    )?;
    let rows = st
        .query_map(params![src, tgt], tm_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn tm_delete(c: &Connection, id: i64) -> Result<()> {
    if c.execute("DELETE FROM tm WHERE id=?", [id])? == 0 {
        return Err(Error::not_found("tm", id));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Term {
    #[serde(default)]
    pub id: i64,
    pub src: String,
    pub tgt: String,
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub updated: i64,
}

fn term_row(r: &Row) -> rusqlite::Result<Term> {
    Ok(Term {
        id: r.get(0)?,
        src: r.get(1)?,
        tgt: r.get(2)?,
        source: r.get(3)?,
        target: r.get(4)?,
        note: r.get(5)?,
        case_sensitive: r.get(6)?,
        updated: r.get(7)?,
    })
}

pub fn terms(c: &Connection, src: &str, tgt: &str, q: &str) -> Result<Vec<Term>> {
    let like = format!("%{}%", q.to_lowercase());
    let mut st = c.prepare_cached(
        "SELECT id,src,tgt,source,target,note,case_sensitive,updated FROM terms WHERE (?1='' OR src=?1) AND (?2='' OR tgt=?2)
         AND (?3='' OR lower(source) LIKE ?4 OR lower(target) LIKE ?4 OR lower(note) LIKE ?4) ORDER BY src, tgt, lower(source)",
    )?;
    let rows = st
        .query_map(params![src, tgt, q, like], term_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn term_save(c: &Connection, t: &Term) -> Result<(i64, bool)> {
    let now = now_ms();
    if t.id > 0 {
        let n = c.execute(
            "UPDATE terms SET src=?,tgt=?,source=?,target=?,note=?,case_sensitive=?,updated=? WHERE id=?",
            params![t.src, t.tgt, t.source.trim(), t.target.trim(), t.note.trim(), t.case_sensitive, now, t.id],
        );
        return match n {
            Ok(0) => Err(Error::not_found("term", t.id)),
            Ok(_) => Ok((t.id, false)),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Err(Error::new("duplicate", "this term already exists"))
            }
            Err(e) => Err(e.into()),
        };
    }
    let existing: Option<i64> = c
        .query_row(
            "SELECT id FROM terms WHERE src=? AND tgt=? AND source=? AND target=?",
            params![t.src, t.tgt, t.source.trim(), t.target.trim()],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        c.execute(
            "UPDATE terms SET note=?, case_sensitive=?, updated=? WHERE id=?",
            params![t.note.trim(), t.case_sensitive, now, id],
        )?;
        return Ok((id, false));
    }
    c.execute(
        "INSERT INTO terms(src,tgt,source,target,note,case_sensitive,created,updated) VALUES(?,?,?,?,?,?,?,?)",
        params![t.src, t.tgt, t.source.trim(), t.target.trim(), t.note.trim(), t.case_sensitive, now, now],
    )?;
    Ok((c.last_insert_rowid(), true))
}

pub fn term_delete(c: &Connection, id: i64) -> Result<()> {
    if c.execute("DELETE FROM terms WHERE id=?", [id])? == 0 {
        return Err(Error::not_found("term", id));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Dict {
    pub id: i64,
    pub name: String,
    pub src: String,
    pub tgt: String,
    pub enabled: bool,
    pub entries: i64,
}

pub fn dicts(c: &Connection) -> Result<Vec<Dict>> {
    let mut st = c.prepare(
        "SELECT d.id,d.name,d.src,d.tgt,d.enabled,(SELECT count(*) FROM dict_entries e WHERE e.dict=d.id) FROM dicts d ORDER BY lower(d.name), d.id",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(Dict {
                id: r.get(0)?,
                name: r.get(1)?,
                src: r.get(2)?,
                tgt: r.get(3)?,
                enabled: r.get(4)?,
                entries: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn dict_get(c: &Connection, id: i64) -> Result<Dict> {
    dicts(c)?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| Error::not_found("dictionary", id))
}

pub fn dict_save(
    c: &Connection,
    id: Option<i64>,
    name: &str,
    src: &str,
    tgt: &str,
    enabled: bool,
) -> Result<i64> {
    match id {
        Some(id) => {
            if c.execute(
                "UPDATE dicts SET name=?, enabled=? WHERE id=?",
                params![name, enabled, id],
            )? == 0
            {
                return Err(Error::not_found("dictionary", id));
            }
            Ok(id)
        }
        None => {
            c.execute(
                "INSERT INTO dicts(name,src,tgt,enabled,created) VALUES(?,?,?,?,?)",
                params![name, src, tgt, enabled, now_ms()],
            )?;
            Ok(c.last_insert_rowid())
        }
    }
}

pub fn dict_delete(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM dict_entries WHERE dict=?", [id])?;
    if c.execute("DELETE FROM dicts WHERE id=?", [id])? == 0 {
        return Err(Error::not_found("dictionary", id));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DictEntry {
    pub id: i64,
    pub dict: i64,
    pub source: String,
    pub target: String,
}

pub fn dict_entries(
    c: &Connection,
    dict: i64,
    q: &str,
    limit: i64,
) -> Result<(Vec<DictEntry>, i64)> {
    let like = format!("%{}%", q.to_lowercase());
    let mut st = c.prepare(
        "SELECT id,dict,source,target FROM dict_entries WHERE dict=?1 AND (?2='' OR norm LIKE ?3 OR lower(target) LIKE ?3) ORDER BY norm LIMIT ?4",
    )?;
    let rows = st
        .query_map(params![dict, q, like, limit], |r| {
            Ok(DictEntry {
                id: r.get(0)?,
                dict: r.get(1)?,
                source: r.get(2)?,
                target: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let total = c.query_row(
        "SELECT count(*) FROM dict_entries WHERE dict=?",
        [dict],
        |r| r.get(0),
    )?;
    Ok((rows, total))
}

pub fn dict_entry_add(c: &Connection, dict: i64, source: &str, target: &str) -> Result<bool> {
    let n = c.execute(
        "INSERT OR IGNORE INTO dict_entries(dict,source,target,norm) VALUES(?,?,?,?)",
        params![dict, source.trim(), target.trim(), norm_key(source)],
    )?;
    Ok(n > 0)
}

pub fn dict_entry_delete(c: &Connection, id: i64) -> Result<()> {
    if c.execute("DELETE FROM dict_entries WHERE id=?", [id])? == 0 {
        return Err(Error::not_found("entry", id));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DictHit {
    pub dict: String,
    pub source: String,
    pub target: String,
}

pub fn dict_pair_entries(c: &Connection, src: &str, tgt: &str) -> Result<Vec<DictHit>> {
    let mut st = c.prepare_cached(
        "SELECT d.name, e.source, e.target FROM dict_entries e JOIN dicts d ON d.id=e.dict WHERE d.enabled=1 AND d.src=? AND d.tgt=? LIMIT 50000",
    )?;
    let rows = st
        .query_map(params![src, tgt], |r| {
            Ok(DictHit {
                dict: r.get(0)?,
                source: r.get(1)?,
                target: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn dict_exact(c: &Connection, src: &str, tgt: &str, text: &str) -> Result<Option<DictHit>> {
    Ok(c
        .query_row(
            "SELECT d.name, e.source, e.target FROM dict_entries e JOIN dicts d ON d.id=e.dict WHERE d.enabled=1 AND d.src=? AND d.tgt=? AND e.norm=? ORDER BY e.id LIMIT 1",
            params![src, tgt, norm_key(text)],
            |r| Ok(DictHit { dict: r.get(0)?, source: r.get(1)?, target: r.get(2)? }),
        )
        .optional()?)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DocRow {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub format: String,
    pub src: String,
    pub tgt: String,
    pub created: i64,
    pub updated: i64,
    pub exported: Option<String>,
    pub segments: i64,
    pub done: i64,
    pub approved: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Seg {
    pub n: i64,
    pub unit: i64,
    pub lead: String,
    pub source: String,
    pub trail: String,
    pub target: String,
    pub status: String,
    pub engine: String,
    pub score: Option<i64>,
    pub context: String,
    pub note: String,
}

const DOC_SELECT: &str = "SELECT d.id,d.name,d.path,d.format,d.src,d.tgt,d.created,d.updated,d.exported,
  (SELECT count(*) FROM segs s WHERE s.doc=d.id),
  (SELECT count(*) FROM segs s WHERE s.doc=d.id AND s.status IN ('translated','approved')),
  (SELECT count(*) FROM segs s WHERE s.doc=d.id AND s.status='approved'), length(d.original) FROM docs d";

fn doc_row(r: &Row) -> rusqlite::Result<DocRow> {
    Ok(DocRow {
        id: r.get(0)?,
        name: r.get(1)?,
        path: r.get(2)?,
        format: r.get(3)?,
        src: r.get(4)?,
        tgt: r.get(5)?,
        created: r.get(6)?,
        updated: r.get(7)?,
        exported: r.get(8)?,
        segments: r.get(9)?,
        done: r.get(10)?,
        approved: r.get(11)?,
        bytes: r.get(12)?,
    })
}

pub fn docs(c: &Connection) -> Result<Vec<DocRow>> {
    let mut st = c.prepare(&format!("{DOC_SELECT} ORDER BY d.updated DESC, d.id DESC"))?;
    let rows = st
        .query_map([], doc_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn doc(c: &Connection, id: i64) -> Result<DocRow> {
    c.query_row(&format!("{DOC_SELECT} WHERE d.id=?"), [id], doc_row)
        .optional()?
        .ok_or_else(|| Error::not_found("document", id))
}

pub fn doc_original(c: &Connection, id: i64) -> Result<Vec<u8>> {
    c.query_row("SELECT original FROM docs WHERE id=?", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::not_found("document", id))
}

#[allow(clippy::too_many_arguments)]
pub fn doc_insert(
    c: &mut Connection,
    name: &str,
    path: &str,
    format: &str,
    src: &str,
    tgt: &str,
    original: &[u8],
    segs: &[Seg],
) -> Result<i64> {
    let tx = c.transaction()?;
    let now = now_ms();
    tx.execute(
        "INSERT INTO docs(name,path,format,src,tgt,created,updated,original) VALUES(?,?,?,?,?,?,?,?)",
        params![name, path, format, src, tgt, now, now, original],
    )?;
    let id = tx.last_insert_rowid();
    {
        let mut st = tx.prepare("INSERT INTO segs(doc,n,unit,lead,source,trail,target,status,engine,score,context,note) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")?;
        for s in segs {
            st.execute(params![
                id, s.n, s.unit, s.lead, s.source, s.trail, s.target, s.status, s.engine, s.score,
                s.context, s.note
            ])?;
        }
    }
    tx.commit()?;
    Ok(id)
}

pub fn doc_delete(c: &Connection, id: i64) -> Result<()> {
    for t in ["segs", "seg_undo", "quality_ignored"] {
        c.execute(&format!("DELETE FROM {t} WHERE doc=?"), [id])?;
    }
    if c.execute("DELETE FROM docs WHERE id=?", [id])? == 0 {
        return Err(Error::not_found("document", id));
    }
    Ok(())
}

pub fn doc_touch(c: &Connection, id: i64, exported: Option<&str>) -> Result<()> {
    match exported {
        Some(p) => c.execute(
            "UPDATE docs SET updated=?, exported=? WHERE id=?",
            params![now_ms(), p, id],
        )?,
        None => c.execute(
            "UPDATE docs SET updated=? WHERE id=?",
            params![now_ms(), id],
        )?,
    };
    Ok(())
}

pub fn doc_cloud_ok(c: &Connection, id: i64, fp: Option<&str>) -> Result<Option<String>> {
    if let Some(f) = fp {
        c.execute("UPDATE docs SET cloud_ok=? WHERE id=?", params![f, id])?;
    }
    Ok(
        c.query_row("SELECT cloud_ok FROM docs WHERE id=?", [id], |r| r.get(0))
            .optional()?
            .flatten(),
    )
}

pub fn segs(c: &Connection, doc: i64) -> Result<Vec<Seg>> {
    let mut st = c.prepare_cached("SELECT n,unit,lead,source,trail,target,status,engine,score,context,note FROM segs WHERE doc=? ORDER BY n")?;
    let rows = st
        .query_map([doc], |r| {
            Ok(Seg {
                n: r.get(0)?,
                unit: r.get(1)?,
                lead: r.get(2)?,
                source: r.get(3)?,
                trail: r.get(4)?,
                target: r.get(5)?,
                status: r.get(6)?,
                engine: r.get(7)?,
                score: r.get(8)?,
                context: r.get(9)?,
                note: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn seg_update(
    c: &Connection,
    doc: i64,
    n: i64,
    target: &str,
    status: &str,
    engine: &str,
    score: Option<i64>,
) -> Result<()> {
    if c.execute(
        "UPDATE segs SET target=?, status=?, engine=?, score=? WHERE doc=? AND n=?",
        params![target, status, engine, score, doc, n],
    )? == 0
    {
        return Err(Error::not_found("segment", n));
    }
    Ok(())
}

const MAX_UNDO: i64 = 200;

fn segs_replace(c: &Connection, doc: i64, old: &[Seg], new: &[Seg]) -> Result<()> {
    let (Some(a), Some(b)) = (old.first(), old.last()) else {
        return Ok(());
    };
    c.execute(
        "DELETE FROM segs WHERE doc=? AND n BETWEEN ? AND ?",
        params![doc, a.n, b.n],
    )?;
    let delta = new.len() as i64 - old.len() as i64;
    c.execute(
        "UPDATE segs SET n=-(n+?1) WHERE doc=?2 AND n>?3",
        params![delta, doc, b.n],
    )?;
    c.execute("UPDATE segs SET n=-n WHERE doc=? AND n<0", [doc])?;
    let mut st = c.prepare_cached("INSERT INTO segs(doc,n,unit,lead,source,trail,target,status,engine,score,context,note) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)")?;
    for s in new {
        st.execute(params![
            doc, s.n, s.unit, s.lead, s.source, s.trail, s.target, s.status, s.engine, s.score,
            s.context, s.note
        ])?;
    }
    Ok(())
}

pub fn segs_change(c: &Connection, doc: i64, kind: &str, old: &[Seg], new: &[Seg]) -> Result<()> {
    let tx = c.unchecked_transaction()?;
    segs_replace(&tx, doc, old, new)?;
    let js = |s: &[Seg]| serde_json::to_string(s).unwrap_or_default();
    tx.execute(
        "INSERT INTO seg_undo(doc,kind,n,before,after) VALUES(?,?,?,?,?)",
        params![doc, kind, old[0].n, js(old), js(new)],
    )?;
    tx.execute(
        "DELETE FROM seg_undo WHERE doc=?1 AND id NOT IN (SELECT id FROM seg_undo WHERE doc=?1 ORDER BY id DESC LIMIT ?2)",
        params![doc, MAX_UNDO],
    )?;
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Undo {
    #[serde(skip)]
    pub id: i64,
    pub kind: String,
    pub n: i64,
}

pub fn undo_last(c: &Connection, doc: i64) -> Result<Option<Undo>> {
    Ok(c.query_row(
        "SELECT id,kind,n FROM seg_undo WHERE doc=? ORDER BY id DESC LIMIT 1",
        [doc],
        |r| {
            Ok(Undo {
                id: r.get(0)?,
                kind: r.get(1)?,
                n: r.get(2)?,
            })
        },
    )
    .optional()?)
}

pub fn segs_undo(c: &Connection, doc: i64, force: bool) -> Result<Undo> {
    let u = undo_last(c, doc)?
        .ok_or_else(|| Error::new("nothing_to_undo", "there is nothing to undo"))?;
    let (before, after): (String, String) = c.query_row(
        "SELECT before,after FROM seg_undo WHERE id=?",
        [u.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let parse = |s: &str| -> Result<Vec<Seg>> {
        serde_json::from_str(s).map_err(|e| {
            Error::new("db", "the undo entry is damaged").with("detail", e.to_string())
        })
    };
    let (before, after) = (parse(&before)?, parse(&after)?);
    let now: Vec<Seg> = segs(c, doc)?
        .into_iter()
        .filter(|s| after.iter().any(|a| a.n == s.n))
        .collect();
    if !force && now != after {
        return Err(
            Error::new("undo_changed", "the segments were edited after this change").with("n", u.n),
        );
    }
    let tx = c.unchecked_transaction()?;
    segs_replace(&tx, doc, &after, &before)?;
    tx.execute("DELETE FROM seg_undo WHERE id=?", [u.id])?;
    tx.commit()?;
    Ok(u)
}

pub fn quality_ignored(c: &Connection, doc: i64) -> Result<std::collections::HashSet<String>> {
    let mut st = c.prepare_cached("SELECT key FROM quality_ignored WHERE doc=?")?;
    let rows = st
        .query_map([doc], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn quality_ignore(c: &Connection, doc: i64, key: &str, ignored: bool) -> Result<()> {
    c.execute(
        if ignored {
            "INSERT OR IGNORE INTO quality_ignored(doc,key) VALUES(?,?)"
        } else {
            "DELETE FROM quality_ignored WHERE doc=? AND key=?"
        },
        params![doc, key],
    )?;
    Ok(())
}

pub fn counts(c: &Connection) -> Result<serde_json::Value> {
    let q = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
    Ok(serde_json::json!({
        "history": q("SELECT count(*) FROM history")?,
        "tm": q("SELECT count(*) FROM tm")?,
        "terms": q("SELECT count(*) FROM terms")?,
        "dicts": q("SELECT count(*) FROM dicts")?,
        "docs": q("SELECT count(*) FROM docs")?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::similarity;

    #[test]
    fn fuzzy_lookup_matches_full_ranking() {
        let dir = std::env::temp_dir().join(format!("ot-store-{}", std::process::id()));
        let c = open(&dir).unwrap();
        let words = [
            "open", "the", "file", "save", "menu", "print", "new", "list",
        ];
        let mut all = Vec::new();
        for i in 0..300usize {
            let s: Vec<&str> = (0..6)
                .map(|k| words[(i * 7 + k * k * 3 + i / 5) % 8])
                .collect();
            let s = format!("{} {}", s.join(" "), i % 13);
            if tm_add(&c, "en", "de", &s, &format!("T{i}"), "manual").unwrap() {
                all.push(s);
            }
        }
        for q in [
            "open the file save menu 3",
            "print new list open 7",
            "the the the file 1",
        ] {
            for (min, limit) in [(50u8, 1usize), (70, 3), (80, 5), (95, 2)] {
                let got: Vec<u8> = tm_lookup(&c, "en", "de", q, min, limit)
                    .unwrap()
                    .iter()
                    .map(|m| m.score)
                    .collect();
                let ix = tm_index(&c, "en", "de").unwrap();
                let fast: Vec<u8> = tm_lookup_in(&c, "en", "de", q, min, limit, Some(&ix))
                    .unwrap()
                    .iter()
                    .map(|m| m.score)
                    .collect();
                assert_eq!(fast, got);
                let mut want: Vec<u8> = all
                    .iter()
                    .map(|s| similarity(s, q))
                    .filter(|s| *s >= min)
                    .collect();
                want.sort_unstable_by(|a, b| b.cmp(a));
                want.truncate(limit);
                assert_eq!(got, want, "{q} {min} {limit}");
            }
        }
        drop(c);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
