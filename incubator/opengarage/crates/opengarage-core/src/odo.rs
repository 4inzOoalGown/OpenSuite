use crate::{Date, Error, Result};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Src {
    Purchase,
    Odometer,
    Fuel,
    Service,
    Part,
}

impl Src {
    pub fn name(self) -> &'static str {
        match self {
            Src::Purchase => "purchase",
            Src::Odometer => "odometer",
            Src::Fuel => "fuel",
            Src::Service => "service",
            Src::Part => "part",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Reading {
    pub date: Date,
    pub km: i64,
    pub src: Src,
    pub id: i64,
    pub replaced: bool,
    pub old_final: Option<i64>,
    pub segment: usize,
    pub effective: i64,
}

pub fn readings(c: &Connection, vid: i64) -> Result<Vec<Reading>> {
    let mut out = Vec::new();
    let mut push =
        |date: String, km: i64, src: Src, id: i64, replaced: bool, old_final: Option<i64>| {
            if let Some(d) = Date::parse(&date) {
                out.push(Reading {
                    date: d,
                    km,
                    src,
                    id,
                    replaced,
                    old_final,
                    segment: 0,
                    effective: km,
                });
            }
        };
    let (pd, pk): (Option<String>, Option<i64>) = c.query_row(
        "SELECT purchase_date, purchase_km FROM vehicles WHERE id = ?1",
        [vid],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if let (Some(d), Some(k)) = (pd, pk) {
        push(d, k, Src::Purchase, vid, false, None);
    }
    for (sql, src) in [
        (
            "SELECT date, km, id, replaced, old_final_km FROM odometer WHERE vehicle_id = ?1",
            Src::Odometer,
        ),
        (
            "SELECT date, km, id, 0, NULL FROM fuel WHERE vehicle_id = ?1",
            Src::Fuel,
        ),
        (
            "SELECT date, km, id, 0, NULL FROM services WHERE vehicle_id = ?1 AND km IS NOT NULL",
            Src::Service,
        ),
        (
            "SELECT date, km, id, 0, NULL FROM parts WHERE vehicle_id = ?1 AND km IS NOT NULL",
            Src::Part,
        ),
    ] {
        let mut s = c.prepare(sql)?;
        let rows = s
            .query_map([vid], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (d, k, id, rep, of) in rows {
            push(d, k, src, id, rep, of);
        }
    }
    Ok(resolve(out))
}

pub fn resolve(mut rs: Vec<Reading>) -> Vec<Reading> {
    let mut reps: Vec<(Date, i64)> = rs
        .iter()
        .filter(|r| r.replaced)
        .map(|r| (r.date, r.id))
        .collect();
    reps.sort();
    for r in rs.iter_mut() {
        r.segment = if r.replaced {
            reps.iter()
                .position(|x| *x == (r.date, r.id))
                .map(|p| p + 1)
                .unwrap_or(0)
        } else {
            reps.iter().filter(|x| x.0 <= r.date).count()
        };
    }
    let segs = reps.len();
    let mut offsets = vec![0i64; segs + 1];
    for k in 1..=segs {
        let prev_max = rs.iter().filter(|r| r.segment == k - 1).map(|r| r.km).max();
        let rep = rs.iter().find(|r| r.replaced && r.segment == k);
        offsets[k] = offsets[k - 1]
            + rep
                .map(|r| r.old_final.or(prev_max).unwrap_or(0) - r.km)
                .unwrap_or(0);
    }
    for r in rs.iter_mut() {
        r.effective = r.km + offsets[r.segment];
    }
    rs.sort_by_key(|r| (r.date, r.effective));
    rs
}

fn label(r: &Reading) -> String {
    format!("{} km on {} ({})", r.km, r.date, r.src.name())
}

pub fn check_all(c: &Connection, vid: i64, _focus: Option<(Src, i64)>) -> Result<()> {
    let rs = readings(c, vid)?;
    let segs = rs.iter().map(|r| r.segment).max().unwrap_or(0);
    for k in 0..=segs {
        let mut seg: Vec<&Reading> = rs.iter().filter(|r| r.segment == k).collect();
        seg.sort_by_key(|r| (r.date, r.km));
        let mut best: Option<&Reading> = None;
        let mut i = 0;
        while i < seg.len() {
            let d = seg[i].date;
            let mut j = i;
            while j < seg.len() && seg[j].date == d {
                if let Some(b) = best {
                    if seg[j].km < b.km {
                        return Err(Error::with(
                            "odometer_backwards",
                            format!(
                                "{} is lower than {}. If the odometer was replaced, add an odometer entry marked as replaced.",
                                label(seg[j]),
                                label(b)
                            ),
                            json!({ "km": seg[j].km, "date": seg[j].date, "src": seg[j].src, "prev_km": b.km, "prev_date": b.date, "prev_src": b.src }),
                        ));
                    }
                }
                j += 1;
            }
            for r in &seg[i..j] {
                if best.is_none_or(|b| r.km > b.km) {
                    best = Some(r);
                }
            }
            i = j;
        }
        if k > 0 {
            if let Some(rep) = rs.iter().find(|r| r.replaced && r.segment == k) {
                if let (Some(of), Some(prev)) = (
                    rep.old_final,
                    rs.iter()
                        .filter(|r| r.segment == k - 1)
                        .max_by_key(|r| r.km),
                ) {
                    if of < prev.km {
                        return Err(Error::with(
                            "odometer_old_final",
                            format!(
                                "the final reading of the old odometer ({of} km) is lower than {}",
                                label(prev)
                            ),
                            json!({ "km": of, "prev_km": prev.km, "prev_date": prev.date, "prev_src": prev.src }),
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn validate(c: &Connection, vid: i64, _date: Date, _km: i64, src: Src, id: i64) -> Result<()> {
    check_all(c, vid, Some((src, id)))
}

pub fn points(rs: &[Reading]) -> Vec<(Date, i64)> {
    let mut p: Vec<(Date, i64)> = Vec::new();
    for r in rs {
        match p.last_mut() {
            Some(last) if last.0 == r.date => last.1 = last.1.max(r.effective),
            _ => p.push((r.date, r.effective)),
        }
    }
    p
}

pub fn current(rs: &[Reading]) -> Option<(Date, i64)> {
    points(rs).last().copied()
}

pub fn km_at(p: &[(Date, i64)], d: Date) -> Option<f64> {
    let first = p.first()?;
    let last = p.last()?;
    if d <= first.0 {
        return Some(first.1 as f64);
    }
    if d >= last.0 {
        return Some(last.1 as f64);
    }
    let i = p.iter().position(|x| x.0 >= d)?;
    let (a, b) = (p[i - 1], p[i]);
    if b.0 == d {
        return Some(b.1 as f64);
    }
    let span = a.0.days_until(b.0) as f64;
    Some(a.1 as f64 + (b.1 - a.1) as f64 * a.0.days_until(d) as f64 / span)
}

pub fn effective_at(rs: &[Reading], src: Src, id: i64) -> Option<i64> {
    rs.iter()
        .find(|r| r.src == src && r.id == id)
        .map(|r| r.effective)
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Rate {
    pub km_per_day: f64,
    pub from: Date,
    pub to: Date,
    pub km: i64,
    pub days: i64,
}

impl Rate {
    pub fn days_for(&self, km: i64) -> Option<i64> {
        if self.km <= 0 || km < 0 {
            return None;
        }
        Some((km * self.days + self.km - 1) / self.km)
    }
}

pub fn km_per_day(p: &[(Date, i64)]) -> Option<Rate> {
    let last = *p.last()?;
    let window: Vec<&(Date, i64)> = p.iter().filter(|x| x.0.days_until(last.0) <= 365).collect();
    let first = **window.first()?;
    let (first, last) = if first.0.days_until(last.0) >= 30 {
        (first, last)
    } else {
        (*p.first()?, last)
    };
    let days = first.0.days_until(last.0);
    if days <= 0 {
        return None;
    }
    Some(Rate {
        km_per_day: (last.1 - first.1) as f64 / days as f64,
        from: first.0,
        to: last.0,
        km: last.1 - first.1,
        days,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(date: &str, km: i64, id: i64, replaced: bool, old_final: Option<i64>) -> Reading {
        Reading {
            date: Date::parse(date).unwrap(),
            km,
            src: Src::Odometer,
            id,
            replaced,
            old_final,
            segment: 0,
            effective: km,
        }
    }

    #[test]
    fn replaced_odometer_continues_the_total() {
        let rs = resolve(vec![
            r("2020-01-01", 1000, 1, false, None),
            r("2021-01-01", 90_000, 2, false, None),
            r("2021-02-01", 5, 3, true, Some(90_500)),
            r("2022-01-01", 10_005, 4, false, None),
        ]);
        let eff: Vec<i64> = rs.iter().map(|x| x.effective).collect();
        assert_eq!(eff, vec![1000, 90_000, 90_500, 100_500]);
        let rs = resolve(vec![
            r("2021-01-01", 90_000, 2, false, None),
            r("2021-02-01", 0, 3, true, None),
            r("2022-01-01", 1000, 4, false, None),
        ]);
        assert_eq!(
            rs.iter().map(|x| x.effective).collect::<Vec<_>>(),
            vec![90_000, 90_000, 91_000]
        );
    }

    #[test]
    fn interpolates_between_readings() {
        let d = |s| Date::parse(s).unwrap();
        let p = vec![(d("2024-01-01"), 10_000), (d("2024-01-11"), 10_500)];
        assert_eq!(km_at(&p, d("2024-01-06")), Some(10_250.0));
        assert_eq!(km_at(&p, d("2023-01-01")), Some(10_000.0));
        assert_eq!(km_at(&p, d("2025-01-01")), Some(10_500.0));
        assert_eq!(km_per_day(&p).unwrap().km_per_day, 50.0);
        assert_eq!(km_per_day(&p[..1]), None);
    }
}
