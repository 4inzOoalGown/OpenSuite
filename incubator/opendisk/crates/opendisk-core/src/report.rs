use crate::{Avail, Device, Inventory};
use std::fmt::{Display, Write};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Json,
    Text,
    Html,
}

impl Format {
    pub fn parse(s: &str) -> Result<Format, String> {
        match s.to_ascii_lowercase().as_str() {
            "json" => Ok(Format::Json),
            "text" | "txt" => Ok(Format::Text),
            "html" | "htm" => Ok(Format::Html),
            other => Err(format!(
                "unknown report format {other} (json, text or html)"
            )),
        }
    }
    pub fn from_path(p: &std::path::Path) -> Format {
        match p
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .as_deref()
        {
            Some("json") => Format::Json,
            Some("html") | Some("htm") => Format::Html,
            _ => Format::Text,
        }
    }
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Format::Json => &["json"],
            Format::Text => &["txt"],
            Format::Html => &["html", "htm"],
        }
    }
}

pub fn utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn bytes(b: u64) -> String {
    let g = b as f64 / 1e9;
    if g >= 1000.0 {
        format!("{:.2} TB", g / 1000.0)
    } else if g >= 1.0 {
        format!("{g:.1} GB")
    } else {
        format!("{:.1} MB", b as f64 / 1e6)
    }
}

fn av<T: Display>(a: &Avail<T>) -> String {
    match a {
        Avail::Available { value } => value.to_string(),
        Avail::Unavailable { reason, .. } => format!("unavailable ({reason})"),
    }
}

fn av_with<T>(a: &Avail<T>, f: impl Fn(&T) -> String) -> String {
    match a {
        Avail::Available { value } => f(value),
        Avail::Unavailable { reason, .. } => format!("unavailable ({reason})"),
    }
}

pub fn device_rows(d: &Device) -> Vec<(&'static str, String)> {
    let h = &d.health;
    let n = &h.nvme;
    vec![
        ("Model", av(&d.model)),
        ("Vendor", av(&d.vendor)),
        ("Serial number", av(&d.serial)),
        ("Firmware", av(&d.firmware)),
        ("Bus", av(&d.transport)),
        ("Capacity", format!("{} ({} bytes)", bytes(d.size), d.size)),
        (
            "Type",
            av_with(&d.rotational, |r| {
                if *r {
                    "rotating (HDD)"
                } else {
                    "solid state (no seek penalty)"
                }
                .into()
            }),
        ),
        ("Removable", d.removable.to_string()),
        ("Read-only", d.read_only.to_string()),
        (
            "Sector size",
            av_with(&d.sector_size, |s| format!("{s} bytes")),
        ),
        ("Partition table", av(&d.partition_style)),
        (
            "Temperature",
            av_with(&h.temperature_c, |t| format!("{t:.1} °C")),
        ),
        (
            "Warning temperature",
            av_with(&h.warning_temperature_c, |t| format!("{t:.0} °C")),
        ),
        (
            "Critical temperature",
            av_with(&h.critical_temperature_c, |t| format!("{t:.0} °C")),
        ),
        ("Power-on hours", av(&h.power_on_hours)),
        ("Power cycles", av(&h.power_cycles)),
        (
            "NVMe critical warning",
            av_with(&n.critical_warning, |v| format!("0x{v:02X}")),
        ),
        (
            "NVMe available spare",
            av_with(&n.available_spare, |v| format!("{v} %")),
        ),
        (
            "NVMe available spare threshold",
            av_with(&n.available_spare_threshold, |v| format!("{v} %")),
        ),
        (
            "NVMe percentage used",
            av_with(&n.percentage_used, |v| format!("{v} %")),
        ),
        ("NVMe media errors", av(&n.media_errors)),
        ("NVMe data read", av_with(&n.data_read_bytes, |v| bytes(*v))),
        (
            "NVMe data written",
            av_with(&n.data_written_bytes, |v| bytes(*v)),
        ),
        ("NVMe unsafe shutdowns", av(&n.unsafe_shutdowns)),
        ("NVMe error log entries", av(&n.error_log_entries)),
    ]
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn text(inv: &Inventory) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "OpenDisk report");
    let _ = writeln!(o, "Generated: {}", utc(inv.collected));
    let _ = writeln!(o, "Source: {} ({})", inv.source, inv.platform);
    let _ = writeln!(
        o,
        "OpenDisk reads values only; it does not change disks. Unavailable values are listed with the reason.\n"
    );
    let _ = writeln!(o, "Volumes");
    if inv.volumes.is_empty() {
        let _ = writeln!(o, "  none listed");
    }
    for v in &inv.volumes {
        let _ = writeln!(
            o,
            "  {:<24} {:<8} {:>10} total {:>10} used {:>10} free{}",
            v.mount,
            v.file_system,
            bytes(v.total),
            bytes(v.used),
            bytes(v.available),
            if v.read_only { " read-only" } else { "" }
        );
    }
    let _ = writeln!(o, "\nPhysical disks");
    match &inv.devices {
        Avail::Unavailable { reason, .. } => {
            let _ = writeln!(o, "  unavailable ({reason})");
        }
        Avail::Available { value } => {
            for d in value {
                let _ = writeln!(o, "\n{}", d.name);
                for (k, v) in device_rows(d) {
                    let _ = writeln!(o, "  {k:<32} {v}");
                }
                let _ = writeln!(o, "  Partitions");
                if d.partitions.is_empty() {
                    let _ = writeln!(o, "    none");
                }
                for p in &d.partitions {
                    let _ = writeln!(
                        o,
                        "    {:<14} #{:<3} offset {:>14}  size {:>10}  type {}  fs {}  mount {}",
                        p.name,
                        av(&p.number),
                        p.start,
                        bytes(p.size),
                        av(&p.kind),
                        av(&p.file_system),
                        av(&p.mount)
                    );
                }
                match &d.health.smart {
                    Avail::Available { value } => {
                        let _ = writeln!(
                            o,
                            "  SMART attributes (id, name, current, worst, threshold, raw)"
                        );
                        for a in value {
                            let _ = writeln!(
                                o,
                                "    {:>3} {:<34} {:>3} {:>3} {:>9} {}",
                                a.id,
                                a.name,
                                a.current,
                                a.worst,
                                a.threshold
                                    .value()
                                    .map(|t| t.to_string())
                                    .unwrap_or_else(|| "–".into()),
                                a.raw
                            );
                        }
                    }
                    Avail::Unavailable { reason, .. } => {
                        let _ = writeln!(o, "  SMART attributes: unavailable ({reason})");
                    }
                }
            }
        }
    }
    o
}

