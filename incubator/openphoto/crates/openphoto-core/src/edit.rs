use crate::color::REF_TEMP;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Hsl {
    pub h: f32,
    pub s: f32,
    pub l: f32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for Crop {
    fn default() -> Crop {
        Crop {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Sharpen {
    pub amount: f32,
    pub radius: f32,
    pub threshold: f32,
}

impl Default for Sharpen {
    fn default() -> Sharpen {
        Sharpen {
            amount: 0.0,
            radius: 1.0,
            threshold: 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Denoise {
    pub luma: f32,
    pub chroma: f32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Vignette {
    pub amount: f32,
    pub midpoint: f32,
    pub feather: f32,
}

impl Default for Vignette {
    fn default() -> Vignette {
        Vignette {
            amount: 0.0,
            midpoint: 50.0,
            feather: 50.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Lens {
    pub distortion: f32,
    pub vignetting: f32,
    pub ca_red: f32,
    pub ca_blue: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Edit {
    pub temperature: f32,
    pub tint: f32,
    pub exposure: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub saturation: f32,
    pub vibrance: f32,
    pub curve: Vec<[f32; 2]>,
    pub hsl: [Hsl; 8],
    pub crop: Crop,
    pub angle: f32,
    pub rotate: u32,
    pub flip: bool,
    pub sharpen: Sharpen,
    pub denoise: Denoise,
    pub vignette: Vignette,
    pub lens: Lens,
}

impl Default for Edit {
    fn default() -> Edit {
        Edit {
            temperature: REF_TEMP,
            tint: 0.0,
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            saturation: 0.0,
            vibrance: 0.0,
            curve: vec![[0.0, 0.0], [1.0, 1.0]],
            hsl: [Hsl::default(); 8],
            crop: Crop::default(),
            angle: 0.0,
            rotate: 0,
            flip: false,
            sharpen: Sharpen::default(),
            denoise: Denoise::default(),
            vignette: Vignette::default(),
            lens: Lens::default(),
        }
    }
}

pub const GROUPS: [&str; 10] = [
    "white_balance",
    "exposure",
    "tone",
    "curve",
    "presence",
    "hsl",
    "geometry",
    "detail",
    "vignette",
    "lens",
];

pub const BANDS: [&str; 8] = [
    "red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta",
];

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OutSpace {
    #[default]
    Srgb,
    DisplayP3,
}

fn check(field: &str, v: f32, lo: f32, hi: f32) -> Result<()> {
    if !v.is_finite() || v < lo || v > hi {
        return Err(Error::new(
            "out_of_range",
            format!("{field} must be between {lo} and {hi}"),
        )
        .with("field", field)
        .with("min", lo as f64)
        .with("max", hi as f64));
    }
    Ok(())
}

impl Edit {
    pub fn validate(&self) -> Result<()> {
        check("temperature", self.temperature, 2000.0, 25000.0)?;
        check("tint", self.tint, -150.0, 150.0)?;
        check("exposure", self.exposure, -5.0, 5.0)?;
        for (f, v) in [
            ("contrast", self.contrast),
            ("highlights", self.highlights),
            ("shadows", self.shadows),
            ("whites", self.whites),
            ("blacks", self.blacks),
            ("saturation", self.saturation),
            ("vibrance", self.vibrance),
            ("vignette.amount", self.vignette.amount),
            ("lens.distortion", self.lens.distortion),
            ("lens.ca_red", self.lens.ca_red),
            ("lens.ca_blue", self.lens.ca_blue),
        ] {
            check(f, v, -100.0, 100.0)?;
        }
        for b in &self.hsl {
            check("hsl", b.h, -100.0, 100.0)?;
            check("hsl", b.s, -100.0, 100.0)?;
            check("hsl", b.l, -100.0, 100.0)?;
        }
        for (f, v) in [
            ("vignette.midpoint", self.vignette.midpoint),
            ("vignette.feather", self.vignette.feather),
            ("lens.vignetting", self.lens.vignetting),
            ("denoise.luma", self.denoise.luma),
            ("denoise.chroma", self.denoise.chroma),
            ("sharpen.threshold", self.sharpen.threshold),
        ] {
            check(f, v, 0.0, 100.0)?;
        }
        check("sharpen.amount", self.sharpen.amount, 0.0, 150.0)?;
        check("sharpen.radius", self.sharpen.radius, 0.5, 3.0)?;
        check("angle", self.angle, -45.0, 45.0)?;
        if !matches!(self.rotate, 0 | 90 | 180 | 270) {
            return Err(Error::invalid("rotate", "rotate must be 0, 90, 180 or 270"));
        }
        let c = &self.crop;
        if [c.x, c.y, c.w, c.h].iter().any(|v| !v.is_finite())
            || c.x < 0.0
            || c.y < 0.0
            || c.w < 0.01
            || c.h < 0.01
            || c.x + c.w > 1.0001
            || c.y + c.h > 1.0001
        {
            return Err(Error::invalid("crop", "crop must lie inside the image"));
        }
        if self.curve.len() < 2 || self.curve.len() > 16 {
            return Err(Error::invalid("curve", "a curve has 2 to 16 points"));
        }
        let mut last = -1.0;
        for p in &self.curve {
            if !(0.0..=1.0).contains(&p[0]) || !(0.0..=1.0).contains(&p[1]) || p[0] <= last {
                return Err(Error::invalid(
                    "curve",
                    "curve points must be inside 0..1 with increasing input",
                ));
            }
            last = p[0];
        }
        Ok(())
    }

    pub fn curve_is_identity(&self) -> bool {
        self.curve.iter().all(|p| (p[0] - p[1]).abs() < 1e-6)
    }

    pub fn is_default(&self) -> bool {
        *self == Edit::default()
    }

    pub fn merge(&mut self, src: &Edit, groups: &[String]) {
        for g in groups {
            match g.as_str() {
                "white_balance" => {
                    self.temperature = src.temperature;
                    self.tint = src.tint;
                }
                "exposure" => self.exposure = src.exposure,
                "tone" => {
                    self.contrast = src.contrast;
                    self.highlights = src.highlights;
                    self.shadows = src.shadows;
                    self.whites = src.whites;
                    self.blacks = src.blacks;
                }
                "curve" => self.curve = src.curve.clone(),
                "presence" => {
                    self.saturation = src.saturation;
                    self.vibrance = src.vibrance;
                }
                "hsl" => self.hsl = src.hsl,
                "geometry" => {
                    self.crop = src.crop;
                    self.angle = src.angle;
                    self.rotate = src.rotate;
                    self.flip = src.flip;
                }
                "detail" => {
                    self.sharpen = src.sharpen;
                    self.denoise = src.denoise;
                }
                "vignette" => self.vignette = src.vignette,
                "lens" => self.lens = src.lens,
                _ => {}
            }
        }
    }

    pub fn changed_groups(&self) -> Vec<&'static str> {
        let d = Edit::default();
        GROUPS
            .iter()
            .copied()
            .filter(|g| {
                let mut x = d.clone();
                x.merge(self, &[g.to_string()]);
                x != d
            })
            .collect()
    }
}

pub fn check_groups(groups: &[String]) -> Result<()> {
    for g in groups {
        if !GROUPS.contains(&g.as_str()) {
            return Err(
                Error::invalid("groups", format!("unknown group {g}")).with("group", g.as_str())
            );
        }
    }
    Ok(())
}

pub fn parse(v: &serde_json::Value) -> Result<Edit> {
    let e: Edit = serde_json::from_value(v.clone())
        .map_err(|e| Error::invalid("edit", format!("edit: {e}")))?;
    e.validate()?;
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trips_and_validates() {
        let e = Edit::default();
        e.validate().unwrap();
        let j = serde_json::to_value(&e).unwrap();
        assert_eq!(parse(&j).unwrap(), e);
        assert_eq!(parse(&serde_json::json!({})).unwrap(), e);
        assert!(e.is_default() && e.curve_is_identity());
    }

    #[test]
    fn rejects_out_of_range() {
        let e = parse(&serde_json::json!({ "exposure": 9 })).unwrap_err();
        assert_eq!(e.code, "out_of_range");
        assert!(parse(&serde_json::json!({ "rotate": 45 })).is_err());
        assert!(parse(&serde_json::json!({ "curve": [[0, 0], [0, 1]] })).is_err());
        assert!(parse(&serde_json::json!({ "crop": { "x": 0.5, "w": 0.8 } })).is_err());
    }

    #[test]
    fn merge_copies_only_selected_groups() {
        let src = Edit {
            exposure: 1.0,
            temperature: 3000.0,
            contrast: 20.0,
            ..Edit::default()
        };
        let mut dst = Edit::default();
        dst.merge(&src, &["exposure".into()]);
        assert_eq!(dst.exposure, 1.0);
        assert_eq!(dst.temperature, REF_TEMP);
        assert_eq!(
            src.changed_groups(),
            vec!["white_balance", "exposure", "tone"]
        );
    }
}
