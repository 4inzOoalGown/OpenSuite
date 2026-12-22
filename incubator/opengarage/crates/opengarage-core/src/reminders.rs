use crate::maintenance::ItemEvent;
use crate::odo::{self, Rate, Reading, Src};
use crate::records::{Document, Item, Service, Vehicle};
use crate::Date;
use serde::{Deserialize, Serialize};

pub const SOON_DAYS: i64 = 30;
pub const SOON_KM: i64 = 1000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Lead {
    pub days: i64,
    pub km: i64,
}

impl Default for Lead {
    fn default() -> Self {
        Lead {
            days: SOON_DAYS,
            km: SOON_KM,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Postponed {
    pub event_id: i64,
    pub date: Date,
    pub until_date: Option<Date>,
    pub until_km: Option<i64>,
    pub reason: String,
    pub original_due_date: Option<Date>,
    pub original_due_km: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Reminder {
    pub source: &'static str,
    pub document_id: Option<i64>,
    pub category: Option<String>,
    pub vehicle_id: i64,
    pub vehicle: String,
    pub item_id: i64,
    pub item: String,
    pub interval_km: Option<i64>,
    pub interval_months: Option<i32>,
    pub last_date: Option<Date>,
    pub last_km: Option<i64>,
    pub last_from: Option<&'static str>,
    pub last_service_id: Option<i64>,
    pub due_date: Option<Date>,
    pub due_km: Option<i64>,
    pub current_km: Option<i64>,
    pub current_date: Option<Date>,
    pub km_per_day: Option<f64>,
    pub projected_date: Option<Date>,
    pub km_left: Option<i64>,
    pub days_left: Option<i64>,
    pub next_date: Option<Date>,
    pub due_by: Option<&'static str>,
    pub status: &'static str,
    pub estimated: bool,
    pub reasons: Vec<&'static str>,
    pub lead_days: i64,
    pub lead_km: Option<i64>,
    pub rate: Option<Rate>,
    pub postponed: Option<Postponed>,
}

pub fn for_item(
    v: &Vehicle,
    item: &Item,
    services: &[Service],
    rs: &[Reading],
    today: Date,
    lead: Lead,
    events: &[ItemEvent],
) -> Reminder {
    let lead_days = item.lead_days.unwrap_or(lead.days);
    let lead_km = item.lead_km.unwrap_or(lead.km);
    let pts = odo::points(rs);
    let iid = item.id.unwrap_or_default();
    let mut reasons = Vec::new();
    let last = services
        .iter()
        .filter(|s| s.items.contains(&iid))
        .max_by_key(|s| (s.date, s.km.unwrap_or(-1), s.id));
    let (last_date, last_km, last_from, last_service_id) = match last {
        Some(s) => {
            let sid = s.id.unwrap_or_default();
            let km =
                s.km.and_then(|_| odo::effective_at(rs, Src::Service, sid))
                    .or_else(|| {
                        let inside = pts.first().is_some_and(|f| f.0 <= s.date)
                            && pts.last().is_some_and(|l| l.0 >= s.date);
                        if inside {
                            odo::km_at(&pts, s.date).map(|k| k.round() as i64)
                        } else {
                            None
                        }
                    });
            (Some(s.date), km, Some("service"), Some(sid))
        }
        None if item.base_date.is_some() || item.base_km.is_some() => {
            (item.base_date, item.base_km, Some("base"), None)
        }
        None if v.purchase_date.is_some() || v.purchase_km.is_some() => (
            v.purchase_date,
            v.purchase_km.map(|k| {
                odo::effective_at(rs, Src::Purchase, v.id.unwrap_or_default()).unwrap_or(k)
            }),
            Some("purchase"),
            None,
        ),
        None => (None, None, None, None),
    };
    if last_from.is_none() {
        reasons.push("no_baseline");
    }
    let due_date = match (last_date, item.interval_months) {
        (Some(d), Some(m)) => Some(d.add_months(m)),
        (None, Some(_)) if last_from.is_some() => {
            reasons.push("no_date_baseline");
            None
        }
        _ => None,
    };
    let due_km = match (last_km, item.interval_km) {
        (Some(k), Some(i)) => Some(k + i),
        (None, Some(_)) if last_from.is_some() => {
            reasons.push("no_km_baseline");
            None
        }
        _ => None,
    };
    let postponed = events
        .iter()
        .filter(|e| e.item_id == iid && e.kind == "postponed" && e.ended.is_none())
        .filter(|e| last_date.is_none_or(|ld| e.date >= ld))
        .max_by_key(|e| (e.date, e.id))
        .map(|e| Postponed {
            event_id: e.id,
            date: e.date,
            until_date: e.until_date,
            until_km: e.until_km,
            reason: e.reason.clone(),
            original_due_date: due_date,
            original_due_km: due_km,
        });
    let (due_date, due_km) = match &postponed {
        Some(p) => (p.until_date.or(due_date), p.until_km.or(due_km)),
        None => (due_date, due_km),
    };
    let cur = odo::current(rs);
    let rate = odo::km_per_day(&pts);
    let km_left = match (due_km, cur) {
        (Some(d), Some((_, k))) => Some(d - k),
        (Some(_), None) => {
            reasons.push("no_readings");
            None
        }
        _ => None,
    };
    let projected_date = match (km_left, cur, rate) {
        (Some(left), Some((cd, _)), Some(r)) if left > 0 => {
            if let Some(days) = r.days_for(left) {
                Some(cd.add_days(days))
            } else {
                reasons.push("no_distance");
                None
            }
        }
        (Some(left), _, None) if left > 0 => {
            reasons.push("no_rate");
            None
        }
        _ => None,
    };
    let days_left = due_date.map(|d| today.days_until(d));
    let (next_date, due_by) = match (due_date, projected_date) {
        (Some(a), Some(b)) if b < a => (Some(b), Some("km")),
        (Some(a), _) => (Some(a), Some("date")),
        (None, Some(b)) => (Some(b), Some("km")),
        (None, None) => (None, if km_left.is_some() { Some("km") } else { None }),
    };
    let date_reached = days_left.is_some_and(|d| d <= 0);
    let km_reached = km_left.is_some_and(|k| k <= 0);
    let date_over = days_left.is_some_and(|d| d < 0);
    let km_over = km_left.is_some_and(|k| k < 0);
    let projected_over = projected_date.is_some_and(|p| p < today);
    let projected_reached = projected_date.is_some_and(|p| p <= today);
    let due_by = if km_reached && !date_reached {
        Some("km")
    } else if date_reached && !km_reached {
        Some("date")
    } else {
        due_by
    };
    let (status, estimated) = if due_date.is_none() && due_km.is_none() {
        ("unknown", false)
    } else if date_over || km_over {
        ("overdue", false)
    } else if date_reached || km_reached {
        ("due", false)
    } else if projected_over {
        ("overdue", true)
    } else if projected_reached {
        ("due", true)
    } else if days_left.is_some_and(|d| d <= lead_days)
        || km_left.is_some_and(|k| k <= lead_km)
        || projected_date.is_some_and(|p| today.days_until(p) <= lead_days)
    {
        (
            "soon",
            projected_date.is_some_and(|p| today.days_until(p) <= lead_days)
                && !days_left.is_some_and(|d| d <= lead_days)
                && !km_left.is_some_and(|k| k <= lead_km),
        )
    } else {
        ("ok", false)
    };
    Reminder {
        source: "item",
        document_id: None,
        category: None,
        vehicle_id: v.id.unwrap_or_default(),
        vehicle: v.name.clone(),
        item_id: iid,
        item: item.name.clone(),
        interval_km: item.interval_km,
        interval_months: item.interval_months,
        last_date,
        last_km,
        last_from,
        last_service_id,
        due_date,
        due_km,
        current_km: cur.map(|c| c.1),
        current_date: cur.map(|c| c.0),
        km_per_day: rate.map(|r| r.km_per_day),
        projected_date,
        km_left,
        days_left,
        next_date,
        due_by,
        status,
        estimated,
        reasons,
        lead_days,
        lead_km: Some(lead_km),
        rate,
        postponed,
    }
}

pub fn for_document(v: &Vehicle, d: &Document, today: Date, lead: Lead) -> Option<Reminder> {
    let exp = d.expires?;
    let left = today.days_until(exp);
    let status = if left < 0 {
        "overdue"
    } else if left == 0 {
        "due"
    } else if left <= lead.days {
        "soon"
    } else {
        "ok"
    };
    Some(Reminder {
        source: "document",
        document_id: Some(d.id),
        category: Some(d.category.clone()),
        vehicle_id: v.id.unwrap_or_default(),
        vehicle: v.name.clone(),
        item_id: 0,
        item: d.name.clone(),
        interval_km: None,
        interval_months: None,
        last_date: None,
        last_km: None,
        last_from: None,
        last_service_id: None,
        due_date: Some(exp),
        due_km: None,
        current_km: None,
        current_date: None,
        km_per_day: None,
        projected_date: None,
        km_left: None,
        days_left: Some(left),
        next_date: Some(exp),
        due_by: Some("date"),
        status,
        estimated: false,
        reasons: vec![],
        lead_days: lead.days,
        lead_km: None,
        rate: None,
        postponed: None,
    })
}

pub fn rank(s: &str) -> u8 {
    match s {
        "overdue" => 0,
        "due" => 1,
        "soon" => 2,
        "ok" => 3,
        _ => 4,
    }
}

pub fn sort(list: &mut [Reminder]) {
    list.sort_by(|a, b| {
        (
            rank(a.status),
            a.next_date.is_none(),
            a.next_date,
            &a.vehicle,
            &a.item,
        )
            .cmp(&(
                rank(b.status),
                b.next_date.is_none(),
                b.next_date,
                &b.vehicle,
                &b.item,
            ))
    });
}
