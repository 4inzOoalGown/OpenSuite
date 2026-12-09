use crate::calc::{CalcDef, Ctx, InputDef, Kind, OutDef, Rule};
use crate::units::Dim;
use std::f64::consts::PI;

const SQRT3: f64 = 1.732_050_807_568_877_2;

pub const RHO_CU: f64 = 0.017241;
pub const RHO_AL: f64 = 0.028264;
pub const ALPHA_CU: f64 = 0.00393;
pub const ALPHA_AL: f64 = 0.00403;

const fn num(
    key: &'static str,
    sym: &'static str,
    name: &'static str,
    dim: Dim,
    unit: &'static str,
    rule: Rule,
    example: &'static str,
) -> InputDef {
    InputDef {
        key,
        sym,
        name,
        dim,
        unit,
        default_unit: unit,
        rule,
        kind: Kind::Number,
        modes: &[],
        when: None,
        example,
    }
}

const fn choice(key: &'static str, name: &'static str, opts: &'static [&'static str]) -> InputDef {
    InputDef {
        key,
        sym: "",
        name,
        dim: Dim::Ratio,
        unit: "",
        default_unit: "",
        rule: Rule::Any,
        kind: Kind::Choice(opts),
        modes: &[],
        when: None,
        example: "",
    }
}

const fn out(
    key: &'static str,
    sym: &'static str,
    name: &'static str,
    dim: Dim,
    unit: &'static str,
) -> OutDef {
    OutDef {
        key,
        sym,
        name,
        dim,
        unit,
        fin: true,
    }
}

const fn mid(
    key: &'static str,
    sym: &'static str,
    name: &'static str,
    dim: Dim,
    unit: &'static str,
) -> OutDef {
    OutDef {
        key,
        sym,
        name,
        dim,
        unit,
        fin: false,
    }
}

use Dim::*;
use Rule::*;

const U: InputDef = num("U", "U", "q.voltage", Voltage, "V", Positive, "230");
const I: InputDef = num("I", "I", "q.current", Current, "A", Positive, "10");
const R: InputDef = num("R", "R", "q.resistance", Resistance, "Ω", Positive, "23");
const COSPHI: InputDef = num("cosphi", "cos φ", "q.cosphi", Ratio, "", CosPhi, "0.85");
const SINPHI: OutDef = mid("sinphi", "sin φ", "q.sinphi", Ratio, "");
const PHI: OutDef = out("phi", "φ", "q.phi", Angle, "°");

