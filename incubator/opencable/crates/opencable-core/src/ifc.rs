use crate::analysis::{Analysis, RouteState};
use crate::model::{dist3, Equipment, Node, Project, Segment, SegmentKind};
use crate::{Error, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub const MAX_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum P {
    Ref(u64),
    Str(String),
    Num(f64),
    Enum(String),
    List(Vec<P>),
    Null,
    Star,
    Typed(String, Box<P>),
}

impl P {
    pub fn r(&self) -> Option<u64> {
        match self {
            P::Ref(r) => Some(*r),
            _ => None,
        }
    }
    pub fn s(&self) -> Option<&str> {
        match self {
            P::Str(s) => Some(s),
            P::Typed(_, b) => b.s(),
            _ => None,
        }
    }
    pub fn n(&self) -> Option<f64> {
        match self {
            P::Num(v) => Some(*v),
            P::Typed(_, b) => b.n(),
            _ => None,
        }
    }
    pub fn e(&self) -> Option<&str> {
        match self {
            P::Enum(s) => Some(s),
            _ => None,
        }
    }
    pub fn list(&self) -> &[P] {
        match self {
            P::List(v) => v,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entity {
    pub ty: String,
    pub args: Vec<P>,
}

impl Entity {
    pub fn arg(&self, i: usize) -> &P {
        self.args.get(i).unwrap_or(&P::Null)
    }
}

#[derive(Debug, Default)]
pub struct StepFile {
    pub schema: String,
    pub entities: HashMap<u64, Entity>,
}

struct Lex<'a> {
    b: &'a [u8],
    i: usize,
}

fn perr(msg: &str, at: usize) -> Error {
    Error::new(
        "ifc_syntax",
        format!("IFC syntax error at byte {at}: {msg}"),
    )
    .with("at", at as u64)
}

impl<'a> Lex<'a> {
    fn ws(&mut self) {
        loop {
            while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.b[self.i..].starts_with(b"/*") {
                match self.b[self.i + 2..].windows(2).position(|w| w == b"*/") {
                    Some(k) => self.i += k + 4,
                    None => self.i = self.b.len(),
                }
            } else {
                return;
            }
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.b.get(self.i).copied()
    }
    fn expect(&mut self, c: u8) -> Result<()> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(perr(&format!("expected '{}'", c as char), self.i))
        }
    }
    fn word(&mut self) -> String {
        self.ws();
        let s = self.i;
        while self.i < self.b.len()
            && (self.b[self.i].is_ascii_alphanumeric() || self.b[self.i] == b'_')
        {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.b[s..self.i]).to_ascii_uppercase()
    }
    fn string(&mut self) -> Result<String> {
        self.i += 1;
        let mut raw = Vec::new();
        loop {
            match self.b.get(self.i) {
                None => return Err(perr("unterminated string", self.i)),
                Some(b'\'') if self.b.get(self.i + 1) == Some(&b'\'') => {
                    raw.push(b'\'');
                    self.i += 2;
                }
                Some(b'\'') => {
                    self.i += 1;
                    break;
                }
                Some(&c) => {
                    raw.push(c);
                    self.i += 1;
                }
            }
        }
        Ok(decode_string(&raw))
    }
    fn param(&mut self, depth: usize) -> Result<P> {
        if depth > 64 {
            return Err(perr("nesting too deep", self.i));
        }
        match self.peek() {
            Some(b'\'') => Ok(P::Str(self.string()?)),
            Some(b'"') => {
                self.i += 1;
                let s = self.i;
                while self.i < self.b.len() && self.b[self.i] != b'"' {
                    self.i += 1;
                }
                let v = String::from_utf8_lossy(&self.b[s..self.i]).to_string();
                self.i += 1;
                Ok(P::Str(v))
            }
            Some(b'#') => {
                self.i += 1;
                let s = self.i;
                while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[s..self.i])
                    .ok()
                    .and_then(|x| x.parse().ok())
                    .map(P::Ref)
                    .ok_or_else(|| perr("bad reference", s))
            }
            Some(b'$') => {
                self.i += 1;
                Ok(P::Null)
            }
            Some(b'*') => {
                self.i += 1;
                Ok(P::Star)
            }
            Some(b'.') => {
                self.i += 1;
                let s = self.i;
                while self.i < self.b.len() && self.b[self.i] != b'.' {
                    self.i += 1;
                }
                let v = String::from_utf8_lossy(&self.b[s..self.i]).to_ascii_uppercase();
                self.i += 1;
                Ok(P::Enum(v))
            }
            Some(b'(') => {
                self.i += 1;
                let mut v = Vec::new();
                if self.peek() == Some(b')') {
                    self.i += 1;
                    return Ok(P::List(v));
                }
                loop {
                    v.push(self.param(depth + 1)?);
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b')') => {
                            self.i += 1;
                            return Ok(P::List(v));
                        }
                        _ => return Err(perr("expected ',' or ')'", self.i)),
                    }
                }
            }
            Some(c) if c.is_ascii_digit() || c == b'-' || c == b'+' => {
                let s = self.i;
                self.i += 1;
                while self.i < self.b.len()
                    && matches!(
                        self.b[self.i],
                        b'0'..=b'9' | b'.' | b'E' | b'e' | b'-' | b'+'
                    )
                {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[s..self.i])
                    .ok()
                    .and_then(|x| x.parse::<f64>().ok())
                    .map(P::Num)
                    .ok_or_else(|| perr("bad number", s))
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let w = self.word();
                self.expect(b'(')?;
                let inner = if self.peek() == Some(b')') {
                    P::Null
                } else {
                    self.param(depth + 1)?
                };
                self.expect(b')')?;
                Ok(P::Typed(w, Box::new(inner)))
            }
            _ => Err(perr("unexpected character", self.i)),
        }
    }
}

