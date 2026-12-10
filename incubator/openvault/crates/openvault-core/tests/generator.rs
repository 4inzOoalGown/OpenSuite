use openvault_core::generator::{
    generate, words, Mode, Options, AMBIGUOUS, DIGITS, LOWER, SYMBOLS, UPPER,
};
use std::collections::HashMap;

fn chi_square(counts: &HashMap<char, usize>, alphabet: &str, total: usize) -> f64 {
    let k = alphabet.chars().count() as f64;
    let e = total as f64 / k;
    alphabet
        .chars()
        .map(|c| {
            let o = *counts.get(&c).unwrap_or(&0) as f64;
            (o - e) * (o - e) / e
        })
        .sum()
}

#[test]
fn character_distribution_is_uniform_enough() {
    let o = Options {
        length: 64,
        lower: true,
        upper: false,
        digits: false,
        symbols: false,
        ..Default::default()
    };
    let mut counts = HashMap::new();
    let mut total = 0;
    for _ in 0..1000 {
        let g = generate(&o).unwrap();
        for c in g.password.chars() {
            *counts.entry(c).or_insert(0) += 1;
            total += 1;
        }
    }
    assert!(counts.keys().all(|c| LOWER.contains(*c)));
    let x = chi_square(&counts, LOWER, total);
    assert!(x < 70.0, "chi-square {x} with 25 degrees of freedom");
}

#[test]
fn full_charset_distribution() {
    let o = Options {
        length: 50,
        ..Default::default()
    };
    let all = format!("{LOWER}{UPPER}{DIGITS}{SYMBOLS}");
    let mut counts = HashMap::new();
    let mut total = 0;
    for _ in 0..4000 {
        for c in generate(&o).unwrap().password.chars() {
            *counts.entry(c).or_insert(0) += 1;
            total += 1;
        }
    }
    let x = chi_square(&counts, &all, total);
    assert!(x < 160.0, "chi-square {x} with 93 degrees of freedom");
}

#[test]
fn every_selected_set_appears() {
    let o = Options {
        length: 4,
        ..Default::default()
    };
    for _ in 0..500 {
        let p = generate(&o).unwrap().password;
        for set in [LOWER, UPPER, DIGITS, SYMBOLS] {
            assert!(p.chars().any(|c| set.contains(c)), "{set}");
        }
    }
    let o = Options {
        length: 40,
        avoid_ambiguous: true,
        ..Default::default()
    };
    for _ in 0..200 {
        assert!(!generate(&o)
            .unwrap()
            .password
            .chars()
            .any(|c| AMBIGUOUS.contains(c)));
    }
}

#[test]
fn length_bounds() {
    for (len, ok) in [(3, false), (4, true), (128, true), (129, false)] {
        let o = Options {
            length: len,
            ..Default::default()
        };
        assert_eq!(generate(&o).is_ok(), ok, "{len}");
    }
    let o = Options {
        length: 4,
        lower: true,
        upper: true,
        digits: true,
        symbols: true,
        ..Default::default()
    };
    assert!(generate(&o).is_ok());
}

#[test]
fn passphrases() {
    let o = Options {
        mode: Mode::Words,
        words: 6,
        separator: "-".into(),
        ..Default::default()
    };
    let list = words();
    let mut first = HashMap::new();
    for _ in 0..3000 {
        let g = generate(&o).unwrap();
        let parts: Vec<&str> = g.password.split('-').collect();
        assert_eq!(parts.len(), 6);
        assert!(parts.iter().all(|p| list.contains(p)));
        *first.entry(parts[0].to_string()).or_insert(0usize) += 1;
        assert!((g.entropy_bits - 6.0 * 1500f64.log2()).abs() < 1e-9);
    }
    assert!(
        first.len() > 1000,
        "only {} distinct first words in 3000 draws",
        first.len()
    );
    let o = Options {
        mode: Mode::Words,
        words: 4,
        separator: " ".into(),
        capitalize: true,
        add_digit: true,
        ..Default::default()
    };
    let g = generate(&o).unwrap();
    let parts: Vec<&str> = g.password.split(' ').collect();
    assert_eq!(parts.len(), 4);
    assert!(parts
        .iter()
        .all(|p| p.chars().next().unwrap().is_ascii_uppercase()));
    assert_eq!(g.password.chars().filter(|c| c.is_ascii_digit()).count(), 1);
    for bad in ["abc", "\n"] {
        let o = Options {
            mode: Mode::Words,
            separator: bad.into(),
            ..Default::default()
        };
        assert!(generate(&o).is_err());
    }
}

#[test]
fn passwords_differ() {
    let o = Options::default();
    let a: Vec<String> = (0..100)
        .map(|_| generate(&o).unwrap().password.to_string())
        .collect();
    let mut b = a.clone();
    b.sort();
    b.dedup();
    assert_eq!(a.len(), b.len());
}
