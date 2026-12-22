const E6: &[u32] = &[10, 15, 22, 33, 47, 68];
const E12: &[u32] = &[10, 12, 15, 18, 22, 27, 33, 39, 47, 56, 68, 82];
const E24: &[u32] = &[
    10, 11, 12, 13, 15, 16, 18, 20, 22, 24, 27, 30, 33, 36, 39, 43, 47, 51, 56, 62, 68, 75, 82, 91,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferred {
    pub mantissa: u32,
    pub exp: i32,
}

impl Preferred {
    pub fn value(&self) -> f64 {
        let m = f64::from(self.mantissa);
        if self.exp < 0 {
            m / 10f64.powi(-self.exp)
        } else {
            m * 10f64.powi(self.exp)
        }
    }

    pub fn to_digits(&mut self, digits: u32) -> bool {
        let (lo, hi) = (10u32.pow(digits - 1), 10u32.pow(digits));
        while self.mantissa < lo {
            self.mantissa *= 10;
            self.exp -= 1;
        }
        while self.mantissa >= hi {
            if !self.mantissa.is_multiple_of(10) {
                return false;
            }
            self.mantissa /= 10;
            self.exp += 1;
        }
        true
    }
}

pub fn values(series: &str) -> Vec<u32> {
    let computed = |n: u32| {
        (0..n)
            .map(|i| (100.0 * 10f64.powf(f64::from(i) / f64::from(n))).round() as u32)
            .collect()
    };
    match series {
        "E6" => E6.to_vec(),
        "E12" => E12.to_vec(),
        "E48" => computed(48),
        "E96" => computed(96),
        _ => E24.to_vec(),
    }
}

fn candidates(series: &str, r: f64) -> Vec<Preferred> {
    let v = values(series);
    let digits = if v[0] == 10 { 1 } else { 2 };
    let decade = r.log10().floor() as i32;
    (decade - 1..=decade + 1)
        .flat_map(|d| {
            v.iter().map(move |m| Preferred {
                mantissa: *m,
                exp: d - digits,
            })
        })
        .collect()
}

pub fn nearest(series: &str, r: f64) -> Preferred {
    let all = candidates(series, r);
    let mut best = all[0];
    for p in all {
        if (p.value() - r).abs() <= (best.value() - r).abs() + r * 1e-12 {
            best = p;
        }
    }
    best
}

pub fn next_up(series: &str, r: f64) -> Preferred {
    let all = candidates(series, r);
    all.iter()
        .copied()
        .find(|p| p.value() >= r * (1.0 - 1e-9))
        .unwrap_or(all[all.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_have_their_number_of_values_in_rising_order() {
        for (s, n) in [
            ("E6", 6),
            ("E12", 12),
            ("E24", 24),
            ("E48", 48),
            ("E96", 96),
        ] {
            let v = values(s);
            assert_eq!(v.len(), n, "{s}");
            assert!(v.windows(2).all(|w| w[0] < w[1]), "{s}");
        }
        let e24 = values("E24");
        assert!(values("E12").iter().all(|x| e24.contains(x)));
        assert!(values("E6").iter().all(|x| e24.contains(x)));
        let e96 = values("E96");
        assert!(values("E48").iter().all(|x| e96.contains(x)));
        assert_eq!(&e96[..5], &[100, 102, 105, 107, 110]);
        assert_eq!(e96[95], 976);
    }

    #[test]
    fn nearest_and_next_value() {
        assert_eq!(nearest("E24", 4800.0).value(), 4700.0);
        assert_eq!(nearest("E12", 96.0).value(), 100.0);
        assert_eq!(nearest("E24", 1.25).value(), 1.3);
        assert_eq!(nearest("E96", 0.4990).value(), 0.499);
        assert_eq!(next_up("E24", 300.0).value(), 300.0);
        assert_eq!(next_up("E12", 300.0).value(), 330.0);
        assert_eq!(next_up("E6", 690.0).value(), 1000.0);
        for r in [1e-320, 1e-300, 1e300, f64::MAX] {
            nearest("E24", r).value();
            next_up("E96", r).value();
        }
    }

    #[test]
    fn digits_are_expanded_or_reduced_only_without_loss() {
        let mut p = Preferred {
            mantissa: 47,
            exp: 2,
        };
        assert!(p.to_digits(3));
        assert_eq!((p.mantissa, p.exp), (470, 1));
        assert!(p.to_digits(2));
        assert_eq!((p.mantissa, p.exp), (47, 2));
        let mut p = Preferred {
            mantissa: 475,
            exp: 0,
        };
        assert!(!p.to_digits(2));
    }
}
