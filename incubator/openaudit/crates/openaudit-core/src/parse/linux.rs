use serde::Serialize;
use std::collections::BTreeMap;

pub fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\$", "$")
            .replace("\\\\", "\\")
    } else {
        s.to_string()
    }
}

pub fn os_release(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), unquote(v)))
        .collect()
}

pub fn effective_uid(status: &str) -> Option<u32> {
    let l = status.lines().find(|l| l.starts_with("Uid:"))?;
    l.split_whitespace().nth(2)?.parse().ok()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Directive {
    pub key: String,
    pub value: String,
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, Default)]
pub struct SshdConfig {
    pub global: Vec<Directive>,
    pub match_blocks: usize,
    pub includes: Vec<String>,
    pub problems: Vec<String>,
}

impl SshdConfig {
    pub fn first(&self, key: &str) -> Option<&Directive> {
        let k = key.to_ascii_lowercase();
        self.global.iter().find(|d| d.key == k)
    }
}

fn split_directive(line: &str) -> Option<(String, String)> {
    let l = line.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    let (k, v) = match l.find(|c: char| c.is_whitespace() || c == '=') {
        Some(i) => (
            &l[..i],
            l[i..].trim_start_matches(|c: char| c.is_whitespace() || c == '='),
        ),
        None => (l, ""),
    };
    Some((k.to_ascii_lowercase(), unquote(v.trim())))
}

pub fn sshd_config(
    file: &str,
    text: &str,
    read_include: &mut dyn FnMut(&str) -> Vec<(String, String)>,
    out: &mut SshdConfig,
    depth: usize,
) {
    let mut in_match = false;
    for (i, line) in text.lines().enumerate() {
        let Some((key, value)) = split_directive(line) else {
            continue;
        };
        if key == "match" {
            in_match = true;
            out.match_blocks += 1;
            continue;
        }
        if in_match {
            continue;
        }
        if key == "include" {
            if depth >= 8 {
                out.problems
                    .push(format!("{file}:{}: Include nested too deeply", i + 1));
                continue;
            }
            for pat in value.split_whitespace() {
                out.includes.push(pat.to_string());
                for (f, t) in read_include(pat) {
                    sshd_config(&f, &t, read_include, out, depth + 1);
                }
            }
            continue;
        }
        out.global.push(Directive {
            key,
            value,
            file: file.to_string(),
            line: i + 1,
        });
    }
}