pub static CALCS: &[CalcDef] = &[
    CalcDef {
        id: "ohm",
        group: "basics",
        modes: &["I", "U", "R"],
        inputs: &[
            InputDef {
                modes: &["I", "R"],
                ..U
            },
            InputDef {
                modes: &["U", "R"],
                example: "0.5",
                ..I
            },
            InputDef {
                modes: &["I", "U"],
                example: "4.7",
                default_unit: "kΩ",
                ..R
            },
        ],
        outputs: &[
            out("U", "U", "q.voltage", Voltage, "V"),
            out("I", "I", "q.current", Current, "A"),
            out("R", "R", "q.resistance", Resistance, "Ω"),
        ],
        run: ohm,
    },
    CalcDef {
        id: "power",
        group: "basics",
        modes: &["UI", "I2R", "U2R"],
        inputs: &[
            InputDef {
                modes: &["UI", "U2R"],
                ..U
            },
            InputDef {
                modes: &["UI", "I2R"],
                ..I
            },
            InputDef {
                modes: &["I2R", "U2R"],
                example: "52.9",
                ..R
            },
        ],
        outputs: &[out("P", "P", "q.power", Power, "W")],
        run: power,
    },
    CalcDef {
        id: "resistors",
        group: "basics",
        modes: &["series", "parallel"],
        inputs: &[InputDef {
            kind: Kind::List,
            example: "100",
            ..R
        }],
        outputs: &[
            mid("G", "G", "q.conductance", Conductance, "S"),
            out("Req", "R_eq", "q.req", Resistance, "Ω"),
        ],
        run: resistors,
    },
    CalcDef {
        id: "frequency",
        group: "basics",
        modes: &["T", "f"],
        inputs: &[
            InputDef {
                modes: &["T"],
                ..num("f", "f", "q.frequency", Frequency, "Hz", Positive, "50")
            },
            InputDef {
                modes: &["f"],
                default_unit: "ms",
                ..num("T", "T", "q.period", Time, "s", Positive, "2.5")
            },
        ],
        outputs: &[
            out("T", "T", "q.period", Time, "s"),
            out("f", "f", "q.frequency", Frequency, "Hz"),
            out("w", "ω", "q.omega", AngularFrequency, "rad/s"),
        ],
        run: frequency,
    },
    CalcDef {
        id: "ac1",
        group: "ac",
        modes: &["UI", "P"],
        inputs: &[
            U,
            InputDef {
                modes: &["UI"],
                ..I
            },
            InputDef {
                modes: &["P"],
                default_unit: "kW",
                ..num("P", "P", "q.active", Power, "W", Positive, "2")
            },
            InputDef {
                example: "0.8",
                ..COSPHI
            },
        ],
        outputs: &[
            out("I", "I", "q.current", Current, "A"),
            out("S", "S", "q.apparent", ApparentPower, "VA"),
            PHI,
            SINPHI,
            out("P", "P", "q.active", Power, "W"),
            out("Q", "Q", "q.reactive", ReactivePower, "var"),
        ],
        run: ac1,
    },
    CalcDef {
        id: "ac3",
        group: "ac",
        modes: &["UI", "P"],
        inputs: &[
            InputDef {
                example: "400",
                ..num("U", "U", "q.line_voltage", Voltage, "V", Positive, "400")
            },
            InputDef {
                modes: &["UI"],
                ..num("I", "I", "q.line_current", Current, "A", Positive, "16")
            },
            InputDef {
                modes: &["P"],
                default_unit: "kW",
                ..num("P", "P", "q.active", Power, "W", Positive, "11")
            },
            COSPHI,
            choice("connection", "q.connection", &["star", "delta"]),
        ],
        outputs: &[
            out("I", "I", "q.line_current", Current, "A"),
            out("S", "S", "q.apparent", ApparentPower, "VA"),
            PHI,
            SINPHI,
            out("P", "P", "q.active", Power, "W"),
            out("Q", "Q", "q.reactive", ReactivePower, "var"),
            out("Uph", "U_ph", "q.phase_voltage", Voltage, "V"),
            out("Iph", "I_ph", "q.phase_current", Current, "A"),
        ],
        run: ac3,
    },
    CalcDef {
        id: "impedance",
        group: "ac",
        modes: &["RX"],
        inputs: &[
            InputDef {
                rule: NonNegative,
                example: "40",
                ..R
            },
            num("X", "X", "q.reactance", Resistance, "Ω", Any, "30"),
        ],
        outputs: &[
            out("Z", "Z", "q.impedance", Resistance, "Ω"),
            PHI,
            out("cosphi", "cos φ", "q.cosphi", Ratio, ""),
        ],
        run: impedance,
    },
    CalcDef {
        id: "reactance",
        group: "ac",
        modes: &["XC", "XL"],
        inputs: &[
            num("f", "f", "q.frequency", Frequency, "Hz", Positive, "50"),
            InputDef {
                modes: &["XC"],
                default_unit: "µF",
                ..num("C", "C", "q.capacitance", Capacitance, "F", Positive, "10")
            },
            InputDef {
                modes: &["XL"],
                default_unit: "mH",
                ..num("L", "L", "q.inductance", Inductance, "H", Positive, "100")
            },
        ],
        outputs: &[
            out("XC", "X_C", "q.xc", Resistance, "Ω"),
            out("XL", "X_L", "q.xl", Resistance, "Ω"),
        ],
        run: reactance,
    },
    CalcDef {
        id: "pf",
        group: "ac",
        modes: &["C"],
        inputs: &[
            InputDef {
                default_unit: "kW",
                ..num("P", "P", "q.active", Power, "W", Positive, "50")
            },
            num("cos1", "cos φ_1", "q.cos1", Ratio, "", CosPhi, "0.7"),
            num("cos2", "cos φ_2", "q.cos2", Ratio, "", CosPhi, "0.95"),
            choice(
                "system",
                "q.system",
                &["three_delta", "three_star", "single"],
            ),
            num("U", "U", "q.cap_voltage", Voltage, "V", Positive, "400"),
            num("f", "f", "q.frequency", Frequency, "Hz", Positive, "50"),
        ],
        outputs: &[
            mid("tan1", "tan φ_1", "q.tan1", Ratio, ""),
            mid("tan2", "tan φ_2", "q.tan2", Ratio, ""),
            out("Qc", "Q_C", "q.qc", ReactivePower, "var"),
            mid("w", "ω", "q.omega", AngularFrequency, "rad/s"),
            out("C", "C", "q.cap_each", Capacitance, "F"),
        ],
        run: pf,
    },
    CalcDef {
        id: "conductor",
        group: "installation",
        modes: &["R"],
        inputs: &[
            choice("material", "q.material", &["cu", "al", "custom"]),
            num("l", "ℓ", "q.length", Length, "m", Positive, "100"),
            num("A", "A", "q.area", Area, "mm²", Positive, "2.5"),
            num(
                "theta",
                "θ",
                "q.temperature",
                Dim::Temperature,
                "°C",
                Rule::Temperature,
                "70",
            ),
            InputDef {
                when: Some(("material", &["custom"])),
                ..num(
                    "rho",
                    "ρ_20",
                    "q.resistivity",
                    Resistivity,
                    "Ω·mm²/m",
                    Positive,
                    "0.0175",
                )
            },
            InputDef {
                when: Some(("material", &["custom"])),
                ..num("alpha", "α_20", "q.alpha", TempCoeff, "1/K", Any, "0.0039")
            },
        ],
        outputs: &[
            out("R20", "R_20", "q.r20", Resistance, "Ω"),
            out("Rt", "R_θ", "q.rtheta", Resistance, "Ω"),
        ],
        run: conductor,
    },
    CalcDef {
        id: "vdrop",
        group: "installation",
        modes: &["dU"],
        inputs: &[
            choice("system", "q.system", &["single", "three"]),
            InputDef {
                default_unit: "m",
                ..num("l", "ℓ", "q.route_length", Length, "km", Positive, "50")
            },
            InputDef { example: "20", ..I },
            num(
                "Rp",
                "R′",
                "q.rprime",
                ResistancePerLength,
                "Ω/km",
                Positive,
                "1.83",
            ),
            num(
                "Xp",
                "X′",
                "q.xprime",
                ResistancePerLength,
                "Ω/km",
                NonNegative,
                "0.08",
            ),
            InputDef {
                example: "0.9",
                ..COSPHI
            },
            num(
                "Un",
                "U_n",
                "q.nominal_voltage",
                Voltage,
                "V",
                Positive,
                "230",
            ),
        ],
        outputs: &[
            SINPHI,
            out("dU", "ΔU", "q.du", Voltage, "V"),
            out("du", "Δu", "q.du_pct", Percent, "%"),
        ],
        run: vdrop,
    },
    CalcDef {
        id: "shortcircuit",
        group: "installation",
        modes: &["loop", "three"],
        inputs: &[
            InputDef {
                modes: &["loop"],
                ..num("U0", "U_0", "q.u0", Voltage, "V", Positive, "230")
            },
            InputDef {
                modes: &["loop"],
                ..num("Zs", "Z_s", "q.zs", Resistance, "Ω", Positive, "0.5")
            },
            InputDef {
                modes: &["three"],
                ..num("c", "c", "q.cfactor", Ratio, "", Positive, "1.1")
            },
            InputDef {
                modes: &["three"],
                ..num(
                    "Un",
                    "U_n",
                    "q.nominal_voltage",
                    Voltage,
                    "V",
                    Positive,
                    "400",
                )
            },
            InputDef {
                modes: &["three"],
                default_unit: "mΩ",
                ..num("Zk", "Z_k", "q.zk", Resistance, "Ω", Positive, "50")
            },
        ],
        outputs: &[
            out("Ik", "I_k", "q.ik", Current, "A"),
            out("Ik3", "I_k3", "q.ik3", Current, "A"),
        ],
        run: shortcircuit,
    },
    CalcDef {
        id: "energy",
        group: "energy",
        modes: &["E"],
        inputs: &[
            num("P", "P", "q.power", Power, "kW", Positive, "2"),
            num("t", "t", "q.duration", Time, "h", Positive, "3.5"),
        ],
        outputs: &[out("E", "E", "q.energy", Energy, "kWh")],
        run: energy,
    },
    CalcDef {
        id: "cost",
        group: "energy",
        modes: &["K"],
        inputs: &[
            num("E", "E", "q.energy", Energy, "kWh", NonNegative, "7"),
            InputDef {
                default_unit: "Rp./kWh",
                ..num(
                    "tariff",
                    "k",
                    "q.tariff",
                    Tariff,
                    "CHF/kWh",
                    NonNegative,
                    "27.5",
                )
            },
        ],
        outputs: &[out("K", "K", "q.cost", Money, "$")],
        run: cost,
    },
];

