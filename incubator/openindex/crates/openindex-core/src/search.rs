use crate::embed::{self, DIMS};
use crate::store;
use crate::text::{fold, tokens, utf16_len, Lang, Lex};
use crate::{Error, Result};
use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Hybrid,
    Keyword,
    Semantic,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Filters {
    pub folders: Vec<i64>,
    pub groups: Vec<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
}

impl Filters {
    fn active(&self) -> bool {
        !self.folders.is_empty()
            || !self.groups.is_empty()
            || self.from.is_some()
            || self.to.is_some()
    }
    fn sql(&self, out: &mut Vec<Value>) -> String {
        let mut w = vec!["d.status='ok'".to_string()];
        if !self.folders.is_empty() {
            let q: Vec<String> = self
                .folders
                .iter()
                .map(|f| {
                    out.push(Value::Integer(*f));
                    format!("?{}", out.len())
                })
                .collect();
            w.push(format!("d.folder_id IN ({})", q.join(",")));
        }
        if !self.groups.is_empty() {
            let q: Vec<String> = self
                .groups
                .iter()
                .map(|g| {
                    out.push(Value::Text(g.clone()));
                    format!("?{}", out.len())
                })
                .collect();
            w.push(format!("d.grp IN ({})", q.join(",")));
        }
        if let Some(f) = self.from {
            out.push(Value::Integer(f));
            w.push(format!("d.mtime >= ?{}", out.len()));
        }
        if let Some(t) = self.to {
            out.push(Value::Integer(t));
            w.push(format!("d.mtime < ?{}", out.len()));
        }
        w.join(" AND ")
    }
}

#[derive(Debug, Clone, Default)]
pub struct Query {
    pub words: Vec<String>,
    pub groups: Vec<Vec<String>>,
    pub phrases: Vec<Vec<String>>,
    pub excluded: Vec<Vec<String>>,
    pub stems: HashSet<String>,
}

fn quote(t: &str) -> String {
    format!("\"{}\"", t.replace('"', "\"\""))
}

pub fn parse(lex: &Lex, q: &str) -> Query {
    let mut out = Query::default();
    let mut rest = q;
    let mut plain: Vec<(bool, String)> = Vec::new();
    while !rest.is_empty() {
        if let Some(i) = rest.find('"') {
            let (before, after) = rest.split_at(i);
            for w in before.split_whitespace() {
                plain.push((w.starts_with('-') && w.len() > 1, w.to_string()));
            }
            let after = &after[1..];
            let end = after.find('"').unwrap_or(after.len());
            let ph: Vec<String> = tokens(&after[..end]).into_iter().map(|t| t.word).collect();
            if ph.len() > 1 {
                out.phrases.push(ph);
            } else if let Some(w) = ph.into_iter().next() {
                plain.push((false, w));
            }
            rest = after.get(end + 1..).unwrap_or("");
        } else {
            for w in rest.split_whitespace() {
                plain.push((w.starts_with('-') && w.len() > 1, w.to_string()));
            }
            break;
        }
    }
    let mut all: Vec<String> = Vec::new();
    let mut neg: Vec<String> = Vec::new();
    for (minus, w) in plain {
        for t in tokens(&w) {
            if minus {
                neg.push(t.word);
            } else {
                all.push(t.word);
            }
        }
    }
    let content: Vec<&String> = all.iter().filter(|w| !lex.is_stop(w)).collect();
    let keep: Vec<String> = if content.is_empty() {
        all.clone()
    } else {
        content.into_iter().cloned().collect()
    };
    let mut seen = HashSet::new();
    for w in keep {
        if seen.insert(w.clone()) {
            let stems = lex.both(&w);
            out.stems.extend(stems.iter().cloned());
            out.groups.push(stems);
            out.words.push(w);
        }
    }
    for p in &out.phrases {
        for w in p {
            out.stems.extend(lex.both(w));
            out.words.push(w.clone());
        }
    }
    out.excluded = neg.iter().map(|w| lex.both(w)).collect();
    out
}