pub fn glob_match(pattern: &str, name: &str) -> bool {
    fn go(p: &[u8], n: &[u8]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some(b'*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some(b'?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    go(pattern.as_bytes(), name.as_bytes())
}

pub fn key_values(text: &str) -> BTreeMap<String, (String, usize)> {
    let mut m = BTreeMap::new();
    for (i, l) in text.lines().enumerate() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.splitn(2, char::is_whitespace);
        let k = it.next().unwrap_or("").to_string();
        let v = it.next().unwrap_or("").trim().to_string();
        m.insert(k, (v, i + 1));
    }
    m
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PasswdEntry {
    pub name: String,
    pub password_field_empty: bool,
    pub uid: u32,
    pub gid: u32,
    pub home: String,
    pub shell: String,
    pub line: usize,
}

pub fn passwd(text: &str) -> (Vec<PasswdEntry>, Vec<usize>) {
    let mut v = Vec::new();
    let mut bad = Vec::new();
    for (i, l) in text.lines().enumerate() {
        if l.trim().is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split(':').collect();
        if f.len() != 7 || f[0].starts_with('+') || f[0].starts_with('-') {
            bad.push(i + 1);
            continue;
        }
        let (Ok(uid), Ok(gid)) = (f[2].parse(), f[3].parse()) else {
            bad.push(i + 1);
            continue;
        };
        v.push(PasswdEntry {
            name: f[0].into(),
            password_field_empty: f[1].is_empty(),
            uid,
            gid,
            home: f[5].into(),
            shell: f[6].into(),
            line: i + 1,
        });
    }
    (v, bad)
}

pub fn is_login_shell(shell: &str) -> bool {
    let s = shell.trim();
    !(s.is_empty()
        || s.ends_with("/nologin")
        || s.ends_with("/false")
        || s == "/bin/sync"
        || s.ends_with("/shutdown")
        || s.ends_with("/halt"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub arch: String,
    pub source: String,
}

pub fn dpkg_status(text: &str) -> Vec<Package> {
    let mut v = Vec::new();
    let text = text.replace("\r\n", "\n");
    for block in text.split("\n\n") {
        let mut name = None;
        let mut version = None;
        let mut arch = String::new();
        let mut installed = false;
        for l in block.lines() {
            if l.starts_with(' ') {
                continue;
            }
            match l.split_once(':') {
                Some(("Package", x)) => name = Some(x.trim().to_string()),
                Some(("Version", x)) => version = Some(x.trim().to_string()),
                Some(("Architecture", x)) => arch = x.trim().to_string(),
                Some(("Status", x)) => {
                    installed = x.trim().ends_with(" installed") && x.trim().starts_with("install")
                }
                _ => {}
            }
        }
        if let (Some(n), Some(ver), true) = (name, version, installed) {
            v.push(Package {
                name: n,
                version: ver,
                arch,
                source: "dpkg".into(),
            });
        }
    }
    v.sort_by(|a, b| a.name.cmp(&b.name).then(a.arch.cmp(&b.arch)));
    v
}

pub fn rpm_qa(text: &str) -> Vec<Package> {
    let mut v: Vec<Package> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 3 && !f[0].is_empty()).then(|| Package {
                name: f[0].into(),
                version: f[1].into(),
                arch: f[2].trim().into(),
                source: "rpm".into(),
            })
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Upgrade {
    pub name: String,
    pub from: String,
    pub to: String,
    pub origin: String,
    pub security: bool,
}

pub fn apt_simulate(text: &str) -> Vec<Upgrade> {
    let mut v = Vec::new();
    for l in text.lines() {
        let Some(rest) = l.strip_prefix("Inst ") else {
            continue;
        };
        let name = rest.split_whitespace().next().unwrap_or("").to_string();
        let from = rest.find('[').and_then(|a| {
            rest[a + 1..]
                .find(']')
                .map(|b| rest[a + 1..a + 1 + b].to_string())
        });
        let Some(open) = rest.find('(') else { continue };
        let inner = rest[open + 1..].trim_end().trim_end_matches(')');
        let mut it = inner.splitn(2, ' ');
        let to = it.next().unwrap_or("").to_string();
        let origin = it.next().unwrap_or("").to_string();
        let security = origin.split([',', ' ']).any(|o| {
            o.contains("-security") || o.contains("/security") || o.contains("Debian-Security")
        });
        if let Some(from) = from {
            v.push(Upgrade {
                name,
                from,
                to,
                origin,
                security,
            });
        }
    }
    v
}

pub fn dnf_check_update(text: &str) -> Vec<Upgrade> {
    let mut v = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if l.starts_with(' ')
            || f.len() != 3
            || !f[0].contains('.')
            || l.starts_with("Last metadata")
            || l.starts_with("Obsoleting")
        {
            continue;
        }
        let name = f[0].rsplit_once('.').map(|x| x.0).unwrap_or(f[0]);
        v.push(Upgrade {
            name: name.into(),
            from: String::new(),
            to: f[1].into(),
            origin: f[2].into(),
            security: false,
        });
    }
    v
}

pub fn apt_history_last(text: &str) -> Option<(String, i64)> {
    text.lines()
        .rev()
        .filter_map(|l| l.strip_prefix("End-Date:"))
        .find_map(|d| crate::parse_datetime_ms(d.trim()).map(|ms| (d.trim().to_string(), ms)))
}

pub fn ufw_enabled(text: &str) -> Option<(bool, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| {
            let v = l.strip_prefix("ENABLED=")?;
            Some((unquote(v).eq_ignore_ascii_case("yes"), l.to_string()))
        })
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NftSummary {
    pub tables: usize,
    pub input_chains: usize,
    pub input_policy: Option<String>,
    pub input_rules: usize,
}

pub fn nft_ruleset(text: &str) -> NftSummary {
    let mut s = NftSummary::default();
    let mut in_input = false;
    let mut depth = 0i32;
    let mut chain_depth = 0i32;
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with("table ") {
            s.tables += 1;
        }
        if t.starts_with("chain ") {
            chain_depth = depth + 1;
        }
        if t.starts_with("type filter hook input") {
            in_input = true;
            s.input_chains += 1;
            if let Some(p) = t.split("policy ").nth(1) {
                let p = p.trim_end_matches(';').trim().to_string();
                let stricter = matches!(p.as_str(), "drop" | "reject");
                if s.input_policy.is_none() || stricter {
                    s.input_policy = Some(p);
                }
            }
        } else if in_input
            && !t.is_empty()
            && !t.starts_with('}')
            && !t.starts_with("chain ")
            && !t.starts_with("type ")
            && !t.starts_with('#')
        {
            s.input_rules += 1;
        }
        depth += t.matches('{').count() as i32 - t.matches('}').count() as i32;
        if in_input && depth < chain_depth {
            in_input = false;
        }
    }
    s
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IptSummary {
    pub input_policy: Option<String>,
    pub input_rules: usize,
}

pub fn iptables_s(text: &str) -> IptSummary {
    let mut s = IptSummary::default();
    for l in text.lines() {
        if let Some(p) = l.strip_prefix("-P INPUT ") {
            s.input_policy = Some(p.trim().to_ascii_lowercase());
        } else if l.starts_with("-A INPUT ") {
            s.input_rules += 1;
        }
    }
    s
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RootDevice {
    pub encrypted: bool,
    pub chain: Vec<String>,
}

pub fn lsblk_root(json: &str) -> Result<Option<RootDevice>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("lsblk output is not JSON: {e}"))?;
    let devs = v["blockdevices"]
        .as_array()
        .ok_or("lsblk output has no blockdevices")?;
    fn walk(
        n: &serde_json::Value,
        path: &mut Vec<String>,
        crypt: &mut Vec<bool>,
    ) -> Option<RootDevice> {
        let name = n["name"].as_str().unwrap_or("?");
        let typ = n["type"].as_str().unwrap_or("");
        let fs = n["fstype"].as_str().unwrap_or("");
        path.push(format!(
            "{name} ({typ}{}{fs})",
            if fs.is_empty() { "" } else { ", " }
        ));
        crypt.push(typ == "crypt" || fs == "crypto_LUKS");
        let mounted = n["mountpoint"].as_str() == Some("/")
            || n["mountpoints"]
                .as_array()
                .is_some_and(|a| a.iter().any(|m| m.as_str() == Some("/")));
        if mounted {
            return Some(RootDevice {
                encrypted: crypt.iter().any(|c| *c),
                chain: path.clone(),
            });
        }
        for c in n["children"].as_array().into_iter().flatten() {
            if let Some(r) = walk(c, path, crypt) {
                return Some(r);
            }
        }
        path.pop();
        crypt.pop();
        None
    }
    for d in devs {
        if let Some(r) = walk(d, &mut Vec::new(), &mut Vec::new()) {
            return Ok(Some(r));
        }
    }
    Ok(None)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, PartialOrd, Ord)]
pub struct Listener {
    pub address: String,
    pub port: u16,
}

impl Listener {
    pub fn loopback(&self) -> bool {
        self.address.starts_with("127.")
            || self.address == "::1"
            || self.address.starts_with("::ffff:127.")
    }
    pub fn text(&self) -> String {
        if self.address.contains(':') {
            format!("[{}]:{}", self.address, self.port)
        } else {
            format!("{}:{}", self.address, self.port)
        }
    }
}

fn hex_u32_le(s: &str) -> Option<[u8; 4]> {
    let n = u32::from_str_radix(s, 16).ok()?;
    Some(n.to_le_bytes())
}

pub fn proc_net_tcp(text: &str) -> Vec<Listener> {
    let mut v = Vec::new();
    for l in text.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 4 || f[3] != "0A" {
            continue;
        }
        let Some((addr, port)) = f[1].split_once(':') else {
            continue;
        };
        let Ok(port) = u16::from_str_radix(port, 16) else {
            continue;
        };
        let address = if addr.len() == 8 {
            let Some(b) = hex_u32_le(addr) else { continue };
            std::net::Ipv4Addr::from(b).to_string()
        } else if addr.len() == 32 {
            let mut bytes = [0u8; 16];
            let words: Option<Vec<[u8; 4]>> = (0..4)
                .map(|i| hex_u32_le(&addr[i * 8..i * 8 + 8]))
                .collect();
            let Some(words) = words else { continue };
            for (dst, w) in bytes.chunks_mut(4).zip(words) {
                dst.copy_from_slice(&w);
            }
            let a = std::net::Ipv6Addr::from(bytes);
            match a.to_ipv4_mapped() {
                Some(x) => format!("::ffff:{x}"),
                None => a.to_string(),
            }
        } else {
            continue;
        };
        v.push(Listener { address, port });
    }
    v.sort();
    v.dedup();
    v
}