pub fn find(id: &str) -> Option<&'static CalcDef> {
    CALCS.iter().find(|c| c.id == id)
}

pub const GROUPS: &[&str] = &["basics", "ac", "installation", "energy"];

fn ohm(c: &mut Ctx) {
    match c.mode() {
        "U" => {
            let v = c.v("R") * c.v("I");
            c.eq("U", "{R} · {I}", v);
        }
        "R" => {
            let v = c.v("U") / c.v("I");
            c.eq("R", "{U} / {I}", v);
        }
        _ => {
            let v = c.v("U") / c.v("R");
            c.eq("I", "{U} / {R}", v);
        }
    }
    c.assume("as.ohm.linear");
    c.assume("as.rms");
}

fn power(c: &mut Ctx) {
    match c.mode() {
        "I2R" => {
            let v = c.v("I").powi(2) * c.v("R");
            c.eq("P", "{I}² · {R}", v);
        }
        "U2R" => {
            let v = c.v("U").powi(2) / c.v("R");
            c.eq("P", "{U}² / {R}", v);
        }
        _ => {
            let v = c.v("U") * c.v("I");
            c.eq("P", "{U} · {I}", v);
        }
    }
    c.assume("as.power.resistive");
    c.assume("as.rms");
}

fn resistors(c: &mut Ctx) {
    let r = c.list("R");
    let n = r.len();
    if c.mode() == "parallel" {
        let g: f64 = r.iter().map(|x| 1.0 / x).sum();
        let t: Vec<String> = (0..n).map(|i| format!("1 / {{R.{i}}}")).collect();
        c.eq("G", &t.join(" + "), g);
        c.eq("Req", "1 / {G}", 1.0 / g);
        c.assume("as.resistors.parallel");
    } else {
        let t: Vec<String> = (0..n).map(|i| format!("{{R.{i}}}")).collect();
        c.eq("Req", &t.join(" + "), r.iter().sum());
        c.assume("as.resistors.series");
    }
    c.assume("as.resistors.ideal");
}

