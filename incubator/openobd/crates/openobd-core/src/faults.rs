use crate::coding::{hex, unit_name, Plan, Progress, Reply, Session, Step, Unit};
use crate::{now_ms, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const FORMAT: &str = "openobd.faults";
pub const REQUEST: [u8; 4] = [0x18, 0x02, 0xFF, 0xFF];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fault {
    pub code: String,
    pub status: String,
    pub state: String,
    pub symptom: Option<String>,
    pub tested: bool,
    pub lamp: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaultUnit {
    pub addr: String,
    pub name: Option<String>,
    pub result: String,
    pub detail: Option<String>,
    pub faults: Vec<Fault>,
}

// Statusbyte nach ISO 14230-3
pub fn fault(hi: u8, lo: u8, st: u8) -> Fault {
    Fault {
        code: format!("{hi:02X}{lo:02X}"),
        status: format!("{st:02X}"),
        state: ["none", "stored", "pending", "active"][((st >> 5) & 3) as usize].into(),
        symptom: match st & 0x0F {
            1 => Some("above"),
            2 => Some("below"),
            4 => Some("no_signal"),
            8 => Some("implausible"),
            _ => None,
        }
        .map(String::from),
        tested: st & 0x10 == 0,
        lamp: st & 0x80 != 0,
    }
}

pub fn parse(d: &[u8]) -> Option<Vec<Fault>> {
    let (n, rest) = d.split_first()?;
    if rest.len() != *n as usize * 3 {
        return None;
    }
    Some(
        rest.as_chunks::<3>()
            .0
            .iter()
            .map(|c| fault(c[0], c[1], c[2]))
            .collect(),
    )
}

pub fn read(
    plan: &Plan,
    session: &mut Session,
    step: &mut Step,
    report: &mut dyn FnMut(&Progress) -> bool,
    p: &mut Progress,
    found: &[Unit],
    out: &mut Vec<FaultUnit>,
) -> Result<bool> {
    p.phase = "faults".into();
    p.done = 0;
    p.total = found.len() as u32;
    for u in found {
        p.unit = Some(u.addr.clone());
        if !report(p) {
            return Ok(false);
        }
        let addr = u8::from_str_radix(&u.addr, 16).unwrap_or(0);
        let (result, detail, faults) = match step(&mut |e| session.ask(e, addr, &REQUEST))? {
            Reply::Data(d) => match parse(&d) {
                Some(f) => ("ok", None, f),
                None => ("invalid", Some(hex(&d)), vec![]),
            },
            Reply::Refused(n) => ("refused", Some(format!("{n:02X}")), vec![]),
            Reply::Silent => ("silent", None, vec![]),
        };
        p.values += faults.len() as u32;
        p.done += 1;
        out.push(FaultUnit {
            addr: u.addr.clone(),
            name: unit_name(plan.profile, addr).map(String::from),
            result: result.into(),
            detail,
            faults,
        });
    }
    Ok(report(p))
}

pub fn body(vin: Option<&str>, source: &Value, complete: bool, units: &[FaultUnit]) -> Value {
    json!({
        "format": FORMAT,
        "version": 1,
        "created": now_ms(),
        "vin": vin,
        "complete": complete,
        "source": source,
        "simulated": source["simulated"],
        "units": units,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_byte() {
        let f = fault(0x9C, 0xAC, 0xE4);
        assert_eq!((f.code.as_str(), f.state.as_str()), ("9CAC", "active"));
        assert_eq!(f.symptom.as_deref(), Some("no_signal"));
        assert!(f.lamp && f.tested);
        let f = fault(0x9C, 0xA8, 0x30);
        assert_eq!((f.state.as_str(), f.symptom), ("stored", None));
        assert!(!f.lamp && !f.tested);
        assert_eq!(fault(1, 2, 0x41).state, "pending");
        assert_eq!(fault(1, 2, 0x02).state, "none");
    }

    #[test]
    fn list_length_must_match() {
        assert_eq!(parse(&[0]), Some(vec![]));
        assert_eq!(parse(&[1, 0x9C, 0xAC, 0x64]).unwrap().len(), 1);
        for bad in [
            &[][..],
            &[1],
            &[2, 0x9C, 0xAC, 0x64],
            &[0, 0x9C],
            &[1, 1, 2, 3, 4],
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }
}
