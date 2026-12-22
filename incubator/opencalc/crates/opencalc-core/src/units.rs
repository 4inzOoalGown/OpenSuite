use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dim {
    Voltage,
    Current,
    Resistance,
    Conductance,
    Power,
    ApparentPower,
    ReactivePower,
    Frequency,
    AngularFrequency,
    Time,
    Capacitance,
    Inductance,
    Length,
    Area,
    Energy,
    Resistivity,
    ResistancePerLength,
    Temperature,
    TempCoeff,
    Ratio,
    Percent,
    Angle,
    Money,
    Tariff,
    Charge,
    Years,
    SpecificYield,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Unit {
    pub sym: &'static str,
    pub factor: f64,
    #[serde(skip)]
    pub auto: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<&'static str>,
}

const fn u(sym: &'static str, factor: f64) -> Unit {
    Unit {
        sym,
        factor,
        auto: true,
        currency: None,
    }
}

const fn fixed(sym: &'static str, factor: f64) -> Unit {
    Unit {
        sym,
        factor,
        auto: false,
        currency: None,
    }
}

const fn money(sym: &'static str, factor: f64, currency: &'static str) -> Unit {
    Unit {
        sym,
        factor,
        auto: false,
        currency: Some(currency),
    }
}

const VOLTAGE: &[Unit] = &[u("mV", 1e-3), u("V", 1.0), u("kV", 1e3)];
const CURRENT: &[Unit] = &[u("µA", 1e-6), u("mA", 1e-3), u("A", 1.0), u("kA", 1e3)];
const RESISTANCE: &[Unit] = &[u("mΩ", 1e-3), u("Ω", 1.0), u("kΩ", 1e3), u("MΩ", 1e6)];
const CONDUCTANCE: &[Unit] = &[u("µS", 1e-6), u("mS", 1e-3), u("S", 1.0)];
const POWER: &[Unit] = &[u("mW", 1e-3), u("W", 1.0), u("kW", 1e3), u("MW", 1e6)];
const APPARENT: &[Unit] = &[u("VA", 1.0), u("kVA", 1e3), u("MVA", 1e6)];
const REACTIVE: &[Unit] = &[u("var", 1.0), u("kvar", 1e3), u("Mvar", 1e6)];
const FREQUENCY: &[Unit] = &[u("Hz", 1.0), u("kHz", 1e3), u("MHz", 1e6)];
const ANGULAR: &[Unit] = &[fixed("rad/s", 1.0)];
const TIME: &[Unit] = &[
    u("µs", 1e-6),
    u("ms", 1e-3),
    u("s", 1.0),
    fixed("min", 60.0),
    fixed("h", 3600.0),
];
const CAPACITANCE: &[Unit] = &[
    u("pF", 1e-12),
    u("nF", 1e-9),
    u("µF", 1e-6),
    u("mF", 1e-3),
    u("F", 1.0),
];
const INDUCTANCE: &[Unit] = &[u("µH", 1e-6), u("mH", 1e-3), u("H", 1.0)];
const LENGTH: &[Unit] = &[fixed("mm", 1e-3), fixed("m", 1.0), fixed("km", 1e3)];
const AREA: &[Unit] = &[fixed("mm²", 1.0)];
const ENERGY: &[Unit] = &[u("Wh", 1.0), u("kWh", 1e3), u("MWh", 1e6)];
const RESISTIVITY: &[Unit] = &[fixed("Ω·mm²/m", 1.0), fixed("Ω·m", 1e6)];
const RPL: &[Unit] = &[fixed("Ω/km", 1.0), fixed("mΩ/m", 1.0), fixed("Ω/m", 1e3)];
const TEMPERATURE: &[Unit] = &[fixed("°C", 1.0)];
const TEMPCOEFF: &[Unit] = &[fixed("1/K", 1.0)];
const RATIO: &[Unit] = &[fixed("", 1.0)];
const PERCENT: &[Unit] = &[fixed("%", 1.0)];
const ANGLE: &[Unit] = &[fixed("°", 1.0)];
const CHARGE: &[Unit] = &[u("mAh", 1e-3), u("Ah", 1.0)];
const YEARS: &[Unit] = &[fixed("a", 1.0)];
const SPECIFIC_YIELD: &[Unit] = &[fixed("kWh/kW", 1.0)];
const MONEY: &[Unit] = &[money("CHF", 1.0, "CHF"), money("EUR", 1.0, "EUR")];
const TARIFF: &[Unit] = &[
    money("CHF/kWh", 1.0, "CHF"),
    money("Rp./kWh", 0.01, "CHF"),
    money("EUR/kWh", 1.0, "EUR"),
    money("ct/kWh", 0.01, "EUR"),
];

impl Dim {
    pub fn units(self) -> &'static [Unit] {
        match self {
            Dim::Voltage => VOLTAGE,
            Dim::Current => CURRENT,
            Dim::Resistance => RESISTANCE,
            Dim::Conductance => CONDUCTANCE,
            Dim::Power => POWER,
            Dim::ApparentPower => APPARENT,
            Dim::ReactivePower => REACTIVE,
            Dim::Frequency => FREQUENCY,
            Dim::AngularFrequency => ANGULAR,
            Dim::Time => TIME,
            Dim::Capacitance => CAPACITANCE,
            Dim::Inductance => INDUCTANCE,
            Dim::Length => LENGTH,
            Dim::Area => AREA,
            Dim::Energy => ENERGY,
            Dim::Resistivity => RESISTIVITY,
            Dim::ResistancePerLength => RPL,
            Dim::Temperature => TEMPERATURE,
            Dim::TempCoeff => TEMPCOEFF,
            Dim::Ratio => RATIO,
            Dim::Percent => PERCENT,
            Dim::Angle => ANGLE,
            Dim::Money => MONEY,
            Dim::Tariff => TARIFF,
            Dim::Charge => CHARGE,
            Dim::Years => YEARS,
            Dim::SpecificYield => SPECIFIC_YIELD,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Dim::Voltage => "voltage",
            Dim::Current => "current",
            Dim::Resistance => "resistance",
            Dim::Conductance => "conductance",
            Dim::Power => "power",
            Dim::ApparentPower => "apparent_power",
            Dim::ReactivePower => "reactive_power",
            Dim::Frequency => "frequency",
            Dim::AngularFrequency => "angular_frequency",
            Dim::Time => "time",
            Dim::Capacitance => "capacitance",
            Dim::Inductance => "inductance",
            Dim::Length => "length",
            Dim::Area => "area",
            Dim::Energy => "energy",
            Dim::Resistivity => "resistivity",
            Dim::ResistancePerLength => "resistance_per_length",
            Dim::Temperature => "temperature",
            Dim::TempCoeff => "temp_coeff",
            Dim::Ratio => "ratio",
            Dim::Percent => "percent",
            Dim::Angle => "angle",
            Dim::Money => "money",
            Dim::Tariff => "tariff",
            Dim::Charge => "charge",
            Dim::Years => "years",
            Dim::SpecificYield => "specific_yield",
        }
    }

    pub fn unit(self, sym: &str) -> Option<Unit> {
        let n = normalize(sym);
        self.units().iter().copied().find(|x| x.sym == n)
    }

    pub fn auto(self, value: f64, currency: Option<&str>) -> Unit {
        let list = self.units();
        if let Some(c) = currency {
            if let Some(x) = list
                .iter()
                .find(|x| x.currency == Some(c) && x.factor == 1.0)
            {
                return *x;
            }
        }
        let autos: Vec<Unit> = list.iter().copied().filter(|x| x.auto).collect();
        if autos.is_empty() {
            return list
                .iter()
                .copied()
                .find(|x| x.factor == 1.0)
                .unwrap_or(list[0]);
        }
        let a = value.abs();
        if a == 0.0 || !a.is_finite() {
            return autos
                .iter()
                .copied()
                .find(|x| x.factor == 1.0)
                .unwrap_or(autos[0]);
        }
        let mut best = autos[0];
        for x in autos {
            if a >= x.factor * (1.0 - 1e-12) {
                best = x;
            }
        }
        best
    }
}

