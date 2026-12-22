use opencalc_core::calc::{evaluate, Outcome, Request};
use opencalc_core::{calcs, Lang};
use serde_json::{json, Map};

type Vals<'a> = &'a [(&'a str, &'a str, &'a str)];

fn eval(calc: &str, mode: &str, vals: Vals) -> Outcome {
    let mut inputs = Map::new();
    for (k, v, u) in vals {
        let item = if *u == "=" {
            json!(v)
        } else {
            json!({ "value": v, "unit": u })
        };
        inputs.insert((*k).into(), item);
    }
    let req = Request {
        calc: calc.into(),
        mode: mode.into(),
        inputs,
    };
    evaluate(calcs::find(calc).unwrap(), &req, Lang::En, 4)
}

fn run(calc: &str, mode: &str, vals: Vals) -> Outcome {
    let o = eval(calc, mode, vals);
    assert!(o.ok, "{calc}: {:?}", o.errors);
    o
}

fn step(o: &Outcome, key: &str) -> f64 {
    o.steps.iter().find(|s| s.key == key).unwrap().value
}

fn text(o: &Outcome, key: &str) -> String {
    o.results
        .iter()
        .find(|r| r.key == key)
        .unwrap()
        .text
        .clone()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1e-12), "{a} != {b}");
}

fn rejects(calc: &str, mode: &str, vals: Vals, key: &str, part: &str) {
    let o = eval(calc, mode, vals);
    assert!(
        !o.ok && o.steps.is_empty() && o.results.is_empty(),
        "{calc} {vals:?}"
    );
    let e = o.errors.iter().find(|e| e.key == key);
    let e = e.unwrap_or_else(|| panic!("no error for {key}: {:?}", o.errors));
    assert!(e.message.contains(part), "{}", e.message);
}

fn with<'a>(
    base: Vals<'a>,
    key: &'a str,
    value: &'a str,
    unit: &'a str,
) -> Vec<(&'a str, &'a str, &'a str)> {
    base.iter()
        .map(|x| if x.0 == key { (key, value, unit) } else { *x })
        .collect()
}

#[test]
fn transformer_from_turns_and_from_voltages() {
    let base: Vals = &[
        ("U1", "230", "V"),
        ("N1", "920", ""),
        ("N2", "48", ""),
        ("I2", "5", "A"),
    ];
    let o = run("transformer", "U2", base);
    close(step(&o, "ratio"), 115.0 / 6.0);
    close(step(&o, "U2"), 12.0);
    close(step(&o, "I1"), 6.0 / 23.0);
    close(step(&o, "S"), 60.0);
    close(step(&o, "I1") * 230.0, step(&o, "S"));
    let o = run(
        "transformer",
        "N2",
        &[
            ("U1", "0.4", "kV"),
            ("U2", "230", "V"),
            ("N1", "800", ""),
            ("I2", "10", "A"),
        ],
    );
    close(step(&o, "N2"), 460.0);
    close(step(&o, "I1"), 5.75);
    assert_eq!(text(&o, "S"), "2.300 kVA");
    rejects(
        "transformer",
        "U2",
        &with(base, "N2", "0", ""),
        "N2",
        "whole number",
    );
    rejects(
        "transformer",
        "U2",
        &with(base, "N1", "10.5", ""),
        "N1",
        "whole number",
    );
    rejects(
        "transformer",
        "U2",
        &with(base, "N1", "1000001", ""),
        "N1",
        "whole number",
    );
    rejects(
        "transformer",
        "U2",
        &with(base, "U1", "-230", "V"),
        "U1",
        "greater than 0",
    );
}

