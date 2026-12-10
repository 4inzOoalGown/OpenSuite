pub mod command;
pub mod net;

use crate::store::{self, Term};
use crate::text::norm_key;
use crate::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

pub const IDS: [&str; 5] = ["builtin", "libre", "command", "deepl", "google"];

pub fn is_cloud(id: &str) -> bool {
    matches!(id, "deepl" | "google")
}

pub fn kind(id: &str) -> &'static str {
    match id {
        "builtin" => "offline",
        "libre" | "command" => "local",
        _ => "cloud",
    }
}

pub struct Request<'a> {
    pub src: &'a str,
    pub tgt: &'a str,
    pub texts: &'a [String],
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Suggestion {
    pub target: Option<String>,
    pub origin: String,
    pub score: Option<u8>,
}

impl Suggestion {
    pub fn none() -> Suggestion {
        Suggestion {
            target: None,
            origin: "none".into(),
            score: None,
        }
    }
    pub fn mt(id: &str, t: String) -> Suggestion {
        Suggestion {
            target: Some(t),
            origin: id.into(),
            score: None,
        }
    }
}

pub trait Engine {
    fn id(&self) -> &'static str;
    fn translate(&self, r: &Request) -> Result<Vec<Suggestion>>;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CommandConfig {
    pub program: String,
    pub args: Vec<String>,
    pub timeout_s: u64,
}

impl Default for CommandConfig {
    fn default() -> Self {
        CommandConfig {
            program: String::new(),
            args: vec!["{src}".into(), "{tgt}".into()],
            timeout_s: 60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct EngineSettings {
    pub libre_url: String,
    pub command: CommandConfig,
    pub deepl_enabled: bool,
    pub google_enabled: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Status {
    pub id: &'static str,
    pub kind: &'static str,
    pub available: bool,
    pub reason: Option<&'static str>,
    pub detail: String,
    pub host: Option<String>,
    pub leaves_computer: bool,
    pub key: Option<&'static str>,
}

pub struct Builtin<'a> {
    pub conn: &'a Connection,
    pub fuzzy_min: u8,
    pub terms: &'a [Term],
}

impl Engine for Builtin<'_> {
    fn id(&self) -> &'static str {
        "builtin"
    }
    fn translate(&self, r: &Request) -> Result<Vec<Suggestion>> {
        let mut out = Vec::with_capacity(r.texts.len());
        let index = if r.texts.len() > 1 && self.fuzzy_min < 100 {
            Some(store::tm_index(self.conn, r.src, r.tgt)?)
        } else {
            None
        };
        for t in r.texts {
            let tm = store::tm_lookup_in(
                self.conn,
                r.src,
                r.tgt,
                t,
                self.fuzzy_min,
                1,
                index.as_ref(),
            )?;
            if let Some(m) = tm.first() {
                let exact = m.score >= 99;
                out.push(Suggestion {
                    target: Some(m.entry.target.clone()),
                    origin: if exact { "tm" } else { "tm_fuzzy" }.into(),
                    score: Some(m.score),
                });
                continue;
            }
            if let Some(d) = store::dict_exact(self.conn, r.src, r.tgt, t)? {
                out.push(Suggestion {
                    target: Some(d.target),
                    origin: "dictionary".into(),
                    score: None,
                });
                continue;
            }
            let key = norm_key(t);
            if let Some(g) = self.terms.iter().find(|g| norm_key(&g.source) == key) {
                out.push(Suggestion {
                    target: Some(g.target.clone()),
                    origin: "glossary".into(),
                    score: None,
                });
                continue;
            }
            out.push(Suggestion::none());
        }
        Ok(out)
    }
}

pub fn chunks(texts: &[String], max_n: usize, max_chars: usize) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = 0;
    for (i, t) in texts.iter().enumerate() {
        let c = t.chars().count();
        if i > start && (i - start >= max_n || chars + c > max_chars) {
            out.push(start..i);
            start = i;
            chars = 0;
        }
        chars += c;
    }
    if start < texts.len() {
        out.push(start..texts.len());
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn chunking() {
        let t: Vec<String> = ["aaaa", "bb", "cccccc", "d"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(super::chunks(&t, 2, 100), vec![0..2, 2..4]);
        assert_eq!(super::chunks(&t, 10, 6), vec![0..2, 2..3, 3..4]);
        assert!(super::chunks(&[], 2, 2).is_empty());
    }
}