fn decode_string(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw).to_string();
    if !s.contains('\\') {
        return s;
    }
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        let t = &rest[i..];
        if let Some(body) = t.strip_prefix("\\X2\\") {
            let end = body.find("\\X0\\").unwrap_or(body.len());
            let hex = &body[..end];
            let units: Vec<u16> = (0..hex.len() / 4)
                .filter_map(|k| u16::from_str_radix(&hex[k * 4..k * 4 + 4], 16).ok())
                .collect();
            out.push_str(&String::from_utf16_lossy(&units));
            rest = &body[(end + 4).min(body.len())..];
        } else if let Some(body) = t.strip_prefix("\\X\\") {
            if let Some(v) = body.get(..2).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v as char);
                rest = &body[2..];
            } else {
                out.push('\\');
                rest = &t[1..];
            }
        } else if let Some(body) = t.strip_prefix("\\S\\") {
            let mut ch = body.chars();
            if let Some(c) = ch.next() {
                out.push(char::from_u32(c as u32 + 128).unwrap_or(c));
            }
            rest = ch.as_str();
        } else if let Some(body) = t.strip_prefix("\\\\") {
            out.push('\\');
            rest = body;
        } else if t.starts_with("\\P") && t.len() >= 4 && t.as_bytes()[3] == b'\\' {
            rest = &t[4..];
        } else {
            out.push('\\');
            rest = &t[1..];
        }
    }
    out.push_str(rest);
    out
}

pub fn parse(text: &str) -> Result<StepFile> {
    let b = text.as_bytes();
    if !text.trim_start().starts_with("ISO-10303-21") {
        return Err(Error::new("not_ifc", "not an IFC (STEP) file"));
    }
    let mut f = StepFile::default();
    if let Some(i) = text.find("FILE_SCHEMA") {
        let tail = &text[i..];
        if let Some(q) = tail.find('\'') {
            if let Some(e) = tail[q + 1..].find('\'') {
                f.schema = tail[q + 1..q + 1 + e].to_ascii_uppercase();
            }
        }
    }
    let data = text
        .find("DATA;")
        .ok_or_else(|| Error::new("not_ifc", "the file has no DATA section"))?;
    let mut lx = Lex { b, i: data + 5 };
    loop {
        match lx.peek() {
            None => break,
            Some(b'#') => {}
            Some(_) => {
                let w = lx.word();
                if w == "ENDSEC" {
                    break;
                }
                return Err(perr("expected an entity", lx.i));
            }
        }
        lx.i += 1;
        let s = lx.i;
        while lx.i < b.len() && b[lx.i].is_ascii_digit() {
            lx.i += 1;
        }
        let id: u64 = text[s..lx.i]
            .parse()
            .map_err(|_| perr("bad entity id", s))?;
        lx.expect(b'=')?;
        if lx.peek() == Some(b'(') {
            let mut depth = 0i32;
            while lx.i < b.len() {
                match b[lx.i] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    b'\'' => {
                        lx.string()?;
                        continue;
                    }
                    _ => {}
                }
                lx.i += 1;
                if depth == 0 {
                    break;
                }
            }
            lx.expect(b';')?;
            f.entities.insert(
                id,
                Entity {
                    ty: "COMPLEX".into(),
                    args: Vec::new(),
                },
            );
            continue;
        }
        let ty = lx.word();
        if ty.is_empty() {
            return Err(perr("expected an entity name", lx.i));
        }
        let args = match lx.param(0)? {
            P::List(v) => v,
            _ => return Err(perr("expected arguments", lx.i)),
        };
        lx.expect(b';')?;
        f.entities.insert(id, Entity { ty, args });
    }
    Ok(f)
}

type V3 = (f64, f64, f64);

#[derive(Debug, Clone, Copy)]
struct Tf {
    r: [[f64; 3]; 3],
    t: [f64; 3],
}

impl Tf {
    fn id() -> Tf {
        Tf {
            r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            t: [0.0; 3],
        }
    }
    fn apply(&self, p: V3) -> V3 {
        let v = [p.0, p.1, p.2];
        let mut o = self.t;
        for (i, oi) in o.iter_mut().enumerate() {
            for (j, vj) in v.iter().enumerate() {
                *oi += self.r[i][j] * vj;
            }
        }
        (o[0], o[1], o[2])
    }
    fn rot(&self, p: V3) -> V3 {
        let v = [p.0, p.1, p.2];
        let mut o = [0.0; 3];
        for (i, oi) in o.iter_mut().enumerate() {
            for (j, vj) in v.iter().enumerate() {
                *oi += self.r[i][j] * vj;
            }
        }
        (o[0], o[1], o[2])
    }
    fn then(&self, local: &Tf) -> Tf {
        let mut r = [[0.0; 3]; 3];
        for (i, ri) in r.iter_mut().enumerate() {
            for (j, rij) in ri.iter_mut().enumerate() {
                for k in 0..3 {
                    *rij += self.r[i][k] * local.r[k][j];
                }
            }
        }
        let t = self.apply((local.t[0], local.t[1], local.t[2]));
        Tf {
            r,
            t: [t.0, t.1, t.2],
        }
    }
}

fn norm(v: V3) -> Option<V3> {
    let l = (v.0 * v.0 + v.1 * v.1 + v.2 * v.2).sqrt();
    if l < 1e-12 {
        None
    } else {
        Some((v.0 / l, v.1 / l, v.2 / l))
    }
}

fn cross(a: V3, b: V3) -> V3 {
    (
        a.1 * b.2 - a.2 * b.1,
        a.2 * b.0 - a.0 * b.2,
        a.0 * b.1 - a.1 * b.0,
    )
}

struct Model<'a> {
    f: &'a StepFile,
    place: HashMap<u64, Tf>,
}

