use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Raw {
    A,
    Ab,
    Abcd,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct PidDef {
    pub pid: u8,
    pub key: &'static str,
    pub en: &'static str,
    pub de: &'static str,
    pub unit: &'static str,
    pub raw: Raw,
    pub scale: f64,
    pub offset: f64,
    pub min: f64,
    pub max: f64,
    pub decimals: u8,
    pub formula: &'static str,
}

const P: f64 = 100.0 / 255.0;
const T: f64 = 100.0 / 128.0;

macro_rules! pid {
    ($pid:expr, $key:expr, $en:expr, $de:expr, $unit:expr, $raw:ident, $scale:expr, $offset:expr, $min:expr, $max:expr, $dec:expr, $f:expr) => {
        PidDef {
            pid: $pid,
            key: $key,
            en: $en,
            de: $de,
            unit: $unit,
            raw: Raw::$raw,
            scale: $scale,
            offset: $offset,
            min: $min,
            max: $max,
            decimals: $dec,
            formula: $f,
        }
    };
}

pub const PIDS: &[PidDef] = &[
    pid!(
        0x04,
        "load",
        "Calculated engine load",
        "Berechnete Motorlast",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x05,
        "coolant",
        "Engine coolant temperature",
        "Kühlmitteltemperatur",
        "°C",
        A,
        1.0,
        -40.0,
        -40.0,
        215.0,
        0,
        "A − 40"
    ),
    pid!(
        0x06,
        "stft1",
        "Short term fuel trim, bank 1",
        "Kurzzeit-Gemischkorrektur, Bank 1",
        "%",
        A,
        T,
        -100.0,
        -100.0,
        99.2,
        1,
        "(A − 128) × 100 / 128"
    ),
    pid!(
        0x07,
        "ltft1",
        "Long term fuel trim, bank 1",
        "Langzeit-Gemischkorrektur, Bank 1",
        "%",
        A,
        T,
        -100.0,
        -100.0,
        99.2,
        1,
        "(A − 128) × 100 / 128"
    ),
    pid!(
        0x08,
        "stft2",
        "Short term fuel trim, bank 2",
        "Kurzzeit-Gemischkorrektur, Bank 2",
        "%",
        A,
        T,
        -100.0,
        -100.0,
        99.2,
        1,
        "(A − 128) × 100 / 128"
    ),
    pid!(
        0x09,
        "ltft2",
        "Long term fuel trim, bank 2",
        "Langzeit-Gemischkorrektur, Bank 2",
        "%",
        A,
        T,
        -100.0,
        -100.0,
        99.2,
        1,
        "(A − 128) × 100 / 128"
    ),
    pid!(
        0x0A,
        "fuel_pressure",
        "Fuel pressure (gauge)",
        "Kraftstoffdruck (Überdruck)",
        "kPa",
        A,
        3.0,
        0.0,
        0.0,
        765.0,
        0,
        "3 × A"
    ),
    pid!(
        0x0B,
        "map",
        "Intake manifold absolute pressure",
        "Saugrohr-Absolutdruck",
        "kPa",
        A,
        1.0,
        0.0,
        0.0,
        255.0,
        0,
        "A"
    ),
    pid!(
        0x0C,
        "rpm",
        "Engine speed",
        "Motordrehzahl",
        "rpm",
        Ab,
        0.25,
        0.0,
        0.0,
        16383.75,
        0,
        "(256 A + B) / 4"
    ),
    pid!(
        0x0D,
        "speed",
        "Vehicle speed",
        "Fahrzeuggeschwindigkeit",
        "km/h",
        A,
        1.0,
        0.0,
        0.0,
        255.0,
        0,
        "A"
    ),
    pid!(
        0x0E,
        "timing",
        "Timing advance",
        "Zündwinkel",
        "° BTDC",
        A,
        0.5,
        -64.0,
        -64.0,
        63.5,
        1,
        "A / 2 − 64"
    ),
    pid!(
        0x0F,
        "iat",
        "Intake air temperature",
        "Ansauglufttemperatur",
        "°C",
        A,
        1.0,
        -40.0,
        -40.0,
        215.0,
        0,
        "A − 40"
    ),
    pid!(
        0x10,
        "maf",
        "Mass air flow rate",
        "Luftmassenstrom",
        "g/s",
        Ab,
        0.01,
        0.0,
        0.0,
        655.35,
        2,
        "(256 A + B) / 100"
    ),
    pid!(
        0x11,
        "throttle",
        "Throttle position",
        "Drosselklappenstellung",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x14,
        "o2_b1s1",
        "Oxygen sensor voltage, bank 1 sensor 1",
        "Lambdasonde Spannung, Bank 1 Sonde 1",
        "V",
        A,
        0.005,
        0.0,
        0.0,
        1.275,
        3,
        "A / 200"
    ),
    pid!(
        0x15,
        "o2_b1s2",
        "Oxygen sensor voltage, bank 1 sensor 2",
        "Lambdasonde Spannung, Bank 1 Sonde 2",
        "V",
        A,
        0.005,
        0.0,
        0.0,
        1.275,
        3,
        "A / 200"
    ),
    pid!(
        0x1F,
        "runtime",
        "Run time since engine start",
        "Laufzeit seit Motorstart",
        "s",
        Ab,
        1.0,
        0.0,
        0.0,
        65535.0,
        0,
        "256 A + B"
    ),
    pid!(
        0x21,
        "dist_mil",
        "Distance travelled with MIL on",
        "Strecke mit eingeschalteter MIL",
        "km",
        Ab,
        1.0,
        0.0,
        0.0,
        65535.0,
        0,
        "256 A + B"
    ),
    pid!(
        0x22,
        "frp_rel",
        "Fuel rail pressure (relative to manifold vacuum)",
        "Kraftstoffverteilerdruck (relativ zum Saugrohr)",
        "kPa",
        Ab,
        0.079,
        0.0,
        0.0,
        5177.27,
        1,
        "0.079 × (256 A + B)"
    ),
    pid!(
        0x23,
        "frp",
        "Fuel rail gauge pressure",
        "Kraftstoffverteilerdruck (Überdruck)",
        "kPa",
        Ab,
        10.0,
        0.0,
        0.0,
        655350.0,
        0,
        "10 × (256 A + B)"
    ),
    pid!(
        0x2C,
        "egr",
        "Commanded EGR",
        "Soll-Abgasrückführung",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x2E,
        "purge",
        "Commanded evaporative purge",
        "Soll-Tankentlüftung",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x2F,
        "fuel_level",
        "Fuel tank level input",
        "Tankfüllstand",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x30,
        "warmups",
        "Warm-ups since codes cleared",
        "Warmläufe seit Fehlerlöschung",
        "",
        A,
        1.0,
        0.0,
        0.0,
        255.0,
        0,
        "A"
    ),
    pid!(
        0x31,
        "dist_clr",
        "Distance travelled since codes cleared",
        "Strecke seit Fehlerlöschung",
        "km",
        Ab,
        1.0,
        0.0,
        0.0,
        65535.0,
        0,
        "256 A + B"
    ),
    pid!(
        0x33,
        "baro",
        "Absolute barometric pressure",
        "Luftdruck (absolut)",
        "kPa",
        A,
        1.0,
        0.0,
        0.0,
        255.0,
        0,
        "A"
    ),
    pid!(
        0x3C,
        "cat_b1s1",
        "Catalyst temperature, bank 1 sensor 1",
        "Katalysatortemperatur, Bank 1 Sensor 1",
        "°C",
        Ab,
        0.1,
        -40.0,
        -40.0,
        6513.5,
        1,
        "(256 A + B) / 10 − 40"
    ),
    pid!(
        0x3D,
        "cat_b2s1",
        "Catalyst temperature, bank 2 sensor 1",
        "Katalysatortemperatur, Bank 2 Sensor 1",
        "°C",
        Ab,
        0.1,
        -40.0,
        -40.0,
        6513.5,
        1,
        "(256 A + B) / 10 − 40"
    ),
    pid!(
        0x42,
        "module_v",
        "Control module voltage",
        "Steuergerätespannung",
        "V",
        Ab,
        0.001,
        0.0,
        0.0,
        65.535,
        2,
        "(256 A + B) / 1000"
    ),
    pid!(
        0x43,
        "abs_load",
        "Absolute load value",
        "Absoluter Lastwert",
        "%",
        Ab,
        P,
        0.0,
        0.0,
        25700.0,
        1,
        "(256 A + B) × 100 / 255"
    ),
    pid!(
        0x44,
        "lambda",
        "Commanded air-fuel equivalence ratio",
        "Soll-Lambda",
        "λ",
        Ab,
        2.0 / 65536.0,
        0.0,
        0.0,
        2.0,
        3,
        "(256 A + B) × 2 / 65536"
    ),
    pid!(
        0x45,
        "rel_throttle",
        "Relative throttle position",
        "Relative Drosselklappenstellung",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x46,
        "ambient",
        "Ambient air temperature",
        "Umgebungslufttemperatur",
        "°C",
        A,
        1.0,
        -40.0,
        -40.0,
        215.0,
        0,
        "A − 40"
    ),
    pid!(
        0x47,
        "throttle_b",
        "Absolute throttle position B",
        "Absolute Drosselklappenstellung B",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x49,
        "pedal_d",
        "Accelerator pedal position D",
        "Fahrpedalstellung D",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x4A,
        "pedal_e",
        "Accelerator pedal position E",
        "Fahrpedalstellung E",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x4C,
        "cmd_throttle",
        "Commanded throttle actuator",
        "Soll-Drosselklappensteller",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x4D,
        "time_mil",
        "Time run with MIL on",
        "Laufzeit mit eingeschalteter MIL",
        "min",
        Ab,
        1.0,
        0.0,
        0.0,
        65535.0,
        0,
        "256 A + B"
    ),
    pid!(
        0x4E,
        "time_clr",
        "Time since trouble codes cleared",
        "Zeit seit Fehlerlöschung",
        "min",
        Ab,
        1.0,
        0.0,
        0.0,
        65535.0,
        0,
        "256 A + B"
    ),
    pid!(
        0x52,
        "ethanol",
        "Ethanol fuel percentage",
        "Ethanolanteil im Kraftstoff",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x5A,
        "rel_pedal",
        "Relative accelerator pedal position",
        "Relative Fahrpedalstellung",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x5B,
        "hybrid_battery",
        "Hybrid battery pack remaining life",
        "Restlebensdauer Hybridbatterie",
        "%",
        A,
        P,
        0.0,
        0.0,
        100.0,
        1,
        "A × 100 / 255"
    ),
    pid!(
        0x5C,
        "oil_temp",
        "Engine oil temperature",
        "Motoröltemperatur",
        "°C",
        A,
        1.0,
        -40.0,
        -40.0,
        210.0,
        0,
        "A − 40"
    ),
    pid!(
        0x5D,
        "injection_timing",
        "Fuel injection timing",
        "Einspritzzeitpunkt",
        "°",
        Ab,
        1.0 / 128.0,
        -210.0,
        -210.0,
        301.99,
        2,
        "(256 A + B) / 128 − 210"
    ),
    pid!(
        0x5E,
        "fuel_rate",
        "Engine fuel rate (reported by ECU)",
        "Kraftstoffdurchsatz (vom Steuergerät gemeldet)",
        "L/h",
        Ab,
        0.05,
        0.0,
        0.0,
        3276.75,
        2,
        "(256 A + B) / 20"
    ),
    pid!(
        0xA6,
        "odometer",
        "Odometer",
        "Kilometerstand",
        "km",
        Abcd,
        0.1,
        0.0,
        0.0,
        429496729.5,
        1,
        "(A·2²⁴ + B·2¹⁶ + C·2⁸ + D) / 10"
    ),
];

pub fn def(pid: u8) -> Option<&'static PidDef> {
    PIDS.iter().find(|d| d.pid == pid)
}