fn html(inv: &Inventory) -> String {
    let mut o = String::new();
    let _ = write!(
        o,
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>OpenDisk report</title>\n<style>body{{font:13px system-ui,sans-serif;margin:24px;color:#1b1f23}}h1{{font-size:18px}}h2{{font-size:15px;margin-top:24px}}table{{border-collapse:collapse;margin:6px 0 12px}}td,th{{border:1px solid #d3d7db;padding:3px 8px;text-align:left;vertical-align:top}}th{{background:#f5f6f7}}.u{{color:#8a5a00}}</style></head><body>\n<h1>OpenDisk report</h1>\n<p>Generated: {}<br>Source: {} ({})<br>OpenDisk reads values only; it does not change disks. Unavailable values are listed with the reason.</p>\n",
        esc(&utc(inv.collected)),
        esc(&inv.source),
        esc(&inv.platform)
    );
    let cell = |s: String| {
        if s.starts_with("unavailable") {
            format!("<td class=\"u\">{}</td>", esc(&s))
        } else {
            format!("<td>{}</td>", esc(&s))
        }
    };
    let _ = write!(
        o,
        "<h2>Volumes</h2><table><tr><th>Mount</th><th>File system</th><th>Total</th><th>Used</th><th>Free</th></tr>"
    );
    for v in &inv.volumes {
        let _ = write!(
            o,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&v.mount),
            esc(&v.file_system),
            bytes(v.total),
            bytes(v.used),
            bytes(v.available)
        );
    }
    let _ = write!(o, "</table>");
    match &inv.devices {
        Avail::Unavailable { reason, .. } => {
            let _ = write!(
                o,
                "<h2>Physical disks</h2><p class=\"u\">unavailable ({})</p>",
                esc(reason)
            );
        }
        Avail::Available { value } => {
            for d in value {
                let _ = write!(o, "<h2>{}</h2><table>", esc(&d.name));
                for (k, v) in device_rows(d) {
                    let _ = write!(o, "<tr><th>{}</th>{}</tr>", esc(k), cell(v));
                }
                let _ = write!(o, "</table><table><tr><th>Partition</th><th>#</th><th>Offset</th><th>Size</th><th>Type</th><th>File system</th><th>Mount</th></tr>");
                for p in &d.partitions {
                    let _ = write!(
                        o,
                        "<tr><td>{}</td>{}<td>{}</td><td>{}</td>{}{}{}</tr>",
                        esc(&p.name),
                        cell(av(&p.number)),
                        p.start,
                        bytes(p.size),
                        cell(av(&p.kind)),
                        cell(av(&p.file_system)),
                        cell(av(&p.mount))
                    );
                }
                let _ = write!(o, "</table>");
                match &d.health.smart {
                    Avail::Available { value } => {
                        let _ = write!(o, "<table><tr><th>ID</th><th>Attribute</th><th>Current</th><th>Worst</th><th>Threshold</th><th>Raw</th></tr>");
                        for a in value {
                            let _ = write!(
                                o,
                                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td>{}<td>{}</td></tr>",
                                a.id,
                                esc(&a.name),
                                a.current,
                                a.worst,
                                cell(av(&a.threshold)),
                                a.raw
                            );
                        }
                        let _ = write!(o, "</table>");
                    }
                    Avail::Unavailable { reason, .. } => {
                        let _ = write!(
                            o,
                            "<p class=\"u\">SMART attributes: unavailable ({})</p>",
                            esc(reason)
                        );
                    }
                }
            }
        }
    }
    o.push_str("</body></html>\n");
    o
}

pub fn render(inv: &Inventory, f: Format) -> String {
    match f {
        Format::Json => serde_json::to_string_pretty(inv).unwrap_or_default() + "\n",
        Format::Text => text(inv),
        Format::Html => html(inv),
    }
}
