use crate::store::LogInfo;
use crate::{iso, pids, stamp, Error, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn write_new(dir: &Path, base: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
    if !dir.is_absolute() {
        return Err(
            Error::new("not_absolute", "the target folder must be an absolute path")
                .with("path", dir.display().to_string()),
        );
    }
    if !dir.is_dir() {
        return Err(
            Error::new("not_a_folder", "the target folder does not exist")
                .with("path", dir.display().to_string()),
        );
    }
    for i in 1..1000 {
        let name = if i == 1 {
            format!("{base}.{ext}")
        } else {
            format!("{base}-{i}.{ext}")
        };
        let p = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
        {
            Ok(mut f) => {
                f.write_all(bytes)
                    .and_then(|_| f.sync_all())
                    .map_err(|e| Error::io(&p, &e))?;
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&p, &e)),
        }
    }
    Err(Error::new("io", "too many files with the same name"))
}

pub fn fmt_num(v: f64, dec: usize, lang: &str) -> String {
    let s = format!("{:.*}", dec, v.abs());
    let (int, frac) = s
        .split_once('.')
        .map(|(a, b)| (a.to_string(), Some(b.to_string())))
        .unwrap_or((s.clone(), None));
    let sep = if lang == "de" { '’' } else { ',' };
    let mut g = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            g.push(sep);
        }
        g.push(c);
    }
    let neg = v < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0');
    format!(
        "{}{g}{}",
        if neg { "−" } else { "" },
        frac.map(|f| format!(".{f}")).unwrap_or_default()
    )
}

pub fn fmt_date(ms: i64, lang: &str) -> String {
    let i = iso(ms);
    let (y, mo, d, h, mi) = (&i[0..4], &i[5..7], &i[8..10], &i[11..13], &i[14..16]);
    if lang == "de" {
        format!("{d}.{mo}.{y} {h}:{mi} UTC")
    } else {
        format!("{d}/{mo}/{y} {h}:{mi} UTC")
    }
}

