use crate::money::{add, Currency, Totals};
use crate::odo::{self, Reading};
use crate::records::{Cost, Fuel, Part, Service};
use crate::Date;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Entry {
    pub date: Date,
    pub category: String,
    pub amount: i64,
    pub currency: Currency,
    pub source: &'static str,
    pub id: i64,
    pub label: String,
}

pub fn entries(
    fuels: &[Fuel],
    services: &[Service],
    costs: &[Cost],
    parts: &[Part],
    fallback: Currency,
) -> Vec<Entry> {
    let mut out = Vec::new();
    for f in fuels {
        if let Some(a) = f.amount {
            out.push(Entry {
                date: f.date,
                category: "fuel".into(),
                amount: a,
                currency: f.currency.unwrap_or(fallback),
                source: "fuel",
                id: f.id.unwrap_or_default(),
                label: f.station.clone(),
            });
        }
    }
    for s in services {
        if let Some(a) = s.amount {
            out.push(Entry {
                date: s.date,
                category: match s.kind.as_str() {
                    "repair" => "repair",
                    "inspection" => "inspection",
                    _ => "maintenance",
                }
                .into(),
                amount: a,
                currency: s.currency.unwrap_or(fallback),
                source: "service",
                id: s.id.unwrap_or_default(),
                label: s.title.clone(),
            });
        }
    }
    for c in costs {
        out.push(Entry {
            date: c.date,
            category: c.category.clone(),
            amount: c.amount,
            currency: c.currency.unwrap_or(fallback),
            source: "cost",
            id: c.id.unwrap_or_default(),
            label: c.note.clone(),
        });
    }
    for p in parts {
        if let Some(a) = p.amount {
            out.push(Entry {
                date: p.date,
                category: "parts".into(),
                amount: a,
                currency: p.currency.unwrap_or(fallback),
                source: "part",
                id: p.id.unwrap_or_default(),
                label: p.name.clone(),
            });
        }
    }
    out.sort_by(|a, b| (a.date, a.source, a.id).cmp(&(b.date, b.source, b.id)));
    out
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Period {
    pub key: String,
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub totals: Totals,
    pub by_category: BTreeMap<String, Totals>,
    pub distance: Option<i64>,
    pub distance_complete: bool,
    pub per_km: BTreeMap<Currency, f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TrendPoint {
    pub month: String,
    pub currency: Currency,
    pub from: Date,
    pub to: Date,
    pub cost: i64,
    pub distance: Option<i64>,
    pub per_km: Option<f64>,
    pub complete: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Report {
    pub currencies: Vec<Currency>,
    pub years: Vec<Period>,
    pub months: Vec<Period>,
    pub all: Period,
    pub trend_months: i32,
    pub trend: Vec<TrendPoint>,
}

pub const TREND_MONTHS: i32 = 12;

pub fn trend(es: &[Entry], pts: &[(Date, i64)], window: i32) -> Vec<TrendPoint> {
    let mut out = Vec::new();
    let (Some(first), Some(last_cost)) = (
        es.iter().map(|e| e.date).min(),
        es.iter().map(|e| e.date).max(),
    ) else {
        return out;
    };
    let end = pts.last().map_or(last_cost, |p| p.0.max(last_cost));
    let currencies: std::collections::BTreeSet<Currency> = es.iter().map(|e| e.currency).collect();
    let (fy, fm, _) = first.ymd();
    let mut m = Date::from_ymd(fy, fm, 1).unwrap_or(first);
    while m <= end {
        let to_excl = m.add_months(1);
        let from = to_excl.add_months(-window);
        let (distance, complete) = distance(pts, from, to_excl);
        for c in &currencies {
            let cost: i64 = es
                .iter()
                .filter(|e| e.currency == *c && e.date >= from && e.date < to_excl)
                .map(|e| e.amount)
                .sum();
            out.push(TrendPoint {
                month: m.month_key(),
                currency: *c,
                from,
                to: to_excl.add_days(-1),
                cost,
                distance,
                per_km: distance.map(|d| cost as f64 / d as f64),
                complete,
            });
        }
        m = to_excl;
    }
    out
}

fn fill(p: &mut Period, e: &Entry) {
    add(&mut p.totals, e.currency, e.amount);
    add(
        p.by_category.entry(e.category.clone()).or_default(),
        e.currency,
        e.amount,
    );
}

pub fn distance(pts: &[(Date, i64)], from: Date, to_excl: Date) -> (Option<i64>, bool) {
    if pts.len() < 2 {
        return (None, false);
    }
    let complete = pts[0].0 <= from && pts[pts.len() - 1].0 >= to_excl;
    let (Some(a), Some(b)) = (odo::km_at(pts, from), odo::km_at(pts, to_excl)) else {
        return (None, false);
    };
    let d = (b - a).round() as i64;
    if d > 0 {
        (Some(d), complete)
    } else {
        (None, false)
    }
}

fn per_km(p: &mut Period) {
    if let Some(d) = p.distance {
        for (c, v) in &p.totals {
            p.per_km.insert(*c, *v as f64 / d as f64);
        }
    }
}

pub fn report(es: &[Entry], rs: &[Reading]) -> Report {
    let pts = odo::points(rs);
    let mut years: BTreeMap<i32, Period> = BTreeMap::new();
    let mut months: BTreeMap<String, Period> = BTreeMap::new();
    let mut all = Period {
        key: "all".into(),
        ..Default::default()
    };
    for e in es {
        fill(years.entry(e.date.year()).or_default(), e);
        fill(months.entry(e.date.month_key()).or_default(), e);
        fill(&mut all, e);
    }
    let years: Vec<Period> = years
        .into_iter()
        .map(|(y, mut p)| {
            let from = Date::from_ymd(y, 1, 1).unwrap_or(Date::from_days(0));
            let to = Date::from_ymd(y + 1, 1, 1).unwrap_or(from);
            p.key = y.to_string();
            p.from = Some(from);
            p.to = Some(to.add_days(-1));
            (p.distance, p.distance_complete) = distance(&pts, from, to);
            per_km(&mut p);
            p
        })
        .collect();
    let months: Vec<Period> = months
        .into_iter()
        .map(|(k, mut p)| {
            let from = Date::parse(&format!("{k}-01")).unwrap_or(Date::from_days(0));
            let to = from.add_months(1);
            p.key = k;
            p.from = Some(from);
            p.to = Some(to.add_days(-1));
            (p.distance, p.distance_complete) = distance(&pts, from, to);
            per_km(&mut p);
            p
        })
        .collect();
    let first_year = es.iter().map(|e| e.date.year()).min();
    if let (Some(y), Some(f), Some(l)) = (first_year, pts.first(), pts.last()) {
        let from = Date::from_ymd(y, 1, 1).map_or(f.0, |d| d.max(f.0));
        all.from = Some(from);
        all.to = Some(l.0);
        if l.0 > from {
            (all.distance, all.distance_complete) = distance(&pts, from, l.0);
        }
    }
    per_km(&mut all);
    let currencies = all.totals.keys().copied().collect();
    Report {
        currencies,
        years,
        months,
        all,
        trend_months: TREND_MONTHS,
        trend: trend(es, &pts, TREND_MONTHS),
    }
}
