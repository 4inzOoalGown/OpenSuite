use super::package::{split_bom, Package};
use super::runs::{self, Item, Items, Para, Runs};
use super::{Doc, Format, Target};
use crate::text::plain;
use crate::xml::{self, Kind, Ns};
use crate::{Error, Result};
use std::collections::HashSet;

const F: &str = "xlsx";
const MAX_CELL: usize = 32_767;

type Range = (u32, u32, u32, u32);

fn cell_ref(s: &str) -> Option<(u32, u32)> {
    let s = s.replace('$', "");
    let n = s.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
    if n == 0 || n > 3 {
        return None;
    }
    let col = s[..n].bytes().fold(0, |c, b| {
        c * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1
    });
    s[n..].parse().ok().filter(|r| *r > 0).map(|r| (col, r))
}

fn cell_name(col: u32, row: u32) -> String {
    let mut c = col;
    let mut s = String::new();
    while c > 0 {
        s.insert(0, char::from(b'A' + ((c - 1) % 26) as u8));
        c = (c - 1) / 26;
    }
    format!("{s}{row}")
}

fn table_rows(p: &mut Package, sheet: &str) -> Result<Vec<Range>> {
    let mut out = Vec::new();
    for r in p.rels(sheet)? {
        if r.kind != "table" {
            continue;
        }
        let Some(t) = p.text(&r.target)? else {
            continue;
        };
        xml::walk(F, split_bom(&t).1, &mut |e| {
            if e.depth == 0 && matches!(e.kind, Kind::Start | Kind::Empty) && e.local == "table" {
                let area = e.attr("ref").unwrap_or_default();
                let (a, b) = area.split_once(':').unwrap_or((&area, &area));
                let (Some((c1, r1)), Some((c2, r2))) = (cell_ref(a), cell_ref(b)) else {
                    return Err(Error::bad_file(F, format!("table range {area}")));
                };
                if e.attr("headerRowCount").as_deref() != Some("0") {
                    out.push((c1, r1, c2, r1));
                }
                if e.attr("totalsRowCount").is_some_and(|n| n != "0") {
                    out.push((c1, r2, c2, r2));
                }
            }
            Ok(())
        })?;
    }
    Ok(out)
}

#[derive(Default)]
struct Cell {
    col: u32,
    kind: String,
    formula: bool,
    value: Option<String>,
    inline: Option<Para>,
}

enum Found {
    Shared(usize),
    Inline(Para),
}

