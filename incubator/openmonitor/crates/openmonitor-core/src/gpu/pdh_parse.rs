use std::collections::HashMap;

pub fn luid_key(high: i32, low: u32) -> String {
    format!("0x{:08x}_0x{:08x}", high as u32, low)
}

pub fn instance_luid(instance: &str) -> Option<String> {
    let s = instance.to_ascii_lowercase();
    let rest = &s[s.find("luid_")? + 5..];
    let mut parts = rest.split('_');
    let hi = parts.next()?;
    let lo = parts.next()?;
    let ok = |p: &str| {
        p.starts_with("0x") && p.len() > 2 && p[2..].chars().all(|c| c.is_ascii_hexdigit())
    };
    if !ok(hi) || !ok(lo) {
        return None;
    }
    let hi = u32::from_str_radix(&hi[2..], 16).ok()?;
    let lo = u32::from_str_radix(&lo[2..], 16).ok()?;
    Some(luid_key(hi as i32, lo))
}

pub fn engine_type(instance: &str) -> Option<&str> {
    let i = instance.find("_engtype_")?;
    Some(&instance[i + 9..])
}

pub fn engine_utilisation<'a>(
    items: impl IntoIterator<Item = (&'a str, f64)>,
) -> HashMap<String, f64> {
    let mut per: HashMap<String, HashMap<String, f64>> = HashMap::new();
    for (inst, v) in items {
        let (Some(luid), Some(eng)) = (instance_luid(inst), engine_type(inst)) else {
            continue;
        };
        if !v.is_finite() || v < 0.0 {
            continue;
        }
        *per.entry(luid)
            .or_default()
            .entry(eng.to_string())
            .or_default() += v;
    }
    per.into_iter()
        .map(|(l, e)| (l, e.values().copied().fold(0.0, f64::max).min(100.0)))
        .collect()
}

pub fn adapter_memory<'a>(items: impl IntoIterator<Item = (&'a str, f64)>) -> HashMap<String, u64> {
    let mut out: HashMap<String, u64> = HashMap::new();
    for (inst, v) in items {
        if let Some(l) = instance_luid(inst) {
            if v.is_finite() && v >= 0.0 {
                *out.entry(l).or_default() += v as u64;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gpu_engine_instances() {
        let i = "pid_1234_luid_0x00000000_0x0000C6E1_phys_0_eng_0_engtype_3D";
        assert_eq!(instance_luid(i).unwrap(), "0x00000000_0x0000c6e1");
        assert_eq!(engine_type(i), Some("3D"));
        assert_eq!(luid_key(0, 0xC6E1), "0x00000000_0x0000c6e1");
        assert_eq!(luid_key(-1, 1), "0xffffffff_0x00000001");
        assert_eq!(instance_luid("_Total"), None);
        assert_eq!(instance_luid("luid_0xZZ_0x1"), None);
    }

    #[test]
    fn utilisation_is_the_busiest_engine_type() {
        let a = "luid_0x00000000_0x0000C6E1_phys_0";
        let rows = [
            (format!("pid_1_{a}_eng_0_engtype_3D"), 20.0),
            (format!("pid_2_{a}_eng_0_engtype_3D"), 15.5),
            (format!("pid_2_{a}_eng_1_engtype_Copy"), 30.0),
            (format!("pid_3_{a}_eng_4_engtype_VideoDecode"), 5.0),
            (
                "pid_9_luid_0x00000000_0x0000D000_phys_0_eng_0_engtype_3D".to_string(),
                80.0,
            ),
            (
                "pid_9_luid_0x00000000_0x0000D000_phys_0_eng_1_engtype_3D".to_string(),
                70.0,
            ),
            ("_Total".to_string(), 99.0),
        ];
        let u = engine_utilisation(rows.iter().map(|(i, v)| (i.as_str(), *v)));
        assert_eq!(u["0x00000000_0x0000c6e1"], 35.5);
        assert_eq!(u["0x00000000_0x0000d000"], 100.0);
        assert_eq!(u.len(), 2);
    }

    #[test]
    fn dedicated_memory_per_adapter() {
        let m = adapter_memory([
            ("luid_0x00000000_0x0000C6E1_phys_0", 1.5e9),
            ("luid_0x00000000_0x0000C6E1_phys_1", 0.5e9),
            ("luid_0x00000000_0x0000D000_phys_0", 0.0),
            ("bogus", 7.0),
        ]);
        assert_eq!(m["0x00000000_0x0000c6e1"], 2_000_000_000);
        assert_eq!(m["0x00000000_0x0000d000"], 0);
    }
}
