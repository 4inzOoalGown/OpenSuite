use crate::calc::{CalcDef, Ctx, InputDef, Kind, OutDef, Rule};
use crate::eseries;
use crate::text::{tr, trf};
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
use Rule::{Any, CosPhi, Count, DaysPerYear, HoursPerDay, Loss, NonNegative, Positive, Share};

const U: InputDef = num("U", "U", "q.voltage", Voltage, "V", Positive, "230");
const I: InputDef = num("I", "I", "q.current", Current, "A", Positive, "10");
const R: InputDef = num("R", "R", "q.resistance", Resistance, "Ω", Positive, "23");
const COSPHI: InputDef = num("cosphi", "cos φ", "q.cosphi", Ratio, "", CosPhi, "0.85");
const SINPHI: OutDef = mid("sinphi", "sin φ", "q.sinphi", Ratio, "");
const PHI: OutDef = out("phi", "φ", "q.phi", Angle, "°");

const TARIFF: InputDef = InputDef {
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
};

const DIGITS: &[&str] = &[
    "d_black", "d_brown", "d_red", "d_orange", "d_yellow", "d_green", "d_blue", "d_violet",
    "d_grey", "d_white",
];
const DIGITS_FIRST: &[&str] = &[
    "d_brown", "d_red", "d_orange", "d_yellow", "d_green", "d_blue", "d_violet", "d_grey",
    "d_white",
];
const MULTIPLIERS: &[&str] = &[
    "m_black", "m_brown", "m_red", "m_orange", "m_yellow", "m_green", "m_blue", "m_violet",
    "m_grey", "m_white", "m_gold", "m_silver",
];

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
        id: "transformer",
        group: "ac",
        modes: &["U2", "N2"],
        inputs: &[
            num("U1", "U_1", "q.u1", Voltage, "V", Positive, "230"),
            InputDef {
                modes: &["N2"],
                ..num("U2", "U_2", "q.u2", Voltage, "V", Positive, "12")
            },
            num("N1", "N_1", "q.n1", Ratio, "", Count, "920"),
            InputDef {
                modes: &["U2"],
                ..num("N2", "N_2", "q.n2", Ratio, "", Count, "48")
            },
            num("I2", "I_2", "q.i2", Current, "A", Positive, "5"),
        ],
        outputs: &[
            out("ratio", "ü", "q.turns_ratio", Ratio, ""),
            out("U2", "U_2", "q.u2", Voltage, "V"),
            out("N2", "N_2", "q.n2", Ratio, ""),
            out("I1", "I_1", "q.i1", Current, "A"),
            out("S", "S", "q.apparent", ApparentPower, "VA"),
        ],
        run: transformer,
    },
    CalcDef {
        id: "motor",
        group: "ac",
        modes: &["I"],
        inputs: &[
            InputDef {
                default_unit: "kW",
                ..num("P2", "P_2", "q.shaft", Power, "W", Positive, "7.5")
            },
            num(
                "eta",
                "η",
                "q.efficiency",
                Dim::Percent,
                "%",
                Rule::Percent,
                "88",
            ),
            InputDef {
                example: "0.82",
                ..COSPHI
            },
            choice("system", "q.system", &["three", "single"]),
            num("U", "U", "q.cap_voltage", Voltage, "V", Positive, "400"),
        ],
        outputs: &[
            out("P1", "P_1", "q.motor_input", Power, "W"),
            out("Pv", "P_V", "q.motor_loss", Power, "W"),
            out("S", "S", "q.apparent", ApparentPower, "VA"),
            out("I", "I", "q.motor_current", Current, "A"),
        ],
        run: motor,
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
        id: "colorcode",
        group: "electronics",
        modes: &["decode", "encode"],
        inputs: &[
            choice("bands", "q.bands", &["b4", "b5", "b6"]),
            InputDef {
                modes: &["decode"],
                ..choice("d1", "q.band_d1", DIGITS_FIRST)
            },
            InputDef {
                modes: &["decode"],
                ..choice("d2", "q.band_d2", DIGITS)
            },
            InputDef {
                modes: &["decode"],
                when: Some(("bands", &["b5", "b6"])),
                ..choice("d3", "q.band_d3", DIGITS)
            },
            InputDef {
                modes: &["decode"],
                ..choice("mult", "q.band_mult", MULTIPLIERS)
            },
            InputDef {
                modes: &["encode"],
                default_unit: "kΩ",
                example: "4.8",
                ..R
            },
            InputDef {
                modes: &["encode"],
                ..choice("series", "q.series", &["E24", "E12", "E6", "E48", "E96"])
            },
            choice(
                "tol",
                "q.band_tol",
                &[
                    "t_gold", "t_silver", "t_brown", "t_red", "t_green", "t_blue", "t_violet",
                ],
            ),
            InputDef {
                when: Some(("bands", &["b6"])),
                ..choice(
                    "tc",
                    "q.band_tc",
                    &[
                        "c_brown", "c_red", "c_yellow", "c_orange", "c_blue", "c_violet",
                    ],
                )
            },
        ],
        outputs: &[
            out("RN", "R_N", "q.r_nearest", Resistance, "Ω"),
            out("dev", "Δ", "q.r_dev", Dim::Percent, "%"),
            out("colors", "", "q.colors", Ratio, ""),
            out("R", "R", "q.resistance", Resistance, "Ω"),
            out("Rmin", "R_min", "q.r_min", Resistance, "Ω"),
            out("Rmax", "R_max", "q.r_max", Resistance, "Ω"),
            out("dRK", "ΔR", "q.r_per_k", Resistance, "Ω"),
        ],
        run: colorcode,
    },
    CalcDef {
        id: "led",
        group: "electronics",
        modes: &["R"],
        inputs: &[
            num("Us", "U_S", "q.supply", Voltage, "V", Positive, "12"),
            num("Uf", "U_F", "q.led_voltage", Voltage, "V", Positive, "2"),
            num("n", "n", "q.led_count", Ratio, "", Count, "3"),
            InputDef {
                default_unit: "mA",
                ..num("If", "I_F", "q.led_current", Current, "A", Positive, "20")
            },
            choice("series", "q.series", &["E24", "E12", "E6", "E48", "E96"]),
        ],
        outputs: &[
            out("UR", "U_R", "q.resistor_voltage", Voltage, "V"),
            out("R", "R", "q.series_resistor", Resistance, "Ω"),
            out("RN", "R_N", "q.r_next", Resistance, "Ω"),
            out("I", "I", "q.led_current_real", Current, "A"),
            out("P", "P_R", "q.resistor_power", Power, "W"),
        ],
        run: led,
    },
    CalcDef {
        id: "divider",
        group: "electronics",
        modes: &["open", "loaded"],
        inputs: &[
            InputDef { example: "12", ..U },
            InputDef {
                default_unit: "kΩ",
                ..num("R1", "R_1", "q.div_r1", Resistance, "Ω", Positive, "10")
            },
            InputDef {
                default_unit: "kΩ",
                ..num("R2", "R_2", "q.div_r2", Resistance, "Ω", Positive, "10")
            },
            InputDef {
                modes: &["loaded"],
                default_unit: "kΩ",
                ..num("RL", "R_L", "q.div_rl", Resistance, "Ω", Positive, "10")
            },
        ],
        outputs: &[
            out("U20", "U_20", "q.div_u20", Voltage, "V"),
            mid("R2L", "R_2L", "q.div_r2l", Resistance, "Ω"),
            out("U2", "U_2", "q.div_u2", Voltage, "V"),
            out("dev", "Δu", "q.div_dev", Dim::Percent, "%"),
            out("I", "I", "q.div_i", Current, "A"),
            out("P", "P", "q.div_p", Power, "W"),
        ],
        run: divider,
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
            TARIFF,
        ],
        outputs: &[out("K", "K", "q.cost", Money, "$")],
        run: cost,
    },
    CalcDef {
        id: "standby",
        group: "energy",
        modes: &["K"],
        inputs: &[
            InputDef {
                default_unit: "W",
                ..num("P", "P", "q.standby_power", Power, "kW", Positive, "2.5")
            },
            num("td", "t_d", "q.hours_day", Time, "h", HoursPerDay, "20"),
            num("d", "d", "q.days_year", Ratio, "", DaysPerYear, "365"),
            TARIFF,
        ],
        outputs: &[
            out("E", "E_a", "q.energy_year", Energy, "kWh"),
            out("K", "K_a", "q.cost_year", Money, "$"),
        ],
        run: standby,
    },
    CalcDef {
        id: "battery",
        group: "energy",
        modes: &["runtime_ah", "runtime_wh", "capacity"],
        inputs: &[
            InputDef {
                modes: &["runtime_ah"],
                ..num("Q", "Q", "q.charge", Charge, "Ah", Positive, "100")
            },
            InputDef {
                modes: &["runtime_ah", "capacity"],
                ..num("U", "U", "q.nominal_voltage", Voltage, "V", Positive, "12")
            },
            InputDef {
                modes: &["runtime_wh"],
                ..num(
                    "EN",
                    "E_N",
                    "q.battery_energy",
                    Energy,
                    "Wh",
                    Positive,
                    "500",
                )
            },
            num("P", "P", "q.load_power", Power, "W", Positive, "60"),
            InputDef {
                modes: &["capacity"],
                ..num("t", "t", "q.runtime", Time, "h", Positive, "8")
            },
            num("k", "k", "q.usable", Dim::Percent, "%", Rule::Percent, "80"),
            num(
                "eta",
                "η",
                "q.efficiency",
                Dim::Percent,
                "%",
                Rule::Percent,
                "90",
            ),
        ],
        outputs: &[
            out("EL", "E_L", "q.load_energy", Energy, "Wh"),
            out("EN", "E_N", "q.battery_energy", Energy, "Wh"),
            out("Eu", "E_u", "q.usable_energy", Energy, "Wh"),
            out("t", "t", "q.runtime", Time, "h"),
            out("Q", "Q", "q.charge", Charge, "Ah"),
        ],
        run: battery,
    },
    CalcDef {
        id: "evcharge",
        group: "energy",
        modes: &["t"],
        inputs: &[
            num("C", "C", "q.car_capacity", Energy, "kWh", Positive, "60"),
            num("s1", "s_1", "q.soc_from", Dim::Percent, "%", Share, "20"),
            num("s2", "s_2", "q.soc_to", Dim::Percent, "%", Share, "80"),
            num("P", "P", "q.charge_power", Power, "kW", Positive, "11"),
            num("v", "v", "q.charge_loss", Dim::Percent, "%", Loss, "10"),
            TARIFF,
        ],
        outputs: &[
            out("EB", "E_B", "q.car_energy", Energy, "kWh"),
            out("E", "E", "q.grid_energy", Energy, "kWh"),
            out("t", "t", "q.charge_time", Time, "h"),
            out("K", "K", "q.cost", Money, "$"),
        ],
        run: evcharge,
    },
    CalcDef {
        id: "solar",
        group: "energy",
        modes: &["yield", "payback"],
        inputs: &[
            num("P", "P", "q.solar_power", Power, "kW", Positive, "10"),
            num(
                "y",
                "y",
                "q.solar_yield",
                SpecificYield,
                "kWh/kW",
                Positive,
                "950",
            ),
            InputDef {
                modes: &["payback"],
                ..num("a", "a", "q.self_share", Dim::Percent, "%", Share, "30")
            },
            InputDef {
                modes: &["payback"],
                sym: "k_1",
                name: "q.tariff_buy",
                example: "30",
                ..TARIFF
            },
            InputDef {
                key: "feed",
                modes: &["payback"],
                sym: "k_2",
                name: "q.tariff_feed",
                example: "10",
                rule: NonNegative,
                ..TARIFF
            },
            InputDef {
                modes: &["payback"],
                ..num("K0", "K_0", "q.invest", Money, "CHF", Positive, "19800")
            },
            InputDef {
                modes: &["payback"],
                ..num("Kb", "K_b", "q.running", Money, "CHF", NonNegative, "200")
            },
        ],
        outputs: &[
            out("E", "E_a", "q.energy_year", Energy, "kWh"),
            out("Em", "E_m", "q.energy_month", Energy, "kWh"),
            out("Es", "E_1", "q.self_energy", Energy, "kWh"),
            out("Ef", "E_2", "q.feed_energy", Energy, "kWh"),
            out("G", "G", "q.benefit", Money, "$"),
            out("T", "T", "q.payback", Years, "a"),
        ],
        run: solar,
    },
];