fn frequency(c: &mut Ctx) {
    if c.mode() == "f" {
        let f = 1.0 / c.v("T");
        c.eq("f", "1 / {T}", f);
    } else {
        let t = 1.0 / c.v("f");
        c.eq("T", "1 / {f}", t);
    }
    let w = 2.0 * PI * c.v("f");
    c.eq("w", "2π · {f}", w);
    c.assume("as.sinusoidal");
}

fn sin_from_cos(c: &mut Ctx, cos_key: &str) -> f64 {
    let cos = c.v(cos_key);
    let phi = cos.acos().to_degrees();
    c.eq("phi", &format!("arccos({{{cos_key}}})"), phi);
    let s = (1.0 - cos * cos).max(0.0).sqrt();
    c.eq("sinphi", &format!("√(1 − {{{cos_key}}}²)"), s)
}

fn ac1(c: &mut Ctx) {
    if c.mode() == "P" {
        let s = c.v("P") / c.v("cosphi");
        c.eq("S", "{P} / {cosphi}", s);
        let i = s / c.v("U");
        c.eq("I", "{S} / {U}", i);
        sin_from_cos(c, "cosphi");
    } else {
        let s = c.v("U") * c.v("I");
        c.eq("S", "{U} · {I}", s);
        sin_from_cos(c, "cosphi");
        let p = s * c.v("cosphi");
        c.eq("P", "{S} · {cosphi}", p);
    }
    let q = c.v("S") * c.v("sinphi");
    c.eq("Q", "{S} · {sinphi}", q);
    c.assume("as.sinusoidal");
    c.assume("as.rms");
    c.assume("as.q_magnitude");
}

