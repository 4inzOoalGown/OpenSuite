use crate::geom::{PAGE_H, PAGE_W};
use crate::render::{Align, Item, Layer};
use crate::text::cp1252;
use std::collections::BTreeMap;

struct W(Vec<u8>);

impl W {
    fn pair(&mut self, code: i32, v: &str) {
        self.0.extend_from_slice(format!("{code:>3}\n").as_bytes());
        self.0.extend_from_slice(v.as_bytes());
        self.0.push(b'\n');
    }
    fn text(&mut self, code: i32, v: &str) {
        self.0.extend_from_slice(format!("{code:>3}\n").as_bytes());
        for c in v.chars() {
            match cp1252(c) {
                Some(b) => self.0.push(b),
                None if (c as u32) < 0x20 => {}
                None => self
                    .0
                    .extend_from_slice(format!("\\U+{:04X}", c as u32).as_bytes()),
            }
        }
        self.0.push(b'\n');
    }
    fn num(&mut self, code: i32, v: f64) {
        let s = format!("{:.4}", v);
        let s = s.trim_end_matches('0');
        let s = if s.ends_with('.') {
            format!("{s}0")
        } else {
            s.to_string()
        };
        self.pair(code, if s == "-0.0" { "0.0" } else { &s });
    }
    fn int(&mut self, code: i32, v: i32) {
        self.pair(code, &format!("{v:>6}"));
    }
}

fn y(v: f64) -> f64 {
    PAGE_H - v
}

fn norm(a: f64) -> f64 {
    let r = a.rem_euclid(360.0);
    if (r - 360.0).abs() < 1e-9 {
        0.0
    } else {
        r
    }
}