fn items(bytes: &[u8]) -> Result<Items> {
    let mut p = Package::open(bytes, F)?;
    let main = p.main_part()?;
    let book = p.need(&main)?;
    let mut sheets = Vec::new();
    let mut root = false;
    xml::walk(F, split_bom(&book).1, &mut |e| {
        if matches!(e.kind, Kind::Start | Kind::Empty) && e.ns == Ns::Sheet {
            root |= e.depth == 0 && e.local == "workbook";
            if e.local == "sheet" && e.depth == 2 {
                sheets.push((
                    e.attr("name").unwrap_or_default(),
                    e.rel_id().unwrap_or_default(),
                ));
            }
        }
        Ok(())
    })?;
    if !root {
        return Err(Error::bad_file(F, "this is not a workbook"));
    }
    let rels = p.rels(&main)?;
    let mut out = Items {
        parts: Vec::new(),
        items: Vec::new(),
    };
    let mut shared: Vec<Option<Para>> = Vec::new();
    if let Some(r) = rels.iter().find(|r| r.kind == "sharedStrings") {
        let full = p.need(&r.target)?;
        let s = split_bom(&full).1;
        let mut runs = Runs::new(Ns::Sheet, "si");
        xml::walk(F, s, &mut |e| {
            shared.extend(runs.event(e, s).map(Some));
            Ok(())
        })?;
        out.parts.push((r.target.clone(), full));
    }
    let mut fixed: HashSet<usize> = HashSet::new();
    let mut used: HashSet<usize> = HashSet::new();
    let mut found: Vec<(Found, usize, String)> = Vec::new();
    for (name, id) in &sheets {
        let Some(r) = rels.iter().find(|r| &r.id == id && r.kind == "worksheet") else {
            continue;
        };
        let keep = table_rows(&mut p, &r.target)?;
        let full = p.need(&r.target)?;
        let s = split_bom(&full).1;
        let part = out.parts.len();
        let mut inline = false;
        let (mut row, mut col) = (0u32, 0u32);
        let mut cell: Option<Cell> = None;
        let mut in_value = false;
        let mut runs = Runs::new(Ns::Sheet, "is");
        xml::walk(F, s, &mut |e| {
            if let Some(c) = cell.as_mut() {
                if let Some(para) = runs.event(e, s) {
                    c.inline = Some(para);
                }
            }
            match (e.kind, e.local) {
                (Kind::Text, _) if in_value => {
                    if let Some(v) = cell.as_mut().and_then(|c| c.value.as_mut()) {
                        v.push_str(&xml::decode(e.raw));
                    }
                }
                _ if e.ns != Ns::Sheet => {}
                (Kind::Start | Kind::Empty, "row") => {
                    row = e
                        .attr("r")
                        .and_then(|r| r.parse().ok())
                        .unwrap_or(row.saturating_add(1));
                    col = 0;
                }
                (Kind::Start | Kind::Empty, "c") => {
                    col = e
                        .attr("r")
                        .and_then(|r| cell_ref(&r))
                        .map_or(col.saturating_add(1), |r| r.0);
                    if e.kind == Kind::Start {
                        cell = Some(Cell {
                            col,
                            kind: e.attr("t").unwrap_or_default(),
                            ..Cell::default()
                        });
                    }
                }
                (Kind::Start | Kind::Empty, "f") => {
                    if let Some(c) = cell.as_mut() {
                        c.formula = true;
                    }
                }
                (Kind::Start, "v") => {
                    if let Some(c) = cell.as_mut() {
                        c.value = Some(String::new());
                        in_value = true;
                    }
                }
                (Kind::End, "v") => in_value = false,
                (Kind::End, "c") => {
                    let Some(c) = cell.take().filter(|c| !c.formula) else {
                        return Ok(());
                    };
                    let is_kept = keep
                        .iter()
                        .any(|k| (k.0..=k.2).contains(&c.col) && (k.1..=k.3).contains(&row));
                    let at = || format!("{name}!{}", cell_name(c.col, row));
                    if c.kind == "s" {
                        let Some(i) = c.value.and_then(|v| v.trim().parse::<usize>().ok()) else {
                            return Ok(());
                        };
                        if is_kept {
                            fixed.insert(i);
                        }
                        if used.insert(i) {
                            found.push((Found::Shared(i), 0, at()));
                        }
                    } else if c.kind == "inlineStr" && !is_kept {
                        if let Some(para) = c.inline.filter(|x| x.translatable()) {
                            inline = true;
                            found.push((Found::Inline(para), part, at()));
                        }
                    }
                }
                _ => {}
            }
            Ok(())
        })?;
        if inline {
            out.parts.push((r.target.clone(), full));
        }
    }
    for (what, part, context) in found {
        let para = match what {
            Found::Inline(p) => Some(p),
            Found::Shared(i) if fixed.contains(&i) => None,
            Found::Shared(i) => shared.get_mut(i).and_then(Option::take),
        };
        if let Some(para) = para.filter(|x| x.translatable()) {
            out.items.push(Item {
                part,
                para,
                context,
            });
        }
    }
    Ok(out)
}

pub fn extract(bytes: &[u8]) -> Result<Doc> {
    runs::extract(Format::Xlsx, items(bytes)?)
}

pub fn rebuild(bytes: &[u8], targets: &[Option<Target>]) -> Result<Vec<u8>> {
    for t in targets.iter().flatten() {
        if plain(&t.text).encode_utf16().count() > MAX_CELL {
            return Err(
                Error::new("too_long", "a cell can hold at most 32767 characters")
                    .with("field", "target")
                    .with("max", MAX_CELL as u64),
            );
        }
    }
    runs::rebuild(bytes, &items(bytes)?, targets, F, true)
}