fn ac3(c: &mut Ctx) {
    if c.mode() == "P" {
        let s = c.v("P") / c.v("cosphi");
        c.eq("S", "{P} / {cosphi}", s);
        let i = s / (SQRT3 * c.v("U"));
        c.eq("I", "{S} / (√3 · {U})", i);
        sin_from_cos(c, "cosphi");
    } else {
        let s = SQRT3 * c.v("U") * c.v("I");
        c.eq("S", "√3 · {U} · {I}", s);
        sin_from_cos(c, "cosphi");
        let p = s * c.v("cosphi");
        c.eq("P", "{S} · {cosphi}", p);
    }
    let q = c.v("S") * c.v("sinphi");
    c.eq("Q", "{S} · {sinphi}", q);
    let (u, i) = (c.v("U"), c.v("I"));
    if c.choice("connection") == "delta" {
        c.eq("Uph", "{U}", u);
        c.eq("Iph", "{I} / √3", i / SQRT3);
    } else {
        c.eq("Uph", "{U} / √3", u / SQRT3);
        c.eq("Iph", "{I}", i);
    }
    c.assume("as.sinusoidal");
    c.assume("as.three.balanced");
    c.assume("as.three.line");
    c.assume("as.q_magnitude");
}

fn impedance(c: &mut Ctx) {
    let (r, x) = (c.v("R"), c.v("X"));
    if r == 0.0 && x == 0.0 {
        c.fail("X", "err.z_zero");
        return;
    }
    let z = (r * r + x * x).sqrt();
    c.eq("Z", "√({R}² + {X}²)", z);
    if r > 0.0 {
        c.eq("phi", "arctan({X} / {R})", (x / r).atan().to_degrees());
    } else {
        c.eq("phi", "sgn({X}) · 90°", 90f64.copysign(x));
    }
    c.eq("cosphi", "{R} / {Z}", r / z);
    c.assume("as.sinusoidal");
    c.assume("as.impedance.sign");
}

fn reactance(c: &mut Ctx) {
    let f = c.v("f");
    if c.mode() == "XL" {
        let x = 2.0 * PI * f * c.v("L");
        c.eq("XL", "2π · {f} · {L}", x);
    } else {
        let x = 1.0 / (2.0 * PI * f * c.v("C"));
        c.eq("XC", "1 / (2π · {f} · {C})", x);
    }
    c.assume("as.sinusoidal");
    c.assume("as.reactance.ideal");
}

fn pf(c: &mut Ctx) {
    let (c1, c2) = (c.v("cos1"), c.v("cos2"));
    if c2 <= c1 {
        c.fail("cos2", "err.pf_target");
        return;
    }
    let t1 = (1.0 - c1 * c1).sqrt() / c1;
    c.eq("tan1", "√(1 − {cos1}²) / {cos1}", t1);
    let t2 = (1.0 - c2 * c2).sqrt() / c2;
    c.eq("tan2", "√(1 − {cos2}²) / {cos2}", t2);
    let qc = c.v("P") * (t1 - t2);
    c.eq("Qc", "{P} · ({tan1} − {tan2})", qc);
    let w = 2.0 * PI * c.v("f");
    c.eq("w", "2π · {f}", w);
    let u = c.v("U");
    let system = c.choice("system").to_string();
    if system == "three_delta" {
        c.eq("C", "{Qc} / (3 · {w} · {U}²)", qc / (3.0 * w * u * u));
    } else {
        c.eq("C", "{Qc} / ({w} · {U}²)", qc / (w * u * u));
    }
    c.assume(&format!("as.pf.{system}"));
    c.assume("as.sinusoidal");
    c.assume("as.pf.harmonics");
}

