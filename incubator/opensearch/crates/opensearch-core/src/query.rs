use crate::error::{Error, Result};
use crate::index::{now, Index};
use crate::walk::Kind;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Name,
    Path,
    Size,
    Modified,
    Ext,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub text: String,
    pub regex: bool,
    pub match_path: bool,
    pub exts: Vec<String>,
    pub kind: Option<Kind>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub after: Option<i64>,
    pub before: Option<i64>,
    pub root: Option<i64>,
    pub sort: Sort,
    pub desc: bool,
    pub offset: u32,
    pub limit: u32,
    pub content: bool,
    pub cursor: Option<Cursor>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cursor {
    pub key: serde_json::Value,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hit {
    pub path: String,
    pub dir: String,
    pub name: String,
    pub ext: String,
    pub kind: Kind,
    pub size: i64,
    pub mtime: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Results {
    pub total: u64,
    pub offset: u32,
    pub hits: Vec<Hit>,
    pub ms: u64,
    pub next: Option<Cursor>,
    pub plan: Plan,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Plan {
    #[default]
    Scan,
    Trigram,
    Content,
}

pub const MARK_START: char = '\u{2}';
pub const MARK_END: char = '\u{3}';
pub const MIN_TRIGRAM: usize = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Saved {
    pub name: String,
    pub query: Query,
}

pub(crate) fn register(conn: &Connection) -> Result<()> {
    conn.create_scalar_function(
        "regexp",
        2,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let re: Arc<regex::Regex> = ctx.get_or_create_aux(
                0,
                |vr| -> std::result::Result<_, Box<dyn std::error::Error + Send + Sync>> {
                    Ok(regex::RegexBuilder::new(vr.as_str()?)
                        .case_insensitive(true)
                        .size_limit(1 << 20)
                        .build()?)
                },
            )?;
            let text = ctx.get_raw(1).as_str().unwrap_or("");
            Ok(re.is_match(text))
        },
    )?;
    Ok(())
}

fn like_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '%' | '_' => {
                o.push('\\');
                o.push(c);
            }
            '*' => o.push('%'),
            '?' => o.push('_'),
            _ => o.push(c),
        }
    }
    o
}

fn term_pattern(term: &str) -> String {
    let p = like_escape(term);
    if term.contains('*') || term.contains('?') {
        p
    } else {
        format!("%{p}%")
    }
}

fn fts_string(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

pub(crate) fn trigram_fragments(term: &str) -> Vec<String> {
    term.split(['*', '?'])
        .filter(|f| f.chars().count() >= MIN_TRIGRAM)
        .map(str::to_string)
        .collect()
}

pub fn split_content(text: &str) -> (String, Option<String>) {
    let mut name = Vec::new();
    let mut words = text.split_whitespace();
    while let Some(w) = words.next() {
        if w.get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("content:"))
        {
            let mut rest: Vec<&str> = Vec::new();
            if w.len() > 8 {
                rest.push(&w[8..]);
            }
            rest.extend(words);
            return (name.join(" "), Some(rest.join(" ")));
        }
        name.push(w);
    }
    (name.join(" "), None)
}

