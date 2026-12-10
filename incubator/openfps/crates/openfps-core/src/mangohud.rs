use crate::capture::{split_csv, Capture};
use crate::telemetry::{Sample, SystemInfo};
use crate::{Error, Result};
use std::collections::{BTreeMap, HashMap};

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Debug, Clone, Default)]
pub struct Header {
    cols: HashMap<String, usize>,
}

impl Header {
    pub fn parse(line: &str) -> Option<Header> {
        let cols: HashMap<String, usize> = split_csv(line.trim_start_matches('\u{feff}'))
            .into_iter()
            .enumerate()
            .map(|(i, c)| (c.to_ascii_lowercase(), i))
            .collect();
        (cols.contains_key("fps") && cols.contains_key("frametime")).then_some(Header { cols })
    }

    fn get(&self, row: &[String], name: &str) -> Option<f64> {
        let v: f64 = row.get(*self.cols.get(name)?)?.parse().ok()?;
        v.is_finite().then_some(v)
    }

    fn has(&self, name: &str) -> bool {
        self.cols.contains_key(name)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    pub frametime: f32,
    pub elapsed_ms: Option<f64>,
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub vram_gib: Option<f64>,
    pub ram_gib: Option<f64>,
}

pub fn parse_row(h: &Header, line: &str) -> Option<Row> {
    let c = split_csv(line);
    let ft = h.get(&c, "frametime").filter(|x| *x > 0.0)?;
    Some(Row {
        frametime: ft as f32,
        elapsed_ms: h.get(&c, "elapsed").map(|ns| ns / 1e6),
        cpu: h.get(&c, "cpu_load"),
        gpu: h.get(&c, "gpu_load"),
        cpu_temp: h.get(&c, "cpu_temp"),
        gpu_temp: h.get(&c, "gpu_temp"),
        vram_gib: h.get(&c, "gpu_vram_used"),
        ram_gib: h.get(&c, "ram_used"),
    })
}

pub fn app_from_file_name(name: &str) -> String {
    let stem = name.strip_suffix(".csv").unwrap_or(name);
    let bytes = stem.as_bytes();
    if stem.len() > 20 {
        let cut = stem.len() - 20;
        let tail = &stem[cut..];
        let shape = tail.bytes().enumerate().all(|(i, b)| match i {
            0 | 11 => b == b'_',
            5 | 8 => b == b'-',
            14 | 17 => b == b'-',
            _ => b.is_ascii_digit(),
        });
        if shape && bytes[cut] == b'_' {
            return stem[..cut].to_string();
        }
    }
    stem.to_string()
}

#[derive(Default)]
struct Bin {
    n: [u32; 6],
    sum: [f64; 6],
}

pub fn parse(text: &str, file_name: &str, detail: &str) -> Result<Capture> {
    let mut lines = text.lines().peekable();
    let mut system: Option<SystemInfo> = None;
    let mut header: Option<Header> = None;
    let mut rows: Vec<Row> = Vec::new();
    let mut bad = 0u64;
    while let Some(l) = lines.next() {
        let t = l.trim();
        if t.is_empty() {
            continue;
        }
        let low = t.trim_start_matches('\u{feff}').to_ascii_lowercase();
        if low.starts_with("0.1% min fps") {
            return Err(Error::new(
                "mangohud_summary",
                "this is a MangoHud summary file; import the frame log of the same run instead",
            ));
        }
        if low.starts_with("os,cpu,gpu") {
            let keys = split_csv(&low);
            if let Some(v) = lines.next() {
                let vals = split_csv(v);
                let get = |k: &str| {
                    keys.iter()
                        .position(|x| x == k)
                        .and_then(|i| vals.get(i))
                        .cloned()
                        .unwrap_or_default()
                };
                system = Some(SystemInfo {
                    os: get("os"),
                    kernel: get("kernel"),
                    cpu: get("cpu"),
                    cores_logical: 0,
                    cores_physical: None,
                    ram_total: None,
                    gpus: vec![get("gpu")]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect(),
                    driver: Some(get("driver")).filter(|s| !s.is_empty()),
                    origin: "mangohud".into(),
                    extra: ["ram", "cpuscheduler"]
                        .iter()
                        .map(|k| (k.to_string(), get(k)))
                        .filter(|(_, v)| !v.is_empty())
                        .collect(),
                });
            }
            continue;
        }
        if header.is_none() {
            header = Header::parse(t);
            continue;
        }
        match parse_row(header.as_ref().unwrap(), t) {
            Some(r) => rows.push(r),
            None => bad += 1,
        }
    }
    let h = header.ok_or_else(|| {
        Error::new(
            "format",
            "not a MangoHud log: no line starts with fps,frametime",
        )
    })?;
    if rows.is_empty() {
        return Err(Error::new("empty", "the MangoHud log contains no frames"));
    }
    let frametimes: Vec<f32> = rows.iter().map(|r| r.frametime).collect();
    let sum: f64 = frametimes.iter().map(|x| *x as f64).sum();
    let mut warnings = Vec::new();
    if bad > 0 {
        warnings.push(format!("bad_rows:{bad}"));
    }
    let first = rows.first().and_then(|r| r.elapsed_ms);
    let last = rows.last().and_then(|r| r.elapsed_ms);
    let mut sampled = false;
    if let (Some(a), Some(b)) = (first, last) {
        let span = b - a + rows[0].frametime as f64;
        if rows.len() >= 10 && span > 0.0 && ((sum - span) / span).abs() > 0.1 {
            sampled = true;
            warnings.push("sampled".into());
        }
    }
    let keys = [
        "cpu_load",
        "gpu_load",
        "cpu_temp",
        "gpu_temp",
        "gpu_vram_used",
        "ram_used",
    ];
    let mut nonzero = [false; 6];
    let mut bins: BTreeMap<i64, Bin> = BTreeMap::new();
    let mut t = 0.0f64;
    for r in &rows {
        t += r.frametime as f64;
        let at = match (r.elapsed_ms, first) {
            (Some(e), Some(f)) => e - f,
            _ => t,
        };
        let b = bins.entry((at / 1000.0).floor() as i64).or_default();
        for (i, v) in [r.cpu, r.gpu, r.cpu_temp, r.gpu_temp, r.vram_gib, r.ram_gib]
            .into_iter()
            .enumerate()
        {
            if let Some(v) = v {
                b.n[i] += 1;
                b.sum[i] += v;
                nonzero[i] |= v != 0.0;
            }
        }
    }
    let mut unavailable = BTreeMap::new();
    let names = ["cpu", "gpu_util", "cpu_temp", "gpu_temp", "vram", "ram"];
    for i in 0..6 {
        if !h.has(keys[i]) {
            unavailable.insert(names[i].to_string(), "not in this MangoHud log".to_string());
        } else if !nonzero[i] {
            unavailable.insert(
                names[i].to_string(),
                "MangoHud logged 0 for the whole run (not supported or not enabled)".to_string(),
            );
        }
    }
    let ok = |i: usize| !unavailable.contains_key(names[i]);
    let samples = bins
        .into_iter()
        .map(|(sec, b)| {
            let avg = |i: usize| (ok(i) && b.n[i] > 0).then(|| b.sum[i] / b.n[i] as f64);
            Sample {
                t_ms: sec as f64 * 1000.0,
                cpu: avg(0).map(|v| v as f32),
                cores: Vec::new(),
                ram_used: avg(5).map(|g| (g * GIB) as u64),
                ram_total: system.as_ref().and_then(|s| s.ram_total),
                gpu_util: avg(1).map(|v| v as f32),
                vram_used: avg(4).map(|g| (g * GIB) as u64),
                vram_total: None,
                cpu_temp: avg(2).map(|v| v as f32),
                gpu_temp: avg(3).map(|v| v as f32),
            }
        })
        .collect();
    Ok(Capture {
        source: "mangohud_csv".into(),
        source_detail: detail.into(),
        app: app_from_file_name(file_name),
        frametimes,
        dropped: 0,
        sampled,
        samples,
        unavailable,
        telemetry_source: "MangoHud".into(),
        system,
        warnings,
        ..Capture::default()
    })
}

#[derive(Debug, Default)]
pub struct Stream {
    header: Option<Header>,
    skip_next: bool,
    pub bad_rows: u64,
}

impl Stream {
    pub fn push_line(&mut self, line: &str) -> Option<f32> {
        let t = line.trim();
        if t.is_empty() {
            return None;
        }
        if self.skip_next {
            self.skip_next = false;
            return None;
        }
        if t.to_ascii_lowercase().starts_with("os,cpu,gpu") {
            self.skip_next = true;
            return None;
        }
        match &self.header {
            None => {
                self.header = Header::parse(t);
                None
            }
            Some(h) => match parse_row(h, t) {
                Some(r) => Some(r.frametime),
                None => {
                    self.bad_rows += 1;
                    None
                }
            },
        }
    }
}
