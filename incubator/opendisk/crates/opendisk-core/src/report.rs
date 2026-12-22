use crate::assess::{subject_label, Assessment, Level, Unread};
use crate::{Avail, Device, Health, Inventory};
use std::fmt::{Display, Write};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Json,
    Text,
    Html,
    Csv,
}

impl Format {
    pub fn parse(s: &str) -> Result<Format, String> {
        match s.to_ascii_lowercase().as_str() {
            "json" => Ok(Format::Json),
            "text" | "txt" => Ok(Format::Text),
            "html" | "htm" => Ok(Format::Html),
            "csv" => Ok(Format::Csv),
            other => Err(format!(
                "unknown report format {other} (json, csv, text or html)"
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
            Some("csv") => Format::Csv,
            _ => Format::Text,
        }
    }
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Format::Json => &["json"],
            Format::Text => &["txt"],
            Format::Html => &["html", "htm"],
            Format::Csv => &["csv"],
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

pub fn origin_label(id: &str) -> &str {
    match id {
        "sysfs" => "Linux sysfs",
        "nvme_class" => "Linux /sys/class/nvme",
        "hwmon" => "Linux hwmon sensor",
        "udev" => "udev database",
        "smartctl" => "smartctl (smartmontools)",
        "nvme_log" => "NVMe SMART/Health log",
        "ata_smart" => "ATA SMART data pages",
        "ioctl_storage" => "Windows storage property query",
        "ioctl_temperature" => "Windows temperature property query",
        "ioctl_layout" => "Windows partition layout query",
        "wmi_physical_disk" => "WMI MSFT_PhysicalDisk",
        "wmi_reliability" => "WMI MSFT_StorageReliabilityCounter",
        other => other,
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
        ("Kernel device state", av(&d.state)),
    ]
}

pub struct Item {
    pub section: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub shown: String,
    pub value: Option<String>,
    pub unit: &'static str,
    pub reason: Option<(String, String)>,
    pub origin: Option<String>,
}

type Meta = (&'static str, &'static str, &'static str);

fn item<T>(
    h: &Health,
    (section, key, label): Meta,
    a: &Avail<T>,
    unit: &'static str,
    raw: impl Fn(&T) -> String,
    show: impl Fn(&T) -> String,
) -> Item {
    let okey = if section == "nvme" { "nvme" } else { key };
    match a {
        Avail::Available { value } => Item {
            section,
            key,
            label,
            shown: show(value),
            value: Some(raw(value)),
            unit,
            reason: None,
            origin: h.origins.get(okey).cloned(),
        },
        Avail::Unavailable { reason, code } => Item {
            section,
            key,
            label,
            shown: format!("unavailable ({reason})"),
            value: None,
            unit,
            reason: Some((code.clone().unwrap_or_default(), reason.clone())),
            origin: None,
        },
    }
}

pub fn critical_warning_text(v: u8) -> String {
    const BITS: [&str; 6] = [
        "available spare below threshold",
        "temperature outside limits",
        "reliability degraded",
        "media in read-only mode",
        "volatile memory backup failed",
        "persistent memory region read-only",
    ];
    let set: Vec<&str> = BITS
        .iter()
        .enumerate()
        .filter(|(i, _)| (v >> i) & 1 == 1)
        .map(|(_, s)| *s)
        .collect();
    if set.is_empty() {
        format!("0x{v:02X} (none)")
    } else {
        format!("0x{v:02X} ({})", set.join(", "))
    }
}

pub fn health_items(h: &Health) -> Vec<Item> {
    let n = &h.nvme;
    let e = &h.errors;
    let s = |v: &u64| v.to_string();
    let c1 = |v: &f64| format!("{v:.1} °C");
    let c0 = |v: &f64| format!("{v:.0} °C");
    let f = |v: &f64| v.to_string();
    let p = |v: &u8| format!("{v} %");
    let p8 = |v: &u8| v.to_string();
    let b = |v: &u64| bytes(*v);
    let mins = |v: &u64| format!("{v} min");
    vec![
        item(
            h,
            ("health", "reported_status", "Reported status"),
            &h.reported_status,
            "",
            |r| r.status.clone(),
            |r| match &r.detail {
                Some(d) => format!("{} ({d})", r.status),
                None => r.status.clone(),
            },
        ),
        item(
            h,
            ("health", "temperature_c", "Temperature"),
            &h.temperature_c,
            "°C",
            f,
            c1,
        ),
        item(
            h,
            ("health", "warning_temperature_c", "Warning temperature"),
            &h.warning_temperature_c,
            "°C",
            f,
            c0,
        ),
        item(
            h,
            ("health", "critical_temperature_c", "Critical temperature"),
            &h.critical_temperature_c,
            "°C",
            f,
            c0,
        ),
        item(
            h,
            (
                "health",
                "max_temperature_c",
                "Highest reported temperature",
            ),
            &h.max_temperature_c,
            "°C",
            f,
            c0,
        ),
        item(
            h,
            ("health", "power_on_hours", "Power-on hours"),
            &h.power_on_hours,
            "h",
            s,
            s,
        ),
        item(
            h,
            ("health", "power_cycles", "Power cycles"),
            &h.power_cycles,
            "",
            s,
            s,
        ),
        item(
            h,
            ("health", "wear_percent", "Wear (percentage used)"),
            &h.wear_percent,
            "%",
            p8,
            p,
        ),
        item(
            h,
            ("nvme", "critical_warning", "NVMe critical warning"),
            &n.critical_warning,
            "",
            |v| v.to_string(),
            |v| critical_warning_text(*v),
        ),
        item(
            h,
            ("nvme", "available_spare", "NVMe available spare"),
            &n.available_spare,
            "%",
            p8,
            p,
        ),
        item(
            h,
            (
                "nvme",
                "available_spare_threshold",
                "NVMe available spare threshold",
            ),
            &n.available_spare_threshold,
            "%",
            p8,
            p,
        ),
        item(
            h,
            ("nvme", "percentage_used", "NVMe percentage used"),
            &n.percentage_used,
            "%",
            p8,
            p,
        ),
        item(
            h,
            ("nvme", "media_errors", "NVMe media errors"),
            &n.media_errors,
            "",
            s,
            s,
        ),
        item(
            h,
            ("nvme", "data_read_bytes", "NVMe data read"),
            &n.data_read_bytes,
            "bytes",
            s,
            b,
        ),
        item(
            h,
            ("nvme", "data_written_bytes", "NVMe data written"),
            &n.data_written_bytes,
            "bytes",
            s,
            b,
        ),
        item(
            h,
            ("nvme", "unsafe_shutdowns", "NVMe unsafe shutdowns"),
            &n.unsafe_shutdowns,
            "",
            s,
            s,
        ),
        item(
            h,
            ("nvme", "error_log_entries", "NVMe error log entries"),
            &n.error_log_entries,
            "",
            s,
            s,
        ),
        item(
            h,
            (
                "nvme",
                "warning_temp_minutes",
                "NVMe time above warning temperature",
            ),
            &n.warning_temp_minutes,
            "min",
            s,
            mins,
        ),
        item(
            h,
            (
                "nvme",
                "critical_temp_minutes",
                "NVMe time above critical temperature",
            ),
            &n.critical_temp_minutes,
            "min",
            s,
            mins,
        ),
        item(
            h,
            ("errors", "errors.read_total", "Read errors total"),
            &e.read_total,
            "",
            s,
            s,
        ),
        item(
            h,
            ("errors", "errors.read_corrected", "Read errors corrected"),
            &e.read_corrected,
            "",
            s,
            s,
        ),
        item(
            h,
            (
                "errors",
                "errors.read_uncorrected",
                "Read errors uncorrected",
            ),
            &e.read_uncorrected,
            "",
            s,
            s,
        ),
        item(
            h,
            ("errors", "errors.write_total", "Write errors total"),
            &e.write_total,
            "",
            s,
            s,
        ),
        item(
            h,
            ("errors", "errors.write_corrected", "Write errors corrected"),
            &e.write_corrected,
            "",
            s,
            s,
        ),
        item(
            h,
            (
                "errors",
                "errors.write_uncorrected",
                "Write errors uncorrected",
            ),
            &e.write_uncorrected,
            "",
            s,
            s,
        ),
        item(
            h,
            (
                "errors",
                "errors.logged_errors",
                "Errors in the drive's error log",
            ),
            &e.logged_errors,
            "",
            s,
            s,
        ),
        item(
            h,
            (
                "errors",
                "errors.kernel_io_errors",
                "I/O errors counted by the kernel since boot",
            ),
            &e.kernel_io_errors,
            "",
            s,
            s,
        ),
    ]
}

fn needed(a: &Assessment) -> Option<&Unread> {
    a.unread.iter().find(|u| u.needed)
}

fn reasons(a: &Assessment) -> Vec<String> {
    let mut out: Vec<String> = a.findings.iter().map(|f| f.text.clone()).collect();
    if a.level == Level::NotAssessable {
        out.extend(
            needed(a).map(|u| format!("{} unavailable: {}.", subject_label(&u.subject), u.reason)),
        );
    }
    out
}

fn actions(a: &Assessment) -> String {
    let all: Vec<&str> = a.actions.iter().map(|x| x.text()).collect();
    all.join(" ")
}

fn not_checked(a: &Assessment) -> String {
    let all: Vec<String> = a
        .unread
        .iter()
        .map(|u| format!("{} ({})", subject_label(&u.subject), u.reason))
        .collect();
    all.join("; ")
}

pub fn assessment_line(a: &Assessment) -> String {
    let mut parts = vec![format!("{}: {}", a.level.label(), a.level.summary())];
    parts.extend(reasons(a));
    parts.push(actions(a));
    parts.retain(|p| !p.is_empty());
    parts.join(" ")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn origin_of(i: &Item) -> String {
    i.origin
        .as_deref()
        .map(|o| origin_label(o).to_string())
        .unwrap_or_default()
}

fn text(inv: &Inventory) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "OpenDisk report");
    let _ = writeln!(o, "Generated: {}", utc(inv.collected));
    let _ = writeln!(o, "Source: {} ({})", inv.source, inv.platform);
    let _ = writeln!(
        o,
        "OpenDisk reads values only; it does not change disks. Values are shown as the device or operating system reports them; there is no computed health score. Unavailable values are listed with the reason.\n"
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
                if let Some(a) = &d.assessment {
                    let _ = writeln!(
                        o,
                        "  Assessment: {}. {}",
                        a.level.label(),
                        a.level.summary()
                    );
                    for r in reasons(a) {
                        let _ = writeln!(o, "    - {r}");
                    }
                    if !a.actions.is_empty() {
                        let _ = writeln!(o, "    What to do: {}", actions(a));
                    }
                    if !a.unread.is_empty() {
                        let _ = writeln!(o, "    Not checked: {}", not_checked(a));
                    }
                }
                for (k, v) in device_rows(d) {
                    let _ = writeln!(o, "  {k:<32} {v}");
                }
                let _ = writeln!(o, "  {:<44} {:<36} Reading", "Health value", "Read from");
                for i in health_items(&d.health) {
                    let _ = writeln!(o, "  {:<44} {:<36} {}", i.label, origin_of(&i), i.shown);
                }
                if !d.health.sensors.is_empty() {
                    let _ = writeln!(o, "  Temperature sensors");
                    for s in &d.health.sensors {
                        let _ = writeln!(
                            o,
                            "    {:<30} {:>6.1} °C  [{}] {}",
                            s.label,
                            s.current_c,
                            origin_label(&s.origin),
                            s.location
                        );
                    }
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
                let _ = writeln!(o, "  Sources read");
                for s in &d.sources {
                    let _ = writeln!(
                        o,
                        "    {:<34} {}  ({})",
                        origin_label(&s.id),
                        av(&s.result),
                        s.location
                    );
                }
            }
        }
    }
    o
}

const CSS: &str = "body{font:13px system-ui,sans-serif;margin:24px;color:#1b1f23}h1{font-size:18px;margin:0 0 4px}h2{font-size:15px;margin:28px 0 6px;border-bottom:1px solid #d3d7db;padding-bottom:3px}h3{font-size:13px;margin:14px 0 4px}table{border-collapse:collapse;margin:4px 0 10px;width:100%}td,th{border:1px solid #d3d7db;padding:2px 6px;text-align:left;vertical-align:top}th{background:#f5f6f7;font-weight:600}td.n{text-align:right;font-variant-numeric:tabular-nums}.u{color:#8a5a00}.o{color:#57606a}.meta{color:#57606a;margin:0 0 12px}.fixture{border:1px solid #c69026;background:#fff8e5;padding:6px 8px;margin:8px 0}.kv th{width:32%}.level{border-left:4px solid #57606a;padding:3px 8px;margin:4px 0}.level.good{border-color:#1c7a3b}.level.watch{border-color:#8a5a00}.level.act{border-color:#b3261e}ul{margin:4px 0;padding-left:20px}@page{size:A4;margin:14mm}@media print{body{margin:0;font-size:9pt}h2{break-before:page}section.first h2{break-before:auto}tr,h3{break-inside:avoid;break-after:avoid}thead{display:table-header-group}*{-webkit-print-color-adjust:exact;print-color-adjust:exact}}";

fn summary_cell(a: String) -> String {
    if a.starts_with("unavailable") {
        "<td class=\"u\">unavailable</td>".into()
    } else {
        format!("<td>{}</td>", esc(&a))
    }
}

fn html(inv: &Inventory) -> String {
    let mut o = String::new();
    let _ = write!(
        o,
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>OpenDisk report</title>\n<style>{CSS}</style></head><body>\n<h1>OpenDisk report</h1>\n<p class=\"meta\">Drive health and inventory · Generated {} · Source: {} ({})</p>\n<p>OpenDisk reads values only; it does not change disks. Every value is shown as the device or operating system reports it, with where it was read from. There is no computed health score. Unavailable values are listed with the reason.</p>\n",
        esc(&utc(inv.collected)),
        esc(&inv.source),
        esc(&inv.platform)
    );
    if inv.fixture {
        let _ = writeln!(
            o,
            "<p class=\"fixture\">Fixture data: these values come from test files, not from the drives of this computer.</p>"
        );
    }
    let cell = |s: String| {
        if s.starts_with("unavailable") {
            format!("<td class=\"u\">{}</td>", esc(&s))
        } else {
            format!("<td>{}</td>", esc(&s))
        }
    };
    match &inv.devices {
        Avail::Unavailable { reason, .. } => {
            let _ = write!(
                o,
                "<h2>Physical disks</h2><p class=\"u\">unavailable ({})</p>",
                esc(reason)
            );
        }
        Avail::Available { value } => {
            let _ = write!(o, "<section class=\"first\"><h2>Summary</h2><table><thead><tr><th>Drive</th><th>Model</th><th>Serial number</th><th>Capacity</th><th>Assessment</th><th>Reported status</th><th>Temperature</th><th>Power-on hours</th><th>Wear</th><th>Media errors</th></tr></thead><tbody>");
            for d in value {
                let h = &d.health;
                let _ = write!(
                    o,
                    "<tr><td>{}</td>{}{}<td>{}</td><td>{}</td>{}{}{}{}{}</tr>",
                    esc(&d.name),
                    summary_cell(av(&d.model)),
                    summary_cell(av(&d.serial)),
                    bytes(d.size),
                    d.assessment.as_ref().map_or("", |a| a.level.label()),
                    summary_cell(av_with(&h.reported_status, |r| r.status.clone())),
                    summary_cell(av_with(&h.temperature_c, |t| format!("{t:.1} °C"))),
                    summary_cell(av(&h.power_on_hours)),
                    summary_cell(av_with(&h.wear_percent, |p| format!("{p} %"))),
                    summary_cell(av(&h.nvme.media_errors)),
                );
            }
            let _ = writeln!(o, "</tbody></table></section>");
            for d in value {
                let _ = write!(o, "<section><h2>{}</h2>", esc(&d.name));
                if let Some(a) = &d.assessment {
                    let _ = write!(
                        o,
                        "<h3>Assessment</h3><p class=\"level {}\"><b>{}</b> {}</p>",
                        a.level.id(),
                        a.level.label(),
                        a.level.summary()
                    );
                    let list = reasons(a);
                    if !list.is_empty() {
                        let _ = write!(o, "<ul>");
                        for r in &list {
                            let _ = write!(o, "<li>{}</li>", esc(r));
                        }
                        let _ = write!(o, "</ul>");
                    }
                    if !a.actions.is_empty() {
                        let _ = write!(o, "<p><b>What to do:</b> {}</p>", esc(&actions(a)));
                    }
                    if !a.unread.is_empty() {
                        let _ = write!(
                            o,
                            "<p class=\"o\">Not checked: {}</p>",
                            esc(&not_checked(a))
                        );
                    }
                }
                let _ = write!(o, "<h3>Device</h3><table class=\"kv\">");
                for (k, v) in device_rows(d) {
                    let _ = write!(o, "<tr><th>{}</th>{}</tr>", esc(k), cell(v));
                }
                let _ = write!(o, "</table><h3>Health values</h3><table class=\"kv\"><thead><tr><th>Value</th><th>Reading</th><th>Read from</th></tr></thead><tbody>");
                for i in health_items(&d.health) {
                    let _ = write!(
                        o,
                        "<tr><th>{}</th>{}<td class=\"o\">{}</td></tr>",
                        esc(i.label),
                        cell(i.shown.clone()),
                        esc(&origin_of(&i))
                    );
                }
                let _ = write!(o, "</tbody></table>");
                if !d.health.sensors.is_empty() {
                    let _ = write!(o, "<h3>Temperature sensors</h3><table><thead><tr><th>Sensor</th><th>Current</th><th>Read from</th><th>Location</th></tr></thead><tbody>");
                    for s in &d.health.sensors {
                        let _ = write!(
                            o,
                            "<tr><td>{}</td><td class=\"n\">{:.1} °C</td><td class=\"o\">{}</td><td class=\"o\">{}</td></tr>",
                            esc(&s.label),
                            s.current_c,
                            esc(origin_label(&s.origin)),
                            esc(&s.location)
                        );
                    }
                    let _ = write!(o, "</tbody></table>");
                }
                match &d.health.smart {
                    Avail::Available { value } => {
                        let _ = write!(o, "<h3>SMART attributes</h3><table><thead><tr><th>ID</th><th>Attribute</th><th>Current</th><th>Worst</th><th>Threshold</th><th>Raw</th></tr></thead><tbody>");
                        for a in value {
                            let _ = write!(
                                o,
                                "<tr><td class=\"n\">{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td>{}<td class=\"n\">{}</td></tr>",
                                a.id,
                                esc(&a.name),
                                a.current,
                                a.worst,
                                cell(av(&a.threshold)),
                                a.raw
                            );
                        }
                        let _ = write!(o, "</tbody></table>");
                    }
                    Avail::Unavailable { reason, .. } => {
                        let _ = write!(
                            o,
                            "<h3>SMART attributes</h3><p class=\"u\">unavailable ({})</p>",
                            esc(reason)
                        );
                    }
                }
                let _ = write!(o, "<h3>Partitions</h3><table><thead><tr><th>Partition</th><th>#</th><th>Offset</th><th>Size</th><th>Type</th><th>File system</th><th>Mount</th></tr></thead><tbody>");
                for p in &d.partitions {
                    let _ = write!(
                        o,
                        "<tr><td>{}</td>{}<td class=\"n\">{}</td><td class=\"n\">{}</td>{}{}{}</tr>",
                        esc(&p.name),
                        cell(av(&p.number)),
                        p.start,
                        bytes(p.size),
                        cell(av(&p.kind)),
                        cell(av(&p.file_system)),
                        cell(av(&p.mount))
                    );
                }
                if d.partitions.is_empty() {
                    let _ = write!(o, "<tr><td colspan=\"7\">none</td></tr>");
                }
                let _ = write!(o, "</tbody></table><h3>Sources read</h3><table><thead><tr><th>Source</th><th>Location</th><th>Result</th></tr></thead><tbody>");
                for s in &d.sources {
                    let _ = write!(
                        o,
                        "<tr><td>{}</td><td class=\"o\">{}</td>{}</tr>",
                        esc(origin_label(&s.id)),
                        esc(&s.location),
                        cell(av(&s.result))
                    );
                }
                let _ = writeln!(o, "</tbody></table></section>");
            }
        }
    }
    let _ = write!(
        o,
        "<section><h2>Volumes</h2><table><thead><tr><th>Mount</th><th>Device</th><th>File system</th><th>Total</th><th>Used</th><th>Free</th></tr></thead><tbody>"
    );
    for v in &inv.volumes {
        let _ = write!(
            o,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
            esc(&v.mount),
            esc(&v.name),
            esc(&v.file_system),
            bytes(v.total),
            bytes(v.used),
            bytes(v.available)
        );
    }
    if inv.volumes.is_empty() {
        let _ = write!(o, "<tr><td colspan=\"6\">none listed</td></tr>");
    }
    o.push_str("</tbody></table></section></body></html>\n");
    o
}

pub const CSV_HEADER: &[&str] = &[
    "source",
    "collected_utc",
    "device",
    "model",
    "serial",
    "section",
    "item",
    "value",
    "unit",
    "state",
    "reason_code",
    "reason",
    "origin",
    "current",
    "worst",
    "threshold",
];

fn numeric(s: &str) -> bool {
    !s.is_empty() && s.parse::<f64>().is_ok()
}

pub fn csv_field(s: &str) -> String {
    let guarded = if !numeric(s) && s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if guarded.contains([',', '"', '\n', '\r']) || guarded != guarded.trim() {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

struct Csv<'a> {
    out: String,
    inv: &'a Inventory,
}

impl Csv<'_> {
    fn row(&mut self, d: Option<&Device>, cells: [&str; 11]) {
        let when = utc(self.inv.collected);
        let mut all: Vec<String> = vec![self.inv.source.clone(), when];
        match d {
            Some(d) => {
                all.push(d.name.clone());
                all.push(d.model.value().cloned().unwrap_or_default());
                all.push(d.serial.value().cloned().unwrap_or_default());
            }
            None => all.extend([String::new(), String::new(), String::new()]),
        }
        all.extend(cells.iter().map(|s| s.to_string()));
        let line: Vec<String> = all.iter().map(|c| csv_field(c)).collect();
        self.out.push_str(&line.join(","));
        self.out.push_str("\r\n");
    }
    fn assessment(&mut self, d: &Device, a: &Assessment) {
        let mut put = |item: &str, value: &str, code: &str, reason: &str| {
            let state = if value.is_empty() {
                "unavailable"
            } else {
                "available"
            };
            self.row(
                Some(d),
                [
                    "assessment",
                    item,
                    value,
                    "",
                    state,
                    code,
                    reason,
                    "",
                    "",
                    "",
                    "",
                ],
            );
        };
        let (code, reason) = needed(a)
            .filter(|_| a.level == Level::NotAssessable)
            .map_or(("", ""), |u| (u.code.as_str(), u.reason.as_str()));
        put("level", a.level.id(), code, reason);
        for f in &a.findings {
            put(&f.rule, f.level.id(), "", &f.text);
        }
        for x in &a.actions {
            put("action", x.id(), "", x.text());
        }
        for u in &a.unread {
            put(&u.subject, "", &u.code, &u.reason);
        }
    }
    fn avail<T: Display>(
        &mut self,
        d: &Device,
        section: &str,
        item: &str,
        a: &Avail<T>,
        unit: &str,
        origin: &str,
    ) {
        match a {
            Avail::Available { value } => {
                let v = value.to_string();
                self.row(
                    Some(d),
                    [
                        section,
                        item,
                        &v,
                        unit,
                        "available",
                        "",
                        "",
                        origin,
                        "",
                        "",
                        "",
                    ],
                );
            }
            Avail::Unavailable { reason, code } => {
                let c = code.clone().unwrap_or_default();
                self.row(
                    Some(d),
                    [
                        section,
                        item,
                        "",
                        unit,
                        "unavailable",
                        &c,
                        reason,
                        "",
                        "",
                        "",
                        "",
                    ],
                );
            }
        }
    }
}

fn csv(inv: &Inventory) -> String {
    let mut c = Csv {
        out: CSV_HEADER.join(",") + "\r\n",
        inv,
    };
    if let Avail::Unavailable { reason, code } = &inv.devices {
        let code = code.clone().unwrap_or_default();
        c.row(
            None,
            [
                "devices",
                "physical disks",
                "",
                "",
                "unavailable",
                &code,
                reason,
                "",
                "",
                "",
                "",
            ],
        );
    }
    for d in inv.devices.value().map(Vec::as_slice).unwrap_or_default() {
        let size = d.size.to_string();
        if let Some(a) = &d.assessment {
            c.assessment(d, a);
        }
        c.avail(d, "device", "model", &d.model, "", "");
        c.avail(d, "device", "vendor", &d.vendor, "", "");
        c.avail(d, "device", "serial", &d.serial, "", "");
        c.avail(d, "device", "firmware", &d.firmware, "", "");
        c.avail(d, "device", "bus", &d.transport, "", "");
        c.row(
            Some(d),
            [
                "device",
                "capacity",
                &size,
                "bytes",
                "available",
                "",
                "",
                "",
                "",
                "",
                "",
            ],
        );
        c.avail(d, "device", "rotational", &d.rotational, "", "");
        c.row(
            Some(d),
            [
                "device",
                "removable",
                &d.removable.to_string(),
                "",
                "available",
                "",
                "",
                "",
                "",
                "",
                "",
            ],
        );
        c.row(
            Some(d),
            [
                "device",
                "read_only",
                &d.read_only.to_string(),
                "",
                "available",
                "",
                "",
                "",
                "",
                "",
                "",
            ],
        );
        c.avail(d, "device", "sector_size", &d.sector_size, "bytes", "");
        c.avail(d, "device", "partition_table", &d.partition_style, "", "");
        c.avail(d, "device", "state", &d.state, "", "");
        for i in health_items(&d.health) {
            let key = i.key.trim_start_matches("errors.");
            let origin = i.origin.clone().unwrap_or_default();
            match (&i.value, &i.reason) {
                (Some(v), _) => c.row(
                    Some(d),
                    [
                        i.section,
                        key,
                        v,
                        i.unit,
                        "available",
                        "",
                        "",
                        &origin,
                        "",
                        "",
                        "",
                    ],
                ),
                (None, Some((code, reason))) => c.row(
                    Some(d),
                    [
                        i.section,
                        key,
                        "",
                        i.unit,
                        "unavailable",
                        code,
                        reason,
                        "",
                        "",
                        "",
                        "",
                    ],
                ),
                (None, None) => {}
            }
        }
        for s in &d.health.sensors {
            let v = s.current_c.to_string();
            c.row(
                Some(d),
                [
                    "temperature_sensor",
                    &s.label,
                    &v,
                    "°C",
                    "available",
                    "",
                    "",
                    &s.origin,
                    "",
                    "",
                    "",
                ],
            );
        }
        match &d.health.smart {
            Avail::Available { value } => {
                for a in value {
                    let name = format!("{} {}", a.id, a.name);
                    let (raw, cur, worst) = (
                        a.raw.to_string(),
                        a.current.to_string(),
                        a.worst.to_string(),
                    );
                    let thr = a
                        .threshold
                        .value()
                        .map(|t| t.to_string())
                        .unwrap_or_default();
                    let origin = d.health.origins.get("smart").cloned().unwrap_or_default();
                    c.row(
                        Some(d),
                        [
                            "smart",
                            &name,
                            &raw,
                            "raw",
                            "available",
                            "",
                            "",
                            &origin,
                            &cur,
                            &worst,
                            &thr,
                        ],
                    );
                }
            }
            Avail::Unavailable { reason, code } => {
                let code = code.clone().unwrap_or_default();
                c.row(
                    Some(d),
                    [
                        "smart",
                        "attributes",
                        "",
                        "",
                        "unavailable",
                        &code,
                        reason,
                        "",
                        "",
                        "",
                        "",
                    ],
                );
            }
        }
        for p in &d.partitions {
            let (start, size) = (p.start.to_string(), p.size.to_string());
            c.row(
                Some(d),
                [
                    "partition",
                    &format!("{} start", p.name),
                    &start,
                    "bytes",
                    "available",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
            );
            c.row(
                Some(d),
                [
                    "partition",
                    &format!("{} size", p.name),
                    &size,
                    "bytes",
                    "available",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
            );
            c.avail(
                d,
                "partition",
                &format!("{} number", p.name),
                &p.number,
                "",
                "",
            );
            c.avail(d, "partition", &format!("{} type", p.name), &p.kind, "", "");
            c.avail(
                d,
                "partition",
                &format!("{} type id", p.name),
                &p.type_id,
                "",
                "",
            );
            c.avail(
                d,
                "partition",
                &format!("{} name", p.name),
                &p.label,
                "",
                "",
            );
            c.avail(
                d,
                "partition",
                &format!("{} file system", p.name),
                &p.file_system,
                "",
                "",
            );
            c.avail(
                d,
                "partition",
                &format!("{} mount", p.name),
                &p.mount,
                "",
                "",
            );
        }
        for s in &d.sources {
            match &s.result {
                Avail::Available { value } => c.row(
                    Some(d),
                    [
                        "source",
                        &s.id,
                        value,
                        "",
                        "available",
                        "",
                        "",
                        &s.location,
                        "",
                        "",
                        "",
                    ],
                ),
                Avail::Unavailable { reason, code } => {
                    let code = code.clone().unwrap_or_default();
                    c.row(
                        Some(d),
                        [
                            "source",
                            &s.id,
                            "",
                            "",
                            "unavailable",
                            &code,
                            reason,
                            &s.location,
                            "",
                            "",
                            "",
                        ],
                    );
                }
            }
        }
    }
    for v in &inv.volumes {
        for (k, val, unit) in [
            ("file system", v.file_system.clone(), ""),
            ("device", v.name.clone(), ""),
            ("total", v.total.to_string(), "bytes"),
            ("used", v.used.to_string(), "bytes"),
            ("free", v.available.to_string(), "bytes"),
        ] {
            let item = format!("{} {k}", v.mount);
            c.row(
                None,
                [
                    "volume",
                    &item,
                    &val,
                    unit,
                    "available",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
            );
        }
    }
    c.out
}

pub fn render(inv: &Inventory, f: Format) -> String {
    match f {
        Format::Json => serde_json::to_string_pretty(inv).unwrap_or_default() + "\n",
        Format::Text => text(inv),
        Format::Html => html(inv),
        Format::Csv => csv(inv),
    }
}