#[test]
fn motor_current_three_and_single_phase() {
    let base: Vals = &[
        ("P2", "7.5", "kW"),
        ("eta", "88", "%"),
        ("cosphi", "0.82", ""),
        ("system", "three", "="),
        ("U", "400", "V"),
    ];
    let o = run("motor", "I", base);
    assert_eq!(text(&o, "P1"), "8.523 kW");
    assert_eq!(text(&o, "Pv"), "1.023 kW");
    assert_eq!(text(&o, "I"), "15.00 A");
    close(3f64.sqrt() * 400.0 * step(&o, "I") * 0.82 * 0.88, 7500.0);
    let single: Vals = &[
        ("P2", "1.5", "kW"),
        ("eta", "80", "%"),
        ("cosphi", "0.9", ""),
        ("system", "single", "="),
        ("U", "230", "V"),
    ];
    let o = run("motor", "I", single);
    close(step(&o, "P1"), 1875.0);
    close(step(&o, "I"), 1875.0 / 207.0);
    assert_eq!(text(&o, "I"), "9.058 A");
    rejects(
        "motor",
        "I",
        &with(base, "eta", "0", "%"),
        "eta",
        "greater than 0 %",
    );
    rejects(
        "motor",
        "I",
        &with(base, "eta", "101", "%"),
        "eta",
        "at most 100 %",
    );
    rejects(
        "motor",
        "I",
        &with(base, "cosphi", "1.1", ""),
        "cosphi",
        "at most 1",
    );
    rejects(
        "motor",
        "I",
        &with(base, "P2", "0", "kW"),
        "P2",
        "greater than 0",
    );
}

#[test]
fn color_bands_to_resistance() {
    let o = run(
        "colorcode",
        "decode",
        &[
            ("bands", "b4", "="),
            ("d1", "d_yellow", "="),
            ("d2", "d_violet", "="),
            ("mult", "m_red", "="),
            ("tol", "t_gold", "="),
        ],
    );
    close(step(&o, "R"), 4700.0);
    close(step(&o, "Rmin"), 4465.0);
    close(step(&o, "Rmax"), 4935.0);
    assert_eq!(o.steps[0].substituted, "R = (4 · 10 + 7) · 100 Ω");
    assert_eq!(o.bands, ["yellow", "violet", "red", "gold"]);
    let o = run(
        "colorcode",
        "decode",
        &[
            ("bands", "b6", "="),
            ("d1", "d_orange", "="),
            ("d2", "d_red", "="),
            ("d3", "d_white", "="),
            ("mult", "m_gold", "="),
            ("tol", "t_brown", "="),
            ("tc", "c_red", "="),
        ],
    );
    close(step(&o, "R"), 32.9);
    close(step(&o, "Rmin"), 32.571);
    close(step(&o, "dRK"), 0.001645);
    let o = run(
        "colorcode",
        "decode",
        &[
            ("bands", "b5", "="),
            ("d1", "d_brown", "="),
            ("d2", "d_black", "="),
            ("d3", "d_black", "="),
            ("mult", "m_silver", "="),
            ("tol", "t_violet", "="),
        ],
    );
    close(step(&o, "R"), 1.0);
    rejects(
        "colorcode",
        "decode",
        &[("d1", "d_black", "=")],
        "d1",
        "unknown option",
    );
}

#[test]
fn resistance_to_color_bands() {
    let base: Vals = &[
        ("bands", "b4", "="),
        ("R", "4.8", "kΩ"),
        ("series", "E24", "="),
        ("tol", "t_gold", "="),
    ];
    let o = run("colorcode", "encode", base);
    close(step(&o, "RN"), 4700.0);
    close(step(&o, "dev"), -100.0 / 48.0);
    assert_eq!(text(&o, "colors"), "Yellow – Violet – Red – Gold");
    assert_eq!(o.bands, ["yellow", "violet", "red", "gold"]);
    let o = run(
        "colorcode",
        "encode",
        &[
            ("bands", "b5", "="),
            ("R", "0.0475", "MΩ"),
            ("series", "E96", "="),
            ("tol", "t_brown", "="),
        ],
    );
    close(step(&o, "RN"), 47_500.0);
    assert_eq!(o.bands, ["yellow", "violet", "green", "red", "brown"]);
    let o = run("colorcode", "encode", &with(base, "R", "0.22", "Ω"));
    assert_eq!(o.bands, ["red", "red", "silver", "gold"]);
    let three = with(base, "series", "E96", "=");
    rejects(
        "colorcode",
        "encode",
        &with(&three, "R", "47.5", "kΩ"),
        "bands",
        "3 digits",
    );
    rejects(
        "colorcode",
        "encode",
        &with(base, "R", "0.01", "Ω"),
        "R",
        "colour bands",
    );
    rejects(
        "colorcode",
        "encode",
        &with(base, "R", "1e8", "MΩ"),
        "R",
        "colour bands",
    );
    rejects(
        "colorcode",
        "encode",
        &with(base, "R", "0", "Ω"),
        "R",
        "greater than 0",
    );
}