fn conductor(c: &mut Ctx) {
    let m = c.choice("material").to_string();
    match m.as_str() {
        "cu" => {
            c.constant("rho", "ρ_20", "q.resistivity", RHO_CU, "Ω·mm²/m", "src.cu");
            c.constant("alpha", "α_20", "q.alpha", ALPHA_CU, "1/K", "src.cu");
        }
        "al" => {
            c.constant("rho", "ρ_20", "q.resistivity", RHO_AL, "Ω·mm²/m", "src.al");
            c.constant("alpha", "α_20", "q.alpha", ALPHA_AL, "1/K", "src.al");
        }
        _ => {}
    }
    let r20 = c.v("rho") * c.v("l") / c.v("A");
    c.eq("R20", "{rho} · {l} / {A}", r20);
    let rt = r20 * (1.0 + c.v("alpha") * (c.v("theta") - 20.0));
    if rt <= 0.0 {
        c.fail("alpha", "err.rt_negative");
        return;
    }
    c.eq("Rt", "{R20} · (1 + {alpha} · ({theta} − 20 °C))", rt);
    c.assume("as.conductor.single");
    c.assume("as.conductor.linear");
    c.assume("as.conductor.dc");
    if m == "custom" {
        c.assume("as.conductor.custom");
    } else {
        c.assume("as.conductor.reference");
    }
}

fn vdrop(c: &mut Ctx) {
    let s = sin_phi_only(c);
    let (l, i, rp, xp, cos) = (c.v("l"), c.v("I"), c.v("Rp"), c.v("Xp"), c.v("cosphi"));
    let three = c.choice("system") == "three";
    let k = if three { SQRT3 } else { 2.0 };
    let du = k * l * i * (rp * cos + xp * s);
    let t = if three {
        "√3 · {l} · {I} · ({Rp} · {cosphi} + {Xp} · {sinphi})"
    } else {
        "2 · {l} · {I} · ({Rp} · {cosphi} + {Xp} · {sinphi})"
    };
    c.eq("dU", t, du);
    let pct = du / c.v("Un") * 100.0;
    c.eq("du", "{dU} / {Un} · 100 %", pct);
    c.assume(if three {
        "as.vdrop.three"
    } else {
        "as.vdrop.single"
    });
    c.assume("as.vdrop.approx");
    c.assume("as.vdrop.length");
    c.assume("as.vdrop.cable");
    c.assume("as.vdrop.limits");
}

fn sin_phi_only(c: &mut Ctx) -> f64 {
    let cos = c.v("cosphi");
    let s = (1.0 - cos * cos).max(0.0).sqrt();
    c.eq("sinphi", "√(1 − {cosphi}²)", s)
}

fn shortcircuit(c: &mut Ctx) {
    if c.mode() == "three" {
        let ik = c.v("c") * c.v("Un") / (SQRT3 * c.v("Zk"));
        c.eq("Ik3", "{c} · {Un} / (√3 · {Zk})", ik);
        c.assume("as.sc.three.c");
        c.assume("as.sc.three.zk");
        c.assume("as.sc.three.simplified");
    } else {
        let ik = c.v("U0") / c.v("Zs");
        c.eq("Ik", "{U0} / {Zs}", ik);
        c.assume("as.sc.loop.u0");
        c.assume("as.sc.loop.zs");
        c.assume("as.sc.loop.simplified");
    }
    c.assume("as.sc.no_protection");
}

fn energy(c: &mut Ctx) {
    let e = c.v("P") * c.v("t");
    c.eq("E", "{P} · {t}", e);
    c.assume("as.energy.constant");
}

fn cost(c: &mut Ctx) {
    let k = c.v("E") * c.v("tariff");
    c.eq("K", "{E} · {tariff}", k);
    let cur = c.currency().to_string();
    c.assume_f("as.cost.tariff", &[("cur", cur)]);
    c.assume("as.cost.rounding");
}
