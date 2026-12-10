use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RegValue {
    pub name: String,
    pub kind: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RegKey {
    pub path: String,
    pub values: Vec<RegValue>,
}

impl RegKey {
    pub fn get(&self, name: &str) -> Option<&RegValue> {
        self.values
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))
    }
}

impl RegValue {
    pub fn dword(&self) -> Option<u64> {
        let d = self.data.trim();
        match d.strip_prefix("0x").or_else(|| d.strip_prefix("0X")) {
            Some(h) => u64::from_str_radix(h, 16).ok(),
            None => d.parse().ok(),
        }
    }
}

pub fn reg_query(text: &str) -> Vec<RegKey> {
    let mut keys: Vec<RegKey> = Vec::new();
    for l in text.lines() {
        let l = l.trim_end_matches('\r');
        if l.starts_with("HKEY_") {
            keys.push(RegKey {
                path: l.trim().to_string(),
                values: Vec::new(),
            });
            continue;
        }
        let Some(rest) = l.strip_prefix("    ") else {
            continue;
        };
        let parts: Vec<&str> = rest.splitn(3, "    ").collect();
        if parts.len() < 2 || !parts[1].starts_with("REG_") {
            continue;
        }
        let name = if parts[0] == "(Default)" || parts[0] == "(Standard)" {
            String::new()
        } else {
            parts[0].to_string()
        };
        if let Some(k) = keys.last_mut() {
            k.values.push(RegValue {
                name,
                kind: parts[1].to_string(),
                data: parts.get(2).unwrap_or(&"").to_string(),
            });
        }
    }
    keys
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NetAccounts {
    pub min_password_length: Option<u64>,
    pub max_password_age_days: Option<Option<u64>>,
    pub lockout_threshold: Option<u64>,
    pub matched_by: String,
}

const NET_ACCOUNTS_ORDER: [&str; 3] = [
    "minimum password length",
    "maximum password age",
    "lockout threshold",
];

pub fn net_accounts(text: &str) -> NetAccounts {
    let rows: Vec<(String, String)> = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter_map(|l| {
            let i = l.find(':')?;
            let label = l[..i].trim().to_ascii_lowercase();
            let value = l[i + 1..].trim().to_string();
            (!label.is_empty()).then_some((label, value))
        })
        .collect();
    let num = |v: &str| {
        v.split_whitespace()
            .next()
            .and_then(|x| x.parse::<u64>().ok())
    };
    let mut r = NetAccounts::default();
    let english = NET_ACCOUNTS_ORDER
        .iter()
        .all(|k| rows.iter().any(|(l, _)| l.starts_with(k)));
    let pick = |name: &str, idx: usize| -> Option<&String> {
        if english {
            rows.iter().find(|(l, _)| l.starts_with(name)).map(|x| &x.1)
        } else {
            rows.get(idx).map(|x| &x.1)
        }
    };
    if english || rows.len() >= 8 {
        r.matched_by = if english {
            "label".into()
        } else {
            "position".into()
        };
        r.min_password_length = pick("minimum password length", 3).and_then(|v| num(v));
        r.max_password_age_days = pick("maximum password age", 2).map(|v| num(v));
        r.lockout_threshold = pick("lockout threshold", 5).map(|v| num(v).unwrap_or(0));
    }
    r
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FwProfile {
    pub name: String,
    pub enabled: Option<bool>,
    pub inbound: Option<String>,
    pub outbound: Option<String>,
}

pub fn netsh_firewall(text: &str) -> Vec<FwProfile> {
    let mut v: Vec<FwProfile> = Vec::new();
    for l in text.lines().map(|l| l.trim_end_matches('\r')) {
        let t = l.trim();
        if let Some(name) = t.strip_suffix(" Profile Settings:") {
            v.push(FwProfile {
                name: name.to_ascii_lowercase(),
                enabled: None,
                inbound: None,
                outbound: None,
            });
            continue;
        }
        let Some(p) = v.last_mut() else { continue };
        let mut it = t.split_whitespace();
        match (it.next(), it.next()) {
            (Some("State"), Some(s)) => {
                p.enabled = match s {
                    "ON" => Some(true),
                    "OFF" => Some(false),
                    _ => None,
                }
            }
            (Some("Firewall"), Some("Policy")) => {
                if let Some(pol) = it.next() {
                    let mut x = pol.split(',');
                    p.inbound = x.next().map(|a| {
                        normalize_action(
                            a.trim_end_matches("Inbound")
                                .trim_end_matches("InboundAlways"),
                        )
                    });
                    p.outbound = x
                        .next()
                        .map(|a| normalize_action(a.trim_end_matches("Outbound")));
                }
            }
            _ => {}
        }
    }
    v
}

pub fn normalize_action(a: &str) -> String {
    match a.to_ascii_lowercase().as_str() {
        "block" | "4" => "Block".into(),
        "allow" | "2" => "Allow".into(),
        "notconfigured" | "0" => "NotConfigured".into(),
        other => other.to_string(),
    }
}

pub fn ps_bool(v: &serde_json::Value) -> Option<bool> {
    match v {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::Number(n) => n.as_i64().map(|x| x == 1),
        serde_json::Value::String(s) => match s.to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

pub fn ps_list(v: &serde_json::Value) -> Vec<serde_json::Value> {
    match v {
        serde_json::Value::Array(a) => a.clone(),
        serde_json::Value::Null => Vec::new(),
        x => vec![x.clone()],
    }
}

pub fn base64_utf16le(s: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encoded_command() {
        assert_eq!(base64_utf16le("ab"), "YQBiAA==");
        assert_eq!(base64_utf16le("a"), "YQA=");
    }
    #[test]
    fn dword() {
        let v = RegValue {
            name: "x".into(),
            kind: "REG_DWORD".into(),
            data: "0x91".into(),
        };
        assert_eq!(v.dword(), Some(0x91));
    }
}