#[test]
fn color_code_round_trip_for_every_series() {
    for (series, bands) in [
        ("E6", "b4"),
        ("E12", "b4"),
        ("E24", "b4"),
        ("E48", "b5"),
        ("E96", "b5"),
    ] {
        for v in opencalc_core::eseries::values(series) {
            let r = format!("{}", f64::from(v) * 100.0);
            let e = run(
                "colorcode",
                "encode",
                &[
                    ("bands", bands, "="),
                    ("R", &r, "Ω"),
                    ("series", series, "="),
                    ("tol", "t_red", "="),
                ],
            );
            close(step(&e, "dev"), 0.0);
            let n = e.bands.len();
            let d: Vec<String> = e.bands[..n - 2].iter().map(|c| format!("d_{c}")).collect();
            let m = format!("m_{}", e.bands[n - 2]);
            let third = d.get(2).cloned().unwrap_or("d_black".into());
            let back = run(
                "colorcode",
                "decode",
                &[
                    ("bands", bands, "="),
                    ("d1", &d[0], "="),
                    ("d2", &d[1], "="),
                    ("d3", &third, "="),
                    ("mult", &m, "="),
                    ("tol", "t_red", "="),
                ],
            );
            close(step(&back, "R"), f64::from(v) * 100.0);
        }
    }
}

#[test]
fn led_series_resistor_uses_the_next_higher_value() {
    let base: Vals = &[
        ("Us", "12", "V"),
        ("Uf", "2", "V"),
        ("n", "3", ""),
        ("If", "20", "mA"),
        ("series", "E12", "="),
    ];
    let o = run("led", "R", base);
    close(step(&o, "UR"), 6.0);
    close(step(&o, "R"), 300.0);
    close(step(&o, "RN"), 330.0);
    close(step(&o, "I"), 2.0 / 110.0);
    close(step(&o, "P"), 6.0 / 55.0);
    let o = run(
        "led",
        "R",
        &[
            ("Us", "5", "V"),
            ("Uf", "3.2", "V"),
            ("n", "1", ""),
            ("If", "15", "mA"),
            ("series", "E24", "="),
        ],
    );
    close(step(&o, "R"), 120.0);
    close(step(&o, "RN"), 120.0);
    close(step(&o, "P"), 0.027);
    rejects("led", "R", &with(base, "n", "6", ""), "Us", "higher than");
    rejects("led", "R", &with(base, "n", "7", ""), "Us", "higher than");
    rejects("led", "R", &with(base, "n", "1.5", ""), "n", "whole number");
    rejects(
        "led",
        "R",
        &with(base, "If", "0", "mA"),
        "If",
        "greater than 0",
    );
}

#[test]
fn voltage_divider_open_and_loaded() {
    let o = run(
        "divider",
        "open",
        &[("U", "12", "V"), ("R1", "10", "kΩ"), ("R2", "10", "kΩ")],
    );
    close(step(&o, "U20"), 6.0);
    close(step(&o, "I"), 0.0006);
    close(step(&o, "P"), 0.0072);
    let base: Vals = &[
        ("U", "12", "V"),
        ("R1", "10", "kΩ"),
        ("R2", "10", "kΩ"),
        ("RL", "10", "kΩ"),
    ];
    let o = run("divider", "loaded", base);
    close(step(&o, "R2L"), 5000.0);
    close(step(&o, "U2"), 4.0);
    close(step(&o, "dev"), -100.0 / 3.0);
    close(step(&o, "I"), 0.0008);
    let o = run(
        "divider",
        "loaded",
        &[
            ("U", "24", "V"),
            ("R1", "2.2", "kΩ"),
            ("R2", "1", "kΩ"),
            ("RL", "4.7", "kΩ"),
        ],
    );
    close(step(&o, "U2"), 7.5 * 4700.0 / (4700.0 + 687.5));
    assert_eq!(text(&o, "U2"), "6.543 V");
    rejects(
        "divider",
        "loaded",
        &with(base, "RL", "0", "Ω"),
        "RL",
        "greater than 0",
    );
    rejects(
        "divider",
        "loaded",
        &with(base, "R1", "-1", "Ω"),
        "R1",
        "greater than 0",
    );
}

