use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FORMAT: &str = "openschema-project";
pub const BASE_VERSION: u32 = 1;
pub const VERSION: u32 = 2;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Hash, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub enum PageType {
    #[default]
    Circuit,
    SingleLine,
    Distribution,
    Principle,
    Terminal,
    Revisions,
}

impl PageType {
    pub fn electrical(self) -> bool {
        matches!(self, PageType::Circuit)
    }
    pub fn key(self) -> &'static str {
        match self {
            PageType::Circuit => "circuit",
            PageType::SingleLine => "single_line",
            PageType::Distribution => "distribution",
            PageType::Principle => "principle",
            PageType::Terminal => "terminal",
            PageType::Revisions => "revisions",
        }
    }
    pub fn generated(self) -> bool {
        matches!(self, PageType::Terminal | PageType::Revisions)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
#[serde(default)]
pub struct Tag {
    pub function: String,
    pub location: String,
    pub product: String,
}

impl Tag {
    pub fn full(&self) -> String {
        let mut s = String::new();
        if !self.function.is_empty() {
            s.push('=');
            s.push_str(&self.function);
        }
        if !self.location.is_empty() {
            s.push('+');
            s.push_str(&self.location);
        }
        if !self.product.is_empty() {
            s.push('-');
            s.push_str(&self.product);
        }
        s
    }
    pub fn short_on(&self, page: &Page) -> String {
        let mut s = String::new();
        if !self.function.is_empty() && self.function != page.function {
            s.push('=');
            s.push_str(&self.function);
        }
        if !self.location.is_empty() && self.location != page.location {
            s.push('+');
            s.push_str(&self.location);
        }
        if !self.product.is_empty() {
            s.push('-');
            s.push_str(&self.product);
        }
        s
    }
    pub fn parse(s: &str) -> Tag {
        let mut t = Tag::default();
        let mut cur = '-';
        let mut buf = String::new();
        let mut put = |c: char, b: &mut String| {
            let v = std::mem::take(b).trim().to_string();
            if v.is_empty() {
                return;
            }
            match c {
                '=' => t.function = v,
                '+' => t.location = v,
                _ => t.product = v,
            }
        };
        for ch in s.chars() {
            if matches!(ch, '=' | '+' | '-') {
                put(cur, &mut buf);
                cur = ch;
            } else {
                buf.push(ch);
            }
        }
        put(cur, &mut buf);
        t
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub id: String,
    pub tag: Tag,
    pub component: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cable {
    pub id: String,
    pub tag: Tag,
    pub component: String,
    pub cores: Vec<String>,
    pub length_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum End {
    Pin { sym: String, pin: String },
    Free { x: f64, y: f64 },
}

impl End {
    pub fn pin(sym: &str, pin: &str) -> End {
        End::Pin {
            sym: sym.into(),
            pin: pin.into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoreRef {
    pub cable: String,
    pub core: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub id: String,
    pub a: End,
    pub b: End,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<CoreRef>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cross_section: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub colour: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bend_h: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sym {
    pub id: String,
    pub symbol: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub rot: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pin_labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Graphic {
    Text {
        id: String,
        x: f64,
        y: f64,
        text: String,
        #[serde(default = "text_size")]
        size: f64,
        #[serde(default)]
        rot: i32,
    },
    Line {
        id: String,
        x: f64,
        y: f64,
        x2: f64,
        y2: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        dashed: bool,
    },
    Frame {
        id: String,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        #[serde(default)]
        title: String,
    },
}

pub fn text_size() -> f64 {
    3.5
}

impl Graphic {
    pub fn id(&self) -> &str {
        match self {
            Graphic::Text { id, .. } | Graphic::Line { id, .. } | Graphic::Frame { id, .. } => id,
        }
    }
    pub fn set_id(&mut self, v: String) {
        match self {
            Graphic::Text { id, .. } | Graphic::Line { id, .. } | Graphic::Frame { id, .. } => {
                *id = v
            }
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Graphic::Text { .. } => "text",
            Graphic::Line { .. } => "line",
            Graphic::Frame { .. } => "frame",
        }
    }
    pub fn text(&self) -> &str {
        match self {
            Graphic::Text { text, .. } => text,
            Graphic::Frame { title, .. } => title,
            Graphic::Line { .. } => "",
        }
    }
    pub fn at(&self) -> (f64, f64) {
        match self {
            Graphic::Text { x, y, .. }
            | Graphic::Line { x, y, .. }
            | Graphic::Frame { x, y, .. } => (*x, *y),
        }
    }
    pub fn shift(&mut self, dx: f64, dy: f64) {
        match self {
            Graphic::Text { x, y, .. } | Graphic::Frame { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Graphic::Line { x, y, x2, y2, .. } => {
                *x += dx;
                *y += dy;
                *x2 += dx;
                *y2 += dy;
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub id: String,
    pub number: String,
    #[serde(rename = "type")]
    pub kind: PageType,
    pub title: String,
    pub function: String,
    pub location: String,
    pub strip: String,
    pub fields: BTreeMap<String, String>,
    pub symbols: Vec<Sym>,
    pub wires: Vec<Wire>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<Graphic>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Revision {
    pub id: String,
    pub index: String,
    pub date: String,
    pub name: String,
    pub note: String,
    pub checksum: String,
    #[serde(skip_serializing_if = "is_false")]
    pub stripped: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<Box<Project>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheme {
    Potential,
    PageColumn,
    Wire,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbering {
    pub scheme: Scheme,
    pub prefix: String,
    pub start: u32,
    pub digits: u32,
    pub potential_names: bool,
}

impl Default for Numbering {
    fn default() -> Self {
        Numbering {
            scheme: Scheme::Potential,
            prefix: String::new(),
            start: 1,
            digits: 0,
            potential_names: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub fields: Vec<Field>,
    pub numbering: Numbering,
    pub devices: Vec<Device>,
    pub cables: Vec<Cable>,
    pub pages: Vec<Page>,
    pub seq: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<Revision>,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            format: FORMAT.into(),
            version: BASE_VERSION,
            name: String::new(),
            fields: default_fields(),
            numbering: Numbering::default(),
            devices: vec![],
            cables: vec![],
            pages: vec![],
            seq: 0,
            revisions: vec![],
        }
    }
}

pub fn default_fields() -> Vec<Field> {
    [
        ("company", "Company"),
        ("project", "Project"),
        ("customer", "Customer"),
        ("drawn", "Drawn"),
        ("checked", "Checked"),
        ("date", "Date"),
        ("revision", "Revision"),
    ]
    .iter()
    .map(|(k, l)| Field {
        key: (*k).into(),
        label: (*l).into(),
        value: String::new(),
    })
    .collect()
}

impl Project {
    pub fn next_id(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}{}", self.seq)
    }
    pub fn needed_version(&self) -> u32 {
        let new = !self.revisions.is_empty()
            || self
                .pages
                .iter()
                .any(|p| !p.graphics.is_empty() || p.kind == PageType::Revisions);
        if new {
            VERSION
        } else {
            BASE_VERSION
        }
    }
    pub fn device(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }
    pub fn cable(&self, id: &str) -> Option<&Cable> {
        self.cables.iter().find(|d| d.id == id)
    }
    pub fn field(&self, key: &str) -> &str {
        self.fields
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
            .unwrap_or("")
    }
    pub fn wire_count(&self) -> usize {
        self.pages.iter().map(|p| p.wires.len()).sum()
    }
    pub fn symbol_count(&self) -> usize {
        self.pages.iter().map(|p| p.symbols.len()).sum()
    }
}
