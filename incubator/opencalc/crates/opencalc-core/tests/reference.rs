use opencalc_core::calc::{evaluate, Kind, Outcome, Request};
use opencalc_core::{calcs, Lang};
use serde_json::{json, Map, Value};

fn req(calc: &str, mode: &str, vals: &[(&str, &str, &str)]) -> Request {
    let mut inputs = Map::new();
    for (k, v, u) in vals {
        let item = if let Some(c) = u.strip_prefix('=') {
            json!(c)
        } else {
            json!({ "value": v, "unit": u })
        };
        match inputs.get_mut(*k) {
            Some(Value::Array(a)) => a.push(item),
            _ if k.ends_with("[]") => {
                inputs.insert(k.trim_end_matches("[]").to_string(), json!([item]));
            }
            _ => {
                inputs.insert(k.to_string(), item);
            }
        }
    }
    Request {
        calc: calc.into(),
        mode: mode.into(),
        inputs,
    }
}

fn run_lang(calc: &str, mode: &str, vals: &[(&str, &str, &str)], lang: Lang) -> Outcome {
    evaluate(calcs::find(calc).unwrap(), &req(calc, mode, vals), lang, 4)
}

fn run(calc: &str, mode: &str, vals: &[(&str, &str, &str)]) -> Outcome {
    let o = run_lang(calc, mode, vals, Lang::En);
    assert!(o.ok, "{calc}: {:?}", o.errors);
    o
}

fn step(o: &Outcome, key: &str) -> f64 {
    o.steps
        .iter()
        .find(|s| s.key == key)
        .unwrap_or_else(|| panic!("no step {key}"))
        .value
}

fn text(o: &Outcome, key: &str) -> String {
    o.results
        .iter()
        .find(|r| r.key == key)
        .unwrap_or_else(|| panic!("no result {key}"))
        .text
        .clone()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1e-12), "{a} != {b}");
}

fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} != {b} (rel {rel})");
}

fn rejects(calc: &str, mode: &str, vals: &[(&str, &str, &str)], key: &str) -> String {
    let o = run_lang(calc, mode, vals, Lang::En);
    assert!(!o.ok, "{calc} accepted {vals:?}");
    assert!(o.steps.is_empty() && o.results.is_empty());
    let e = o
        .errors
        .iter()
        .find(|e| e.key == key)
        .unwrap_or_else(|| panic!("no error for {key}: {:?}", o.errors));
    e.message.clone()
}

const SQRT3: f64 = 1.732_050_807_568_877_2;

#[test]
fn ohm_current_230v_over_4k7_is_48_94_ma() {
    let o = run("ohm", "I", &[("U", "230", "V"), ("R", "4.7", "kΩ")]);
    close(step(&o, "I"), 230.0 / 4700.0);
    assert_eq!(text(&o, "I"), "48.94 mA");
    assert_eq!(o.conversions, vec!["R = 4.7 kΩ = 4,700 Ω"]);
    assert_eq!(o.steps[0].formula, "I = U / R");
    assert_eq!(o.steps[0].substituted, "I = 230 V / 4,700 Ω");
    assert_eq!(o.steps[0].result, "I ≈ 0.0489362 A");
    assert_eq!(o.results[0].sign, "≈");
    let de = run_lang(
        "ohm",
        "I",
        &[("U", "230", "V"), ("R", "4.7", "kΩ")],
        Lang::De,
    );
    assert_eq!(de.conversions, vec!["R = 4.7 kΩ = 4\u{2019}700 Ω"]);
    assert_eq!(de.steps[0].label, "Strom");
}

#[test]
fn ohm_voltage_10_ohm_times_2_5_a_is_25_v() {
    let o = run("ohm", "U", &[("R", "10", "Ω"), ("I", "2.5", "A")]);
    close(step(&o, "U"), 25.0);
    assert_eq!(text(&o, "U"), "25.00 V");
    assert_eq!(o.results[0].sign, "=");
}

