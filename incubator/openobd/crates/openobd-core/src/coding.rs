use crate::elm::Elm;
use crate::{now_ms, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const FORMAT: &str = "openobd.coding";
const TESTER: u8 = 0xF1;
const GAP: u32 = 48;
const PAGE_GAP: u32 = 16;

type Values = BTreeMap<(String, String), (Option<String>, String)>;

const BMW_UNITS: [(u8, &str); 132] = [
    (0x00, "JBBF"),
    (0x01, "MRS"),
    (0x02, "SZL"),
    (0x03, "SASL"),
    (0x04, "SASR"),
    (0x05, "STVL/TEFA"),
    (0x06, "STVR/TEBF"),
    (0x07, "SSFA"),
    (0x08, "SSBF"),
    (0x09, "HIM"),
    (0x0A, "SBA"),
    (0x0D, "SSH"),
    (0x0E, "SVT"),
    (0x0F, "QSG"),
    (0x12, "DME/DDE"),
    (0x13, "DME/DDE"),
    (0x14, "CEM"),
    (0x15, "LDM"),
    (0x16, "AFS"),
    (0x17, "EKP"),
    (0x18, "EGS"),
    (0x19, "VGSG"),
    (0x1A, "HCP"),
    (0x1B, "VVT"),
    (0x1C, "LDM/ICM"),
    (0x1D, "TFE"),
    (0x1E, "VVT2"),
    (0x20, "RDC"),
    (0x21, "ACC"),
    (0x22, "ALC"),
    (0x23, "ARS"),
    (0x24, "CVM/CTM"),
    (0x26, "RSE"),
    (0x27, "PGS"),
    (0x28, "APM"),
    (0x29, "DSC"),
    (0x2A, "EMF"),
    (0x30, "EPS"),
    (0x31, "MMC"),
    (0x32, "MMIFGW"),
    (0x34, "MMIF"),
    (0x35, "SVS"),
    (0x36, "TEL/MULF"),
    (0x37, "AMP"),
    (0x38, "EHC"),
    (0x39, "EDC"),
    (0x3A, "KHI"),
    (0x3B, "NAV"),
    (0x3C, "CDC"),
    (0x3D, "HUD"),
    (0x3E, "ADP"),
    (0x3F, "ASK"),
    (0x40, "CAS"),
    (0x41, "DWA"),
    (0x42, "CIM"),
    (0x43, "POW"),
    (0x44, "SHD/MDS"),
    (0x45, "RLS"),
    (0x46, "WIM"),
    (0x47, "ANTTU"),
    (0x48, "VSW"),
    (0x49, "SECU1"),
    (0x4A, "SECU2"),
    (0x4B, "VIDEO"),
    (0x4C, "USB/IPOD"),
    (0x4D, "TMBT"),
    (0x4E, "TMFTH"),
    (0x4F, "EKK"),
    (0x50, "SINE"),
    (0x53, "IBOC"),
    (0x54, "RADIO"),
    (0x55, "ISPB"),
    (0x56, "FZD"),
    (0x57, "NVE"),
    (0x58, "ADPF"),
    (0x59, "ALBV_FA"),
    (0x5A, "ALBV_BF"),
    (0x5B, "DAB"),
    (0x5C, "BEHO"),
    (0x5D, "TLC/KAFAS"),
    (0x5E, "GWS"),
    (0x5F, "FLA"),
    (0x60, "KOMBI"),
    (0x61, "FBI"),
    (0x62, "MOSTGW"),
    (0x63, "MASK/CCC"),
    (0x64, "PDC"),
    (0x65, "BZM/SZM"),
    (0x66, "BZMF"),
    (0x67, "ZBE"),
    (0x68, "ZBEF"),
    (0x69, "FAH"),
    (0x6A, "BFH"),
    (0x6B, "HKL"),
    (0x6C, "KFS"),
    (0x6D, "FAS"),
    (0x6E, "BFS"),
    (0x70, "LM"),
    (0x71, "AHM"),
    (0x72, "FRM"),
    (0x73, "CID"),
    (0x74, "CIDF"),
    (0x75, "CIDF2"),
    (0x77, "RFK"),
    (0x78, "KLIMA"),
    (0x79, "KLIMA2"),
    (0x7A, "SHZH"),
    (0x7D, "FDM_VS"),
    (0x8B, "NVC"),
    (0x90, "VIRTSG90"),
    (0x91, "VIRTSG91"),
    (0x92, "VIRTSG92"),
    (0x93, "VIRTSG93"),
    (0x95, "DSM"),
    (0x96, "MCPA"),
    (0x97, "MCPB"),
    (0x98, "VIRTSG98"),
    (0x99, "EMPI"),
    (0x9A, "BPCM"),
    (0x9B, "VIRTSG9B"),
    (0xA0, "CCC"),
    (0xA1, "SBSL"),
    (0xA2, "SBSR"),
    (0xA4, "SIM"),
    (0xA5, "EDC_VL"),
    (0xA6, "EDC_VR"),
    (0xA7, "EDC_HL"),
    (0xA8, "EDC_HR"),
    (0xA9, "CDCDSP"),
    (0xAB, "MMCDSP"),
    (0xAD, "STVL"),
    (0xAE, "STVR"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    BmwE,
    Kwp,
}

impl Profile {
    pub fn parse(s: &str) -> Option<Profile> {
        match s {
            "bmw_e" => Some(Profile::BmwE),
            "kwp" => Some(Profile::Kwp),
            _ => None,
        }
    }

    pub fn detect(vin: Option<&str>, protocol: u8) -> Option<Profile> {
        const BMW: [&str; 7] = ["WBA", "WBS", "WBX", "WBY", "5UX", "5YM", "4US"];
        let bmw = vin.is_some_and(|v| BMW.iter().any(|p| v.starts_with(p)));
        match protocol {
            6 if bmw => Some(Profile::BmwE),
            4 | 5 => Some(Profile::Kwp),
            _ => None,
        }
    }

    pub fn fits(self, protocol: u8) -> bool {
        match self {
            Profile::BmwE => protocol == 6,
            Profile::Kwp => protocol == 4 || protocol == 5,
        }
    }
}

pub fn unit_name(p: Profile, addr: u8) -> Option<&'static str> {
    if p == Profile::Kwp {
        return None;
    }
    BMW_UNITS.iter().find(|u| u.0 == addr).map(|u| u.1)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    pub addr: String,
    pub name: Option<String>,
    pub ident: Vec<Item>,
    pub coding: Vec<Item>,
    pub scanned: Option<String>,
    pub refused: Option<String>,
    pub gaps: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Data(Vec<u8>),
    Refused(u8),
    Silent,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Progress {
    pub kind: String,
    pub running: bool,
    pub phase: String,
    pub done: u32,
    pub total: u32,
    pub unit: Option<String>,
    pub units: u32,
    pub values: u32,
    pub result: Option<i64>,
    pub complete: bool,
    pub error: Option<Value>,
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

fn line_bytes(l: &str, header: usize) -> Option<(String, Vec<u8>)> {
    let h: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    if h.len() < header || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let (hd, rest) = h.split_at(header);
    if !rest.len().is_multiple_of(2) {
        return None;
    }
    let b = (0..rest.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&rest[i..i + 2], 16).ok())
        .collect();
    Some((hd.to_ascii_uppercase(), b))
}

pub fn parse_bmw(lines: &[String], addr: u8) -> Vec<Vec<u8>> {
    let want = format!("6{addr:02X}");
    let mut out = vec![];
    let mut part: Option<(usize, u8, Vec<u8>)> = None;
    for l in lines {
        let Some((hd, f)) = line_bytes(l, 3) else {
            continue;
        };
        if hd != want || f.len() < 3 || f[0] != TESTER {
            continue;
        }
        let pci = f[1];
        match pci >> 4 {
            0 => {
                let n = (pci & 0x0F) as usize;
                if n > 0 && f.len() >= 2 + n {
                    out.push(f[2..2 + n].to_vec());
                }
            }
            1 => {
                let n = (((pci & 0x0F) as usize) << 8) | f[2] as usize;
                part = Some((n, 1, f[3..].to_vec()));
            }
            2 => {
                let Some((n, next, mut buf)) = part.take() else {
                    continue;
                };
                if pci & 0x0F != next {
                    continue;
                }
                buf.extend_from_slice(&f[2..]);
                if buf.len() >= n {
                    buf.truncate(n);
                    out.push(buf);
                } else {
                    part = Some((n, (next + 1) & 0x0F, buf));
                }
            }
            _ => {}
        }
    }
    out
}

pub fn parse_kwp(lines: &[String], addr: u8) -> Vec<Vec<u8>> {
    let mut out = vec![];
    for l in lines {
        let Some((_, b)) = line_bytes(l, 0) else {
            continue;
        };
        if b.len() < 5 || b[0] & 0x80 == 0 || b[1] != TESTER || b[2] != addr {
            continue;
        }
        let sum = b[..b.len() - 1].iter().fold(0u8, |a, x| a.wrapping_add(*x));
        let (start, n) = match b[0] & 0x3F {
            0 => (4, b[3] as usize),
            n => (3, n as usize),
        };
        if sum == b[b.len() - 1] && n > 0 && b.len() == start + n + 1 {
            out.push(b[start..start + n].to_vec());
        }
    }
    out
}

pub fn pick(msgs: &[Vec<u8>], req: &[u8]) -> Option<Reply> {
    // 18: Antwort wiederholt nur den Dienst
    let echo = if req[0] == 0x18 { 1 } else { req.len() };
    for m in msgs {
        if m[0] == req[0] + 0x40 && m.len() >= echo && m[1..echo] == req[1..echo] {
            return Some(Reply::Data(m[echo..].to_vec()));
        }
    }
    msgs.iter()
        .rev()
        .find(|m| m.len() >= 3 && m[0] == 0x7F && m[1] == req[0])
        .map(|m| Reply::Refused(m[2]))
}

pub struct Session {
    pub profile: Profile,
    target: Option<u8>,
}

impl Session {
    pub fn open(elm: &mut Elm, profile: Profile) -> Result<Session> {
        elm.read_ok("ATAL")?;
        if profile == Profile::BmwE {
            for c in ["ATSH6F1", "ATCF600", "ATCM700", "ATFCSH6F1"] {
                elm.read_ok(c)?;
            }
            // Rahmenlänge variabel, sonst Standardprotokoll 6
            if elm.read_ok("ATPBC101").is_ok() {
                elm.read_ok("ATSPB")?;
            }
        }
        Ok(Session {
            profile,
            target: None,
        })
    }

    fn select(&mut self, elm: &mut Elm, addr: u8) -> Result<()> {
        if self.target == Some(addr) {
            return Ok(());
        }
        self.target = None;
        match self.profile {
            Profile::BmwE => {
                elm.read_ok(&format!("ATFCSD{addr:02X}300000"))?;
                elm.read_ok("ATFCSM1")?;
                elm.read_ok(&format!("ATCEA{addr:02X}"))?;
            }
            Profile::Kwp => elm.read_ok(&format!("ATSH82{addr:02X}F1"))?,
        }
        self.target = Some(addr);
        Ok(())
    }

    pub fn ask(&mut self, elm: &mut Elm, addr: u8, req: &[u8]) -> Result<Reply> {
        self.select(elm, addr)?;
        let mut last = Reply::Silent;
        for _ in 0..4 {
            let lines = elm.read_request(&hex(req))?;
            let msgs = match self.profile {
                Profile::BmwE => parse_bmw(&lines, addr),
                Profile::Kwp => parse_kwp(&lines, addr),
            };
            match pick(&msgs, req) {
                Some(Reply::Refused(n)) if n == 0x78 || n == 0x21 => {
                    last = Reply::Refused(n);
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Some(r) => return Ok(r),
                None if lines.iter().any(|l| !l.eq_ignore_ascii_case("NO DATA")) => {
                    last = Reply::Silent;
                }
                None => return Ok(Reply::Silent),
            }
        }
        Ok(last)
    }
}

pub struct Plan {
    pub profile: Profile,
    pub deep: bool,
    pub kwp_units: Vec<u8>,
}

pub type Step<'a> = dyn FnMut(&mut dyn FnMut(&mut Elm) -> Result<Reply>) -> Result<Reply> + 'a;

pub fn find_units(
    plan: &Plan,
    session: &mut Session,
    step: &mut Step,
    report: &mut dyn FnMut(&Progress) -> bool,
    p: &mut Progress,
    units: &mut Vec<Unit>,
) -> Result<bool> {
    let addrs: Vec<u8> = match plan.profile {
        Profile::BmwE => (0x00..=0xDE).collect(),
        Profile::Kwp => plan.kwp_units.clone(),
    };
    p.running = true;
    p.phase = "units".into();
    p.total = addrs.len() as u32;
    for a in addrs {
        p.unit = Some(format!("{a:02X}"));
        if !report(p) {
            return Ok(false);
        }
        let r = step(&mut |e| session.ask(e, a, &[0x1A, 0x80]))?;
        p.done += 1;
        if r == Reply::Silent {
            continue;
        }
        let mut u = Unit {
            addr: format!("{a:02X}"),
            name: unit_name(plan.profile, a).map(String::from),
            ident: vec![],
            coding: vec![],
            scanned: None,
            refused: None,
            gaps: 0,
        };
        if let Reply::Data(d) = &r {
            u.ident.push(Item {
                id: "1A80".into(),
                data: hex(d),
            });
        }
        units.push(u);
        p.units = units.len() as u32;
    }
    Ok(true)
}

// Liest nur: 1A, 21, 22
pub fn read_all(
    plan: &Plan,
    session: &mut Session,
    step: &mut Step,
    report: &mut dyn FnMut(&Progress) -> bool,
    p: &mut Progress,
    units: &mut Vec<Unit>,
) -> Result<bool> {
    if !find_units(plan, session, step, report, p, units)? {
        return Ok(false);
    }
    let groups: Vec<(u8, u32, u32, u32)> = match plan.profile {
        Profile::BmwE if plan.deep => vec![(0x22, 0x3000, 0x3EFF, u32::MAX)],
        Profile::BmwE => (0x30..=0x3E)
            .map(|p| {
                let gap = if p == 0x30 { GAP } else { PAGE_GAP };
                (0x22, p << 8, (p << 8) | 0xFF, gap)
            })
            .collect(),
        Profile::Kwp => vec![(0x1A, 0x81, 0x9F, 32), (0x21, 0x80, 0xBF, 64)],
    };
    let per: u32 = groups.iter().map(|g| g.2 - g.1 + 1).sum();
    p.phase = "values".into();
    p.done = 0;
    p.total = per * units.len() as u32;
    for (i, u) in units.iter_mut().enumerate() {
        let addr = u8::from_str_radix(&u.addr, 16).unwrap_or(0);
        p.unit = Some(u.addr.clone());
        if plan.profile == Profile::BmwE {
            for req in [
                &[0x1A, 0x9B][..],
                &[0x22, 0x3F, 0xFF],
                &[0x22, 0xF1, 0x50],
                &[0x22, 0xF1, 0x01],
            ] {
                if !report(p) {
                    return Ok(false);
                }
                if let Reply::Data(d) = step(&mut |e| session.ask(e, addr, req))? {
                    u.ident.push(Item {
                        id: hex(req),
                        data: hex(&d),
                    });
                }
            }
        }
        let mut ranges = vec![];
        let mut dead = None;
        for &(sid, from, to, gap) in &groups {
            if dead == Some(sid) {
                continue;
            }
            let mut miss = 0;
            let mut silent = 0;
            let mut last = from;
            let width = if sid == 0x22 { 4 } else { 2 };
            for id in from..=to {
                if !report(p) {
                    return Ok(false);
                }
                let req = if sid == 0x22 {
                    vec![sid, (id >> 8) as u8, id as u8]
                } else {
                    vec![sid, id as u8]
                };
                last = id;
                p.done += 1;
                match step(&mut |e| session.ask(e, addr, &req))? {
                    Reply::Data(d) => {
                        miss = 0;
                        silent = 0;
                        p.values += 1;
                        let it = Item {
                            id: hex(&req),
                            data: hex(&d),
                        };
                        if sid == 0x1A {
                            u.ident.push(it);
                        } else {
                            u.coding.push(it);
                        }
                    }
                    Reply::Refused(n) => {
                        miss += 1;
                        silent = 0;
                        if n == 0x33 {
                            u.refused = Some("33".into());
                        }
                        if matches!(n, 0x11 | 0x7F | 0x80) {
                            u.refused = Some(format!("{n:02X}"));
                            dead = Some(sid);
                            break;
                        }
                        if matches!(n, 0x21 | 0x78) {
                            u.gaps += 1;
                        }
                    }
                    Reply::Silent => {
                        u.gaps += 1;
                        silent += 1;
                        if silent >= 5 {
                            dead = Some(sid);
                            break;
                        }
                    }
                }
                if miss >= gap {
                    break;
                }
            }
            ranges.push(format!("{sid:02X} {from:0width$X}-{last:0width$X}"));
        }
        u.scanned = Some(ranges.join(", "));
        p.done = per * (i as u32 + 1);
    }
    Ok(report(p))
}

pub fn body(
    plan: &Plan,
    vin: Option<&str>,
    source: &Value,
    complete: bool,
    units: &[Unit],
) -> Value {
    json!({
        "format": FORMAT,
        "version": 1,
        "created": now_ms(),
        "vin": vin,
        "profile": plan.profile,
        "deep": plan.deep,
        "complete": complete,
        "source": source,
        "simulated": source["simulated"],
        "units": units,
    })
}

pub fn diff(a: &Value, b: &Value) -> Result<Value> {
    let flat = |v: &Value| -> Result<Values> {
        let units: Vec<Unit> = serde_json::from_value(v["units"].clone())
            .map_err(|e| Error::new("db", e.to_string()).with("detail", e.to_string()))?;
        Ok(units
            .into_iter()
            .flat_map(|u| {
                let (addr, name) = (u.addr, u.name);
                u.ident
                    .into_iter()
                    .chain(u.coding)
                    .map(move |i| ((addr.clone(), i.id), (name.clone(), i.data)))
            })
            .collect())
    };
    let (fa, fb) = (flat(a)?, flat(b)?);
    let mut rows = vec![];
    let mut same = 0;
    let keys: std::collections::BTreeSet<_> = fa.keys().chain(fb.keys()).collect();
    for k in keys {
        let (x, y) = (fa.get(k), fb.get(k));
        if x.map(|v| &v.1) == y.map(|v| &v.1) {
            same += 1;
            continue;
        }
        rows.push(json!({
            "addr": k.0,
            "id": k.1,
            "name": x.or(y).and_then(|v| v.0.clone()),
            "a": x.map(|v| &v.1),
            "b": y.map(|v| &v.1),
        }));
    }
    Ok(json!({ "same": same, "rows": rows, "same_vin": a["vin"] == b["vin"] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn bmw_frames() {
        let m = parse_bmw(
            &l(&[
                "612 F1 03 7F 22 78",
                "672 F1 10 0A 62 30 00 01 02",
                "672 F1 21 03 04 05 06 07 FF",
                "640 F1 02 5A 80 00 00 00 00",
            ]),
            0x72,
        );
        assert_eq!(m, vec![vec![0x62, 0x30, 0, 1, 2, 3, 4, 5, 6, 7]]);
        assert_eq!(
            pick(&m, &[0x22, 0x30, 0x00]),
            Some(Reply::Data(vec![1, 2, 3, 4, 5, 6, 7]))
        );
        assert_eq!(pick(&m, &[0x22, 0x30, 0x01]), None);
        assert!(parse_bmw(
            &l(&["672 F1 10 0E 62 30 00 01 02", "672 F1 22 03 04 05 06 07 08"]),
            0x72
        )
        .is_empty());
    }

    #[test]
    fn pending_is_not_final() {
        let m = vec![vec![0x7F, 0x22, 0x78], vec![0x62, 0x30, 0x00, 0xAA]];
        assert_eq!(pick(&m, &[0x22, 0x30, 0x00]), Some(Reply::Data(vec![0xAA])));
        assert_eq!(
            pick(&m[..1], &[0x22, 0x30, 0x00]),
            Some(Reply::Refused(0x78))
        );
    }

    #[test]
    fn kwp_frames() {
        assert_eq!(
            parse_kwp(&l(&["83 F1 10 5A 80 11 6F", "83 F1 10 5A 80 11 00"]), 0x10),
            vec![vec![0x5A, 0x80, 0x11]]
        );
        assert_eq!(
            parse_kwp(&l(&["80 F1 10 03 5A 80 11 6F"]), 0x10),
            vec![vec![0x5A, 0x80, 0x11]]
        );
    }

    #[test]
    fn detect_profile() {
        assert_eq!(
            Profile::detect(Some("WBAFE41000L000001"), 6),
            Some(Profile::BmwE)
        );
        assert_eq!(Profile::detect(Some("WBAFE41000L000001"), 3), None);
        assert_eq!(Profile::detect(None, 4), Some(Profile::Kwp));
        assert_eq!(Profile::detect(Some("VF32CRFNF00000001"), 6), None);
    }

    #[test]
    fn compare() {
        let u = |d: &str| json!({ "vin": "X", "units": [{ "addr": "72", "name": "FRM", "ident": [], "coding": [{ "id": "223000", "data": d }, { "id": "223001", "data": "00" }], "scanned": null, "refused": null, "gaps": 0 }] });
        let d = diff(&u("01"), &u("02")).unwrap();
        assert_eq!(d["same"], 1);
        assert_eq!(d["rows"][0]["a"], "01");
        assert_eq!(d["rows"][0]["b"], "02");
        assert_eq!(d["same_vin"], true);
    }
}