impl PidDef {
    pub fn len(&self) -> usize {
        match self.raw {
            Raw::A => 1,
            Raw::Ab => 2,
            Raw::Abcd => 4,
        }
    }
    pub fn is_empty(&self) -> bool {
        false
    }
    pub fn decode(&self, d: &[u8]) -> Option<f64> {
        if d.len() < self.len() {
            return None;
        }
        let raw = d[..self.len()]
            .iter()
            .fold(0u64, |a, b| (a << 8) | *b as u64) as f64;
        Some(raw * self.scale + self.offset)
    }
    pub fn encode(&self, v: f64) -> Vec<u8> {
        let max = (1u64 << (8 * self.len())) - 1;
        let raw = ((v - self.offset) / self.scale)
            .round()
            .clamp(0.0, max as f64) as u64;
        (0..self.len())
            .rev()
            .map(|i| (raw >> (8 * i)) as u8)
            .collect()
    }
    pub fn name(&self, lang: &str) -> &'static str {
        if lang == "de" {
            self.de
        } else {
            self.en
        }
    }
}

pub fn bitmap_pids(base: u8, d: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    for (i, byte) in d.iter().take(4).enumerate() {
        for bit in 0..8 {
            if byte & (0x80 >> bit) != 0 {
                v.push(base.wrapping_add((i * 8 + bit + 1) as u8));
            }
        }
    }
    v
}

