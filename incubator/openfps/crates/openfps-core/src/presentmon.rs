use crate::capture::{split_csv, Capture};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub version: &'static str,
    pub ft_column: String,
    app: usize,
    pid: Option<usize>,
    ft: usize,
    dropped: Option<usize>,
    displayed: Option<usize>,
    width: usize,
}

const FT_COLUMNS: [&str; 3] = ["msbetweenpresents", "msbetweenappstart", "frametime"];

impl Header {
    pub fn parse(line: &str) -> Option<Header> {
        let raw = split_csv(line.trim_start_matches('\u{feff}'));
        let cols: Vec<String> = raw.iter().map(|c| c.to_ascii_lowercase()).collect();
        let find = |n: &str| cols.iter().position(|c| c == n);
        let app = find("application")?;
        let (ft, name) = FT_COLUMNS
            .iter()
            .find_map(|n| find(n).map(|i| (i, raw[i].clone())))?;
        let v2 = find("presentruntime").is_some()
            || find("cpustarttime").is_some()
            || find("mscpubusy").is_some();
        Some(Header {
            version: if v2 { "2.x" } else { "1.x" },
            ft_column: name,
            app,
            pid: find("processid"),
            ft,
            dropped: find("dropped"),
            displayed: find("displayedtime"),
            width: cols.len(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub app: String,
    pub pid: u32,
    pub ft: Option<f32>,
    pub dropped: bool,
}

pub fn parse_row(h: &Header, line: &str) -> Option<Row> {
    let c = split_csv(line);
    if c.len() < h.width.min(h.ft + 1) || c.len() <= h.ft || c.len() <= h.app {
        return None;
    }
    let app = c[h.app].clone();
    if app.is_empty() {
        return None;
    }
    let ft = c[h.ft]
        .parse::<f32>()
        .ok()
        .filter(|x| x.is_finite() && *x > 0.0);
    if ft.is_none() && !c[h.ft].eq_ignore_ascii_case("na") && c[h.ft].parse::<f32>().is_err() {
        return None;
    }
    let dropped = h.dropped.and_then(|i| c.get(i)).is_some_and(|v| v == "1")
        || h.displayed
            .and_then(|i| c.get(i))
            .is_some_and(|v| v.eq_ignore_ascii_case("na"));
    Some(Row {
        app,
        pid: h
            .pid
            .and_then(|i| c.get(i))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        ft,
        dropped,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Process {
    pub app: String,
    pub pid: u32,
    pub frames: usize,
    pub dropped: u64,
    pub skipped: u64,
    #[serde(skip)]
    pub frametimes: Vec<f32>,
}

impl Process {
    pub fn key(&self) -> String {
        format!("{}:{}", self.app, self.pid)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub version: String,
    pub ft_column: String,
    pub processes: Vec<Process>,
    pub bad_rows: u64,
}

pub fn parse(text: &str) -> Result<File> {
    let mut lines = text.lines();
    let h = lines
        .by_ref()
        .find(|l| !l.trim().is_empty())
        .and_then(Header::parse)
        .ok_or_else(|| {
            Error::new(
                "format",
                "not a PresentMon CSV: the header needs Application and MsBetweenPresents (or MsBetweenAppStart)",
            )
        })?;
    let mut procs: Vec<Process> = Vec::new();
    let mut bad = 0u64;
    for l in lines {
        if l.trim().is_empty() {
            continue;
        }
        let Some(r) = parse_row(&h, l) else {
            bad += 1;
            continue;
        };
        let i = match procs.iter().position(|p| p.app == r.app && p.pid == r.pid) {
            Some(i) => i,
            None => {
                procs.push(Process {
                    app: r.app.clone(),
                    pid: r.pid,
                    frames: 0,
                    dropped: 0,
                    skipped: 0,
                    frametimes: Vec::new(),
                });
                procs.len() - 1
            }
        };
        let p = &mut procs[i];
        match r.ft {
            Some(ft) => {
                p.frametimes.push(ft);
                p.frames += 1;
                if r.dropped {
                    p.dropped += 1;
                }
            }
            None => p.skipped += 1,
        }
    }
    procs.retain(|p| p.frames > 0);
    if procs.is_empty() {
        return Err(Error::new("empty", "the PresentMon CSV contains no frames"));
    }
    procs.sort_by(|a, b| b.frames.cmp(&a.frames).then(a.app.cmp(&b.app)));
    Ok(File {
        version: h.version.into(),
        ft_column: h.ft_column,
        processes: procs,
        bad_rows: bad,
    })
}

pub fn to_capture(f: &File, pick: Option<&str>, detail: &str) -> Result<Capture> {
    let p = match pick.filter(|s| !s.is_empty()) {
        None => &f.processes[0],
        Some(k) => f
            .processes
            .iter()
            .find(|p| p.key() == k)
            .or_else(|| f.processes.iter().find(|p| p.app.eq_ignore_ascii_case(k)))
            .ok_or_else(|| Error::not_found("process", k))?,
    };
    let mut warnings = Vec::new();
    if f.bad_rows > 0 {
        warnings.push(format!("bad_rows:{}", f.bad_rows));
    }
    if f.processes.len() > 1 {
        warnings.push(format!("other_processes:{}", f.processes.len() - 1));
    }
    Ok(Capture {
        source: "presentmon_csv".into(),
        source_detail: format!("{detail} (PresentMon {}, {})", f.version, f.ft_column),
        app: p.app.clone(),
        frametimes: p.frametimes.clone(),
        dropped: p.dropped,
        telemetry_source: String::new(),
        warnings,
        ..Capture::default()
    })
}

pub const IGNORED: [&str; 6] = [
    "dwm.exe",
    "explorer.exe",
    "openfps-app.exe",
    "msedgewebview2.exe",
    "presentmon.exe",
    "<error>",
];

#[derive(Debug, Default)]
pub struct Stream {
    header: Option<Header>,
    filter: Option<String>,
    pub bad_rows: u64,
    pub app: Option<String>,
}

impl Stream {
    pub fn new(filter: Option<String>) -> Stream {
        Stream {
            filter: filter
                .map(|f| f.trim().to_ascii_lowercase())
                .filter(|f| !f.is_empty()),
            ..Stream::default()
        }
    }

    pub fn has_header(&self) -> bool {
        self.header.is_some()
    }

    pub fn push_line(&mut self, line: &str) -> Option<(f32, bool)> {
        if line.trim().is_empty() {
            return None;
        }
        let Some(h) = &self.header else {
            self.header = Header::parse(line);
            if self.header.is_none() {
                self.bad_rows += 1;
            }
            return None;
        };
        let Some(r) = parse_row(h, line) else {
            if Header::parse(line).is_none() {
                self.bad_rows += 1;
            }
            return None;
        };
        if let Some(f) = &self.filter {
            if r.app.to_ascii_lowercase() != *f {
                return None;
            }
        }
        if self.app.is_none() {
            if self.filter.is_none() && IGNORED.iter().any(|x| r.app.eq_ignore_ascii_case(x)) {
                return None;
            }
            self.app = Some(r.app.clone());
        } else if self.filter.is_none() && self.app.as_deref() != Some(r.app.as_str()) {
            return None;
        }
        r.ft.map(|ft| (ft, r.dropped))
    }
}
