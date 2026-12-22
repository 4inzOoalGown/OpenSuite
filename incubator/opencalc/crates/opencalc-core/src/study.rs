use crate::calc::{
    dim_unit, display_unit, evaluate, result_prec, with_unit, CalcDef, FieldError, InputDef, Kind,
    Outcome, Request, Rule, COUNT_MAX,
};
use crate::num::{self, Prec};
use crate::text::{tr, trf};
use crate::units::{convert, Dim, Unit};
use crate::Lang;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub const POINTS_MIN: usize = 2;
pub const POINTS_MAX: usize = 201;
pub const POINTS_DEFAULT: usize = 21;
pub const VARIANTS_MIN: usize = 2;
pub const VARIANTS_MAX: usize = 6;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SweepRequest {
    #[serde(flatten)]
    pub base: Request,
    pub vary: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub points: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Column {
    pub key: String,
    pub sym: String,
    pub label: String,
    pub unit: String,
    pub textual: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SweepCell {
    pub value: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SweepRow {
    pub x: f64,
    pub text: String,
    pub current: bool,
    pub ok: bool,
    pub reason: String,
    pub cells: Vec<Option<SweepCell>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Sweep {
    pub input: Column,
    pub from: f64,
    pub to: f64,
    pub from_text: String,
    pub to_text: String,
    pub points: usize,
    pub columns: Vec<Column>,
    pub rows: Vec<SweepRow>,
    pub current: Option<String>,
    pub current_in_range: bool,
    pub errors: Vec<FieldError>,
}

fn clean(x: f64) -> f64 {
    num::rounded(x, Prec::Sig(12))
}

fn default_range(def: &InputDef, unit: Unit, v: Option<f64>) -> (f64, f64) {
    let v = v
        .or_else(|| {
            let own = def.dim.unit(def.default_unit)?;
            Some(convert(def.example.parse().ok()?, own, unit))
        })
        .unwrap_or(1.0);
    let (lo, hi) = if v > 0.0 {
        (0.5 * v, 1.5 * v)
    } else if v < 0.0 {
        (1.5 * v, 0.5 * v)
    } else if def.rule == Rule::Any {
        (-1.0, 1.0)
    } else {
        (0.0, 1.0)
    };
    let (lo, hi) = match def.rule {
        Rule::CosPhi => (v.min(0.5), 1.0),
        Rule::Percent => (v.min(10.0), 100.0),
        Rule::Share => (0.0, 100.0),
        Rule::Loss => (0.0, v.max(30.0)),
        Rule::Temperature => (v.min(-20.0), v.max(100.0)),
        Rule::Count if v <= 20.0 => (1.0, (2.0 * v).max(10.0)),
        Rule::Count => (lo.round(), hi.round().min(COUNT_MAX)),
        Rule::HoursPerDay => (lo, hi.min(86_400.0 / unit.factor)),
        Rule::DaysPerYear => (lo, hi.min(366.0)),
        _ => (lo, hi),
    };
    let short = |x| num::rounded(x, Prec::Sig(6));
    (short(lo), short(hi))
}

fn find_input<'a>(def: &'a CalcDef, vary: &str) -> Option<(&'a InputDef, Option<usize>)> {
    let (key, index) = match vary.split_once('.') {
        Some((k, i)) => (k, Some(i.parse::<usize>().ok()?)),
        None => (vary, None),
    };
    let d = def.inputs.iter().find(|i| i.key == key)?;
    match (d.kind, index) {
        (Kind::Number, None) | (Kind::List, Some(_)) => Some((d, index)),
        _ => None,
    }
}

fn error(key: &str, message: String) -> FieldError {
    FieldError {
        key: key.into(),
        code: "invalid",
        index: None,
        message,
    }
}

fn reason(o: &Outcome) -> String {
    let mut m: Vec<&str> = vec![];
    for e in &o.errors {
        if !m.contains(&e.message.as_str()) {
            m.push(&e.message);
        }
    }
    m.join(" ")
}

fn columns(def: &CalcDef, outs: &[Outcome], lang: Lang) -> Vec<(Column, Dim, Unit)> {
    let mut cols = vec![];
    for o in def.outputs.iter().filter(|o| o.fin) {
        let all: Vec<_> = outs
            .iter()
            .flat_map(|x| x.results.iter().filter(|r| r.key == o.key))
            .collect();
        let Some(first) = all.first() else {
            continue;
        };
        let max = all.iter().map(|r| r.value.abs()).fold(0.0, f64::max);
        let unit = display_unit(o.dim, &first.unit, max);
        cols.push((
            Column {
                key: o.key.into(),
                sym: o.sym.into(),
                label: tr(lang, o.name).into(),
                unit: unit.sym.into(),
                textual: first.textual,
            },
            o.dim,
            unit,
        ));
    }
    cols
}

pub fn sweep(def: &CalcDef, req: &SweepRequest, lang: Lang, digits: u32) -> Result<Sweep, String> {
    let (d, index) =
        find_input(def, &req.vary).ok_or_else(|| format!("unknown input {}", req.vary))?;
    let field = {
        let v = req.base.inputs.get(d.key);
        match index {
            Some(i) => v.and_then(|v| v.as_array()).and_then(|a| a.get(i)),
            None => v,
        }
    };
    if index.is_some() && field.is_none() {
        return Err(format!("unknown input {}", req.vary));
    }
    let unit = field
        .and_then(|f| f.get("unit"))
        .and_then(|u| u.as_str())
        .and_then(|u| d.dim.unit(u))
        .unwrap_or_else(|| dim_unit(d.dim, d.default_unit));
    let current = field.and_then(|f| f.get("value")).and_then(|v| match v {
        Value::String(s) => num::parse(s, lang),
        Value::Number(n) => n.as_f64(),
        _ => None,
    });
    let mut errors = vec![];
    let (mut from, mut to) = default_range(d, unit, current);
    for (key, raw, slot) in [("from", &req.from, &mut from), ("to", &req.to, &mut to)] {
        if raw.trim().is_empty() {
            continue;
        }
        match num::parse(raw, lang) {
            Some(v) => *slot = v,
            None => errors.push(error(
                key,
                trf(
                    lang,
                    "err.number",
                    &[
                        ("name", tr(lang, &format!("sweep.{key}")).into()),
                        ("value", raw.trim().chars().take(40).collect()),
                    ],
                ),
            )),
        }
    }
    if errors.is_empty() && !(from < to && (to - from).is_finite()) {
        errors.push(error("to", tr(lang, "err.sweep_order").into()));
    }
    let points = req.points.unwrap_or(POINTS_DEFAULT);
    if !(POINTS_MIN..=POINTS_MAX).contains(&points) {
        errors.push(error(
            "points",
            trf(
                lang,
                "err.sweep_points",
                &[
                    ("min", POINTS_MIN.to_string()),
                    ("max", POINTS_MAX.to_string()),
                ],
            ),
        ));
    }
    let short = |x: f64| num::format(x, Prec::Short, lang);
    let sym = match index {
        Some(i) => crate::calc::subscript_items(d.sym, i),
        None => d.sym.to_string(),
    };
    let mut out = Sweep {
        input: Column {
            key: req.vary.clone(),
            sym,
            label: tr(lang, d.name).into(),
            unit: unit.sym.into(),
            textual: false,
        },
        from,
        to,
        from_text: short(from),
        to_text: short(to),
        points,
        columns: vec![],
        rows: vec![],
        current: current.map(|c| with_unit(&short(c), unit.sym)),
        current_in_range: current.is_some_and(|c| c >= from && c <= to),
        errors,
    };
    if !out.errors.is_empty() {
        return Ok(out);
    }
    let mut xs: Vec<f64> = (0..points)
        .map(|i| {
            if i + 1 == points {
                return to;
            }
            let x = clean(from + (to - from) * (i as f64 / (points - 1) as f64));
            if d.rule == Rule::Count {
                x.round()
            } else {
                x
            }
        })
        .collect();
    if let Some(c) = current.filter(|_| out.current_in_range) {
        xs.push(c);
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    let mut outs: Vec<Outcome> = Vec::with_capacity(xs.len());
    let mut r = req.base.clone();
    for x in &xs {
        let v = json!({ "value": x, "unit": unit.sym });
        match index {
            Some(i) => r.inputs[d.key][i] = v,
            None => {
                r.inputs.insert(d.key.into(), v);
            }
        }
        outs.push(evaluate(def, &r, lang, digits));
    }
    let cols = columns(def, &outs, lang);
    out.rows = xs
        .iter()
        .zip(&outs)
        .map(|(x, o)| SweepRow {
            x: *x,
            text: short(*x),
            current: current == Some(*x),
            ok: o.ok,
            reason: reason(o),
            cells: cols
                .iter()
                .map(|(c, dim, u)| {
                    let v = o.results.iter().find(|v| v.key == c.key)?;
                    if v.textual {
                        return Some(SweepCell {
                            value: v.value,
                            text: v.text.clone(),
                        });
                    }
                    let value = convert(v.value, dim_unit(*dim, &v.unit), *u);
                    Some(SweepCell {
                        value,
                        text: num::format(value, result_prec(*dim, o.digits), lang),
                    })
                })
                .collect(),
        })
        .collect();
    out.columns = cols.into_iter().map(|c| c.0).collect();
    Ok(out)
}

fn csv_field(s: &str, sep: char) -> String {
    if s.contains([sep, '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv(s: &Sweep, lang: Lang) -> String {
    let sep = if lang == Lang::De { ';' } else { ',' };
    let head = |c: &Column| {
        let sym: String = c.sym.replace('_', "");
        let mut h = c.label.clone();
        if !sym.is_empty() {
            h = format!("{h} {sym}");
        }
        if !c.unit.is_empty() {
            h = format!("{h} [{}]", c.unit);
        }
        h
    };
    let mut rows: Vec<Vec<String>> = vec![std::iter::once(&s.input)
        .chain(&s.columns)
        .map(head)
        .chain([tr(lang, "sweep.note").to_string()])
        .collect()];
    for r in &s.rows {
        let mut row = vec![num::canonical(r.x)];
        for (c, col) in r.cells.iter().zip(&s.columns) {
            row.push(match c {
                None => String::new(),
                Some(c) if col.textual => c.text.clone(),
                Some(c) => num::canonical(clean(c.value)),
            });
        }
        row.push(match (r.current, r.reason.is_empty()) {
            (true, true) => tr(lang, "sweep.current").into(),
            (true, false) => format!("{}: {}", tr(lang, "sweep.current"), r.reason),
            _ => r.reason.clone(),
        });
        rows.push(row);
    }
    let mut out = String::from("\u{feff}");
    for r in rows {
        let line: Vec<String> = r.iter().map(|f| csv_field(f, sep)).collect();
        out.push_str(&line.join(&sep.to_string()));
        out.push_str("\r\n");
    }
    out
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Variant {
    pub name: String,
    #[serde(default)]
    pub inputs: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CmpCell {
    pub text: String,
    pub value: Option<f64>,
    pub differs: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub diff: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub percent: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CmpRow {
    pub key: String,
    pub sym: String,
    pub label: String,
    pub differs: bool,
    pub cells: Vec<Option<CmpCell>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CmpVariant {
    pub name: String,
    pub ok: bool,
    pub errors: Vec<FieldError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Compared {
    pub calc: String,
    pub title: String,
    pub mode: String,
    pub mode_label: String,
    pub variants: Vec<CmpVariant>,
    pub inputs: Vec<CmpRow>,
    pub results: Vec<CmpRow>,
    pub formulas: Vec<String>,
    pub assumptions: Vec<String>,
    pub note: String,
    pub precision_note: String,
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

fn signed(n: String, value: f64) -> String {
    if value > 0.0 {
        format!("+{n}")
    } else {
        n
    }
}

type Entered<'a> = (&'a str, Option<(f64, Option<&'a str>)>);

fn input_rows(def: &CalcDef, outs: &[Outcome]) -> Vec<CmpRow> {
    let order = |key: &str| {
        let (k, i) = key.split_once('.').unwrap_or((key, "0"));
        let d = def.inputs.iter().position(|d| d.key == k);
        (d.unwrap_or(usize::MAX), i.parse::<usize>().unwrap_or(0))
    };
    let mut rows: Vec<CmpRow> = vec![];
    for g in outs.iter().flat_map(|o| &o.given) {
        if !rows.iter().any(|r| r.key == g.key) {
            rows.push(CmpRow {
                key: g.key.clone(),
                sym: g.sym.clone(),
                label: g.label.clone(),
                differs: false,
                cells: vec![],
            });
        }
    }
    rows.sort_by_key(|r| order(&r.key));
    for row in &mut rows {
        let dim = def.inputs.get(order(&row.key).0).map(|d| d.dim);
        let base: Vec<Option<Entered>> = outs
            .iter()
            .map(|o| {
                let g = o.given.iter().find(|g| g.key == row.key)?;
                let value = g.value.map(|v| match dim.and_then(|d| d.unit(&g.unit)) {
                    Some(u) => (v * u.factor, u.currency),
                    None => (v, None),
                });
                Some((g.text.as_str(), value))
            })
            .collect();
        let equal = |i: usize| match (&base[0], &base[i]) {
            (None, None) => true,
            (Some((ta, a)), Some((tb, b))) => match (a, b) {
                (Some((a, ca)), Some((b, cb))) => same(*a, *b) && ca == cb,
                _ => ta == tb,
            },
            _ => false,
        };
        row.cells = (0..base.len())
            .map(|i| {
                base[i].map(|(text, value)| CmpCell {
                    text: text.into(),
                    value: value.map(|v| v.0),
                    differs: !equal(i),
                    diff: String::new(),
                    percent: String::new(),
                })
            })
            .collect();
        row.differs = (0..base.len()).any(|i| !equal(i));
    }
    rows
}

fn result_rows(def: &CalcDef, outs: &[Outcome], lang: Lang) -> Vec<CmpRow> {
    let mut rows = vec![];
    for o in def.outputs.iter().filter(|o| o.fin) {
        let vals: Vec<_> = outs
            .iter()
            .map(|x| x.results.iter().find(|r| r.key == o.key))
            .collect();
        let Some(first) = vals.iter().flatten().next() else {
            continue;
        };
        let shown = display_unit(o.dim, &first.unit, first.value);
        let base = vals[0];
        let cells: Vec<Option<CmpCell>> = vals
            .iter()
            .zip(outs)
            .map(|(v, out)| {
                let v = (*v)?;
                let mut cell = CmpCell {
                    text: v.text.clone(),
                    value: Some(v.value),
                    differs: false,
                    diff: String::new(),
                    percent: String::new(),
                };
                if v.textual {
                    cell.differs = base.is_some_and(|b| b.text != v.text);
                    return Some(cell);
                }
                let own = dim_unit(o.dim, &v.unit);
                if v.unit == first.unit {
                    let x = convert(v.value, own, shown);
                    let prec = result_prec(o.dim, out.digits);
                    cell.text = with_unit(&num::format(x, prec, lang), shown.sym);
                }
                let Some(b) = base else {
                    return Some(cell);
                };
                cell.differs = b.unit != v.unit || !same(b.value, v.value);
                if cell.differs && b.unit == v.unit {
                    let d = convert(v.value - b.value, own, shown);
                    let unit = if o.dim == Dim::Percent {
                        tr(lang, "unit.points")
                    } else {
                        shown.sym
                    };
                    let n = num::format(d, result_prec(o.dim, out.digits), lang);
                    cell.diff = signed(with_unit(&n, unit), d);
                    let p = (v.value - b.value) / b.value.abs() * 100.0;
                    if p.is_finite() && !matches!(o.dim, Dim::Percent | Dim::Angle) {
                        cell.percent =
                            signed(with_unit(&num::format(p, Prec::Sig(3), lang), "%"), p);
                    }
                }
                Some(cell)
            })
            .collect();
        rows.push(CmpRow {
            key: o.key.into(),
            sym: o.sym.into(),
            label: tr(lang, o.name).into(),
            differs: cells.iter().flatten().any(|c| c.differs),
            cells,
        });
    }
    rows
}

pub fn compare(
    def: &CalcDef,
    mode: &str,
    variants: &[Variant],
    lang: Lang,
    digits: u32,
) -> Result<Compared, String> {
    if !(VARIANTS_MIN..=VARIANTS_MAX).contains(&variants.len()) {
        return Err(format!(
            "a comparison needs {VARIANTS_MIN} to {VARIANTS_MAX} variants"
        ));
    }
    let outs: Vec<Outcome> = variants
        .iter()
        .map(|v| {
            let req = Request {
                calc: def.id.into(),
                mode: mode.into(),
                inputs: v.inputs.clone(),
            };
            evaluate(def, &req, lang, digits)
        })
        .collect();
    let mut formulas: Vec<String> = vec![];
    let mut assumptions: Vec<String> = vec![];
    for o in &outs {
        for s in o.steps.iter().filter(|s| s.formula.contains('=')) {
            if !formulas.contains(&s.formula) {
                formulas.push(s.formula.clone());
            }
        }
        for a in &o.assumptions {
            if !assumptions.contains(a) {
                assumptions.push(a.clone());
            }
        }
    }
    Ok(Compared {
        calc: def.id.into(),
        title: outs[0].title.clone(),
        mode: outs[0].mode.clone(),
        mode_label: outs[0].mode_label.clone(),
        variants: variants
            .iter()
            .zip(&outs)
            .map(|(v, o)| CmpVariant {
                name: v.name.clone(),
                ok: o.ok,
                errors: o.errors.clone(),
            })
            .collect(),
        inputs: input_rows(def, &outs),
        results: result_rows(def, &outs, lang),
        formulas,
        assumptions,
        note: tr(lang, "cmp.note").into(),
        precision_note: outs[0].precision_note.clone(),
    })
}
