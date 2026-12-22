use crate::analysis::analyze;
use crate::geom::column_of;
use crate::model::{Project, Scheme};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    All,
    New,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Outcome {
    pub numbered: usize,
    pub changed: usize,
    pub locked: usize,
    pub kept: usize,
    pub skipped_overview: usize,
}

struct Counter<'a> {
    next: u32,
    prefix: &'a str,
    digits: usize,
}

impl Counter<'_> {
    fn take(&mut self, used: &mut HashSet<String>) -> String {
        loop {
            let s = format!("{}{:0w$}", self.prefix, self.next, w = self.digits);
            self.next += 1;
            if used.insert(s.clone()) {
                return s;
            }
        }
    }
}

pub fn number(p: &mut Project, mode: Mode) -> Outcome {
    let cfg = p.numbering.clone();
    let mut out = Outcome::default();
    let mut assign: Vec<(usize, usize, String)> = vec![];
    {
        let ctx = analyze(p);
        let mut used: HashSet<String> = HashSet::new();
        for page in p.pages.iter().filter(|pg| pg.kind.electrical()) {
            for w in &page.wires {
                if let Some(n) = w.number.as_deref().filter(|n| !n.is_empty()) {
                    if w.locked || mode == Mode::New {
                        used.insert(n.to_string());
                    }
                }
            }
        }
        for page in p.pages.iter().filter(|pg| !pg.kind.electrical()) {
            out.skipped_overview += page.wires.len();
        }
        let mut counter = Counter {
            next: cfg.start,
            prefix: &cfg.prefix,
            digits: cfg.digits.min(9) as usize,
        };
        let mut per_col: BTreeMap<String, u32> = BTreeMap::new();
        match cfg.scheme {
            Scheme::Wire => {
                for net in ctx.nets.iter().filter(|n| n.electrical) {
                    for &(pi, wi) in &net.wire_refs {
                        let w = &p.pages[pi].wires[wi];
                        let cur = w.number.as_deref().filter(|n| !n.is_empty());
                        if w.locked && cur.is_some() {
                            out.locked += 1;
                            continue;
                        }
                        if mode == Mode::New && cur.is_some() {
                            out.kept += 1;
                            continue;
                        }
                        assign.push((pi, wi, counter.take(&mut used)));
                    }
                }
            }
            Scheme::Potential | Scheme::PageColumn => {
                for net in ctx
                    .nets
                    .iter()
                    .filter(|n| n.electrical && !n.wire_refs.is_empty())
                {
                    let wires: Vec<_> = net
                        .wire_refs
                        .iter()
                        .map(|&(pi, wi)| (pi, wi, &p.pages[pi].wires[wi]))
                        .collect();
                    let locked = wires.iter().find_map(|(_, _, w)| {
                        w.number.as_deref().filter(|n| w.locked && !n.is_empty())
                    });
                    let existing = wires
                        .iter()
                        .find_map(|(_, _, w)| w.number.as_deref().filter(|n| !n.is_empty()));
                    let name = if cfg.potential_names && net.potentials.len() == 1 {
                        Some(net.potentials[0].clone())
                    } else {
                        None
                    };
                    let num = if let Some(l) = locked {
                        l.to_string()
                    } else if let (Mode::New, Some(e)) = (mode, existing) {
                        e.to_string()
                    } else if let Some(n) = name {
                        used.insert(n.clone());
                        n
                    } else if cfg.scheme == Scheme::Potential {
                        counter.take(&mut used)
                    } else {
                        let (pi, wi) = net.wire_refs[0];
                        let (x, _, _) = ctx.wire_label(pi, wi).unwrap_or((0.0, 0.0, true));
                        let base = format!("{}{}.{}", cfg.prefix, p.pages[pi].number, column_of(x));
                        let k = per_col.entry(base.clone()).or_insert(0);
                        loop {
                            *k += 1;
                            let s = format!("{base}.{k}");
                            if used.insert(s.clone()) {
                                break s;
                            }
                        }
                    };
                    for (pi, wi, w) in wires {
                        let cur = w.number.as_deref().filter(|n| !n.is_empty());
                        if w.locked && cur.is_some() {
                            out.locked += 1;
                            continue;
                        }
                        if mode == Mode::New && cur.is_some() {
                            out.kept += 1;
                            continue;
                        }
                        assign.push((pi, wi, num.clone()));
                    }
                }
            }
        }
    }
    for (pi, wi, n) in assign {
        let w = &mut p.pages[pi].wires[wi];
        out.numbered += 1;
        if w.number.as_deref() != Some(n.as_str()) {
            out.changed += 1;
            w.number = Some(n);
        }
    }
    out
}

pub fn clear(p: &mut Project) -> usize {
    let mut n = 0;
    for page in p.pages.iter_mut() {
        for w in page.wires.iter_mut() {
            if !w.locked && w.number.take().is_some() {
                n += 1;
            }
        }
    }
    n
}