#[test]
fn standby_cost_per_year() {
    let base: Vals = &[
        ("P", "2.5", "W"),
        ("td", "20", "h"),
        ("d", "365", ""),
        ("tariff", "27.5", "Rp./kWh"),
    ];
    let o = run("standby", "K", base);
    close(step(&o, "E"), 18.25);
    assert_eq!(text(&o, "K"), "5.02 CHF");
    let o = run(
        "standby",
        "K",
        &[
            ("P", "1", "W"),
            ("td", "1440", "min"),
            ("d", "365", ""),
            ("tariff", "0.30", "EUR/kWh"),
        ],
    );
    close(step(&o, "E"), 8.76);
    assert_eq!(text(&o, "K"), "2.63 EUR");
    rejects("standby", "K", &with(base, "td", "25", "h"), "td", "24 h");
    rejects(
        "standby",
        "K",
        &with(base, "td", "1441", "min"),
        "td",
        "24 h",
    );
    rejects("standby", "K", &with(base, "d", "367", ""), "d", "366");
    rejects(
        "standby",
        "K",
        &with(base, "tariff", "-1", "Rp./kWh"),
        "tariff",
        "negative",
    );
}

#[test]
fn battery_runtime_and_capacity() {
    let base: Vals = &[
        ("Q", "100", "Ah"),
        ("U", "12", "V"),
        ("P", "60", "W"),
        ("k", "80", "%"),
        ("eta", "90", "%"),
    ];
    let o = run("battery", "runtime_ah", base);
    close(step(&o, "EN"), 1200.0);
    close(step(&o, "Eu"), 864.0);
    close(step(&o, "t"), 14.4);
    assert_eq!(text(&o, "t"), "14.40 h");
    let o = run(
        "battery",
        "runtime_wh",
        &[
            ("EN", "0.0185", "kWh"),
            ("P", "5", "W"),
            ("k", "100", "%"),
            ("eta", "85", "%"),
        ],
    );
    close(step(&o, "t"), 3.145);
    let o = run(
        "battery",
        "runtime_ah",
        &[
            ("Q", "5000", "mAh"),
            ("U", "3.7", "V"),
            ("P", "5", "W"),
            ("k", "100", "%"),
            ("eta", "85", "%"),
        ],
    );
    close(step(&o, "t"), 3.145);
    let o = run(
        "battery",
        "capacity",
        &[
            ("U", "12", "V"),
            ("P", "60", "W"),
            ("t", "14.4", "h"),
            ("k", "80", "%"),
            ("eta", "90", "%"),
        ],
    );
    close(step(&o, "Q"), 100.0);
    let o = run(
        "battery",
        "capacity",
        &[
            ("U", "24", "V"),
            ("P", "50", "W"),
            ("t", "8", "h"),
            ("k", "50", "%"),
            ("eta", "80", "%"),
        ],
    );
    close(step(&o, "EN"), 1000.0);
    assert_eq!(text(&o, "Q"), "41.67 Ah");
    rejects(
        "battery",
        "runtime_ah",
        &with(base, "k", "120", "%"),
        "k",
        "at most 100 %",
    );
    rejects(
        "battery",
        "runtime_ah",
        &with(base, "eta", "0", "%"),
        "eta",
        "greater than 0 %",
    );
    rejects(
        "battery",
        "runtime_ah",
        &with(base, "P", "0", "W"),
        "P",
        "greater than 0",
    );
    rejects(
        "battery",
        "runtime_ah",
        &with(base, "Q", "100", "Wh"),
        "Q",
        "mAh, Ah",
    );
}

