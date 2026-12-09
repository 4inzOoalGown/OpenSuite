use crate::error::{Error, Result};
use crate::index::{now, Index};
use crate::walk::Kind;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::Connection;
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
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Results {
    pub total: u64,
    pub offset: u32,
    pub hits: Vec<Hit>,
    pub ms: u64,
}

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

impl Query {
    fn clause(&self) -> Result<(String, Vec<Value>)> {
        let mut w: Vec<String> = Vec::new();
        let mut v: Vec<Value> = Vec::new();
        let text = self.text.trim();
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
            for term in text.split_whitespace() {
                let on_path = self.match_path || term.contains('/') || term.contains('\\');
                if on_path {
                    w.push("path LIKE ? ESCAPE '\\'".into());
                    let native = term.replace(['/', '\\'], std::path::MAIN_SEPARATOR_STR);
                    v.push(Value::Text(term_pattern(&native)));
                } else {
                    w.push("lname LIKE ? ESCAPE '\\'".into());
                    v.push(Value::Text(term_pattern(&term.to_lowercase())));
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
        let sql = if w.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", w.join(" AND "))
        };
        Ok((sql, v))
    }

    fn order(&self) -> String {
        let col = match self.sort {
            Sort::Name => "lname",
            Sort::Path => "path",
            Sort::Size => "size",
            Sort::Modified => "mtime",
            Sort::Ext => "ext",
        };
        let dir = if self.desc { "DESC" } else { "ASC" };
        format!(" ORDER BY {col} {dir}, path {dir}")
    }
}

impl Index {
    pub fn search(&self, q: &Query) -> Result<Results> {
        let t = Instant::now();
        let (w, v) = q.clause()?;
        let limit = if q.limit == 0 { 200 } else { q.limit.min(5000) };
        let total: i64 = self
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM entries{w}"),
                rusqlite::params_from_iter(v.iter()),
                |r| r.get(0),
            )
            .map_err(Error::from_db)?;
        let sql = format!(
            "SELECT path, dir, name, ext, kind, size, mtime FROM entries{w}{} LIMIT {limit} OFFSET {}",
            q.order(),
            q.offset
        );
        let mut st = self.conn.prepare_cached(&sql)?;
        let hits = st
            .query_map(rusqlite::params_from_iter(v.iter()), |r| {
                Ok(Hit {
                    path: r.get(0)?,
                    dir: r.get(1)?,
                    name: r.get(2)?,
                    ext: r.get(3)?,
                    kind: Kind::from_code(r.get(4)?),
                    size: r.get(5)?,
                    mtime: r.get(6)?,
                })
            })
            .map_err(Error::from_db)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Error::from_db)?;
        Ok(Results {
            total: total as u64,
            offset: q.offset,
            hits,
            ms: t.elapsed().as_millis() as u64,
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
