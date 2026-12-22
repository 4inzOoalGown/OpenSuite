use crate::analysis::{Analysis, RouteState};
use crate::model::*;
use crate::reports::{label, n, status, t, Table};
use crate::{round, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Pulled,
    EndA,
    EndB,
    Tested,
}

pub type Steps = [Option<Done>; 4];

impl Cable {
    pub fn steps(&self) -> Steps {
        if self.status == Status::Planned {
            return [None, None, None, None];
        }
        let i = self.install.clone().unwrap_or_default();
        let ends = self.status == Status::Connected;
        [
            Some(i.pulled.unwrap_or_default()),
            i.end_a.or(ends.then(Done::default)),
            i.end_b.or(ends.then(Done::default)),
            i.tested,
        ]
    }

    pub fn actual_m(&self) -> Option<f64> {
        if self.status == Status::Planned {
            return None;
        }
        self.install.as_ref().and_then(|i| i.length_m)
    }

    fn store_steps(&mut self, s: Steps) {
        let length_m = self.actual_m();
        let [pulled, end_a, end_b, tested] = s;
        if pulled.is_none() {
            self.status = Status::Planned;
            self.install = None;
            return;
        }
        let ends = end_a.is_some() && end_b.is_some();
        self.status = if ends {
            Status::Connected
        } else {
            Status::Pulled
        };
        let noted = |d: Option<Done>| d.filter(|d| *d != Done::default());
        let i = Install {
            pulled: noted(pulled),
            end_a: if ends { noted(end_a) } else { end_a },
            end_b: if ends { noted(end_b) } else { end_b },
            tested,
            length_m,
        };
        self.install = (i != Install::default()).then_some(i);
    }

    pub fn set_step(&mut self, k: StepKind, done: Option<Done>) {
        let mut s = self.steps();
        if done.is_some() && s[0].is_none() {
            s[0] = Some(Done::default());
        }
        s[k as usize] = done;
        self.store_steps(s);
    }

    pub fn set_status(&mut self, new: Status) {
        if new == self.status {
            return;
        }
        let [pulled, end_a, end_b, tested] = self.steps();
        let some = |d: Option<Done>| Some(d.unwrap_or_default());
        self.store_steps(match new {
            Status::Planned => [None, None, None, None],
            Status::Pulled => [some(pulled), None, None, tested],
            Status::Connected => [some(pulled), some(end_a), some(end_b), tested],
        });
    }

    pub fn set_actual(&mut self, v: Option<f64>) -> Result<()> {
        if self.status == Status::Planned {
            return Err(Error::new(
                "not_pulled",
                format!("cable {} is not pulled yet", self.tag),
            )
            .with("key", self.tag.clone()));
        }
        if let Some(v) = v {
            length("actual_length_m", v)?;
        }
        let mut i = self.install.take().unwrap_or_default();
        i.length_m = v;
        self.install = (i != Install::default()).then_some(i);
        Ok(())
    }
}

pub fn check_done(date: &str, by: &str) -> Result<Done> {
    let (date, by) = (date.trim(), by.trim());
    text("done_by", by, 80, false)?;
    if !date.is_empty() && !valid_date(date) {
        return Err(Error::invalid("done_date", "date as YYYY-MM-DD"));
    }
    Ok(Done {
        date: date.into(),
        by: by.into(),
    })
}

fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let p = s.get(r)?;
        p.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| p.parse().ok())?
    };
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u32::from(leap),
        _ => return false,
    };
    (1900..=2200).contains(&y) && (1..=days).contains(&d)
}

