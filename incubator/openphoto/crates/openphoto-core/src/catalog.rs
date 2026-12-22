use crate::edit::Edit;
use crate::meta::Exif;
use crate::xmp::Sidecar;
use crate::{now_ms, Error, Result};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SCHEMA: i64 = 1;
pub const MAX_TEXT: usize = 2000;
pub const LABELS: [&str; 6] = ["", "red", "yellow", "green", "blue", "purple"];

const DDL: &str = "
CREATE TABLE IF NOT EXISTS folders(id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, recursive INTEGER NOT NULL, added_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS files(id INTEGER PRIMARY KEY, folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  path TEXT UNIQUE NOT NULL, name TEXT NOT NULL, ext TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL,
  width INTEGER NOT NULL, height INTEGER NOT NULL, raw INTEGER NOT NULL, bits INTEGER NOT NULL,
  captured TEXT, make TEXT, model TEXT, lens TEXT, exposure TEXT, fnumber REAL, iso INTEGER, focal REAL,
  gps_lat REAL, gps_lon REAL, artist TEXT, copyright TEXT, exif TEXT NOT NULL, imported_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS photos(id INTEGER PRIMARY KEY, file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  copy_name TEXT, rating INTEGER NOT NULL DEFAULT 0, label TEXT NOT NULL DEFAULT '', flag INTEGER NOT NULL DEFAULT 0,
  title TEXT NOT NULL DEFAULT '', caption TEXT NOT NULL DEFAULT '', edit TEXT, history_pos INTEGER NOT NULL DEFAULT 0,
  edited_at INTEGER, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS keywords(photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE, keyword TEXT NOT NULL,
  PRIMARY KEY(photo_id, keyword));
CREATE TABLE IF NOT EXISTS collections(id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS collection_items(collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE, PRIMARY KEY(collection_id, photo_id));
CREATE TABLE IF NOT EXISTS history(photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE, seq INTEGER NOT NULL,
  at INTEGER NOT NULL, label TEXT NOT NULL, edit TEXT NOT NULL, PRIMARY KEY(photo_id, seq));
CREATE TABLE IF NOT EXISTS presets(id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, groups TEXT NOT NULL, edit TEXT NOT NULL,
  created_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS photos_file ON photos(file_id);
CREATE INDEX IF NOT EXISTS files_folder ON files(folder_id);
";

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
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(10))?;
    c.pragma_update(None, "foreign_keys", "ON")?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    let v: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if v > SCHEMA {
        return Err(Error::new(
            "catalog_newer",
            "the catalogue was written by a newer OpenPhoto",
        )
        .with("path", path.display().to_string()));
    }
    c.execute_batch(DDL)?;
    c.pragma_update(None, "user_version", SCHEMA)?;
    Ok(c)
}

#[derive(Serialize, Clone, Debug)]
pub struct Folder {
    pub id: i64,
    pub path: String,
    pub recursive: bool,
    pub added_at: i64,
    pub photos: i64,
    pub online: bool,
}

pub fn folders(c: &Connection) -> Result<Vec<Folder>> {
    let mut s = c.prepare(
        "SELECT f.id, f.path, f.recursive, f.added_at,
           (SELECT COUNT(*) FROM photos p JOIN files x ON x.id = p.file_id WHERE x.folder_id = f.id)
         FROM folders f ORDER BY f.path",
    )?;
    let rows = s
        .query_map([], |r| {
            let path: String = r.get(1)?;
            Ok(Folder {
                id: r.get(0)?,
                online: Path::new(&path).is_dir(),
                path,
                recursive: r.get::<_, i64>(2)? != 0,
                added_at: r.get(3)?,
                photos: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn original_paths(c: &Connection) -> Result<Vec<String>> {
    let mut st = c.prepare("SELECT path FROM files").map_err(Error::db)?;
    let rows = st
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(Error::db)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Error::db)?;
    Ok(rows)
}

pub fn folder_id(c: &Connection, path: &str, recursive: bool) -> Result<i64> {
    if let Some(id) = c
        .query_row("SELECT id FROM folders WHERE path = ?1", [path], |r| {
            r.get(0)
        })
        .optional()?
    {
        c.execute(
            "UPDATE folders SET recursive = ?2 WHERE id = ?1",
            params![id, recursive as i64],
        )?;
        return Ok(id);
    }
    c.execute(
        "INSERT INTO folders(path, recursive, added_at) VALUES (?1, ?2, ?3)",
        params![path, recursive as i64, now_ms()],
    )?;
    Ok(c.last_insert_rowid())
}

pub struct NewFile<'a> {
    pub folder_id: i64,
    pub path: &'a str,
    pub name: &'a str,
    pub ext: &'a str,
    pub size: i64,
    pub mtime: i64,
    pub width: i64,
    pub height: i64,
    pub raw: bool,
    pub bits: i64,
    pub exif: Option<&'a Exif>,
}

pub fn file_known(c: &Connection, path: &str) -> Result<bool> {
    Ok(
        c.query_row("SELECT 1 FROM files WHERE path = ?1", [path], |_| Ok(()))
            .optional()?
            .is_some(),
    )
}

pub fn insert_file(c: &Connection, f: &NewFile) -> Result<i64> {
    let ex = f.exif.cloned().unwrap_or_default();
    let exif_json = serde_json::to_string(&ex.fields).unwrap_or_else(|_| "[]".into());
    c.execute(
        "INSERT INTO files(folder_id, path, name, ext, size, mtime, width, height, raw, bits, captured, make, model, lens,
           exposure, fnumber, iso, focal, gps_lat, gps_lon, artist, copyright, exif, imported_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)",
        params![
            f.folder_id, f.path, f.name, f.ext, f.size, f.mtime, f.width, f.height, f.raw as i64, f.bits,
            ex.captured, ex.make, ex.model, ex.lens, ex.exposure, ex.fnumber, ex.iso, ex.focal, ex.gps_lat,
            ex.gps_lon, ex.artist, ex.copyright, exif_json, now_ms()
        ],
    )?;
    let file_id = c.last_insert_rowid();
    c.execute(
        "INSERT INTO photos(file_id, caption, created_at) VALUES (?1, ?2, ?3)",
        params![file_id, ex.description.unwrap_or_default(), now_ms()],
    )?;
    Ok(c.last_insert_rowid())
}

#[derive(Serialize, Clone, Debug)]
pub struct Photo {
    pub id: i64,
    pub file_id: i64,
    pub folder_id: i64,
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size: i64,
    pub mtime: i64,
    pub width: i64,
    pub height: i64,
    pub raw: bool,
    pub bits: i64,
    pub captured: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub exposure: Option<String>,
    pub fnumber: Option<f64>,
    pub iso: Option<i64>,
    pub focal: Option<f64>,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    pub artist: Option<String>,
    pub copyright: Option<String>,
    pub copy_name: Option<String>,
    pub rating: i64,
    pub label: String,
    pub flag: i64,
    pub title: String,
    pub caption: String,
    pub edited: bool,
    pub edited_at: Option<i64>,
    pub imported_at: i64,
    pub keywords: Vec<String>,
}

const PHOTO_COLS: &str = "p.id, p.file_id, f.folder_id, f.path, f.name, f.ext, f.size, f.mtime, f.width, f.height, f.raw, f.bits,
  f.captured, f.make, f.model, f.lens, f.exposure, f.fnumber, f.iso, f.focal, f.gps_lat, f.gps_lon, f.artist, f.copyright,
  p.copy_name, p.rating, p.label, p.flag, p.title, p.caption, p.edit IS NOT NULL, p.edited_at, f.imported_at,
  (SELECT group_concat(keyword, char(31)) FROM (SELECT keyword FROM keywords k WHERE k.photo_id = p.id ORDER BY keyword COLLATE NOCASE))";

fn photo_row(r: &Row) -> rusqlite::Result<Photo> {
    let kw: Option<String> = r.get(33)?;
    Ok(Photo {
        id: r.get(0)?,
        file_id: r.get(1)?,
        folder_id: r.get(2)?,
        path: r.get(3)?,
        name: r.get(4)?,
        ext: r.get(5)?,
        size: r.get(6)?,
        mtime: r.get(7)?,
        width: r.get(8)?,
        height: r.get(9)?,
        raw: r.get::<_, i64>(10)? != 0,
        bits: r.get(11)?,
        captured: r.get(12)?,
        make: r.get(13)?,
        model: r.get(14)?,
        lens: r.get(15)?,
        exposure: r.get(16)?,
        fnumber: r.get(17)?,
        iso: r.get(18)?,
        focal: r.get(19)?,
        gps_lat: r.get(20)?,
        gps_lon: r.get(21)?,
        artist: r.get(22)?,
        copyright: r.get(23)?,
        copy_name: r.get(24)?,
        rating: r.get(25)?,
        label: r.get(26)?,
        flag: r.get(27)?,
        title: r.get(28)?,
        caption: r.get(29)?,
        edited: r.get::<_, i64>(30)? != 0,
        edited_at: r.get(31)?,
        imported_at: r.get(32)?,
        keywords: kw
            .map(|s| s.split('\u{1f}').map(String::from).collect())
            .unwrap_or_default(),
    })
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Filter {
    pub folder: Option<i64>,
    pub collection: Option<i64>,
    pub q: Option<String>,
    pub min_rating: Option<i64>,
    pub label: Option<String>,
    pub flag: Option<i64>,
    pub keyword: Option<String>,
    pub edited: Option<bool>,
    pub raw: Option<bool>,
    pub sort: Option<String>,
    pub desc: bool,
}

pub fn photos(c: &Connection, f: &Filter) -> Result<Vec<Photo>> {
    let mut sql =
        format!("SELECT {PHOTO_COLS} FROM photos p JOIN files f ON f.id = p.file_id WHERE 1");
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    use rusqlite::types::Value as V;
    if let Some(x) = f.folder {
        sql += " AND f.folder_id = ?";
        args.push(V::Integer(x));
    }
    if let Some(x) = f.collection {
        sql += " AND p.id IN (SELECT photo_id FROM collection_items WHERE collection_id = ?)";
        args.push(V::Integer(x));
    }
    if let Some(x) = f.min_rating.filter(|x| *x > 0) {
        sql += " AND p.rating >= ?";
        args.push(V::Integer(x));
    }
    if let Some(x) = f.label.as_ref().filter(|x| !x.is_empty()) {
        if x == "none" {
            sql += " AND p.label = ''";
        } else {
            sql += " AND p.label = ?";
            args.push(V::Text(x.clone()));
        }
    }
    if let Some(x) = f.flag {
        sql += " AND p.flag = ?";
        args.push(V::Integer(x));
    }
    if let Some(x) = f.keyword.as_ref().filter(|x| !x.is_empty()) {
        sql += " AND p.id IN (SELECT photo_id FROM keywords WHERE keyword = ? COLLATE NOCASE)";
        args.push(V::Text(x.clone()));
    }
    if let Some(x) = f.edited {
        sql += if x {
            " AND p.edit IS NOT NULL"
        } else {
            " AND p.edit IS NULL"
        };
    }
    if let Some(x) = f.raw {
        sql += " AND f.raw = ?";
        args.push(V::Integer(x as i64));
    }
    if let Some(q) = f.q.as_ref().map(|q| q.trim()).filter(|q| !q.is_empty()) {
        for word in q.split_whitespace() {
            let like = format!(
                "%{}%",
                word.replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_")
            );
            sql += " AND (f.name LIKE ? ESCAPE '\\' OR p.caption LIKE ? ESCAPE '\\' OR p.title LIKE ? ESCAPE '\\'
              OR IFNULL(f.make, '') || ' ' || IFNULL(f.model, '') || ' ' || IFNULL(f.lens, '') LIKE ? ESCAPE '\\'
              OR IFNULL(p.copy_name, '') LIKE ? ESCAPE '\\'
              OR p.id IN (SELECT photo_id FROM keywords WHERE keyword LIKE ? ESCAPE '\\'))";
            for _ in 0..6 {
                args.push(V::Text(like.clone()));
            }
        }
    }
    let order = match f.sort.as_deref() {
        Some("name") => "f.name COLLATE NOCASE",
        Some("rating") => "p.rating",
        Some("imported") => "f.imported_at",
        Some("edited") => "IFNULL(p.edited_at, 0)",
        _ => "IFNULL(f.captured, '9999')",
    };
    let dir = if f.desc { "DESC" } else { "ASC" };
    sql += &format!(" ORDER BY {order} {dir}, f.name COLLATE NOCASE, p.id");
    let mut s = c.prepare(&sql)?;
    let rows = s
        .query_map(params_from_iter(args), photo_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn photo(c: &Connection, id: i64) -> Result<Photo> {
    c.query_row(
        &format!(
            "SELECT {PHOTO_COLS} FROM photos p JOIN files f ON f.id = p.file_id WHERE p.id = ?1"
        ),
        [id],
        photo_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("photo", id))
}

pub fn exif_fields(c: &Connection, file_id: i64) -> Result<Vec<(String, String)>> {
    let s: String = c.query_row("SELECT exif FROM files WHERE id = ?1", [file_id], |r| {
        r.get(0)
    })?;
    Ok(serde_json::from_str(&s).unwrap_or_default())
}

pub fn edit(c: &Connection, id: i64) -> Result<Edit> {
    let s: Option<Option<String>> = c
        .query_row("SELECT edit FROM photos WHERE id = ?1", [id], |r| r.get(0))
        .optional()?;
    match s {
        None => Err(Error::not_found("photo", id)),
        Some(None) => Ok(Edit::default()),
        Some(Some(s)) => serde_json::from_str(&s)
            .map_err(|e| Error::new("edit_corrupt", format!("stored edit of photo {id}: {e}"))),
    }
}

fn store_edit(c: &Connection, id: i64, e: &Edit) -> Result<()> {
    let v = if e.is_default() {
        None
    } else {
        Some(serde_json::to_string(e).unwrap_or_default())
    };
    c.execute(
        "UPDATE photos SET edit = ?2, edited_at = ?3 WHERE id = ?1",
        params![id, v, now_ms()],
    )?;
    Ok(())
}

#[derive(Serialize, Clone, Debug)]
pub struct Step {
    pub seq: i64,
    pub at: i64,
    pub label: String,
}

pub fn history(c: &Connection, id: i64) -> Result<(Vec<Step>, i64)> {
    let pos: i64 = c
        .query_row("SELECT history_pos FROM photos WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| Error::not_found("photo", id))?;
    let mut s = c.prepare("SELECT seq, at, label FROM history WHERE photo_id = ?1 ORDER BY seq")?;
    let steps = s
        .query_map([id], |r| {
            Ok(Step {
                seq: r.get(0)?,
                at: r.get(1)?,
                label: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok((steps, pos))
}

pub fn save_edit(c: &mut Connection, id: i64, e: &Edit, label: &str) -> Result<i64> {
    let tx = c.transaction()?;
    let pos: i64 = tx
        .query_row("SELECT history_pos FROM photos WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| Error::not_found("photo", id))?;
    tx.execute(
        "DELETE FROM history WHERE photo_id = ?1 AND seq > ?2",
        params![id, pos],
    )?;
    let seq = pos + 1;
    tx.execute(
        "INSERT INTO history(photo_id, seq, at, label, edit) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            id,
            seq,
            now_ms(),
            label,
            serde_json::to_string(e).unwrap_or_default()
        ],
    )?;
    tx.execute(
        "UPDATE photos SET history_pos = ?2 WHERE id = ?1",
        params![id, seq],
    )?;
    store_edit(&tx, id, e)?;
    tx.commit()?;
    Ok(seq)
}

pub fn goto(c: &mut Connection, id: i64, seq: i64) -> Result<Edit> {
    let tx = c.transaction()?;
    let (steps, _) = history(&tx, id)?;
    let e = if seq == 0 {
        Edit::default()
    } else {
        if !steps.iter().any(|s| s.seq == seq) {
            return Err(Error::new("no_step", "there is no such history step").with("seq", seq));
        }
        let s: String = tx.query_row(
            "SELECT edit FROM history WHERE photo_id = ?1 AND seq = ?2",
            params![id, seq],
            |r| r.get(0),
        )?;
        serde_json::from_str(&s).map_err(|e| Error::new("edit_corrupt", e.to_string()))?
    };
    tx.execute(
        "UPDATE photos SET history_pos = ?2 WHERE id = ?1",
        params![id, seq],
    )?;
    store_edit(&tx, id, &e)?;
    tx.commit()?;
    Ok(e)
}

pub fn set_fields(c: &mut Connection, ids: &[i64], v: &serde_json::Value) -> Result<usize> {
    let tx = c.transaction()?;
    let mut n = 0;
    for id in ids {
        if tx
            .query_row("SELECT 1 FROM photos WHERE id = ?1", [id], |_| Ok(()))
            .optional()?
            .is_none()
        {
            return Err(Error::not_found("photo", id));
        }
        if let Some(r) = v.get("rating").filter(|x| !x.is_null()) {
            let r = r
                .as_i64()
                .filter(|r| (0..=5).contains(r))
                .ok_or_else(|| Error::invalid("rating", "rating must be 0 to 5"))?;
            tx.execute(
                "UPDATE photos SET rating = ?2 WHERE id = ?1",
                params![id, r],
            )?;
        }
        if let Some(l) = v.get("label").filter(|x| !x.is_null()) {
            let l = l
                .as_str()
                .filter(|l| LABELS.contains(l))
                .ok_or_else(|| Error::invalid("label", "unknown colour label"))?;
            tx.execute("UPDATE photos SET label = ?2 WHERE id = ?1", params![id, l])?;
        }
        if let Some(f) = v.get("flag").filter(|x| !x.is_null()) {
            let f = f
                .as_i64()
                .filter(|f| (-1..=1).contains(f))
                .ok_or_else(|| Error::invalid("flag", "flag must be -1, 0 or 1"))?;
            tx.execute("UPDATE photos SET flag = ?2 WHERE id = ?1", params![id, f])?;
        }
        for k in ["title", "caption"] {
            if let Some(t) = v.get(k).filter(|x| !x.is_null()) {
                let t = t
                    .as_str()
                    .ok_or_else(|| Error::invalid(k, format!("{k} must be text")))?;
                if t.chars().count() > MAX_TEXT {
                    return Err(Error::new("too_long", format!("{k} is too long"))
                        .with("field", k)
                        .with("max", MAX_TEXT));
                }
                tx.execute(
                    &format!("UPDATE photos SET {k} = ?2 WHERE id = ?1"),
                    params![id, t],
                )?;
            }
        }
        n += 1;
    }
    tx.commit()?;
    Ok(n)
}

pub fn apply_sidecar(c: &Connection, id: i64, s: &Sidecar) -> Result<()> {
    let flag: i64 = c
        .query_row("SELECT flag FROM photos WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::not_found("photo", id))?;
    c.execute(
        "UPDATE photos SET rating = IFNULL(?2, rating), flag = ?3, label = IFNULL(?4, label), title = IFNULL(?5, title),
           caption = IFNULL(?6, caption) WHERE id = ?1",
        params![id, s.rating, s.flag(flag), s.label, s.title, s.caption],
    )?;
    if let Some(words) = &s.keywords {
        c.execute("DELETE FROM keywords WHERE photo_id = ?1", [id])?;
        for k in words {
            c.execute(
                "INSERT INTO keywords(photo_id, keyword) VALUES (?1, ?2)",
                params![id, k],
            )?;
        }
    }
    Ok(())
}

pub fn clean_keyword(k: &str) -> Result<String> {
    let k = k.trim();
    if k.is_empty() {
        return Err(Error::required("keyword"));
    }
    if k.chars().count() > 100 || k.chars().any(|c| c.is_control()) {
        return Err(Error::invalid(
            "keyword",
            "keywords have at most 100 characters and no control characters",
        ));
    }
    Ok(k.to_string())
}

pub fn keywords_edit(
    c: &mut Connection,
    ids: &[i64],
    add: &[String],
    remove: &[String],
) -> Result<()> {
    let add = add
        .iter()
        .map(|k| clean_keyword(k))
        .collect::<Result<Vec<_>>>()?;
    let tx = c.transaction()?;
    for id in ids {
        for k in &add {
            let exists = tx
                .query_row(
                    "SELECT 1 FROM keywords WHERE photo_id = ?1 AND keyword = ?2 COLLATE NOCASE",
                    params![id, k],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if !exists {
                tx.execute(
                    "INSERT INTO keywords(photo_id, keyword) VALUES (?1, ?2)",
                    params![id, k],
                )?;
            }
        }
        for k in remove {
            tx.execute(
                "DELETE FROM keywords WHERE photo_id = ?1 AND keyword = ?2 COLLATE NOCASE",
                params![id, k.trim()],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

#[derive(Serialize, Clone, Debug)]
pub struct Count {
    pub name: String,
    pub count: i64,
}

pub fn keywords(c: &Connection) -> Result<Vec<Count>> {
    let mut s = c.prepare(
        "SELECT keyword, COUNT(*) FROM keywords GROUP BY keyword COLLATE NOCASE ORDER BY keyword COLLATE NOCASE",
    )?;
    let rows = s
        .query_map([], |r| {
            Ok(Count {
                name: r.get(0)?,
                count: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[derive(Serialize, Clone, Debug)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub photos: i64,
}

pub fn collections(c: &Connection) -> Result<Vec<Collection>> {
    let mut s = c.prepare(
        "SELECT c.id, c.name, (SELECT COUNT(*) FROM collection_items i WHERE i.collection_id = c.id)
         FROM collections c ORDER BY c.name COLLATE NOCASE",
    )?;
    let rows = s
        .query_map([], |r| {
            Ok(Collection {
                id: r.get(0)?,
                name: r.get(1)?,
                photos: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn clean_name(field: &str, n: &str) -> Result<String> {
    let n = n.trim();
    if n.is_empty() {
        return Err(Error::required(field));
    }
    if n.chars().count() > 120 || n.chars().any(|c| c.is_control()) {
        return Err(Error::invalid(
            field,
            "names have at most 120 characters and no control characters",
        ));
    }
    Ok(n.to_string())
}

fn unique(e: rusqlite::Error, field: &str, name: &str) -> Error {
    match e {
        rusqlite::Error::SqliteFailure(f, _)
            if f.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Error::new("duplicate_name", format!("{name} already exists"))
                .with("field", field)
                .with("name", name)
        }
        e => Error::db(e),
    }
}

pub fn create_collection(c: &Connection, name: &str) -> Result<i64> {
    let name = clean_name("name", name)?;
    c.execute(
        "INSERT INTO collections(name, created_at) VALUES (?1, ?2)",
        params![name, now_ms()],
    )
    .map_err(|e| unique(e, "name", &name))?;
    Ok(c.last_insert_rowid())
}

pub fn rename_collection(c: &Connection, id: i64, name: &str) -> Result<()> {
    let name = clean_name("name", name)?;
    let n = c
        .execute(
            "UPDATE collections SET name = ?2 WHERE id = ?1",
            params![id, name],
        )
        .map_err(|e| unique(e, "name", &name))?;
    if n == 0 {
        return Err(Error::not_found("collection", id));
    }
    Ok(())
}

pub fn delete_collection(c: &Connection, id: i64) -> Result<()> {
    if c.execute("DELETE FROM collections WHERE id = ?1", [id])? == 0 {
        return Err(Error::not_found("collection", id));
    }
    Ok(())
}

pub fn collection_items(c: &mut Connection, id: i64, ids: &[i64], add: bool) -> Result<()> {
    let tx = c.transaction()?;
    if tx
        .query_row("SELECT 1 FROM collections WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_none()
    {
        return Err(Error::not_found("collection", id));
    }
    for p in ids {
        if add {
            tx.execute(
                "INSERT OR IGNORE INTO collection_items(collection_id, photo_id) VALUES (?1, ?2)",
                params![id, p],
            )
            .map_err(|_| Error::not_found("photo", p))?;
        } else {
            tx.execute(
                "DELETE FROM collection_items WHERE collection_id = ?1 AND photo_id = ?2",
                params![id, p],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn photo_collections(c: &Connection, id: i64) -> Result<Vec<i64>> {
    let mut s = c.prepare("SELECT collection_id FROM collection_items WHERE photo_id = ?1")?;
    let rows = s
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    Ok(rows)
}

pub fn virtual_copy(c: &mut Connection, id: i64) -> Result<i64> {
    let tx = c.transaction()?;
    let (file_id, edit, rating, label, flag, title, caption): (
        i64,
        Option<String>,
        i64,
        String,
        i64,
        String,
        String,
    ) = tx
        .query_row(
            "SELECT file_id, edit, rating, label, flag, title, caption FROM photos WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| Error::not_found("photo", id))?;
    let n: i64 = tx.query_row(
        "SELECT COUNT(*) FROM photos WHERE file_id = ?1",
        [file_id],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT INTO photos(file_id, copy_name, rating, label, flag, title, caption, edit, edited_at, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![file_id, format!("Copy {n}"), rating, label, flag, title, caption, edit, now_ms()],
    )?;
    let new = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO keywords(photo_id, keyword) SELECT ?2, keyword FROM keywords WHERE photo_id = ?1",
        params![id, new],
    )?;
    if let Some(e) = &edit {
        tx.execute(
            "INSERT INTO history(photo_id, seq, at, label, edit) VALUES (?1, 1, ?2, 'virtual_copy', ?3)",
            params![new, now_ms(), e],
        )?;
        tx.execute("UPDATE photos SET history_pos = 1 WHERE id = ?1", [new])?;
    }
    tx.commit()?;
    Ok(new)
}

pub fn copies(c: &Connection, file_id: i64) -> Result<Vec<(i64, Option<String>)>> {
    let mut s = c.prepare("SELECT id, copy_name FROM photos WHERE file_id = ?1 ORDER BY id")?;
    let rows = s
        .query_map([file_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn remove_photos(c: &mut Connection, ids: &[i64]) -> Result<Vec<i64>> {
    let tx = c.transaction()?;
    let mut files = Vec::new();
    for id in ids {
        let file: Option<i64> = tx
            .query_row("SELECT file_id FROM photos WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(file) = file else { continue };
        tx.execute("DELETE FROM photos WHERE id = ?1", [id])?;
        let left: i64 = tx.query_row(
            "SELECT COUNT(*) FROM photos WHERE file_id = ?1",
            [file],
            |r| r.get(0),
        )?;
        if left == 0 {
            tx.execute("DELETE FROM files WHERE id = ?1", [file])?;
            files.push(file);
        }
    }
    tx.commit()?;
    Ok(files)
}

pub fn remove_folder(c: &Connection, id: i64) -> Result<Vec<i64>> {
    let mut s = c.prepare(
        "SELECT p.id FROM photos p JOIN files f ON f.id = p.file_id WHERE f.folder_id = ?1",
    )?;
    let ids = s
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    if c.execute("DELETE FROM folders WHERE id = ?1", [id])? == 0 {
        return Err(Error::not_found("folder", id));
    }
    Ok(ids)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: i64,
    pub name: String,
    pub groups: Vec<String>,
    pub edit: Edit,
    pub created_at: i64,
}

pub fn presets(c: &Connection) -> Result<Vec<Preset>> {
    let mut s = c.prepare(
        "SELECT id, name, groups, edit, created_at FROM presets ORDER BY name COLLATE NOCASE",
    )?;
    let rows = s
        .query_map([], |r| {
            let g: String = r.get(2)?;
            let e: String = r.get(3)?;
            Ok(Preset {
                id: r.get(0)?,
                name: r.get(1)?,
                groups: serde_json::from_str(&g).unwrap_or_default(),
                edit: serde_json::from_str(&e).unwrap_or_default(),
                created_at: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn preset(c: &Connection, id: i64) -> Result<Preset> {
    presets(c)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| Error::not_found("preset", id))
}

pub fn save_preset(c: &Connection, name: &str, groups: &[String], e: &Edit) -> Result<i64> {
    let name = clean_name("name", name)?;
    crate::edit::check_groups(groups)?;
    if groups.is_empty() {
        return Err(Error::required("groups"));
    }
    let mut keep = Edit::default();
    keep.merge(e, groups);
    c.execute(
        "INSERT INTO presets(name, groups, edit, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            name,
            serde_json::to_string(groups).unwrap_or_default(),
            serde_json::to_string(&keep).unwrap_or_default(),
            now_ms()
        ],
    )
    .map_err(|e| unique(e, "name", &name))?;
    Ok(c.last_insert_rowid())
}

pub fn delete_preset(c: &Connection, id: i64) -> Result<()> {
    if c.execute("DELETE FROM presets WHERE id = ?1", [id])? == 0 {
        return Err(Error::not_found("preset", id));
    }
    Ok(())
}

pub fn counts(c: &Connection) -> Result<serde_json::Value> {
    let q = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
    Ok(serde_json::json!({
        "all": q("SELECT COUNT(*) FROM photos")?,
        "picks": q("SELECT COUNT(*) FROM photos WHERE flag = 1")?,
        "rejects": q("SELECT COUNT(*) FROM photos WHERE flag = -1")?,
        "edited": q("SELECT COUNT(*) FROM photos WHERE edit IS NOT NULL")?,
        "raw": q("SELECT COUNT(*) FROM photos p JOIN files f ON f.id = p.file_id WHERE f.raw = 1")?,
        "files": q("SELECT COUNT(*) FROM files")?,
    }))
}
