use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Fuel {
    #[default]
    Petrol,
    Diesel,
    Other,
}

impl Fuel {
    pub fn parse(s: &str) -> Option<Fuel> {
        match s {
            "petrol" => Some(Fuel::Petrol),
            "diesel" => Some(Fuel::Diesel),
            "other" => Some(Fuel::Other),
            _ => None,
        }
    }
    pub fn from_obd(t: Option<&str>) -> Fuel {
        match t {
            Some("gasoline" | "bifuel_gasoline" | "hybrid_gasoline") => Fuel::Petrol,
            Some("diesel" | "hybrid_diesel" | "bifuel_diesel") => Fuel::Diesel,
            Some(_) => Fuel::Other,
            None => Fuel::Petrol,
        }
    }
}

pub const PETROL_AFR: f64 = 14.7;
pub const PETROL_DENSITY: f64 = 745.0;
pub const DIESEL_DENSITY: f64 = 832.0;
pub const AIR_MOLAR_MASS: f64 = 28.97;
pub const GAS_CONSTANT: f64 = 8.314;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Params {
    pub fuel: Fuel,
    pub displacement_l: Option<f64>,
    pub volumetric_efficiency: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            fuel: Fuel::Petrol,
            displacement_l: None,
            volumetric_efficiency: 0.85,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Estimate {
    pub available: bool,
    pub method: Option<&'static str>,
    pub l_per_h: Option<f64>,
    pub l_per_100km: Option<f64>,
    pub air_g_s: Option<f64>,
    pub afr: Option<f64>,
    pub reason: Option<&'static str>,
}

fn none(reason: &'static str) -> Estimate {
    Estimate {
        available: false,
        method: None,
        l_per_h: None,
        l_per_100km: None,
        air_g_s: None,
        afr: None,
        reason: Some(reason),
    }
}

pub fn estimate(v: &BTreeMap<u8, f64>, p: &Params) -> Estimate {
    let speed = v.get(&0x0D).copied();
    let per_100 = |lph: f64| speed.filter(|s| *s >= 5.0).map(|s| lph / s * 100.0);
    if let Some(rate) = v.get(&0x5E).copied() {
        return Estimate {
            available: true,
            method: Some("ecu_fuel_rate"),
            l_per_h: Some(rate),
            l_per_100km: per_100(rate),
            air_g_s: None,
            afr: None,
            reason: speed.is_none().then_some("no_speed"),
        };
    }
    match p.fuel {
        Fuel::Diesel => return none("diesel_needs_fuel_rate"),
        Fuel::Other => return none("fuel_unsupported"),
        Fuel::Petrol => {}
    }
    let (air, method) = if let Some(maf) = v.get(&0x10).copied() {
        (maf, "maf")
    } else if let (Some(map), Some(iat), Some(rpm)) = (v.get(&0x0B), v.get(&0x0F), v.get(&0x0C)) {
        let Some(disp) = p.displacement_l else {
            return none("needs_displacement");
        };
        let t = iat + 273.15;
        (
            rpm / 120.0 * p.volumetric_efficiency * disp * map * AIR_MOLAR_MASS
                / (GAS_CONSTANT * t),
            "speed_density",
        )
    } else {
        return none("no_air_data");
    };
    let afr = PETROL_AFR
        * v.get(&0x44)
            .copied()
            .filter(|l| *l > 0.5 && *l < 1.6)
            .unwrap_or(1.0);
    let lph = air / afr / PETROL_DENSITY * 3600.0;
    Estimate {
        available: true,
        method: Some(method),
        l_per_h: Some(lph),
        l_per_100km: per_100(lph),
        air_g_s: Some(air),
        afr: Some(afr),
        reason: speed.is_none().then_some("no_speed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(x: &[(u8, f64)]) -> BTreeMap<u8, f64> {
        x.iter().copied().collect()
    }

    #[test]
    fn maf_formula() {
        let e = estimate(
            &m(&[(0x10, 14.7 * 745.0 / 3600.0 * 6.0), (0x0D, 100.0)]),
            &Params::default(),
        );
        assert_eq!(e.method, Some("maf"));
        assert!((e.l_per_h.unwrap() - 6.0).abs() < 1e-9);
        assert!((e.l_per_100km.unwrap() - 6.0).abs() < 1e-9);
        let idle = estimate(&m(&[(0x10, 3.0), (0x0D, 0.0)]), &Params::default());
        assert!(idle.l_per_100km.is_none() && idle.l_per_h.is_some());
    }

    #[test]
    fn speed_density_and_limits() {
        let p = Params {
            displacement_l: Some(2.0),
            ..Params::default()
        };
        let e = estimate(
            &m(&[(0x0B, 100.0), (0x0F, 25.0), (0x0C, 3000.0), (0x0D, 80.0)]),
            &p,
        );
        assert_eq!(e.method, Some("speed_density"));
        let air = 3000.0 / 120.0 * 0.85 * 2.0 * 100.0 * 28.97 / (8.314 * 298.15);
        assert!((e.air_g_s.unwrap() - air).abs() < 1e-9);
        assert_eq!(
            estimate(
                &m(&[(0x0B, 100.0), (0x0F, 25.0), (0x0C, 3000.0)]),
                &Params::default()
            )
            .reason,
            Some("needs_displacement")
        );
        let d = Params {
            fuel: Fuel::Diesel,
            ..Params::default()
        };
        assert_eq!(
            estimate(&m(&[(0x10, 20.0)]), &d).reason,
            Some("diesel_needs_fuel_rate")
        );
        assert_eq!(
            estimate(&m(&[(0x5E, 2.5)]), &d).method,
            Some("ecu_fuel_rate")
        );
        assert_eq!(
            estimate(&m(&[]), &Params::default()).reason,
            Some("no_air_data")
        );
    }
}
