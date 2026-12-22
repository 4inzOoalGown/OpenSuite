use serde::{Deserialize, Serialize};

pub const STEPS: [f64; 3] = [0.1, 0.25, 0.5];
pub const PASS: f64 = 4.0;
pub const POINT_STEP: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Grade {
    pub points: f64,
    pub max: f64,
    pub step: f64,
    pub raw: f64,
    pub grade: f64,
    pub passed: bool,
}

pub fn valid_step(step: f64) -> bool {
    STEPS.iter().any(|s| (s - step).abs() < 1e-9)
}

pub fn round_to(value: f64, step: f64) -> f64 {
    let units = value / step;
    let n = (units + 1e-9).floor();
    let n = if units - n >= 0.5 - 1e-9 { n + 1.0 } else { n };
    let r = n * step;
    (r * 1000.0).round() / 1000.0
}

pub fn award(points: f64, share: f64) -> f64 {
    if share >= 1.0 {
        points
    } else {
        round_to(points * share.max(0.0), POINT_STEP).min(points)
    }
}

pub fn swiss(points: f64, max: f64, step: f64) -> Result<Grade, String> {
    if max.is_nan() || max <= 0.0 || !max.is_finite() {
        return Err("the maximum points must be greater than 0".into());
    }
    if !points.is_finite() || points < 0.0 || points > max + 1e-9 {
        return Err(format!("points must be between 0 and {max}"));
    }
    if !valid_step(step) {
        return Err("rounding must be 0.1, 0.25 or 0.5".into());
    }
    let raw = 1.0 + 5.0 * points / max;
    let grade = round_to(raw, step).clamp(1.0, 6.0);
    Ok(Grade {
        points,
        max,
        step,
        raw,
        grade,
        passed: grade >= PASS - 1e-9,
    })
}

pub fn formula(g: &Grade) -> String {
    format!(
        "grade = 1 + 5 × {} / {} = {:.3} → rounded to the nearest {} = {}",
        trim(g.points),
        trim(g.max),
        g.raw,
        trim(g.step),
        trim(g.grade)
    )
}

pub fn trim(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(p: f64, m: f64, s: f64) -> f64 {
        swiss(p, m, s).unwrap().grade
    }

    #[test]
    fn ends_and_pass_mark() {
        assert_eq!(g(0.0, 25.0, 0.5), 1.0);
        assert_eq!(g(25.0, 25.0, 0.5), 6.0);
        assert_eq!(g(15.0, 25.0, 0.5), 4.0);
        assert!(swiss(15.0, 25.0, 0.5).unwrap().passed);
        assert!(!swiss(12.0, 25.0, 0.5).unwrap().passed);
    }

    #[test]
    fn partial_points_are_rounded_to_hundredths() {
        assert_eq!(award(1.0, 1.0 / 3.0), 0.33);
        assert_eq!(award(1.0, 2.0 / 3.0), 0.67);
        assert_eq!(award(0.25, 0.5), 0.13);
        assert_eq!(award(2.0, 0.5), 1.0);
        assert_eq!(award(3.0, 0.0), 0.0);
        assert_eq!(award(1.2345, 1.0), 1.2345);
        assert_eq!(award(0.008, 0.9), 0.008);
    }

    #[test]
    fn halves_round_up() {
        assert_eq!(g(11.0, 20.0, 0.5), 4.0);
        assert_eq!(round_to(3.75, 0.5), 4.0);
        assert_eq!(round_to(3.7499, 0.5), 3.5);
        assert_eq!(round_to(3.875, 0.25), 4.0);
        assert_eq!(round_to(3.8749, 0.25), 3.75);
        assert_eq!(round_to(3.95, 0.1), 4.0);
        assert_eq!(round_to(3.9499, 0.1), 3.9);
        assert_eq!(round_to(4.25, 0.5), 4.5);
    }
}