#[test]
fn electric_car_charging() {
    let base: Vals = &[
        ("C", "60", "kWh"),
        ("s1", "20", "%"),
        ("s2", "80", "%"),
        ("P", "11", "kW"),
        ("v", "10", "%"),
        ("tariff", "30", "Rp./kWh"),
    ];
    let o = run("evcharge", "t", base);
    close(step(&o, "EB"), 36.0);
    close(step(&o, "E"), 40.0);
    close(step(&o, "t"), 40.0 / 11.0);
    assert_eq!(text(&o, "K"), "12.00 CHF");
    let o = run(
        "evcharge",
        "t",
        &[
            ("C", "77", "kWh"),
            ("s1", "10", "%"),
            ("s2", "100", "%"),
            ("P", "3700", "W"),
            ("v", "0", "%"),
            ("tariff", "0.25", "EUR/kWh"),
        ],
    );
    close(step(&o, "E"), 69.3);
    close(step(&o, "t"), 693.0 / 37.0);
    assert_eq!(text(&o, "K"), "17.33 EUR");
    rejects(
        "evcharge",
        "t",
        &with(base, "s2", "20", "%"),
        "s2",
        "higher than at the start",
    );
    rejects(
        "evcharge",
        "t",
        &with(base, "s2", "101", "%"),
        "s2",
        "between 0 % and 100 %",
    );
    rejects(
        "evcharge",
        "t",
        &with(base, "s1", "-1", "%"),
        "s1",
        "between 0 % and 100 %",
    );
    rejects(
        "evcharge",
        "t",
        &with(base, "v", "100", "%"),
        "v",
        "less than 100 %",
    );
}

#[test]
fn solar_yield_and_payback() {
    let o = run(
        "solar",
        "yield",
        &[("P", "10", "kW"), ("y", "950", "kWh/kW")],
    );
    close(step(&o, "E"), 9500.0);
    close(step(&o, "Em"), 9500.0 / 12.0);
    assert_eq!(text(&o, "E"), "9.500 MWh");
    let base: Vals = &[
        ("P", "10", "kW"),
        ("y", "950", "kWh/kW"),
        ("a", "30", "%"),
        ("tariff", "30", "Rp./kWh"),
        ("feed", "10", "Rp./kWh"),
        ("K0", "19800", "CHF"),
        ("Kb", "200", "CHF"),
    ];
    let o = run("solar", "payback", base);
    close(step(&o, "Es"), 2850.0);
    close(step(&o, "Ef"), 6650.0);
    close(step(&o, "G"), 1320.0);
    close(step(&o, "T"), 15.0);
    assert_eq!(text(&o, "T"), "15.00 a");
    let o = run(
        "solar",
        "payback",
        &[
            ("P", "5000", "W"),
            ("y", "1000", "kWh/kW"),
            ("a", "50", "%"),
            ("tariff", "0.25", "EUR/kWh"),
            ("feed", "8", "ct/kWh"),
            ("K0", "16500", "EUR"),
            ("Kb", "0", "EUR"),
        ],
    );
    close(step(&o, "G"), 5000.0 * 0.165);
    close(step(&o, "T"), 20.0);
    assert_eq!(text(&o, "G"), "825.00 EUR");
    rejects(
        "solar",
        "payback",
        &with(base, "Kb", "1520", "CHF"),
        "Kb",
        "never recovered",
    );
    rejects(
        "solar",
        "payback",
        &with(base, "K0", "19800", "EUR"),
        "K0",
        "same currency",
    );
    rejects(
        "solar",
        "payback",
        &with(base, "a", "101", "%"),
        "a",
        "between 0 % and 100 %",
    );
    rejects(
        "solar",
        "yield",
        &[("P", "0", "kW"), ("y", "950", "kWh/kW")],
        "P",
        "greater than 0",
    );
}

#[test]
fn results_outside_the_number_range_are_an_error() {
    rejects(
        "power",
        "I2R",
        &[("I", "1e200", "A"), ("R", "1", "Ω")],
        "",
        "outside the range",
    );
}
