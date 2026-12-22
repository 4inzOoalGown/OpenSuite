use crate::connection::{self, Env};
use crate::localtime::{self, Offset};
use crate::report::create_new;
use crate::service::Host;
use crate::store::{self, Target};
use crate::{iso, now_ms, probe, stamp, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::net::IpAddr;
use std::path::Path;
use std::str::FromStr;

pub const FAILS: usize = 2;
pub const INTERVAL_S: u64 = 60;
pub const DAYS: usize = 30;
const MAX_SAMPLES: usize = 300_000;
const MAX_LIST: usize = 2000;
const SETTING: &str = "netlog";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub at: i64,
    pub up: bool,
    pub rtt_ms: Option<f64>,
    pub interval_s: i64,
}

impl Sample {
    fn reach(&self) -> i64 {
        self.interval_s.clamp(30, 86_400) * 1500 + 30_000
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Ok,
    Internet,
    Router,
    Unmeasured,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Segment {
    pub from: i64,
    pub to: i64,
    pub kind: Kind,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Outage {
    pub from: i64,
    pub to: i64,
    pub kind: Kind,
    pub router_known: bool,
    pub start_open: bool,
    pub end_open: bool,
    pub ongoing: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Totals {
    pub checks: u64,
    pub missed: u64,
    pub outages: usize,
    pub internet_ms: i64,
    pub router_ms: i64,
    pub measured_ms: i64,
    pub unmeasured_ms: i64,
    pub pct: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Day {
    pub date: String,
    pub from: i64,
    pub to: i64,
    pub totals: Totals,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Log {
    pub first: Option<i64>,
    pub last: Option<i64>,
    pub until: i64,
    pub days: Vec<Day>,
    pub week: Totals,
    pub month: Totals,
    pub outages: Vec<Outage>,
    #[serde(skip)]
    pub segments: Vec<Segment>,
}

fn linked(s: &[Sample], i: usize) -> bool {
    s.get(i + 1).is_some_and(|n| n.at - s[i].at <= s[i].reach())
}

fn down_runs(s: &[Sample]) -> Vec<bool> {
    let mut out = vec![false; s.len()];
    let mut i = 0;
    while i < s.len() {
        if s[i].up {
            i += 1;
            continue;
        }
        let start = i;
        while linked(s, i) && !s[i + 1].up {
            i += 1;
        }
        if i + 1 - start >= FAILS {
            out[start..=i].fill(true);
        }
        i += 1;
    }
    out
}

fn router_at(r: &[Sample], down: &[bool], at: i64) -> Option<bool> {
    let i = r.partition_point(|s| s.at < at);
    [i.checked_sub(1), Some(i)]
        .into_iter()
        .flatten()
        .filter(|j| *j < r.len())
        .map(|j| ((r[j].at - at).abs(), j))
        .filter(|(d, j)| *d <= r[*j].reach())
        .min()
        .map(|(_, j)| down[j])
}

fn push(v: &mut Vec<Segment>, from: i64, to: i64, kind: Kind) {
    if to <= from {
        return;
    }
    if let Some(l) = v.last_mut() {
        if l.kind == kind && l.to == from {
            l.to = to;
            return;
        }
    }
    v.push(Segment { from, to, kind });
}

pub fn analyse(internet: &[Sample], router: &[Sample], now: i64, days: usize, tz: Offset) -> Log {
    let s = &internet[..internet.partition_point(|x| x.at <= now)];
    let r = &router[..router.partition_point(|x| x.at <= now)];
    let down = down_runs(s);
    let rdown = down_runs(r);
    let mut segs: Vec<Segment> = Vec::new();
    let mut outages: Vec<Outage> = Vec::new();
    let mut prev: Option<usize> = None;
    for i in 0..s.len() {
        let next = linked(s, i);
        let kind = if down[i] {
            let known = router_at(r, &rdown, s[i].at);
            let mut kind = if known == Some(true) {
                Kind::Router
            } else {
                Kind::Internet
            };
            let joined = prev.is_some_and(|p| down[p] && linked(s, p));
            match outages.last_mut() {
                Some(o) if joined && (o.kind == kind || !next) => {
                    kind = o.kind;
                    o.router_known |= known.is_some();
                }
                _ => outages.push(Outage {
                    from: s[i].at,
                    to: s[i].at,
                    kind,
                    router_known: known.is_some(),
                    start_open: !joined && !prev.is_some_and(|p| linked(s, p)),
                    end_open: false,
                    ongoing: false,
                }),
            }
            if let Some(o) = outages.last_mut() {
                o.to = if next { s[i + 1].at } else { s[i].at };
                o.ongoing = i + 1 == s.len() && now - s[i].at <= s[i].reach();
                o.end_open = !next && !o.ongoing;
            }
            kind
        } else {
            Kind::Ok
        };
        if next {
            push(&mut segs, s[i].at, s[i + 1].at, kind);
        } else if let Some(n) = s.get(i + 1) {
            push(&mut segs, s[i].at, n.at, Kind::Unmeasured);
        }
        prev = Some(i);
    }
    let until = match s.last() {
        Some(l) if now - l.at <= l.reach() => l.at,
        Some(l) => {
            push(&mut segs, l.at, now, Kind::Unmeasured);
            now
        }
        None => now,
    };
    let clip = |a: i64, b: i64| {
        let i = segs.partition_point(|x| x.to <= a);
        segs[i..]
            .iter()
            .take_while(move |x| x.from < b)
            .map(move |x| Segment {
                from: x.from.max(a),
                to: x.to.min(b),
                kind: x.kind,
            })
    };
    let totals = |a: i64, b: i64| {
        let mut t = Totals::default();
        let b = b.min(until);
        let mut ok = 0;
        for x in clip(a, b) {
            let d = x.to - x.from;
            match x.kind {
                Kind::Ok => ok += d,
                Kind::Internet => t.internet_ms += d,
                Kind::Router => t.router_ms += d,
                Kind::Unmeasured => {}
            }
        }
        t.measured_ms = ok + t.internet_ms + t.router_ms;
        t.unmeasured_ms = (b - a).max(0) - t.measured_ms;
        t.pct = (t.measured_ms > 0).then(|| {
            let p = ok as f64 * 100.0 / t.measured_ms as f64;
            (p * 1000.0).floor() / 1000.0
        });
        t.outages = outages.iter().filter(|o| o.from < b && o.to > a).count();
        let (i, j) = (
            s.partition_point(|x| x.at < a),
            s.partition_point(|x| x.at <= b),
        );
        let (mut n, mut sum) = (0u64, 0.0);
        for k in i..j.max(i) {
            t.checks += 1;
            t.missed += u64::from(!s[k].up && !down[k]);
            if let Some(v) = s[k].rtt_ms.filter(|_| s[k].up) {
                n += 1;
                sum += v;
                t.max_ms = Some(t.max_ms.map_or(v, |m| m.max(v)));
            }
        }
        t.avg_ms = (n > 0).then(|| (sum / n as f64 * 1000.0).round() / 1000.0);
        t
    };
    let today = localtime::day_of(now, tz);
    let start = |back: usize| localtime::day_start(today - back as i64, tz);
    let end = localtime::day_start(today + 1, tz);
    let list: Vec<Day> = (0..days.max(1))
        .map(|back| {
            let (a, b) = (start(back), if back == 0 { end } else { start(back - 1) });
            let mut v = Vec::new();
            let mut at = a;
            for x in clip(a, b) {
                push(&mut v, at, x.from, Kind::Unmeasured);
                push(&mut v, x.from, x.to, x.kind);
                at = x.to;
            }
            push(&mut v, at, b.min(until), Kind::Unmeasured);
            Day {
                date: localtime::date(today - back as i64),
                from: a,
                to: b,
                totals: totals(a, b),
                segments: v,
            }
        })
        .collect();
    let first_day = start(days.max(1) - 1);
    Log {
        first: s.first().map(|x| x.at),
        last: s.last().map(|x| x.at),
        until,
        week: totals(start(6), end),
        month: totals(start(29), end),
        days: list,
        outages: outages
            .iter()
            .filter(|o| o.to > first_day)
            .rev()
            .cloned()
            .collect(),
        segments: segs,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Setup {
    router: i64,
    router_address: String,
    internet: i64,
    internet_address: String,
}

fn setup(h: &Host) -> Result<(Option<Target>, Option<Target>)> {
    let c = h.conn()?;
    let Some(s) = store::get_setting::<Setup>(&c, SETTING)? else {
        return Ok((None, None));
    };
    let all = store::targets(&c)?;
    let find = |id: i64, a: &str| all.iter().find(|t| t.id == id && t.address == a).cloned();
    Ok((
        find(s.router, &s.router_address),
        find(s.internet, &s.internet_address),
    ))
}

pub fn read(h: &Host, days: usize) -> Result<Option<Log>> {
    let (Some(r), Some(i)) = setup(h)? else {
        return Ok(None);
    };
    let c = h.conn()?;
    Ok(Some(analyse(
        &store::samples(&c, &i, MAX_SAMPLES)?,
        &store::samples(&c, &r, MAX_SAMPLES)?,
        now_ms(),
        days,
        &localtime::system_offset,
    )))
}

pub fn view(h: &Host, env: &Env) -> Result<Value> {
    let (router, internet) = setup(h)?;
    let scope = h.scope()?;
    let ok = |a: &str| IpAddr::from_str(a).is_ok_and(|ip| scope.check(ip).is_ok());
    let gateway = env.gateway().ok().map(|ip| ip.to_string());
    let address = connection::internet_address(h)?;
    let mut log = read(h, DAYS)?;
    let count = log.as_ref().map(|l| l.outages.len());
    if let Some(l) = &mut log {
        l.outages.truncate(MAX_LIST);
    }
    Ok(json!({
        "gateway": gateway,
        "gateway_in_scope": gateway.as_deref().is_some_and(ok),
        "internet_address": address,
        "internet_in_scope": connection::internet_in_scope(h)?,
        "router": router,
        "internet": internet,
        "outages_total": count,
        "log": log,
        "rule": { "fails": FAILS, "interval_s": INTERVAL_S },
    }))
}

pub fn start(h: &Host, env: &Env) -> Result<()> {
    let scope = h.scope()?;
    if !scope.confirmed {
        return Err(Error::new(
            "scope_unconfirmed",
            "the scope is not confirmed",
        ));
    }
    let gateway = env
        .gateway()
        .map_err(|_| Error::new("no_gateway", "no router address is known"))?;
    scope.check(gateway)?;
    let address = connection::internet_address(h)?
        .and_then(|a| IpAddr::from_str(&a).ok())
        .ok_or_else(|| Error::new("internet_not_set", "no internet address is confirmed"))?;
    scope.check(address)?;
    let c = h.conn()?;
    let mut all = store::targets(&c)?;
    let mut save = |name: &str, ip: IpAddr, port: u16| -> Result<(i64, String)> {
        let found = all
            .iter()
            .position(|t| IpAddr::from_str(&t.address) == Ok(ip))
            .map(|i| all.swap_remove(i));
        let mut t = found.unwrap_or_else(|| Target {
            id: 0,
            name: name.into(),
            address: ip.to_string(),
            ports: vec![],
            monitor: true,
            interval_s: INTERVAL_S,
            notes: String::new(),
            created: 0,
        });
        t.monitor = true;
        if t.ports.is_empty() && !probe::icmp_usable(ip) {
            t.ports = vec![port];
        }
        Ok((store::save_target(&c, &t)?, t.address))
    };
    let (router, router_address) = save("Router", gateway, connection::ROUTER_PORT)?;
    let (internet, internet_address) = save("Internet", address, connection::INTERNET_PORT)?;
    store::set_setting(
        &c,
        SETTING,
        &Setup {
            router,
            router_address,
            internet,
            internet_address,
        },
    )
}

struct Words {
    sep: char,
    head: [&'static str; 7],
    days: [&'static str; 11],
    kinds: [&'static str; 4],
    notes: [&'static str; 4],
    week: &'static str,
    month: &'static str,
}

const EN: Words = Words {
    sep: ',',
    head: [
        "What",
        "Start",
        "End",
        "Duration (s)",
        "Start UTC",
        "End UTC",
        "Note",
    ],
    days: [
        "Day",
        "Outages",
        "Internet away (s)",
        "Router away (s)",
        "Measured (s)",
        "Not measured (s)",
        "Available (%)",
        "Average latency (ms)",
        "Worst latency (ms)",
        "Checks",
        "Single missed checks",
    ],
    kinds: ["ok", "Internet away", "Router away", "not measured"],
    notes: [
        "started earlier or at this time",
        "ended later or at this time",
        "still going on",
        "router not measured",
    ],
    week: "Last 7 days",
    month: "Last 30 days",
};

const DE: Words = Words {
    sep: ';',
    head: [
        "Was",
        "Beginn",
        "Ende",
        "Dauer (s)",
        "Beginn UTC",
        "Ende UTC",
        "Hinweis",
    ],
    days: [
        "Tag",
        "Ausfälle",
        "Internet weg (s)",
        "Router weg (s)",
        "Gemessen (s)",
        "Nicht gemessen (s)",
        "Verfügbar (%)",
        "Mittlere Latenz (ms)",
        "Schlechteste Latenz (ms)",
        "Prüfungen",
        "Einzelne verpasste Prüfungen",
    ],
    kinds: ["ok", "Internet weg", "Router weg", "nicht gemessen"],
    notes: [
        "Beginn zu dieser Zeit oder früher",
        "Ende zu dieser Zeit oder später",
        "dauert an",
        "Router nicht gemessen",
    ],
    week: "Letzte 7 Tage",
    month: "Letzte 30 Tage",
};

fn kind_text(w: &Words, k: Kind) -> &'static str {
    w.kinds[match k {
        Kind::Ok => 0,
        Kind::Internet => 1,
        Kind::Router => 2,
        Kind::Unmeasured => 3,
    }]
}

fn note(w: &Words, o: &Outage) -> String {
    [
        (o.start_open, 0),
        (o.end_open, 1),
        (o.ongoing, 2),
        (!o.router_known, 3),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, i)| w.notes[*i])
    .collect::<Vec<_>>()
    .join(" / ")
}

fn row(w: &Words, cells: &[String]) -> String {
    let mut s = cells
        .iter()
        .map(|c| {
            if c.contains([w.sep, '"', '\n']) {
                format!("\"{}\"", c.replace('"', "\"\""))
            } else {
                c.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(&w.sep.to_string());
    s.push_str("\r\n");
    s
}

pub fn csv(l: &Log, lang: &str, tz: Offset) -> (String, String) {
    let w = if lang == "de" { &DE } else { &EN };
    let cells = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut a = String::from("\u{feff}");
    a.push_str(&row(w, &cells(&w.head)));
    let from = l.days.last().map_or(i64::MIN, |d| d.from);
    let mut rows: Vec<(i64, i64, Kind, String)> = l
        .outages
        .iter()
        .map(|o| (o.from, o.to, o.kind, note(w, o)))
        .chain(
            l.segments
                .iter()
                .filter(|x| x.kind == Kind::Unmeasured && x.to > from)
                .map(|x| (x.from, x.to, x.kind, String::new())),
        )
        .collect();
    rows.sort_by_key(|x| std::cmp::Reverse((x.0, x.1)));
    for (f, t, k, n) in rows {
        a.push_str(&row(
            w,
            &[
                kind_text(w, k).to_string(),
                localtime::clock(f, tz),
                localtime::clock(t, tz),
                ((t - f) / 1000).to_string(),
                iso(f),
                iso(t),
                n,
            ],
        ));
    }
    let mut b = String::from("\u{feff}");
    b.push_str(&row(w, &cells(&w.days)));
    let num = |v: Option<f64>| v.map(|x| format!("{x:.3}")).unwrap_or_default();
    let mut line = |name: &str, t: &Totals| {
        b.push_str(&row(
            w,
            &[
                name.to_string(),
                t.outages.to_string(),
                (t.internet_ms / 1000).to_string(),
                (t.router_ms / 1000).to_string(),
                (t.measured_ms / 1000).to_string(),
                (t.unmeasured_ms / 1000).to_string(),
                num(t.pct),
                num(t.avg_ms),
                num(t.max_ms),
                t.checks.to_string(),
                t.missed.to_string(),
            ],
        ));
    };
    for d in &l.days {
        line(&d.date, &d.totals);
    }
    line(w.week, &l.week);
    line(w.month, &l.month);
    (a, b)
}

pub fn export(h: &Host, dir: &Path, lang: &str) -> Result<Value> {
    crate::report::check_dir(dir)?;
    let l = read(h, DAYS)?
        .ok_or_else(|| Error::new("netlog_not_set", "the internet log is not set up"))?;
    let (outages, days) = csv(&l, lang, &localtime::system_offset);
    let t = stamp(now_ms());
    let a = create_new(
        dir,
        &format!("opennet-internet-log-{t}"),
        "csv",
        outages.as_bytes(),
    )?;
    let b = create_new(
        dir,
        &format!("opennet-internet-days-{t}"),
        "csv",
        days.as_bytes(),
    )?;
    Ok(json!({ "outages": a.display().to_string(), "days": b.display().to_string() }))
}

pub fn for_report(h: &Host, from: i64, days: usize) -> Result<Value> {
    let (router, internet) = setup(h)?;
    let Some(mut l) = read(h, days)? else {
        return Ok(Value::Null);
    };
    let today = l.days.first().map(|d| d.totals.clone());
    l.days.retain(|d| d.to > from);
    l.outages.retain(|o| o.to > from);
    let total = l.outages.len();
    l.outages.truncate(MAX_LIST);
    let tz = &localtime::system_offset;
    let local = |ms: i64| {
        format!(
            "{} {}",
            localtime::clock(ms, tz),
            localtime::offset_text(ms, tz)
        )
    };
    let rows: Vec<Value> = l
        .outages
        .iter()
        .map(|o| {
            let mut v = json!(o);
            v["start"] = json!(local(o.from));
            v["end"] = json!(local(o.to));
            v["what"] = json!(kind_text(&EN, o.kind));
            v["note"] = json!(note(&EN, o));
            v
        })
        .collect();
    Ok(json!({
        "router": router.map(|t| t.address),
        "internet": internet.map(|t| t.address),
        "rule": { "fails": FAILS },
        "first": l.first.map(local),
        "today": today,
        "week": l.week,
        "month": l.month,
        "days": l.days,
        "outages": rows,
        "outages_total": total,
    }))
}

pub fn duration(ms: i64) -> String {
    let s = ms / 1000;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

pub fn markdown(v: &Value) -> String {
    let mut s = String::from("\n## Internet log\n\n");
    if v.is_null() {
        s.push_str("Not set up.\n");
        return s;
    }
    let text = |x: &Value| x.as_str().unwrap_or("–").to_string();
    let dur = |x: &Value| duration(x.as_i64().unwrap_or(0));
    let ms = |x: &Value| {
        x.as_f64()
            .map(|p| format!("{p:.1} ms"))
            .unwrap_or_else(|| "–".into())
    };
    let _ = writeln!(
        s,
        "Router {}, internet address {}. First check: {}. An outage is at least {FAILS} failed checks in a row; times without checks are \"not measured\" and count neither as outage nor as available.\n",
        text(&v["router"]),
        text(&v["internet"]),
        text(&v["first"])
    );
    let _ = writeln!(s, "| Period | Outages | Internet away | Router away | Not measured | Available | Avg latency | Worst latency |\n|---|---|---|---|---|---|---|---|");
    let mut line = |name: String, t: &Value| {
        let _ = writeln!(
            s,
            "| {name} | {} | {} | {} | {} | {} | {} | {} |",
            t["outages"],
            dur(&t["internet_ms"]),
            dur(&t["router_ms"]),
            dur(&t["unmeasured_ms"]),
            t["pct"]
                .as_f64()
                .map(|p| format!("{p:.3} %"))
                .unwrap_or_else(|| "not measured".into()),
            ms(&t["avg_ms"]),
            ms(&t["max_ms"])
        );
    };
    line("Today".into(), &v["today"]);
    line("Last 7 days".into(), &v["week"]);
    line("Last 30 days".into(), &v["month"]);
    for d in v["days"].as_array().into_iter().flatten() {
        line(text(&d["date"]), &d["totals"]);
    }
    let list = v["outages"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        s.push_str("\nNo outages in this period.\n");
        return s;
    }
    s.push_str("\n| What | Start (local time) | End (local time) | Duration | Note |\n|---|---|---|---|---|\n");
    for o in &list {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} |",
            text(&o["what"]),
            text(&o["start"]),
            text(&o["end"]),
            duration(o["to"].as_i64().unwrap_or(0) - o["from"].as_i64().unwrap_or(0)),
            text(&o["note"])
        );
    }
    let total = v["outages_total"].as_u64().unwrap_or(0);
    if total > list.len() as u64 {
        let _ = writeln!(
            s,
            "\n{} older outages are not listed.",
            total - list.len() as u64
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;
    const NOON: i64 = 1_796_299_200_000;
    const UTC: Offset<'static> = &|_| 0;

    fn series(from: i64, pattern: &str) -> Vec<Sample> {
        pattern
            .chars()
            .enumerate()
            .filter(|(_, c)| *c != ' ')
            .map(|(i, c)| Sample {
                at: from + i as i64 * MIN,
                up: c == '.',
                rtt_ms: (c == '.').then_some(10.0),
                interval_s: 60,
            })
            .collect()
    }

    fn at_noon(i: &str, r: &str) -> Log {
        let now = NOON + (i.len() as i64 - 1) * MIN;
        analyse(&series(NOON, i), &series(NOON, r), now, 30, UTC)
    }

    #[test]
    fn single_miss_is_no_outage_but_two_are() {
        let l = at_noon("..x..x..", "........");
        assert!(l.outages.is_empty());
        let t = &l.days[0].totals;
        assert_eq!((t.missed, t.checks, t.pct), (2, 8, Some(100.0)));
        let l = at_noon("..xx..", "......");
        assert_eq!(l.outages.len(), 1);
        let o = &l.outages[0];
        assert_eq!((o.from, o.to), (NOON + 2 * MIN, NOON + 4 * MIN));
        assert_eq!(o.kind, Kind::Internet);
        assert!(!o.start_open && !o.end_open && !o.ongoing && o.router_known);
        let t = &l.days[0].totals;
        assert_eq!(
            (t.internet_ms, t.router_ms, t.measured_ms),
            (2 * MIN, 0, 5 * MIN)
        );
        assert_eq!(t.pct, Some(60.0));
    }

    #[test]
    fn router_and_internet_are_told_apart() {
        let l = at_noon("..xxxx..", "..xxxx..");
        assert_eq!(l.outages[0].kind, Kind::Router);
        let l = at_noon("..xxxxxx..", "....xx....");
        let k: Vec<_> = l
            .outages
            .iter()
            .rev()
            .map(|o| (o.kind, o.to - o.from))
            .collect();
        assert_eq!(
            k,
            vec![
                (Kind::Internet, 2 * MIN),
                (Kind::Router, 2 * MIN),
                (Kind::Internet, 2 * MIN)
            ]
        );
        assert!(l.outages.iter().all(|o| !o.start_open && !o.end_open));
        let l = at_noon("........", "..xxxx..");
        assert!(
            l.outages.is_empty(),
            "internet answered, router only silent"
        );
        let l = at_noon("..xx..", "      ");
        assert!(!l.outages[0].router_known);
        assert_eq!(l.outages[0].kind, Kind::Internet);
    }

    #[test]
    fn checks_a_few_seconds_apart_belong_together() {
        let i = series(NOON, "..xx..");
        let r: Vec<_> = series(NOON, "..xx..")
            .into_iter()
            .map(|s| Sample {
                at: s.at + 2100,
                ..s
            })
            .collect();
        let l = analyse(&i, &r, NOON + 5 * MIN + 3000, 30, UTC);
        assert_eq!(l.outages.len(), 1);
        assert_eq!(l.outages[0].kind, Kind::Router);
    }

    #[test]
    fn gaps_are_not_measured_and_never_an_outage() {
        let l = at_noon("..x      x..", "............");
        assert!(l.outages.is_empty(), "two misses with a gap between");
        let t = &l.days[0].totals;
        assert_eq!(t.measured_ms, 4 * MIN);
        assert_eq!(t.unmeasured_ms, 12 * 3_600_000 + 7 * MIN);
        let l = at_noon("..xx     ..", "...........");
        let o = &l.outages[0];
        assert_eq!((o.to - o.from, o.end_open, o.ongoing), (MIN, true, false));
        let l = at_noon("..     xx..", "...........");
        assert!(l.outages[0].start_open);
        assert_eq!(l.outages[0].from, NOON + 7 * MIN);
        let l = analyse(&series(NOON, ".."), &[], NOON + 2 * 3_600_000, 30, UTC);
        assert_eq!(l.days[0].segments.last().unwrap().kind, Kind::Unmeasured);
        assert_eq!(l.until, NOON + 2 * 3_600_000);
        assert_eq!(l.days[0].totals.measured_ms, MIN);
    }

    #[test]
    fn gap_border_is_one_and_a_half_intervals_plus_thirty_seconds() {
        let two = |dt: i64, interval_s: i64| {
            let s = |at| Sample {
                at,
                up: true,
                rtt_ms: None,
                interval_s,
            };
            analyse(&[s(NOON), s(NOON + dt)], &[], NOON + dt, 1, UTC).days[0]
                .totals
                .measured_ms
        };
        assert_eq!(two(120_000, 60), 120_000);
        assert_eq!(two(120_001, 60), 0);
        assert_eq!(two(480_000, 300), 480_000);
        assert_eq!(two(480_001, 300), 0);
        assert_eq!(two(75_000, 0), 75_000);
    }

    #[test]
    fn ongoing_outage_and_empty_log() {
        let l = at_noon("..xxx", ".....");
        assert!(l.outages[0].ongoing && !l.outages[0].end_open);
        let l = analyse(&[], &[], NOON, 30, UTC);
        assert_eq!(l.days.len(), 30);
        assert_eq!(l.month.pct, None);
        assert_eq!(l.days[1].totals.unmeasured_ms, 86_400_000);
        let l = analyse(&series(NOON + 9 * MIN, "xxx"), &[], NOON, 30, UTC);
        assert!(l.outages.is_empty(), "checks from the future are ignored");
    }

    #[test]
    fn outage_over_midnight_counts_once_and_is_split_by_day() {
        let start = NOON + 12 * 3_600_000 - 3 * MIN;
        let i = series(start, ".xxxxx.");
        let l = analyse(&i, &i, start + 6 * MIN, 30, UTC);
        assert_eq!(l.outages.len(), 1);
        assert_eq!((l.days[0].totals.outages, l.days[1].totals.outages), (1, 1));
        assert_eq!(l.week.outages, 1);
        assert_eq!(l.days[1].totals.router_ms, 2 * MIN);
        assert_eq!(l.days[0].totals.router_ms, 3 * MIN);
        assert_eq!(l.week.router_ms, 5 * MIN);
        let i = series(start, ".xx....");
        let l = analyse(&i, &[], start + 6 * MIN, 30, UTC);
        assert_eq!((l.days[0].totals.outages, l.days[1].totals.outages), (0, 1));
    }

    #[test]
    fn time_zone_moves_days_but_not_outages() {
        let start = NOON + 11 * 3_600_000;
        let i = series(start, "..xx..");
        let now = start + 5 * MIN;
        let a = analyse(&i, &[], now, 30, UTC);
        let b = analyse(&i, &[], now, 30, &|_| 3 * 3600);
        assert_eq!(a.outages, b.outages);
        assert_eq!(a.days[0].date, "2026-12-03");
        assert_eq!(b.days[0].date, "2026-12-04");
        assert_eq!(a.week.internet_ms, b.week.internet_ms);
    }

    #[test]
    fn summer_time_days_have_23_and_25_hours() {
        let spring = 1_774_746_000_000;
        let autumn = 1_792_890_000_000;
        assert_eq!(iso(spring), "2026-03-29T01:00:00Z");
        assert_eq!(iso(autumn), "2026-10-25T01:00:00Z");
        let zurich = move |ms: i64| {
            if (spring..autumn).contains(&ms) {
                7200
            } else {
                3600
            }
        };
        let len = |now: i64| {
            let l = analyse(&[], &[], now, 2, &zurich);
            (l.days[1].date.clone(), l.days[1].to - l.days[1].from)
        };
        assert_eq!(
            len(spring + 86_400_000),
            ("2026-03-29".into(), 23 * 3_600_000)
        );
        assert_eq!(
            len(autumn + 86_400_000),
            ("2026-10-25".into(), 25 * 3_600_000)
        );
        let i = series(autumn - 5 * MIN, "...xxxx...");
        let l = analyse(&i, &[], autumn + 4 * MIN, 1, &zurich);
        assert_eq!(l.outages[0].to - l.outages[0].from, 4 * MIN);
    }

    #[test]
    fn csv_has_outages_gaps_and_totals() {
        let l = at_noon("..xx..    ..", "............");
        let (a, b) = csv(&l, "de", &|_| 3600);
        assert!(a.starts_with("\u{feff}Was;Beginn;Ende;"), "{a}");
        assert!(a.contains("Internet weg;2026-12-03 13:02:00;2026-12-03 13:04:00;120;2026-12-03T12:02:00Z;2026-12-03T12:04:00Z;\r\n"), "{a}");
        assert!(
            a.contains("nicht gemessen;2026-12-03 13:05:00;2026-12-03 13:10:00;300;"),
            "{a}"
        );
        assert!(b.contains("\r\n2026-12-03;1;120;0;"), "{b}");
        assert!(b.contains("Letzte 30 Tage;1;"), "{b}");
        let (a, _) = csv(&l, "en", UTC);
        assert!(a.contains("Internet away,2026-12-03 12:02:00,"), "{a}");
    }
}
