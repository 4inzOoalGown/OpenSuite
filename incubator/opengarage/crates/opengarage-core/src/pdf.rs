use crate::costs::{self, Entry};
use crate::export::{self, Data};
use crate::money::{add, Currency, Totals};
use crate::{odo, Date, Result};
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use std::collections::BTreeMap;

const W: f32 = 595.28;
const H: f32 = 841.89;
const LEFT: f32 = 48.0;
const RIGHT: f32 = W - 48.0;
const TOP: f32 = H - 54.0;
const BOTTOM: f32 = 60.0;
const SIZE: f32 = 9.0;
const ROW: f32 = 13.0;

const SPECIAL: &[(char, u8)] = &[
    ('€', 0x80),
    ('‚', 0x82),
    ('ƒ', 0x83),
    ('„', 0x84),
    ('…', 0x85),
    ('†', 0x86),
    ('‡', 0x87),
    ('ˆ', 0x88),
    ('‰', 0x89),
    ('Š', 0x8a),
    ('‹', 0x8b),
    ('Œ', 0x8c),
    ('Ž', 0x8e),
    ('‘', 0x91),
    ('’', 0x92),
    ('“', 0x93),
    ('”', 0x94),
    ('•', 0x95),
    ('–', 0x96),
    ('—', 0x97),
    ('˜', 0x98),
    ('™', 0x99),
    ('š', 0x9a),
    ('›', 0x9b),
    ('œ', 0x9c),
    ('ž', 0x9e),
    ('Ÿ', 0x9f),
];

pub fn winansi(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c as u32 {
            0x20..=0x7e | 0xa0..=0xff => c as u8,
            _ => SPECIAL
                .iter()
                .find(|(x, _)| *x == c)
                .map_or(b'?', |(_, b)| *b),
        })
        .collect()
}

pub fn winansi_decode(b: &[u8]) -> String {
    b.iter()
        .map(|&x| match x {
            0x80..=0x9f => SPECIAL
                .iter()
                .find(|(_, b)| *b == x)
                .map_or('?', |(c, _)| *c),
            _ => x as char,
        })
        .collect()
}

const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn base(c: char) -> char {
    match c {
        'ä' | 'à' | 'á' | 'â' => 'a',
        'Ä' | 'À' | 'Á' | 'Â' => 'A',
        'ö' | 'ó' | 'ò' | 'ô' => 'o',
        'Ö' | 'Ó' | 'Ò' | 'Ô' => 'O',
        'ü' | 'ú' | 'ù' | 'û' => 'u',
        'Ü' | 'Ú' | 'Ù' | 'Û' => 'U',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' => 'E',
        'ç' => 'c',
        'ï' | 'î' | 'í' | 'ì' => 'i',
        _ => c,
    }
}

fn char_width(c: char) -> f32 {
    let c = base(c);
    let w = match c {
        ' '..='~' => HELV[c as usize - 32],
        '’' | '‘' => 222,
        '…' => 1000,
        '·' | '\u{a0}' => 278,
        '°' => 400,
        'ß' => 611,
        _ => 556,
    };
    f32::from(w) / 1000.0
}

pub fn text_width(s: &str, size: f32, bold: bool) -> f32 {
    let w: f32 = s.chars().map(char_width).sum();
    w * size * if bold { 1.06 } else { 1.0 }
}

fn fit(s: &str, width: f32, size: f32, bold: bool) -> String {
    if text_width(s, size, bold) <= width {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        let next = format!("{out}{c}…");
        if text_width(&next, size, bold) > width {
            break;
        }
        out.push(c);
    }
    format!("{}…", out.trim_end())
}

#[derive(Clone, Copy)]
pub struct Col {
    pub width: f32,
    pub right: bool,
}

const fn col(width: f32, right: bool) -> Col {
    Col { width, right }
}

struct Writer {
    pages: Vec<Content>,
    cur: Content,
    y: f32,
}

impl Writer {
    fn new() -> Writer {
        Writer {
            pages: Vec::new(),
            cur: Content::new(),
            y: TOP,
        }
    }

    fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, s: &str) {
        self.cur.begin_text();
        self.cur
            .set_font(Name(if bold { b"F2" } else { b"F1" }), size);
        self.cur.next_line(x, y);
        self.cur.show(Str(&winansi(s)));
        self.cur.end_text();
    }

    fn line(&mut self, y: f32, gray: f32, width: f32) {
        self.cur.set_stroke_rgb(gray, gray, gray);
        self.cur.set_line_width(width);
        self.cur.move_to(LEFT, y);
        self.cur.line_to(RIGHT, y);
        self.cur.stroke();
    }

    fn page_break(&mut self) {
        let done = std::mem::replace(&mut self.cur, Content::new());
        self.pages.push(done);
        self.y = TOP;
    }

    fn ensure(&mut self, h: f32) -> bool {
        if self.y - h < BOTTOM {
            self.page_break();
            true
        } else {
            false
        }
    }

    fn heading(&mut self, s: &str) {
        self.ensure(ROW * 4.0);
        self.y -= 10.0;
        self.text(LEFT, self.y, 12.0, true, s);
        self.y -= 5.0;
        self.line(self.y, 0.45, 0.8);
        self.y -= ROW;
    }

    fn para(&mut self, s: &str, size: f32) {
        let mut line = String::new();
        let max = RIGHT - LEFT;
        let mut lines = Vec::new();
        for w in s.split_whitespace() {
            let next = if line.is_empty() {
                w.to_string()
            } else {
                format!("{line} {w}")
            };
            if text_width(&next, size, false) > max && !line.is_empty() {
                lines.push(std::mem::replace(&mut line, w.to_string()));
            } else {
                line = next;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        for l in lines {
            self.ensure(ROW);
            self.text(LEFT, self.y, size, false, &l);
            self.y -= size + 4.0;
        }
    }

    fn row(&mut self, cols: &[Col], cells: &[String], bold: bool) {
        let mut x = LEFT;
        for (c, s) in cols.iter().zip(cells) {
            let t = fit(s, c.width - 6.0, SIZE, bold);
            let tx = if c.right {
                x + c.width - 4.0 - text_width(&t, SIZE, bold)
            } else {
                x + 2.0
            };
            self.text(tx, self.y, SIZE, bold, &t);
            x += c.width;
        }
    }

    fn table(&mut self, cols: &[Col], header: &[String], rows: &[(Vec<String>, bool)]) {
        let head = |w: &mut Writer| {
            w.cur.set_fill_rgb(0.92, 0.92, 0.92);
            w.cur.rect(LEFT, w.y - 4.0, RIGHT - LEFT, ROW);
            w.cur.fill_nonzero();
            w.cur.set_fill_rgb(0.0, 0.0, 0.0);
            w.row(cols, header, true);
            w.y -= ROW;
        };
        self.ensure(ROW * 3.0);
        head(self);
        for (cells, bold) in rows {
            if self.ensure(ROW) {
                head(self);
            }
            self.row(cols, cells, *bold);
            self.line(self.y - 4.0, 0.82, 0.4);
            self.y -= ROW;
        }
        self.y -= 6.0;
    }

    fn kv(&mut self, rows: &[(String, String)]) {
        let cols = [col(150.0, false), col(RIGHT - LEFT - 150.0, false)];
        for (k, v) in rows {
            self.ensure(ROW);
            let v = if v.trim().is_empty() {
                "–".to_string()
            } else {
                v.clone()
            };
            self.row(&cols, &[k.clone(), v], false);
            self.y -= ROW;
        }
        self.y -= 4.0;
    }
}

fn tr(lang: &str, k: &str) -> String {
    let de = lang == "de";
    let s = match k {
        "title" => ["Vehicle report", "Fahrzeugbericht"],
        "period" => ["Period", "Zeitraum"],
        "allTime" => ["all records", "alle Einträge"],
        "generated" => ["Generated on", "Erstellt am"],
        "vehicle" => ["Vehicle", "Fahrzeug"],
        "costsTitle" => ["Running costs per category and year", "Betriebskosten nach Kategorie und Jahr"],
        "costsNote" => ["Purchase price excluded. CHF and EUR are never converted; every amount keeps its currency. Distance is interpolated from odometer readings within the period.", "Ohne Kaufpreis. CHF und EUR werden nie umgerechnet; jeder Betrag behält seine Währung. Die Strecke wird aus den Kilometerständen im Zeitraum interpoliert."],
        "year" => ["Year", "Jahr"],
        "category" => ["Category", "Kategorie"],
        "amount" => ["Amount", "Betrag"],
        "distance" => ["Distance", "Strecke"],
        "perKm" => ["Cost per km", "Kosten pro km"],
        "totalYear" => ["Total", "Total"],
        "consTitle" => ["Fuel and energy consumption", "Treibstoff- und Energieverbrauch"],
        "consNote" => ["Full to full: the quantity since the previous full fill divided by the distance. Partial fills count with the next full fill.", "Voll bis voll: die Menge seit der letzten Volltankung geteilt durch die Strecke. Teilfüllungen zählen zur nächsten Volltankung."],
        "average" => ["Average", "Durchschnitt"],
        "segments" => ["measured segments", "Messstrecken"],
        "fills" => ["fills", "Tankungen"],
        "date" => ["Date", "Datum"],
        "quantity" => ["Quantity", "Menge"],
        "consumption" => ["Consumption", "Verbrauch"],
        "servicesTitle" => ["Services and repairs", "Service und Reparaturen"],
        "type" => ["Type", "Art"],
        "work" => ["Work", "Arbeit"],
        "workshop" => ["Workshop", "Werkstatt"],
        "remTitle" => ["Open reminders", "Offene Erinnerungen"],
        "remNote" => ["As of", "Stand"],
        "item" => ["Item", "Arbeit / Dokument"],
        "dueDate" => ["Due date", "Fällig am"],
        "dueKm" => ["Due at", "Fällig bei"],
        "next" => ["Next", "Termin"],
        "status" => ["Status", "Status"],
        "none" => ["No entries in this period.", "Keine Einträge in diesem Zeitraum."],
        "noRem" => ["No open reminders.", "Keine offenen Erinnerungen."],
        "page" => ["Page", "Seite"],
        "of" => ["of", "von"],
        "unavailable" => ["unavailable", "nicht verfügbar"],
        "partial" => ["partly covered", "teilweise erfasst"],
        "estimated" => ["estimated", "geschätzt"],
        "postponed" => ["postponed", "verschoben"],
        "status.overdue" => ["Overdue", "Überfällig"],
        "status.due" => ["Due", "Fällig"],
        "status.soon" => ["Due soon", "Bald fällig"],
        "expired" => ["Expired", "Abgelaufen"],
        "expires" => ["expires", "läuft ab"],
        "kind" => ["Type", "Art"],
        "makeModel" => ["Make and model", "Marke und Modell"],
        "yearBuilt" => ["Year", "Jahrgang"],
        "vin" => ["VIN", "Fahrgestellnummer"],
        "frame" => ["Frame number", "Rahmennummer"],
        "plate" => ["Plate", "Kontrollschild"],
        "fuel" => ["Fuel", "Treibstoff"],
        "purchase" => ["Purchase", "Kauf"],
        "currentKm" => ["Current odometer", "Aktueller Kilometerstand"],
        "car" => ["Car", "Auto"],
        "motorcycle" => ["Motorcycle", "Motorrad"],
        "fuel_cat" => ["Fuel and charging", "Treibstoff und Laden"],
        "maintenance" => ["Service", "Service"],
        "repair" => ["Repair", "Reparatur"],
        "inspection" => ["Inspection (MFK)", "Prüfung (MFK)"],
        "service" => ["Service", "Service"],
        "parts" => ["Parts", "Teile"],
        "insurance" => ["Insurance", "Versicherung"],
        "tax" => ["Vehicle tax", "Verkehrssteuer"],
        "registration" => ["Registration", "Zulassung"],
        "vignette" => ["Vignette", "Vignette"],
        "parking" => ["Parking", "Parkieren"],
        "toll" => ["Toll", "Maut"],
        "cleaning" => ["Cleaning", "Reinigung"],
        "equipment" => ["Equipment", "Zubehör"],
        "other" => ["Other", "Übrige"],
        "petrol" => ["Petrol", "Benzin"],
        "diesel" => ["Diesel", "Diesel"],
        "electric" => ["Electric", "Elektrisch"],
        "hybrid" => ["Hybrid", "Hybrid"],
        "plugin_hybrid" => ["Plug-in hybrid", "Plug-in-Hybrid"],
        "lpg" => ["LPG", "Autogas (LPG)"],
        "cng" => ["CNG", "Erdgas (CNG)"],
        _ => return k.to_string(),
    };
    s[usize::from(de)].to_string()
}

pub struct Options {
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub lang: String,
    pub today: Date,
}

fn inside(d: Date, o: &Options) -> bool {
    o.from.is_none_or(|f| d >= f) && o.to.is_none_or(|t| d <= t)
}

pub fn report(d: &Data, o: &Options) -> Result<Vec<u8>> {
    let lang = if o.lang == "de" { "de" } else { "en" };
    let t = |k: &str| tr(lang, k);
    let date = |x: Date| export::date(x, lang);
    let km = |x: i64| format!("{} km", export::num(x as f64, 0, lang));
    let money = |a: i64, c: Currency| export::money(a, c, lang);
    let v = &d.vehicle;
    let mut w = Writer::new();

    let title = format!("{} – {}", t("title"), v.name);
    w.text(LEFT, w.y, 17.0, true, &title);
    w.y -= 18.0;
    let period = match (o.from, o.to) {
        (None, None) => t("allTime"),
        (f, tt) => format!(
            "{} – {}",
            f.map(date).unwrap_or_default(),
            tt.map(date).unwrap_or_default()
        ),
    };
    let sub = format!(
        "{} {period} · {} {} · OpenGarage {}",
        t("period"),
        t("generated"),
        date(o.today),
        env!("CARGO_PKG_VERSION")
    );
    w.text(LEFT, w.y, SIZE, false, &sub);
    w.y -= 8.0;

    w.heading(&t("vehicle"));
    let cur = odo::current(&d.readings);
    let mut purchase = Vec::new();
    if let Some(x) = v.purchase_date {
        purchase.push(date(x));
    }
    if let Some(x) = v.purchase_price {
        purchase.push(money(x, v.currency));
    }
    if let Some(x) = v.purchase_km {
        purchase.push(km(x));
    }
    w.kv(&[
        (t("kind"), t(&v.kind)),
        (
            t("makeModel"),
            format!("{} {}", v.make, v.model).trim().to_string(),
        ),
        (
            t("yearBuilt"),
            v.year.map(|y| y.to_string()).unwrap_or_default(),
        ),
        (
            t(if v.id_kind == "frame" { "frame" } else { "vin" }),
            v.vin.clone().unwrap_or_default(),
        ),
        (t("plate"), v.plate.clone()),
        (t("fuel"), t(&v.fuel)),
        (t("purchase"), purchase.join(" · ")),
        (
            t("currentKm"),
            cur.map(|c| format!("{} ({})", km(c.1), date(c.0)))
                .unwrap_or_else(|| t("unavailable")),
        ),
    ]);

    w.heading(&t("costsTitle"));
    w.para(&t("costsNote"), 8.0);
    w.y -= 4.0;
    let es: Vec<Entry> = d
        .entries()
        .into_iter()
        .filter(|e| inside(e.date, o))
        .collect();
    let pts = odo::points(&d.readings);
    if es.is_empty() {
        w.para(&t("none"), SIZE);
    } else {
        let mut years: BTreeMap<i32, BTreeMap<String, Totals>> = BTreeMap::new();
        for e in &es {
            let cat = if e.category == "fuel" {
                "fuel_cat".to_string()
            } else {
                e.category.clone()
            };
            add(
                years
                    .entry(e.date.year())
                    .or_default()
                    .entry(cat)
                    .or_default(),
                e.currency,
                e.amount,
            );
        }
        let cols = [
            col(50.0, false),
            col(180.0, false),
            col(105.0, true),
            col(80.0, true),
            col(84.0, true),
        ];
        let mut rows = Vec::new();
        let mut all: Totals = Totals::new();
        for (y, cats) in &years {
            let mut total: Totals = Totals::new();
            for (cat, tot) in cats {
                for (c, a) in tot {
                    rows.push((
                        vec![
                            y.to_string(),
                            t(cat),
                            money(*a, *c),
                            String::new(),
                            String::new(),
                        ],
                        false,
                    ));
                    add(&mut total, *c, *a);
                    add(&mut all, *c, *a);
                }
            }
            let ys = Date::from_ymd(*y, 1, 1).unwrap_or(o.today);
            let ye = Date::from_ymd(*y + 1, 1, 1).unwrap_or(o.today);
            let from = o.from.map_or(ys, |f| f.max(ys));
            let to = o.to.map_or(ye, |x| x.add_days(1).min(ye));
            let (dist, complete) = costs::distance(&pts, from, to);
            for (c, a) in &total {
                let dtxt = dist
                    .map(|x| format!("{}{}", km(x), if complete { "" } else { " *" }))
                    .unwrap_or_else(|| t("unavailable"));
                let pk = dist
                    .map(|x| {
                        format!(
                            "{} {}",
                            c.code(),
                            export::num(*a as f64 / x as f64 / 100.0, 3, lang)
                        )
                    })
                    .unwrap_or_else(|| t("unavailable"));
                rows.push((
                    vec![y.to_string(), t("totalYear"), money(*a, *c), dtxt, pk],
                    true,
                ));
            }
        }
        if years.len() > 1 {
            for (c, a) in &all {
                rows.push((
                    vec![
                        String::new(),
                        t("totalYear"),
                        money(*a, *c),
                        String::new(),
                        String::new(),
                    ],
                    true,
                ));
            }
        }
        w.table(
            &cols,
            &[
                t("year"),
                t("category"),
                t("amount"),
                t("distance"),
                t("perKm"),
            ],
            &rows,
        );
        if rows.iter().any(|r| r.0[3].ends_with(" *")) {
            w.para(&format!("* {}", t("partial")), 8.0);
        }
    }

    w.heading(&t("consTitle"));
    w.para(&t("consNote"), 8.0);
    w.y -= 4.0;
    let cons = d.consumption();
    let fills: Vec<_> = cons.fills.iter().filter(|f| inside(f.date, o)).collect();
    if fills.is_empty() {
        w.para(&t("none"), SIZE);
    } else {
        let units: Vec<String> = {
            let mut u: Vec<String> = fills.iter().map(|f| f.unit.clone()).collect();
            u.sort();
            u.dedup();
            u
        };
        for u in &units {
            let label = if u == "kwh" { "kWh/100 km" } else { "l/100 km" };
            let fs: Vec<_> = fills.iter().filter(|f| &f.unit == u).collect();
            let measured: Vec<_> = fs.iter().filter(|f| f.consumption.is_some()).collect();
            let q: i64 = measured.iter().filter_map(|f| f.segment_quantity).sum();
            let dist: i64 = measured.iter().filter_map(|f| f.distance).sum();
            let avg = if dist > 0 {
                format!(
                    "{} {label}",
                    export::num(q as f64 / 1000.0 / dist as f64 * 100.0, 2, lang)
                )
            } else {
                t("unavailable")
            };
            w.para(
                &format!(
                    "{}: {avg} · {} {} · {} · {} {}",
                    t("average"),
                    measured.len(),
                    t("segments"),
                    km(dist),
                    fs.len(),
                    t("fills")
                ),
                SIZE,
            );
        }
        w.y -= 4.0;
        let cols = [
            col(70.0, false),
            col(85.0, true),
            col(85.0, true),
            col(85.0, true),
            col(85.0, true),
            col(89.0, true),
        ];
        let rows: Vec<(Vec<String>, bool)> = fills
            .iter()
            .rev()
            .map(|f| {
                let unit = if f.unit == "kwh" { "kWh" } else { "l" };
                (
                    vec![
                        date(f.date),
                        km(f.km),
                        format!(
                            "{} {unit}",
                            export::num(f.quantity as f64 / 1000.0, 2, lang)
                        ),
                        f.amount
                            .map(|a| money(a, f.currency.unwrap_or(v.currency)))
                            .unwrap_or_default(),
                        f.distance
                            .filter(|_| f.consumption.is_some())
                            .map(km)
                            .unwrap_or_default(),
                        f.consumption
                            .map(|c| export::num(c, 2, lang))
                            .unwrap_or_else(|| "–".into()),
                    ],
                    false,
                )
            })
            .collect();
        w.table(
            &cols,
            &[
                t("date"),
                "km".into(),
                t("quantity"),
                t("amount"),
                t("distance"),
                t("consumption"),
            ],
            &rows,
        );
    }

    w.heading(&t("servicesTitle"));
    let svcs: Vec<_> = d.services.iter().filter(|s| inside(s.date, o)).collect();
    if svcs.is_empty() {
        w.para(&t("none"), SIZE);
    } else {
        let cols = [
            col(62.0, false),
            col(78.0, false),
            col(64.0, true),
            col(150.0, false),
            col(70.0, false),
            col(75.0, true),
        ];
        let rows: Vec<(Vec<String>, bool)> = svcs
            .iter()
            .rev()
            .map(|s| {
                (
                    vec![
                        date(s.date),
                        t(&s.kind),
                        s.km.map(km).unwrap_or_default(),
                        s.title.clone(),
                        s.workshop.clone(),
                        s.amount
                            .map(|a| money(a, s.currency.unwrap_or(v.currency)))
                            .unwrap_or_default(),
                    ],
                    false,
                )
            })
            .collect();
        w.table(
            &cols,
            &[
                t("date"),
                t("type"),
                "km".into(),
                t("work"),
                t("workshop"),
                t("amount"),
            ],
            &rows,
        );
    }

    w.heading(&t("remTitle"));
    w.para(&format!("{} {}", t("remNote"), date(o.today)), 8.0);
    w.y -= 4.0;
    let open: Vec<_> = d
        .all_reminders(o.today)
        .into_iter()
        .filter(|r| matches!(r.status, "overdue" | "due" | "soon"))
        .collect();
    if open.is_empty() {
        w.para(&t("noRem"), SIZE);
    } else {
        let cols = [
            col(170.0, false),
            col(70.0, false),
            col(75.0, true),
            col(70.0, false),
            col(114.0, false),
        ];
        let rows: Vec<(Vec<String>, bool)> = open
            .iter()
            .map(|r| {
                let mut st = if r.source == "document" && r.status == "overdue" {
                    t("expired")
                } else {
                    t(&format!("status.{}", r.status))
                };
                if r.estimated {
                    st = format!("{st} ({})", t("estimated"));
                }
                if r.postponed.is_some() {
                    st = format!("{st}, {}", t("postponed"));
                }
                let name = if r.source == "document" {
                    format!("{} ({})", r.item, t("expires"))
                } else {
                    r.item.clone()
                };
                (
                    vec![
                        name,
                        r.due_date.map(date).unwrap_or_else(|| "–".into()),
                        r.due_km.map(km).unwrap_or_else(|| "–".into()),
                        r.next_date.map(date).unwrap_or_else(|| "–".into()),
                        st,
                    ],
                    r.status != "soon",
                )
            })
            .collect();
        w.table(
            &cols,
            &[t("item"), t("dueDate"), t("dueKm"), t("next"), t("status")],
            &rows,
        );
    }

    w.page_break();
    let n = w.pages.len();
    let mut pdf = Pdf::new();
    let mut next = 1;
    let mut alloc = || {
        next += 1;
        Ref::new(next - 1)
    };
    let catalog = alloc();
    let tree = alloc();
    let f1 = alloc();
    let f2 = alloc();
    let info = alloc();
    let ids: Vec<(Ref, Ref)> = (0..n).map(|_| (alloc(), alloc())).collect();
    pdf.catalog(catalog)
        .pages(tree)
        .lang(TextStr(if lang == "de" { "de-CH" } else { "en-GB" }));
    pdf.pages(tree)
        .kids(ids.iter().map(|i| i.0))
        .count(n as i32);
    pdf.type1_font(f1)
        .base_font(Name(b"Helvetica"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.type1_font(f2)
        .base_font(Name(b"Helvetica-Bold"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    {
        let mut di = pdf.document_info(info);
        di.title(TextStr(&title));
        di.creator(TextStr("OpenGarage"));
        di.producer(TextStr(concat!("OpenGarage ", env!("CARGO_PKG_VERSION"))));
        di.finish();
    }
    for (i, (mut content, (page_id, content_id))) in w.pages.into_iter().zip(ids).enumerate() {
        let foot = format!(
            "OpenGarage · {} · {} {} {} {n}",
            v.name,
            t("page"),
            i + 1,
            t("of")
        );
        content.set_stroke_rgb(0.7, 0.7, 0.7);
        content.set_line_width(0.5);
        content.move_to(LEFT, BOTTOM - 18.0);
        content.line_to(RIGHT, BOTTOM - 18.0);
        content.stroke();
        content.begin_text();
        content.set_font(Name(b"F1"), 8.0);
        content.next_line(LEFT, BOTTOM - 30.0);
        content.show(Str(&winansi(&foot)));
        content.end_text();
        pdf.stream(content_id, &content.finish());
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, W, H))
            .parent(tree)
            .contents(content_id);
        page.resources()
            .fonts()
            .pair(Name(b"F1"), f1)
            .pair(Name(b"F2"), f2);
        page.finish();
    }
    Ok(pdf.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winansi_round_trip_for_swiss_text() {
        let s = "Prüfung (MFK) · CHF 1’234.50 – Öl €";
        let b = winansi(s);
        assert_eq!(b.len(), s.chars().count());
        assert_eq!(winansi_decode(&b), s);
        assert_eq!(winansi("✓"), b"?");
    }

    #[test]
    fn long_text_is_shortened_to_the_column() {
        let s = "A very long workshop name that does not fit into a narrow column";
        let f = fit(s, 80.0, SIZE, false);
        assert!(
            f.ends_with('…') && text_width(&f, SIZE, false) <= 80.0,
            "{f}"
        );
        assert_eq!(fit("Short", 80.0, SIZE, false), "Short");
    }
}
