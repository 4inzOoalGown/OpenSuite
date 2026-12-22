use crate::boolean::closed_manifold;
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};

pub const DENSITIES: [(&str, f64); 4] =
    [("pla", 1.24), ("petg", 1.27), ("abs", 1.04), ("tpu", 1.21)];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialOpts {
    pub kind: String,
    pub density: f64,
    pub infill_percent: f64,
    pub wall_mm: f64,
}

impl Default for MaterialOpts {
    fn default() -> Self {
        MaterialOpts {
            kind: "pla".into(),
            density: DENSITIES[0].1,
            infill_percent: 15.0,
            wall_mm: 1.2,
        }
    }
}

impl MaterialOpts {
    pub fn density(&self) -> f64 {
        DENSITIES
            .iter()
            .find(|d| d.0 == self.kind)
            .map(|d| d.1)
            .unwrap_or(self.density)
    }
    pub fn valid(&self) -> bool {
        (self.kind == "own" || DENSITIES.iter().any(|d| d.0 == self.kind))
            && self.density > 0.0
            && self.density <= 30.0
            && (0.0..=100.0).contains(&self.infill_percent)
            && self.wall_mm >= 0.0
            && self.wall_mm <= 100.0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub volume_cm3: Option<f64>,
    pub solid_g: Option<f64>,
    pub printed_g: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Amount {
    pub volume: Option<f64>,
    pub area: f64,
}

pub fn measure(m: &Mesh) -> Amount {
    let volume = closed_manifold(m).then(|| m.signed_volume());
    Amount {
        volume: volume.filter(|v| *v > 0.0),
        area: m.area(),
    }
}

/// Rough estimate: walls of the given thickness, the rest filled by the infill share
pub fn estimate(a: &Amount, unit_mm: f64, o: &MaterialOpts) -> Material {
    let Some(v) = a.volume else {
        return Material {
            volume_cm3: None,
            solid_g: None,
            printed_g: None,
        };
    };
    let v = v * unit_mm.powi(3);
    let shell = (a.area * unit_mm * unit_mm * o.wall_mm).min(v);
    let used = shell + (v - shell) * o.infill_percent / 100.0;
    let g = |mm3: f64| Some(mm3 / 1000.0 * o.density());
    Material {
        volume_cm3: Some(v / 1000.0),
        solid_g: g(v),
        printed_g: g(used),
    }
}
