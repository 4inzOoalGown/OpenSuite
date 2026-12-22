use crate::link::Link;
use crate::{now_ms, Error, Result};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

pub const PROTOCOLS: [(u8, &str); 9] = [
    (1, "SAE J1850 PWM (41.6 kbaud)"),
    (2, "SAE J1850 VPW (10.4 kbaud)"),
    (3, "ISO 9141-2 (5 baud init, 10.4 kbaud)"),
    (4, "ISO 14230-4 KWP (5 baud init, 10.4 kbaud)"),
    (5, "ISO 14230-4 KWP (fast init, 10.4 kbaud)"),
    (6, "ISO 15765-4 CAN (11 bit ID, 500 kbaud)"),
    (7, "ISO 15765-4 CAN (29 bit ID, 500 kbaud)"),
    (8, "ISO 15765-4 CAN (11 bit ID, 250 kbaud)"),
    (9, "ISO 15765-4 CAN (29 bit ID, 250 kbaud)"),
];

pub const INIT_COMMANDS: [&str; 5] = ["ATE0", "ATL0", "ATS1", "ATH1", "ATAT1"];

pub fn protocol_name(p: u8) -> &'static str {
    PROTOCOLS
        .iter()
        .find(|x| x.0 == p)
        .map(|x| x.1)
        .unwrap_or("unknown")
}

pub fn is_can(p: u8) -> bool {
    (6..=9).contains(&p)
}

pub const READ_MODES: [u8; 6] = [0x01, 0x02, 0x03, 0x07, 0x09, 0x0A];

pub fn allowed(cmd: &str, clear_confirmed: bool) -> bool {
    let c = cmd.trim().to_ascii_uppercase();
    if c.is_empty() || c.len() > 12 {
        return false;
    }
    if let Some(rest) = c.strip_prefix("ATSP") {
        return rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit();
    }
    if let Some(rest) = c.strip_prefix("ATST") {
        return rest.len() == 2 && rest.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if c.starts_with("AT") || c.starts_with("ST") {
        return matches!(
            c.as_str(),
            "ATZ"
                | "ATE0"
                | "ATL0"
                | "ATS1"
                | "ATH1"
                | "ATAT1"
                | "ATI"
                | "AT@1"
                | "ATRV"
                | "ATDPN"
                | "ATDP"
                | "STI"
        );
    }
    if !c.len().is_multiple_of(2) || !c.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    let bytes: Vec<u8> = (0..c.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0xFF))
        .collect();
    match (bytes[0], bytes.len()) {
        (0x01, 2) | (0x09, 2) | (0x02, 3) => true,
        (0x03 | 0x07 | 0x0A, 1) => true,
        (0x04, 1) => clear_confirmed,
        _ => false,
    }
}

