use crate::{now_ms, Error, Result};
use rusqlite::types::Value as Sql;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 2;
const SEP: char = '\u{1f}';

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS libraries(
  id INTEGER PRIMARY KEY,
  path TEXT NOT NULL UNIQUE,
  added_at INTEGER NOT NULL,
  last_scan INTEGER
);
CREATE TABLE IF NOT EXISTS assets(
  id INTEGER PRIMARY KEY,
  library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
  path TEXT NOT NULL UNIQUE,
  rel TEXT NOT NULL,
  name TEXT NOT NULL,
  ext TEXT NOT NULL,
  kind TEXT NOT NULL,
  format TEXT NOT NULL,
  size INTEGER NOT NULL,
  mtime INTEGER NOT NULL,
  hash TEXT,
  status TEXT NOT NULL,
  error TEXT,
  width INTEGER, height INTEGER,
  duration_ms INTEGER, sample_rate INTEGER, channels INTEGER,
  vertices INTEGER, triangles INTEGER,
  meta TEXT NOT NULL DEFAULT '{}',
  fields TEXT NOT NULL DEFAULT '',
  auto_texture INTEGER NOT NULL DEFAULT 0,
  texture_override INTEGER,
  rating INTEGER NOT NULL DEFAULT 0,
  licence TEXT NOT NULL DEFAULT '',
  source_url TEXT NOT NULL DEFAULT '',
  attribution TEXT NOT NULL DEFAULT '',
  indexed_at INTEGER NOT NULL,
  seen_scan INTEGER NOT NULL DEFAULT 0,
  first_run INTEGER NOT NULL DEFAULT 0,
  seen_run INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS assets_hash ON assets(hash);
CREATE INDEX IF NOT EXISTS assets_lib ON assets(library_id, rel);
CREATE TABLE IF NOT EXISTS tags(
  asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  tag TEXT NOT NULL COLLATE NOCASE,
  PRIMARY KEY(asset_id, tag)
);
CREATE INDEX IF NOT EXISTS tags_tag ON tags(tag);
CREATE TABLE IF NOT EXISTS collections(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS collection_assets(
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  added_at INTEGER NOT NULL,
  PRIMARY KEY(collection_id, asset_id)
);
CREATE TABLE IF NOT EXISTS projects(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS project_assets(
  project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  added_at INTEGER NOT NULL,
  PRIMARY KEY(project_id, asset_id)
);
CREATE TABLE IF NOT EXISTS thumbs(
  key TEXT PRIMARY KEY,
  file TEXT,
  bytes INTEGER NOT NULL,
  last_used INTEGER NOT NULL,
  error TEXT
);
CREATE TABLE IF NOT EXISTS issues(
  id INTEGER PRIMARY KEY,
  library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  code TEXT NOT NULL,
  message TEXT NOT NULL,
  at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS scans(
  id INTEGER PRIMARY KEY,
  library_id INTEGER REFERENCES libraries(id) ON DELETE CASCADE,
  started INTEGER NOT NULL,
  finished INTEGER,
  state TEXT NOT NULL,
  files INTEGER NOT NULL DEFAULT 0,
  new INTEGER NOT NULL DEFAULT 0,
  changed INTEGER NOT NULL DEFAULT 0,
  unchanged INTEGER NOT NULL DEFAULT 0,
  missing INTEGER NOT NULL DEFAULT 0,
  errors INTEGER NOT NULL DEFAULT 0,
  hashed_bytes INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS image_prints(
  hash TEXT PRIMARY KEY,
  ver INTEGER NOT NULL,
  phash INTEGER,
  sig BLOB,
  ratio REAL,
  plain INTEGER NOT NULL DEFAULT 0,
  error TEXT
);
CREATE TABLE IF NOT EXISTS image_colors(
  hash TEXT NOT NULL,
  pos INTEGER NOT NULL,
  rgb INTEGER NOT NULL,
  share REAL NOT NULL,
  name TEXT NOT NULL,
  PRIMARY KEY(hash, pos)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS image_colors_name ON image_colors(name, hash);
CREATE TABLE IF NOT EXISTS moves(
  id INTEGER PRIMARY KEY,
  asset_id INTEGER NOT NULL,
  from_path TEXT NOT NULL,
  to_path TEXT NOT NULL,
  at INTEGER NOT NULL,
  auto INTEGER NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS asset_fts USING fts5(name, path, tags, fields, tokenize = 'unicode61 remove_diacritics 2');
"#;

pub fn open(path: &Path) -> Result<Connection> {
    static SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _setup = SETUP.lock().unwrap_or_else(|e| e.into_inner());
    let mut tries = 0;
    loop {
        match open_unlocked(path) {
            Err(e) if tries < 50 && format!("{e:?}").contains("database is locked") => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            r => return r,
        }
    }
}

fn open_unlocked(path: &Path) -> Result<Connection> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
    }
    let mut c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(10))?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v > SCHEMA_VERSION {
        return Err(Error::new(
            "db_newer",
            format!(
                "catalogue {} was written by a newer OpenAsset",
                path.display()
            ),
        )
        .with("path", path.display().to_string()));
    }
    if v < SCHEMA_VERSION {
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        t.execute_batch(SCHEMA)?;
        add_column(&t, "assets", "first_run", "INTEGER NOT NULL DEFAULT 0")?;
        add_column(&t, "assets", "seen_run", "INTEGER NOT NULL DEFAULT 0")?;
        t.execute_batch(&format!("PRAGMA user_version={SCHEMA_VERSION}"))?;
        t.commit()?;
    } else {
        c.execute_batch(SCHEMA)?;
    }
    Ok(c)
}

fn add_column(c: &Connection, table: &str, column: &str, kind: &str) -> Result<()> {
    let n: i64 = c.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name=?2",
        [table, column],
        |r| r.get(0),
    )?;
    if n == 0 {
        c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub cache_mb: u64,
    pub texture_folders: Vec<String>,
    pub texture_suffixes: Vec<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cache_mb: 256,
            texture_folders: crate::meta::TEXTURE_FOLDERS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            texture_suffixes: crate::meta::TEXTURE_SUFFIXES
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }
}

pub fn settings(c: &Connection) -> Result<Settings> {
    let v: Option<String> = c
        .query_row("SELECT value FROM settings WHERE key='settings'", [], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

pub fn save_settings(c: &Connection, s: &Settings) -> Result<()> {
    c.execute(
        "INSERT INTO settings(key, value) VALUES('settings', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![serde_json::to_string(s).map_err(|e| Error::new("other", e.to_string()))?],
    )?;
    Ok(())
}

pub fn next_run(c: &Connection) -> Result<i64> {
    Ok(c.query_row(
        "INSERT INTO settings(key, value) VALUES('run', '1')
         ON CONFLICT(key) DO UPDATE SET value = CAST(value AS INTEGER) + 1 RETURNING CAST(value AS INTEGER)",
        [],
        |r| r.get(0),
    )?)
}

#[derive(Debug, Clone, Serialize)]
pub struct Library {
    pub id: i64,
    pub path: String,
    pub added_at: i64,
    pub last_scan: Option<i64>,
    pub assets: i64,
    pub missing: i64,
    pub errors: i64,
    pub bytes: i64,
    pub issues: i64,
    pub available: bool,
}

pub fn libraries(c: &Connection) -> Result<Vec<Library>> {
    let mut st = c.prepare(
        "SELECT l.id, l.path, l.added_at, l.last_scan,
          (SELECT COUNT(*) FROM assets a WHERE a.library_id=l.id AND a.status!='missing'),
          (SELECT COUNT(*) FROM assets a WHERE a.library_id=l.id AND a.status='missing'),
          (SELECT COUNT(*) FROM assets a WHERE a.library_id=l.id AND a.status IN ('error','unreadable')),
          (SELECT COALESCE(SUM(size),0) FROM assets a WHERE a.library_id=l.id AND a.status!='missing'),
          (SELECT COUNT(*) FROM issues i WHERE i.library_id=l.id)
         FROM libraries l ORDER BY l.path",
    )?;
    let rows = st.query_map([], |r| {
        let path: String = r.get(1)?;
        Ok(Library {
            id: r.get(0)?,
            available: Path::new(&path).is_dir(),
            path,
            added_at: r.get(2)?,
            last_scan: r.get(3)?,
            assets: r.get(4)?,
            missing: r.get(5)?,
            errors: r.get(6)?,
            bytes: r.get(7)?,
            issues: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

#[derive(Debug, Clone, Serialize)]
pub struct Asset {
    pub id: i64,
    pub library_id: i64,
    pub path: String,
    pub rel: String,
    pub name: String,
    pub ext: String,
    pub kind: String,
    pub format: String,
    pub size: i64,
    pub mtime: i64,
    pub hash: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration_ms: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub vertices: Option<i64>,
    pub triangles: Option<i64>,
    pub rating: i64,
    pub texture: bool,
    pub texture_auto: bool,
    pub texture_manual: Option<bool>,
    pub tags: Vec<String>,
    pub duplicates: i64,
}

const COLS: &str = "a.id, a.library_id, a.path, a.rel, a.name, a.ext, a.kind, a.format, a.size, a.mtime, a.hash, a.status, a.error,
 a.width, a.height, a.duration_ms, a.sample_rate, a.channels, a.vertices, a.triangles, a.rating, a.auto_texture, a.texture_override,
 (SELECT group_concat(tag, char(31)) FROM (SELECT tag FROM tags WHERE asset_id=a.id ORDER BY tag)),
 CASE WHEN a.hash IS NULL OR a.status='missing' THEN 0 ELSE (SELECT COUNT(*) FROM assets d WHERE d.hash=a.hash AND d.status!='missing') - 1 END";

fn asset_row(r: &Row) -> rusqlite::Result<Asset> {
    let auto: i64 = r.get(21)?;
    let manual: Option<i64> = r.get(22)?;
    let tags: Option<String> = r.get(23)?;
    Ok(Asset {
        id: r.get(0)?,
        library_id: r.get(1)?,
        path: r.get(2)?,
        rel: r.get(3)?,
        name: r.get(4)?,
        ext: r.get(5)?,
        kind: r.get(6)?,
        format: r.get(7)?,
        size: r.get(8)?,
        mtime: r.get(9)?,
        hash: r.get(10)?,
        status: r.get(11)?,
        error: r.get(12)?,
        width: r.get(13)?,
        height: r.get(14)?,
        duration_ms: r.get(15)?,
        sample_rate: r.get(16)?,
        channels: r.get(17)?,
        vertices: r.get(18)?,
        triangles: r.get(19)?,
        rating: r.get(20)?,
        texture: manual.unwrap_or(auto) != 0,
        texture_auto: auto != 0,
        texture_manual: manual.map(|m| m != 0),
        tags: tags
            .map(|t| t.split(SEP).map(str::to_string).collect())
            .unwrap_or_default(),
        duplicates: r.get(24)?,
    })
}

pub fn asset(c: &Connection, id: i64) -> Result<Asset> {
    c.query_row(
        &format!("SELECT {COLS} FROM assets a WHERE a.id=?1"),
        [id],
        asset_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("asset", id))
}

pub fn assets(c: &Connection, ids: &[i64]) -> Result<Vec<Asset>> {
    let mut st = c.prepare_cached(&format!("SELECT {COLS} FROM assets a WHERE a.id=?1"))?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        out.extend(st.query_row([id], asset_row).optional()?);
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Query {
    pub q: String,
    pub kind: Option<String>,
    pub format: Option<String>,
    pub library_id: Option<i64>,
    pub folder: Option<String>,
    pub collection_id: Option<i64>,
    pub project_id: Option<i64>,
    pub tag: Option<String>,
    pub status: Option<String>,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
    pub min_width: Option<i64>,
    pub min_height: Option<i64>,
    pub max_width: Option<i64>,
    pub max_height: Option<i64>,
    pub min_rating: Option<i64>,
    pub texture: Option<bool>,
    pub color: Option<String>,
    pub duplicates: bool,
    pub sort: Option<String>,
    pub desc: bool,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub total: i64,
    pub items: Vec<Asset>,
}

pub fn fts_query(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

pub fn search(c: &Connection, q: &Query) -> Result<Page> {
    let mut wh: Vec<String> = Vec::new();
    let mut ps: Vec<Sql> = Vec::new();
    let mut free = Vec::new();
    let mut kind = q.kind.clone();
    let mut format = q.format.clone();
    let mut tag = q.tag.clone();
    let mut texture = q.texture;
    let mut color = q.color.clone();
    for tok in q.q.split_whitespace() {
        match tok.split_once(':') {
            Some(("tag", v)) if !v.is_empty() => tag = Some(v.to_string()),
            Some(("color" | "colour" | "farbe", v)) if !v.is_empty() => color = Some(v.to_string()),
            Some(("type", "texture")) => texture = Some(true),
            Some(("type", v)) if !v.is_empty() => kind = Some(v.to_string()),
            Some(("ext", v)) | Some(("format", v)) if !v.is_empty() => {
                format = Some(match v.to_ascii_lowercase().as_str() {
                    "jpg" => "jpeg".into(),
                    "tif" => "tiff".into(),
                    o => o.to_string(),
                })
            }
            _ => free.push(tok),
        }
    }
    if let Some(f) = fts_query(&free.join(" ")) {
        wh.push("a.id IN (SELECT rowid FROM asset_fts WHERE asset_fts MATCH ?)".into());
        ps.push(Sql::Text(f));
    }
    let mut eq = |col: &str, v: Sql| {
        wh.push(format!("{col} = ?"));
        ps.push(v);
    };
    if let Some(k) = kind.filter(|k| !k.is_empty()) {
        eq("a.kind", Sql::Text(k));
    }
    if let Some(f) = format.filter(|k| !k.is_empty()) {
        eq("a.format", Sql::Text(f));
    }
    if let Some(l) = q.library_id {
        eq("a.library_id", Sql::Integer(l));
    }
    match q.status.as_deref() {
        Some("all") => {}
        Some(s @ ("missing" | "ok")) => eq("a.status", Sql::Text(s.into())),
        Some("problems") => wh.push("a.status IN ('error','unreadable')".into()),
        _ => wh.push("a.status != 'missing'".into()),
    }
    if let Some(f) = q.folder.as_ref().filter(|f| !f.is_empty()) {
        let prefix = format!("{}/", f.trim_end_matches('/'));
        wh.push("substr(a.rel, 1, ?) = ?".into());
        ps.push(Sql::Integer(prefix.chars().count() as i64));
        ps.push(Sql::Text(prefix));
    }
    if let Some(id) = q.collection_id {
        wh.push("a.id IN (SELECT asset_id FROM collection_assets WHERE collection_id = ?)".into());
        ps.push(Sql::Integer(id));
    }
    if let Some(id) = q.project_id {
        wh.push("a.id IN (SELECT asset_id FROM project_assets WHERE project_id = ?)".into());
        ps.push(Sql::Integer(id));
    }
    if let Some(t) = tag.filter(|t| !t.is_empty()) {
        wh.push("a.id IN (SELECT asset_id FROM tags WHERE tag = ?)".into());
        ps.push(Sql::Text(t));
    }
    let mut cmp = |expr: &str, op: &str, v: Option<i64>| {
        if let Some(v) = v {
            wh.push(format!("{expr} {op} ?"));
            ps.push(Sql::Integer(v));
        }
    };
    cmp("a.size", ">=", q.min_size);
    cmp("a.size", "<=", q.max_size);
    cmp("a.width", ">=", q.min_width);
    cmp("a.height", ">=", q.min_height);
    cmp("a.width", "<=", q.max_width);
    cmp("a.height", "<=", q.max_height);
    cmp("a.rating", ">=", q.min_rating);
    if let Some(t) = texture {
        wh.push(format!(
            "COALESCE(a.texture_override, a.auto_texture) = {}",
            i64::from(t)
        ));
    }
    if let Some(v) = color.filter(|v| !v.is_empty()) {
        wh.push("a.hash IN (SELECT hash FROM image_colors WHERE name = ?)".into());
        ps.push(Sql::Text(
            crate::similar::color_key(&v).unwrap_or_default().into(),
        ));
    }
    if q.duplicates {
        wh.push("a.hash IS NOT NULL AND a.hash IN (SELECT hash FROM assets WHERE hash IS NOT NULL AND status != 'missing' GROUP BY hash HAVING COUNT(*) > 1)".into());
    }
    let wsql = if wh.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", wh.join(" AND "))
    };
    let total: i64 = c.query_row(
        &format!("SELECT COUNT(*) FROM assets a {wsql}"),
        params_from_iter(ps.iter()),
        |r| r.get(0),
    )?;
    let order = match q.sort.as_deref() {
        Some("size") => "a.size",
        Some("mtime") => "a.mtime",
        Some("rating") => "a.rating",
        Some("kind") => "a.kind, a.format",
        Some("path") => "a.path",
        Some("dimensions") => "COALESCE(a.width * a.height, -1)",
        Some("hash") => "a.hash",
        _ => "a.name COLLATE NOCASE",
    };
    let dir = if q.desc { "DESC" } else { "ASC" };
    let limit = q.limit.unwrap_or(500).clamp(1, 20_000);
    let offset = q.offset.unwrap_or(0).max(0);
    let mut st = c.prepare(&format!(
        "SELECT {COLS} FROM assets a {wsql} ORDER BY {order} {dir}, a.path ASC LIMIT {limit} OFFSET {offset}"
    ))?;
    let items = st
        .query_map(params_from_iter(ps.iter()), asset_row)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(Page { total, items })
}

pub fn fts_update(c: &Connection, id: i64) -> Result<()> {
    c.execute("DELETE FROM asset_fts WHERE rowid = ?1", [id])?;
    c.execute(
        "INSERT INTO asset_fts(rowid, name, path, tags, fields)
         SELECT a.id, a.name, a.rel, COALESCE((SELECT group_concat(tag, ' ') FROM tags WHERE asset_id=a.id), ''), a.fields
         FROM assets a WHERE a.id = ?1",
        [id],
    )?;
    Ok(())
}

pub fn clean_tag(t: &str) -> Result<String> {
    let t = t.trim();
    if t.is_empty() {
        return Err(Error::required("tag"));
    }
    if t.chars().count() > 64 {
        return Err(Error::new("too_long", "tag is longer than 64 characters")
            .with("field", "tag")
            .with("max", 64));
    }
    if t.chars().any(|c| c.is_control()) {
        return Err(
            Error::new("control_chars", "tag contains control characters").with("field", "tag"),
        );
    }
    Ok(t.to_string())
}

pub fn set_tags(c: &mut Connection, ids: &[i64], add: &[String], remove: &[String]) -> Result<()> {
    let add: Vec<String> = add.iter().map(|t| clean_tag(t)).collect::<Result<_>>()?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for id in ids {
        let n: i64 = tx.query_row("SELECT COUNT(*) FROM assets WHERE id=?1", [id], |r| {
            r.get(0)
        })?;
        if n == 0 {
            return Err(Error::not_found("asset", id));
        }
        for t in &add {
            tx.execute(
                "INSERT OR IGNORE INTO tags(asset_id, tag) VALUES(?1, ?2)",
                params![id, t],
            )?;
        }
        for t in remove {
            tx.execute(
                "DELETE FROM tags WHERE asset_id=?1 AND tag=?2",
                params![id, t.trim()],
            )?;
        }
        fts_update(&tx, *id)?;
    }
    tx.commit()?;
    Ok(())
}

pub fn all_tags(c: &Connection) -> Result<Vec<(String, i64)>> {
    let mut st = c.prepare(
        "SELECT t.tag, COUNT(*) FROM tags t JOIN assets a ON a.id=t.asset_id WHERE a.status != 'missing' GROUP BY t.tag COLLATE NOCASE ORDER BY t.tag COLLATE NOCASE",
    )?;
    let r = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub count: i64,
}

fn group_table(kind: &str) -> Result<(&'static str, &'static str, &'static str)> {
    match kind {
        "collection" => Ok(("collections", "collection_assets", "collection_id")),
        "project" => Ok(("projects", "project_assets", "project_id")),
        _ => Err(Error::invalid("kind", "kind must be collection or project")),
    }
}

pub fn groups(c: &Connection, kind: &str) -> Result<Vec<Group>> {
    let (t, l, k) = group_table(kind)?;
    let mut st = c.prepare(&format!(
        "SELECT g.id, g.name, g.created_at, (SELECT COUNT(*) FROM {l} x WHERE x.{k}=g.id) FROM {t} g ORDER BY g.name COLLATE NOCASE"
    ))?;
    let r = st
        .query_map([], |r| {
            Ok(Group {
                id: r.get(0)?,
                name: r.get(1)?,
                created_at: r.get(2)?,
                count: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

pub fn clean_name(n: &str) -> Result<String> {
    let n = n.trim();
    if n.is_empty() {
        return Err(Error::required("name"));
    }
    if n.chars().count() > 120 {
        return Err(Error::new("too_long", "name is longer than 120 characters")
            .with("field", "name")
            .with("max", 120));
    }
    if n.chars().any(|c| c.is_control()) {
        return Err(
            Error::new("control_chars", "name contains control characters").with("field", "name"),
        );
    }
    Ok(n.to_string())
}

pub fn create_group(c: &Connection, kind: &str, name: &str) -> Result<i64> {
    let (t, _, _) = group_table(kind)?;
    let name = clean_name(name)?;
    let exists: Option<i64> = c
        .query_row(
            &format!("SELECT id FROM {t} WHERE name = ?1"),
            [&name],
            |r| r.get(0),
        )
        .optional()?;
    if exists.is_some() {
        return Err(
            Error::new("duplicate_name", format!("{name} already exists")).with("name", name),
        );
    }
    c.execute(
        &format!("INSERT INTO {t}(name, created_at) VALUES(?1, ?2)"),
        params![name, now_ms()],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn rename_group(c: &Connection, kind: &str, id: i64, name: &str) -> Result<()> {
    let (t, _, _) = group_table(kind)?;
    let name = clean_name(name)?;
    let clash: Option<i64> = c
        .query_row(
            &format!("SELECT id FROM {t} WHERE name = ?1 AND id != ?2"),
            params![name, id],
            |r| r.get(0),
        )
        .optional()?;
    if clash.is_some() {
        return Err(
            Error::new("duplicate_name", format!("{name} already exists")).with("name", name),
        );
    }
    if c.execute(
        &format!("UPDATE {t} SET name=?1 WHERE id=?2"),
        params![name, id],
    )? == 0
    {
        return Err(Error::not_found(kind, id));
    }
    Ok(())
}

pub fn delete_group(c: &Connection, kind: &str, id: i64) -> Result<()> {
    let (t, _, _) = group_table(kind)?;
    if c.execute(&format!("DELETE FROM {t} WHERE id=?1"), [id])? == 0 {
        return Err(Error::not_found(kind, id));
    }
    Ok(())
}

pub fn link(c: &mut Connection, kind: &str, id: i64, ids: &[i64], add: bool) -> Result<usize> {
    let (t, l, k) = group_table(kind)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let n: i64 = tx.query_row(
        &format!("SELECT COUNT(*) FROM {t} WHERE id=?1"),
        [id],
        |r| r.get(0),
    )?;
    if n == 0 {
        return Err(Error::not_found(kind, id));
    }
    let mut changed = 0;
    for a in ids {
        changed += if add {
            tx.execute(
                &format!("INSERT OR IGNORE INTO {l}({k}, asset_id, added_at) SELECT ?1, id, ?3 FROM assets WHERE id=?2"),
                params![id, a, now_ms()],
            )?
        } else {
            tx.execute(
                &format!("DELETE FROM {l} WHERE {k}=?1 AND asset_id=?2"),
                params![id, a],
            )?
        };
    }
    tx.commit()?;
    Ok(changed)
}

pub fn asset_groups(c: &Connection, kind: &str, asset: i64) -> Result<Vec<Group>> {
    let (t, l, k) = group_table(kind)?;
    let mut st = c.prepare(&format!(
        "SELECT g.id, g.name, g.created_at, (SELECT COUNT(*) FROM {l} y WHERE y.{k}=g.id) FROM {t} g JOIN {l} x ON x.{k}=g.id WHERE x.asset_id=?1 ORDER BY g.name COLLATE NOCASE"
    ))?;
    let r = st
        .query_map([asset], |r| {
            Ok(Group {
                id: r.get(0)?,
                name: r.get(1)?,
                created_at: r.get(2)?,
                count: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

#[derive(Debug, Clone, Serialize)]
pub struct DupGroup {
    pub hash: String,
    pub size: i64,
    pub count: i64,
    pub wasted: i64,
    pub names: Vec<String>,
}

pub fn duplicate_groups(c: &Connection) -> Result<Vec<DupGroup>> {
    let mut st = c.prepare(
        "SELECT hash, MAX(size), COUNT(*), group_concat(name, char(31)) FROM assets
         WHERE hash IS NOT NULL AND status != 'missing' GROUP BY hash HAVING COUNT(*) > 1
         ORDER BY MAX(size) * (COUNT(*) - 1) DESC, hash",
    )?;
    let r = st
        .query_map([], |r| {
            let size: i64 = r.get(1)?;
            let count: i64 = r.get(2)?;
            let names: String = r.get(3)?;
            Ok(DupGroup {
                hash: r.get(0)?,
                size,
                count,
                wasted: size * (count - 1),
                names: names.split(SEP).map(str::to_string).collect(),
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

pub fn by_hash(c: &Connection, hash: &str) -> Result<Vec<Asset>> {
    let mut st = c.prepare(&format!(
        "SELECT {COLS} FROM assets a WHERE a.hash = ?1 AND a.status != 'missing' ORDER BY a.path"
    ))?;
    let r = st
        .query_map([hash], asset_row)?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Folder {
    pub name: String,
    pub path: String,
    pub count: i64,
    pub children: Vec<Folder>,
}

pub fn folders(c: &Connection, library: i64) -> Result<Folder> {
    let mut st = c.prepare("SELECT rel FROM assets WHERE library_id=?1 AND status != 'missing'")?;
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut total = 0;
    for rel in st.query_map([library], |r| r.get::<_, String>(0))? {
        let rel = rel?;
        total += 1;
        let parts: Vec<&str> = rel.split('/').collect();
        for i in 1..parts.len() {
            *counts.entry(parts[..i].join("/")).or_default() += 1;
        }
    }
    fn build(prefix: &str, counts: &BTreeMap<String, i64>) -> Vec<Folder> {
        counts
            .iter()
            .filter(|(k, _)| match prefix {
                "" => !k.contains('/'),
                p => k
                    .strip_prefix(p)
                    .and_then(|r| r.strip_prefix('/'))
                    .is_some_and(|r| !r.contains('/')),
            })
            .map(|(k, v)| Folder {
                name: k.rsplit('/').next().unwrap_or(k).to_string(),
                path: k.clone(),
                count: *v,
                children: build(k, counts),
            })
            .collect()
    }
    Ok(Folder {
        name: String::new(),
        path: String::new(),
        count: total,
        children: build("", &counts),
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub library_id: i64,
    pub path: String,
    pub code: String,
    pub message: String,
    pub at: i64,
}

pub fn issues(c: &Connection, library: Option<i64>) -> Result<Vec<Issue>> {
    let mut st = c.prepare(
        "SELECT library_id, path, code, message, at FROM issues WHERE (?1 IS NULL OR library_id = ?1) ORDER BY path LIMIT 5000",
    )?;
    let r = st
        .query_map([library], |r| {
            Ok(Issue {
                library_id: r.get(0)?,
                path: r.get(1)?,
                code: r.get(2)?,
                message: r.get(3)?,
                at: r.get(4)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanRecord {
    pub id: i64,
    pub library_id: Option<i64>,
    pub started: i64,
    pub finished: Option<i64>,
    pub state: String,
    pub files: i64,
    pub new: i64,
    pub changed: i64,
    pub unchanged: i64,
    pub missing: i64,
    pub errors: i64,
    pub hashed_bytes: i64,
}

pub fn last_scans(c: &Connection, n: i64) -> Result<Vec<ScanRecord>> {
    let mut st = c.prepare(
        "SELECT id, library_id, started, finished, state, files, new, changed, unchanged, missing, errors, hashed_bytes FROM scans ORDER BY id DESC LIMIT ?1",
    )?;
    let r = st
        .query_map([n], |r| {
            Ok(ScanRecord {
                id: r.get(0)?,
                library_id: r.get(1)?,
                started: r.get(2)?,
                finished: r.get(3)?,
                state: r.get(4)?,
                files: r.get(5)?,
                new: r.get(6)?,
                changed: r.get(7)?,
                unchanged: r.get(8)?,
                missing: r.get(9)?,
                errors: r.get(10)?,
                hashed_bytes: r.get(11)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

pub fn asset_meta(c: &Connection, id: i64) -> Result<(Value, String, String, String)> {
    c.query_row(
        "SELECT meta, licence, source_url, attribution FROM assets WHERE id=?1",
        [id],
        |r| {
            let m: String = r.get(0)?;
            Ok((
                serde_json::from_str(&m).unwrap_or(Value::Null),
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
            ))
        },
    )
    .optional()?
    .ok_or_else(|| Error::not_found("asset", id))
}
