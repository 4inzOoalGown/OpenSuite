use super::package::{repack, split_bom, Package};
use super::runs::{too_many, MAX_UNITS};
use super::{render_pieces, Doc, Enc, Format, Piece, Target, Unit};
use crate::text::{self, ph, Part};
use crate::xml::{self, Ev, Kind, Ns};
use crate::{Error, Result};
use std::collections::BTreeMap;

const F: &str = "odt";
const MIME: &str = "application/vnd.oasis.opendocument.text";
const MAX_NESTED: usize = 4;

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Text,
    Open,
    Close,
    Whole,
    Hidden,
}

struct Item {
    role: Role,
    raw: Vec<Piece>,
}

enum Frame {
    Block {
        depth: usize,
        pieces: Vec<Piece>,
        opaque: bool,
    },
    Para {
        depth: usize,
        start: usize,
        items: Vec<Item>,
    },
}

struct Reader {
    units: Vec<(usize, Unit)>,
    base: usize,
    stack: Vec<Frame>,
    context: String,
}

fn push(pieces: &mut Vec<Piece>, raw: &str) {
    if let Some(Piece::Fixed(s)) = pieces.last_mut() {
        s.push_str(raw);
    } else {
        pieces.push(Piece::Fixed(raw.to_string()));
    }
}

fn append(pieces: &mut Vec<Piece>, more: Vec<Piece>) {
    for p in more {
        match p {
            Piece::Fixed(s) => push(pieces, &s),
            u => pieces.push(u),
        }
    }
}

fn item(role: Role, raw: &str) -> Item {
    Item {
        role,
        raw: vec![Piece::Fixed(raw.to_string())],
    }
}

fn pairs(items: &[Item]) -> Vec<Option<usize>> {
    let mut out = vec![None; items.len()];
    let mut open = Vec::new();
    for (i, x) in items.iter().enumerate() {
        if x.role == Role::Open {
            open.push(i);
        } else if x.role == Role::Close {
            if let Some(o) = open.pop() {
                out[o] = Some(i);
            }
        }
    }
    out
}

impl Reader {
    fn attach(&mut self, more: Vec<Piece>, role: Role) {
        match self.stack.last_mut() {
            Some(Frame::Block { pieces, .. }) => append(pieces, more),
            Some(Frame::Para { items, .. }) => items.push(Item { role, raw: more }),
            None => {}
        }
    }

    fn finish(&mut self, start: usize, mut items: Vec<Item>) {
        let pair = pairs(&items);
        let (mut a, mut b) = (0, items.len());
        while a < b {
            if matches!(items[a].role, Role::Whole | Role::Hidden) {
                a += 1;
            } else if matches!(items[b - 1].role, Role::Whole | Role::Hidden) {
                b -= 1;
            } else if items[a].role == Role::Open && pair[a] == Some(b - 1) {
                a += 1;
                b -= 1;
            } else {
                break;
            }
        }
        let tail: Vec<Item> = items.drain(b..).collect();
        let body: Vec<Item> = items.drain(a..).collect();
        let mut out = Vec::new();
        for x in items {
            append(&mut out, x.raw);
        }
        let mut text = String::new();
        let mut tags: Vec<Vec<Piece>> = Vec::new();
        let mut raw = Vec::new();
        let mut space = false;
        for x in body {
            match (x.role, x.raw.first()) {
                (Role::Text, Some(Piece::Fixed(s))) => {
                    for c in xml::decode(s).chars() {
                        let ws = matches!(c, ' ' | '\t' | '\n' | '\r');
                        if !ws {
                            text.push(c);
                        } else if !space {
                            text.push(' ');
                        }
                        space = ws;
                    }
                }
                (Role::Hidden, _) => {}
                (role, _) => {
                    if role == Role::Whole {
                        space = false;
                    }
                    tags.push(x.raw.clone());
                    text.push_str(&ph(tags.len()));
                }
            }
            append(&mut raw, x.raw);
        }
        if text::has_words(&text) {
            let mut u = Unit::new(text, Vec::new(), Enc::Odf, true).with_context(&self.context);
            u.tags = tags;
            u.raw_pieces = Some(raw);
            out.push(Piece::Unit(self.units.len()));
            self.units.push((self.base + start, u));
        } else {
            append(&mut out, raw);
        }
        for x in tail {
            append(&mut out, x.raw);
        }
        self.attach(out, Role::Whole);
    }

