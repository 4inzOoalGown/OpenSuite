use crate::num::{self, Prec};
use crate::text::{tr, trf};
use crate::units::{convert, Dim, Unit};
use crate::Lang;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Positive,
    NonNegative,
    Any,
    CosPhi,
    Temperature,
    Percent,
    Share,
    Loss,
    Count,
    HoursPerDay,
    DaysPerYear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Number,
    List,
    Choice(&'static [&'static str]),
}

#[derive(Debug, Clone, Copy)]
pub struct InputDef {
    pub key: &'static str,
    pub sym: &'static str,
    pub name: &'static str,
    pub dim: Dim,
    pub unit: &'static str,
    pub default_unit: &'static str,
    pub rule: Rule,
    pub kind: Kind,
    pub modes: &'static [&'static str],
    pub when: Option<(&'static str, &'static [&'static str])>,
    pub example: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct OutDef {
    pub key: &'static str,
    pub sym: &'static str,
    pub name: &'static str,
    pub dim: Dim,
    pub unit: &'static str,
    pub fin: bool,
}

pub struct CalcDef {
    pub id: &'static str,
    pub group: &'static str,
    pub modes: &'static [&'static str],
    pub inputs: &'static [InputDef],
    pub outputs: &'static [OutDef],
    pub run: fn(&mut Ctx),
}

pub const LIST_MIN: usize = 2;
pub const LIST_MAX: usize = 20;
pub const TEMP_MIN: f64 = -50.0;
pub const TEMP_MAX: f64 = 200.0;
pub const COUNT_MAX: f64 = 1_000_000.0;
pub const DIGITS_MIN: u32 = 2;
pub const DIGITS_MAX: u32 = 8;
pub const DIGITS_DEFAULT: u32 = 4;

impl InputDef {
    pub fn active(&self, mode: &str, choices: &HashMap<&str, String>) -> bool {
        if !self.modes.is_empty() && !self.modes.contains(&mode) {
            return false;
        }
        match self.when {
            Some((k, vals)) => choices.get(k).is_some_and(|v| vals.contains(&v.as_str())),
            None => true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Request {
    pub calc: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub inputs: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Given {
    pub key: String,
    pub sym: String,
    pub label: String,
    pub text: String,
    pub value: Option<f64>,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub key: String,
    pub sym: String,
    pub label: String,
    pub formula: String,
    pub substituted: String,
    pub result: String,
    pub value: f64,
    pub unit: String,
    #[serde(rename = "final")]
    pub fin: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultValue {
    pub key: String,
    pub sym: String,
    pub label: String,
    pub value: f64,
    pub unit: String,
    pub display_value: f64,
    pub display_unit: String,
    pub sign: String,
    pub text: String,
    pub precision: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub textual: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FieldError {
    pub key: String,
    pub code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub ok: bool,
    pub calc: String,
    pub mode: String,
    pub title: String,
    pub mode_label: String,
    pub lang: Lang,
    pub digits: u32,
    pub given: Vec<Given>,
    pub wanted: Vec<Given>,
    pub conversions: Vec<String>,
    pub steps: Vec<Step>,
    pub results: Vec<ResultValue>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<String>,
    pub assumptions: Vec<String>,
    pub errors: Vec<FieldError>,
    pub precision_note: String,
    pub disclaimer: String,
    pub labels: HashMap<&'static str, &'static str>,
}

#[derive(Clone)]
struct Var {
    sym: String,
    value: f64,
    text: String,
}

pub struct Ctx<'a> {
    pub lang: Lang,
    pub digits: u32,
    mode: String,
    def: &'a CalcDef,
    vars: HashMap<String, Var>,
    choices: HashMap<&'static str, String>,
    lists: HashMap<&'static str, Vec<f64>>,
    currency: Option<&'static str>,
    given: Vec<Given>,
    conversions: Vec<String>,
    steps: Vec<Step>,
    results: Vec<ResultValue>,
    bands: Vec<String>,
    assumptions: Vec<String>,
    errors: Vec<FieldError>,
}

pub fn subscript_items(sym: &str, i: usize) -> String {
    format!("{sym}_{}", i + 1)
}

fn wrap(text: &str, value: f64, squared: bool) -> String {
    if value < 0.0 || (squared && text.contains(' ')) {
        format!("({text})")
    } else {
        text.to_string()
    }
}

fn unit_suffix(unit: &str) -> String {
    match unit {
        "" => String::new(),
        "°" => "°".into(),
        u => format!(" {u}"),
    }
}

pub fn dim_unit(dim: Dim, unit: &str) -> Unit {
    dim.unit(unit).unwrap_or(Unit {
        sym: "",
        factor: 1.0,
        auto: false,
        currency: None,
    })
}

pub fn display_unit(dim: Dim, unit: &str, value: f64) -> Unit {
    if dim == Dim::Money {
        return dim.auto(value, Some(unit));
    }
    let base = dim_unit(dim, unit);
    if base.auto {
        dim.auto(value * base.factor, None)
    } else {
        base
    }
}

pub fn result_prec(dim: Dim, digits: u32) -> Prec {
    if dim == Dim::Money {
        Prec::Dec(2)
    } else {
        Prec::Sig(digits)
    }
}

pub fn with_unit(n: &str, unit: &str) -> String {
    format!("{n}{}", unit_suffix(unit))
}

impl<'a> Ctx<'a> {
    pub fn mode(&self) -> &str {
        &self.mode
    }

    pub fn v(&self, key: &str) -> f64 {
        self.vars.get(key).map(|v| v.value).unwrap_or(f64::NAN)
    }

    pub fn choice(&self, key: &str) -> &str {
        self.choices.get(key).map(String::as_str).unwrap_or("")
    }

    pub fn list(&self, key: &str) -> Vec<f64> {
        self.lists.get(key).cloned().unwrap_or_default()
    }

    pub fn currency(&self) -> &'static str {
        self.currency.unwrap_or("CHF")
    }

    fn render(&self, template: &str) -> (String, String) {
        let mut formula = String::new();
        let mut subst = String::new();
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            formula.push_str(&rest[..start]);
            subst.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let end = after.find('}').expect("template brace");
            let key = &after[..end];
            rest = &after[end + 1..];
            let squared = rest.starts_with('²');
            let var = self
                .vars
                .get(key)
                .unwrap_or_else(|| panic!("unknown variable {key}"));
            if squared && var.sym.contains(' ') {
                formula.push_str(&format!("({})", var.sym));
            } else {
                formula.push_str(&var.sym);
            }
            subst.push_str(&wrap(&var.text, var.value, squared));
        }
        formula.push_str(rest);
        subst.push_str(rest);
        (formula, subst)
    }

    fn out_def(&self, key: &str) -> OutDef {
        *self
            .def
            .outputs
            .iter()
            .find(|o| o.key == key)
            .unwrap_or_else(|| panic!("unknown output {key}"))
    }

    pub fn eq(&mut self, key: &'static str, template: &str, value: f64) -> f64 {
        let o = self.out_def(key);
        let unit = if o.unit == "$" {
            self.currency().to_string()
        } else {
            o.unit.to_string()
        };
        let (rhs_f, rhs_s) = self.render(template);
        let text = with_unit(&num::format(value, Prec::Inter, self.lang), &unit);
        let sign = num::approx_sign(value, Prec::Inter);
        let label = tr(self.lang, o.name).to_string();
        self.steps.push(Step {
            key: key.into(),
            sym: o.sym.into(),
            label: label.clone(),
            formula: format!("{} = {rhs_f}", o.sym),
            substituted: format!("{} = {rhs_s}", o.sym),
            result: format!("{} {sign} {text}", o.sym),
            value,
            unit: unit.clone(),
            fin: o.fin,
        });
        self.vars.insert(
            key.into(),
            Var {
                sym: o.sym.into(),
                value,
                text,
            },
        );
        if o.fin {
            self.push_result(key, o, &label, value, &unit);
        }
        value
    }

    fn push_result(&mut self, key: &str, o: OutDef, label: &str, value: f64, unit: &str) {
        let prec = result_prec(o.dim, self.digits);
        let disp = display_unit(o.dim, unit, value);
        let base = o.dim.unit(unit).unwrap_or(disp);
        let dv = convert(value, base, disp);
        let n = num::format(dv, prec, self.lang);
        let sign = num::approx_sign(dv, prec);
        let precision = match prec {
            Prec::Dec(d) => trf(self.lang, "prec.dec", &[("n", d.to_string())]),
            Prec::Sig(d) => trf(self.lang, "prec.sig", &[("n", d.to_string())]),
            _ => String::new(),
        };
        self.results.push(ResultValue {
            key: key.into(),
            sym: o.sym.into(),
            label: label.into(),
            value,
            unit: unit.into(),
            display_value: num::rounded(dv, prec),
            display_unit: disp.sym.into(),
            sign: sign.into(),
            text: with_unit(&n, disp.sym),
            precision,
            textual: false,
        });
    }

    pub fn var(&mut self, key: &str, sym: &str, value: f64, unit: &str) {
        let text = with_unit(&num::format(value, Prec::Short, self.lang), unit);
        self.vars.insert(
            key.into(),
            Var {
                sym: sym.into(),
                value,
                text,
            },
        );
    }

    pub fn text(&mut self, key: &str, formula: &str, substituted: &str, text: &str, value: f64) {
        let o = self.out_def(key);
        let label = tr(self.lang, o.name).to_string();
        self.steps.push(Step {
            key: key.into(),
            sym: o.sym.into(),
            label: label.clone(),
            formula: formula.into(),
            substituted: substituted.into(),
            result: text.into(),
            value,
            unit: String::new(),
            fin: o.fin,
        });
        self.results.push(ResultValue {
            key: key.into(),
            sym: o.sym.into(),
            label,
            value,
            unit: String::new(),
            display_value: value,
            display_unit: String::new(),
            sign: String::new(),
            text: text.into(),
            precision: String::new(),
            textual: true,
        });
    }

    pub fn show_bands(&mut self, bands: Vec<String>) {
        self.bands = bands;
    }

    pub fn constant(
        &mut self,
        key: &'static str,
        sym: &str,
        name: &str,
        value: f64,
        unit: &str,
        note: &str,
    ) {
        let text = with_unit(&num::format(value, Prec::Short, self.lang), unit);
        self.given.push(Given {
            key: key.into(),
            sym: sym.into(),
            label: tr(self.lang, name).into(),
            text: text.clone(),
            value: Some(value),
            unit: unit.into(),
            note: Some(tr(self.lang, note).into()),
        });
        self.vars.insert(
            key.into(),
            Var {
                sym: sym.into(),
                value,
                text,
            },
        );
    }

    pub fn assume(&mut self, key: &str) {
        self.assumptions.push(tr(self.lang, key).into());
    }

    pub fn assume_f(&mut self, key: &str, args: &[(&str, String)]) {
        self.assumptions.push(trf(self.lang, key, args));
    }

    pub fn fail(&mut self, key: &str, msg: &str) {
        self.errors.push(FieldError {
            key: key.into(),
            code: "invalid",
            index: None,
            message: tr(self.lang, msg).into(),
        });
    }

    pub fn failed(&self) -> bool {
        !self.errors.is_empty()
    }
}

fn field_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

struct Parsed {
    value: f64,
    entered: String,
    unit: Unit,
}

fn parse_field(
    lang: Lang,
    def: &InputDef,
    v: Option<&Value>,
    label: &str,
) -> Result<Parsed, (&'static str, String)> {
    let obj = v.and_then(|v| v.as_object());
    let raw = obj
        .and_then(|o| o.get("value"))
        .and_then(field_text)
        .unwrap_or_default();
    if raw.trim().is_empty() {
        return Err((
            "required",
            trf(lang, "err.required", &[("name", label.into())]),
        ));
    }
    let value = num::parse(&raw, lang).ok_or_else(|| {
        (
            "invalid",
            trf(
                lang,
                "err.number",
                &[("name", label.into()), ("value", raw.trim().into())],
            ),
        )
    })?;
    let unit_raw = obj
        .and_then(|o| o.get("unit"))
        .and_then(|u| u.as_str())
        .unwrap_or(def.default_unit);
    let unit = def.dim.unit(unit_raw).ok_or_else(|| {
        let allowed: Vec<&str> = def.dim.units().iter().map(|u| u.sym).collect();
        (
            "invalid",
            trf(
                lang,
                "err.unit",
                &[
                    ("name", label.into()),
                    ("unit", unit_raw.into()),
                    ("allowed", allowed.join(", ")),
                ],
            ),
        )
    })?;
    let ok = match def.rule {
        Rule::Positive => value > 0.0,
        Rule::NonNegative => value >= 0.0,
        Rule::Any => true,
        Rule::CosPhi => value > 0.0 && value <= 1.0,
        Rule::Temperature => (TEMP_MIN..=TEMP_MAX).contains(&value),
        Rule::Percent => value > 0.0 && value <= 100.0,
        Rule::Share => (0.0..=100.0).contains(&value),
        Rule::Loss => (0.0..100.0).contains(&value),
        Rule::Count => value.fract() == 0.0 && (1.0..=COUNT_MAX).contains(&value),
        Rule::HoursPerDay => value > 0.0 && value * unit.factor <= 86_400.0,
        Rule::DaysPerYear => value > 0.0 && value <= 366.0,
    };
    if !ok {
        let key = match def.rule {
            Rule::Positive => "err.positive",
            Rule::NonNegative => "err.nonnegative",
            Rule::CosPhi => "err.cosphi",
            Rule::Percent => "err.percent",
            Rule::Share => "err.share",
            Rule::Loss => "err.loss",
            Rule::Count => "err.count",
            Rule::HoursPerDay => "err.hours",
            Rule::DaysPerYear => "err.days",
            _ => "err.temperature",
        };
        return Err(("invalid", trf(lang, key, &[("name", label.into())])));
    }
    let entered = with_unit(&num::format(value, Prec::Short, lang), unit.sym);
    Ok(Parsed {
        value,
        entered,
        unit,
    })
}

fn calc_unit(def: &InputDef, entered: Unit) -> Unit {
    if matches!(def.dim, Dim::Tariff | Dim::Money) {
        if let Some(c) = entered.currency {
            return def.dim.auto(1.0, Some(c));
        }
    }
    def.dim.unit(def.unit).expect("calc unit")
}

pub fn labels(lang: Lang) -> HashMap<&'static str, &'static str> {
    [
        "sec.given",
        "sec.wanted",
        "sec.conversions",
        "sec.steps",
        "sec.results",
        "sec.assumptions",
        "sec.disclaimer",
        "sec.notes",
        "col.symbol",
        "col.quantity",
        "col.value",
        "step.formula",
        "step.substituted",
        "step.result",
    ]
    .into_iter()
    .map(|k| (k, tr(lang, k)))
    .collect()
}

pub fn evaluate(def: &CalcDef, req: &Request, lang: Lang, digits: u32) -> Outcome {
    let digits = digits.clamp(DIGITS_MIN, DIGITS_MAX);
    let mode = if def.modes.contains(&req.mode.as_str()) {
        req.mode.clone()
    } else {
        def.modes[0].to_string()
    };
    let mut c = Ctx {
        lang,
        digits,
        mode,
        def,
        vars: HashMap::new(),
        choices: HashMap::new(),
        lists: HashMap::new(),
        currency: None,
        given: vec![],
        conversions: vec![],
        steps: vec![],
        results: vec![],
        bands: vec![],
        assumptions: vec![],
        errors: vec![],
    };
    for d in def.inputs {
        if let Kind::Choice(opts) = d.kind {
            let v = req
                .inputs
                .get(d.key)
                .and_then(|v| v.as_str())
                .unwrap_or(opts[0]);
            if opts.contains(&v) {
                c.choices.insert(d.key, v.to_string());
            } else {
                c.choices.insert(d.key, opts[0].to_string());
                c.errors.push(FieldError {
                    key: d.key.into(),
                    code: "invalid",
                    index: None,
                    message: trf(lang, "err.choice", &[("name", tr(lang, d.name).into())]),
                });
            }
        }
    }
    for d in def.inputs {
        if !d.active(&c.mode, &c.choices) {
            continue;
        }
        let label = tr(lang, d.name).to_string();
        match d.kind {
            Kind::Choice(_) => {
                let v = c.choices[d.key].clone();
                c.given.push(Given {
                    key: d.key.into(),
                    sym: String::new(),
                    label,
                    text: tr(lang, &format!("choice.{v}")).into(),
                    value: None,
                    unit: String::new(),
                    note: None,
                });
            }
            Kind::Number => match parse_field(lang, d, req.inputs.get(d.key), &label) {
                Ok(p) => {
                    let cu = calc_unit(d, p.unit);
                    if matches!(d.dim, Dim::Tariff | Dim::Money) {
                        if c.currency.is_some() && c.currency != p.unit.currency {
                            c.errors.push(FieldError {
                                key: d.key.into(),
                                code: "invalid",
                                index: None,
                                message: trf(lang, "err.currency", &[("name", label)]),
                            });
                            continue;
                        }
                        c.currency = p.unit.currency;
                    }
                    let value = convert(p.value, p.unit, cu);
                    let text = with_unit(&num::format(value, Prec::Short, lang), cu.sym);
                    if p.unit.sym != cu.sym {
                        c.conversions
                            .push(format!("{} = {} = {}", d.sym, p.entered, text));
                    }
                    c.given.push(Given {
                        key: d.key.into(),
                        sym: d.sym.into(),
                        label,
                        text: p.entered,
                        value: Some(p.value),
                        unit: p.unit.sym.into(),
                        note: None,
                    });
                    c.vars.insert(
                        d.key.into(),
                        Var {
                            sym: d.sym.into(),
                            value,
                            text,
                        },
                    );
                }
                Err(m) => c.errors.push(FieldError {
                    key: d.key.into(),
                    code: m.0,
                    index: None,
                    message: m.1,
                }),
            },
            Kind::List => {
                let items = req
                    .inputs
                    .get(d.key)
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                if items.len() < LIST_MIN || items.len() > LIST_MAX {
                    c.errors.push(FieldError {
                        key: d.key.into(),
                        code: "invalid",
                        index: None,
                        message: trf(
                            lang,
                            "err.list_count",
                            &[("min", LIST_MIN.to_string()), ("max", LIST_MAX.to_string())],
                        ),
                    });
                    continue;
                }
                let mut vals = vec![];
                for (i, it) in items.iter().enumerate() {
                    let sym = subscript_items(d.sym, i);
                    let l = format!("{label} {sym}");
                    match parse_field(lang, d, Some(it), &l) {
                        Ok(p) => {
                            let cu = calc_unit(d, p.unit);
                            let value = convert(p.value, p.unit, cu);
                            let text = with_unit(&num::format(value, Prec::Short, lang), cu.sym);
                            if p.unit.sym != cu.sym {
                                c.conversions
                                    .push(format!("{sym} = {} = {}", p.entered, text));
                            }
                            c.given.push(Given {
                                key: format!("{}.{i}", d.key),
                                sym: sym.clone(),
                                label: label.clone(),
                                text: p.entered,
                                value: Some(p.value),
                                unit: p.unit.sym.into(),
                                note: None,
                            });
                            c.vars
                                .insert(format!("{}.{i}", d.key), Var { sym, value, text });
                            vals.push(value);
                        }
                        Err(m) => c.errors.push(FieldError {
                            key: d.key.into(),
                            code: m.0,
                            index: Some(i),
                            message: m.1,
                        }),
                    }
                }
                c.lists.insert(d.key, vals);
            }
        }
    }
    if c.errors.is_empty() {
        (def.run)(&mut c);
        if c.steps.iter().any(|s| !s.value.is_finite()) {
            c.errors.push(FieldError {
                key: String::new(),
                code: "invalid",
                index: None,
                message: tr(lang, "err.range").into(),
            });
        }
    }
    if !c.errors.is_empty() {
        c.steps.clear();
        c.results.clear();
        c.bands.clear();
    }
    let wanted = def
        .outputs
        .iter()
        .filter(|o| o.fin && c.results.iter().any(|r| r.key == o.key))
        .map(|o| Given {
            key: o.key.into(),
            sym: o.sym.into(),
            label: tr(lang, o.name).into(),
            text: String::new(),
            value: None,
            unit: String::new(),
            note: None,
        })
        .collect();
    let precision_note = trf(
        lang,
        "note.precision",
        &[
            ("n", digits.to_string()),
            ("i", num::INTER_DIGITS.to_string()),
        ],
    );
    Outcome {
        ok: c.errors.is_empty(),
        calc: def.id.into(),
        title: tr(lang, &format!("calc.{}", def.id)).into(),
        mode_label: if def.modes.len() > 1 {
            tr(lang, &format!("mode.{}.{}", def.id, c.mode)).into()
        } else {
            String::new()
        },
        mode: c.mode,
        lang,
        digits,
        given: c.given,
        wanted,
        conversions: c.conversions,
        steps: c.steps,
        results: c.results,
        bands: c.bands,
        assumptions: c.assumptions,
        errors: c.errors,
        precision_note,
        disclaimer: tr(lang, "disclaimer").into(),
        labels: labels(lang),
    }
}
