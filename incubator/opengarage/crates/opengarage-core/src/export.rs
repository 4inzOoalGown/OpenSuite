use crate::consumption::{self, Consumption};
use crate::costs::{self, Entry};
use crate::maintenance::{self, ItemEvent};
use crate::money::{format_minor, Currency};
use crate::odo::{self, Reading};
use crate::records::{self, Cost, Document, Fuel, Item, Part, Service, Vehicle};
use crate::reminders::{self, Lead, Reminder};
use crate::{Date, Error, Result};
use rusqlite::Connection;

pub const CSV_KINDS: &[&str] = &[
    "fuel",
    "services",
    "costs",
    "odometer",
    "parts",
    "reminders",
];

pub struct Data {
    pub vehicle: Vehicle,
    pub readings: Vec<Reading>,
    pub fuels: Vec<Fuel>,
    pub services: Vec<Service>,
    pub costs: Vec<Cost>,
    pub parts: Vec<Part>,
    pub items: Vec<Item>,
    pub documents: Vec<Document>,
    pub events: Vec<ItemEvent>,
    pub lead: Lead,
}

impl Data {
    pub fn load(c: &Connection, vid: i64) -> Result<Data> {
        Ok(Data {
            vehicle: records::vehicle(c, vid)?,
            readings: odo::readings(c, vid)?,
            fuels: records::fuels(c, vid)?,
            services: records::services(c, vid)?,
            costs: records::costs(c, vid)?,
            parts: records::parts(c, vid)?,
            items: records::items(c, vid)?,
            documents: records::documents(c, vid)?,
            events: maintenance::events(c, vid)?,
            lead: maintenance::lead(c)?,
        })
    }
    pub fn entries(&self) -> Vec<Entry> {
        costs::entries(
            &self.fuels,
            &self.services,
            &self.costs,
            &self.parts,
            self.vehicle.currency,
        )
    }
    pub fn consumption(&self) -> Consumption {
        consumption::compute(&self.fuels, &self.readings)
    }
    pub fn reminders(&self, today: Date) -> Vec<Reminder> {
        let mut r: Vec<Reminder> = self
            .items
            .iter()
            .map(|i| {
                reminders::for_item(
                    &self.vehicle,
                    i,
                    &self.services,
                    &self.readings,
                    today,
                    self.lead,
                    &self.events,
                )
            })
            .collect();
        reminders::sort(&mut r);
        r
    }
    pub fn expiries(&self, today: Date) -> Vec<Reminder> {
        let mut r: Vec<Reminder> = self
            .documents
            .iter()
            .filter_map(|d| reminders::for_document(&self.vehicle, d, today, self.lead))
            .collect();
        reminders::sort(&mut r);
        r
    }
    pub fn all_reminders(&self, today: Date) -> Vec<Reminder> {
        let mut r = self.reminders(today);
        r.extend(self.expiries(today));
        reminders::sort(&mut r);
        r
    }
}

fn cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn opt<T: ToString>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

fn amt(v: Option<i64>) -> String {
    v.map(format_minor).unwrap_or_default()
}

fn milli(v: i64) -> String {
    let s = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    format!("{s}{}.{:03}", a / 1000, a % 1000)
}

fn f2(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.2}")).unwrap_or_default()
}

struct Csv(String);

impl Csv {
    fn new(header: &[&str]) -> Csv {
        Csv(format!("{}\r\n", header.join(",")))
    }
    fn row(&mut self, text: &[usize], cols: Vec<String>) {
        let line: Vec<String> = cols
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if text.contains(&i) {
                    cell(c)
                } else {
                    c.clone()
                }
            })
            .collect();
        self.0.push_str(&line.join(","));
        self.0.push_str("\r\n");
    }
}