pub fn find(id: &str) -> Option<&'static CalcDef> {
    CALCS.iter().find(|c| c.id == id)
}

pub const GROUPS: &[&str] = &["basics", "ac", "installation", "electronics", "energy"];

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

fn transformer(c: &mut Ctx) {
    let i2 = c.v("I2");
    let r = if c.mode() == "N2" {
        let r = c.v("U1") / c.v("U2");
        c.eq("ratio", "{U1} / {U2}", r);
        let n2 = c.v("N1") / r;
        c.eq("N2", "{N1} / {ratio}", n2);
        r
    } else {
        let r = c.v("N1") / c.v("N2");
        c.eq("ratio", "{N1} / {N2}", r);
        let u2 = c.v("U1") / r;
        c.eq("U2", "{U1} / {ratio}", u2);
        r
    };
    c.eq("I1", "{I2} / {ratio}", i2 / r);
    let s = c.v("U2") * i2;
    c.eq("S", "{U2} · {I2}", s);
    c.assume("as.trafo.ideal");
    c.assume("as.trafo.single");
    c.assume("as.sinusoidal");
    c.assume("as.rms");
    if c.mode() == "N2" {
        c.assume("as.trafo.turns");
    }
}

fn motor(c: &mut Ctx) {
    let p1 = c.v("P2") / (c.v("eta") / 100.0);
    c.eq("P1", "{P2} / ({eta} / 100 %)", p1);
    let pv = p1 - c.v("P2");
    c.eq("Pv", "{P1} − {P2}", pv);
    let s = p1 / c.v("cosphi");
    c.eq("S", "{P1} / {cosphi}", s);
    let u = c.v("U");
    if c.choice("system") == "single" {
        c.eq("I", "{S} / {U}", s / u);
    } else {
        c.eq("I", "{S} / (√3 · {U})", s / (SQRT3 * u));
        c.assume("as.three.balanced");
    }
    c.assume("as.motor.shaft");
    c.assume("as.motor.steady");
    c.assume("as.sinusoidal");
    c.assume("as.sc.no_protection");
}