#[test]
fn ohm_resistance_12_v_over_500_ma_is_24_ohm() {
    let o = run("ohm", "R", &[("U", "12", "V"), ("I", "500", "mA")]);
    close(step(&o, "R"), 24.0);
    assert_eq!(o.conversions, vec!["I = 500 mA = 0.5 A"]);
}

#[test]
fn power_three_formulas() {
    close(
        step(
            &run("power", "UI", &[("U", "230", "V"), ("I", "10", "A")]),
            "P",
        ),
        2300.0,
    );
    let o = run("power", "I2R", &[("I", "2", "A"), ("R", "50", "Ω")]);
    close(step(&o, "P"), 200.0);
    assert_eq!(o.steps[0].substituted, "P = (2 A)² · 50 Ω");
    let o = run("power", "U2R", &[("U", "230", "V"), ("R", "52.9", "Ω")]);
    close(step(&o, "P"), 1000.0);
    assert_eq!(text(&o, "P"), "1.000 kW");
}

#[test]
fn resistors_series_100_220_330_is_650_and_parallel_is_6600_over_116() {
    let vals = [("R[]", "100", "Ω"), ("R", "220", "Ω"), ("R", "0.33", "kΩ")];
    let s = run("resistors", "series", &vals);
    close(step(&s, "Req"), 650.0);
    assert_eq!(s.steps[0].formula, "R_eq = R_1 + R_2 + R_3");
    assert_eq!(s.conversions, vec!["R_3 = 0.33 kΩ = 330 Ω"]);
    let p = run("resistors", "parallel", &vals);
    close(step(&p, "G"), 116.0 / 6600.0);
    close(step(&p, "Req"), 6600.0 / 116.0);
    assert_eq!(text(&p, "Req"), "56.90 Ω");
}

#[test]
fn resistors_need_two_to_twenty_values() {
    rejects("resistors", "series", &[("R[]", "100", "Ω")], "R");
    let many: Vec<(&str, &str, &str)> = std::iter::once(("R[]", "1", "Ω"))
        .chain(std::iter::repeat_n(("R", "1", "Ω"), 20))
        .collect();
    rejects("resistors", "series", &many, "R");
    let e = run_lang(
        "resistors",
        "series",
        &[("R[]", "100", "Ω"), ("R", "-5", "Ω")],
        Lang::En,
    );
    assert_eq!(e.errors[0].index, Some(1));
}

#[test]
fn frequency_50_hz_is_20_ms_and_2_5_ms_is_400_hz() {
    let o = run("frequency", "T", &[("f", "50", "Hz")]);
    close(step(&o, "T"), 0.02);
    assert_eq!(text(&o, "T"), "20.00 ms");
    close(step(&o, "w"), 100.0 * std::f64::consts::PI);
    let o = run("frequency", "f", &[("T", "2.5", "ms")]);
    close(step(&o, "f"), 400.0);
}

#[test]
fn single_phase_230_v_10_a_cos_0_8() {
    let o = run(
        "ac1",
        "UI",
        &[("U", "230", "V"), ("I", "10", "A"), ("cosphi", "0.8", "")],
    );
    close(step(&o, "S"), 2300.0);
    close(step(&o, "P"), 1840.0);
    close(step(&o, "Q"), 1380.0);
    near(step(&o, "phi"), 36.869_897_645_844, 1e-12);
    assert_eq!(text(&o, "Q"), "1.380 kvar");
    assert_eq!(text(&o, "S"), "2.300 kVA");
}

#[test]
fn single_phase_current_from_2_kw_at_230_v_cos_0_9() {
    let o = run(
        "ac1",
        "P",
        &[("U", "230", "V"), ("P", "2", "kW"), ("cosphi", "0.9", "")],
    );
    close(step(&o, "S"), 2000.0 / 0.9);
    close(step(&o, "I"), 2000.0 / 207.0);
    close(step(&o, "Q"), 2000.0 / 0.9 * 0.19f64.sqrt());
    assert_eq!(text(&o, "I"), "9.662 A");
}