pub(crate) fn content_match(words: &str) -> Option<String> {
    let parts: Vec<String> = words
        .split_whitespace()
        .filter_map(|w| {
            let (w, prefix) = match w.strip_suffix('*') {
                Some(x) => (x, true),
                None => (w, false),
            };
            if !w.chars().any(char::is_alphanumeric) {
                return None;
            }
            Some(if prefix {
                format!("{}*", fts_string(w))
            } else {
                fts_string(w)
            })
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

struct Sql {
    from: &'static str,
    filter: Vec<String>,
    values: Vec<Value>,
    plan: Plan,
    trigram: Option<String>,
}

impl Query {
    fn sort_col(&self) -> &'static str {
        match self.sort {
            Sort::Name => "lname",
            Sort::Path => "path",
            Sort::Size => "size",
            Sort::Modified => "mtime",
            Sort::Ext => "ext",
        }
    }

    fn sql(&self, use_trigram: bool) -> Result<Sql> {
        let mut w: Vec<String> = Vec::new();
        let mut v: Vec<Value> = Vec::new();
        let mut plan = Plan::Scan;
        let mut trigram = None;
        let mut from = "entries";
        let (names, content) = if self.content {
            (String::new(), Some(self.text.trim().to_string()))
        } else if self.regex {
            (self.text.trim().to_string(), None)
        } else {
            split_content(&self.text)
        };
        if let Some(m) = content.as_deref().and_then(content_match) {
            from = "entries JOIN content_fts ON content_fts.rowid = entries.id";
            w.push("content_fts MATCH ?".into());
            v.push(Value::Text(m));
            plan = Plan::Content;
        }
        let text = names.trim();
        if self.regex {
            if !text.is_empty() {
                regex::RegexBuilder::new(text)
                    .size_limit(1 << 20)
                    .build()
                    .map_err(|e| Error::Invalid(format!("regular expression: {e}")))?;
                w.push(format!(
                    "regexp(?, {})",
                    if self.match_path { "path" } else { "name" }
                ));
                v.push(Value::Text(text.into()));
            }
        } else {
            let mut phrases: Vec<String> = Vec::new();
            for term in text.split_whitespace() {
                let on_path = self.match_path || term.contains('/') || term.contains('\\');
                if on_path {
                    w.push("path LIKE ? ESCAPE '\\'".into());
                    let native = term.replace(['/', '\\'], std::path::MAIN_SEPARATOR_STR);
                    v.push(Value::Text(term_pattern(&native)));
                } else {
                    let lower = term.to_lowercase();
                    if use_trigram {
                        phrases.extend(trigram_fragments(&lower).iter().map(|f| fts_string(f)));
                    }
                    w.push("lname LIKE ? ESCAPE '\\'".into());
                    v.push(Value::Text(term_pattern(&lower)));
                }
            }
            if !phrases.is_empty() {
                let m = phrases.join(" AND ");
                w.insert(
                    0,
                    "entries.id IN (SELECT rowid FROM names_fts WHERE names_fts MATCH ?)".into(),
                );
                v.insert(0, Value::Text(m.clone()));
                trigram = Some(m);
                if plan == Plan::Scan {
                    plan = Plan::Trigram;
                }
            }
        }
        if !self.exts.is_empty() {
            let exts: Vec<String> = self
                .exts
                .iter()
                .map(|e| e.trim().trim_start_matches('.').to_lowercase())
                .filter(|e| !e.is_empty())
                .collect();
            if !exts.is_empty() {
                w.push(format!("ext IN ({})", vec!["?"; exts.len()].join(", ")));
                v.extend(exts.into_iter().map(Value::Text));
            }
        }
        if let Some(k) = self.kind {
            w.push("kind = ?".into());
            v.push(Value::Integer(k.code()));
        }
        for (cond, val) in [
            ("size >= ?", self.min_size.map(|x| x as i64)),
            ("size <= ?", self.max_size.map(|x| x as i64)),
            ("mtime >= ?", self.after),
            ("mtime < ?", self.before),
            ("root = ?", self.root),
        ] {
            if let Some(x) = val {
                w.push(cond.into());
                v.push(Value::Integer(x));
            }
        }
        Ok(Sql {
            from,
            filter: w,
            values: v,
            plan,
            trigram,
        })
    }

    fn cursor_key(&self, c: &Cursor) -> Result<Value> {
        let bad = || Error::Invalid("cursor does not match the sort order".into());
        Ok(match self.sort {
            Sort::Size | Sort::Modified => Value::Integer(c.key.as_i64().ok_or_else(bad)?),
            _ => Value::Text(c.key.as_str().ok_or_else(bad)?.to_string()),
        })
    }

    fn order(&self) -> String {
        let dir = if self.desc { "DESC" } else { "ASC" };
        format!(" ORDER BY {} {dir}, path {dir}", self.sort_col())
    }
}

fn where_sql(w: &[String]) -> String {
    if w.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", w.join(" AND "))
    }
}

impl Index {
    pub fn search(&self, q: &Query) -> Result<Results> {
        let t = Instant::now();
        let mut sql = q.sql(self.trigram)?;
        if let (Some(m), Some(cutoff)) = (&sql.trigram, self.trigram_cutoff) {
            let rows: i64 =
                self.conn
                    .query_row("SELECT COALESCE(MAX(id), 0) FROM entries", [], |r| r.get(0))?;
            let most = rows / cutoff.max(1) as i64 + 1;
            let hits: i64 = self
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM (SELECT 1 FROM names_fts WHERE names_fts MATCH ?1 LIMIT ?2)",
                    params![m, most],
                    |r| r.get(0),
                )
                .map_err(Error::from_db)?;
            if hits as u64 * cutoff > rows as u64 {
                sql = q.sql(false)?;
            }
        }
        let limit = if q.limit == 0 { 200 } else { q.limit.min(5000) };
        let total: i64 = self
            .conn
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM {}{}",
                    sql.from,
                    where_sql(&sql.filter)
                ),
                rusqlite::params_from_iter(sql.values.iter()),
                |r| r.get(0),
            )
            .map_err(Error::from_db)?;
        let mut filter = sql.filter.clone();
        let mut values = sql.values.clone();
        let offset = match &q.cursor {
            Some(c) => {
                filter.push(format!(
                    "({}, path) {} (?, ?)",
                    q.sort_col(),
                    if q.desc { "<" } else { ">" }
                ));
                values.push(q.cursor_key(c)?);
                values.push(Value::Text(c.path.clone()));
                0
            }
            None => q.offset,
        };
        let snippet = if sql.plan == Plan::Content {
            "snippet(content_fts, 0, char(2), char(3), '…', 12)"
        } else {
            "NULL"
        };
        let page = format!(
            "SELECT path, dir, name, ext, kind, size, mtime, lname, {snippet} FROM {}{}{} LIMIT {limit} OFFSET {offset}",
            sql.from,
            where_sql(&filter),
            q.order(),
        );
        let mut st = self.conn.prepare_cached(&page)?;
        let mut keys: Option<(serde_json::Value, String)> = None;
        let hits = st
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                let h = Hit {
                    path: r.get(0)?,
                    dir: r.get(1)?,
                    name: r.get(2)?,
                    ext: r.get(3)?,
                    kind: Kind::from_code(r.get(4)?),
                    size: r.get(5)?,
                    mtime: r.get(6)?,
                    snippet: r.get(8)?,
                };
                let lname: String = r.get(7)?;
                Ok((h, lname))
            })
            .map_err(Error::from_db)?
            .map(|x| {
                x.map(|(h, lname)| {
                    let key = match q.sort {
                        Sort::Name => serde_json::Value::from(lname),
                        Sort::Path => serde_json::Value::from(h.path.clone()),
                        Sort::Size => serde_json::Value::from(h.size),
                        Sort::Modified => serde_json::Value::from(h.mtime),
                        Sort::Ext => serde_json::Value::from(h.ext.clone()),
                    };
                    keys = Some((key, h.path.clone()));
                    h
                })
            })
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Error::from_db)?;
        let next = if hits.len() as u32 == limit {
            keys.map(|(key, path)| Cursor { key, path })
        } else {
            None
        };
        Ok(Results {
            total: total as u64,
            offset,
            hits,
            ms: t.elapsed().as_millis() as u64,
            next,
            plan: sql.plan,
        })
    }

    pub fn remember(&self, text: &str) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO recent(text, at) VALUES (?1, ?2) ON CONFLICT(text) DO UPDATE SET at = excluded.at",
            rusqlite::params![text, now()],
        )?;
        self.conn.execute(
            "DELETE FROM recent WHERE text NOT IN (SELECT text FROM recent ORDER BY at DESC LIMIT 50)",
            [],
        )?;
        Ok(())
    }

    pub fn recent(&self) -> Result<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT text FROM recent ORDER BY at DESC, text LIMIT 50")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn clear_recent(&self) -> Result<()> {
        self.conn.execute("DELETE FROM recent", [])?;
        Ok(())
    }

    pub fn save_search(&self, name: &str, q: &Query) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Invalid("empty name".into()));
        }
        let mut q = q.clone();
        q.offset = 0;
        self.conn.execute(
            "INSERT INTO saved(name, query) VALUES (?1, ?2) ON CONFLICT(name) DO UPDATE SET query = excluded.query",
            rusqlite::params![name, serde_json::to_string(&q).map_err(|e| Error::Invalid(e.to_string()))?],
        )?;
        Ok(())
    }

    pub fn saved(&self) -> Result<Vec<Saved>> {
        let mut st = self
            .conn
            .prepare("SELECT name, query FROM saved ORDER BY name")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (name, q) = row?;
            if let Ok(query) = serde_json::from_str(&q) {
                out.push(Saved { name, query });
            }
        }
        Ok(out)
    }

    pub fn delete_saved(&self, name: &str) -> Result<()> {
        if self
            .conn
            .execute("DELETE FROM saved WHERE name = ?1", [name])?
            == 0
        {
            return Err(Error::NotFound(format!("saved search {name}")));
        }
        Ok(())
    }
}
