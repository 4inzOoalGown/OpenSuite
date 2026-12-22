use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_FILE: u64 = 256 * 1024 * 1024;
pub const MAX_FINDINGS: usize = 200;
pub const EXTENSIONS: [&str; 3] = ["gcode", "gco", "g"];

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct TempLimits {
    pub nozzle_max: Option<f64>,
    pub bed_max: Option<f64>,
    pub chamber_max: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Finding {
    pub line: usize,
    pub code: String,
    pub rule: String,
    pub text: String,
    pub value: Option<f64>,
    pub limit: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Meta {
    pub slicer: Option<String>,
    pub filament_mm: Option<f64>,
    pub filament_g: Option<f64>,
    pub est_time_s: Option<f64>,
    pub material: Option<String>,
    pub nozzle_diameter: Option<f64>,
    pub max_nozzle: Option<f64>,
    pub max_bed: Option<f64>,
    #[serde(default)]
    pub layer_height: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Check {
    pub lines: usize,
    pub bytes: u64,
    pub sha256: String,
    pub findings: Vec<Finding>,
    pub more_findings: usize,
    pub limits: TempLimits,
    pub meta: Meta,
}

impl Check {
    pub fn blocked(&self) -> bool {
        !self.findings.is_empty()
    }
    pub fn total(&self) -> usize {
        self.findings.len() + self.more_findings
    }
}

pub fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn strip(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut paren = false;
    for c in line.chars() {
        match c {
            ';' if !paren => break,
            '(' => paren = true,
            ')' if paren => paren = false,
            _ if !paren => out.push(c),
            _ => {}
        }
    }
    let s = out.trim();
    let s = match s.find('*') {
        Some(i) => &s[..i],
        None => s,
    };
    let s = s.trim();
    if let Some(rest) = s.strip_prefix(['N', 'n']) {
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 {
            return rest[digits..].trim().to_string();
        }
    }
    s.to_string()
}

fn command(s: &str) -> Option<(String, &str)> {
    let mut it = s.splitn(2, char::is_whitespace);
    let head = it.next()?;
    let rest = it.next().unwrap_or("").trim();
    let first = head.chars().next()?.to_ascii_uppercase();
    let num = &head[1..];
    if (first == 'M' || first == 'G' || first == 'T') && !num.is_empty() {
        let (int, frac) = num.split_once('.').unwrap_or((num, ""));
        if let Ok(n) = int.parse::<u32>() {
            if frac.chars().all(|c| c.is_ascii_digit()) {
                let code = if frac.is_empty() {
                    format!("{first}{n}")
                } else {
                    format!("{first}{n}.{frac}")
                };
                return Some((code, rest));
            }
        }
        if let Some(pos) = num.find(|c: char| !c.is_ascii_digit()) {
            if pos > 0 {
                if let Ok(n) = num[..pos].parse::<u32>() {
                    return Some((format!("{first}{n}"), &s[1 + pos..]));
                }
            }
        }
    }
    if head.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && head.chars().any(|c| c.is_ascii_alphabetic())
    {
        return Some((head.to_ascii_uppercase(), rest));
    }
    None
}

fn word(rest: &str, letter: char) -> Option<f64> {
    rest.split_whitespace().find_map(|w| {
        let mut c = w.chars();
        let l = c.next()?;
        if l.eq_ignore_ascii_case(&letter) {
            c.as_str().parse::<f64>().ok()
        } else {
            None
        }
    })
}

fn has_word(rest: &str, letter: char) -> bool {
    rest.split_whitespace().any(|w| {
        w.chars()
            .next()
            .is_some_and(|l| l.eq_ignore_ascii_case(&letter))
    })
}

fn kv(rest: &str, key: &str) -> Option<String> {
    rest.split_whitespace().find_map(|w| {
        let (k, v) = w.split_once('=')?;
        k.eq_ignore_ascii_case(key).then(|| v.to_string())
    })
}

const FIRMWARE_RULES: &[(&str, &str)] = &[
    ("M500", "firmware_save"),
    ("M501", "firmware_load"),
    ("M502", "factory_reset"),
    ("M504", "firmware_save"),
    ("M303", "autotune"),
    ("M301", "pid_change"),
    ("M304", "pid_change"),
    ("M92", "steps_change"),
    ("M201", "motion_limits"),
    ("M203", "motion_limits"),
    ("M906", "motor_current"),
    ("M907", "motor_current"),
    ("M997", "firmware_update"),
    ("M999", "firmware_restart"),
    ("M851", "probe_offset"),
    ("M206", "home_offset"),
    ("M428", "home_offset"),
    ("M665", "geometry_change"),
    ("M666", "geometry_change"),
    ("M121", "endstops_disabled"),
    ("M540", "endstops_disabled"),
    ("SAVE_CONFIG", "firmware_save"),
    ("FIRMWARE_RESTART", "firmware_restart"),
    ("RESTART", "firmware_restart"),
    ("PID_CALIBRATE", "autotune"),
    ("SET_KINEMATIC_POSITION", "position_override"),
    ("FORCE_MOVE", "position_override"),
    ("SET_STEPPER_ENABLE", "position_override"),
    ("SET_VELOCITY_LIMIT", "motion_limits"),
];

#[derive(Default)]
struct MetaAcc {
    meta: Meta,
}

fn num_list(v: &str) -> Option<f64> {
    let mut sum = 0.0;
    let mut any = false;
    for p in v.split([',', ';']) {
        let p = p.trim().trim_end_matches(['m', 'g']).trim();
        if let Ok(x) = p.parse::<f64>() {
            sum += x;
            any = true;
        }
    }
    any.then_some(sum)
}

pub fn parse_duration(v: &str) -> Option<f64> {
    let mut total = 0.0;
    let mut any = false;
    let mut num = String::new();
    for c in v.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
        } else if matches!(c, 'd' | 'h' | 'm' | 's') && !num.is_empty() {
            let n: f64 = num.parse().ok()?;
            total += n * match c {
                'd' => 86400.0,
                'h' => 3600.0,
                'm' => 60.0,
                _ => 1.0,
            };
            num.clear();
            any = true;
        } else if !c.is_whitespace() {
            num.clear();
        }
    }
    any.then_some(total)
}

fn layer(v: &str) -> Option<f64> {
    let v = v.trim().trim_end_matches("mm").trim();
    v.parse::<f64>().ok().filter(|x| *x > 0.0 && *x <= 5.0)
}

impl MetaAcc {
    fn comment(&mut self, c: &str) {
        let c = c.trim();
        let m = &mut self.meta;
        let lower = c.to_ascii_lowercase();
        let value = |sep: char| c.split_once(sep).map(|(_, v)| v.trim().to_string());
        if m.slicer.is_none() {
            for (k, name) in [
                ("generated by prusaslicer", "PrusaSlicer"),
                ("generated by orcaslicer", "OrcaSlicer"),
                ("generated by superslicer", "SuperSlicer"),
                ("generated by bambustudio", "BambuStudio"),
                ("generated with cura", "Cura"),
                ("generated by simplify3d", "Simplify3D"),
            ] {
                if lower.starts_with(k) {
                    m.slicer = Some(name.into());
                }
            }
        }
        if lower.starts_with("filament used [mm]") {
            m.filament_mm = value('=').and_then(|v| num_list(&v));
        } else if lower.starts_with("filament used [g]")
            || lower.starts_with("total filament used [g]")
            || lower.starts_with("total filament weight [g]")
        {
            let v = value('=').or_else(|| value(':'));
            m.filament_g = v.and_then(|v| num_list(&v));
        } else if lower.starts_with("filament used:") {
            if let Some(v) = value(':') {
                m.filament_mm = num_list(&v).map(|metres| metres * 1000.0);
            }
        } else if lower.starts_with("filament length:") {
            if let Some(v) = value(':') {
                m.filament_mm = v.split_whitespace().next().and_then(|x| x.parse().ok());
            }
        } else if lower.starts_with("plastic weight:") {
            if let Some(v) = value(':') {
                m.filament_g = v.split_whitespace().next().and_then(|x| x.parse().ok());
            }
        } else if lower.starts_with("estimated printing time (normal mode)")
            || lower.starts_with("estimated printing time:")
            || lower.starts_with("model printing time:")
        {
            if m.est_time_s.is_none() || lower.contains("normal mode") {
                m.est_time_s = value('=')
                    .or_else(|| value(':'))
                    .and_then(|v| parse_duration(&v));
            }
        } else if let Some(t) = c.strip_prefix("TIME:") {
            m.est_time_s = t.trim().parse().ok();
        } else if lower.starts_with("filament_type") {
            m.material = value('=').map(|v| v.split(';').next().unwrap_or(&v).trim().to_string());
        } else if lower.starts_with("layer_height =") || lower.starts_with("layer height:") {
            m.layer_height = value('=').or_else(|| value(':')).and_then(|v| layer(&v));
        } else if lower.starts_with("layerheight,") {
            m.layer_height = value(',').and_then(|v| layer(&v));
        } else if lower.starts_with("nozzle_diameter") {
            m.nozzle_diameter =
                value('=').and_then(|v| v.split(',').next().and_then(|x| x.trim().parse().ok()));
        }
    }
}

pub fn grams_from_mm(mm: f64, diameter_mm: f64, density: f64) -> f64 {
    let r_cm = diameter_mm / 20.0;
    (mm / 10.0) * std::f64::consts::PI * r_cm * r_cm * density
}

pub fn check(data: &[u8], limits: TempLimits) -> Check {
    let text = String::from_utf8_lossy(data);
    let mut findings = Vec::new();
    let mut more = 0;
    let mut acc = MetaAcc::default();
    let mut lines = 0;
    let mut push = |f: Finding| {
        if findings.len() < MAX_FINDINGS {
            findings.push(f);
        } else {
            more += 1;
        }
    };
    for (i, raw) in text.lines().enumerate() {
        lines = i + 1;
        let trimmed = raw.trim();
        if let Some(c) = trimmed.strip_prefix(';') {
            acc.comment(c);
            continue;
        }
        let s = strip(trimmed);
        if s.is_empty() {
            continue;
        }
        let Some((code, rest)) = command(&s) else {
            continue;
        };
        let shown: String = trimmed.chars().take(120).collect();
        let finding = |rule: &str, value: Option<f64>, limit: Option<f64>| Finding {
            line: i + 1,
            code: code.clone(),
            rule: rule.into(),
            text: shown.clone(),
            value,
            limit,
        };
        if let Some((_, rule)) = FIRMWARE_RULES.iter().find(|(c, _)| *c == code) {
            push(finding(rule, None, None));
            continue;
        }
        match code.as_str() {
            "M211" if word(rest, 'S') == Some(0.0) => {
                push(finding("soft_endstops_off", None, None))
            }
            "M302" if !rest.is_empty() => push(finding("cold_extrusion", None, None)),
            "M104" | "M109" | "M140" | "M190" | "M141" | "M191" => {
                let v = word(rest, 'S').or_else(|| word(rest, 'R'));
                let (lim, meta_max) = match code.as_str() {
                    "M104" | "M109" => (limits.nozzle_max, &mut acc.meta.max_nozzle),
                    "M140" | "M190" => (limits.bed_max, &mut acc.meta.max_bed),
                    _ => (limits.chamber_max, &mut None),
                };
                if let Some(v) = v {
                    if meta_max.is_none_or(|m| v > m) {
                        *meta_max = Some(v);
                    }
                    match lim {
                        Some(l) if v > l => push(finding("temp_above_limit", Some(v), Some(l))),
                        None if matches!(code.as_str(), "M141" | "M191") && v > 0.0 => {
                            push(finding("chamber_unknown_limit", Some(v), None))
                        }
                        _ => {}
                    }
                } else if has_word(rest, 'S') || has_word(rest, 'R') {
                    push(finding("temp_unreadable", None, lim));
                }
            }
            "SET_HEATER_TEMPERATURE" => {
                let heater = kv(rest, "HEATER").unwrap_or_default().to_ascii_lowercase();
                let v = kv(rest, "TARGET").and_then(|x| x.parse::<f64>().ok());
                let lim = match heater.as_str() {
                    "extruder" => limits.nozzle_max,
                    "heater_bed" => limits.bed_max,
                    _ => limits.chamber_max,
                };
                match (v, lim) {
                    (Some(v), Some(l)) if v > l => {
                        push(finding("temp_above_limit", Some(v), Some(l)))
                    }
                    (Some(v), None) if v > 0.0 => {
                        push(finding("chamber_unknown_limit", Some(v), None))
                    }
                    (None, _) => push(finding("temp_unreadable", None, lim)),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Check {
        lines,
        bytes: data.len() as u64,
        sha256: sha256(data),
        findings,
        more_findings: more,
        limits,
        meta: acc.meta,
    }
}