pub fn write(items: &[Item], title: &str) -> Vec<u8> {
    let mut w = W(Vec::with_capacity(items.len() * 90));
    w.pair(
        999,
        &format!(
            "OpenSchema {} DXF R12 export: {}",
            env!("CARGO_PKG_VERSION"),
            title.replace(['\n', '\r'], " ")
        ),
    );
    w.pair(0, "SECTION");
    w.pair(2, "HEADER");
    w.pair(9, "$ACADVER");
    w.pair(1, "AC1009");
    w.pair(9, "$DWGCODEPAGE");
    w.pair(3, "ANSI_1252");
    w.pair(9, "$INSBASE");
    for c in [10, 20, 30] {
        w.num(c, 0.0);
    }
    w.pair(9, "$EXTMIN");
    for c in [10, 20, 30] {
        w.num(c, 0.0);
    }
    w.pair(9, "$EXTMAX");
    w.num(10, PAGE_W);
    w.num(20, PAGE_H);
    w.num(30, 0.0);
    w.pair(9, "$LIMMIN");
    w.num(10, 0.0);
    w.num(20, 0.0);
    w.pair(9, "$LIMMAX");
    w.num(10, PAGE_W);
    w.num(20, PAGE_H);
    w.pair(0, "ENDSEC");
    w.pair(0, "SECTION");
    w.pair(2, "TABLES");
    w.pair(0, "TABLE");
    w.pair(2, "LTYPE");
    w.int(70, 1);
    w.pair(0, "LTYPE");
    w.pair(2, "CONTINUOUS");
    w.int(70, 0);
    w.pair(3, "Solid line");
    w.int(72, 65);
    w.int(73, 0);
    w.num(40, 0.0);
    w.pair(0, "ENDTAB");
    w.pair(0, "TABLE");
    w.pair(2, "LAYER");
    w.int(70, Layer::ALL.len() as i32 + 1);
    let layer = |w: &mut W, name: &str, colour: i32| {
        w.pair(0, "LAYER");
        w.pair(2, name);
        w.int(70, 0);
        w.int(62, colour);
        w.pair(6, "CONTINUOUS");
    };
    layer(&mut w, "0", 7);
    for l in Layer::ALL {
        layer(&mut w, l.name(), l.colour());
    }
    w.pair(0, "ENDTAB");
    w.pair(0, "TABLE");
    w.pair(2, "STYLE");
    w.int(70, 1);
    w.pair(0, "STYLE");
    w.pair(2, "STANDARD");
    w.int(70, 0);
    w.num(40, 0.0);
    w.num(41, 1.0);
    w.num(50, 0.0);
    w.int(71, 0);
    w.num(42, 2.5);
    w.pair(3, "txt");
    w.pair(4, "");
    w.pair(0, "ENDTAB");
    w.pair(0, "ENDSEC");
    w.pair(0, "SECTION");
    w.pair(2, "BLOCKS");
    w.pair(0, "ENDSEC");
    w.pair(0, "SECTION");
    w.pair(2, "ENTITIES");
    for it in items {
        match it {
            Item::Line {
                x1,
                y1,
                x2,
                y2,
                layer,
                ..
            } => {
                w.pair(0, "LINE");
                w.pair(8, layer.name());
                w.num(10, *x1);
                w.num(20, y(*y1));
                w.num(30, 0.0);
                w.num(11, *x2);
                w.num(21, y(*y2));
                w.num(31, 0.0);
            }
            Item::Circle {
                cx, cy, r, layer, ..
            } => {
                w.pair(0, "CIRCLE");
                w.pair(8, layer.name());
                w.num(10, *cx);
                w.num(20, y(*cy));
                w.num(30, 0.0);
                w.num(40, *r);
            }
            Item::Arc {
                cx,
                cy,
                r,
                a0,
                a1,
                layer,
            } => {
                w.pair(0, "ARC");
                w.pair(8, layer.name());
                w.num(10, *cx);
                w.num(20, y(*cy));
                w.num(30, 0.0);
                w.num(40, *r);
                w.num(50, norm(-a1));
                w.num(51, norm(-a0));
            }
            Item::Text {
                x,
                y: ty,
                h,
                s,
                al,
                layer,
                rot,
            } => {
                w.pair(0, "TEXT");
                w.pair(8, layer.name());
                w.num(10, *x);
                w.num(20, y(*ty));
                w.num(30, 0.0);
                w.num(40, *h);
                w.text(1, s);
                if *rot != 0 {
                    w.num(50, norm(-*rot as f64));
                }
                w.pair(7, "STANDARD");
                let j = match al {
                    Align::L => 0,
                    Align::C => 1,
                    Align::R => 2,
                };
                if j != 0 {
                    w.int(72, j);
                    w.num(11, *x);
                    w.num(21, y(*ty));
                    w.num(31, 0.0);
                }
            }
        }
    }
    w.pair(0, "ENDSEC");
    w.pair(0, "EOF");
    w.0
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inspected {
    pub version: String,
    pub sections: Vec<String>,
    pub layers: Vec<String>,
    pub entities: BTreeMap<String, usize>,
    pub texts: Vec<String>,
    pub bounds: (f64, f64, f64, f64),
}

pub fn inspect(b: &[u8]) -> Result<Inspected, String> {
    let s: String = b.iter().map(|&c| c as char).collect();
    let lines: Vec<&str> = s.lines().collect();
    if !lines.len().is_multiple_of(2) {
        return Err("odd number of lines".into());
    }
    let pairs: Vec<(i32, &str)> = lines
        .chunks(2)
        .map(|c| {
            c[0].trim()
                .parse::<i32>()
                .map(|k| (k, c[1]))
                .map_err(|_| format!("bad group code {:?}", c[0]))
        })
        .collect::<Result<_, _>>()?;
    let mut r = Inspected {
        bounds: (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        ..Default::default()
    };
    let mut i = 0;
    let mut section = String::new();
    let mut table = String::new();
    let mut eof = false;
    while i < pairs.len() {
        let (k, v) = pairs[i];
        if k == 0 {
            match v {
                "SECTION" => {
                    let (k2, name) = pairs.get(i + 1).copied().ok_or("SECTION without name")?;
                    if k2 != 2 {
                        return Err("SECTION without name".into());
                    }
                    section = name.to_string();
                    r.sections.push(section.clone());
                    i += 2;
                    continue;
                }
                "ENDSEC" => section.clear(),
                "TABLE" => {
                    table = pairs
                        .get(i + 1)
                        .map(|p| p.1.to_string())
                        .unwrap_or_default()
                }
                "ENDTAB" => table.clear(),
                "EOF" => {
                    eof = true;
                    break;
                }
                "LAYER" if section == "TABLES" && table == "LAYER" => {
                    if let Some(&(2, n)) = pairs.get(i + 1) {
                        r.layers.push(n.to_string());
                    }
                }
                e if section == "ENTITIES" => {
                    *r.entities.entry(e.to_string()).or_default() += 1;
                    let mut j = i + 1;
                    let mut layer_ok = false;
                    while j < pairs.len() && pairs[j].0 != 0 {
                        let (c, val) = pairs[j];
                        match c {
                            8 => layer_ok = r.layers.iter().any(|l| l == val),
                            1 if e == "TEXT" => r.texts.push(val.to_string()),
                            10 | 11 => {
                                let x: f64 = val.trim().parse().map_err(|_| "bad x")?;
                                r.bounds.0 = r.bounds.0.min(x);
                                r.bounds.2 = r.bounds.2.max(x);
                            }
                            20 | 21 => {
                                let y: f64 = val.trim().parse().map_err(|_| "bad y")?;
                                r.bounds.1 = r.bounds.1.min(y);
                                r.bounds.3 = r.bounds.3.max(y);
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    if !layer_ok {
                        return Err(format!("{e} on undeclared layer"));
                    }
                    i = j;
                    continue;
                }
                _ => {}
            }
        } else if k == 1 && section == "HEADER" && i > 0 && pairs[i - 1] == (9, "$ACADVER") {
            r.version = v.to_string();
        }
        i += 1;
    }
    if !eof {
        return Err("missing EOF".into());
    }
    Ok(r)
}