pub fn bitmap_bytes(base: u8, pids: &[u8]) -> [u8; 4] {
    let mut b = [0u8; 4];
    for p in pids {
        let off = p.wrapping_sub(base) as usize;
        if (1..=32).contains(&off) && (*p > base || base == 0) {
            b[(off - 1) / 8] |= 0x80 >> ((off - 1) % 8);
        }
    }
    b
}

pub const FUEL_SYSTEM: [(u8, &str); 5] = [
    (1, "open_temp"),
    (2, "closed"),
    (4, "open_load"),
    (8, "open_failure"),
    (16, "closed_fault"),
];

pub fn fuel_system(a: u8) -> Option<&'static str> {
    FUEL_SYSTEM.iter().find(|x| x.0 == a).map(|x| x.1)
}

pub fn obd_standard(n: u8) -> Option<&'static str> {
    Some(match n {
        1 => "OBD-II (CARB)",
        2 => "OBD (EPA)",
        3 => "OBD and OBD-II",
        4 => "OBD-I",
        5 => "not OBD compliant",
        6 => "EOBD (Europe)",
        7 => "EOBD and OBD-II",
        8 => "EOBD and OBD",
        9 => "EOBD, OBD and OBD-II",
        10 => "JOBD (Japan)",
        11 => "JOBD and OBD-II",
        12 => "JOBD and EOBD",
        13 => "JOBD, EOBD and OBD-II",
        17 => "EMD",
        18 => "EMD+",
        19 => "HD OBD-C",
        20 => "HD OBD",
        21 => "WWH OBD",
        23 => "HD EOBD-I",
        24 => "HD EOBD-I N",
        25 => "HD EOBD-II",
        26 => "HD EOBD-II N",
        28 => "OBDBr-1",
        29 => "OBDBr-2",
        30 => "KOBD",
        31 => "IOBD I",
        32 => "IOBD II",
        33 => "HD EOBD-IV",
        _ => return None,
    })
}