#[test]
fn three_phase_400_v_16_a_cos_0_85_star_and_delta() {
    let star = run(
        "ac3",
        "UI",
        &[
            ("U", "400", "V"),
            ("I", "16", "A"),
            ("cosphi", "0.85", ""),
            ("connection", "", "=star"),
        ],
    );
    close(step(&star, "S"), SQRT3 * 6400.0);
    near(step(&star, "S"), 11_085.125, 1e-7);
    near(step(&star, "P"), 9_422.356, 1e-6);
    near(step(&star, "Q"), 5_839.45, 1e-5);
    near(step(&star, "Uph"), 230.940, 1e-5);
    close(step(&star, "Iph"), 16.0);
    let delta = run(
        "ac3",
        "UI",
        &[
            ("U", "400", "V"),
            ("I", "16", "A"),
            ("cosphi", "0.85", ""),
            ("connection", "", "=delta"),
        ],
    );
    close(step(&delta, "Uph"), 400.0);
    near(step(&delta, "Iph"), 9.237_604, 1e-6);
    close(step(&delta, "P"), step(&star, "P"));
}

#[test]
fn three_phase_current_from_11_kw() {
    let o = run(
        "ac3",
        "P",
        &[("U", "400", "V"), ("P", "11", "kW"), ("cosphi", "0.85", "")],
    );
    near(step(&o, "I"), 18.678_98, 1e-6);
    assert_eq!(o.steps[1].formula, "I = S / (√3 · U)");
}

#[test]
fn three_phase_power_is_sqrt3_times_single_phase_at_the_same_u_and_i() {
    let vals = [("U", "400", "V"), ("I", "16", "A"), ("cosphi", "0.85", "")];
    let s1 = step(&run("ac1", "UI", &vals), "P");
    let s3 = step(&run("ac3", "UI", &vals), "P");
    close(s3 / s1, SQRT3);
}

#[test]
fn impedance_40_ohm_and_30_ohm_is_50_ohm() {
    let o = run("impedance", "RX", &[("R", "40", "Ω"), ("X", "30", "Ω")]);
    close(step(&o, "Z"), 50.0);
    near(step(&o, "phi"), 36.869_897_645_844, 1e-12);
    close(step(&o, "cosphi"), 0.8);
    let o = run("impedance", "RX", &[("R", "40", "Ω"), ("X", "-30", "Ω")]);
    near(step(&o, "phi"), -36.869_897_645_844, 1e-12);
    assert_eq!(o.steps[1].substituted, "φ = arctan((−30 Ω) / 40 Ω)");
    let o = run("impedance", "RX", &[("R", "0", "Ω"), ("X", "-30", "Ω")]);
    close(step(&o, "phi"), -90.0);
    rejects("impedance", "RX", &[("R", "0", "Ω"), ("X", "0", "Ω")], "X");
    rejects("impedance", "RX", &[("R", "-1", "Ω"), ("X", "3", "Ω")], "R");
}

#[test]
fn reactance_10_uf_and_100_mh_at_50_hz() {
    let o = run("reactance", "XC", &[("f", "50", "Hz"), ("C", "10", "µF")]);
    near(step(&o, "XC"), 318.309_886, 1e-8);
    assert_eq!(o.conversions, vec!["C = 10 µF = 10⁻⁵ F"]);
    assert_eq!(o.steps[0].substituted, "X_C = 1 / (2π · 50 Hz · 10⁻⁵ F)");
    let o = run("reactance", "XL", &[("f", "50", "Hz"), ("L", "100", "mH")]);
    near(step(&o, "XL"), 31.415_926_5, 1e-8);
}