fn color(id: &str) -> &str {
    id.split_once('_').map_or(id, |x| x.1)
}

fn tolerance(id: &str) -> f64 {
    match color(id) {
        "gold" => 5.0,
        "silver" => 10.0,
        "brown" => 1.0,
        "red" => 2.0,
        "green" => 0.5,
        "blue" => 0.25,
        _ => 0.1,
    }
}

fn temp_coeff(id: &str) -> f64 {
    match color(id) {
        "brown" => 100.0,
        "red" => 50.0,
        "yellow" => 25.0,
        "orange" => 15.0,
        "blue" => 10.0,
        _ => 5.0,
    }
}

fn digit(id: &str) -> f64 {
    DIGITS.iter().position(|d| *d == id).unwrap_or(0) as f64
}

fn tolerance_steps(c: &mut Ctx, r: &str) {
    let tol = tolerance(c.choice("tol"));
    c.var("t", "t", tol, "%");
    let v = c.v(r);
    c.eq(
        "Rmin",
        &format!("{{{r}}} · (1 − {{t}} / 100 %)"),
        v * (1.0 - tol / 100.0),
    );
    c.eq(
        "Rmax",
        &format!("{{{r}}} · (1 + {{t}} / 100 %)"),
        v * (1.0 + tol / 100.0),
    );
    if c.choice("bands") == "b6" {
        let tc = temp_coeff(c.choice("tc"));
        c.var("tc", "α", tc, "ppm/K");
        c.eq(
            "dRK",
            &format!("{{{r}}} · {{tc}} · 10⁻⁶ · 1 K"),
            v * tc * 1e-6,
        );
    }
}