pub fn fuel_type(n: u8) -> Option<&'static str> {
    Some(match n {
        1 => "gasoline",
        2 => "methanol",
        3 => "ethanol",
        4 => "diesel",
        5 => "lpg",
        6 => "cng",
        7 => "propane",
        8 => "electric",
        9 => "bifuel_gasoline",
        10 => "bifuel_methanol",
        11 => "bifuel_ethanol",
        12 => "bifuel_lpg",
        13 => "bifuel_cng",
        14 => "bifuel_propane",
        15 => "bifuel_electric",
        16 => "bifuel_electric_combustion",
        17 => "hybrid_gasoline",
        18 => "hybrid_ethanol",
        19 => "hybrid_diesel",
        20 => "hybrid_electric",
        21 => "hybrid_electric_combustion",
        22 => "hybrid_regenerative",
        23 => "bifuel_diesel",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_examples() {
        assert_eq!(def(0x0C).unwrap().decode(&[0x1A, 0xF8]), Some(1726.0));
        assert_eq!(def(0x05).unwrap().decode(&[0x7B]), Some(83.0));
        assert_eq!(def(0x0D).unwrap().decode(&[0x32]), Some(50.0));
        assert_eq!(def(0x10).unwrap().decode(&[0x01, 0xF4]), Some(5.0));
        assert_eq!(def(0x06).unwrap().decode(&[0x80]), Some(0.0));
        assert_eq!(def(0x0E).unwrap().decode(&[0x80]), Some(0.0));
        assert_eq!(def(0x42).unwrap().decode(&[0x37, 0x14]), Some(14.1));
        assert_eq!(
            def(0xA6).unwrap().decode(&[0, 0x01, 0xE2, 0x40]),
            Some(12345.6)
        );
        assert!((def(0x04).unwrap().decode(&[0xFF]).unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(def(0x0C).unwrap().decode(&[0x1A]), None);
    }

    #[test]
    fn encode_round_trip() {
        for d in PIDS {
            let v = (d.min + d.max) / 3.0;
            let back = d.decode(&d.encode(v)).unwrap();
            assert!((back - v).abs() <= d.scale.abs(), "{} {v} {back}", d.key);
        }
    }

    #[test]
    fn bitmaps() {
        let p = bitmap_pids(0, &[0xBE, 0x1F, 0xA8, 0x13]);
        assert_eq!(&p[..7], &[0x01, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0C]);
        assert!(p.contains(&0x20));
        assert_eq!(bitmap_bytes(0, &p), [0xBE, 0x1F, 0xA8, 0x13]);
        assert_eq!(
            bitmap_pids(0x20, &bitmap_bytes(0x20, &[0x21, 0x40])),
            vec![0x21, 0x40]
        );
    }
}
