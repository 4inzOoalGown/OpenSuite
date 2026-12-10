use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pin {
    pub n: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Main,
    Secondary,
    Terminal,
    Junction,
    Link,
    Potential,
    Overview,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Prim {
    pub t: String,
    pub p: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub al: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub d: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub f: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SymbolDef {
    pub id: String,
    pub cat: String,
    pub role: Role,
    pub name: BTreeMap<String, String>,
    pub pins: Vec<Pin>,
    #[serde(default)]
    pub bridges: Vec<Vec<String>>,
    #[serde(default)]
    pub contacts: BTreeMap<String, u32>,
    pub g: Vec<Prim>,
    #[serde(default)]
    pub label: Option<[f64; 2]>,
    #[serde(default)]
    pub default_name: Option<String>,
}

impl SymbolDef {
    pub fn pin(&self, n: &str) -> Option<&Pin> {
        self.pins.iter().find(|p| p.n == n)
    }
    pub fn pin_index(&self, n: &str) -> Option<usize> {
        self.pins.iter().position(|p| p.n == n)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Component {
    pub id: String,
    pub kind: String,
    pub part: String,
    #[serde(default)]
    pub contacts: BTreeMap<String, u32>,
    #[serde(default)]
    pub cores: Vec<String>,
    pub description: BTreeMap<String, String>,
    #[serde(default)]
    pub attrs: BTreeMap<String, String>,
}

pub struct Library {
    pub symbols: Vec<SymbolDef>,
    pub components: Vec<Component>,
    pub symbol_note: String,
    pub component_note: String,
    by_id: BTreeMap<String, usize>,
}

impl Library {
    pub fn symbol(&self, id: &str) -> Option<&SymbolDef> {
        self.by_id.get(id).map(|i| &self.symbols[*i])
    }
    pub fn component(&self, id: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "symbols": self.symbols,
            "components": self.components,
            "symbol_note": self.symbol_note,
            "component_note": self.component_note,
        })
    }
}

#[derive(Deserialize)]
struct SymFile {
    note: String,
    symbols: Vec<SymbolDef>,
}
#[derive(Deserialize)]
struct CompFile {
    note: String,
    components: Vec<Component>,
}

pub fn library() -> &'static Library {
    static LIB: OnceLock<Library> = OnceLock::new();
    LIB.get_or_init(|| {
        let s: SymFile =
            serde_json::from_str(include_str!("../data/symbols.json")).expect("symbols.json");
        let c: CompFile =
            serde_json::from_str(include_str!("../data/components.json")).expect("components.json");
        let by_id = s
            .symbols
            .iter()
            .enumerate()
            .map(|(i, d)| (d.id.clone(), i))
            .collect();
        Library {
            symbols: s.symbols,
            components: c.components,
            symbol_note: s.note,
            component_note: c.note,
            by_id,
        }
    })
}
