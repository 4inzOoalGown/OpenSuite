use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Estimate {
    pub score: u8,
    pub guesses_log10: f64,
    pub charset_bits: f64,
    pub length: usize,
    pub hints: Vec<&'static str>,
}

pub fn score(password: &str, user_inputs: &[&str]) -> u8 {
    if password.is_empty() {
        return 0;
    }
    let inputs: Vec<&str> = user_inputs
        .iter()
        .copied()
        .filter(|s| !s.is_empty())
        .collect();
    u8::from(zxcvbn::zxcvbn(password, &inputs).score())
}

pub fn charset_bits(password: &str) -> f64 {
    let mut pool = 0u32;
    let (mut lo, mut up, mut di, mut sy, mut other) = (false, false, false, false, false);
    for c in password.chars() {
        if c.is_ascii_lowercase() {
            lo = true;
        } else if c.is_ascii_uppercase() {
            up = true;
        } else if c.is_ascii_digit() {
            di = true;
        } else if c.is_ascii() {
            sy = true;
        } else {
            other = true;
        }
    }
    if lo {
        pool += 26;
    }
    if up {
        pool += 26;
    }
    if di {
        pool += 10;
    }
    if sy {
        pool += 33;
    }
    if other {
        pool += 100;
    }
    if pool == 0 {
        return 0.0;
    }
    password.chars().count() as f64 * f64::from(pool).log2()
}

pub fn estimate(password: &str, user_inputs: &[&str]) -> Estimate {
    let length = password.chars().count();
    let inputs: Vec<&str> = user_inputs
        .iter()
        .copied()
        .filter(|s| !s.is_empty())
        .collect();
    let (score, guesses_log10) = if password.is_empty() {
        (0, 0.0)
    } else {
        let e = zxcvbn::zxcvbn(password, &inputs);
        (u8::from(e.score()), e.guesses_log10())
    };
    let mut hints = Vec::new();
    if length < 12 {
        hints.push("short");
    }
    if !password.is_empty() && password.chars().all(|c| c.is_ascii_alphabetic()) && length < 20 {
        hints.push("letters_only");
    }
    if !password.is_empty() && password.chars().all(|c| c.is_ascii_digit()) {
        hints.push("digits_only");
    }
    if score <= 2 && !password.is_empty() {
        hints.push("guessable");
    }
    Estimate {
        score,
        guesses_log10,
        charset_bits: charset_bits(password),
        length,
        hints,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_order() {
        assert_eq!(score("", &[]), 0);
        assert!(score("password", &[]) <= 1);
        assert!(score("123456", &[]) <= 1);
        assert!(score("correct-Horse-battery-staple-91!", &[]) >= 4);
        assert!(score("jane.doe1990", &["jane.doe1990"]) <= 1);
    }

    #[test]
    fn charset() {
        assert_eq!(charset_bits(""), 0.0);
        assert!((charset_bits("aaaa") - 4.0 * 26f64.log2()).abs() < 1e-9);
        assert!((charset_bits("aA1!") - 4.0 * 95f64.log2()).abs() < 1e-9);
        let e = estimate("abc", &[]);
        assert!(e.hints.contains(&"short") && e.hints.contains(&"letters_only"));
    }
}