#[test]
fn power_factor_correction_50_kw_from_0_7_to_0_95() {
    let base = [
        ("P", "50", "kW"),
        ("cos1", "0.7", ""),
        ("cos2", "0.95", ""),
        ("U", "400", "V"),
        ("f", "50", "Hz"),
    ];
    let with = |s: &'static str| -> Vec<(&str, &str, &str)> {
        base.iter().copied().chain([("system", "", s)]).collect()
    };
    let d = run("pf", "C", &with("=three_delta"));
    near(step(&d, "tan1"), 1.020_204_06, 1e-8);
    near(step(&d, "tan2"), 0.328_684_10, 1e-7);
    near(step(&d, "Qc"), 34_576.0, 1e-5);
    near(step(&d, "C"), 2.292_89e-4, 1e-5);
    assert_eq!(text(&d, "Qc"), "34.58 kvar");
    assert_eq!(text(&d, "C"), "229.3 µF");
    let s = run("pf", "C", &with("=three_star"));
    close(step(&s, "C"), 3.0 * step(&d, "C"));
    let single: Vec<(&str, &str, &str)> = with("=single")
        .into_iter()
        .map(|x| if x.0 == "U" { ("U", "230", "V") } else { x })
        .collect();
    near(step(&run("pf", "C", &single), "C"), 2.080_51e-3, 1e-5);
    let msg = rejects(
        "pf",
        "C",
        &[
            ("P", "50", "kW"),
            ("cos1", "0.9", ""),
            ("cos2", "0.8", ""),
            ("U", "400", "V"),
            ("f", "50", "Hz"),
        ],
        "cos2",
    );
    assert!(msg.contains("greater than the present"));
}

#[test]
fn copper_100_m_2_5_mm2_at_70_c() {
    let o = run(
        "conductor",
        "R",
        &[
            ("material", "", "=cu"),
            ("l", "100", "m"),
            ("A", "2.5", "mm²"),
            ("theta", "70", "°C"),
        ],
    );
    close(step(&o, "R20"), 0.68964);
    close(step(&o, "Rt"), 0.68964 * 1.1965);
    assert_eq!(text(&o, "Rt"), "825.2 mΩ");
    assert!(o
        .given
        .iter()
        .any(|g| g.sym == "ρ_20" && g.note.as_deref().unwrap().contains("IEC 60028")));
}

#[test]
fn aluminium_50_m_16_mm2_at_20_c() {
    let o = run(
        "conductor",
        "R",
        &[
            ("material", "", "=al"),
            ("l", "0.05", "km"),
            ("A", "16", "mm²"),
            ("theta", "20", "°C"),
        ],
    );
    close(step(&o, "R20"), 0.088325);
    close(step(&o, "Rt"), 0.088325);
    assert_eq!(o.conversions, vec!["ℓ = 0.05 km = 50 m"]);
}

#[test]
fn custom_conductor_and_temperature_range() {
    let vals = [
        ("material", "", "=custom"),
        ("l", "10", "m"),
        ("A", "1.5", "mm²"),
        ("theta", "20", "°C"),
        ("rho", "0.0175", "Ω·mm²/m"),
        ("alpha", "0.004", "1/K"),
    ];
    close(
        step(&run("conductor", "R", &vals), "R20"),
        0.0175 * 10.0 / 1.5,
    );
    rejects(
        "conductor",
        "R",
        &[
            ("material", "", "=cu"),
            ("l", "10", "m"),
            ("A", "1.5", "mm²"),
            ("theta", "250", "°C"),
        ],
        "theta",
    );
    rejects(
        "conductor",
        "R",
        &[
            ("material", "", "=custom"),
            ("l", "10", "m"),
            ("A", "1.5", "mm²"),
            ("theta", "20", "°C"),
        ],
        "rho",
    );
    rejects(
        "conductor",
        "R",
        &[
            ("material", "", "=gold"),
            ("l", "10", "m"),
            ("A", "1.5", "mm²"),
            ("theta", "20", "°C"),
        ],
        "material",
    );
}

#[test]
fn voltage_drop_single_and_three_phase() {
    let common = [
        ("l", "50", "m"),
        ("I", "20", "A"),
        ("Rp", "1.83", "Ω/km"),
        ("Xp", "0.08", "Ω/km"),
        ("cosphi", "0.9", ""),
    ];
    let one: Vec<_> = common
        .iter()
        .copied()
        .chain([("system", "", "=single"), ("Un", "230", "V")])
        .collect();
    let o = run("vdrop", "dU", &one);
    let k = 1.83 * 0.9 + 0.08 * 0.19f64.sqrt();
    close(step(&o, "dU"), 2.0 * 0.05 * 20.0 * k);
    near(step(&o, "dU"), 3.363_742, 1e-6);
    near(step(&o, "du"), 1.462_497, 1e-6);
    assert_eq!(o.conversions, vec!["ℓ = 50 m = 0.05 km"]);
    assert_eq!(text(&o, "du"), "1.462 %");
    let three: Vec<_> = common
        .iter()
        .copied()
        .chain([("system", "", "=three"), ("Un", "400", "V")])
        .collect();
    let t = run("vdrop", "dU", &three);
    close(step(&t, "dU") / step(&o, "dU"), SQRT3 / 2.0);
    near(step(&t, "du"), 0.728_272, 1e-5);
}

