use crate::dtc;
use crate::elm::protocol_name;
use crate::pids::{bitmap_bytes, def};
use crate::vin::check_digit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    #[default]
    Can11,
    Can29,
    Iso9141,
    BmwE70,
    Peugeot206,
    NoVehicle,
}

impl Scenario {
    pub const ALL: [Scenario; 6] = [
        Scenario::Can11,
        Scenario::Can29,
        Scenario::Iso9141,
        Scenario::BmwE70,
        Scenario::Peugeot206,
        Scenario::NoVehicle,
    ];
    pub fn id(&self) -> &'static str {
        match self {
            Scenario::Can11 => "can11",
            Scenario::Can29 => "can29",
            Scenario::Iso9141 => "iso9141",
            Scenario::BmwE70 => "bmw_e70",
            Scenario::Peugeot206 => "peugeot_206",
            Scenario::NoVehicle => "no_vehicle",
        }
    }
    pub fn parse(s: &str) -> Option<Scenario> {
        Scenario::ALL.into_iter().find(|x| x.id() == s)
    }
    pub fn protocol(&self) -> u8 {
        match self {
            Scenario::Can11 => 6,
            Scenario::Can29 => 7,
            Scenario::Iso9141 => 3,
            Scenario::BmwE70 => 6,
            Scenario::Peugeot206 => 4,
            Scenario::NoVehicle => 0,
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SimConfig {
    #[serde(default)]
    pub scenario: Scenario,
    #[serde(default = "yes")]
    pub engine_running: bool,
    #[serde(default)]
    pub timeout_pids: Vec<u8>,
    #[serde(default)]
    pub bus_error_once: bool,
    #[serde(default)]
    pub stn: bool,
    #[serde(default)]
    pub coding_changed: bool,
}

impl SimConfig {
    pub fn new(scenario: Scenario) -> SimConfig {
        SimConfig {
            scenario,
            engine_running: true,
            ..SimConfig::default()
        }
    }
}

struct Ecu {
    can11: u16,
    can29: u8,
    kline: u8,
    pad: u8,
    name: &'static str,
    pids: Vec<u8>,
    stored: Vec<&'static str>,
    pending: Vec<&'static str>,
    permanent: Vec<&'static str>,
    vin: Option<String>,
    calids: Vec<&'static str>,
    cvns: Vec<u32>,
    freeze: Option<(&'static str, Vec<(u8, f64)>)>,
}

pub fn with_check(v: &str) -> String {
    let c = check_digit(v).unwrap_or('0');
    let mut s: Vec<char> = v.chars().collect();
    s[8] = c;
    s.into_iter().collect()
}

fn vehicle(s: Scenario) -> Vec<Ecu> {
    match s {
        Scenario::Can11 => vec![
            Ecu {
                can11: 0x7E8,
                can29: 0x10,
                kline: 0x10,
                pad: 0x00,
                name: "ECM-EngineControl",
                pids: vec![
                    0x01, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11,
                    0x14, 0x15, 0x1C, 0x1F, 0x21, 0x2F, 0x30, 0x31, 0x33, 0x3C, 0x42, 0x44, 0x46,
                    0x4D, 0x4E, 0x51, 0x5C, 0xA6,
                ],
                stored: vec!["P0133", "P0420"],
                pending: vec!["P0301"],
                permanent: vec!["P0420"],
                vin: Some(with_check("1X9TSTV00T5000001")),
                calids: vec!["SIMCAL-ECM-0001", "SIMCAL-ECM-0002"],
                cvns: vec![0x1A2B3C4D, 0x00C0FFEE],
                freeze: Some((
                    "P0133",
                    vec![
                        (0x04, 41.6),
                        (0x05, 88.0),
                        (0x06, 3.1),
                        (0x07, -1.6),
                        (0x0B, 46.0),
                        (0x0C, 2140.0),
                        (0x0D, 72.0),
                        (0x0F, 31.0),
                        (0x11, 22.4),
                    ],
                )),
            },
            Ecu {
                can11: 0x7E9,
                can29: 0x18,
                kline: 0x18,
                pad: 0x55,
                name: "TCM-TransmissionCtl",
                pids: vec![0x01, 0x05, 0x0D, 0x1C],
                stored: vec!["P0715"],
                pending: vec![],
                permanent: vec![],
                vin: None,
                calids: vec!["SIMCAL-TCM-0100"],
                cvns: vec![0x0BADF00D],
                freeze: None,
            },
        ],
        Scenario::Can29 => vec![
            Ecu {
                can11: 0x7E8,
                can29: 0x10,
                kline: 0x10,
                pad: 0xAA,
                name: "ECM-DieselControl",
                pids: vec![
                    0x01, 0x04, 0x05, 0x0B, 0x0C, 0x0D, 0x0F, 0x10, 0x1C, 0x1F, 0x21, 0x23, 0x2C,
                    0x2F, 0x31, 0x33, 0x42, 0x46, 0x51, 0x5C, 0x5E,
                ],
                stored: vec!["P2002"],
                pending: vec!["P0401", "U0100"],
                permanent: vec![],
                vin: Some("VX9DSL00055000042".to_string()),
                calids: vec!["SIMCAL-EDC-7"],
                cvns: vec![0x12345678],
                freeze: Some((
                    "P2002",
                    vec![(0x04, 63.0), (0x05, 91.0), (0x0C, 2480.0), (0x0D, 104.0)],
                )),
            },
            Ecu {
                can11: 0x7E9,
                can29: 0x18,
                kline: 0x18,
                pad: 0xAA,
                name: "TCM-TransmissionCtl",
                pids: vec![0x01, 0x0D],
                stored: vec![],
                pending: vec![],
                permanent: vec![],
                vin: None,
                calids: vec![],
                cvns: vec![],
                freeze: None,
            },
        ],
        Scenario::Iso9141 => vec![Ecu {
            can11: 0x7E8,
            can29: 0x10,
            kline: 0x10,
            pad: 0x00,
            name: "",
            pids: vec![
                0x01, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x11, 0x14, 0x1C,
                0x21,
            ],
            stored: vec!["P0171", "P0300", "P0442", "P0128"],
            pending: vec![],
            permanent: vec![],
            vin: Some(with_check("1X9KL00003R000123")),
            calids: vec!["SIMCAL-K-1997"],
            cvns: vec![0x00ABCDEF],
            freeze: Some((
                "P0171",
                vec![(0x04, 22.0), (0x05, 84.0), (0x0C, 820.0), (0x0D, 0.0)],
            )),
        }],
        Scenario::BmwE70 | Scenario::Peugeot206 => vec![Ecu {
            can11: 0x7E8,
            can29: 0x10,
            kline: 0x10,
            pad: 0x00,
            name: "",
            pids: vec![0x01, 0x04, 0x05, 0x0C, 0x0D, 0x0F, 0x1C],
            stored: vec![],
            pending: vec![],
            permanent: vec![],
            vin: (s == Scenario::BmwE70).then(|| with_check("WBAFE41000L000001")),
            calids: vec![],
            cvns: vec![],
            freeze: None,
        }],
        Scenario::NoVehicle => vec![],
    }
}

fn unit_reply(s: Scenario, changed: bool, addr: u8, r: &[u8]) -> Option<Vec<u8>> {
    let refuse = |n| Some(vec![0x7F, r[0], n]);
    let ok = |d: &[u8]| {
        let mut v = vec![r[0] + 0x40];
        v.extend(&r[1..]);
        v.extend(d);
        Some(v)
    };
    match (s, addr) {
        (Scenario::BmwE70, 0x12 | 0x40 | 0x60 | 0x72) => match r {
            [0x1A, 0x80] => ok(&[0, 0, 0x09, 0x12, 0x34, 0x56, addr, 0x20, 0x09, 0x11, 0x02]),
            [0x1A, 0x9B] => ok(&[0x05]),
            [0x1A, _] => refuse(0x12),
            [0x18, 0x02, 0xFF, 0xFF] => {
                let mut v = vec![0x58];
                v.extend(match addr {
                    0x12 => vec![1, 0x2A, 0x82, 0x68],
                    0x40 => return refuse(0x11),
                    0x60 => vec![0],
                    _ => vec![3, 0x9C, 0xAC, 0xE4, 0x9C, 0xBB, 0x21, 0x9C, 0xC2, 0x30],
                });
                Some(v)
            }
            [0x22, ..] if addr == 0x12 => refuse(0x11),
            [0x22, 0x30, b @ 0..=3] => ok(&(0..12)
                .map(|i| {
                    addr ^ (b * 16 + i) ^ u8::from(changed && addr == 0x72 && *b == 1 && i == 3)
                })
                .collect::<Vec<_>>()),
            [0x22, 0x35, 0x05] if addr == 0x72 => ok(&[0xAB, 0xCD]),
            [0x22, 0x3F, 0xFF] => ok(&[0x01, 0x02]),
            [0x22, ..] => refuse(0x31),
            _ => refuse(0x11),
        },
        (Scenario::Peugeot206, 0x10) => match r {
            [0x1A, 0x80] => ok(b"SIM206GTI0001"),
            [0x1A, _] => refuse(0x12),
            [0x21, 0x80] => ok(&[0x96, 0x12, 0x34, 0x56, 0x80]),
            [0x21, _] => refuse(0x12),
            _ => refuse(0x11),
        },
        _ => None,
    }
}

pub struct Simulator {
    pub cfg: SimConfig,
    echo: bool,
    linefeeds: bool,
    spaces: bool,
    headers: bool,
    sp: u8,
    active: Option<u8>,
    start: Instant,
    buf: Vec<u8>,
    last: String,
    ecus: Vec<Ecu>,
    cleared: bool,
    bus_error: bool,
    raw: BTreeMap<&'static str, String>,
}

impl Simulator {
    pub fn new(cfg: SimConfig) -> Simulator {
        let ecus = vehicle(cfg.scenario);
        Simulator {
            bus_error: cfg.bus_error_once,
            cfg,
            echo: true,
            linefeeds: true,
            spaces: true,
            headers: false,
            sp: 0,
            active: None,
            start: Instant::now(),
            buf: Vec::new(),
            last: String::new(),
            ecus,
            cleared: false,
            raw: BTreeMap::new(),
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for &b in bytes {
            match b {
                b'\r' => {
                    let mut cmd = String::from_utf8_lossy(&self.buf).trim().to_string();
                    self.buf.clear();
                    if cmd.is_empty() {
                        cmd = self.last.clone();
                    }
                    self.last = cmd.clone();
                    if self.echo {
                        out.extend_from_slice(cmd.as_bytes());
                        out.push(b'\r');
                    }
                    if let Some(lines) = self.handle(&cmd) {
                        let sep = if self.linefeeds { "\r\n" } else { "\r" };
                        out.extend_from_slice(lines.join(sep).as_bytes());
                        out.extend_from_slice(sep.as_bytes());
                        out.extend_from_slice(sep.as_bytes());
                        out.push(b'>');
                    }
                }
                b'\n' | 0 => {}
                _ if self.buf.len() < 128 => self.buf.push(b),
                _ => {}
            }
        }
        out
    }

    fn id(&self) -> &'static str {
        if self.cfg.stn {
            "ELM327 v1.4b"
        } else {
            "ELM327 v1.5"
        }
    }

    fn reset(&mut self) {
        self.echo = true;
        self.linefeeds = true;
        self.spaces = true;
        self.headers = false;
        self.sp = 0;
        self.active = None;
        self.raw.clear();
    }

    fn handle(&mut self, raw: &str) -> Option<Vec<String>> {
        let c: String = raw
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase();
        if c.is_empty() {
            return Some(vec![]);
        }
        if c == "STI" {
            return Some(vec![if self.cfg.stn {
                "STN1110 v4.3.2".into()
            } else {
                "?".into()
            }]);
        }
        if let Some(at) = c.strip_prefix("AT") {
            return Some(self.at(at));
        }
        self.obd(&c)
    }

    fn unit(&mut self, r: &[u8]) -> Option<Vec<String>> {
        let sh = self.raw.get("SH")?.clone();
        let nd = Some(vec!["NO DATA".to_string()]);
        let (s, ch) = (self.cfg.scenario, self.cfg.coding_changed);
        if let Some(t) = sh.strip_prefix("82") {
            let addr = u8::from_str_radix(&t[..2], 16).ok()?;
            let Some(p) = unit_reply(s, ch, addr, r) else {
                return nd;
            };
            let mut b = vec![0x80 | p.len() as u8, 0xF1, addr];
            b.extend(p);
            let sum = b.iter().fold(0u8, |a, x| a.wrapping_add(*x));
            b.push(sum);
            return Some(vec![self.fmt(&b)]);
        }
        let cea = self.raw.get("CEA").cloned().unwrap_or_default();
        let Some(addr) = u8::from_str_radix(&cea, 16).ok() else {
            return nd;
        };
        let Some(p) = unit_reply(s, ch, addr, r) else {
            return nd;
        };
        let mut frames = vec![];
        if p.len() <= 6 {
            let mut f = vec![0xF1, p.len() as u8];
            f.extend(p);
            frames.push(f);
        } else {
            let mut f = vec![0xF1, 0x10, p.len() as u8];
            f.extend(&p[..5]);
            frames.push(f);
            let fc = self.raw.get("FCSD") == Some(&format!("{cea}300000"))
                && self.raw.get("FCSM").is_some_and(|m| m == "1")
                && self.raw.get("FCSH").is_some_and(|m| m == "6F1");
            if fc {
                for (i, c) in p[5..].chunks(6).enumerate() {
                    let mut f = vec![0xF1, 0x20 | ((i as u8 + 1) & 0x0F)];
                    f.extend(c);
                    f.resize(8, 0xFF);
                    frames.push(f);
                }
            }
        }
        Some(
            frames
                .iter()
                .map(|f| format!("6{addr:02X} {}", self.fmt(f)))
                .collect(),
        )
    }

    fn at(&mut self, a: &str) -> Vec<String> {
        let ok = vec!["OK".to_string()];
        if a == "AL" {
            return ok;
        }
        if a == "SPB" && self.raw.contains_key("PB") {
            self.sp = 11;
            self.active = None;
            return ok;
        }
        for k in ["FCSH", "FCSD", "FCSM", "CEA", "SH", "CF", "CM", "PB"] {
            if let Some(v) = a.strip_prefix(k) {
                self.raw.insert(k, v.to_string());
                return ok;
            }
        }
        let flag = |s: &str, p: &str| -> Option<bool> {
            s.strip_prefix(p).and_then(|r| match r {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            })
        };
        match a {
            "Z" | "WS" => {
                self.reset();
                vec![String::new(), self.id().into()]
            }
            "D" => {
                let e = self.echo;
                self.reset();
                self.echo = e;
                ok
            }
            "I" => vec![self.id().into()],
            "@1" => vec!["OBDII to RS232 Interpreter".into()],
            "RV" => vec![if self.cfg.engine_running {
                "14.1V".into()
            } else {
                "12.4V".into()
            }],
            "DP" => {
                let p = self.active.unwrap_or(self.sp);
                let name = if p == 0 {
                    "AUTO".to_string()
                } else {
                    protocol_name(p).to_string()
                };
                vec![if self.sp == 0 && p != 0 {
                    format!("AUTO, {name}")
                } else {
                    name
                }]
            }
            "DPN" => {
                let p = self.active.unwrap_or(self.sp);
                vec![if self.sp == 0 {
                    format!("A{p:X}")
                } else {
                    format!("{p:X}")
                }]
            }
            "PC" | "CAF1" | "M0" => ok,
            _ => {
                if let Some(v) = flag(a, "E") {
                    self.echo = v;
                } else if let Some(v) = flag(a, "L") {
                    self.linefeeds = v;
                } else if let Some(v) = flag(a, "S") {
                    self.spaces = v;
                } else if let Some(v) = flag(a, "H") {
                    self.headers = v;
                } else if (a.starts_with("AT")
                    && a.len() == 3
                    && matches!(&a[2..], "0" | "1" | "2"))
                    || (a.starts_with("ST")
                        && a.len() == 4
                        && a[2..].bytes().all(|b| b.is_ascii_hexdigit()))
                {
                } else if (a.starts_with("SP") || a.starts_with("TP")) && a.len() == 3 {
                    match u8::from_str_radix(&a[2..], 16) {
                        Ok(p) if p <= 9 => {
                            self.sp = p;
                            self.active = None;
                        }
                        _ => return vec!["?".into()],
                    }
                } else {
                    return vec!["?".into()];
                }
                ok
            }
        }
    }

    fn connect(&mut self) -> Result<Vec<String>, Vec<String>> {
        if self.active.is_some() {
            return Ok(vec![]);
        }
        let want = self.cfg.scenario.protocol();
        let mut pre = vec![];
        if self.sp == 0 {
            pre.push("SEARCHING...".to_string());
            if want == 0 {
                pre.push("UNABLE TO CONNECT".into());
                return Err(pre);
            }
            self.active = Some(want);
            return Ok(pre);
        }
        if self.sp == want {
            if (3..=5).contains(&want) {
                pre.push("BUS INIT: ...OK".into());
            }
            self.active = Some(want);
            return Ok(pre);
        }
        Err(vec![match self.sp {
            6..=9 => "CAN ERROR".into(),
            3..=5 => "BUS INIT: ...ERROR".into(),
            _ => "NO DATA".into(),
        }])
    }

    fn t(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn live(&self, pid: u8) -> f64 {
        let t = self.t();
        let run = self.cfg.engine_running;
        let diesel = self.cfg.scenario == Scenario::Can29;
        let speed = if run {
            (45.0 + 40.0 * (t / 12.0).sin()).max(0.0)
        } else {
            0.0
        };
        let rpm = if !run {
            0.0
        } else if speed < 3.0 {
            780.0 + 20.0 * (t * 2.0).sin()
        } else {
            900.0 + speed * 26.0 + 150.0 * (t / 2.0).sin()
        };
        let load = if run {
            (18.0 + speed * 0.45 + 10.0 * (t / 3.0).sin()).clamp(5.0, 95.0)
        } else {
            0.0
        };
        let coolant = if run {
            90.0 - 55.0 * (-t / 90.0).exp()
        } else {
            21.0
        };
        let baro = 96.0;
        match pid {
            0x04 | 0x43 => load,
            0x05 => coolant,
            0x06 => 2.0 * (t * 1.3).sin(),
            0x07 => 3.1,
            0x0B => {
                if run {
                    (28.0 + load * 0.75).min(baro)
                } else {
                    baro
                }
            }
            0x0C => rpm,
            0x0D => speed.round(),
            0x0E => {
                if run {
                    12.0 + 8.0 * (t / 4.0).sin()
                } else {
                    0.0
                }
            }
            0x0F => 27.0 + 2.0 * (t / 30.0).sin(),
            0x10 => {
                if run {
                    2.2 + rpm / 1000.0 * load / 100.0 * if diesel { 45.0 } else { 22.0 }
                } else {
                    0.0
                }
            }
            0x11 => {
                if run {
                    14.0 + load * 0.5
                } else {
                    0.0
                }
            }
            0x14 | 0x15 => {
                if run {
                    0.45 + 0.4 * (t * 3.0).sin()
                } else {
                    0.1
                }
            }
            0x1F => {
                if run {
                    t.floor()
                } else {
                    0.0
                }
            }
            0x21 => {
                if self.cleared {
                    0.0
                } else {
                    42.0
                }
            }
            0x23 => {
                if run {
                    32000.0 + rpm * 20.0
                } else {
                    0.0
                }
            }
            0x2C => {
                if run {
                    15.0
                } else {
                    0.0
                }
            }
            0x2F => 62.4 - t / 600.0,
            0x30 => {
                if self.cleared {
                    0.0
                } else {
                    37.0
                }
            }
            0x31 => {
                if self.cleared {
                    0.0
                } else {
                    1234.0
                }
            }
            0x33 => baro,
            0x3C => {
                if run {
                    420.0 + load * 3.0
                } else {
                    40.0
                }
            }
            0x42 => {
                if run {
                    14.1
                } else {
                    12.4
                }
            }
            0x44 => 1.0,
            0x46 => 18.0,
            0x4D => {
                if self.cleared {
                    0.0
                } else {
                    95.0
                }
            }
            0x4E => {
                if self.cleared {
                    0.0
                } else {
                    7260.0
                }
            }
            0x5C => coolant - 3.0,
            0x5E => {
                if run {
                    0.8 + load * 0.09 + speed * 0.02
                } else {
                    0.0
                }
            }
            0xA6 => 123456.7 + if run { t * 45.0 / 3600.0 } else { 0.0 },
            _ => 0.0,
        }
    }

    fn mode01(&self, e: &Ecu, pid: u8) -> Option<Vec<u8>> {
        let mut out = vec![0x41, pid];
        if pid.is_multiple_of(0x20) {
            let mut list = e.pids.clone();
            for b in [0x20u8, 0x40, 0x60, 0x80, 0xA0, 0xC0] {
                if e.pids.iter().any(|p| *p > b) {
                    list.push(b);
                }
            }
            if pid != 0 && !list.contains(&pid) {
                return None;
            }
            out.extend(bitmap_bytes(pid, &list));
            return Some(out);
        }
        if !e.pids.contains(&pid) {
            return None;
        }
        let diesel = self.cfg.scenario == Scenario::Can29;
        let primary = e.vin.is_some();
        match pid {
            0x01 => {
                let n = if self.cleared {
                    0
                } else {
                    e.stored.len() as u8
                };
                let mil = primary && n > 0;
                let (b, c) = if diesel {
                    (0x08 | 0x07, 0xEB)
                } else {
                    (0x07, 0x65)
                };
                let (bi, d) = if self.cleared {
                    (0x20, c)
                } else {
                    (0x00, if diesel { 0x00 } else { 0x04 })
                };
                out.extend([if mil { 0x80 } else { 0 } | n.min(0x7F), b | bi, c, d]);
            }
            0x03 => out.extend([
                if !self.cfg.engine_running {
                    0
                } else if self.live(0x05) > 70.0 {
                    2
                } else {
                    1
                },
                0,
            ]),
            0x1C => out.push(match self.cfg.scenario {
                Scenario::Can29 => 6,
                Scenario::Iso9141 => 3,
                _ => 1,
            }),
            0x51 => out.push(if diesel { 4 } else { 1 }),
            0x14 | 0x15 => {
                out.extend(def(pid)?.encode(self.live(pid)));
                out.push(0x80);
            }
            _ => out.extend(def(pid)?.encode(self.live(pid))),
        }
        Some(out)
    }

    fn mode02(&self, e: &Ecu, pid: u8, frame: u8) -> Option<Vec<u8>> {
        if frame != 0 || self.cleared {
            return if pid == 0x02 && frame == 0 && e.freeze.is_some() {
                Some(vec![0x42, 0x02, 0x00, 0x00, 0x00])
            } else {
                None
            };
        }
        let (code, vals) = e.freeze.as_ref()?;
        let mut out = vec![0x42, pid, 0x00];
        match pid {
            0x00 => {
                let mut l: Vec<u8> = vals.iter().map(|v| v.0).collect();
                l.push(0x02);
                out.extend(bitmap_bytes(0, &l));
            }
            0x02 => {
                let (a, b) = dtc::raw(code)?;
                out.extend([a, b]);
            }
            _ => {
                let v = vals.iter().find(|v| v.0 == pid)?.1;
                out.extend(def(pid)?.encode(v));
            }
        }
        Some(out)
    }

    fn dtcs(&self, e: &Ecu, mode: u8) -> Vec<Vec<u8>> {
        let list: &Vec<&str> = match mode {
            0x03 => &e.stored,
            0x07 => &e.pending,
            _ => &e.permanent,
        };
        let list: Vec<(u8, u8)> = if self.cleared && mode != 0x0A {
            vec![]
        } else {
            list.iter().filter_map(|c| dtc::raw(c)).collect()
        };
        let sid = mode + 0x40;
        if self.is_can() {
            let mut p = vec![sid, list.len() as u8];
            for (a, b) in list {
                p.extend([a, b]);
            }
            vec![p]
        } else {
            let mut msgs = vec![];
            for chunk in list.chunks(3) {
                let mut p = vec![sid];
                for (a, b) in chunk {
                    p.extend([*a, *b]);
                }
                p.resize(7, 0);
                msgs.push(p);
            }
            if msgs.is_empty() {
                msgs.push(vec![sid, 0, 0, 0, 0, 0, 0]);
            }
            msgs
        }
    }

    fn mode09(&self, e: &Ecu, pid: u8) -> Vec<Vec<u8>> {
        let can = self.is_can();
        let mut sup = vec![];
        if e.vin.is_some() {
            sup.push(0x02);
        }
        if !e.calids.is_empty() {
            sup.push(0x04);
        }
        if !e.cvns.is_empty() {
            sup.push(0x06);
        }
        if can && !e.name.is_empty() {
            sup.push(0x0A);
        }
        if pid == 0 {
            let mut p = vec![0x49, 0x00];
            p.extend(bitmap_bytes(0, &sup));
            return vec![p];
        }
        if !sup.contains(&pid) {
            return vec![];
        }
        let (count, data): (u8, Vec<u8>) = match pid {
            0x02 => (1, e.vin.clone().unwrap_or_default().into_bytes()),
            0x04 => (
                e.calids.len() as u8,
                e.calids
                    .iter()
                    .flat_map(|c| {
                        let mut b = c.as_bytes().to_vec();
                        b.resize(16, 0);
                        b
                    })
                    .collect(),
            ),
            0x06 => (
                e.cvns.len() as u8,
                e.cvns.iter().flat_map(|c| c.to_be_bytes()).collect(),
            ),
            _ => {
                let mut b = e.name.as_bytes().to_vec();
                b.resize(20, 0);
                (1, b)
            }
        };
        if can {
            let mut p = vec![0x49, pid, count];
            p.extend(data);
            vec![p]
        } else {
            let mut d = data;
            if pid == 0x02 {
                let mut x = vec![0, 0, 0];
                x.extend(d);
                d = x;
            }
            d.chunks(4)
                .enumerate()
                .map(|(i, c)| {
                    let mut p = vec![0x49, pid, (i + 1) as u8];
                    p.extend(c);
                    p.resize(7, 0);
                    p
                })
                .collect()
        }
    }

    fn is_can(&self) -> bool {
        matches!(self.active, Some(6..=9))
    }

    fn obd(&mut self, c: &str) -> Option<Vec<String>> {
        if !c.len().is_multiple_of(2) || !c.bytes().all(|b| b.is_ascii_hexdigit()) || c.len() > 14 {
            return Some(vec!["?".into()]);
        }
        let req: Vec<u8> = (0..c.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0))
            .collect();
        if let Some(l) = self.unit(&req) {
            return Some(l);
        }
        let mut lines = match self.connect() {
            Ok(l) => l,
            Err(l) => return Some(l),
        };
        if self.bus_error {
            self.bus_error = false;
            lines.push(if self.is_can() {
                "CAN ERROR".into()
            } else {
                "BUS ERROR".into()
            });
            return Some(lines);
        }
        if req[0] == 0x01 && req.len() == 2 && self.cfg.timeout_pids.contains(&req[1]) {
            return None;
        }
        let mut answered = false;
        let mut cleared = false;
        for e in &self.ecus {
            let msgs: Vec<Vec<u8>> = match (req[0], req.len()) {
                (0x01, 2) => self.mode01(e, req[1]).into_iter().collect(),
                (0x02, 3) => self.mode02(e, req[1], req[2]).into_iter().collect(),
                (0x03 | 0x07 | 0x0A, 1) => self.dtcs(e, req[0]),
                (0x09, 2) => self.mode09(e, req[1]),
                (0x04, 1) => {
                    if self.cfg.engine_running {
                        vec![vec![0x7F, 0x04, 0x22]]
                    } else {
                        cleared = true;
                        vec![vec![0x44]]
                    }
                }
                (0x01 | 0x02 | 0x09, _) => vec![],
                (m, _) => vec![vec![0x7F, m, 0x11]],
            };
            for m in msgs {
                answered = true;
                lines.extend(self.frame(e, &m));
            }
        }
        if cleared {
            self.cleared = true;
        }
        if !answered {
            lines.push("NO DATA".into());
        }
        Some(lines)
    }

    fn fmt(&self, b: &[u8]) -> String {
        b.iter()
            .map(|x| format!("{x:02X}"))
            .collect::<Vec<_>>()
            .join(if self.spaces { " " } else { "" })
    }

    fn frame(&self, e: &Ecu, payload: &[u8]) -> Vec<String> {
        let sp = if self.spaces { " " } else { "" };
        if !self.is_can() {
            if !self.headers {
                return vec![self.fmt(payload)];
            }
            let mut b = vec![0x48, 0x6B, e.kline];
            b.extend(payload);
            let sum = b.iter().fold(0u8, |a, x| a.wrapping_add(*x));
            b.push(sum);
            return vec![self.fmt(&b)];
        }
        let hdr = if self.active == Some(6) || self.active == Some(8) {
            format!("{:03X}", e.can11)
        } else {
            self.fmt(&[0x18, 0xDA, 0xF1, e.can29])
        };
        let pad = |mut v: Vec<u8>| {
            v.resize(8, e.pad);
            v
        };
        if payload.len() <= 7 {
            if !self.headers {
                return vec![self.fmt(payload)];
            }
            let mut f = vec![payload.len() as u8];
            f.extend(payload);
            return vec![format!("{hdr}{sp}{}", self.fmt(&pad(f)))];
        }
        let len = payload.len();
        let mut frames = vec![];
        let mut f = vec![0x10 | ((len >> 8) as u8 & 0x0F), (len & 0xFF) as u8];
        f.extend(&payload[..6]);
        frames.push(f);
        for (i, c) in payload[6..].chunks(7).enumerate() {
            let mut f = vec![0x20 | (((i + 1) & 0x0F) as u8)];
            f.extend(c);
            frames.push(pad(f));
        }
        if self.headers {
            frames
                .iter()
                .map(|f| format!("{hdr}{sp}{}", self.fmt(f)))
                .collect()
        } else {
            let mut out = vec![format!("{len:03X}")];
            for (i, f) in frames.iter().enumerate() {
                let body = if i == 0 { &f[2..] } else { &f[1..] };
                out.push(format!("{i:X}:{sp}{}", self.fmt(body)));
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Simulator, cmd: &str) -> String {
        String::from_utf8(s.feed(format!("{cmd}\r").as_bytes())).unwrap()
    }

    #[test]
    fn at_and_echo() {
        let mut s = Simulator::new(SimConfig::new(Scenario::Can11));
        assert!(run(&mut s, "ATZ").contains("ELM327 v1.5"));
        assert_eq!(run(&mut s, "ATE0"), "ATE0\rOK\r\n\r\n>");
        assert_eq!(run(&mut s, "ATL0"), "OK\r\r>");
        assert_eq!(run(&mut s, "ATXYZ"), "?\r\r>");
        assert_eq!(run(&mut s, "ATRV"), "14.1V\r\r>");
        assert_eq!(run(&mut s, "STI"), "?\r\r>");
        run(&mut s, "ATH1");
        let r = run(&mut s, "0100");
        assert!(r.starts_with("SEARCHING...\r7E8 06 41 00 "), "{r}");
        assert!(r.contains("\r7E9 06 41 00 "), "{r}");
        assert_eq!(run(&mut s, "ATDPN"), "A6\r\r>");
        let v = run(&mut s, "0902");
        assert!(v.contains("7E8 10 14 49 02 01"), "{v}");
        assert!(run(&mut s, "0160").contains("7E8 06 41 60"));
        assert!(run(&mut s, "01FF").contains("NO DATA"));
        assert!(run(&mut s, "2701").contains("7F 27 11"));
    }

    #[test]
    fn headers_off_multiframe_format() {
        let mut s = Simulator::new(SimConfig::new(Scenario::Can11));
        run(&mut s, "ATE0");
        let v = run(&mut s, "0902");
        assert!(v.contains("014\r\n0: 49 02 01"), "{v}");
        assert!(v.contains("\r\n2: "), "{v}");
    }

    #[test]
    fn manual_protocol_mismatch_and_no_vehicle() {
        let mut s = Simulator::new(SimConfig::new(Scenario::Iso9141));
        run(&mut s, "ATE0");
        run(&mut s, "ATSP6");
        assert!(run(&mut s, "0100").contains("CAN ERROR"));
        run(&mut s, "ATSP3");
        assert!(run(&mut s, "0100").contains("BUS INIT: ...OK"));
        let mut n = Simulator::new(SimConfig::new(Scenario::NoVehicle));
        assert!(run(&mut n, "0100").contains("UNABLE TO CONNECT"));
    }

    #[test]
    fn timeout_pid_gives_no_prompt() {
        let mut c = SimConfig::new(Scenario::Can11);
        c.timeout_pids = vec![0x0C];
        let mut s = Simulator::new(c);
        run(&mut s, "ATE0");
        run(&mut s, "0100");
        assert_eq!(run(&mut s, "010C"), "");
        assert!(run(&mut s, "010D").ends_with('>'));
    }

    #[test]
    fn clear_needs_engine_off() {
        let mut s = Simulator::new(SimConfig::new(Scenario::Can11));
        run(&mut s, "ATE0");
        run(&mut s, "ATH1");
        assert!(run(&mut s, "04").contains("03 7F 04 22"));
        let mut c = SimConfig::new(Scenario::Can11);
        c.engine_running = false;
        let mut s = Simulator::new(c);
        run(&mut s, "ATE0");
        run(&mut s, "ATH1");
        assert!(run(&mut s, "03").contains("7E8 06 43 02 01 33 04 20 00"));
        assert!(run(&mut s, "04").contains("7E8 01 44"));
        assert!(run(&mut s, "03").contains("7E8 02 43 00"));
        assert!(run(&mut s, "0A").contains("7E8 04 4A 01 04 20"));
    }
}
