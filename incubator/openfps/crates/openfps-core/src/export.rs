use crate::stats::{self, Stats};
use crate::store::Session;
use crate::{iso, stamp, write_atomic, Error, Result};
use serde::Serialize;
use serde_json::json;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    De,
}

impl Lang {
    pub fn parse(s: Option<&str>) -> Lang {
        match s {
            Some(x) if x.starts_with("de") => Lang::De,
            _ => Lang::En,
        }
    }
}

pub fn num(v: f64, digits: usize, lang: Lang) -> String {
    if !v.is_finite() {
        return "–".into();
    }
    let s = format!("{:.*}", digits, v.abs());
    let (int, frac) = s
        .split_once('.')
        .map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    let sep = if lang == Lang::De { '’' } else { ',' };
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    if v < 0.0 && v.abs() >= 0.5 * 10f64.powi(-(digits as i32)) {
        out.insert(0, '-');
    }
    out
}

fn tr(lang: Lang, key: &str) -> &'static str {
    let de = lang == Lang::De;
    match key {
        "title" => {
            if de {
                "OpenFPS-Bericht"
            } else {
                "OpenFPS report"
            }
        }
        "compare" => {
            if de {
                "OpenFPS-Vergleich"
            } else {
                "OpenFPS comparison"
            }
        }
        "generated" => {
            if de {
                "Erstellt"
            } else {
                "Generated"
            }
        }
        "session" => {
            if de {
                "Aufzeichnung"
            } else {
                "Session"
            }
        }
        "app" => {
            if de {
                "Anwendung"
            } else {
                "Application"
            }
        }
        "source" => {
            if de {
                "Quelle"
            } else {
                "Source"
            }
        }
        "started" => {
            if de {
                "Beginn"
            } else {
                "Started"
            }
        }
        "duration" => {
            if de {
                "Dauer"
            } else {
                "Duration"
            }
        }
        "frames" => "Frames",
        "metric" => {
            if de {
                "Messgrösse"
            } else {
                "Metric"
            }
        }
        "value" => {
            if de {
                "Wert"
            } else {
                "Value"
            }
        }
        "framerate" => {
            if de {
                "Bildrate"
            } else {
                "Frame rate"
            }
        }
        "avg_fps" => {
            if de {
                "Durchschnittliche FPS"
            } else {
                "Average FPS"
            }
        }
        "low1_fps" => {
            if de {
                "1 % Low (FPS)"
            } else {
                "1 % low (FPS)"
            }
        }
        "low01_fps" => {
            if de {
                "0.1 % Low (FPS)"
            } else {
                "0.1 % low (FPS)"
            }
        }
        "ft_avg" => {
            if de {
                "Frametime Mittel (ms)"
            } else {
                "Frame time average (ms)"
            }
        }
        "ft_min" => {
            if de {
                "Frametime Minimum (ms)"
            } else {
                "Frame time minimum (ms)"
            }
        }
        "ft_p50" => {
            if de {
                "Frametime P50 (ms)"
            } else {
                "Frame time P50 (ms)"
            }
        }
        "ft_p90" => {
            if de {
                "Frametime P90 (ms)"
            } else {
                "Frame time P90 (ms)"
            }
        }
        "ft_p95" => {
            if de {
                "Frametime P95 (ms)"
            } else {
                "Frame time P95 (ms)"
            }
        }
        "ft_p99" => {
            if de {
                "Frametime P99 (ms)"
            } else {
                "Frame time P99 (ms)"
            }
        }
        "ft_p999" => {
            if de {
                "Frametime P99.9 (ms)"
            } else {
                "Frame time P99.9 (ms)"
            }
        }
        "ft_max" => {
            if de {
                "Frametime Maximum (ms)"
            } else {
                "Frame time maximum (ms)"
            }
        }
        "ft_stddev" => {
            if de {
                "Frametime Standardabweichung (ms)"
            } else {
                "Frame time standard deviation (ms)"
            }
        }
        "stutters" => {
            if de {
                "Ruckler"
            } else {
                "Stutters"
            }
        }
        "dropped" => {
            if de {
                "Nicht angezeigte Frames"
            } else {
                "Frames not displayed"
            }
        }
        "telemetry" => {
            if de {
                "Systemwerte (Mittel / Maximum)"
            } else {
                "System telemetry (average / maximum)"
            }
        }
        "cpu" => {
            if de {
                "CPU-Last (%)"
            } else {
                "CPU load (%)"
            }
        }
        "gpu_util" => {
            if de {
                "GPU-Last (%)"
            } else {
                "GPU load (%)"
            }
        }
        "ram" => {
            if de {
                "Arbeitsspeicher belegt (GiB)"
            } else {
                "RAM used (GiB)"
            }
        }
        "vram" => {
            if de {
                "VRAM belegt (GiB)"
            } else {
                "VRAM used (GiB)"
            }
        }
        "cpu_temp" => {
            if de {
                "CPU-Temperatur (°C)"
            } else {
                "CPU temperature (°C)"
            }
        }
        "gpu_temp" => {
            if de {
                "GPU-Temperatur (°C)"
            } else {
                "GPU temperature (°C)"
            }
        }
        "unavailable" => {
            if de {
                "nicht verfügbar"
            } else {
                "unavailable"
            }
        }
        "system" => "System",
        "os" => {
            if de {
                "Betriebssystem"
            } else {
                "Operating system"
            }
        }
        "cpu_name" => {
            if de {
                "Prozessor"
            } else {
                "Processor"
            }
        }
        "gpus" => {
            if de {
                "Grafik"
            } else {
                "Graphics"
            }
        }
        "nosystem" => {
            if de {
                "Keine Systemangaben in dieser Aufzeichnung."
            } else {
                "No system information in this session."
            }
        }
        "definitions" => {
            if de {
                "Definitionen"
            } else {
                "Definitions"
            }
        }
        "def_avg" => {
            if de {
                "Durchschnittliche FPS = Anzahl Frames × 1000 / Summe der Frametimes (ms)."
            } else {
                "Average FPS = number of frames × 1000 / sum of frame times (ms)."
            }
        }
        "def_low" => {
            if de {
                "1 % Low = 1000 / 99. Perzentil der Frametimes; 0.1 % Low = 1000 / 99.9. Perzentil (Nearest-Rank-Methode: Rang = aufgerundet p/100 × n)."
            } else {
                "1 % low = 1000 / 99th percentile frame time; 0.1 % low = 1000 / 99.9th percentile (nearest-rank method: rank = ceil(p/100 × n))."
            }
        }
        "def_stutter" => {
            if de {
                "Ruckler = Frame, dessen Frametime grösser ist als 2 × Median der bis zu 30 vorangehenden Frames (ab dem 6. Frame)."
            } else {
                "Stutter = a frame whose frame time exceeds 2 × the median of up to 30 preceding frames (from the 6th frame on)."
            }
        }
        "warnings" => {
            if de {
                "Hinweise"
            } else {
                "Notes"
            }
        }
        "synthetic" => {
            if de {
                "Synthetische Daten aus der Testquelle, keine Messung."
            } else {
                "Synthetic data from the test source, not a measurement."
            }
        }
        "sampled" => {
            if de {
                "Die MangoHud-Zeilen sind Stichproben (log_interval), nicht jeder einzelne Frame; Low-Werte beruhen auf diesen Stichproben."
            } else {
                "The MangoHud rows are samples (log_interval), not every frame; the low values are based on these samples."
            }
        }
        "graph" => {
            if de {
                "Frametime-Verlauf (ms)"
            } else {
                "Frame time over the run (ms)"
            }
        }
        "curve" => {
            if de {
                "Frametime-Perzentile (ms)"
            } else {
                "Frame time percentiles (ms)"
            }
        }
        "diff" => {
            if de {
                "Differenz"
            } else {
                "Difference"
            }
        }
        "notes" => {
            if de {
                "Notizen"
            } else {
                "Notes"
            }
        }
        _ => "",
    }
}