#[test]
fn voltage_drop_resistive_100_m_10_a_7_41_ohm_per_km() {
    let o = run(
        "vdrop",
        "dU",
        &[
            ("system", "", "=single"),
            ("l", "100", "m"),
            ("I", "10", "A"),
            ("Rp", "7.41", "Ω/km"),
            ("Xp", "0", "Ω/km"),
            ("cosphi", "1", ""),
            ("Un", "230", "V"),
        ],
    );
    close(step(&o, "dU"), 14.82);
    near(step(&o, "du"), 6.443_478, 1e-6);
}

#[test]
fn short_circuit_loop_and_three_phase() {
    let o = run(
        "shortcircuit",
        "loop",
        &[("U0", "230", "V"), ("Zs", "0.5", "Ω")],
    );
    close(step(&o, "Ik"), 460.0);
    assert!(o.assumptions.iter().any(|a| a.contains("not evaluated")));
    let o = run(
        "shortcircuit",
        "three",
        &[("c", "1.1", ""), ("Un", "400", "V"), ("Zk", "50", "mΩ")],
    );
    near(step(&o, "Ik3"), 5_080.682_369, 1e-9);
    assert_eq!(text(&o, "Ik3"), "5.081 kA");
    assert!(o.assumptions.iter().any(|a| a.contains("IEC 60909")));
    rejects(
        "shortcircuit",
        "three",
        &[("Un", "400", "V"), ("Zk", "50", "mΩ")],
        "c",
    );
}

#[test]
fn energy_and_cost() {
    let o = run("energy", "E", &[("P", "2", "kW"), ("t", "3.5", "h")]);
    close(step(&o, "E"), 7.0);
    assert_eq!(text(&o, "E"), "7.000 kWh");
    let o = run("energy", "E", &[("P", "60", "W"), ("t", "30", "min")]);
    close(step(&o, "E"), 0.03);
    assert_eq!(text(&o, "E"), "30.00 Wh");
    assert_eq!(
        o.conversions,
        vec!["P = 60 W = 0.06 kW", "t = 30 min = 0.5 h"]
    );
    let o = run(
        "cost",
        "K",
        &[("E", "7", "kWh"), ("tariff", "27.5", "Rp./kWh")],
    );
    assert_eq!(text(&o, "K"), "1.93 CHF");
    assert_eq!(o.results[0].precision, "rounded to 2 decimal places");
    let o = run(
        "cost",
        "K",
        &[("E", "250", "kWh"), ("tariff", "0.32", "EUR/kWh")],
    );
    assert_eq!(text(&o, "K"), "80.00 EUR");
    let o = run(
        "cost",
        "K",
        &[("E", "1234.5", "kWh"), ("tariff", "30", "ct/kWh")],
    );
    assert_eq!(text(&o, "K"), "370.35 EUR");
}

#[test]
fn zero_and_negative_inputs_are_rejected() {
    for v in ["0", "-1", "\u{2212}5"] {
        let m = rejects("ohm", "I", &[("U", v, "V"), ("R", "1", "Ω")], "U");
        assert_eq!(m, "Voltage must be greater than 0.");
    }
    rejects(
        "ac1",
        "UI",
        &[("U", "230", "V"), ("I", "10", "A"), ("cosphi", "0", "")],
        "cosphi",
    );
    rejects(
        "ac1",
        "UI",
        &[("U", "230", "V"), ("I", "10", "A"), ("cosphi", "1.2", "")],
        "cosphi",
    );
    rejects(
        "vdrop",
        "dU",
        &[
            ("system", "", "=single"),
            ("l", "10", "m"),
            ("I", "10", "A"),
            ("Rp", "1", "Ω/km"),
            ("Xp", "-0.1", "Ω/km"),
            ("cosphi", "1", ""),
            ("Un", "230", "V"),
        ],
        "Xp",
    );
    rejects("energy", "E", &[("P", "2", "kW"), ("t", "0", "h")], "t");
}