impl<'a> Model<'a> {
    fn get(&self, p: &P) -> Option<&'a Entity> {
        p.r().and_then(|r| self.f.entities.get(&r))
    }
    fn point(&self, p: &P) -> Option<V3> {
        let e = self.get(p)?;
        if e.ty != "IFCCARTESIANPOINT" {
            return None;
        }
        let c = e.arg(0).list();
        Some((
            c.first()?.n()?,
            c.get(1).and_then(|x| x.n()).unwrap_or(0.0),
            c.get(2).and_then(|x| x.n()).unwrap_or(0.0),
        ))
    }
    fn dir(&self, p: &P) -> Option<V3> {
        let e = self.get(p)?;
        if e.ty != "IFCDIRECTION" {
            return None;
        }
        let c = e.arg(0).list();
        norm((
            c.first()?.n()?,
            c.get(1).and_then(|x| x.n()).unwrap_or(0.0),
            c.get(2).and_then(|x| x.n()).unwrap_or(0.0),
        ))
    }
    fn axis2(&self, p: &P) -> Tf {
        let Some(e) = self.get(p) else {
            return Tf::id();
        };
        let loc = self.point(e.arg(0)).unwrap_or((0.0, 0.0, 0.0));
        let (z, xr) = match e.ty.as_str() {
            "IFCAXIS2PLACEMENT3D" => (
                self.dir(e.arg(1)).unwrap_or((0.0, 0.0, 1.0)),
                self.dir(e.arg(2)).unwrap_or((1.0, 0.0, 0.0)),
            ),
            "IFCAXIS2PLACEMENT2D" => (
                (0.0, 0.0, 1.0),
                self.dir(e.arg(1)).unwrap_or((1.0, 0.0, 0.0)),
            ),
            _ => return Tf::id(),
        };
        let d = xr.0 * z.0 + xr.1 * z.1 + xr.2 * z.2;
        let x =
            norm((xr.0 - d * z.0, xr.1 - d * z.1, xr.2 - d * z.2)).unwrap_or(if z.0.abs() < 0.9 {
                norm(cross((0.0, 1.0, 0.0), z)).unwrap_or((1.0, 0.0, 0.0))
            } else {
                (0.0, 1.0, 0.0)
            });
        let y = cross(z, x);
        Tf {
            r: [[x.0, y.0, z.0], [x.1, y.1, z.1], [x.2, y.2, z.2]],
            t: [loc.0, loc.1, loc.2],
        }
    }
    fn placement(&mut self, id: u64, depth: usize) -> Tf {
        if let Some(t) = self.place.get(&id) {
            return *t;
        }
        let Some(e) = self.f.entities.get(&id) else {
            return Tf::id();
        };
        if e.ty != "IFCLOCALPLACEMENT" || depth > 64 {
            return Tf::id();
        }
        let parent = match e.arg(0).r() {
            Some(pid) if pid != id => self.placement(pid, depth + 1),
            _ => Tf::id(),
        };
        let local = self.axis2(e.arg(1));
        let t = parent.then(&local);
        self.place.insert(id, t);
        t
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpSegment {
    pub guid: String,
    pub name: String,
    pub kind: SegmentKind,
    pub a: V3,
    pub b: V3,
    pub width_mm: f64,
    pub height_mm: f64,
    pub geometry: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpPoint {
    pub guid: String,
    pub name: String,
    pub p: V3,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpEquip {
    pub guid: String,
    pub tag: String,
    pub name: String,
    pub location: String,
    pub ifc_type: String,
    pub p: V3,
}

#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub entity: u64,
    pub ifc_type: String,
    pub reason: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct IfcData {
    pub schema: String,
    pub unit_m: f64,
    pub unit_assumed: bool,
    pub entities: usize,
    pub segments: Vec<ImpSegment>,
    pub fittings: Vec<ImpPoint>,
    pub equipment: Vec<ImpEquip>,
    pub cable_segments: usize,
    pub skipped: Vec<Skipped>,
}

const EQUIPMENT: &[&str] = &[
    "IFCDISTRIBUTIONELEMENT",
    "IFCDISTRIBUTIONCONTROLELEMENT",
    "IFCDISTRIBUTIONFLOWELEMENT",
    "IFCELECTRICDISTRIBUTIONBOARD",
    "IFCELECTRICAPPLIANCE",
    "IFCELECTRICMOTOR",
    "IFCELECTRICGENERATOR",
    "IFCTRANSFORMER",
    "IFCSWITCHINGDEVICE",
    "IFCPROTECTIVEDEVICE",
    "IFCOUTLET",
    "IFCLIGHTFIXTURE",
    "IFCLAMP",
    "IFCSENSOR",
    "IFCACTUATOR",
    "IFCALARM",
    "IFCCONTROLLER",
    "IFCCOMMUNICATIONSAPPLIANCE",
    "IFCAUDIOVISUALAPPLIANCE",
    "IFCFLOWTERMINAL",
    "IFCFLOWCONTROLLER",
    "IFCENERGYCONVERSIONDEVICE",
    "IFCJUNCTIONBOX",
    "IFCUNITARYCONTROLELEMENT",
    "IFCUNITARYEQUIPMENT",
    "IFCFAN",
    "IFCPUMP",
    "IFCELECTRICFLOWSTORAGEDEVICE",
];

fn length_unit(f: &StepFile) -> Option<f64> {
    let m = Model {
        f,
        place: HashMap::new(),
    };
    let ua = f.entities.values().find(|e| e.ty == "IFCUNITASSIGNMENT")?;
    for u in ua.arg(0).list() {
        let Some(e) = m.get(u) else { continue };
        match e.ty.as_str() {
            "IFCSIUNIT" if e.arg(1).e() == Some("LENGTHUNIT") => {
                let pre = match e.arg(2).e() {
                    Some("MILLI") => 1e-3,
                    Some("CENTI") => 1e-2,
                    Some("DECI") => 1e-1,
                    Some("KILO") => 1e3,
                    _ => 1.0,
                };
                return Some(pre);
            }
            "IFCCONVERSIONBASEDUNIT" if e.arg(1).e() == Some("LENGTHUNIT") => {
                let mw = m.get(e.arg(3))?;
                let v = mw.arg(0).n()?;
                let base = m.get(mw.arg(1))?;
                let pre = match base.arg(2).e() {
                    Some("MILLI") => 1e-3,
                    Some("CENTI") => 1e-2,
                    _ => 1.0,
                };
                return Some(v * pre);
            }
            _ => {}
        }
    }
    None
}

fn kind_of(e: Option<&str>) -> Option<SegmentKind> {
    match e? {
        "CABLELADDERSEGMENT" => Some(SegmentKind::Ladder),
        "CABLETRAYSEGMENT" => Some(SegmentKind::Tray),
        "CABLETRUNKINGSEGMENT" => Some(SegmentKind::Trunking),
        "CONDUITSEGMENT" => Some(SegmentKind::Conduit),
        _ => None,
    }
}

pub fn read(text: &str) -> Result<IfcData> {
    let f = parse(text)?;
    let unit = length_unit(&f);
    let scale = unit.unwrap_or(1.0);
    let mut m = Model {
        f: &f,
        place: HashMap::new(),
    };
    let mut props: HashMap<u64, HashMap<String, f64>> = HashMap::new();
    let mut types: HashMap<u64, u64> = HashMap::new();
    let mut container: HashMap<u64, String> = HashMap::new();
    let mut ids: Vec<&u64> = f.entities.keys().collect();
    ids.sort();
    for id in &ids {
        let e = &f.entities[id];
        match e.ty.as_str() {
            "IFCRELDEFINESBYPROPERTIES" => {
                let Some(ps) = m.get(e.arg(5)) else { continue };
                if ps.ty != "IFCPROPERTYSET" {
                    continue;
                }
                let mut vals = HashMap::new();
                for pr in ps.arg(4).list() {
                    if let Some(pe) = m.get(pr) {
                        if pe.ty == "IFCPROPERTYSINGLEVALUE" {
                            if let (Some(n), Some(v)) = (pe.arg(0).s(), pe.arg(2).n()) {
                                vals.insert(n.to_ascii_lowercase(), v);
                            }
                        }
                    }
                }
                for o in e.arg(4).list() {
                    if let Some(r) = o.r() {
                        props.entry(r).or_default().extend(vals.clone());
                    }
                }
            }
            "IFCRELDEFINESBYTYPE" => {
                if let Some(t) = e.arg(5).r() {
                    for o in e.arg(4).list() {
                        if let Some(r) = o.r() {
                            types.insert(r, t);
                        }
                    }
                }
            }
            "IFCRELCONTAINEDINSPATIALSTRUCTURE" => {
                let name = m
                    .get(e.arg(5))
                    .and_then(|s| s.arg(7).s().filter(|x| !x.is_empty()).or(s.arg(2).s()))
                    .unwrap_or("")
                    .to_string();
                for o in e.arg(4).list() {
                    if let Some(r) = o.r() {
                        container.insert(r, name.clone());
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = IfcData {
        schema: f.schema.clone(),
        unit_m: scale,
        unit_assumed: unit.is_none(),
        entities: f.entities.len(),
        segments: Vec::new(),
        fittings: Vec::new(),
        equipment: Vec::new(),
        cable_segments: 0,
        skipped: Vec::new(),
    };
    let sc = |p: V3| (p.0 * scale, p.1 * scale, p.2 * scale);
    for id in &ids {
        let e = &f.entities[id];
        let guid = e.arg(0).s().unwrap_or("").to_string();
        let name = e.arg(2).s().unwrap_or("").to_string();
        let place = match e.arg(5).r() {
            Some(pid) => m.placement(pid, 0),
            None => Tf::id(),
        };
        match e.ty.as_str() {
            "IFCCABLECARRIERSEGMENT" => {
                let pr = props.get(id).cloned().unwrap_or_default();
                let tk = types
                    .get(id)
                    .and_then(|t| f.entities.get(t))
                    .and_then(|t| kind_of(t.arg(9).e()));
                let kind = kind_of(e.arg(8).e()).or(tk).unwrap_or(SegmentKind::Tray);
                let mut found: Option<(V3, V3, f64, f64, &'static str)> = None;
                let reps = m
                    .get(e.arg(6))
                    .map(|d| d.arg(2).list().to_vec())
                    .unwrap_or_default();
                for rep in &reps {
                    let Some(r) = m.get(rep) else { continue };
                    let ident = r.arg(1).s().unwrap_or("").to_ascii_lowercase();
                    for item in r.arg(3).list() {
                        let Some(it) = m.get(item) else { continue };
                        if ident == "axis" && it.ty == "IFCPOLYLINE" {
                            let pts: Vec<V3> =
                                it.arg(0).list().iter().filter_map(|p| m.point(p)).collect();
                            if pts.len() >= 2 {
                                found = Some((
                                    place.apply(pts[0]),
                                    place.apply(pts[pts.len() - 1]),
                                    0.0,
                                    0.0,
                                    "axis",
                                ));
                            }
                        } else if it.ty == "IFCEXTRUDEDAREASOLID" && found.is_none() {
                            let pos = m.axis2(it.arg(1));
                            let Some(d) = m.dir(it.arg(2)) else { continue };
                            let Some(depth) = it.arg(3).n() else { continue };
                            let (mut w, mut h) = (0.0, 0.0);
                            let mut off = (0.0, 0.0, 0.0);
                            if let Some(pf) = m.get(it.arg(0)) {
                                if pf.ty.starts_with("IFCRECTANGLE") {
                                    w = pf.arg(3).n().unwrap_or(0.0);
                                    h = pf.arg(4).n().unwrap_or(0.0);
                                } else if pf.ty == "IFCCIRCLEPROFILEDEF"
                                    || pf.ty == "IFCCIRCLEHOLLOWPROFILEDEF"
                                {
                                    w = 2.0 * pf.arg(3).n().unwrap_or(0.0);
                                }
                                if let Some(pp) = m.get(pf.arg(2)) {
                                    off = m.point(pp.arg(0)).unwrap_or(off);
                                }
                            }
                            let start = pos.apply(off);
                            let dv = pos.rot(d);
                            let end = (
                                start.0 + dv.0 * depth,
                                start.1 + dv.1 * depth,
                                start.2 + dv.2 * depth,
                            );
                            found = Some((place.apply(start), place.apply(end), w, h, "body"));
                        }
                    }
                }
                let Some((a, b, w, h, geometry)) = found else {
                    out.skipped.push(Skipped {
                        entity: **id,
                        ifc_type: e.ty.clone(),
                        reason: "unsupported_geometry",
                    });
                    continue;
                };
                let pick = |keys: &[&str], fallback: f64| {
                    keys.iter()
                        .find_map(|k| pr.get(*k).copied())
                        .unwrap_or(fallback)
                };
                let width = pick(
                    &["nominalwidth", "width", "nominaldiameter", "outerdiameter"],
                    w,
                ) * scale
                    * 1000.0;
                let height = pick(&["nominalheight", "height", "depth"], h) * scale * 1000.0;
                let (a, b) = (sc(a), sc(b));
                if dist3(a, b) < 1e-6 {
                    out.skipped.push(Skipped {
                        entity: **id,
                        ifc_type: e.ty.clone(),
                        reason: "zero_length",
                    });
                    continue;
                }
                out.segments.push(ImpSegment {
                    guid,
                    name,
                    kind,
                    a,
                    b,
                    width_mm: crate::round(width, 1),
                    height_mm: crate::round(height, 1),
                    geometry,
                });
            }
            "IFCCABLECARRIERFITTING" => out.fittings.push(ImpPoint {
                guid,
                name,
                p: sc(place.apply((0.0, 0.0, 0.0))),
            }),
            "IFCCABLESEGMENT" => out.cable_segments += 1,
            t if EQUIPMENT.contains(&t) => {
                if e.arg(5).r().is_none() {
                    out.skipped.push(Skipped {
                        entity: **id,
                        ifc_type: e.ty.clone(),
                        reason: "no_placement",
                    });
                    continue;
                }
                let tag = e
                    .arg(7)
                    .s()
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string());
                out.equipment.push(ImpEquip {
                    tag: tag.unwrap_or_else(|| {
                        if name.is_empty() {
                            guid.chars().take(8).collect()
                        } else {
                            name.clone()
                        }
                    }),
                    guid,
                    name,
                    location: container.get(id).cloned().unwrap_or_default(),
                    ifc_type: e.ty.clone(),
                    p: sc(place.apply((0.0, 0.0, 0.0))),
                });
            }
            _ => {}
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Applied {
    pub nodes_added: usize,
    pub segments_added: usize,
    pub segments_replaced: usize,
    pub segments_split: usize,
    pub equipment_added: usize,
    pub equipment_updated: usize,
    pub skipped: usize,
}

fn seg_point_dist(p: V3, a: V3, b: V3) -> (f64, f64) {
    let ab = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
    let l2 = ab.0 * ab.0 + ab.1 * ab.1 + ab.2 * ab.2;
    if l2 < 1e-18 {
        return (dist3(p, a), 0.0);
    }
    let t = (((p.0 - a.0) * ab.0 + (p.1 - a.1) * ab.1 + (p.2 - a.2) * ab.2) / l2).clamp(0.0, 1.0);
    (
        dist3(p, (a.0 + ab.0 * t, a.1 + ab.1 * t, a.2 + ab.2 * t)),
        t,
    )
}

pub fn apply(p: &mut Project, d: &IfcData, tol: f64) -> Applied {
    let tol = tol.max(1e-4);
    let mut res = Applied {
        skipped: d.skipped.len(),
        ..Applied::default()
    };
    for ie in &d.equipment {
        if let Some(e) = p
            .equipment
            .iter_mut()
            .find(|e| e.ifc_guid.as_deref() == Some(ie.guid.as_str()) && !ie.guid.is_empty())
        {
            e.x = ie.p.0;
            e.y = ie.p.1;
            e.z = ie.p.2;
            e.name = ie.name.clone();
            if !ie.location.is_empty() {
                e.location = ie.location.clone();
            }
            res.equipment_updated += 1;
            continue;
        }
        let mut tag = ie
            .tag
            .chars()
            .filter(|c| !c.is_control())
            .take(60)
            .collect::<String>();
        let base = tag.clone();
        let mut k = 2;
        while p.equipment.iter().any(|e| e.tag.eq_ignore_ascii_case(&tag)) {
            tag = format!("{base}-{k}");
            k += 1;
        }
        let id = p.new_id("E");
        p.equipment.push(Equipment {
            id,
            tag,
            name: ie.name.chars().take(120).collect(),
            location: ie.location.chars().take(120).collect(),
            x: ie.p.0,
            y: ie.p.1,
            z: ie.p.2,
            node: None,
            ifc_guid: if ie.guid.is_empty() {
                None
            } else {
                Some(ie.guid.clone())
            },
        });
        res.equipment_added += 1;
    }
    let guids: HashSet<&str> = d
        .segments
        .iter()
        .map(|s| s.guid.as_str())
        .filter(|g| !g.is_empty())
        .collect();
    let before = p.segments.len();
    p.segments.retain(|s| {
        !s.ifc_guid
            .as_deref()
            .map(|g| guids.contains(g))
            .unwrap_or(false)
    });
    res.segments_replaced = before - p.segments.len();
    let cell = tol.max(0.01);
    let key = |q: V3| {
        (
            (q.0 / cell).floor() as i64,
            (q.1 / cell).floor() as i64,
            (q.2 / cell).floor() as i64,
        )
    };
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, n) in p.nodes.iter().enumerate() {
        grid.entry(key(n.p())).or_default().push(i);
    }
    let node_at = |p: &mut Project,
                   q: V3,
                   name: &str,
                   grid: &mut HashMap<(i64, i64, i64), Vec<usize>>,
                   res: &mut Applied|
     -> String {
        let (kx, ky, kz) = key(q);
        let mut best: Option<(usize, f64)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(v) = grid.get(&(kx + dx, ky + dy, kz + dz)) {
                        for &i in v {
                            let dd = dist3(p.nodes[i].p(), q);
                            if dd <= tol && best.map(|b| dd < b.1).unwrap_or(true) {
                                best = Some((i, dd));
                            }
                        }
                    }
                }
            }
        }
        if let Some((i, _)) = best {
            if p.nodes[i].name.is_empty() && !name.is_empty() {
                p.nodes[i].name = name.chars().take(80).collect();
            }
            return p.nodes[i].id.clone();
        }
        let id = p.new_id("N");
        p.nodes.push(Node {
            id: id.clone(),
            name: name.chars().take(80).collect(),
            x: q.0,
            y: q.1,
            z: q.2,
            source: Some("ifc".into()),
        });
        let i = p.nodes.len() - 1;
        grid.entry(key(q)).or_default().push(i);
        res.nodes_added += 1;
        id
    };
    for fi in &d.fittings {
        node_at(p, fi.p, &fi.name, &mut grid, &mut res);
    }
    let mut added = Vec::new();
    for s in &d.segments {
        let a = node_at(p, s.a, "", &mut grid, &mut res);
        let b = node_at(p, s.b, "", &mut grid, &mut res);
        if a == b {
            res.skipped += 1;
            continue;
        }
        let id = p.new_id("S");
        let round = s.kind == SegmentKind::Conduit;
        p.segments.push(Segment {
            id: id.clone(),
            name: s.name.chars().take(80).collect(),
            from: a,
            to: b,
            kind: s.kind,
            width_mm: if s.width_mm > 0.0 {
                s.width_mm
            } else if round {
                25.0
            } else {
                100.0
            },
            height_mm: if round {
                0.0
            } else if s.height_mm > 0.0 {
                s.height_mm
            } else {
                60.0
            },
            max_fill_percent: None,
            allowed: Vec::new(),
            compartments: Vec::new(),
            ifc_guid: if s.guid.is_empty() {
                None
            } else {
                Some(s.guid.clone())
            },
        });
        added.push(id);
        res.segments_added += 1;
    }
    let touched: HashSet<String> = p
        .segments
        .iter()
        .filter(|s| added.contains(&s.id))
        .flat_map(|s| [s.from.clone(), s.to.clone()])
        .collect();
    let mut guard = 0;
    loop {
        guard += 1;
        if guard > 10_000 {
            break;
        }
        let pos: HashMap<String, V3> = p.nodes.iter().map(|n| (n.id.clone(), n.p())).collect();
        let mut split: Option<(usize, String)> = None;
        'find: for (si, s) in p.segments.iter().enumerate() {
            let (Some(&a), Some(&b)) = (pos.get(&s.from), pos.get(&s.to)) else {
                continue;
            };
            for n in &touched {
                if *n == s.from || *n == s.to {
                    continue;
                }
                let q = pos[n];
                let (d, t) = seg_point_dist(q, a, b);
                if d <= tol && t > 0.0 && t < 1.0 && dist3(q, a) > tol && dist3(q, b) > tol {
                    split = Some((si, n.clone()));
                    break 'find;
                }
            }
        }
        let Some((si, n)) = split else { break };
        let mut second = p.segments[si].clone();
        second.id = p.new_id("S");
        second.from = n.clone();
        second.ifc_guid = None;
        p.segments[si].to = n;
        p.segments.push(second);
        res.segments_split += 1;
    }
    let used: HashSet<String> = p
        .segments
        .iter()
        .flat_map(|s| [s.from.clone(), s.to.clone()])
        .chain(p.equipment.iter().filter_map(|e| e.node.clone()))
        .chain(p.cables.iter().flat_map(|c| c.waypoints.clone()))
        .collect();
    p.nodes
        .retain(|n| n.source.as_deref() != Some("ifc") || used.contains(&n.id));
    res
}

const B64: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

fn fnv(seed: u64, s: &str) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ seed;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn guid(key: &str) -> String {
    let v = ((fnv(0x9e3779b97f4a7c15, key) as u128) << 64) | fnv(0x632be59bd9b4e019, key) as u128;
    let mut out = String::with_capacity(22);
    out.push(B64[((v >> 126) & 3) as usize] as char);
    for i in 1..22 {
        out.push(B64[((v >> (126 - 6 * i)) & 63) as usize] as char);
    }
    out
}

pub fn step_str(s: &str) -> String {
    let mut o = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => o.push_str("''"),
            '\\' => o.push_str("\\\\"),
            c if (' '..='~').contains(&c) => o.push(c),
            c if c.is_control() => {}
            c => {
                let mut buf = [0u16; 2];
                o.push_str("\\X2\\");
                for u in c.encode_utf16(&mut buf) {
                    o.push_str(&format!("{u:04X}"));
                }
                o.push_str("\\X0\\");
            }
        }
    }
    o.push('\'');
    o
}

pub fn real(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0');
    if s == "-0." {
        "0.".into()
    } else {
        s.to_string()
    }
}

pub fn export(p: &Project, a: &Analysis, file_name: &str, timestamp: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut n = 0u64;
    let mut add = |lines: &mut Vec<String>, s: String| -> u64 {
        n += 1;
        lines.push(format!("#{n}={s};"));
        n
    };
    let pk = format!("{}|", p.name);
    let g = |k: &str| step_str(&guid(&format!("{pk}{k}")));
    let person = add(&mut lines, "IFCPERSON($,$,'',$,$,$,$,$)".into());
    let org = add(&mut lines, "IFCORGANIZATION($,'OpenCable',$,$,$)".into());
    let po = add(
        &mut lines,
        format!("IFCPERSONANDORGANIZATION(#{person},#{org},$)"),
    );
    let app = add(
        &mut lines,
        format!(
            "IFCAPPLICATION(#{org},'{}','OpenCable','OpenCable')",
            env!("CARGO_PKG_VERSION")
        ),
    );
    let oh = add(
        &mut lines,
        format!("IFCOWNERHISTORY(#{po},#{app},$,.ADDED.,$,$,$,0)"),
    );
    let origin = add(&mut lines, "IFCCARTESIANPOINT((0.,0.,0.))".into());
    let zdir = add(&mut lines, "IFCDIRECTION((0.,0.,1.))".into());
    let xdir = add(&mut lines, "IFCDIRECTION((1.,0.,0.))".into());
    let ax = add(
        &mut lines,
        format!("IFCAXIS2PLACEMENT3D(#{origin},#{zdir},#{xdir})"),
    );
    let ctx = add(
        &mut lines,
        format!("IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#{ax},$)"),
    );
    let sub = add(
        &mut lines,
        format!(
            "IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Axis','Model',*,*,*,*,#{ctx},$,.GRAPH_VIEW.,$)"
        ),
    );
    let unit = add(&mut lines, "IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)".into());
    let units = add(&mut lines, format!("IFCUNITASSIGNMENT((#{unit}))"));
    let proj = add(
        &mut lines,
        format!(
            "IFCPROJECT({},#{oh},{},$,$,$,$,(#{ctx}),#{units})",
            g("project"),
            step_str(&p.name)
        ),
    );
    let sp = add(&mut lines, format!("IFCLOCALPLACEMENT($,#{ax})"));
    let site = add(
        &mut lines,
        format!(
            "IFCSITE({},#{oh},'Site',$,$,#{sp},$,$,.ELEMENT.,$,$,$,$,$)",
            g("site")
        ),
    );
    let bp = add(&mut lines, format!("IFCLOCALPLACEMENT(#{sp},#{ax})"));
    let bld = add(
        &mut lines,
        format!(
            "IFCBUILDING({},#{oh},'Building',$,$,#{bp},$,$,.ELEMENT.,$,$,$)",
            g("building")
        ),
    );
    let stp = add(&mut lines, format!("IFCLOCALPLACEMENT(#{bp},#{ax})"));
    let storey = add(
        &mut lines,
        format!(
            "IFCBUILDINGSTOREY({},#{oh},'OpenCable',$,$,#{stp},$,$,.ELEMENT.,0.)",
            g("storey")
        ),
    );
    add(
        &mut lines,
        format!(
            "IFCRELAGGREGATES({},#{oh},$,$,#{proj},(#{site}))",
            g("agg1")
        ),
    );
    add(
        &mut lines,
        format!("IFCRELAGGREGATES({},#{oh},$,$,#{site},(#{bld}))", g("agg2")),
    );
    add(
        &mut lines,
        format!(
            "IFCRELAGGREGATES({},#{oh},$,$,#{bld},(#{storey}))",
            g("agg3")
        ),
    );
    let mut contained = Vec::new();
    let polyline = |lines: &mut Vec<String>,
                    add: &mut dyn FnMut(&mut Vec<String>, String) -> u64,
                    pts: &[V3]|
     -> u64 {
        let ids: Vec<String> = pts
            .iter()
            .map(|q| {
                format!(
                    "#{}",
                    add(
                        lines,
                        format!(
                            "IFCCARTESIANPOINT(({},{},{}))",
                            real(q.0),
                            real(q.1),
                            real(q.2)
                        )
                    )
                )
            })
            .collect();
        let pl = add(lines, format!("IFCPOLYLINE(({}))", ids.join(",")));
        let rep = add(
            lines,
            format!("IFCSHAPEREPRESENTATION(#{sub},'Axis','Curve3D',(#{pl}))"),
        );
        let shape = add(lines, format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
        let lp = add(lines, format!("IFCLOCALPLACEMENT(#{stp},#{ax})"));
        (shape << 32) | lp
    };
    let mut psets: Vec<(u64, String, Vec<String>)> = Vec::new();
    for s in &p.segments {
        let (Some(na), Some(nb)) = (p.node(&s.from), p.node(&s.to)) else {
            continue;
        };
        let packed = polyline(&mut lines, &mut add, &[na.p(), nb.p()]);
        let (shape, lp) = (packed >> 32, packed & 0xffff_ffff);
        let pt = match s.kind {
            SegmentKind::Ladder => "CABLELADDERSEGMENT",
            SegmentKind::Trunking => "CABLETRUNKINGSEGMENT",
            SegmentKind::Conduit => "CONDUITSEGMENT",
            _ => "CABLETRAYSEGMENT",
        };
        let gid = s
            .ifc_guid
            .clone()
            .map(|x| step_str(&x))
            .unwrap_or_else(|| g(&format!("seg:{}", s.id)));
        let el = add(
            &mut lines,
            format!(
                "IFCCABLECARRIERSEGMENT({gid},#{oh},{},$,$,#{lp},#{shape},{},.{pt}.)",
                step_str(if s.name.is_empty() { &s.id } else { &s.name }),
                step_str(&s.id)
            ),
        );
        contained.push(el);
        let mut pr = vec![format!(
            "IFCPROPERTYSINGLEVALUE('NominalWidth',$,IFCPOSITIVELENGTHMEASURE({}),$)",
            real(s.width_mm / 1000.0)
        )];
        if s.kind != SegmentKind::Conduit {
            pr.push(format!(
                "IFCPROPERTYSINGLEVALUE('NominalHeight',$,IFCPOSITIVELENGTHMEASURE({}),$)",
                real(s.height_mm / 1000.0)
            ));
        }
        psets.push((el, "Pset_CableCarrierSegmentTypeCommon".into(), pr));
    }
    let names: HashMap<&str, &Node> = p.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    for (c, r) in p.cables.iter().zip(a.routes.iter()) {
        if !matches!(r.state, RouteState::Routed | RouteState::Locked) {
            continue;
        }
        let (Some(ef), Some(et)) = (p.equip(&c.from), p.equip(&c.to)) else {
            continue;
        };
        let mut pts = vec![ef.p()];
        pts.extend(
            r.nodes
                .iter()
                .filter_map(|n| names.get(n.as_str()).map(|n| n.p())),
        );
        pts.push(et.p());
        pts.dedup_by(|x, y| dist3(*x, *y) < 1e-9);
        if pts.len() < 2 {
            continue;
        }
        let packed = polyline(&mut lines, &mut add, &pts);
        let (shape, lp) = (packed >> 32, packed & 0xffff_ffff);
        let ty = p.cable_type(&c.type_id);
        let el = add(
            &mut lines,
            format!(
                "IFCCABLESEGMENT({},#{oh},{},{},$,#{lp},#{shape},{},.CABLESEGMENT.)",
                g(&format!("cable:{}", c.id)),
                step_str(&c.tag),
                step_str(&ty.map(|t| t.name.clone()).unwrap_or_default()),
                step_str(&c.tag)
            ),
        );
        contained.push(el);
        let status = match c.status {
            crate::model::Status::Planned => "planned",
            crate::model::Status::Pulled => "pulled",
            crate::model::Status::Connected => "connected",
        };
        psets.push((
            el,
            "OpenCable_Cable".into(),
            vec![
                format!(
                    "IFCPROPERTYSINGLEVALUE('Length',$,IFCLENGTHMEASURE({}),$)",
                    real(r.length_m)
                ),
                format!(
                    "IFCPROPERTYSINGLEVALUE('CableType',$,IFCLABEL({}),$)",
                    step_str(&ty.map(|t| t.name.clone()).unwrap_or_default())
                ),
                format!(
                    "IFCPROPERTYSINGLEVALUE('From',$,IFCLABEL({}),$)",
                    step_str(&ef.tag)
                ),
                format!(
                    "IFCPROPERTYSINGLEVALUE('To',$,IFCLABEL({}),$)",
                    step_str(&et.tag)
                ),
                format!("IFCPROPERTYSINGLEVALUE('Status',$,IFCLABEL('{status}'),$)"),
                format!(
                    "IFCPROPERTYSINGLEVALUE('Category',$,IFCLABEL({}),$)",
                    step_str(&ty.map(|t| t.category.clone()).unwrap_or_default())
                ),
            ],
        ));
    }
    for e in &p.equipment {
        let pt = add(
            &mut lines,
            format!(
                "IFCCARTESIANPOINT(({},{},{}))",
                real(e.x),
                real(e.y),
                real(e.z)
            ),
        );
        let a3 = add(&mut lines, format!("IFCAXIS2PLACEMENT3D(#{pt},$,$)"));
        let lp = add(&mut lines, format!("IFCLOCALPLACEMENT(#{stp},#{a3})"));
        let gid = e
            .ifc_guid
            .clone()
            .map(|x| step_str(&x))
            .unwrap_or_else(|| g(&format!("eq:{}", e.id)));
        let el = add(
            &mut lines,
            format!(
                "IFCDISTRIBUTIONELEMENT({gid},#{oh},{},{},$,#{lp},$,{})",
                step_str(&e.name),
                step_str(&e.location),
                step_str(&e.tag)
            ),
        );
        contained.push(el);
    }
    for (el, name, props) in psets {
        let ids: Vec<String> = props
            .into_iter()
            .map(|pr| format!("#{}", add(&mut lines, pr)))
            .collect();
        let ps = add(
            &mut lines,
            format!(
                "IFCPROPERTYSET({},#{oh},{},$,({}))",
                g(&format!("ps:{el}")),
                step_str(&name),
                ids.join(",")
            ),
        );
        add(
            &mut lines,
            format!(
                "IFCRELDEFINESBYPROPERTIES({},#{oh},$,$,(#{el}),#{ps})",
                g(&format!("rp:{el}"))
            ),
        );
    }
    if !contained.is_empty() {
        let list: Vec<String> = contained.iter().map(|x| format!("#{x}")).collect();
        add(
            &mut lines,
            format!(
                "IFCRELCONTAINEDINSPATIALSTRUCTURE({},#{oh},$,$,({}),#{storey})",
                g("contained"),
                list.join(",")
            ),
        );
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]','Exported by OpenCable; not verified with BIM authoring tools'),'2;1');\nFILE_NAME({},'{}',(''),(''),'OpenCable {}','OpenCable','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{}\nENDSEC;\nEND-ISO-10303-21;\n",
        step_str(file_name),
        timestamp,
        env!("CARGO_PKG_VERSION"),
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strings_lists_and_typed_values() {
        let f = parse("ISO-10303-21;\nHEADER;FILE_SCHEMA(('IFC4'));ENDSEC;\nDATA;\n/* c */ #1= IFCX('it''s \\X2\\00FC\\X0\\ \\\\',(#2,$,*),.T.,-1.5E2,IFCLABEL('a'));\n#2=IFCY(());\n#3=(IFCA()IFCB(1));\nENDSEC;\nEND-ISO-10303-21;").unwrap();
        assert_eq!(f.schema, "IFC4");
        let e = &f.entities[&1];
        assert_eq!(e.ty, "IFCX");
        assert_eq!(e.arg(0).s(), Some("it's ü \\"));
        assert_eq!(e.arg(1), &P::List(vec![P::Ref(2), P::Null, P::Star]));
        assert_eq!(e.arg(2).e(), Some("T"));
        assert_eq!(e.arg(3).n(), Some(-150.0));
        assert_eq!(e.arg(4).s(), Some("a"));
        assert_eq!(f.entities[&3].ty, "COMPLEX");
        assert!(parse("ISO-10303-21;\nDATA;\n#1=IFCX('open;\n").is_err());
        assert_eq!(parse("hello").unwrap_err().code, "not_ifc");
    }

    #[test]
    fn guid_and_string_encoding() {
        let g = guid("a");
        assert_eq!(g.len(), 22);
        assert_eq!(g, guid("a"));
        assert_ne!(g, guid("b"));
        assert!("0123".contains(g.chars().next().unwrap()));
        assert_eq!(step_str("Grösse 'x'"), "'Gr\\X2\\00F6\\X0\\sse ''x'''");
        assert_eq!(decode_string(b"Gr\\X2\\00F6\\X0\\sse"), "Grösse");
        assert_eq!(real(3.0), "3.");
        assert_eq!(real(-0.0000001), "0.");
        assert_eq!(real(2.25), "2.25");
    }
}