    fn event(&mut self, e: &Ev) -> Result<()> {
        let para = e.ns == Ns::OdfText && matches!(e.local, "p" | "h");
        let start = e.kind == Kind::Start;
        match self.stack.last_mut() {
            Some(Frame::Block {
                depth,
                pieces,
                opaque,
            }) => {
                let hide = start && !*opaque && hidden(e);
                if !hide {
                    push(pieces, e.raw);
                }
                if hide {
                    self.block(e, true);
                } else if start && para && !*opaque {
                    if !e.raw.starts_with("<text:") {
                        return Err(Error::bad_file(F, "unusual namespace prefix"));
                    }
                    if self.stack.len() > MAX_NESTED * 2 {
                        return Err(Error::bad_file(F, "texts are nested too deeply"));
                    }
                    self.stack.push(Frame::Para {
                        depth: e.depth,
                        start: e.start,
                        items: Vec::new(),
                    });
                } else if e.kind == Kind::End && e.depth == *depth && self.stack.len() > 1 {
                    if let Some(Frame::Block { pieces, .. }) = self.stack.pop() {
                        self.attach(pieces, Role::Whole);
                    }
                }
            }
            Some(Frame::Para { depth, items, .. }) => match e.kind {
                Kind::Text => match items.last_mut() {
                    Some(Item {
                        role: Role::Text,
                        raw,
                    }) => push(raw, e.raw),
                    _ => items.push(item(Role::Text, e.raw)),
                },
                Kind::End if e.depth == *depth => {
                    if let Some(Frame::Para { start, items, .. }) = self.stack.pop() {
                        self.finish(start, items);
                    }
                    self.attach_raw(e.raw);
                }
                Kind::End => items.push(item(Role::Close, e.raw)),
                Kind::Empty if e.is(Ns::OdfText, "soft-page-break") => {
                    items.push(item(Role::Hidden, e.raw))
                }
                Kind::Empty => items.push(item(Role::Whole, e.raw)),
                Kind::Start if e.ns == Ns::OdfText && matches!(e.local, "span" | "a" | "meta") => {
                    items.push(item(Role::Open, e.raw))
                }
                Kind::Start => {
                    let open = e.ns == Ns::OdfDraw || e.is(Ns::OdfText, "note");
                    self.block(e, !open);
                }
                Kind::Other => items.push(item(Role::Hidden, e.raw)),
            },
            None => {}
        }
        Ok(())
    }

    fn attach_raw(&mut self, raw: &str) {
        self.attach(vec![Piece::Fixed(raw.to_string())], Role::Whole);
    }

    fn block(&mut self, e: &Ev, opaque: bool) {
        self.stack.push(Frame::Block {
            depth: e.depth,
            pieces: vec![Piece::Fixed(e.raw.to_string())],
            opaque,
        });
    }
}

fn hidden(e: &Ev) -> bool {
    e.is(Ns::OdfText, "tracked-changes")
        || (e.ns == Ns::OdfOffice && matches!(e.local, "annotation" | "scripts"))
}

fn renumber(pieces: &mut [Piece], map: &[usize]) {
    for p in pieces {
        if let Piece::Unit(i) = p {
            *i = map[*i];
        }
    }
}

struct OdtPart {
    name: String,
    bom: String,
    pieces: Vec<Piece>,
}