pub fn sudoers_nopasswd(file: &str, text: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut joined = String::new();
    let mut start = 0;
    for (i, l) in text.lines().enumerate() {
        if joined.is_empty() {
            start = i + 1;
        }
        if let Some(x) = l.strip_suffix('\\') {
            joined.push_str(x);
            continue;
        }
        joined.push_str(l);
        let t = joined.trim().to_string();
        joined.clear();
        if t.is_empty()
            || (t.starts_with('#') && !t.starts_with("#include"))
            || t.starts_with("Defaults")
        {
            continue;
        }
        if t.contains("NOPASSWD") || t.contains("!authenticate") {
            v.push(format!("{file}:{start}: {t}"));
        }
    }
    v
}

pub fn sudoers_includes(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter_map(|l| {
            l.strip_prefix("#includedir ")
                .or_else(|| l.strip_prefix("@includedir "))
        })
        .map(|s| s.trim().to_string())
        .collect()
}

pub fn efi_secure_boot(bytes: &[u8]) -> Option<bool> {
    match bytes.len() {
        5 => Some(bytes[4] == 1),
        1 => Some(bytes[0] == 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn globbing() {
        assert!(glob_match("*.conf", "50-cloud.conf"));
        assert!(!glob_match("*.conf", "x.conf.bak"));
        assert!(glob_match("a?c", "abc"));
    }
    #[test]
    fn uid_from_status() {
        assert_eq!(
            effective_uid("Name:\tx\nUid:\t1000\t1000\t1000\t1000\n"),
            Some(1000)
        );
    }
    #[test]
    fn mapped_v6_and_v4_listeners() {
        let t = "  sl  local_address rem_address   st\n   0: 0100007F:0277 00000000:0000 0A 0\n   1: 00000000:0016 00000000:0000 0A 0\n   2: 00000000:1F90 0100007F:9C40 01 0\n";
        let l = proc_net_tcp(t);
        assert_eq!(
            l,
            vec![
                Listener {
                    address: "0.0.0.0".into(),
                    port: 22
                },
                Listener {
                    address: "127.0.0.1".into(),
                    port: 631
                }
            ]
        );
        assert!(l[1].loopback() && !l[0].loopback());
        let t6 = "  sl  local_address remote st\n 0: 00000000000000000000000001000000:0277 00000000000000000000000000000000:0000 0A\n 1: 00000000000000000000000000000000:0016 00000000000000000000000000000000:0000 0A\n";
        let l6 = proc_net_tcp(t6);
        assert_eq!(l6[0].address, "::");
        assert_eq!(l6[1].address, "::1");
        assert!(l6[1].loopback());
    }
}