pub fn planned_m(a: &Analysis, i: usize) -> Option<f64> {
    let r = &a.routes[i];
    matches!(r.state, RouteState::Routed | RouteState::Locked).then_some(r.length_m)
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub cable: String,
    pub tag: String,
    pub type_name: String,
    pub category: String,
    pub system: String,
    pub from: String,
    pub to: String,
    pub status: Status,
    pub steps: Steps,
    pub planned_m: Option<f64>,
    pub actual_m: Option<f64>,
    pub diff_m: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Group {
    pub key: String,
    pub cables: usize,
    pub done: [usize; 4],
    pub finished: usize,
    pub planned_m: f64,
    pub measured: usize,
    pub diff_m: f64,
}

impl Group {
    fn add(&mut self, r: &Row) {
        self.cables += 1;
        for (n, s) in self.done.iter_mut().zip(&r.steps) {
            *n += usize::from(s.is_some());
        }
        self.finished += usize::from(r.steps.iter().all(Option::is_some));
        self.planned_m += r.planned_m.unwrap_or(0.0);
        if let Some(d) = r.diff_m {
            self.measured += 1;
            self.diff_m += d;
        }
    }
    fn close(mut self, key: String) -> Group {
        self.key = key;
        self.planned_m = round(self.planned_m, 2);
        self.diff_m = round(self.diff_m, 2);
        self
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub total: Group,
    pub systems: Vec<Group>,
    pub categories: Vec<Group>,
    pub rows: Vec<Row>,
}

pub fn progress(p: &Project, a: &Analysis) -> Progress {
    let types: HashMap<&str, &CableType> =
        p.cable_types.iter().map(|t| (t.id.as_str(), t)).collect();
    let cats: HashMap<&str, &str> = p
        .categories
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();
    let equip: HashMap<&str, &str> = p
        .equipment
        .iter()
        .map(|e| (e.id.as_str(), e.tag.as_str()))
        .collect();
    let tag = |id: &str| equip.get(id).copied().unwrap_or(id).to_string();
    let mut rows: Vec<Row> = p
        .cables
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let ty = types.get(c.type_id.as_str());
            let cat = ty.map(|t| t.category.as_str()).unwrap_or("");
            let (planned, actual) = (planned_m(a, i), c.actual_m());
            Row {
                cable: c.id.clone(),
                tag: c.tag.clone(),
                type_name: ty.map(|t| t.name.clone()).unwrap_or_default(),
                category: cats.get(cat).copied().unwrap_or(cat).to_string(),
                system: c.system.clone(),
                from: tag(&c.from),
                to: tag(&c.to),
                status: c.status,
                steps: c.steps(),
                planned_m: planned,
                actual_m: actual,
                diff_m: planned.zip(actual).map(|(p, a)| round(a - p, 3)),
            }
        })
        .collect();
    rows.sort_by(|x, y| crate::analysis::natural_cmp(&x.tag, &y.tag));
    let mut total = Group::default();
    let mut systems: BTreeMap<String, Group> = BTreeMap::new();
    let mut categories: BTreeMap<String, Group> = BTreeMap::new();
    for r in &rows {
        total.add(r);
        systems.entry(r.system.clone()).or_default().add(r);
        categories.entry(r.category.clone()).or_default().add(r);
    }
    let list = |m: BTreeMap<String, Group>| m.into_iter().map(|(k, g)| g.close(k)).collect();
    Progress {
        total: total.close(String::new()),
        systems: list(systems),
        categories: list(categories),
        rows,
    }
}

pub fn progress_table(p: &Project, a: &Analysis, lang: &str) -> Table {
    let l = |k| label(lang, k);
    let len = |v: Option<f64>| v.map(|v| n(v, 2)).unwrap_or_else(|| t(""));
    let rows = progress(p, a)
        .rows
        .into_iter()
        .map(|r| {
            let mut row = vec![
                t(r.tag),
                t(r.type_name),
                t(r.category),
                t(r.system),
                t(r.from),
                t(r.to),
                t(l(status(r.status))),
            ];
            for s in &r.steps {
                let (state, by) = match s {
                    None => (l("no"), ""),
                    Some(d) if d.date.is_empty() => (l("yes"), d.by.as_str()),
                    Some(d) => (d.date.clone(), d.by.as_str()),
                };
                row.push(t(state));
                row.push(t(by));
            }
            row.extend([len(r.planned_m), len(r.actual_m), len(r.diff_m)]);
            row
        })
        .collect();
    Table {
        name: l("progress"),
        headers: [
            "tag",
            "type",
            "category",
            "system",
            "from",
            "to",
            "status",
            "step_pulled",
            "step_pulled_by",
            "step_a",
            "step_a_by",
            "step_b",
            "step_b_by",
            "step_tested",
            "step_tested_by",
            "planned_m",
            "actual_m",
            "diff_m",
        ]
        .iter()
        .map(|k| l(k))
        .collect(),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        for d in ["2026-12-22", "2024-02-29", "2000-02-29"] {
            assert!(valid_date(d), "{d}");
        }
        for d in [
            "2026-13-01",
            "2025-02-29",
            "2026-1-01",
            "1800-01-01",
            "22.12.2026",
            "2026-00-10",
            "2026-04-31",
            "20é6-01-1",
        ] {
            assert!(!valid_date(d), "{d}");
        }
    }
}