pub fn normalize(sym: &str) -> String {
    let s: String = sym.trim().chars().filter(|c| !c.is_whitespace()).collect();
    let s = s
        .replace('\u{2126}', "Ω")
        .replace('\u{03bc}', "µ")
        .replace("mm2", "mm²")
        .replace("Ohm", "Ω")
        .replace("ohm", "Ω")
        .replace("OHM", "Ω")
        .replace("Rp/", "Rp./")
        .replace("degC", "°C")
        .replace('*', "·");
    let s = match s.as_str() {
        "VAr" | "VAR" => "var".to_string(),
        "kVAr" | "kVAR" => "kvar".to_string(),
        "MVAr" | "MVAR" => "Mvar".to_string(),
        "Ω·mm2/m" | "Ωmm²/m" | "Ωmm2/m" => "Ω·mm²/m".to_string(),
        "Ωm" => "Ω·m".to_string(),
        _ => s,
    };
    if let Some(rest) = s.strip_prefix('u') {
        if !rest.is_empty() && rest != "nit" {
            return format!("µ{rest}");
        }
    }
    s
}

pub fn convert(value: f64, from: Unit, to: Unit) -> f64 {
    if from.factor == to.factor {
        value
    } else {
        value * from.factor / to.factor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_resolve_to_the_canonical_symbol() {
        assert_eq!(Dim::Resistance.unit("kOhm").unwrap().sym, "kΩ");
        assert_eq!(Dim::Resistance.unit("k\u{2126}").unwrap().sym, "kΩ");
        assert_eq!(Dim::Capacitance.unit("uF").unwrap().sym, "µF");
        assert_eq!(Dim::Capacitance.unit("\u{03bc}F").unwrap().sym, "µF");
        assert_eq!(Dim::Area.unit("mm2").unwrap().sym, "mm²");
        assert_eq!(Dim::ReactivePower.unit("kVAr").unwrap().sym, "kvar");
        assert_eq!(Dim::Resistivity.unit("Ohm*mm2/m").unwrap().sym, "Ω·mm²/m");
        assert_eq!(Dim::Tariff.unit("Rp/kWh").unwrap().sym, "Rp./kWh");
    }

    #[test]
    fn units_of_another_dimension_are_rejected() {
        assert!(Dim::Voltage.unit("A").is_none());
        assert!(Dim::Voltage.unit("kA").is_none());
        assert!(Dim::Current.unit("V").is_none());
        assert!(Dim::Power.unit("VA").is_none());
        assert!(Dim::ApparentPower.unit("W").is_none());
        assert!(Dim::Length.unit("mm²").is_none());
    }

    #[test]
    fn conversions_use_the_prefix_factor() {
        let v = Dim::Voltage;
        assert_eq!(
            convert(0.4, v.unit("kV").unwrap(), v.unit("V").unwrap()),
            400.0
        );
        let c = Dim::Capacitance;
        assert!((convert(10.0, c.unit("µF").unwrap(), c.unit("F").unwrap()) - 1e-5).abs() < 1e-18);
        let t = Dim::Time;
        assert_eq!(
            convert(30.0, t.unit("min").unwrap(), t.unit("h").unwrap()),
            0.5
        );
        let r = Dim::Resistivity;
        assert!(
            (convert(
                1.7241e-8,
                r.unit("Ω·m").unwrap(),
                r.unit("Ω·mm²/m").unwrap()
            ) - 0.017241)
                .abs()
                < 1e-12
        );
        let tr = Dim::Tariff;
        assert_eq!(
            convert(
                27.5,
                tr.unit("Rp./kWh").unwrap(),
                tr.unit("CHF/kWh").unwrap()
            ),
            0.275
        );
    }

    #[test]
    fn auto_prefix_keeps_the_mantissa_between_1_and_1000() {
        assert_eq!(Dim::Current.auto(0.048936, None).sym, "mA");
        assert_eq!(Dim::Current.auto(5080.7, None).sym, "kA");
        assert_eq!(Dim::Current.auto(460.0, None).sym, "A");
        assert_eq!(Dim::Capacitance.auto(2.2929e-4, None).sym, "µF");
        assert_eq!(Dim::Time.auto(0.02, None).sym, "ms");
        assert_eq!(Dim::Time.auto(7200.0, None).sym, "s");
        assert_eq!(Dim::Resistance.auto(1.0, None).sym, "Ω");
        assert_eq!(Dim::Resistance.auto(1e-9, None).sym, "mΩ");
        assert_eq!(Dim::Money.auto(1.93, Some("EUR")).sym, "EUR");
    }
}