const STAT_ROWS: [&str; 13] = [
    "avg_fps",
    "low1_fps",
    "low01_fps",
    "ft_avg",
    "ft_min",
    "ft_p50",
    "ft_p90",
    "ft_p95",
    "ft_p99",
    "ft_p999",
    "ft_max",
    "ft_stddev",
    "stutters",
];

fn stat(s: &Stats, k: &str) -> f64 {
    match k {
        "avg_fps" => s.avg_fps,
        "low1_fps" => s.low1_fps,
        "low01_fps" => s.low01_fps,
        "ft_avg" => s.ft_avg,
        "ft_min" => s.ft_min,
        "ft_p50" => s.ft_p50,
        "ft_p90" => s.ft_p90,
        "ft_p95" => s.ft_p95,
        "ft_p99" => s.ft_p99,
        "ft_p999" => s.ft_p999,
        "ft_max" => s.ft_max,
        "ft_stddev" => s.ft_stddev,
        "stutters" => s.stutters as f64,
        "frames" => s.frames as f64,
        _ => f64::NAN,
    }
}

fn digits(k: &str) -> usize {
    match k {
        "stutters" | "frames" => 0,
        k if k.ends_with("fps") => 1,
        _ => 2,
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Agg {
    pub key: String,
    pub avg: Option<f64>,
    pub max: Option<f64>,
    pub reason: Option<String>,
}

pub fn telemetry_summary(s: &Session) -> Vec<Agg> {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let keys = ["cpu", "gpu_util", "ram", "vram", "cpu_temp", "gpu_temp"];
    keys.iter()
        .map(|&k| {
            let vals: Vec<f64> = s
                .samples
                .iter()
                .filter_map(|x| match k {
                    "cpu" => x.cpu.map(f64::from),
                    "gpu_util" => x.gpu_util.map(f64::from),
                    "ram" => x.ram_used.map(|v| v as f64 / GIB),
                    "vram" => x.vram_used.map(|v| v as f64 / GIB),
                    "cpu_temp" => x.cpu_temp.map(f64::from),
                    _ => x.gpu_temp.map(f64::from),
                })
                .collect();
            if vals.is_empty() {
                Agg {
                    key: k.into(),
                    avg: None,
                    max: None,
                    reason: Some(
                        s.unavailable
                            .get(k)
                            .cloned()
                            .unwrap_or_else(|| "no samples were recorded".into()),
                    ),
                }
            } else {
                Agg {
                    key: k.into(),
                    avg: Some(vals.iter().sum::<f64>() / vals.len() as f64),
                    max: vals.iter().copied().reduce(f64::max),
                    reason: None,
                }
            }
        })
        .collect()
}

pub fn frames_csv(s: &Session) -> String {
    let mut out = String::with_capacity(s.frametimes.len() * 32);
    out.push_str("frame,time_ms,frametime_ms,fps\n");
    let mut t = 0.0f64;
    for (i, &ft) in s.frametimes.iter().enumerate() {
        t += ft as f64;
        let _ = writeln!(
            out,
            "{},{:.3},{:.3},{:.2}",
            i + 1,
            t,
            ft,
            1000.0 / ft as f64
        );
    }
    out
}

pub fn telemetry_csv(s: &Session) -> String {
    let mut out = String::from("time_ms,cpu_pct,gpu_pct,ram_used_bytes,ram_total_bytes,vram_used_bytes,vram_total_bytes,cpu_temp_c,gpu_temp_c\n");
    fn o<T: std::fmt::Display>(v: Option<T>) -> String {
        v.map(|x| x.to_string()).unwrap_or_default()
    }
    for x in &s.samples {
        let _ = writeln!(
            out,
            "{:.0},{},{},{},{},{},{},{},{}",
            x.t_ms,
            o(x.cpu),
            o(x.gpu_util),
            o(x.ram_used),
            o(x.ram_total),
            o(x.vram_used),
            o(x.vram_total),
            o(x.cpu_temp),
            o(x.gpu_temp)
        );
    }
    out
}

pub fn session_json(s: &Session) -> String {
    serde_json::to_string_pretty(&json!({
        "format": "openfps-session",
        "version": 1,
        "generator": format!("OpenFPS {}", env!("CARGO_PKG_VERSION")),
        "definitions": {
            "avg_fps": "frames * 1000 / sum(frametime_ms)",
            "low1_fps": "1000 / P99(frametime_ms), nearest rank",
            "low01_fps": "1000 / P99.9(frametime_ms), nearest rank",
            "stutter": format!("frametime > {} * median of up to {} preceding frames, from frame {}", stats::STUTTER_FACTOR, stats::STUTTER_WINDOW, stats::STUTTER_MIN_HISTORY + 1),
        },
        "session": s,
        "telemetry_summary": telemetry_summary(s),
    }))
    .unwrap_or_default()
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn md(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn source_label(src: &str) -> &'static str {
    match src {
        "presentmon" => "PresentMon (live)",
        "presentmon_csv" => "PresentMon CSV",
        "mangohud" => "MangoHud (live log)",
        "mangohud_csv" => "MangoHud CSV",
        "synthetic" => "Synthetic test source",
        _ => "Other",
    }
}

fn header_rows(s: &Session, lang: Lang) -> Vec<(String, String)> {
    vec![
        (tr(lang, "app").into(), s.summary.app.clone()),
        (
            tr(lang, "source").into(),
            format!(
                "{} · {}",
                source_label(&s.summary.source),
                s.summary.source_detail
            ),
        ),
        (tr(lang, "started").into(), iso(s.summary.started_ms)),
        (
            tr(lang, "duration").into(),
            format!("{} s", num(s.stats.duration_ms / 1000.0, 1, lang)),
        ),
        (
            tr(lang, "frames").into(),
            num(s.stats.frames as f64, 0, lang),
        ),
        (
            tr(lang, "dropped").into(),
            num(s.summary.dropped as f64, 0, lang),
        ),
    ]
}

fn notes(s: &Session, lang: Lang) -> Vec<String> {
    let mut v = Vec::new();
    if s.summary.synthetic {
        v.push(tr(lang, "synthetic").to_string());
    }
    if s.summary.sampled {
        v.push(tr(lang, "sampled").to_string());
    }
    for w in &s.warnings {
        if w != "sampled" {
            v.push(w.clone());
        }
    }
    v
}

fn system_rows(s: &Session, lang: Lang) -> Vec<(String, String)> {
    match &s.system {
        None => vec![],
        Some(x) => {
            let mut r = vec![
                (
                    tr(lang, "os").into(),
                    format!("{} {}", x.os, x.kernel).trim().to_string(),
                ),
                (tr(lang, "cpu_name").into(), x.cpu.clone()),
                (tr(lang, "gpus").into(), x.gpus.join(", ")),
            ];
            if let Some(d) = &x.driver {
                r.push(("Driver".into(), d.clone()));
            }
            r
        }
    }
}

fn tel_value(a: &Agg, lang: Lang) -> String {
    match (a.avg, a.max) {
        (Some(x), Some(m)) => format!("{} / {}", num(x, 1, lang), num(m, 1, lang)),
        _ => format!(
            "{}: {}",
            tr(lang, "unavailable"),
            a.reason.clone().unwrap_or_default()
        ),
    }
}

pub fn report_md(list: &[&Session], lang: Lang, now: i64) -> String {
    let mut o = String::new();
    let compare = list.len() > 1;
    let names: Vec<String> = list.iter().map(|s| s.summary.name.clone()).collect();
    let _ = writeln!(
        o,
        "# {}: {}\n",
        tr(lang, if compare { "compare" } else { "title" }),
        md(&names.join(" ↔ "))
    );
    let _ = writeln!(
        o,
        "{} {} · OpenFPS {}\n",
        tr(lang, "generated"),
        iso(now),
        env!("CARGO_PKG_VERSION")
    );
    let head = |o: &mut String, first: &str| {
        let _ = write!(o, "| {first} |");
        for s in list {
            let _ = write!(o, " {} |", md(&s.summary.name));
        }
        if compare {
            let _ = write!(o, " {} |", tr(lang, "diff"));
        }
        o.push('\n');
        o.push_str(&"|---".repeat(list.len() + 1 + usize::from(compare)));
        o.push_str("|\n");
    };
    head(&mut o, tr(lang, "session"));
    for i in 0..header_rows(list[0], lang).len() {
        let _ = write!(o, "| {} |", header_rows(list[0], lang)[i].0);
        for s in list {
            let _ = write!(o, " {} |", md(&header_rows(s, lang)[i].1));
        }
        if compare {
            o.push_str(" |");
        }
        o.push('\n');
    }
    let _ = writeln!(o, "\n## {}\n", tr(lang, "framerate"));
    head(&mut o, tr(lang, "metric"));
    for k in STAT_ROWS {
        let _ = write!(o, "| {} |", tr(lang, k));
        for s in list {
            let _ = write!(o, " {} |", num(stat(&s.stats, k), digits(k), lang));
        }
        if compare {
            let a = stat(&list[0].stats, k);
            let b = stat(&list[1].stats, k);
            let pct = if a != 0.0 {
                format!(
                    " ({}{} %)",
                    if b >= a { "+" } else { "" },
                    num((b - a) / a * 100.0, 1, lang)
                )
            } else {
                String::new()
            };
            let _ = write!(
                o,
                " {}{}{} |",
                if b >= a { "+" } else { "" },
                num(b - a, digits(k), lang),
                pct
            );
        }
        o.push('\n');
    }
    let _ = writeln!(o, "\n## {}\n", tr(lang, "telemetry"));
    head(&mut o, tr(lang, "metric"));
    let tels: Vec<Vec<Agg>> = list.iter().map(|s| telemetry_summary(s)).collect();
    for (i, a) in tels[0].iter().enumerate() {
        let _ = write!(o, "| {} |", tr(lang, &a.key));
        for t in &tels {
            let _ = write!(o, " {} |", md(&tel_value(&t[i], lang)));
        }
        if compare {
            o.push_str(" |");
        }
        o.push('\n');
    }
    let _ = writeln!(o, "\n## {}\n", tr(lang, "system"));
    for s in list {
        if compare {
            let _ = writeln!(o, "**{}**\n", md(&s.summary.name));
        }
        let rows = system_rows(s, lang);
        if rows.is_empty() {
            let _ = writeln!(o, "{}\n", tr(lang, "nosystem"));
        }
        for (k, v) in rows {
            let _ = writeln!(o, "- {k}: {}", md(&v));
        }
        o.push('\n');
    }
    let ns: Vec<(String, Vec<String>)> = list
        .iter()
        .map(|s| (s.summary.name.clone(), notes(s, lang)))
        .collect();
    if ns.iter().any(|(_, n)| !n.is_empty()) || list.iter().any(|s| !s.summary.notes.is_empty()) {
        let _ = writeln!(o, "## {}\n", tr(lang, "warnings"));
        for (s, (name, n)) in list.iter().zip(&ns) {
            for x in n {
                let _ = writeln!(o, "- {}: {}", md(name), md(x));
            }
            if !s.summary.notes.is_empty() {
                let _ = writeln!(
                    o,
                    "- {} ({}): {}",
                    md(name),
                    tr(lang, "notes"),
                    md(&s.summary.notes)
                );
            }
        }
        o.push('\n');
    }
    let _ = writeln!(o, "## {}\n", tr(lang, "definitions"));
    for k in ["def_avg", "def_low", "def_stutter"] {
        let _ = writeln!(o, "- {}", tr(lang, k));
    }
    o
}

const COLORS: [&str; 2] = ["#2f6fdf", "#d9771e"];

fn svg_frametimes(list: &[&Session]) -> String {
    let (w, h) = (900.0, 220.0);
    let max = list
        .iter()
        .map(|s| {
            stats::percentile(
                &{
                    let mut v: Vec<f64> = s.frametimes.iter().map(|&x| x as f64).collect();
                    v.sort_by(f64::total_cmp);
                    v
                },
                99.9,
            )
        })
        .fold(1.0f64, f64::max)
        * 1.2;
    let mut o = format!("<svg viewBox=\"0 0 {w} {h}\" width=\"100%\" role=\"img\"><rect width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#ccc\"/>");
    for g in 1..4 {
        let y = h - h * g as f64 / 4.0;
        let _ = write!(o, "<line x1=\"0\" x2=\"{w}\" y1=\"{y:.1}\" y2=\"{y:.1}\" stroke=\"#eee\"/><text x=\"4\" y=\"{:.1}\" font-size=\"11\" fill=\"#666\">{:.1} ms</text>", y - 3.0, max * g as f64 / 4.0);
    }
    for (i, s) in list.iter().enumerate() {
        let b = stats::decimate(&s.frametimes, 450);
        let n = b.len().max(1) as f64;
        let mut pts = String::new();
        for (j, (_, hi)) in b.iter().enumerate() {
            let _ = write!(
                pts,
                "{:.1},{:.1} ",
                j as f64 / n * w,
                h - (*hi as f64 / max * h).min(h)
            );
        }
        for (j, (lo, _)) in b.iter().enumerate().rev() {
            let _ = write!(
                pts,
                "{:.1},{:.1} ",
                j as f64 / n * w,
                h - (*lo as f64 / max * h).min(h)
            );
        }
        let _ = write!(o, "<polygon points=\"{}\" fill=\"{}\" fill-opacity=\"0.55\" stroke=\"{}\" stroke-width=\"0.6\"/>", pts.trim(), COLORS[i % 2], COLORS[i % 2]);
    }
    o.push_str("</svg>");
    o
}

fn svg_curve(list: &[&Session]) -> String {
    let (w, h) = (900.0, 220.0);
    let curves: Vec<Vec<(f64, f64)>> = list
        .iter()
        .map(|s| stats::percentile_curve(&s.frametimes))
        .collect();
    let max = curves
        .iter()
        .flat_map(|c| c.iter().map(|p| p.1))
        .fold(1.0f64, f64::max)
        * 1.1;
    let mut o = format!("<svg viewBox=\"0 0 {w} {h}\" width=\"100%\" role=\"img\"><rect width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#ccc\"/>");
    let n = stats::CURVE_POINTS.len() as f64 - 1.0;
    for (i, c) in curves.iter().enumerate() {
        let pts: Vec<String> = c
            .iter()
            .enumerate()
            .map(|(j, p)| format!("{:.1},{:.1}", j as f64 / n * w, h - p.1 / max * h))
            .collect();
        let _ = write!(
            o,
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"/>",
            pts.join(" "),
            COLORS[i % 2]
        );
    }
    for (j, p) in stats::CURVE_POINTS.iter().enumerate() {
        if [0, 3, 6, 9, 13, 15].contains(&j) {
            let _ = write!(
                o,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" fill=\"#666\">P{}</text>",
                (j as f64 / n * w).min(w - 40.0) + 2.0,
                h - 4.0,
                p
            );
        }
    }
    o.push_str("</svg>");
    o
}

pub fn report_html(list: &[&Session], lang: Lang, now: i64) -> String {
    let compare = list.len() > 1;
    let names: Vec<String> = list.iter().map(|s| s.summary.name.clone()).collect();
    let title = format!(
        "{}: {}",
        tr(lang, if compare { "compare" } else { "title" }),
        names.join(" ↔ ")
    );
    let mut o = String::new();
    let _ = write!(o, "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{}</title><style>body{{font:13px/1.45 system-ui,sans-serif;margin:24px;color:#1d1f23;max-width:980px}}h1{{font-size:18px}}h2{{font-size:15px;margin-top:22px}}table{{border-collapse:collapse;width:100%}}th,td{{border:1px solid #d6d9de;padding:4px 8px;text-align:left}}td.n{{text-align:right;font-variant-numeric:tabular-nums}}th{{background:#f3f4f6}}.k{{display:inline-block;width:10px;height:10px;margin-right:6px}}.m{{color:#555}}</style></head><body>", if lang == Lang::De { "de-CH" } else { "en" }, esc(&title));
    let _ = write!(
        o,
        "<h1>{}</h1><p class=\"m\">{} {} · OpenFPS {}</p>",
        esc(&title),
        tr(lang, "generated"),
        iso(now),
        env!("CARGO_PKG_VERSION")
    );
    let head = |o: &mut String, first: &str| {
        let _ = write!(o, "<table><tr><th>{first}</th>");
        for (i, s) in list.iter().enumerate() {
            let _ = write!(
                o,
                "<th><span class=\"k\" style=\"background:{}\"></span>{}</th>",
                COLORS[i % 2],
                esc(&s.summary.name)
            );
        }
        if compare {
            let _ = write!(o, "<th>{}</th>", tr(lang, "diff"));
        }
        o.push_str("</tr>");
    };
    head(&mut o, tr(lang, "session"));
    for i in 0..header_rows(list[0], lang).len() {
        let _ = write!(o, "<tr><th>{}</th>", header_rows(list[0], lang)[i].0);
        for s in list {
            let _ = write!(o, "<td>{}</td>", esc(&header_rows(s, lang)[i].1));
        }
        if compare {
            o.push_str("<td></td>");
        }
        o.push_str("</tr>");
    }
    o.push_str("</table>");
    let _ = write!(o, "<h2>{}</h2>", tr(lang, "framerate"));
    head(&mut o, tr(lang, "metric"));
    for k in STAT_ROWS {
        let _ = write!(o, "<tr><th>{}</th>", tr(lang, k));
        for s in list {
            let _ = write!(
                o,
                "<td class=\"n\">{}</td>",
                num(stat(&s.stats, k), digits(k), lang)
            );
        }
        if compare {
            let a = stat(&list[0].stats, k);
            let b = stat(&list[1].stats, k);
            let pct = if a != 0.0 {
                format!(
                    " ({}{} %)",
                    if b >= a { "+" } else { "" },
                    num((b - a) / a * 100.0, 1, lang)
                )
            } else {
                String::new()
            };
            let _ = write!(
                o,
                "<td class=\"n\">{}{}{}</td>",
                if b >= a { "+" } else { "" },
                num(b - a, digits(k), lang),
                pct
            );
        }
        o.push_str("</tr>");
    }
    o.push_str("</table>");
    let _ = write!(o, "<h2>{}</h2>{}", tr(lang, "graph"), svg_frametimes(list));
    let _ = write!(o, "<h2>{}</h2>{}", tr(lang, "curve"), svg_curve(list));
    let _ = write!(o, "<h2>{}</h2>", tr(lang, "telemetry"));
    head(&mut o, tr(lang, "metric"));
    let tels: Vec<Vec<Agg>> = list.iter().map(|s| telemetry_summary(s)).collect();
    for (i, a) in tels[0].iter().enumerate() {
        let _ = write!(o, "<tr><th>{}</th>", tr(lang, &a.key));
        for t in &tels {
            let _ = write!(o, "<td>{}</td>", esc(&tel_value(&t[i], lang)));
        }
        if compare {
            o.push_str("<td></td>");
        }
        o.push_str("</tr>");
    }
    o.push_str("</table>");
    let _ = write!(o, "<h2>{}</h2>", tr(lang, "system"));
    for s in list {
        if compare {
            let _ = write!(o, "<p><b>{}</b></p>", esc(&s.summary.name));
        }
        let rows = system_rows(s, lang);
        if rows.is_empty() {
            let _ = write!(o, "<p>{}</p>", tr(lang, "nosystem"));
        } else {
            o.push_str("<ul>");
            for (k, v) in rows {
                let _ = write!(o, "<li>{k}: {}</li>", esc(&v));
            }
            o.push_str("</ul>");
        }
    }
    let ns: Vec<Vec<String>> = list.iter().map(|s| notes(s, lang)).collect();
    if ns.iter().any(|n| !n.is_empty()) || list.iter().any(|s| !s.summary.notes.is_empty()) {
        let _ = write!(o, "<h2>{}</h2><ul>", tr(lang, "warnings"));
        for (s, n) in list.iter().zip(&ns) {
            for x in n {
                let _ = write!(o, "<li>{}: {}</li>", esc(&s.summary.name), esc(x));
            }
            if !s.summary.notes.is_empty() {
                let _ = write!(
                    o,
                    "<li>{} ({}): {}</li>",
                    esc(&s.summary.name),
                    tr(lang, "notes"),
                    esc(&s.summary.notes)
                );
            }
        }
        o.push_str("</ul>");
    }
    let _ = write!(o, "<h2>{}</h2><ul>", tr(lang, "definitions"));
    for k in ["def_avg", "def_low", "def_stutter"] {
        let _ = write!(o, "<li>{}</li>", tr(lang, k));
    }
    o.push_str("</ul></body></html>\n");
    o
}

pub fn safe_name(s: &str) -> String {
    let v: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let v = v.trim_matches('-').chars().take(60).collect::<String>();
    if v.is_empty() {
        "session".into()
    } else {
        v
    }
}

pub fn write(
    dir: &Path,
    list: &[&Session],
    formats: &[String],
    lang: Lang,
    now: i64,
) -> Result<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Err(
            Error::new("not_dir", format!("{} is not a folder", dir.display()))
                .with("path", dir.display().to_string()),
        );
    }
    if list.is_empty() {
        return Err(Error::required("id"));
    }
    let base = if list.len() > 1 {
        format!(
            "openfps-compare-{}-{}-{}",
            list[0].summary.id,
            list[1].summary.id,
            stamp(now)
        )
    } else {
        format!(
            "openfps-{}-{}-{}",
            list[0].summary.id,
            safe_name(&list[0].summary.name),
            stamp(now)
        )
    };
    let mut out = Vec::new();
    for f in formats {
        let (path, body) = match f.as_str() {
            "csv" if list.len() == 1 => {
                (dir.join(format!("{base}-frames.csv")), frames_csv(list[0]))
            }
            "telemetry" if list.len() == 1 => (
                dir.join(format!("{base}-telemetry.csv")),
                telemetry_csv(list[0]),
            ),
            "json" if list.len() == 1 => (dir.join(format!("{base}.json")), session_json(list[0])),
            "md" => (dir.join(format!("{base}.md")), report_md(list, lang, now)),
            "html" => (
                dir.join(format!("{base}.html")),
                report_html(list, lang, now),
            ),
            other => {
                return Err(Error::invalid(
                    "formats",
                    format!("unknown export format {other}"),
                ))
            }
        };
        write_atomic(&path, body.as_bytes())?;
        out.push(path);
    }
    if out.is_empty() {
        return Err(Error::required("formats"));
    }
    Ok(out)
}