fn hex_len(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn allowed_read(cmd: &str) -> bool {
    if matches!(
        cmd,
        "ATAL" | "ATSH6F1" | "ATCF600" | "ATCM700" | "ATFCSH6F1" | "ATFCSM1" | "ATPBC101" | "ATSPB"
    ) {
        return true;
    }
    if let Some(r) = cmd.strip_prefix("ATCEA") {
        return hex_len(r, 2);
    }
    if let Some(r) = cmd.strip_prefix("ATFCSD") {
        return hex_len(r, 8) && r.ends_with("300000");
    }
    if let Some(r) = cmd.strip_prefix("ATSH82") {
        return hex_len(r, 4) && r.ends_with("F1");
    }
    match cmd.get(..2) {
        Some("1A" | "21") => hex_len(cmd, 4),
        Some("22") => hex_len(cmd, 6),
        Some("18") => cmd == "1802FFFF",
        _ => false,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Trace {
    pub t: i64,
    pub dir: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Msg {
    pub ecu: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdapterInfo {
    pub id: String,
    pub device: Option<String>,
    pub stn: Option<String>,
    pub voltage: Option<f64>,
    pub protocol: u8,
    pub protocol_name: String,
    pub auto: bool,
    pub ecus: Vec<String>,
}

pub struct Elm {
    link: Box<dyn Link>,
    pub timeout: Duration,
    pub protocol: u8,
    pub trace: VecDeque<Trace>,
    pub requests: u64,
    pub timeouts: u64,
}

fn link_err(e: std::io::Error) -> Error {
    Error::new("link", format!("adapter connection failed: {e}")).with("detail", e.to_string())
}

fn is_info(l: &str) -> bool {
    let u = l.to_ascii_uppercase();
    u.starts_with("SEARCHING") || (u.starts_with("BUS INIT") && !u.contains("ERROR")) || u == "OK"
}

pub fn classify(lines: &[String]) -> Option<Error> {
    for l in lines {
        let u = l.trim().to_ascii_uppercase();
        let code = match u.as_str() {
            "?" => "unknown_command",
            "UNABLE TO CONNECT" => "no_vehicle",
            "CAN ERROR" | "BUS ERROR" | "BUS BUSY" | "FB ERROR" => "bus_error",
            "DATA ERROR" | "<DATA ERROR" | "<RX ERROR" | "RX ERROR" | "BUFFER FULL" | "STOPPED"
            | "LV RESET" | "ACT ALERT" | "ERROR" => "adapter_error",
            _ if u.starts_with("BUS INIT") && u.contains("ERROR") => "bus_error",
            _ if u.starts_with("ERR") && u.len() <= 6 => "adapter_error",
            _ => continue,
        };
        return Some(Error::new(code, format!("adapter reported {u}")).with("text", u));
    }
    None
}

fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

pub fn parse_frames(lines: &[String], protocol: u8) -> (Vec<Msg>, usize) {
    let mut out = Vec::new();
    let mut bad = 0;
    let mut partial: BTreeMap<String, (usize, Vec<u8>)> = BTreeMap::new();
    for l in lines {
        if is_info(l) || l.eq_ignore_ascii_case("NO DATA") {
            continue;
        }
        let hex: String = l.chars().filter(|c| !c.is_whitespace()).collect();
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            bad += 1;
            continue;
        }
        if is_can(protocol) {
            let hl = if protocol == 6 || protocol == 8 { 3 } else { 8 };
            if hex.len() < hl + 2 {
                bad += 1;
                continue;
            }
            let (hdr, rest) = hex.split_at(hl);
            let Some(frame) = hex_bytes(rest) else {
                bad += 1;
                continue;
            };
            let hdr = hdr.to_ascii_uppercase();
            match frame[0] >> 4 {
                0 => {
                    let n = (frame[0] & 0x0F) as usize;
                    if n == 0 || frame.len() < 1 + n {
                        bad += 1;
                        continue;
                    }
                    out.push(Msg {
                        ecu: hdr,
                        data: frame[1..1 + n].to_vec(),
                    });
                }
                1 if frame.len() >= 2 => {
                    let n = (((frame[0] & 0x0F) as usize) << 8) | frame[1] as usize;
                    partial.insert(hdr, (n, frame[2..].to_vec()));
                }
                2 => {
                    if let Some((n, mut buf)) = partial.remove(&hdr) {
                        buf.extend_from_slice(&frame[1..]);
                        if buf.len() >= n {
                            buf.truncate(n);
                            out.push(Msg {
                                ecu: hdr,
                                data: buf,
                            });
                        } else {
                            partial.insert(hdr, (n, buf));
                        }
                    } else {
                        bad += 1;
                    }
                }
                _ => {}
            }
        } else {
            let Some(b) = hex_bytes(&hex) else {
                bad += 1;
                continue;
            };
            if b.len() < 5 {
                bad += 1;
                continue;
            }
            let sum = b[..b.len() - 1].iter().fold(0u8, |a, x| a.wrapping_add(*x));
            if sum != b[b.len() - 1] {
                bad += 1;
                continue;
            }
            out.push(Msg {
                ecu: format!("{:02X}", b[2]),
                data: b[3..b.len() - 1].to_vec(),
            });
        }
    }
    bad += partial.len();
    (out, bad)
}

impl Elm {
    pub fn new(link: Box<dyn Link>, timeout: Duration) -> Elm {
        Elm {
            link,
            timeout,
            protocol: 0,
            trace: VecDeque::new(),
            requests: 0,
            timeouts: 0,
        }
    }

    pub fn label(&self) -> String {
        self.link.label()
    }

    fn push_trace(&mut self, dir: &'static str, text: String) {
        if self.trace.len() >= 500 {
            self.trace.pop_front();
        }
        self.trace.push_back(Trace {
            t: now_ms(),
            dir,
            text,
        });
    }

    fn drain(&mut self) {
        let mut buf = [0u8; 256];
        for _ in 0..8 {
            match self.link.recv(&mut buf, Duration::from_millis(1)) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }

    pub fn exchange(
        &mut self,
        cmd: &str,
        timeout: Duration,
        clear_confirmed: bool,
    ) -> Result<Vec<String>> {
        if !allowed(cmd, clear_confirmed) {
            return Err(
                Error::new("not_allowed", format!("{cmd} is not an allowed command"))
                    .with("command", cmd),
            );
        }
        self.transfer(cmd, timeout)
    }

    fn read_exchange(&mut self, cmd: &str) -> Result<Vec<String>> {
        if !allowed_read(cmd) {
            return Err(
                Error::new("not_allowed", format!("{cmd} is not an allowed command"))
                    .with("command", cmd),
            );
        }
        self.transfer(cmd, self.timeout)
    }

    pub fn read_ok(&mut self, cmd: &str) -> Result<()> {
        let l = self.read_exchange(cmd)?;
        if l.iter().any(|x| x.eq_ignore_ascii_case("OK")) {
            return Ok(());
        }
        Err(Error::new(
            "coding_adapter",
            format!("the adapter does not support {cmd}"),
        )
        .with("command", cmd))
    }

    pub fn read_request(&mut self, cmd: &str) -> Result<Vec<String>> {
        let lines = self.read_exchange(cmd)?;
        match classify(&lines) {
            Some(e) if e.code != "adapter_error" => Err(e.with("command", cmd)),
            _ => Ok(lines),
        }
    }

    fn transfer(&mut self, cmd: &str, timeout: Duration) -> Result<Vec<String>> {
        self.drain();
        self.requests += 1;
        self.push_trace("tx", cmd.to_string());
        self.link
            .send(format!("{cmd}\r").as_bytes())
            .map_err(link_err)?;
        let deadline = Instant::now() + timeout;
        let mut acc: Vec<u8> = Vec::new();
        let mut buf = [0u8; 512];
        loop {
            if let Some(p) = acc.iter().position(|&b| b == b'>') {
                acc.truncate(p);
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                self.timeouts += 1;
                let partial = String::from_utf8_lossy(&acc).replace(['\r', '\n'], " ");
                self.push_trace("rx", format!("(timeout) {}", partial.trim()));
                return Err(Error::new(
                    "timeout",
                    format!("no answer to {cmd} within {} ms", timeout.as_millis()),
                )
                .with("command", cmd)
                .with("ms", timeout.as_millis() as u64));
            }
            let n = self.link.recv(&mut buf, deadline - now).map_err(link_err)?;
            acc.extend_from_slice(&buf[..n]);
            if acc.len() > 64 * 1024 {
                return Err(Error::new("adapter_error", "answer longer than 64 KiB")
                    .with("text", "overflow"));
            }
        }
        let text = String::from_utf8_lossy(&acc).replace('\0', "");
        let mut lines: Vec<String> = text
            .split(['\r', '\n'])
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        let norm = |s: &str| {
            s.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
                .to_ascii_uppercase()
        };
        if lines.first().is_some_and(|l| norm(l) == norm(cmd)) {
            lines.remove(0);
        }
        self.push_trace("rx", lines.join(" | "));
        Ok(lines)
    }

    fn at(&mut self, cmd: &str) -> Result<Vec<String>> {
        self.exchange(cmd, self.timeout, false)
    }

    fn at_ok(&mut self, cmd: &str) -> Result<()> {
        let l = self.at(cmd)?;
        if l.iter().any(|x| x.eq_ignore_ascii_case("OK")) {
            Ok(())
        } else {
            Err(Error::new(
                "adapter_error",
                format!("{cmd} was not accepted: {}", l.join(" ")),
            )
            .with("text", l.join(" ")))
        }
    }

    pub fn init(&mut self, protocol: u8) -> Result<AdapterInfo> {
        if protocol > 9 {
            return Err(Error::invalid(
                "protocol",
                "protocol must be 0 (automatic) or 1 to 9",
            ));
        }
        let reset = self.exchange("ATZ", self.timeout.max(Duration::from_secs(3)), false)?;
        let id = reset
            .iter()
            .find(|l| {
                let u = l.to_ascii_uppercase();
                u.contains("ELM") || u.contains("STN") || u.contains("OBDLINK")
            })
            .cloned()
            .ok_or_else(|| {
                Error::new(
                    "not_elm",
                    "the device did not identify as an ELM327-compatible adapter",
                )
                .with("text", reset.join(" "))
            })?;
        for c in INIT_COMMANDS {
            self.at_ok(c)?;
        }
        self.at_ok(&format!("ATSP{protocol}"))?;
        let device = self
            .at("AT@1")
            .ok()
            .and_then(|l| l.first().cloned())
            .filter(|x| x != "?");
        let stn = self
            .at("STI")
            .ok()
            .and_then(|l| l.first().cloned())
            .filter(|x| x != "?");
        let voltage = self
            .at("ATRV")
            .ok()
            .and_then(|l| l.first().cloned())
            .and_then(|v| v.trim_end_matches(['V', 'v']).trim().parse::<f64>().ok());
        let first = self.exchange("0100", self.timeout.max(Duration::from_secs(10)), false)?;
        if let Some(e) = classify(&first) {
            return Err(e);
        }
        if first.iter().any(|l| l.eq_ignore_ascii_case("NO DATA"))
            && first
                .iter()
                .all(|l| is_info(l) || l.eq_ignore_ascii_case("NO DATA"))
        {
            return Err(
                Error::new("no_vehicle", "no control unit answered").with("text", "NO DATA")
            );
        }
        let dp = self.at("ATDPN")?;
        let dpn = dp.first().cloned().unwrap_or_default().to_ascii_uppercase();
        let auto = dpn.starts_with('A');
        let p = dpn.trim_start_matches('A');
        self.protocol = u8::from_str_radix(p, 16)
            .ok()
            .filter(|x| (1..=9).contains(x))
            .ok_or_else(|| {
                Error::new("adapter_error", format!("unexpected protocol number {dpn}"))
                    .with("text", dpn.clone())
            })?;
        let (msgs, _) = parse_frames(&first, self.protocol);
        let mut ecus: Vec<String> = msgs
            .iter()
            .filter(|m| m.data.first() == Some(&0x41))
            .map(|m| m.ecu.clone())
            .collect();
        ecus.sort();
        ecus.dedup();
        if ecus.is_empty() {
            return Err(
                Error::new("no_vehicle", "no control unit answered with valid data")
                    .with("text", first.join(" ")),
            );
        }
        Ok(AdapterInfo {
            id,
            device,
            stn,
            voltage,
            protocol: self.protocol,
            protocol_name: protocol_name(self.protocol).into(),
            auto: auto || protocol == 0,
            ecus,
        })
    }

    pub fn voltage(&mut self) -> Option<f64> {
        self.at("ATRV")
            .ok()
            .and_then(|l| l.first().cloned())
            .and_then(|v| v.trim_end_matches(['V', 'v']).trim().parse::<f64>().ok())
    }

    fn request(&mut self, req: &[u8], clear_confirmed: bool) -> Result<Vec<Msg>> {
        let cmd: String = req.iter().map(|b| format!("{b:02X}")).collect();
        let lines = self.exchange(&cmd, self.timeout, clear_confirmed)?;
        if let Some(e) = classify(&lines) {
            return Err(e.with("command", cmd));
        }
        let (msgs, _) = parse_frames(&lines, self.protocol);
        Ok(msgs)
    }

    pub fn obd(&mut self, req: &[u8]) -> Result<Vec<Msg>> {
        self.request(req, false)
    }

    pub fn clear_dtcs_confirmed(&mut self) -> Result<Vec<Msg>> {
        self.request(&[0x04], true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn allowlist() {
        for ok in [
            "ATZ", "ATE0", "ATSP0", "ATSP6", "ATST32", "0100", "010C", "020200", "03", "07", "0A",
            "0902", "STI", "atrv",
        ] {
            assert!(allowed(ok, false), "{ok}");
        }
        for no in [
            "04",
            "0101FF",
            "2701",
            "2E1234",
            "3E00",
            "ATMA",
            "ATSPA",
            "ATWS",
            "ATPP",
            "0102030405",
            "10",
            "14",
            "19",
            "22F190",
            "31",
            "ATSH7E0",
            "STPX",
            "x",
            "",
            "01",
            "0902FF",
        ] {
            assert!(!allowed(no, false), "{no}");
        }
        assert!(allowed("04", true));
        assert!(!allowed("2701", true));
    }

    #[test]
    fn allowlist_coding_is_read_only() {
        for ok in [
            "1A80",
            "2180",
            "223000",
            "ATCEA72",
            "ATFCSD72300000",
            "ATSH8210F1",
            "ATSPB",
            "1802FFFF",
        ] {
            assert!(allowed_read(ok), "{ok}");
            assert!(!allowed(ok, true), "{ok}");
        }
        for sid in 0u16..=0xFF {
            if matches!(sid, 0x1A | 0x21 | 0x22) {
                continue;
            }
            for tail in ["", "01", "3000", "300001", "30000102"] {
                assert!(
                    !allowed_read(&format!("{sid:02X}{tail}")),
                    "{sid:02X}{tail}"
                );
            }
        }
        for no in [
            "22300001",
            "1800FFFF",
            "1802FF00",
            "1802FFFF00",
            "14FFFF",
            "1A8001",
            "ATSH7E0",
            "ATSH8210F2",
            "ATFCSD7230000",
            "ATMA",
            "ATPP",
            "ATZ",
            "",
            "ä",
        ] {
            assert!(!allowed_read(no), "{no}");
        }
    }

    #[test]
    fn can11_single_and_multi_frame() {
        let lines = l(&[
            "7E8 06 41 00 BE 3F A8 13 00",
            "7E9 06 41 00 98 18 80 01 55",
            "7E8 10 14 49 02 01 31 44 34",
            "7E8 21 47 50 30 30 52 35 35",
            "7E8 22 42 31 32 33 34 35 36",
        ]);
        let (m, bad) = parse_frames(&lines, 6);
        assert_eq!(bad, 0);
        assert_eq!(m.len(), 3);
        assert_eq!(
            m[0],
            Msg {
                ecu: "7E8".into(),
                data: vec![0x41, 0x00, 0xBE, 0x3F, 0xA8, 0x13]
            }
        );
        assert_eq!(m[1].ecu, "7E9");
        assert_eq!(m[2].data.len(), 20);
        assert_eq!(&m[2].data[3..], b"1D4GP00R55B123456");
    }

    #[test]
    fn can29_and_no_spaces() {
        let (m, bad) = parse_frames(&l(&["18DAF11003410D32"]), 7);
        assert_eq!(bad, 0);
        assert_eq!(
            m[0],
            Msg {
                ecu: "18DAF110".into(),
                data: vec![0x41, 0x0D, 0x32]
            }
        );
    }

    #[test]
    fn legacy_checksum() {
        let ok = [0x48u8, 0x6B, 0x10, 0x41, 0x0D, 0x32];
        let sum = ok.iter().fold(0u8, |a, x| a.wrapping_add(*x));
        let line = ok
            .iter()
            .chain([sum].iter())
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        let (m, bad) = parse_frames(&[line.clone(), "48 6B 10 41 0D 32 00".into()], 3);
        assert_eq!(bad, 1);
        assert_eq!(
            m,
            vec![Msg {
                ecu: "10".into(),
                data: vec![0x41, 0x0D, 0x32]
            }]
        );
    }

    #[test]
    fn classify_errors() {
        assert!(classify(&l(&["SEARCHING...", "7E8 03 41 0D 00"])).is_none());
        assert_eq!(
            classify(&l(&["SEARCHING...", "UNABLE TO CONNECT"]))
                .unwrap()
                .code,
            "no_vehicle"
        );
        assert_eq!(
            classify(&l(&["BUS INIT: ...ERROR"])).unwrap().code,
            "bus_error"
        );
        assert_eq!(classify(&l(&["CAN ERROR"])).unwrap().code, "bus_error");
        assert_eq!(classify(&l(&["?"])).unwrap().code, "unknown_command");
        assert!(classify(&l(&["NO DATA"])).is_none());
    }
}
