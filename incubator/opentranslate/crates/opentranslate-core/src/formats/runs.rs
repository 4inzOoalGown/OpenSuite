use super::docx::split_groups;
use super::package::{repack, split_bom};
use super::{Doc, Enc, Format, Piece, Target, Unit};
use crate::text::{self, ph};
use crate::xml::{self, Ev, Kind, Ns};
use crate::{Error, Result};
use std::collections::BTreeMap;

pub const MAX_UNITS: usize = 100_000;

#[derive(Debug, Clone)]
struct Span {
    tag: (usize, usize),
    end: usize,
}

#[derive(Debug, Clone)]
struct Group {
    spans: Vec<Span>,
    text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Para {
    groups: Vec<Group>,
    drop: Vec<(usize, usize)>,
    odd: bool,
}

impl Para {
    pub fn text(&self) -> String {
        let mut s = String::new();
        for (k, g) in self.groups.iter().enumerate() {
            if k > 0 {
                s.push_str(&ph(k));
            }
            s.push_str(&g.text);
        }
        s
    }

    pub fn translatable(&self) -> bool {
        !self.odd && text::has_words(&self.text())
    }
}

struct Cur {
    depth: usize,
    para: Para,
    last_key: Option<String>,
    run: Option<(usize, String)>,
    text: Option<(Ev2, String)>,
    skip: Option<(usize, usize, Skip)>,
}

struct Ev2 {
    start: usize,
    end: usize,
    depth: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Skip {
    Plain,
    Props,
    Drop,
}

pub struct Runs {
    ns: Ns,
    para: &'static str,
    cur: Option<Cur>,
}

const VOLATILE: [&str; 4] = ["dirty", "err", "smtClean", "smtId"];

fn props_key(raw: &str) -> String {
    let head = raw.find('>').map_or(raw.len(), |i| i + 1);
    let mut tag = raw[..head].to_string();
    for a in VOLATILE {
        while let Some(i) = tag.find(&format!(" {a}=\"")) {
            let from = i + a.len() + 3;
            let Some(e) = tag[from..].find('"') else {
                break;
            };
            tag.replace_range(i..from + e + 1, "");
        }
    }
    tag + &raw[head..]
}

impl Cur {
    fn new(depth: usize) -> Cur {
        Cur {
            depth,
            para: Para::default(),
            last_key: None,
            run: None,
            text: None,
            skip: None,
        }
    }

    fn open(&mut self, e: &Ev, ns: Ns) {
        let start = e.kind == Kind::Start;
        let skip = |c: &mut Cur, s: Skip| {
            if start {
                c.skip = Some((e.depth, e.start, s));
            }
        };
        if self.text.is_some() {
            self.para.odd = true;
            return;
        }
        let known = e.ns == ns;
        match (&mut self.run, e.local) {
            (_, "t") if known => {
                if start {
                    self.text = Some((
                        Ev2 {
                            start: e.start,
                            end: e.end,
                            depth: e.depth,
                        },
                        String::new(),
                    ));
                }
            }
            (None, "r") if known => {
                if start {
                    self.run = Some((e.depth, String::new()));
                }
            }
            (None, "pPr" | "endParaRPr" | "phoneticPr") if known => skip(self, Skip::Plain),
            (None, "rPh") if known => {
                if start {
                    skip(self, Skip::Drop);
                } else {
                    self.para.drop.push((e.start, e.end));
                }
            }
            (Some(r), "rPr") if known => {
                if start {
                    skip(self, Skip::Props);
                } else {
                    r.1 = props_key(e.raw);
                }
            }
            _ => {
                self.last_key = None;
                skip(self, Skip::Plain);
            }
        }
    }

    fn close(&mut self, e: &Ev, src: &str) {
        if let Some((d, from, s)) = self.skip {
            if d == e.depth {
                self.skip = None;
                match (s, &mut self.run) {
                    (Skip::Props, Some(r)) => r.1 = props_key(&src[from..e.end]),
                    (Skip::Drop, _) => self.para.drop.push((from, e.end)),
                    _ => {}
                }
            }
            return;
        }
        if self.text.as_ref().is_some_and(|t| t.0.depth == e.depth) {
            let (tag, txt) = self.text.take().unwrap();
            let key = self.run.as_ref().map(|r| r.1.clone()).unwrap_or_default();
            let span = Span {
                tag: (tag.start, tag.end),
                end: e.start,
            };
            if self.last_key.as_deref() == Some(key.as_str()) {
                if let Some(g) = self.para.groups.last_mut() {
                    g.spans.push(span);
                    g.text.push_str(&txt);
                }
            } else {
                self.para.groups.push(Group {
                    spans: vec![span],
                    text: txt,
                });
                self.last_key = Some(key);
            }
        } else if self.run.as_ref().is_some_and(|r| r.0 == e.depth) {
            self.run = None;
        }
    }
}

impl Runs {
    pub fn new(ns: Ns, para: &'static str) -> Runs {
        Runs {
            ns,
            para,
            cur: None,
        }
    }

