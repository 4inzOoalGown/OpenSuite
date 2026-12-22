use crate::repo::Repo;
use crate::report::Progress;
use crate::scan::{file_size, scan, Point, Series};
use crate::snapshot::Kind;
use crate::{Env, Error, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::time::Instant;

pub const MAX_QUERY: usize = 256;
pub const MAX_UNREADABLE: usize = 20;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub paths: usize,
    pub versions: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            paths: 1000,
            versions: 20_000,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Version {
    #[serde(rename = "type")]
    pub kind: Kind,
    pub size: u64,
    pub mtime_ns: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub changed: bool,
    pub first: Point,
    pub last: Point,
    pub snapshots: u32,
    #[serde(skip)]
    hash: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub path: String,
    pub series: usize,
    pub versions: Vec<Version>,
    pub deleted_since: Option<Point>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeriesInfo {
    #[serde(flatten)]
    pub series: Series,
    pub snapshots: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Unreadable {
    pub id: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub query: String,
    pub snapshots: usize,
    pub unreadable: Vec<Unreadable>,
    pub unreadable_total: usize,
    pub skipped: u64,
    pub series: Vec<SeriesInfo>,
    pub groups: Vec<Group>,
    pub truncated: bool,
}

pub struct Pattern {
    text: Vec<char>,
    glob: bool,
    whole: bool,
}

impl Pattern {
    pub fn new(q: &str) -> Result<Pattern> {
        let q = q.trim();
        if q.is_empty() {
            return Err(Error::Refused(
                "enter a file name or a part of the path".into(),
            ));
        }
        if q.chars().count() > MAX_QUERY {
            return Err(Error::Refused(format!(
                "the search text is longer than {MAX_QUERY} characters"
            )));
        }
        let q = q.replace('\\', "/").to_lowercase();
        let glob = q.contains(['*', '?']);
        let whole = !glob || q.contains('/');
        let text = match (glob, whole) {
            (true, true) if q.starts_with('/') => format!("*{q}"),
            (true, true) => format!("*/{q}"),
            _ => q,
        };
        Ok(Pattern {
            text: text.chars().collect(),
            glob,
            whole,
        })
    }

    pub fn matches(&self, path: &str) -> bool {
        let name = if self.whole {
            path
        } else {
            path.rsplit('/').next().unwrap_or(path)
        };
        let mut s: Vec<char> = Vec::with_capacity(name.len() + 1);
        if self.whole {
            s.push('/');
        }
        s.extend(name.chars().flat_map(char::to_lowercase));
        if self.glob {
            wild(&self.text, &s)
        } else {
            s.windows(self.text.len()).any(|w| w == self.text)
        }
    }
}

fn wild(p: &[char], s: &[char]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < s.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == s[j]) {
            i += 1;
            j += 1;
        } else if let Some((a, b)) = star {
            star = Some((a, b + 1));
            i = a + 1;
            j = b + 1;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

struct Hit {
    kind: Kind,
    size: u64,
    mtime_ns: i64,
    target: Option<String>,
    hash: Option<[u8; 32]>,
    changed: bool,
}

type Key = (String, usize);

struct Hits {
    map: BTreeMap<Key, Vec<Version>>,
    versions: usize,
    cutoff: Option<Key>,
    limits: Limits,
}

impl Hits {
    fn add(&mut self, key: Key, h: Hit, at: &Point) {
        if self.cutoff.as_ref().is_some_and(|c| &key >= c) {
            return;
        }
        let vs = self.map.entry(key).or_default();
        if let Some(v) = vs.iter_mut().find(|v| {
            v.kind == h.kind
                && v.size == h.size
                && v.mtime_ns == h.mtime_ns
                && v.hash == h.hash
                && v.target == h.target
        }) {
            v.snapshots += 1;
            v.changed |= h.changed;
            if *at < v.first {
                v.first = at.clone();
            }
            if *at > v.last {
                v.last = at.clone();
            }
        } else {
            vs.push(Version {
                kind: h.kind,
                size: h.size,
                mtime_ns: h.mtime_ns,
                target: h.target,
                changed: h.changed,
                first: at.clone(),
                last: at.clone(),
                snapshots: 1,
                hash: h.hash,
            });
            self.versions += 1;
        }
        while self.map.len() > self.limits.paths
            || (self.versions > self.limits.versions && self.map.len() > 1)
        {
            let Some((k, v)) = self.map.pop_last() else {
                break;
            };
            self.versions -= v.len();
            self.cutoff = Some(k);
        }
    }
}

pub fn search(repo: &Repo, query: &str, limits: Limits, env: &mut Env) -> Result<Found> {
    let pattern = Pattern::new(query)?;
    let ids = repo.list("snapshots")?;
    let sizes: Vec<u64> = ids.iter().map(|id| file_size(repo, id)).collect();
    let started = Instant::now();
    let mut prog = Progress {
        op: "search".into(),
        phase: "snapshots".into(),
        files_total: ids.len() as u64,
        bytes_total: sizes.iter().sum(),
        ..Default::default()
    };
    (env.progress)(&prog);
    let mut series: Vec<(Series, Vec<Point>)> = Vec::new();
    let mut hits = Hits {
        map: BTreeMap::new(),
        versions: 0,
        cutoff: None,
        limits,
    };
    let mut out = Found {
        query: query.trim().to_string(),
        snapshots: 0,
        unreadable: Vec::new(),
        unreadable_total: 0,
        skipped: 0,
        series: Vec::new(),
        groups: Vec::new(),
        truncated: false,
    };
    let mut tick = Instant::now();
    for (id, size) in ids.iter().zip(sizes) {
        if env.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let mut found: BTreeMap<String, Hit> = BTreeMap::new();
        let mut cut = false;
        let cutoff = hits.cutoff.as_ref().map(|(p, _)| p.clone());
        let r = scan(repo, id, env.cancel, |e| {
            if e.kind == Kind::Dir || !pattern.matches(&e.path) {
                return Ok(());
            }
            let full = found.len() >= limits.paths;
            if cutoff.as_deref().is_some_and(|c| &*e.path > c)
                || (full && found.last_key_value().is_some_and(|(k, _)| *e.path > **k))
            {
                cut = true;
                return Ok(());
            }
            found.entry(e.path.into_owned()).or_insert_with(|| Hit {
                kind: e.kind,
                size: e.size,
                mtime_ns: e.mtime_ns,
                target: e.target.map(|t| t.into_owned()),
                hash: e.hash,
                changed: e.changed,
            });
            if found.len() > limits.paths {
                found.pop_last();
                cut = true;
            }
            Ok(())
        });
        match r {
            Ok(s) => {
                out.snapshots += 1;
                out.skipped += s.skipped;
                out.truncated |= cut;
                let at = Point {
                    time: s.time,
                    id: id.clone(),
                };
                let n = match series.iter().position(|(x, _)| *x == s.series) {
                    Some(n) => n,
                    None => {
                        series.push((s.series, Vec::new()));
                        series.len() - 1
                    }
                };
                series[n].1.push(at.clone());
                for (path, h) in found {
                    hits.add((path, n), h, &at);
                }
            }
            Err(e @ (Error::Cancelled | Error::Destination(_))) => return Err(e),
            Err(e) => {
                out.unreadable_total += 1;
                if out.unreadable.len() < MAX_UNREADABLE {
                    out.unreadable.push(Unreadable {
                        id: id.clone(),
                        message: e.to_string(),
                    });
                }
            }
        }
        prog.files_done += 1;
        prog.bytes_done += size;
        if tick.elapsed().as_millis() >= 100 {
            tick = Instant::now();
            prog.elapsed_ms = started.elapsed().as_millis() as i64;
            (env.progress)(&prog);
        }
    }
    for (_, points) in &mut series {
        points.sort();
    }
    out.truncated |= hits.cutoff.is_some();
    out.groups = hits
        .map
        .into_iter()
        .map(|((path, n), mut versions)| {
            versions.sort_by(|a, b| {
                b.last
                    .cmp(&a.last)
                    .then_with(|| b.mtime_ns.cmp(&a.mtime_ns))
            });
            let points = &series[n].1;
            let next = points.partition_point(|p| *p <= versions[0].last);
            Group {
                path,
                series: n,
                deleted_since: points.get(next).cloned(),
                versions,
            }
        })
        .collect();
    out.groups
        .sort_by_cached_key(|g| (g.path.to_lowercase(), g.path.clone(), g.series));
    out.series = series
        .into_iter()
        .map(|(series, points)| SeriesInfo {
            series,
            snapshots: points.len(),
        })
        .collect();
    prog.done = true;
    prog.phase = "done".into();
    prog.elapsed_ms = started.elapsed().as_millis() as i64;
    (env.progress)(&prog);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(q: &str, p: &str) -> bool {
        Pattern::new(q).unwrap().matches(p)
    }

    #[test]
    fn patterns_match_names_and_parts_of_the_path() {
        assert!(m("REPORT", "docs/Report.txt"));
        assert!(m("ocs/rep", "docs/Report.txt"));
        assert!(m("/docs/", "docs/Report.txt"));
        assert!(m("docs\\report", "docs/Report.txt"));
        assert!(m("grÜE", "a/grüezi.txt"));
        assert!(!m("report.md", "docs/Report.txt"));
        assert!(m("*.txt", "docs/Report.txt"));
        assert!(!m("*.tx", "docs/Report.txt"));
        assert!(m("rep?rt.*", "docs/Report.txt"));
        assert!(!m("docs*", "docs/Report.txt"));
        assert!(m("docs/*.txt", "docs/Report.txt"));
        assert!(m("docs/*.txt", "old/docs/a/b.txt"));
        assert!(!m("docs/*.txt", "mydocs/a.txt"));
        assert!(m("/docs/*", "old/docs/a"));
        assert!(m("*", "a"));
        assert!(m("a*b*c", "aXXbYYbZc"));
        assert!(!m("a*b*c", "aXXbYYbZ"));
        assert!(Pattern::new("  ").is_err());
        assert!(Pattern::new(&"x".repeat(MAX_QUERY + 1)).is_err());
        assert!(!m(&"*a".repeat(100), &"a".repeat(99)));
    }
}
