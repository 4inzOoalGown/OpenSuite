use crate::cost::Cost;
use crate::{Error, Result};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_BUCKETS: usize = 200;
const MAX_REASONS: usize = 10;
const MAX_MATERIALS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Days30,
    Year,
    All,
}

impl Period {
    pub fn parse(s: &str) -> Result<Period> {
        match s {
            "30d" => Ok(Period::Days30),
            "1y" => Ok(Period::Year),
            "all" => Ok(Period::All),
            _ => Err(Error::invalid(
                "period",
                "the period must be 30d, 1y or all",
            )),
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Period::Days30 => "30d",
            Period::Year => "1y",
            Period::All => "all",
        }
    }
}

struct Print {
    key: String,
    printer: String,
    file: String,
    started: String,
    ended: String,
    state: String,
    duration_s: Option<f64>,
    grams: Option<f64>,
    grams_source: Option<String>,
    material: Option<String>,
    message: Option<String>,
    cost: Option<Cost>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Money {
    pub currency: String,
    pub filament: f64,
    pub energy: f64,
    pub wear: f64,
    pub total: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Totals {
    pub prints: u64,
    pub finished: u64,
    pub cancelled: u64,
    pub failed: u64,
    pub success_rate: Option<f64>,
    pub hours: f64,
    pub grams: f64,
    pub grams_unknown: u64,
    pub costs: Vec<Money>,
    pub cost_incomplete: u64,
}

impl Totals {
    fn add(&mut self, p: &Print) {
        self.prints += 1;
        match p.state.as_str() {
            "finished" => self.finished += 1,
            "cancelled" => self.cancelled += 1,
            _ => self.failed += 1,
        }
        self.success_rate = Some(self.finished as f64 / self.prints as f64);
        self.hours += p.duration_s.unwrap_or(0.0) / 3600.0;
        match p.grams {
            Some(g) => self.grams += g,
            None => self.grams_unknown += 1,
        }
        if !p.cost.as_ref().is_some_and(|c| c.complete) {
            self.cost_incomplete += 1;
        }
        let Some((c, total)) = p.cost.as_ref().and_then(|c| Some((c, c.total?))) else {
            return;
        };
        let i = match self.costs.iter().position(|m| m.currency == c.currency) {
            Some(i) => i,
            None => {
                self.costs.push(Money {
                    currency: c.currency.clone(),
                    ..Money::default()
                });
                self.costs.len() - 1
            }
        };
        let m = &mut self.costs[i];
        m.filament += c.filament.unwrap_or(0.0);
        m.energy += c.energy.unwrap_or(0.0);
        m.wear += c.wear.unwrap_or(0.0);
        m.total += total;
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PrinterStats {
    pub key: String,
    pub name: String,
    #[serde(flatten)]
    pub totals: Totals,
}

#[derive(Debug, Clone, Serialize)]
pub struct Bucket {
    pub date: String,
    #[serde(flatten)]
    pub totals: Totals,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaterialUse {
    pub material: Option<String>,
    pub grams: f64,
    pub prints: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reason {
    pub reason: Option<String>,
    pub prints: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    pub period: &'static str,
    pub unit: &'static str,
    pub total: Totals,
    pub printers: Vec<PrinterStats>,
    pub buckets: Vec<Bucket>,
    pub materials: Vec<MaterialUse>,
    pub reasons: Vec<Reason>,
}

fn load(c: &Connection, period: Period) -> Result<Vec<Print>> {
    let from = match period {
        Period::Days30 => {
            "CAST(strftime('%s','now','localtime','start of day','-29 days','utc') AS INTEGER) * 1000"
        }
        Period::Year => {
            "CAST(strftime('%s','now','localtime','start of month','-11 months','utc') AS INTEGER) * 1000"
        }
        Period::All => "0",
    };
    let mut s = c.prepare(&format!(
        "SELECT h.printer_id, h.printer_name, p.name, h.file,
           strftime('%Y-%m-%d %H:%M', h.started / 1000, 'unixepoch', 'localtime'),
           strftime('%Y-%m-%d %H:%M', h.ended / 1000, 'unixepoch', 'localtime'),
           h.state, h.duration_s, h.filament_g, h.filament_source, h.material, h.message, h.cost
         FROM history h LEFT JOIN printers p ON p.id = h.printer_id AND p.created <= h.ended
         WHERE h.ended IS NOT NULL AND h.state != 'printing' AND h.ended >= {from}
         ORDER BY h.ended, h.id"
    ))?;
    let v = s
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            let then: String = r.get(1)?;
            let now: Option<String> = r.get(2)?;
            let cost: Option<String> = r.get(12)?;
            let known = |v: Option<f64>| v.filter(|x| x.is_finite() && *x >= 0.0);
            Ok(Print {
                key: match &now {
                    Some(_) => format!("id:{id}"),
                    None => format!("gone:{then}"),
                },
                printer: now.unwrap_or(then),
                file: r.get(3)?,
                started: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                ended: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                state: r.get(6)?,
                duration_s: known(r.get(7)?),
                grams: known(r.get(8)?),
                grams_source: r.get(9)?,
                material: r.get(10)?,
                message: r.get(11)?,
                cost: cost.and_then(|s| serde_json::from_str(&s).ok()),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

fn axis(
    c: &Connection,
    period: Period,
    first: Option<&str>,
) -> Result<(&'static str, Vec<String>)> {
    let day = first.and_then(|f| f.get(..10)).unwrap_or("");
    let months: i64 = c.query_row(
        "SELECT COALESCE((strftime('%Y','now','localtime') - strftime('%Y',?1)) * 12 + strftime('%m','now','localtime') - strftime('%m',?1), 0)",
        [day],
        |r| r.get(0),
    )?;
    let (unit, fmt, start, step) = match period {
        Period::Days30 => (
            "day",
            "%Y-%m-%d",
            "date('now','localtime','-29 days')",
            "+1 day",
        ),
        Period::Year => (
            "month",
            "%Y-%m",
            "date('now','localtime','start of month','-11 months')",
            "+1 month",
        ),
        Period::All if months < 36 => ("month", "%Y-%m", "date(?1,'start of month')", "+1 month"),
        Period::All => ("year", "%Y", "date(?1,'start of year')", "+1 year"),
    };
    let mut s = c.prepare(&format!(
        "WITH RECURSIVE d(x) AS (SELECT {start} WHERE ?1 IS NOT NULL UNION ALL
           SELECT date(x,'{step}') FROM d WHERE date(x,'{step}') <= date('now','localtime'))
         SELECT strftime('{fmt}', x) FROM d WHERE x IS NOT NULL LIMIT ?2"
    ))?;
    let v = s
        .query_map(params![day, MAX_BUCKETS as i64], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok((unit, v))
}

pub fn stats(c: &Connection, period: Period, printer: Option<&str>) -> Result<Stats> {
    let all = load(c, period)?;
    let mut printers: Vec<PrinterStats> = Vec::new();
    for p in &all {
        let i = match printers.iter().position(|x| x.key == p.key) {
            Some(i) => i,
            None => {
                printers.push(PrinterStats {
                    key: p.key.clone(),
                    name: p.printer.clone(),
                    totals: Totals::default(),
                });
                printers.len() - 1
            }
        };
        printers[i].totals.add(p);
    }
    printers.sort_by_key(|p| p.name.to_lowercase());

    let rows: Vec<&Print> = all
        .iter()
        .filter(|p| printer.is_none_or(|k| k == p.key))
        .collect();
    let (unit, dates) = axis(c, period, rows.first().map(|p| p.ended.as_str()))?;
    let mut buckets: Vec<Bucket> = dates
        .into_iter()
        .map(|date| Bucket {
            date,
            totals: Totals::default(),
        })
        .collect();
    let mut total = Totals::default();
    let mut materials: BTreeMap<Option<String>, MaterialUse> = BTreeMap::new();
    let mut reasons: BTreeMap<Option<String>, u64> = BTreeMap::new();
    for p in rows {
        total.add(p);
        if let Some(b) = buckets.iter_mut().find(|b| p.ended.starts_with(&b.date)) {
            b.totals.add(p);
        }
        if let Some(g) = p.grams {
            let name = p
                .material
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty());
            let m = materials
                .entry(name.map(str::to_uppercase))
                .or_insert_with(|| MaterialUse {
                    material: name.map(str::to_string),
                    grams: 0.0,
                    prints: 0,
                });
            m.grams += g;
            m.prints += 1;
        }
        if p.state == "error" {
            let r = p
                .message
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty());
            *reasons
                .entry(r.map(|m| m.chars().take(300).collect()))
                .or_default() += 1;
        }
    }
    let mut materials: Vec<MaterialUse> = materials.into_values().collect();
    materials.sort_by(|a, b| b.grams.total_cmp(&a.grams));
    materials.truncate(MAX_MATERIALS);
    let mut reasons: Vec<Reason> = reasons
        .into_iter()
        .map(|(reason, prints)| Reason { reason, prints })
        .collect();
    reasons.sort_by_key(|r| (std::cmp::Reverse(r.prints), r.reason.is_none()));
    reasons.truncate(MAX_REASONS);
    Ok(Stats {
        period: period.as_str(),
        unit,
        total,
        printers,
        buckets,
        materials,
        reasons,
    })
}

const HEAD_EN: [&str; 18] = [
    "Started",
    "Ended",
    "Printer",
    "File",
    "Result",
    "Failure reason",
    "Duration (h)",
    "Material",
    "Filament (g)",
    "Filament source",
    "Currency",
    "Filament cost",
    "Electricity cost",
    "Wear cost",
    "Known cost",
    "Cost complete",
    "Price per g",
    "Price per kWh",
];
const HEAD_DE: [&str; 18] = [
    "Gestartet",
    "Beendet",
    "Drucker",
    "Datei",
    "Ergebnis",
    "Fehlergrund",
    "Dauer (h)",
    "Material",
    "Filament (g)",
    "Filamentquelle",
    "Währung",
    "Filamentkosten",
    "Stromkosten",
    "Verschleiss",
    "Bekannte Kosten",
    "Kosten vollständig",
    "Preis pro g",
    "Preis pro kWh",
];

fn field(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains(['"', ',', ';', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn num(v: Option<f64>, digits: usize) -> String {
    v.map(|x| format!("{x:.digits$}")).unwrap_or_default()
}

pub fn csv(
    c: &Connection,
    period: Period,
    printer: Option<&str>,
    german: bool,
) -> Result<(String, usize)> {
    let word = |en: &'static str, de: &'static str| if german { de } else { en };
    let sep = if german { ";" } else { "," };
    let mut out = String::from("\u{feff}");
    let mut line = |cells: &[String]| {
        out.push_str(&cells.join(sep));
        out.push_str("\r\n");
    };
    line(&(if german { HEAD_DE } else { HEAD_EN }).map(field));
    let mut n = 0;
    for p in load(c, period)? {
        if printer.is_some_and(|k| k != p.key) {
            continue;
        }
        n += 1;
        let k = p.cost.clone().unwrap_or_default();
        line(&[
            p.started,
            p.ended,
            field(&p.printer),
            field(&p.file),
            match p.state.as_str() {
                "finished" => word("Finished", "Fertig"),
                "cancelled" => word("Cancelled", "Abgebrochen"),
                _ => word("Failed", "Fehlgeschlagen"),
            }
            .into(),
            field(p.message.as_deref().unwrap_or("")),
            num(p.duration_s.map(|s| s / 3600.0), 3),
            field(p.material.as_deref().unwrap_or("")),
            num(p.grams, 2),
            match p.grams_source.as_deref() {
                Some("reported") => word("Printer", "Drucker"),
                Some("estimated") => word("Estimated", "Geschätzt"),
                _ => "",
            }
            .into(),
            field(&k.currency),
            num(k.filament, 4),
            num(k.energy, 4),
            num(k.wear, 4),
            num(k.total, 4),
            if k.complete {
                word("Yes", "Ja")
            } else {
                word("No", "Nein")
            }
            .into(),
            num(k.price_g, 6),
            num(k.kwh_price, 4),
        ]);
    }
    Ok((out, n))
}

pub fn write_new(dir: &Path, stem: &str, ext: &str, text: &str) -> Result<PathBuf> {
    if !dir.is_absolute() {
        return Err(Error::new("not_absolute", "the path must be absolute")
            .with("path", dir.display().to_string()));
    }
    let md = std::fs::metadata(dir).map_err(|e| Error::io(dir, &e))?;
    if !md.is_dir() {
        return Err(
            Error::new("not_a_folder", "not a folder").with("path", dir.display().to_string())
        );
    }
    for i in 1..1000 {
        let p = dir.join(if i == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{i}.{ext}")
        });
        let mut f = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&p, &e)),
        };
        if let Err(e) = f.write_all(text.as_bytes()).and_then(|_| f.sync_all()) {
            drop(f);
            let _ = std::fs::remove_file(&p);
            return Err(Error::io(&p, &e));
        }
        return Ok(p);
    }
    Err(Error::new("io", "too many files with the same name"))
}