    pub fn event(&mut self, e: &Ev, src: &str) -> Option<Para> {
        let Some(cur) = self.cur.as_mut() else {
            if e.is(self.ns, self.para) {
                if e.kind == Kind::Start {
                    self.cur = Some(Cur::new(e.depth));
                } else if e.kind == Kind::Empty {
                    return Some(Para::default());
                }
            }
            return None;
        };
        match e.kind {
            Kind::Start | Kind::Empty if cur.skip.is_none() => cur.open(e, self.ns),
            Kind::Text if cur.skip.is_none() => {
                if let Some(t) = cur.text.as_mut() {
                    t.1.push_str(&xml::decode(e.raw));
                }
            }
            Kind::End if e.depth == cur.depth => {
                return self.cur.take().map(|c| c.para);
            }
            Kind::End => cur.close(e, src),
            _ => {}
        }
        None
    }
}

pub struct Item {
    pub part: usize,
    pub para: Para,
    pub context: String,
}

pub struct Items {
    pub parts: Vec<(String, String)>,
    pub items: Vec<Item>,
}

pub fn extract(format: Format, x: Items) -> Result<Doc> {
    if x.items.len() > MAX_UNITS {
        return Err(too_many());
    }
    let units: Vec<Unit> = x
        .items
        .into_iter()
        .map(|i| {
            let n = i.para.groups.len().saturating_sub(1);
            Unit::new(i.para.text(), vec![String::new(); n], Enc::Xml, true).with_context(i.context)
        })
        .collect();
    Ok(Doc {
        format,
        skeleton: (0..units.len()).map(Piece::Unit).collect(),
        units,
        crlf: false,
        bom: false,
    })
}

pub fn too_many() -> Error {
    Error::new("too_many_segments", "the file has too many texts").with("max", MAX_UNITS as u64)
}

fn edits(s: &str, p: &Para, t: &str, newlines: bool, out: &mut Vec<(usize, usize, String)>) {
    let before = out.len();
    for (g, txt) in p.groups.iter().zip(split_groups(t, p.groups.len())) {
        let txt = if newlines {
            txt
        } else {
            txt.replace(['\n', '\r'], " ")
        };
        if txt == g.text {
            continue;
        }
        for (j, sp) in g.spans.iter().enumerate() {
            let body = if j == 0 { txt.as_str() } else { "" };
            let tag = &s[sp.tag.0..sp.tag.1];
            if newlines && body.trim() != body && !tag.contains("xml:space") {
                out.push((
                    sp.tag.0,
                    sp.tag.1,
                    xml::set_attr(tag, "xml:space", "preserve"),
                ));
            }
            out.push((sp.tag.1, sp.end, xml::escape_text(body)));
        }
    }
    if out.len() > before {
        out.extend(p.drop.iter().map(|(a, b)| (*a, *b, String::new())));
    }
}

pub fn rebuild(
    bytes: &[u8],
    x: &Items,
    targets: &[Option<Target>],
    format: &str,
    newlines: bool,
) -> Result<Vec<u8>> {
    if targets.len() != x.items.len() {
        return Err(Error::new(
            "changed_source",
            "the stored source no longer matches its segments",
        ));
    }
    let mut changed = BTreeMap::new();
    for (pi, (name, full)) in x.parts.iter().enumerate() {
        let (bom, s) = split_bom(full);
        let mut list = Vec::new();
        for (it, t) in x.items.iter().zip(targets) {
            if let (true, Some(t)) = (it.part == pi, t) {
                edits(s, &it.para, &t.text, newlines, &mut list);
            }
        }
        if list.is_empty() {
            continue;
        }
        list.sort_by_key(|e| e.0);
        let mut out = String::with_capacity(full.len() + 256);
        out.push_str(bom);
        let mut last = 0;
        for (a, b, r) in list {
            out.push_str(&s[last..a]);
            out.push_str(&r);
            last = b;
        }
        out.push_str(&s[last..]);
        changed.insert(name.clone(), out);
    }
    repack(bytes, format, &changed)
}