fn read(bytes: &[u8]) -> Result<(Vec<Unit>, Vec<OdtPart>)> {
    let mut p = Package::open(bytes, F)?;
    if p.text("mimetype")?.is_some_and(|m| m.trim() != MIME) {
        return Err(Error::bad_file(F, "this is not an OpenDocument text file"));
    }
    if let Some(m) = p.text("META-INF/manifest.xml")? {
        if m.contains("encryption-data") {
            return Err(Error::new("encrypted", "the file is password-protected").with("format", F));
        }
    }
    let mut parts = Vec::new();
    let mut units = Vec::new();
    let mut base = 0;
    for (name, context) in [("content.xml", "content"), ("styles.xml", "header/footer")] {
        let full = match p.text(name)? {
            Some(s) => s,
            None if name == "styles.xml" => continue,
            None => return Err(Error::bad_file(F, "content.xml is missing")),
        };
        let (bom, s) = split_bom(&full);
        let mut r = Reader {
            units,
            base,
            stack: vec![Frame::Block {
                depth: 0,
                pieces: Vec::new(),
                opaque: false,
            }],
            context: context.into(),
        };
        xml::walk(F, s, &mut |e| r.event(e))?;
        if r.units.len() > MAX_UNITS {
            return Err(too_many());
        }
        base += full.len();
        units = r.units;
        if let Some(Frame::Block { pieces, .. }) = r.stack.pop() {
            parts.push(OdtPart {
                name: name.into(),
                bom: bom.into(),
                pieces,
            });
        }
    }
    let mut order: Vec<usize> = (0..units.len()).collect();
    order.sort_by_key(|i| units[*i].0);
    let mut map = vec![0; units.len()];
    for (new, old) in order.iter().enumerate() {
        map[*old] = new;
    }
    for part in &mut parts {
        renumber(&mut part.pieces, &map);
    }
    let mut sorted: Vec<Option<Unit>> = units.into_iter().map(|u| Some(u.1)).collect();
    let units = order
        .into_iter()
        .filter_map(|i| sorted[i].take())
        .map(|mut u| {
            for t in &mut u.tags {
                renumber(t, &map);
            }
            if let Some(r) = &mut u.raw_pieces {
                renumber(r, &map);
            }
            u
        })
        .collect();
    Ok((units, parts))
}

pub fn extract(bytes: &[u8]) -> Result<Doc> {
    let (units, _) = read(bytes)?;
    Ok(Doc {
        format: Format::Odt,
        skeleton: (0..units.len()).map(Piece::Unit).collect(),
        units,
        crlf: false,
        bom: false,
    })
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' => {
                let mut n = 0;
                while chars.next_if_eq(&' ').is_some() {
                    n += 1;
                }
                o.push(' ');
                if n > 0 {
                    o.push_str(&format!("<text:s text:c=\"{n}\"/>"));
                }
            }
            '\n' => o.push_str("<text:line-break/>"),
            '\t' => o.push_str("<text:tab/>"),
            '\r' => {}
            c => o.push_str(&xml::escape_text(c.encode_utf8(&mut [0; 4]))),
        }
    }
    o
}

pub fn order_ok(u: &Unit, target: &str) -> bool {
    let mut open: Vec<&str> = Vec::new();
    for p in text::parts(target) {
        let Part::Ph(n) = p else { continue };
        let Some([Piece::Fixed(s)]) = u.tags.get(n.wrapping_sub(1)).map(Vec::as_slice) else {
            continue;
        };
        let name = |s: &str| {
            s.len()
                - s.trim_start_matches(|c: char| !c.is_whitespace() && c != '>')
                    .len()
        };
        if let Some(rest) = s.strip_prefix("</") {
            if open.pop() != Some(&rest[..name(rest)]) {
                return false;
            }
        } else if s.matches('<').count() == 1 && !s.ends_with("/>") {
            open.push(&s[1..1 + name(&s[1..])]);
        }
    }
    open.is_empty()
}

pub fn rebuild(bytes: &[u8], targets: &[Option<Target>]) -> Result<Vec<u8>> {
    let (units, parts) = read(bytes)?;
    if targets.len() != units.len() {
        return Err(Error::new(
            "changed_source",
            "the stored source no longer matches its segments",
        ));
    }
    if units
        .iter()
        .zip(targets)
        .any(|(u, t)| t.as_ref().is_some_and(|t| !order_ok(u, &t.text)))
    {
        return Err(Error::new("tags_order", "the tags are in the wrong order"));
    }
    let mut changed = BTreeMap::new();
    let mut pkg = Package::open(bytes, F)?;
    for p in parts {
        let body = p.bom + &render_pieces(&units, &p.pieces, targets, 0);
        if pkg.need(&p.name)? != body {
            xml::walk(F, split_bom(&body).1, &mut |_| Ok(()))?;
            changed.insert(p.name, body);
        }
    }
    repack(bytes, F, &changed)
}
