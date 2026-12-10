use crate::clash::{Kind, Stats};
use crate::geom::{Aabb, Mat4, P3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq)]
pub struct Transform {
    #[serde(default)]
    pub tx: f64,
    #[serde(default)]
    pub ty: f64,
    #[serde(default)]
    pub tz: f64,
    #[serde(default)]
    pub rz_deg: f64,
    #[serde(default)]
    pub pivot: P3,
}

impl Transform {
    pub fn matrix(&self) -> Mat4 {
        let p = self.pivot;
        Mat4::translation([p[0] + self.tx, p[1] + self.ty, p[2] + self.tz])
            .mul(&Mat4::rot_z(self.rz_deg.to_radians()))
            .mul(&Mat4::translation([-p[0], -p[1], -p[2]]))
    }
    pub fn is_identity(&self) -> bool {
        self.tx == 0.0 && self.ty == 0.0 && self.tz == 0.0 && self.rz_deg == 0.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub path: String,
    pub name: String,
    pub discipline: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub added_at: i64,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SetSpec {
    #[serde(default)]
    pub models: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ERef {
    pub model: String,
    pub index: u32,
    pub guid: String,
    pub name: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClashRow {
    pub id: String,
    pub kind: Kind,
    pub value: f64,
    pub point: P3,
    pub region: Aabb,
    pub contained: bool,
    pub a: ERef,
    pub b: ERef,
    pub status: String,
    pub group: String,
    pub storey: String,
    #[serde(default)]
    pub issue: Option<String>,
    pub first_seen: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub at: i64,
    pub ms: f64,
    pub stats: Stats,
    pub clashes: Vec<ClashRow>,
    pub suppressed_openings: usize,
    pub skipped_hosted: usize,
    pub missing_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClashTest {
    pub id: String,
    pub name: String,
    pub a: SetSpec,
    pub b: SetSpec,
    pub tolerance: f64,
    pub clearance: f64,
    #[serde(default)]
    pub last: Option<RunResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Project {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub models: Vec<ModelEntry>,
    #[serde(default)]
    pub clash_tests: Vec<ClashTest>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_rotates_about_pivot() {
        let t = Transform {
            tx: 1.0,
            ty: 0.0,
            tz: 2.0,
            rz_deg: 90.0,
            pivot: [10.0, 0.0, 0.0],
        };
        let p = t.matrix().apply([11.0, 0.0, 0.0]);
        assert!(
            (p[0] - 11.0).abs() < 1e-9 && (p[1] - 1.0).abs() < 1e-9 && (p[2] - 2.0).abs() < 1e-9,
            "{p:?}"
        );
        let q = t.matrix().apply([10.0, 0.0, 0.0]);
        assert!((q[0] - 11.0).abs() < 1e-9 && q[1].abs() < 1e-9);
    }
}