#[test]
fn units_of_another_quantity_and_bad_numbers_are_rejected() {
    let m = rejects("ohm", "I", &[("U", "230", "A"), ("R", "1", "Ω")], "U");
    assert!(m.contains("\"A\"") && m.contains("mV, V, kV"), "{m}");
    rejects("ohm", "I", &[("U", "230", "kA"), ("R", "1", "Ω")], "U");
    rejects("energy", "E", &[("P", "2", "kVA"), ("t", "1", "h")], "P");
    let m = rejects("ohm", "I", &[("U", "12x", "V"), ("R", "1", "Ω")], "U");
    assert!(m.contains("not a number"));
    let o = run_lang("ohm", "I", &[("U", "", "V"), ("R", "1", "Ω")], Lang::En);
    assert_eq!(o.errors[0].code, "required");
}

#[test]
fn decimal_comma_only_in_german() {
    let de = run_lang(
        "ac1",
        "UI",
        &[("U", "230", "V"), ("I", "10", "A"), ("cosphi", "0,8", "")],
        Lang::De,
    );
    assert!(de.ok);
    let en = run_lang(
        "ac1",
        "UI",
        &[("U", "230", "V"), ("I", "10", "A"), ("cosphi", "0,8", "")],
        Lang::En,
    );
    assert!(!en.ok);
    let en = run_lang(
        "ohm",
        "I",
        &[("U", "1,230", "V"), ("R", "1", "kΩ")],
        Lang::En,
    );
    close(step(&en, "I"), 1.23);
}

#[test]
fn every_catalogue_example_calculates() {
    for c in calcs::CALCS {
        for mode in c.modes {
            let mut inputs = Map::new();
            for i in c.inputs {
                match i.kind {
                    Kind::Number => {
                        inputs.insert(
                            i.key.into(),
                            json!({ "value": i.example, "unit": i.default_unit }),
                        );
                    }
                    Kind::List => {
                        inputs.insert(i.key.into(), json!([{ "value": "100", "unit": "Ω" }, { "value": "220", "unit": "Ω" }]));
                    }
                    Kind::Choice(_) => {}
                }
            }
            for lang in [Lang::En, Lang::De] {
                let o = evaluate(
                    c,
                    &Request {
                        calc: c.id.into(),
                        mode: (*mode).into(),
                        inputs: inputs.clone(),
                    },
                    lang,
                    4,
                );
                assert!(o.ok, "{} {mode}: {:?}", c.id, o.errors);
                assert!(!o.results.is_empty() && !o.assumptions.is_empty() && !o.given.is_empty());
                assert!(o.steps.iter().all(|s| s.value.is_finite()));
                assert!(o.disclaimer.contains("NIN"));
                for s in &o.steps {
                    assert!(
                        !s.formula.contains('{') && !s.substituted.contains('{'),
                        "{}",
                        s.formula
                    );
                }
            }
        }
    }
}

#[test]
fn digits_setting_changes_only_the_final_rounding() {
    let r = req("ohm", "I", &[("U", "230", "V"), ("R", "4.7", "kΩ")]);
    let def = calcs::find("ohm").unwrap();
    assert_eq!(evaluate(def, &r, Lang::En, 2).results[0].text, "49 mA");
    assert_eq!(evaluate(def, &r, Lang::En, 6).results[0].text, "48.9362 mA");
    assert_eq!(evaluate(def, &r, Lang::En, 99).digits, 8);
    assert_eq!(
        evaluate(def, &r, Lang::En, 2).steps[0].result,
        "I ≈ 0.0489362 A"
    );
}