fn l(lang: &str, k: &str) -> String {
    let de = lang == "de";
    let s = match k {
        "title" => {
            if de {
                "OpenOBD-Diagnosebericht"
            } else {
                "OpenOBD diagnostic report"
            }
        }
        "created" => {
            if de {
                "Erstellt"
            } else {
                "Created"
            }
        }
        "source" => {
            if de {
                "Quelle"
            } else {
                "Source"
            }
        }
        "simulated" => {
            if de {
                "SIMULATOR – keine echten Fahrzeugdaten"
            } else {
                "SIMULATOR – not real vehicle data"
            }
        }
        "unverified" => {
            if de {
                "Mit echten Adaptern und Fahrzeugen nicht verifiziert."
            } else {
                "Not verified with real adapters and vehicles."
            }
        }
        "vehicle" => {
            if de {
                "Fahrzeug"
            } else {
                "Vehicle"
            }
        }
        "vin" => "VIN",
        "profile" => {
            if de {
                "Profil"
            } else {
                "Profile"
            }
        }
        "protocol" => {
            if de {
                "Protokoll"
            } else {
                "Protocol"
            }
        }
        "adapter" => "Adapter",
        "standard" => {
            if de {
                "OBD-Norm"
            } else {
                "OBD standard"
            }
        }
        "fuel" => {
            if de {
                "Kraftstoffart"
            } else {
                "Fuel type"
            }
        }
        "mil" => {
            if de {
                "Motorkontrollleuchte (MIL)"
            } else {
                "Malfunction indicator lamp (MIL)"
            }
        }
        "on" => {
            if de {
                "an"
            } else {
                "on"
            }
        }
        "off" => {
            if de {
                "aus"
            } else {
                "off"
            }
        }
        "na" => {
            if de {
                "nicht verfügbar"
            } else {
                "not available"
            }
        }
        "dist_mil" => {
            if de {
                "Strecke mit MIL an"
            } else {
                "Distance with MIL on"
            }
        }
        "dist_clr" => {
            if de {
                "Strecke seit Fehlerlöschung"
            } else {
                "Distance since codes cleared"
            }
        }
        "odometer" => {
            if de {
                "Kilometerstand (vom Steuergerät)"
            } else {
                "Odometer (reported by ECU)"
            }
        }
        "region" => {
            if de {
                "Region (aus VIN)"
            } else {
                "Region (from VIN)"
            }
        }
        "year" => {
            if de {
                "Modelljahr (aus VIN)"
            } else {
                "Model year (from VIN)"
            }
        }
        "check" => {
            if de {
                "Prüfziffer"
            } else {
                "Check digit"
            }
        }
        "ecus" => {
            if de {
                "Steuergeräte"
            } else {
                "Control units"
            }
        }
        "ecu" => {
            if de {
                "Steuergerät"
            } else {
                "Control unit"
            }
        }
        "name" => "Name",
        "calid" => {
            if de {
                "Kalibrierungs-IDs"
            } else {
                "Calibration IDs"
            }
        }
        "cvn" => "CVN",
        "dtcs" => {
            if de {
                "Fehlercodes"
            } else {
                "Trouble codes"
            }
        }
        "code" => "Code",
        "kind" => {
            if de {
                "Art"
            } else {
                "Type"
            }
        }
        "system" => "System",
        "scope" => {
            if de {
                "Kategorie"
            } else {
                "Category"
            }
        }
        "desc" => {
            if de {
                "Beschreibung"
            } else {
                "Description"
            }
        }
        "no_desc" => {
            if de {
                "Beschreibung nicht verfügbar"
            } else {
                "Description not available"
            }
        }
        "none" => {
            if de {
                "Keine Fehlercodes gemeldet."
            } else {
                "No trouble codes reported."
            }
        }
        "freeze" => {
            if de {
                "Freeze Frame"
            } else {
                "Freeze frame"
            }
        }
        "for" => {
            if de {
                "für"
            } else {
                "for"
            }
        }
        "value" => {
            if de {
                "Wert"
            } else {
                "Value"
            }
        }
        "readiness" => {
            if de {
                "Bereitschaftstests"
            } else {
                "Readiness monitors"
            }
        }
        "monitor" => "Monitor",
        "available" => {
            if de {
                "Unterstützt"
            } else {
                "Supported"
            }
        }
        "status" => "Status",
        "complete" => {
            if de {
                "abgeschlossen"
            } else {
                "complete"
            }
        }
        "incomplete" => {
            if de {
                "nicht abgeschlossen"
            } else {
                "incomplete"
            }
        }
        "yes" => {
            if de {
                "ja"
            } else {
                "yes"
            }
        }
        "no" => {
            if de {
                "nein"
            } else {
                "no"
            }
        }
        "snapshot" => {
            if de {
                "Messwerte zum Zeitpunkt des Berichts"
            } else {
                "Live values at report time"
            }
        }
        "pid" => "PID",
        "notes" => {
            if de {
                "Notizen"
            } else {
                "Notes"
            }
        }
        "stored" => {
            if de {
                "gespeichert"
            } else {
                "stored"
            }
        }
        "pending" => {
            if de {
                "ausstehend"
            } else {
                "pending"
            }
        }
        "permanent" => "permanent",
        "generic" => {
            if de {
                "generisch (SAE)"
            } else {
                "generic (SAE)"
            }
        }
        "manufacturer" => {
            if de {
                "herstellerspezifisch"
            } else {
                "manufacturer specific"
            }
        }
        "reserved" => {
            if de {
                "reserviert"
            } else {
                "reserved"
            }
        }
        "powertrain" => {
            if de {
                "Antrieb (P)"
            } else {
                "Powertrain (P)"
            }
        }
        "chassis" => {
            if de {
                "Fahrwerk (C)"
            } else {
                "Chassis (C)"
            }
        }
        "body" => {
            if de {
                "Karosserie (B)"
            } else {
                "Body (B)"
            }
        }
        "network" => {
            if de {
                "Netzwerk (U)"
            } else {
                "Network (U)"
            }
        }
        "footer" => {
            if de {
                "Nur lesende Diagnose (SAE J1979 Modi 01, 02, 03, 07, 09, 0A). Beschreibungen generischer Codes sind nicht enthalten, weil keine frei lizenzierte Liste verfügbar war."
            } else {
                "Read-only diagnostics (SAE J1979 modes 01, 02, 03, 07, 09, 0A). Descriptions of generic codes are not included because no freely licensed list was available."
            }
        }
        _ => k,
    };
    s.to_string()
}