pub fn csv(d: &Data, kind: &str, today: Date) -> Result<String> {
    let cur = |c: Option<Currency>| c.unwrap_or(d.vehicle.currency).code().to_string();
    Ok(match kind {
        "fuel" => {
            let cons = d.consumption();
            let mut w = Csv::new(&[
                "date",
                "odometer_km",
                "quantity",
                "unit",
                "full",
                "missed_before",
                "amount",
                "currency",
                "price_per_unit",
                "distance_km",
                "consumption_per_100km",
                "station",
                "note",
            ]);
            for f in &cons.fills {
                let src = d.fuels.iter().find(|x| x.id == Some(f.id));
                w.row(
                    &[11, 12],
                    vec![
                        f.date.to_string(),
                        f.km.to_string(),
                        milli(f.quantity),
                        f.unit.clone(),
                        f.full.to_string(),
                        f.missed.to_string(),
                        amt(f.amount),
                        cur(f.currency),
                        f.price_per_unit
                            .map(|p| format!("{:.3}", p / 100.0))
                            .unwrap_or_default(),
                        opt(f.distance),
                        f2(f.consumption),
                        src.map(|s| s.station.clone()).unwrap_or_default(),
                        src.map(|s| s.note.clone()).unwrap_or_default(),
                    ],
                );
            }
            w.0
        }
        "services" => {
            let mut w = Csv::new(&[
                "date",
                "kind",
                "odometer_km",
                "title",
                "workshop",
                "items",
                "amount",
                "currency",
                "note",
            ]);
            for s in &d.services {
                let items: Vec<String> = s
                    .items
                    .iter()
                    .filter_map(|i| {
                        d.items
                            .iter()
                            .find(|x| x.id == Some(*i))
                            .map(|x| x.name.clone())
                    })
                    .collect();
                w.row(
                    &[3, 4, 5, 8],
                    vec![
                        s.date.to_string(),
                        s.kind.clone(),
                        opt(s.km),
                        s.title.clone(),
                        s.workshop.clone(),
                        items.join("; "),
                        amt(s.amount),
                        cur(s.currency),
                        s.note.clone(),
                    ],
                );
            }
            w.0
        }
        "costs" => {
            let mut w = Csv::new(&[
                "date",
                "category",
                "source",
                "description",
                "amount",
                "currency",
            ]);
            for e in d.entries() {
                w.row(
                    &[3],
                    vec![
                        e.date.to_string(),
                        e.category.clone(),
                        e.source.to_string(),
                        e.label.clone(),
                        format_minor(e.amount),
                        e.currency.code().into(),
                    ],
                );
            }
            w.0
        }
        "odometer" => {
            let mut w = Csv::new(&["date", "km", "effective_km", "source", "replaced"]);
            for r in &d.readings {
                w.row(
                    &[],
                    vec![
                        r.date.to_string(),
                        r.km.to_string(),
                        r.effective.to_string(),
                        r.src.name().into(),
                        r.replaced.to_string(),
                    ],
                );
            }
            w.0
        }
        "parts" => {
            let mut w = Csv::new(&[
                "date",
                "name",
                "part_number",
                "brand",
                "quantity",
                "amount",
                "currency",
                "odometer_km",
                "warranty_until",
                "note",
            ]);
            for p in &d.parts {
                w.row(
                    &[1, 2, 3, 9],
                    vec![
                        p.date.to_string(),
                        p.name.clone(),
                        p.part_number.clone(),
                        p.brand.clone(),
                        p.quantity.to_string(),
                        amt(p.amount),
                        cur(p.currency),
                        opt(p.km),
                        opt(p.warranty_until),
                        p.note.clone(),
                    ],
                );
            }
            w.0
        }
        "reminders" => {
            let mut w = Csv::new(&[
                "item",
                "interval_km",
                "interval_months",
                "last_date",
                "last_km",
                "due_date",
                "due_km",
                "projected_date",
                "next_date",
                "due_by",
                "status",
                "source",
                "postponed_reason",
            ]);
            for r in d.all_reminders(today) {
                w.row(
                    &[0, 12],
                    vec![
                        r.item.clone(),
                        opt(r.interval_km),
                        opt(r.interval_months),
                        opt(r.last_date),
                        opt(r.last_km),
                        opt(r.due_date),
                        opt(r.due_km),
                        opt(r.projected_date),
                        opt(r.next_date),
                        opt(r.due_by),
                        r.status.into(),
                        r.source.into(),
                        r.postponed
                            .as_ref()
                            .map(|p| p.reason.clone())
                            .unwrap_or_default(),
                    ],
                );
            }
            w.0
        }
        _ => return Err(Error::invalid(format!("unknown export {kind:?}"))),
    })
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn group(int: u64, lang: &str) -> String {
    let s = int.to_string();
    let sep = if lang == "de" { '’' } else { ',' };
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

pub fn num(v: f64, decimals: usize, lang: &str) -> String {
    let neg = v < 0.0;
    let s = format!("{:.*}", decimals, v.abs());
    let (i, f) = s.split_once('.').unwrap_or((&s, ""));
    let g = group(i.parse().unwrap_or(0), lang);
    let sign = if neg && s.chars().any(|c| c.is_ascii_digit() && c != '0') {
        "-"
    } else {
        ""
    };
    if f.is_empty() {
        format!("{sign}{g}")
    } else {
        format!("{sign}{g}.{f}")
    }
}

pub fn money(minor: i64, c: Currency, lang: &str) -> String {
    format!("{} {}", c.code(), num(minor as f64 / 100.0, 2, lang))
}

pub fn date(d: Date, lang: &str) -> String {
    let (y, m, dd) = d.ymd();
    if lang == "de" {
        format!("{dd:02}.{m:02}.{y:04}")
    } else {
        format!("{dd:02}/{m:02}/{y:04}")
    }
}

const LABELS: &[(&str, &str, &str)] = &[
    ("title", "Vehicle report", "Fahrzeugbericht"),
    ("diesel", "Diesel", "Diesel"),
    ("generated", "Generated on", "Erstellt am"),
    ("vehicle", "Vehicle", "Fahrzeug"),
    ("kind", "Type", "Art"),
    ("car", "Car", "Auto"),
    ("motorcycle", "Motorcycle", "Motorrad"),
    ("makeModel", "Make and model", "Marke und Modell"),
    ("year", "Year", "Jahrgang"),
    ("vin", "VIN", "Fahrgestellnummer"),
    ("frame", "Frame number", "Rahmennummer"),
    ("plate", "Plate", "Kontrollschild"),
    ("fuel", "Fuel", "Treibstoff"),
    ("purchase", "Purchase", "Kauf"),
    ("currentKm", "Current odometer", "Aktueller Kilometerstand"),
    ("costs", "Running costs", "Betriebskosten"),
    (
        "costsNote",
        "Purchase price excluded. Amounts in different currencies are not converted.",
        "Ohne Kaufpreis. Beträge in verschiedenen Währungen werden nicht umgerechnet.",
    ),
    ("period", "Period", "Zeitraum"),
    ("all", "All time", "Gesamt"),
    ("total", "Total", "Total"),
    ("distance", "Distance", "Gefahrene km"),
    ("perKm", "Cost per km", "Kosten pro km"),
    ("partial", "partly covered", "teilweise erfasst"),
    ("unavailable", "unavailable", "nicht verfügbar"),
    ("category", "Category", "Kategorie"),
    ("consumption", "Consumption", "Verbrauch"),
    ("average", "Average", "Durchschnitt"),
    (
        "segments",
        "Measured segments (full to full)",
        "Messstrecken (voll bis voll)",
    ),
    ("reminders", "Maintenance reminders", "Wartungserinnerungen"),
    ("item", "Item", "Arbeit"),
    ("lastDone", "Last done", "Zuletzt"),
    ("dueDate", "Due date", "Fällig am"),
    ("dueKm", "Due at km", "Fällig bei km"),
    ("projected", "Projected km date", "Prognose km-Termin"),
    ("status", "Status", "Status"),
    (
        "services",
        "Service and repair history",
        "Service- und Reparaturverlauf",
    ),
    ("date", "Date", "Datum"),
    ("titleCol", "Work", "Arbeit"),
    ("workshop", "Workshop", "Werkstatt"),
    ("amount", "Amount", "Betrag"),
    ("fuelLog", "Fuel log", "Tankbuch"),
    ("quantity", "Quantity", "Menge"),
    ("fullFill", "Full", "Voll"),
    ("otherCosts", "Other costs", "Weitere Kosten"),
    ("note", "Note", "Notiz"),
    ("parts", "Replacement parts", "Ersatzteile"),
    ("name", "Name", "Bezeichnung"),
    ("partNo", "Part number", "Teilenummer"),
    ("documents", "Documents", "Dokumente"),
    ("none", "No entries", "Keine Einträge"),
    ("yes", "yes", "ja"),
    ("no", "no", "nein"),
    ("records", "records", "Datensätze"),
    ("status.overdue", "overdue", "überfällig"),
    ("status.due", "due", "fällig"),
    ("status.soon", "due soon", "bald fällig"),
    ("status.ok", "ok", "in Ordnung"),
    ("status.unknown", "unknown", "unbekannt"),
    ("service", "Service", "Service"),
    ("repair", "Repair", "Reparatur"),
    ("inspection", "Inspection (MOT)", "Prüfung (MFK)"),
    ("maintenance", "Maintenance", "Wartung"),
    ("insurance", "Insurance", "Versicherung"),
    ("tax", "Tax", "Steuer"),
    ("registration", "Registration", "Zulassung"),
    ("vignette", "Vignette", "Vignette"),
    ("parking", "Parking", "Parkieren"),
    ("toll", "Toll", "Maut"),
    ("cleaning", "Cleaning", "Reinigung"),
    ("equipment", "Equipment", "Zubehör"),
    ("other", "Other", "Übrige"),
    ("petrol", "Petrol", "Benzin"),
    ("electric", "Electric", "Elektrisch"),
    ("hybrid", "Hybrid", "Hybrid"),
    ("plugin_hybrid", "Plug-in hybrid", "Plug-in-Hybrid"),
    ("lpg", "LPG", "Autogas (LPG)"),
    ("cng", "CNG", "Erdgas (CNG)"),
];

fn tr(lang: &str, k: &str) -> String {
    LABELS
        .iter()
        .find(|(key, _, _)| *key == k)
        .map_or(k, |(_, en, de)| if lang == "de" { de } else { en })
        .to_string()
}

pub fn html(d: &Data, lang: &str, today: Date) -> String {
    let lang = if lang == "de" { "de" } else { "en" };
    let t = |k: &str| esc(&tr(lang, k));
    let v = &d.vehicle;
    let km = |x: i64| num(x as f64, 0, lang);
    let money = |a: i64, c: Currency| money(a, c, lang);
    let date = |x: Date| date(x, lang);
    let mut h = String::new();
    let push = |h: &mut String, s: String| h.push_str(&s);
    push(&mut h, format!("<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<title>{} – {}</title>\n<style>\n{}\n</style>\n</head>\n<body>\n", if lang == "de" { "de-CH" } else { "en-GB" }, t("title"), esc(&v.name), STYLE));
    push(
        &mut h,
        format!(
            "<header><h1>{} – {}</h1><p>{} {} · OpenGarage {}</p></header>\n",
            t("title"),
            esc(&v.name),
            t("generated"),
            date(today),
            env!("CARGO_PKG_VERSION")
        ),
    );
    let cur = odo::current(&d.readings);
    let mut rows = vec![
        (t("kind"), t(&v.kind)),
        (
            t("makeModel"),
            esc(format!("{} {}", v.make, v.model).trim()),
        ),
        (t("year"), v.year.map(|y| y.to_string()).unwrap_or_default()),
        (
            t(if v.id_kind == "frame" { "frame" } else { "vin" }),
            esc(v.vin.as_deref().unwrap_or("")),
        ),
        (t("plate"), esc(&v.plate)),
        (t("fuel"), t(&v.fuel)),
        (
            t("currentKm"),
            cur.map(|c| format!("{} km ({})", km(c.1), date(c.0)))
                .unwrap_or_else(|| t("unavailable")),
        ),
    ];
    let mut p = Vec::new();
    if let Some(x) = v.purchase_date {
        p.push(date(x));
    }
    if let Some(x) = v.purchase_price {
        p.push(money(x, v.currency));
    }
    if let Some(x) = v.purchase_km {
        p.push(format!("{} km", km(x)));
    }
    rows.push((t("purchase"), esc(&p.join(" · "))));
    push(
        &mut h,
        format!(
            "<section id=\"vehicle\"><h2>{}</h2><table class=\"kv\">",
            t("vehicle")
        ),
    );
    for (k, val) in rows {
        push(&mut h, format!("<tr><th>{k}</th><td>{val}</td></tr>"));
    }
    h.push_str("</table></section>\n");

    let es = d.entries();
    let rep = costs::report(&es, &d.readings);
    push(
        &mut h,
        format!(
            "<section id=\"costs\"><h2>{}</h2><p class=\"note\">{}</p>",
            t("costs"),
            t("costsNote")
        ),
    );
    if rep.currencies.is_empty() {
        push(&mut h, format!("<p>{}</p>", t("none")));
    } else {
        push(&mut h, format!("<table><thead><tr><th>{}</th><th class=\"n\">{}</th><th class=\"n\">{}</th><th class=\"n\">{}</th></tr></thead><tbody>", t("period"), t("total"), t("distance"), t("perKm")));
        for per in rep.years.iter().chain(std::iter::once(&rep.all)) {
            for (c, total) in &per.totals {
                let label = if per.key == "all" {
                    t("all")
                } else {
                    esc(&per.key)
                };
                let dist = per
                    .distance
                    .map(|x| {
                        format!(
                            "{} km{}",
                            km(x),
                            if per.distance_complete {
                                String::new()
                            } else {
                                format!(" ({})", t("partial"))
                            }
                        )
                    })
                    .unwrap_or_else(|| t("unavailable"));
                let pk = per
                    .per_km
                    .get(c)
                    .map(|x| format!("{} {}", c.code(), num(x / 100.0, 3, lang)))
                    .unwrap_or_else(|| t("unavailable"));
                push(&mut h, format!("<tr data-period=\"{}\" data-currency=\"{}\"><td>{label}</td><td class=\"n\">{}</td><td class=\"n\">{dist}</td><td class=\"n\">{pk}</td></tr>", esc(&per.key), c.code(), money(*total, *c)));
            }
        }
        h.push_str("</tbody></table>");
        push(
            &mut h,
            format!(
                "<table><thead><tr><th>{}</th><th class=\"n\">{}</th></tr></thead><tbody>",
                t("category"),
                t("total")
            ),
        );
        for (cat, tot) in &rep.all.by_category {
            for (c, a) in tot {
                push(
                    &mut h,
                    format!(
                        "<tr><td>{}</td><td class=\"n\">{}</td></tr>",
                        t(cat),
                        money(*a, *c)
                    ),
                );
            }
        }
        h.push_str("</tbody></table>");
    }
    h.push_str("</section>\n");

    let cons = d.consumption();
    push(
        &mut h,
        format!("<section id=\"consumption\"><h2>{}</h2>", t("consumption")),
    );
    if cons.units.is_empty() {
        push(&mut h, format!("<p>{}</p>", t("none")));
    }
    for u in &cons.units {
        let unit = if u.unit == "kwh" {
            "kWh/100 km"
        } else {
            "l/100 km"
        };
        let avg = u
            .average
            .map(|a| format!("{} {unit}", num(a, 2, lang)))
            .unwrap_or_else(|| t("unavailable"));
        push(
            &mut h,
            format!(
                "<p>{}: <b>{avg}</b> · {}: {} · {}: {} km</p>",
                t("average"),
                t("segments"),
                u.segments,
                t("distance"),
                km(u.distance)
            ),
        );
    }
    h.push_str("</section>\n");

    let rem = d.all_reminders(today);
    push(
        &mut h,
        format!("<section id=\"reminders\"><h2>{}</h2>", t("reminders")),
    );
    if rem.is_empty() {
        push(&mut h, format!("<p>{}</p>", t("none")));
    } else {
        push(&mut h, format!("<table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th class=\"n\">{}</th><th>{}</th><th>{}</th></tr></thead><tbody>", t("item"), t("lastDone"), t("dueDate"), t("dueKm"), t("projected"), t("status")));
        for r in &rem {
            let last = match (r.last_date, r.last_km) {
                (Some(a), Some(b)) => format!("{} · {} km", date(a), km(b)),
                (Some(a), None) => date(a),
                (None, Some(b)) => format!("{} km", km(b)),
                _ => t("unavailable"),
            };
            push(
                &mut h,
                format!(
                    "<tr><td>{}</td><td>{last}</td><td>{}</td><td class=\"n\">{}</td><td>{}</td><td class=\"st-{}\">{}</td></tr>",
                    esc(&r.item),
                    r.due_date.map(date).unwrap_or_default(),
                    r.due_km.map(km).unwrap_or_default(),
                    r.projected_date.map(date).unwrap_or_default(),
                    r.status,
                    t(&format!("status.{}", r.status))
                ),
            );
        }
        h.push_str("</tbody></table>");
    }
    h.push_str("</section>\n");

    push(
        &mut h,
        format!("<section id=\"services\"><h2>{}</h2>", t("services")),
    );
    if d.services.is_empty() {
        push(&mut h, format!("<p>{}</p>", t("none")));
    } else {
        push(&mut h, format!("<table><thead><tr><th>{}</th><th>{}</th><th class=\"n\">km</th><th>{}</th><th>{}</th><th class=\"n\">{}</th></tr></thead><tbody>", t("date"), t("kind"), t("titleCol"), t("workshop"), t("amount")));
        for s in d.services.iter().rev() {
            push(
                &mut h,
                format!(
                    "<tr><td>{}</td><td>{}</td><td class=\"n\">{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td></tr>",
                    date(s.date),
                    t(&s.kind),
                    s.km.map(km).unwrap_or_default(),
                    esc(&s.title),
                    esc(&s.workshop),
                    s.amount.map(|a| money(a, s.currency.unwrap_or(v.currency))).unwrap_or_default()
                ),
            );
        }
        h.push_str("</tbody></table>");
    }
    h.push_str("</section>\n");

    push(
        &mut h,
        format!("<section id=\"fuel\"><h2>{}</h2>", t("fuelLog")),
    );
    if cons.fills.is_empty() {
        push(&mut h, format!("<p>{}</p>", t("none")));
    } else {
        push(&mut h, format!("<table><thead><tr><th>{}</th><th class=\"n\">km</th><th class=\"n\">{}</th><th>{}</th><th class=\"n\">{}</th><th class=\"n\">{}</th></tr></thead><tbody>", t("date"), t("quantity"), t("fullFill"), t("amount"), t("consumption")));
        for f in cons.fills.iter().rev() {
            let unit = if f.unit == "kwh" { "kWh" } else { "l" };
            push(
                &mut h,
                format!(
                    "<tr><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{} {unit}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                    date(f.date),
                    km(f.km),
                    num(f.quantity as f64 / 1000.0, 2, lang),
                    t(if f.full { "yes" } else { "no" }),
                    f.amount.map(|a| money(a, f.currency.unwrap_or(v.currency))).unwrap_or_default(),
                    f.consumption.map(|c| num(c, 2, lang)).unwrap_or_default()
                ),
            );
        }
        h.push_str("</tbody></table>");
    }
    h.push_str("</section>\n");

    push(
        &mut h,
        format!("<section id=\"costs-list\"><h2>{}</h2>", t("otherCosts")),
    );
    if d.costs.is_empty() {
        push(&mut h, format!("<p>{}</p>", t("none")));
    } else {
        push(&mut h, format!("<table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th class=\"n\">{}</th></tr></thead><tbody>", t("date"), t("category"), t("note"), t("amount")));
        for c in d.costs.iter().rev() {
            push(
                &mut h,
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td></tr>",
                    date(c.date),
                    t(&c.category),
                    esc(&c.note),
                    money(c.amount, c.currency.unwrap_or(v.currency))
                ),
            );
        }
        h.push_str("</tbody></table>");
    }
    h.push_str("</section>\n");

    push(
        &mut h,
        format!("<section id=\"parts\"><h2>{}</h2>", t("parts")),
    );
    if d.parts.is_empty() {
        push(&mut h, format!("<p>{}</p>", t("none")));
    } else {
        push(&mut h, format!("<table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th class=\"n\">{}</th><th class=\"n\">{}</th></tr></thead><tbody>", t("date"), t("name"), t("partNo"), t("quantity"), t("amount")));
        for p in d.parts.iter().rev() {
            push(
                &mut h,
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                    date(p.date),
                    esc(&p.name),
                    esc(&p.part_number),
                    p.quantity,
                    p.amount.map(|a| money(a, p.currency.unwrap_or(v.currency))).unwrap_or_default()
                ),
            );
        }
        h.push_str("</tbody></table>");
    }
    h.push_str("</section>\n");

    push(
        &mut h,
        format!("<section id=\"documents\"><h2>{}</h2>", t("documents")),
    );
    if d.documents.is_empty() {
        push(&mut h, format!("<p>{}</p>", t("none")));
    } else {
        push(&mut h, format!("<table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>SHA-256</th></tr></thead><tbody>", t("date"), t("name"), t("category")));
        for doc in &d.documents {
            push(
                &mut h,
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"mono\">{}</td></tr>",
                    date(doc.added),
                    esc(&doc.name),
                    t(&doc.category),
                    esc(&doc.sha256)
                ),
            );
        }
        h.push_str("</tbody></table>");
    }
    h.push_str("</section>\n");
    let n = d.readings.len()
        + d.services.len()
        + d.costs.len()
        + d.parts.len()
        + d.documents.len()
        + d.items.len();
    push(
        &mut h,
        format!("<footer>{n} {}</footer>\n</body>\n</html>\n", t("records")),
    );
    h
}

const STYLE: &str = "body{font:13px/1.45 system-ui,'Segoe UI',sans-serif;color:#1d1f21;margin:24px;max-width:1000px}h1{font-size:20px;margin:0 0 4px}h2{font-size:15px;margin:22px 0 6px;border-bottom:1px solid #999;padding-bottom:2px}header p,.note,footer{color:#555}table{border-collapse:collapse;width:100%;margin:6px 0}th,td{border-bottom:1px solid #ccc;padding:3px 6px;text-align:left;vertical-align:top}th{background:#f0f0f0;font-weight:600}.kv th{width:30%}.n{text-align:right;font-variant-numeric:tabular-nums}.mono{font-family:ui-monospace,Consolas,monospace;font-size:11px;word-break:break-all}.st-due{color:#b00020;font-weight:600}.st-soon{color:#8a5a00}footer{margin-top:20px;font-size:11px}@media print{body{margin:0}h2{break-after:avoid}tr{break-inside:avoid}}";