fn colorcode(c: &mut Ctx) {
    let bands = c.choice("bands").to_string();
    let tol = c.choice("tol").to_string();
    let tc = c.choice("tc").to_string();
    let mut shown: Vec<String>;
    if c.mode() == "encode" {
        let series = c.choice("series").to_string();
        let r = c.v("R");
        let mut e = eseries::nearest(&series, r);
        let rn = e.value();
        c.eq(
            "RN",
            &trf(c.lang, "f.nearest", &[("series", series.clone())]),
            rn,
        );
        c.eq("dev", "({RN} − {R}) / {R} · 100 %", (rn - r) / r * 100.0);
        if !e.to_digits(if bands == "b4" { 2 } else { 3 }) {
            c.fail("bands", "err.color_digits");
            return;
        }
        if !(-2..=9).contains(&e.exp) {
            c.fail("R", "err.color_range");
            return;
        }
        let mult = match e.exp {
            -2 => "m_silver",
            -1 => "m_gold",
            n => MULTIPLIERS[n as usize],
        };
        shown = e
            .mantissa
            .to_string()
            .bytes()
            .map(|b| DIGITS[(b - b'0') as usize].to_string())
            .collect();
        shown.push(mult.into());
        shown.push(tol);
        if bands == "b6" {
            shown.push(tc);
        }
        let lang = c.lang;
        let names: Vec<&str> = shown
            .iter()
            .map(|s| tr(lang, &format!("color.{}", color(s))))
            .collect();
        let detail: Vec<&str> = shown
            .iter()
            .map(|s| tr(lang, &format!("choice.{s}")))
            .collect();
        c.text(
            "colors",
            tr(lang, "f.colors"),
            &detail.join(", "),
            &names.join(" – "),
            rn,
        );
        tolerance_steps(c, "RN");
        c.assume("as.color.nearest");
    } else {
        let ids: Vec<String> = ["d1", "d2", "d3", "mult"]
            .iter()
            .filter(|k| **k != "d3" || bands != "b4")
            .map(|k| c.choice(k).to_string())
            .collect();
        shown = ids.clone();
        shown.push(tol);
        if bands == "b6" {
            shown.push(tc);
        }
        let mult = c.choice("mult").to_string();
        let m = match mult.as_str() {
            "m_gold" => 0.1,
            "m_silver" => 0.01,
            id => 10f64.powi(MULTIPLIERS.iter().position(|x| *x == id).unwrap_or(0) as i32),
        };
        c.var("M", "M", m, "Ω");
        let (a, b, d) = (digit(&ids[0]), digit(&ids[1]), digit(&ids[2]));
        c.var("a", "a", a, "");
        c.var("b", "b", b, "");
        if bands == "b4" {
            c.eq("R", "({a} · 10 + {b}) · {M}", (a * 10.0 + b) * m);
        } else {
            c.var("d", "c", d, "");
            c.eq(
                "R",
                "({a} · 100 + {b} · 10 + {d}) · {M}",
                (a * 100.0 + b * 10.0 + d) * m,
            );
        }
        tolerance_steps(c, "R");
        c.assume("as.color.direction");
    }
    c.show_bands(shown.iter().map(|s| color(s).to_string()).collect());
    c.assume("as.color.code");
    c.assume("as.color.tolerance");
}