fn pid_name(key: &str, lang: &str) -> String {
    pids::PIDS
        .iter()
        .find(|d| d.key == key)
        .map(|d| d.name(lang).to_string())
        .unwrap_or_else(|| key.to_string())
}

fn pid_dec(key: &str) -> usize {
    pids::PIDS
        .iter()
        .find(|d| d.key == key)
        .map(|d| d.decimals as usize)
        .unwrap_or(1)
}

type Table = (Vec<String>, Vec<Vec<String>>);
type Section = (String, Vec<(String, String)>, Option<Table>, Option<String>);

struct Doc {
    title: String,
    meta: Vec<(String, String)>,
    banner: Vec<String>,
    sections: Vec<Section>,
    footer: String,
}

fn opt_num(v: &Value, dec: usize, unit: &str, lang: &str) -> String {
    v.as_f64()
        .map(|x| {
            format!("{} {unit}", fmt_num(x, dec, lang))
                .trim()
                .to_string()
        })
        .unwrap_or_else(|| l(lang, "na"))
}

fn build(r: &Value, lang: &str) -> Doc {
    let s = |v: &Value| v.as_str().map(String::from);
    let veh = &r["vehicle"];
    let vi = &veh["vin_info"];
    let mut banner = vec![];
    let simulated = r["source"]["simulated"].as_bool() == Some(true);
    if simulated {
        banner.push(l(lang, "simulated"));
    } else {
        banner.push(l(lang, "unverified"));
    }
    let meta = vec![
        (
            l(lang, "created"),
            fmt_date(r["created"].as_i64().unwrap_or(0), lang),
        ),
        (
            l(lang, "source"),
            format!(
                "{} {}",
                s(&r["source"]["kind"]).unwrap_or_default(),
                s(&r["source"]["target"]).unwrap_or_default()
            )
            .trim()
            .to_string(),
        ),
        (
            l(lang, "adapter"),
            s(&r["adapter"]["id"]).unwrap_or_else(|| l(lang, "na")),
        ),
        (
            l(lang, "protocol"),
            s(&r["adapter"]["protocol_name"]).unwrap_or_else(|| l(lang, "na")),
        ),
    ];
    let mut sections = vec![];
    let years = vi["model_years"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_u64())
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(" / ")
        })
        .filter(|x| !x.is_empty());
    let mut vrows = vec![
        (
            l(lang, "vin"),
            s(&veh["vin"]).unwrap_or_else(|| l(lang, "na")),
        ),
        (
            l(lang, "region"),
            s(&vi["region"]).unwrap_or_else(|| l(lang, "na")),
        ),
        (l(lang, "year"), years.unwrap_or_else(|| l(lang, "na"))),
        (
            l(lang, "check"),
            s(&vi["check_digit"]).unwrap_or_else(|| l(lang, "na")),
        ),
        (
            l(lang, "standard"),
            s(&veh["obd_standard_name"]).unwrap_or_else(|| l(lang, "na")),
        ),
        (
            l(lang, "fuel"),
            s(&veh["fuel_type_key"]).unwrap_or_else(|| l(lang, "na")),
        ),
        (
            l(lang, "mil"),
            if veh["mil"].as_bool() == Some(true) {
                l(lang, "on")
            } else {
                l(lang, "off")
            },
        ),
        (
            l(lang, "dist_mil"),
            opt_num(&veh["distance_mil_km"], 0, "km", lang),
        ),
        (
            l(lang, "dist_clr"),
            opt_num(&veh["distance_since_clear_km"], 0, "km", lang),
        ),
        (
            l(lang, "odometer"),
            opt_num(&veh["odometer_km"], 1, "km", lang),
        ),
    ];
    if let Some(p) = r["profile"]["name"].as_str() {
        vrows.insert(1, (l(lang, "profile"), p.to_string()));
    }
    sections.push((l(lang, "vehicle"), vrows, None, None));
    let ecus: Vec<Vec<String>> = veh["ecus"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            vec![
                s(&e["id"]).unwrap_or_default(),
                s(&e["name"]).unwrap_or_else(|| l(lang, "na")),
                e["calibration_ids"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default(),
                e["cvns"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default(),
            ]
        })
        .collect();
    sections.push((
        l(lang, "ecus"),
        vec![],
        Some((
            vec![
                l(lang, "ecu"),
                l(lang, "name"),
                l(lang, "calid"),
                l(lang, "cvn"),
            ],
            ecus,
        )),
        None,
    ));
    let dtcs: Vec<Vec<String>> = r["dtcs"]["dtcs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            vec![
                s(&d["code"]).unwrap_or_default(),
                l(lang, d["kind"].as_str().unwrap_or("")),
                s(&d["ecu"]).unwrap_or_default(),
                l(lang, d["system"].as_str().unwrap_or("")),
                l(lang, d["scope"].as_str().unwrap_or("")),
                s(&d["description"]).unwrap_or_else(|| l(lang, "no_desc")),
            ]
        })
        .collect();
    let none = dtcs.is_empty().then(|| l(lang, "none"));
    sections.push((
        l(lang, "dtcs"),
        vec![],
        (!dtcs.is_empty()).then(|| {
            (
                vec![
                    l(lang, "code"),
                    l(lang, "kind"),
                    l(lang, "ecu"),
                    l(lang, "system"),
                    l(lang, "scope"),
                    l(lang, "desc"),
                ],
                dtcs,
            )
        }),
        none,
    ));
    for f in r["dtcs"]["freeze"].as_array().into_iter().flatten() {
        let rows: Vec<Vec<String>> = f["values"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| {
                let key = v["key"].as_str().unwrap_or("");
                vec![
                    format!("{:02X}", v["pid"].as_u64().unwrap_or(0)),
                    pid_name(key, lang),
                    format!(
                        "{} {}",
                        fmt_num(v["value"].as_f64().unwrap_or(0.0), pid_dec(key), lang),
                        v["unit"].as_str().unwrap_or("")
                    )
                    .trim()
                    .to_string(),
                ]
            })
            .collect();
        sections.push((
            format!(
                "{} {} {} ({})",
                l(lang, "freeze"),
                l(lang, "for"),
                f["dtc"].as_str().unwrap_or(""),
                f["ecu"].as_str().unwrap_or("")
            ),
            vec![],
            Some((
                vec![l(lang, "pid"), l(lang, "name"), l(lang, "value")],
                rows,
            )),
            None,
        ));
    }
    for rd in veh["readiness"].as_array().into_iter().flatten() {
        let rows: Vec<Vec<String>> = rd["monitors"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| {
                let av = m["available"].as_bool() == Some(true);
                vec![
                    m["key"].as_str().unwrap_or("").to_string(),
                    l(lang, if av { "yes" } else { "no" }),
                    if av {
                        l(
                            lang,
                            if m["complete"].as_bool() == Some(true) {
                                "complete"
                            } else {
                                "incomplete"
                            },
                        )
                    } else {
                        "–".into()
                    },
                ]
            })
            .collect();
        sections.push((
            format!(
                "{} ({})",
                l(lang, "readiness"),
                rd["ecu"].as_str().unwrap_or("")
            ),
            vec![],
            Some((
                vec![l(lang, "monitor"), l(lang, "available"), l(lang, "status")],
                rows,
            )),
            None,
        ));
    }
    let snap: Vec<Vec<String>> = r["snapshot"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| {
            let key = v["key"].as_str().unwrap_or("");
            vec![
                format!("{:02X}", v["pid"].as_u64().unwrap_or(0)),
                pid_name(key, lang),
                format!(
                    "{} {}",
                    fmt_num(v["value"].as_f64().unwrap_or(0.0), pid_dec(key), lang),
                    v["unit"].as_str().unwrap_or("")
                )
                .trim()
                .to_string(),
            ]
        })
        .collect();
    if !snap.is_empty() {
        sections.push((
            l(lang, "snapshot"),
            vec![],
            Some((
                vec![l(lang, "pid"), l(lang, "name"), l(lang, "value")],
                snap,
            )),
            None,
        ));
    }
    let notes = r["notes"].as_str().unwrap_or("").trim().to_string();
    if !notes.is_empty() {
        sections.push((l(lang, "notes"), vec![], None, Some(notes)));
    }
    Doc {
        title: l(lang, "title"),
        meta,
        banner,
        sections,
        footer: l(lang, "footer"),
    }
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