impl Query {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.phrases.is_empty()
    }
    pub fn fts(&self, lex: &Lex, any: bool) -> String {
        let mut parts: Vec<String> = self
            .groups
            .iter()
            .map(|g| {
                format!(
                    "({})",
                    g.iter().map(|s| quote(s)).collect::<Vec<_>>().join(" OR ")
                )
            })
            .collect();
        for p in &self.phrases {
            let en: Vec<String> = p.iter().map(|w| lex.stem(Lang::En, w)).collect();
            let de: Vec<String> = p.iter().map(|w| lex.stem(Lang::De, w)).collect();
            if en == de {
                parts.push(quote(&en.join(" ")));
            } else {
                parts.push(format!(
                    "({} OR {})",
                    quote(&en.join(" ")),
                    quote(&de.join(" "))
                ));
            }
        }
        let mut s = parts.join(if any { " OR " } else { " AND " });
        if any && parts.len() > 1 {
            s = format!("({s})");
        }
        for g in &self.excluded {
            s.push_str(&format!(
                " NOT ({})",
                g.iter().map(|x| quote(x)).collect::<Vec<_>>().join(" OR ")
            ));
        }
        s
    }
}

pub struct VecCache {
    pub generation: i64,
    pub ids: Vec<i64>,
    pub docs: Vec<i64>,
    pub vecs: Vec<u8>,
    pub norms: Vec<f32>,
}

pub fn load_cache(c: &Connection) -> Result<VecCache> {
    let generation = store::generation(c)?;
    let n: i64 = c.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))?;
    let mut v = VecCache {
        generation,
        ids: Vec::with_capacity(n as usize),
        docs: Vec::with_capacity(n as usize),
        vecs: Vec::with_capacity(n as usize * DIMS),
        norms: Vec::with_capacity(n as usize),
    };
    let mut st = c.prepare("SELECT id, doc_id, vec, vnorm FROM chunks ORDER BY id")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let b: Vec<u8> = r.get(2)?;
        if b.len() != DIMS {
            continue;
        }
        v.ids.push(r.get(0)?);
        v.docs.push(r.get(1)?);
        v.vecs.extend_from_slice(&b);
        v.norms.push(r.get::<_, f64>(3)? as f32);
    }
    Ok(v)
}

pub fn ensure_cache(c: &Connection, cache: &mut Option<VecCache>) -> Result<()> {
    let g = store::generation(c)?;
    if cache.as_ref().is_none_or(|v| v.generation != g) {
        *cache = Some(load_cache(c)?);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub chunk: i64,
    pub doc: i64,
    pub score: f64,
    pub kw: Option<usize>,
    pub sem: Option<usize>,
}

fn allowed_docs(c: &Connection, f: &Filters) -> Result<Option<HashSet<i64>>> {
    if !f.active() {
        return Ok(None);
    }
    let mut p = Vec::new();
    let w = f.sql(&mut p);
    let mut st = c.prepare(&format!("SELECT d.id FROM docs d WHERE {w}"))?;
    let ids = st
        .query_map(params_from_iter(p.iter()), |r| r.get::<_, i64>(0))?
        .collect::<std::result::Result<HashSet<_>, _>>()?;
    Ok(Some(ids))
}

fn keyword(
    c: &Connection,
    lex: &Lex,
    q: &Query,
    f: &Filters,
    any: bool,
    k: usize,
) -> Result<Vec<Hit>> {
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let mut p: Vec<Value> = vec![Value::Text(q.fts(lex, any))];
    let w = f.sql(&mut p);
    p.push(Value::Integer(k as i64));
    let sql = format!(
        "SELECT chunks_fts.rowid, c.doc_id, bm25(chunks_fts, 1.0, 2.0) AS s FROM chunks_fts
         JOIN chunks c ON c.id = chunks_fts.rowid JOIN docs d ON d.id = c.doc_id
         WHERE chunks_fts MATCH ?1 AND {w} ORDER BY s LIMIT ?{}",
        p.len()
    );
    let mut st = c.prepare(&sql)?;
    let rows = st.query_map(params_from_iter(p.iter()), |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, f64>(2)?,
        ))
    });
    let rows = match rows {
        Ok(r) => r.collect::<std::result::Result<Vec<_>, _>>(),
        Err(e) => Err(e),
    }
    .map_err(|e| Error::new("bad_query", format!("the query could not be used: {e}")))?;
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(i, (chunk, doc, s))| Hit {
            chunk,
            doc,
            score: -s,
            kw: Some(i),
            sem: None,
        })
        .collect())
}

pub const MIN_SIMILARITY: f32 = 0.085;
const RELATIVE_FLOOR: f32 = 0.5;