fn led(c: &mut Ctx) {
    let ur = c.v("Us") - c.v("n") * c.v("Uf");
    if ur <= 1e-9 * c.v("Us") {
        c.fail("Us", "err.led_supply");
        return;
    }
    c.eq("UR", "{Us} − {n} · {Uf}", ur);
    let r = ur / c.v("If");
    c.eq("R", "{UR} / {If}", r);
    let series = c.choice("series").to_string();
    let rn = eseries::next_up(&series, r).value();
    c.eq("RN", &trf(c.lang, "f.next", &[("series", series)]), rn);
    c.eq("I", "{UR} / {RN}", ur / rn);
    c.eq("P", "{UR}² / {RN}", ur * ur / rn);
    c.assume("as.led.dc");
    c.assume("as.led.data");
    c.assume("as.led.next");
    c.assume("as.led.power");
}

fn divider(c: &mut Ctx) {
    let (u, r1, r2) = (c.v("U"), c.v("R1"), c.v("R2"));
    let u20 = u * r2 / (r1 + r2);
    c.eq("U20", "{U} · {R2} / ({R1} + {R2})", u20);
    if c.mode() == "loaded" {
        let rl = c.v("RL");
        let p = r2 * rl / (r2 + rl);
        c.eq("R2L", "{R2} · {RL} / ({R2} + {RL})", p);
        let u2 = u * p / (r1 + p);
        c.eq("U2", "{U} · {R2L} / ({R1} + {R2L})", u2);
        c.eq(
            "dev",
            "({U2} − {U20}) / {U20} · 100 %",
            (u2 - u20) / u20 * 100.0,
        );
        c.eq("I", "{U} / ({R1} + {R2L})", u / (r1 + p));
        c.assume("as.div.loaded");
    } else {
        c.eq("I", "{U} / ({R1} + {R2})", u / (r1 + r2));
        c.assume("as.div.open");
    }
    let i = c.v("I");
    c.eq("P", "{U} · {I}", u * i);
    c.assume("as.resistors.ideal");
    c.assume("as.rms");
}

