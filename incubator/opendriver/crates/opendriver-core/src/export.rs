use crate::model::{Device, Flag, Inventory, Status};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn civil(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        (rem % 3600 / 60) as u32,
        (rem % 60) as u32,
    )
}

pub fn stamp(secs: i64) -> String {
    let (y, m, d, h, mi, s) = civil(secs);
    format!("{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}")
}

pub fn csv_cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([',', '"', '\n', '\r', ';']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn flag(f: Flag) -> &'static str {
    match f {
        Flag::Problem => "problem",
        Flag::Unsigned => "unsigned",
        Flag::NoDriver => "no_driver",
        Flag::NotPresent => "not_present",
        Flag::Tainted => "tainted",
    }
}

pub(crate) fn status(s: Option<Status>) -> &'static str {
    match s {
        Some(Status::Ok) => "ok",
        Some(Status::Problem) => "problem",
        Some(Status::NoDriver) => "no_driver",
        Some(Status::NotPresent) => "not_present",
        Some(Status::Unknown) | None => "unknown",
    }
}

pub const CSV_HEADER: &[&str] = &[
    "name",
    "class",
    "bus",
    "status",
    "problem_code",
    "problem_meaning",
    "flags",
    "manufacturer",
    "driver",
    "provider",
    "version",
    "date",
    "inf",
    "signer",
    "signed",
    "module",
    "builtin",
    "taint",
    "modalias",
    "hardware_ids",
    "id",
];

fn row(d: &Device) -> Vec<String> {
    let o = |x: &Option<String>| x.clone().unwrap_or_default();
    let b = |x: Option<bool>| {
        x.map(|v| if v { "yes" } else { "no" }.to_string())
            .unwrap_or_default()
    };
    vec![
        d.name.clone(),
        o(&d.class),
        o(&d.bus),
        status(d.status).into(),
        d.problem
            .as_ref()
            .map(|p| p.code.to_string())
            .unwrap_or_default(),
        d.problem
            .as_ref()
            .map(|p| p.meaning.clone())
            .unwrap_or_default(),
        d.flags
            .iter()
            .map(|f| flag(*f))
            .collect::<Vec<_>>()
            .join(" "),
        o(&d.manufacturer),
        o(&d.driver),
        o(&d.provider),
        o(&d.version),
        o(&d.date),
        o(&d.inf),
        o(&d.signer),
        b(d.signed),
        o(&d.module),
        b(d.builtin),
        o(&d.taint),
        o(&d.modalias),
        d.hardware_ids.join(" | "),
        d.id.clone(),
    ]
}

pub fn csv(inv: &Inventory) -> String {
    let mut out = String::from("\u{feff}");
    out.push_str(&CSV_HEADER.join(","));
    out.push_str("\r\n");
    for d in &inv.devices {
        out.push_str(&csv_line(&row(d)));
    }
    out
}

pub(crate) fn csv_line(cells: &[String]) -> String {
    let mut line = cells
        .iter()
        .map(|c| csv_cell(c))
        .collect::<Vec<_>>()
        .join(",");
    line.push_str("\r\n");
    line
}

pub fn render(inv: &Inventory, format: &str) -> Result<String, String> {
    match format {
        "json" => serde_json::to_string_pretty(inv).map_err(|e| e.to_string()),
        "csv" => Ok(csv(inv)),
        f => Err(format!("unknown export format: {f}")),
    }
}

pub fn default_path(data: &Path, format: &str, at: i64) -> PathBuf {
    data.join("exports")
        .join(format!("opendriver-{}.{format}", stamp(at)))
}

pub fn changes_path(data: &Path, at: i64) -> PathBuf {
    data.join("exports")
        .join(format!("opendriver-changes-{}.csv", stamp(at)))
}

pub fn write_new(path: &Path, content: &str, overwrite: bool) -> Result<u64, String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("no folder in {}", path.display()))?;
    if !parent.is_dir() {
        return Err(format!("folder does not exist: {}", parent.display()));
    }
    if path.is_dir() {
        return Err(format!("is a folder: {}", path.display()));
    }
    if path.exists() && !overwrite {
        return Err(format!("file exists already: {}", path.display()));
    }
    let name = path
        .file_name()
        .ok_or_else(|| format!("no file name in {}", path.display()))?
        .to_string_lossy()
        .into_owned();
    let tmp = parent.join(format!(".{name}.{}.tmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", path.display()));
    }
    Ok(content.len() as u64)
}