pub fn query_vector(c: &Connection, lex: &Lex, text: &str) -> Result<Vec<f32>> {
    let n: f64 = c.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get::<_, i64>(0))? as f64;
    let mut st = c.prepare_cached("SELECT doc FROM chunks_vocab WHERE term=?1")?;
    let mut cache: HashMap<String, f32> = HashMap::new();
    let mut weight = |w: &str| -> f32 {
        if let Some(x) = cache.get(w) {
            return *x;
        }
        let df = lex
            .both(w)
            .iter()
            .filter_map(|s| {
                st.query_row([s], |r| r.get::<_, i64>(0))
                    .optional()
                    .ok()
                    .flatten()
            })
            .max()
            .unwrap_or(0) as f64;
        let x = (1.0 + n / (df + 1.0)).ln().max(0.2) as f32;
        cache.insert(w.to_string(), x);
        x
    };
    Ok(embed::raw(lex, text, &mut weight))
}

fn semantic(
    c: &Connection,
    cache: &VecCache,
    lex: &Lex,
    text: &str,
    allowed: Option<&HashSet<i64>>,
    k: usize,
) -> Result<Vec<Hit>> {
    let q = query_vector(c, lex, text)?;
    if q.iter().all(|x| *x == 0.0) {
        return Ok(Vec::new());
    }
    let mut scored: Vec<(f32, usize)> = Vec::new();
    for (i, v) in cache.vecs.as_chunks::<DIMS>().0.iter().enumerate() {
        if allowed.is_some_and(|a| !a.contains(&cache.docs[i])) {
            continue;
        }
        let s = embed::score(&q, v, cache.norms[i]);
        if s >= MIN_SIMILARITY {
            scored.push((s, i));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let floor = scored.first().map_or(0.0, |t| t.0 * RELATIVE_FLOOR);
    scored.retain(|t| t.0 >= floor);
    scored.truncate(k);
    Ok(scored
        .into_iter()
        .enumerate()
        .map(|(r, (s, i))| Hit {
            chunk: cache.ids[i],
            doc: cache.docs[i],
            score: s as f64,
            kw: None,
            sem: Some(r),
        })
        .collect())
}

const RRF_K: f64 = 60.0;
const DEPTH: usize = 200;

fn fuse(kw: Vec<Hit>, sem: Vec<Hit>) -> Vec<Hit> {
    let mut m: HashMap<i64, Hit> = HashMap::new();
    for h in kw.into_iter().chain(sem) {
        let add = 1.0 / (RRF_K + 1.0 + h.kw.or(h.sem).unwrap_or(0) as f64);
        let e = m.entry(h.chunk).or_insert(Hit {
            score: 0.0,
            kw: None,
            sem: None,
            ..h
        });
        e.score += add;
        e.kw = e.kw.or(h.kw);
        e.sem = e.sem.or(h.sem);
    }
    let mut v: Vec<Hit> = m.into_values().collect();
    v.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.chunk.cmp(&b.chunk)));
    v
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DocInfo {
    pub id: i64,
    pub folder_id: i64,
    pub path: String,
    pub rel: String,
    pub title: Option<String>,
    pub format: String,
    pub group: String,
    pub size: i64,
    pub mtime: i64,
    pub pages: i64,
    pub empty_pages: i64,
    pub lang: Option<String>,
    pub status: String,
    pub detail: Option<String>,
    pub indexed_at: i64,
}

pub const DOC_COLS: &str = "id, folder_id, path, rel, title, format, grp, size, mtime, pages, empty_pages, lang, status, detail, indexed_at";

pub fn doc_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DocInfo> {
    Ok(DocInfo {
        id: r.get(0)?,
        folder_id: r.get(1)?,
        path: r.get(2)?,
        rel: r.get(3)?,
        title: r.get(4)?,
        format: r.get(5)?,
        group: r.get(6)?,
        size: r.get(7)?,
        mtime: r.get(8)?,
        pages: r.get(9)?,
        empty_pages: r.get(10)?,
        lang: r.get(11)?,
        status: r.get(12)?,
        detail: r.get(13)?,
        indexed_at: r.get(14)?,
    })
}

pub fn doc(c: &Connection, id: i64) -> Result<DocInfo> {
    c.query_row(
        &format!("SELECT {DOC_COLS} FROM docs WHERE id=?1"),
        [id],
        doc_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("document", id))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Cite {
    pub seg: u32,
    pub kind: String,
    pub label: String,
    pub unit: Option<String>,
    pub line: Option<u32>,
}

impl Cite {
    pub fn text(&self) -> String {
        let place = match self.kind.as_str() {
            "page" => format!("page {}", self.label),
            "slide" => format!("slide {}", self.label),
            "sheet" if self.label.is_empty() => String::new(),
            "sheet" => format!("sheet '{}'", self.label),
            "chapter" => format!("chapter {}", self.label),
            "notes" => format!("notes for slide {}", self.label),
            "attachment" => format!("attachment '{}'", self.label),
            _ => String::new(),
        };
        let unit = match (&self.unit, self.line) {
            (Some(u), Some(l)) => format!("{u} {l}"),
            _ => String::new(),
        };
        match (place.is_empty(), unit.is_empty()) {
            (false, false) => format!("{place}, {unit}"),
            (true, false) => unit,
            (false, true) => place,
            (true, true) => "whole document".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Span {
    pub text: String,
    pub hl: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Passage {
    pub chunk: i64,
    pub cite: Cite,
    pub cite_text: String,
    pub snippet: Vec<Span>,
    pub text: String,
    pub score: f64,
    pub keyword_rank: Option<usize>,
    pub semantic_rank: Option<usize>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Result1 {
    pub doc: DocInfo,
    pub score: f64,
    pub passages: Vec<Passage>,
    pub more: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Results {
    pub query: String,
    pub mode: Mode,
    pub results: Vec<Result1>,
    pub total_docs: usize,
    pub keyword_hits: usize,
    pub semantic_hits: usize,
    pub took_ms: u64,
    pub method: &'static str,
}

pub struct ChunkRow {
    pub doc: i64,
    pub seg: u32,
    pub start: usize,
    pub end: usize,
    pub kind: String,
    pub label: String,
    pub unit: Option<String>,
    pub base: u32,
    pub seg_text: String,
    pub lang: Lang,
}

pub fn chunk_row(c: &Connection, id: i64) -> Result<ChunkRow> {
    c.query_row(
        "SELECT c.doc_id, c.seg, c.start, c.end, s.kind, s.label, s.unit, s.base, s.text, d.lang
         FROM chunks c JOIN segments s ON s.doc_id=c.doc_id AND s.n=c.seg JOIN docs d ON d.id=c.doc_id WHERE c.id=?1",
        [id],
        |r| {
            Ok(ChunkRow {
                doc: r.get(0)?,
                seg: r.get(1)?,
                start: r.get::<_, i64>(2)? as usize,
                end: r.get::<_, i64>(3)? as usize,
                kind: r.get(4)?,
                label: r.get(5)?,
                unit: r.get(6)?,
                base: r.get(7)?,
                seg_text: r.get(8)?,
                lang: Lang::parse(&r.get::<_, Option<String>>(9)?.unwrap_or_default()),
            })
        },
    )
    .optional()?
    .ok_or_else(|| Error::not_found("passage", id))
}

impl ChunkRow {
    pub fn text(&self) -> &str {
        self.seg_text.get(self.start..self.end).unwrap_or("")
    }
    pub fn cite(&self) -> Cite {
        let line = self.unit.as_ref().map(|_| {
            self.base
                + self.seg_text[..self.start.min(self.seg_text.len())]
                    .matches('\n')
                    .count() as u32
        });
        Cite {
            seg: self.seg,
            kind: self.kind.clone(),
            label: self.label.clone(),
            unit: self.unit.clone(),
            line,
        }
    }
}

pub const SNIPPET: usize = 280;

pub fn snippet(lex: &Lex, lang: Lang, text: &str, stems: &HashSet<String>) -> Vec<Span> {
    let toks = tokens(text);
    let marks: Vec<(usize, usize)> = toks
        .iter()
        .filter(|t| stems.contains(&lex.stem(lang, &t.word)) || stems.contains(&fold(&t.word)))
        .map(|t| (t.start, t.end))
        .collect();
    let mut start = 0;
    if let Some(&(first, _)) = marks.first() {
        if first > 80 {
            start = first - 80;
            while !text.is_char_boundary(start) {
                start += 1;
            }
            if let Some(sp) = text[start..first].find(char::is_whitespace) {
                start += sp + 1;
            }
        }
    }
    let mut end = (start + SNIPPET).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if end < text.len() {
        if let Some(sp) = text[start..end].rfind(char::is_whitespace) {
            if sp > SNIPPET / 2 {
                end = start + sp;
            }
        }
    }
    let mut out = Vec::new();
    let mut at = start;
    let push = |out: &mut Vec<Span>, s: &str, hl: bool| {
        let s = s.replace(['\n', '\t'], " ");
        if s.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(l) if l.hl == hl => l.text.push_str(&s),
            _ => out.push(Span { text: s, hl }),
        }
    };
    if start > 0 {
        push(&mut out, "… ", false);
    }
    for &(a, b) in &marks {
        if a < at || b > end {
            continue;
        }
        push(&mut out, &text[at..a], false);
        push(&mut out, &text[a..b], true);
        at = b;
    }
    push(&mut out, &text[at..end], false);
    if end < text.len() {
        push(&mut out, " …", false);
    }
    out
}

pub struct Searcher<'a> {
    pub c: &'a Connection,
    pub lex: &'a Lex,
    pub cache: &'a mut Option<VecCache>,
}

pub struct Ranked {
    pub hits: Vec<Hit>,
    pub keyword_hits: usize,
    pub semantic_hits: usize,
    pub query: Query,
}

impl Searcher<'_> {
    pub fn rank(&mut self, text: &str, mode: Mode, f: &Filters, any: bool) -> Result<Ranked> {
        let q = parse(self.lex, text);
        let kw = if mode != Mode::Semantic {
            let mut h = keyword(self.c, self.lex, &q, f, any, DEPTH)?;
            if h.is_empty() && !any && mode == Mode::Hybrid && q.groups.len() > 1 {
                h = keyword(self.c, self.lex, &q, f, true, DEPTH)?;
            }
            h
        } else {
            Vec::new()
        };
        let sem = if mode != Mode::Keyword {
            ensure_cache(self.c, self.cache)?;
            let allowed = allowed_docs(self.c, f)?;
            let words = q.words.join(" ");
            semantic(
                self.c,
                self.cache.as_ref().unwrap_or_else(|| unreachable!()),
                self.lex,
                &words,
                allowed.as_ref(),
                DEPTH,
            )?
        } else {
            Vec::new()
        };
        let (kn, sn) = (kw.len(), sem.len());
        let hits = match mode {
            Mode::Keyword => kw,
            Mode::Semantic => sem,
            Mode::Hybrid => fuse(kw, sem),
        };
        Ok(Ranked {
            hits,
            keyword_hits: kn,
            semantic_hits: sn,
            query: q,
        })
    }

    pub fn passage(
        &self,
        chunk: i64,
        q: &Query,
        score: f64,
        kw: Option<usize>,
        sem: Option<usize>,
    ) -> Result<Passage> {
        let row = chunk_row(self.c, chunk)?;
        let cite = row.cite();
        Ok(Passage {
            chunk,
            cite_text: cite.text(),
            cite,
            snippet: snippet(self.lex, row.lang, row.text(), &q.stems),
            text: row.text().to_string(),
            score,
            keyword_rank: kw,
            semantic_rank: sem,
        })
    }

    pub fn search(
        &mut self,
        text: &str,
        mode: Mode,
        f: &Filters,
        limit: usize,
        per_doc: usize,
    ) -> Result<Results> {
        let t0 = Instant::now();
        let r = self.rank(text, mode, f, false)?;
        let mut order: Vec<i64> = Vec::new();
        let mut by_doc: HashMap<i64, Vec<Hit>> = HashMap::new();
        for h in &r.hits {
            let e = by_doc.entry(h.doc).or_default();
            if e.is_empty() {
                order.push(h.doc);
            }
            e.push(*h);
        }
        let total = order.len();
        let mut results = Vec::new();
        for d in order.into_iter().take(limit) {
            let hits = &by_doc[&d];
            let passages = hits
                .iter()
                .take(per_doc)
                .map(|h| self.passage(h.chunk, &r.query, h.score, h.kw, h.sem))
                .collect::<Result<Vec<_>>>()?;
            results.push(Result1 {
                doc: doc(self.c, d)?,
                score: hits[0].score,
                more: hits.len().saturating_sub(per_doc),
                passages,
            });
        }
        Ok(Results {
            query: text.to_string(),
            mode,
            results,
            total_docs: total,
            keyword_hits: r.keyword_hits,
            semantic_hits: r.semantic_hits,
            took_ms: t0.elapsed().as_millis() as u64,
            method: embed::METHOD,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SegInfo {
    pub n: u32,
    pub kind: String,
    pub label: String,
    pub unit: Option<String>,
    pub base: u32,
    pub chars: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub doc: DocInfo,
    pub segments: Vec<SegInfo>,
    pub seg: u32,
    pub text: String,
    pub mark: Option<(usize, usize)>,
    pub cite: Option<Cite>,
    pub truncated: bool,
}

pub const PREVIEW_MAX: usize = 200_000;

pub fn preview(
    c: &Connection,
    doc_id: i64,
    seg: Option<u32>,
    chunk: Option<i64>,
) -> Result<Preview> {
    let d = doc(c, doc_id)?;
    let mut st = c.prepare(
        "SELECT n, kind, label, unit, base, length(text) FROM segments WHERE doc_id=?1 ORDER BY n",
    )?;
    let segments = st
        .query_map([doc_id], |r| {
            Ok(SegInfo {
                n: r.get(0)?,
                kind: r.get(1)?,
                label: r.get(2)?,
                unit: r.get(3)?,
                base: r.get(4)?,
                chars: r.get::<_, i64>(5)? as usize,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ch = match chunk {
        Some(id) => {
            let row = chunk_row(c, id)?;
            if row.doc != doc_id {
                return Err(Error::invalid(
                    "chunk",
                    "the passage belongs to another document",
                ));
            }
            Some(row)
        }
        None => None,
    };
    let n = ch
        .as_ref()
        .map(|r| r.seg)
        .or(seg)
        .or_else(|| segments.first().map(|s| s.n))
        .unwrap_or(1);
    let text: String = c
        .query_row(
            "SELECT text FROM segments WHERE doc_id=?1 AND n=?2",
            rusqlite::params![doc_id, n],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_default();
    let mut cut = text.len().min(PREVIEW_MAX);
    if let Some(r) = &ch {
        cut = cut.max(r.end.min(text.len()));
    }
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    let mark = ch.as_ref().map(|r| {
        let a = utf16_len(&text[..r.start.min(cut)]);
        (a, a + utf16_len(&text[r.start.min(cut)..r.end.min(cut)]))
    });
    Ok(Preview {
        doc: d,
        segments,
        seg: n,
        truncated: cut < text.len(),
        text: text[..cut].to_string(),
        mark,
        cite: ch.as_ref().map(ChunkRow::cite),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_parsing_and_fts_syntax() {
        let l = Lex::new();
        let q = parse(&l, "the Invoices \"solar panel\" -draft");
        assert_eq!(q.words, ["invoices", "solar", "panel"]);
        assert_eq!(q.groups, vec![vec!["invoic".to_string()]]);
        assert_eq!(
            q.fts(&l, false),
            "(\"invoic\") AND \"solar panel\" NOT (\"draft\")"
        );
        let de = parse(&l, "Häuser");
        assert_eq!(de.groups[0].len(), 2);
        let only_stop = parse(&l, "the and");
        assert_eq!(only_stop.words, ["the", "and"]);
    }

    #[test]
    fn snippet_highlights_stems() {
        let l = Lex::new();
        let stems: HashSet<String> = l.both("invoices").into_iter().collect();
        let text = format!(
            "{} The invoice was paid. More text follows here.",
            "x ".repeat(100)
        );
        let s = snippet(&l, Lang::En, &text, &stems);
        assert!(s[0].text.starts_with("… ") && !s[0].hl);
        assert!(s.iter().any(|x| x.hl && x.text == "invoice"));
    }

    #[test]
    fn citations_read_naturally() {
        let c = Cite {
            seg: 2,
            kind: "sheet".into(),
            label: "Budget".into(),
            unit: Some("row".into()),
            line: Some(12),
        };
        assert_eq!(c.text(), "sheet 'Budget', row 12");
        let p = Cite {
            seg: 3,
            kind: "page".into(),
            label: "3".into(),
            unit: None,
            line: None,
        };
        assert_eq!(p.text(), "page 3");
        let a = Cite {
            seg: 2,
            kind: "attachment".into(),
            label: "a.pdf (1/2)".into(),
            unit: None,
            line: None,
        };
        assert_eq!(a.text(), "attachment 'a.pdf (1/2)'");
    }
}