fn standby(c: &mut Ctx) {
    let e = c.v("P") * c.v("td") * c.v("d");
    c.eq("E", "{P} · {td} · {d}", e);
    let k = e * c.v("tariff");
    c.eq("K", "{E} · {tariff}", k);
    c.assume("as.standby.constant");
    let cur = c.currency().to_string();
    c.assume_f("as.cost.tariff", &[("cur", cur)]);
    c.assume("as.cost.rounding");
}

fn battery(c: &mut Ctx) {
    let f = c.v("k") / 100.0 * (c.v("eta") / 100.0);
    if c.mode() == "capacity" {
        let el = c.v("P") * c.v("t");
        c.eq("EL", "{P} · {t}", el);
        let en = el / f;
        c.eq("EN", "{EL} / ({k} / 100 % · {eta} / 100 %)", en);
        let q = en / c.v("U");
        c.eq("Q", "{EN} / {U}", q);
    } else {
        if c.mode() == "runtime_ah" {
            let en = c.v("Q") * c.v("U");
            c.eq("EN", "{Q} · {U}", en);
        }
        let eu = c.v("EN") * f;
        c.eq("Eu", "{EN} · {k} / 100 % · {eta} / 100 %", eu);
        let t = eu / c.v("P");
        c.eq("t", "{Eu} / {P}", t);
    }
    c.assume("as.energy.constant");
    c.assume("as.battery.usable");
    c.assume("as.battery.efficiency");
    c.assume("as.battery.real");
}

fn evcharge(c: &mut Ctx) {
    let (s1, s2) = (c.v("s1"), c.v("s2"));
    if s2 <= s1 {
        c.fail("s2", "err.ev_range");
        return;
    }
    let eb = c.v("C") * (s2 - s1) / 100.0;
    c.eq("EB", "{C} · ({s2} − {s1}) / 100 %", eb);
    let e = eb / (1.0 - c.v("v") / 100.0);
    c.eq("E", "{EB} / (1 − {v} / 100 %)", e);
    let t = e / c.v("P");
    c.eq("t", "{E} / {P}", t);
    let k = e * c.v("tariff");
    c.eq("K", "{E} · {tariff}", k);
    c.assume("as.ev.power");
    c.assume("as.ev.constant");
    c.assume("as.ev.loss");
    let cur = c.currency().to_string();
    c.assume_f("as.cost.tariff", &[("cur", cur)]);
    c.assume("as.cost.rounding");
}

fn solar(c: &mut Ctx) {
    let e = c.v("P") * c.v("y");
    c.eq("E", "{P} · {y}", e);
    if c.mode() == "payback" {
        let es = e * c.v("a") / 100.0;
        c.eq("Es", "{E} · {a} / 100 %", es);
        let ef = e - es;
        c.eq("Ef", "{E} − {Es}", ef);
        let g = es * c.v("tariff") + ef * c.v("feed") - c.v("Kb");
        if g <= 0.0 {
            c.fail("Kb", "err.no_payback");
            return;
        }
        c.eq("G", "{Es} · {tariff} + {Ef} · {feed} − {Kb}", g);
        let t = c.v("K0") / g;
        c.eq("T", "{K0} / {G}", t);
        c.assume("as.solar.payback");
        c.assume("as.solar.tariffs");
        c.assume("as.cost.rounding");
    } else {
        c.eq("Em", "{E} / 12", e / 12.0);
        c.assume("as.solar.month");
    }
    c.assume("as.solar.yield");
    c.assume("as.solar.ageing");
}
