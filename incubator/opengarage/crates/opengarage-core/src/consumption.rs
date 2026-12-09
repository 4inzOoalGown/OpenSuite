use crate::money::Currency;
use crate::odo::{self, Reading, Src};
use crate::records::Fuel;
use crate::Date;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Fill {
    pub id: i64,
    pub date: Date,
    pub km: i64,
    pub effective_km: i64,
    pub unit: String,
    pub quantity: i64,
    pub amount: Option<i64>,
    pub currency: Option<Currency>,
    pub full: bool,
    pub missed: bool,
    pub price_per_unit: Option<f64>,
    pub distance: Option<i64>,
    pub segment_quantity: Option<i64>,
    pub consumption: Option<f64>,
    pub reason: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UnitSummary {
    pub unit: String,
    pub fills: usize,
    pub quantity: i64,
    pub segments: usize,
    pub distance: i64,
    pub segment_quantity: i64,
    pub average: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub last: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Consumption {
    pub fills: Vec<Fill>,
    pub units: Vec<UnitSummary>,
    pub mixed: bool,
}

pub fn compute(fuels: &[Fuel], rs: &[Reading]) -> Consumption {
    let mut fills: Vec<Fill> = fuels
        .iter()
        .map(|f| {
            let id = f.id.unwrap_or_default();
            Fill {
                id,
                date: f.date,
                km: f.km,
                effective_km: odo::effective_at(rs, Src::Fuel, id).unwrap_or(f.km),
                unit: f.unit.clone().unwrap_or_else(|| "l".into()),
                quantity: f.quantity,
                amount: f.amount,
                currency: f.currency,
                full: f.full,
                missed: f.missed,
                price_per_unit: f.amount.map(|a| a as f64 / (f.quantity as f64 / 1000.0)),
                distance: None,
                segment_quantity: None,
                consumption: None,
                reason: None,
            }
        })
        .collect();
    fills.sort_by_key(|f| (f.date, f.effective_km, f.id));
    let mut units: Vec<String> = fills.iter().map(|f| f.unit.clone()).collect();
    units.sort();
    units.dedup();
    let mut summaries = Vec::new();
    for unit in &units {
        let mut anchor: Option<i64> = None;
        let mut acc = 0i64;
        let mut broken = false;
        let mut s = UnitSummary {
            unit: unit.clone(),
            fills: 0,
            quantity: 0,
            segments: 0,
            distance: 0,
            segment_quantity: 0,
            average: None,
            min: None,
            max: None,
            last: None,
        };
        for f in fills.iter_mut().filter(|f| &f.unit == unit) {
            s.fills += 1;
            s.quantity += f.quantity;
            if f.missed {
                broken = true;
            }
            let Some(a) = anchor else {
                if f.full {
                    anchor = Some(f.effective_km);
                    acc = 0;
                    broken = false;
                    f.reason = Some("reference");
                } else {
                    f.reason = Some("no_full_before");
                }
                continue;
            };
            acc += f.quantity;
            if !f.full {
                f.reason = Some(if broken { "missed" } else { "partial" });
                continue;
            }
            let dist = f.effective_km - a;
            if broken {
                f.reason = Some("missed");
            } else if dist <= 0 {
                f.reason = Some("no_distance");
            } else {
                let c = acc as f64 / 1000.0 / dist as f64 * 100.0;
                f.distance = Some(dist);
                f.segment_quantity = Some(acc);
                f.consumption = Some(c);
                s.segments += 1;
                s.distance += dist;
                s.segment_quantity += acc;
                s.min = Some(s.min.map_or(c, |m: f64| m.min(c)));
                s.max = Some(s.max.map_or(c, |m: f64| m.max(c)));
                s.last = Some(c);
            }
            anchor = Some(f.effective_km);
            acc = 0;
            broken = false;
        }
        if s.distance > 0 {
            s.average = Some(s.segment_quantity as f64 / 1000.0 / s.distance as f64 * 100.0);
        }
        summaries.push(s);
    }
    Consumption {
        fills,
        mixed: units.len() > 1,
        units: summaries,
    }
}