pub fn markdown(r: &Value, lang: &str) -> String {
    let d = build(r, lang);
    let mut o = format!("# {}\n\n", d.title);
    for b in &d.banner {
        o += &format!("> **{}**\n\n", md_cell(b));
    }
    for (k, v) in &d.meta {
        o += &format!("- **{}:** {}\n", md_cell(k), md_cell(v));
    }
    for (title, props, table, text) in &d.sections {
        o += &format!("\n## {}\n\n", md_cell(title));
        if !props.is_empty() {
            o += "| | |\n|---|---|\n";
            for (k, v) in props {
                o += &format!("| {} | {} |\n", md_cell(k), md_cell(v));
            }
        }
        if let Some((h, rows)) = table {
            o += &format!(
                "| {} |\n|{}\n",
                h.iter().map(|x| md_cell(x)).collect::<Vec<_>>().join(" | "),
                "---|".repeat(h.len())
            );
            for row in rows {
                o += &format!(
                    "| {} |\n",
                    row.iter()
                        .map(|x| md_cell(x))
                        .collect::<Vec<_>>()
                        .join(" | ")
                );
            }
        }
        if let Some(t) = text {
            o += &format!(
                "{}\n",
                t.lines().map(md_cell).collect::<Vec<_>>().join("  \n")
            );
        }
    }
    o += &format!("\n---\n\n{}\n", d.footer);
    o
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn html(r: &Value, lang: &str) -> String {
    let d = build(r, lang);
    let mut o = format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{}</title>\n<style>body{{font:13px/1.45 system-ui,sans-serif;color:#1d2125;margin:24px;max-width:1000px}}h1{{font-size:20px}}h2{{font-size:15px;margin-top:22px;border-bottom:1px solid #d0d5da;padding-bottom:4px}}table{{border-collapse:collapse;width:100%}}th,td{{text-align:left;border-bottom:1px solid #e1e4e8;padding:4px 8px;vertical-align:top}}th{{background:#f3f4f6;font-weight:600}}.banner{{border:1px solid #b45309;background:#fff7ed;padding:6px 10px;font-weight:600}}.meta{{color:#4b5563}}footer{{margin-top:24px;color:#6b7280;font-size:12px}}@media print{{body{{margin:0}}}}</style></head><body>\n<h1>{}</h1>\n",
        if lang == "de" { "de-CH" } else { "en-GB" },
        esc(&d.title),
        esc(&d.title)
    );
    for b in &d.banner {
        o += &format!("<p class=\"banner\">{}</p>\n", esc(b));
    }
    o += "<p class=\"meta\">";
    o += &d
        .meta
        .iter()
        .map(|(k, v)| format!("<b>{}:</b> {}", esc(k), esc(v)))
        .collect::<Vec<_>>()
        .join("<br>");
    o += "</p>\n";
    for (title, props, table, text) in &d.sections {
        o += &format!("<h2>{}</h2>\n", esc(title));
        if !props.is_empty() {
            o += "<table>";
            for (k, v) in props {
                o += &format!("<tr><th>{}</th><td>{}</td></tr>", esc(k), esc(v));
            }
            o += "</table>\n";
        }
        if let Some((h, rows)) = table {
            o += "<table><thead><tr>";
            for x in h {
                o += &format!("<th>{}</th>", esc(x));
            }
            o += "</tr></thead><tbody>";
            for row in rows {
                o += "<tr>";
                for x in row {
                    o += &format!("<td>{}</td>", esc(x));
                }
                o += "</tr>";
            }
            o += "</tbody></table>\n";
        }
        if let Some(t) = text {
            o += &format!("<p>{}</p>\n", esc(t).replace('\n', "<br>"));
        }
    }
    o += &format!("<footer>{}</footer>\n</body></html>\n", esc(&d.footer));
    o
}

pub fn garage(r: &Value) -> Value {
    let veh = &r["vehicle"];
    let incomplete: Vec<Value> = veh["readiness"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|rd| rd["monitors"].as_array().cloned().unwrap_or_default())
        .filter(|m| {
            m["available"].as_bool() == Some(true) && m["complete"].as_bool() == Some(false)
        })
        .map(|m| m["key"].clone())
        .collect();
    json!({
        "format": "openobd.garage-export",
        "version": 1,
        "exported_at": iso(crate::now_ms()),
        "simulated": r["source"]["simulated"],
        "report_id": r["id"],
        "vehicle": {
            "vin": veh["vin"],
            "name": r["profile"]["name"],
            "fuel_type": veh["fuel_type_key"],
            "obd_standard": veh["obd_standard_name"],
        },
        "odometer_km": veh["odometer_km"],
        "odometer_source": if veh["odometer_km"].is_number() { json!("obd_mode01_pid_a6") } else { Value::Null },
        "diagnostics": {
            "read_at": iso(r["created"].as_i64().unwrap_or(0)),
            "mil": veh["mil"],
            "dtcs": r["dtcs"]["dtcs"].as_array().into_iter().flatten().map(|d| json!({ "code": d["code"], "kind": d["kind"], "ecu": d["ecu"] })).collect::<Vec<_>>(),
            "readiness_incomplete": incomplete,
            "distance_since_clear_km": veh["distance_since_clear_km"],
        },
    })
}

pub fn file_base(prefix: &str, vin: Option<&str>, ms: i64) -> String {
    let v: String = vin
        .unwrap_or("unknown")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    format!("{prefix}-{v}-{}", stamp(ms))
}

pub fn channel_label(c: &str) -> (String, String) {
    match c {
        "fuel_lph" => ("Fuel consumption estimate".into(), "L/h".into()),
        "fuel_l100" => ("Fuel consumption estimate".into(), "L/100 km".into()),
        _ => u8::from_str_radix(c, 16)
            .ok()
            .and_then(pids::def)
            .map(|d| (d.en.to_string(), d.unit.to_string()))
            .unwrap_or_else(|| (c.to_string(), String::new())),
    }
}

fn csv_cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) {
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

pub fn csv(log: &LogInfo, samples: &[(u64, i64, String, f64)]) -> String {
    let mut rows: BTreeMap<u64, (i64, BTreeMap<&str, f64>)> = BTreeMap::new();
    for (seq, t, c, v) in samples {
        rows.entry(*seq)
            .or_insert((*t, BTreeMap::new()))
            .1
            .insert(c.as_str(), *v);
    }
    let mut o = String::from("time_utc,elapsed_s");
    for c in &log.channels {
        let (n, u) = channel_label(c);
        o += &format!(
            ",{}",
            csv_cell(&if u.is_empty() {
                n
            } else {
                format!("{n} [{u}]")
            })
        );
    }
    o += "\n";
    let t0 = rows.values().next().map(|x| x.0).unwrap_or(log.started);
    for (t, vals) in rows.values() {
        let ms = t.rem_euclid(1000);
        let i = iso(*t);
        o += &format!("{}.{ms:03}Z,{:.3}", &i[..19], (*t - t0) as f64 / 1000.0);
        for c in &log.channels {
            o += ",";
            if let Some(v) = vals.get(c.as_str()) {
                o += &format!("{}", (v * 10000.0).round() / 10000.0);
            }
        }
        o += "\n";
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(fmt_num(1234.5, 2, "de"), "1’234.50");
        assert_eq!(fmt_num(1234567.0, 0, "en"), "1,234,567");
        assert_eq!(fmt_num(-3.25, 1, "en"), "−3.2");
        assert_eq!(fmt_num(-0.01, 1, "en"), "0.0");
        assert_eq!(fmt_date(1_796_299_200_000, "de"), "03.12.2026 12:00 UTC");
        assert_eq!(fmt_date(1_796_299_200_000, "en"), "03/12/2026 12:00 UTC");
    }

    #[test]
    fn escaping() {
        assert_eq!(
            esc("<a href='x'>&</a>"),
            "&lt;a href=&#39;x&#39;&gt;&amp;&lt;/a&gt;"
        );
        assert_eq!(csv_cell("=1+1"), "'=1+1");
        assert_eq!(csv_cell("a,b"), "\"a,b\"");
        assert_eq!(md_cell("a|b"), "a\\|b");
    }
}
