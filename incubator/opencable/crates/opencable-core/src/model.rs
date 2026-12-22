use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const FORMAT: &str = "opencable-project";
pub const VERSION: u32 = 2;
pub const MAX_CATEGORIES: usize = 64;
pub const MAX_DRUMS: usize = 5000;
pub const MAX_LENGTH_M: f64 = 100_000.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub rules: Vec<SeparationRule>,
    #[serde(default)]
    pub cable_types: Vec<CableType>,
    #[serde(default)]
    pub equipment: Vec<Equipment>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub segments: Vec<Segment>,
    #[serde(default)]
    pub cables: Vec<Cable>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drums: Vec<Drum>,
    #[serde(default)]
    pub next_id: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AreaMethod {
    Circle,
    Square,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub max_fill_percent: f64,
    pub warn_fill_percent: f64,
    pub reserve_per_end_m: f64,
    pub area_method: AreaMethod,
    pub capacity_routing: bool,
    pub numbering: Numbering,
    pub tray_piece_length_m: f64,
    pub support_spacing_m: f64,
    pub merge_tolerance_m: f64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            max_fill_percent: 40.0,
            warn_fill_percent: 30.0,
            reserve_per_end_m: 1.0,
            area_method: AreaMethod::Circle,
            capacity_routing: true,
            numbering: Numbering::default(),
            tray_piece_length_m: 3.0,
            support_spacing_m: 1.5,
            merge_tolerance_m: 0.05,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Numbering {
    pub pattern: String,
    pub start: u32,
}

impl Default for Numbering {
    fn default() -> Numbering {
        Numbering {
            pattern: "W{sys}-{n:03}".into(),
            start: 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Category {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind {
    SeparateCompartment,
    SeparateSegment,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeparationRule {
    #[serde(default)]
    pub id: String,
    pub a: String,
    pub b: String,
    pub kind: RuleKind,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CableType {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub conductors: String,
    #[serde(default)]
    pub cross_section_mm2: f64,
    pub outer_diameter_mm: f64,
    #[serde(default)]
    pub weight_kg_per_m: f64,
    #[serde(default)]
    pub min_bend_factor: f64,
    #[serde(default)]
    pub voltage: String,
    pub category: String,
    #[serde(default)]
    pub sample: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Equipment {
    #[serde(default)]
    pub id: String,
    pub tag: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub location: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub z: f64,
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ifc_guid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Node {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub z: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    Tray,
    Ladder,
    Mesh,
    Trunking,
    Conduit,
}

impl SegmentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SegmentKind::Tray => "tray",
            SegmentKind::Ladder => "ladder",
            SegmentKind::Mesh => "mesh",
            SegmentKind::Trunking => "trunking",
            SegmentKind::Conduit => "conduit",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Compartment {
    pub name: String,
    pub width_mm: f64,
    #[serde(default)]
    pub allowed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub from: String,
    pub to: String,
    pub kind: SegmentKind,
    pub width_mm: f64,
    #[serde(default)]
    pub height_mm: f64,
    #[serde(default)]
    pub max_fill_percent: Option<f64>,
    #[serde(default)]
    pub allowed: Vec<String>,
    #[serde(default)]
    pub compartments: Vec<Compartment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ifc_guid: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Planned,
    Pulled,
    Connected,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Step {
    pub segment: String,
    pub compartment: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredRoute {
    pub nodes: Vec<String>,
    pub steps: Vec<Step>,
    pub length_m: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub invalid: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Done {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Install {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulled: Option<Done>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_a: Option<Done>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_b: Option<Done>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tested: Option<Done>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_m: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Drum {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub type_id: String,
    pub length_m: f64,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cable {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub tag: String,
    pub type_id: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub system: String,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub extra_reserve_m: f64,
    #[serde(default)]
    pub waypoints: Vec<String>,
    #[serde(default)]
    pub drum: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drum_auto: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub route: Option<StoredRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<Install>,
}

pub fn dist3(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt()
}

impl Node {
    pub fn p(&self) -> (f64, f64, f64) {
        (self.x, self.y, self.z)
    }
}

impl Equipment {
    pub fn p(&self) -> (f64, f64, f64) {
        (self.x, self.y, self.z)
    }
}

impl CableType {
    pub fn area_mm2(&self, m: AreaMethod) -> f64 {
        match m {
            AreaMethod::Circle => std::f64::consts::PI * self.outer_diameter_mm.powi(2) / 4.0,
            AreaMethod::Square => self.outer_diameter_mm.powi(2),
        }
    }
}

impl Drum {
    pub fn labels(&self) -> Vec<String> {
        if self.count == 1 {
            return vec![self.name.trim().to_string()];
        }
        (1..=self.count)
            .map(|i| format!("{}-{i}", self.name.trim()))
            .collect()
    }
}

impl Segment {
    pub fn round(&self) -> bool {
        self.kind == SegmentKind::Conduit
    }
    pub fn comps(&self) -> Vec<Compartment> {
        if self.compartments.is_empty() {
            vec![Compartment {
                name: "A".into(),
                width_mm: self.width_mm,
                allowed: vec![],
            }]
        } else {
            self.compartments.clone()
        }
    }
    pub fn comp_area_mm2(&self, c: &Compartment) -> f64 {
        if self.round() {
            std::f64::consts::PI * self.width_mm.powi(2) / 4.0
        } else {
            c.width_mm * self.height_mm
        }
    }
}

pub(crate) fn text(field: &str, s: &str, max: usize, required: bool) -> Result<()> {
    if required && s.trim().is_empty() {
        return Err(Error::required(field));
    }
    if s.chars().count() > max {
        return Err(
            Error::new("too_long", format!("{field}: at most {max} characters"))
                .with("field", field)
                .with("max", max as u64),
        );
    }
    if s.chars().any(|c| c.is_control()) {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    Ok(())
}

fn finite(field: &str, v: f64) -> Result<()> {
    if !v.is_finite() {
        return Err(Error::invalid(field, format!("{field} must be a number")));
    }
    Ok(())
}

pub(crate) fn positive(field: &str, v: f64) -> Result<()> {
    finite(field, v)?;
    if v <= 0.0 {
        return Err(
            Error::new("not_positive", format!("{field} must be greater than 0"))
                .with("field", field),
        );
    }
    Ok(())
}

fn non_negative(field: &str, v: f64) -> Result<()> {
    finite(field, v)?;
    if v < 0.0 {
        return Err(
            Error::new("negative", format!("{field} must not be negative")).with("field", field),
        );
    }
    Ok(())
}

pub(crate) fn length(field: &str, v: f64) -> Result<()> {
    positive(field, v)?;
    if v > MAX_LENGTH_M {
        return Err(
            Error::new("length_max", format!("{field}: at most {MAX_LENGTH_M} m"))
                .with("field", field)
                .with("max", MAX_LENGTH_M),
        );
    }
    Ok(())
}

fn percent(field: &str, v: f64) -> Result<()> {
    finite(field, v)?;
    if !(1.0..=100.0).contains(&v) {
        return Err(Error::new(
            "percent_range",
            format!("{field} must be between 1 and 100"),
        )
        .with("field", field));
    }
    Ok(())
}

impl Project {
    pub fn new(name: &str) -> Project {
        Project {
            format: FORMAT.into(),
            version: 1,
            name: name.into(),
            settings: Settings::default(),
            categories: Vec::new(),
            rules: Vec::new(),
            cable_types: Vec::new(),
            equipment: Vec::new(),
            nodes: Vec::new(),
            segments: Vec::new(),
            cables: Vec::new(),
            drums: Vec::new(),
            next_id: 1,
        }
    }

    pub fn needed_version(&self) -> u32 {
        let new = !self.drums.is_empty()
            || self
                .cables
                .iter()
                .any(|c| c.drum_auto || c.install.is_some());
        if new {
            2
        } else {
            1
        }
    }

    pub fn new_id(&mut self, prefix: &str) -> String {
        let taken: HashSet<&str> = self
            .nodes
            .iter()
            .map(|n| n.id.as_str())
            .chain(self.segments.iter().map(|s| s.id.as_str()))
            .chain(self.cables.iter().map(|c| c.id.as_str()))
            .chain(self.equipment.iter().map(|e| e.id.as_str()))
            .chain(self.cable_types.iter().map(|t| t.id.as_str()))
            .chain(self.rules.iter().map(|r| r.id.as_str()))
            .chain(self.drums.iter().map(|d| d.id.as_str()))
            .collect();
        loop {
            let id = format!("{prefix}{}", self.next_id.max(1));
            self.next_id = self.next_id.max(1) + 1;
            if !taken.contains(id.as_str()) {
                return id;
            }
        }
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn segment(&self, id: &str) -> Option<&Segment> {
        self.segments.iter().find(|n| n.id == id)
    }
    pub fn cable(&self, id: &str) -> Option<&Cable> {
        self.cables.iter().find(|n| n.id == id)
    }
    pub fn cable_type(&self, id: &str) -> Option<&CableType> {
        self.cable_types.iter().find(|n| n.id == id)
    }
    pub fn equip(&self, id: &str) -> Option<&Equipment> {
        self.equipment.iter().find(|n| n.id == id)
    }

    pub fn segment_length(&self, s: &Segment) -> f64 {
        match (self.node(&s.from), self.node(&s.to)) {
            (Some(a), Some(b)) => dist3(a.p(), b.p()),
            _ => 0.0,
        }
    }

    pub fn validate_settings(s: &Settings) -> Result<()> {
        percent("max_fill_percent", s.max_fill_percent)?;
        percent("warn_fill_percent", s.warn_fill_percent)?;
        if s.warn_fill_percent > s.max_fill_percent {
            return Err(Error::new(
                "warn_above_max",
                "warning level must not be above the maximum fill",
            )
            .with("field", "warn_fill_percent"));
        }
        non_negative("reserve_per_end_m", s.reserve_per_end_m)?;
        positive("tray_piece_length_m", s.tray_piece_length_m)?;
        positive("support_spacing_m", s.support_spacing_m)?;
        non_negative("merge_tolerance_m", s.merge_tolerance_m)?;
        text("pattern", &s.numbering.pattern, 80, true)?;
        if !s.numbering.pattern.contains("{n") {
            return Err(
                Error::new("pattern_needs_n", "the numbering pattern needs {n}")
                    .with("field", "pattern"),
            );
        }
        Ok(())
    }

    pub fn validate_categories(cats: &[Category], rules: &[SeparationRule]) -> Result<()> {
        if cats.len() > MAX_CATEGORIES {
            return Err(Error::new("too_many_categories", "too many categories")
                .with("max", MAX_CATEGORIES as u64));
        }
        let mut seen = HashSet::new();
        for c in cats {
            text("category_id", &c.id, 40, true)?;
            text("category_name", &c.name, 80, true)?;
            if !seen.insert(c.id.as_str()) {
                return Err(
                    Error::new("duplicate", format!("category {} exists twice", c.id))
                        .with("field", "category_id")
                        .with("key", c.id.clone()),
                );
            }
        }
        for r in rules {
            if r.a == r.b {
                return Err(Error::new(
                    "rule_same_category",
                    "a rule needs two different categories",
                )
                .with("key", r.a.clone()));
            }
            for k in [&r.a, &r.b] {
                if !seen.contains(k.as_str()) {
                    return Err(Error::not_found("category", k));
                }
            }
            text("note", &r.note, 300, false)?;
        }
        Ok(())
    }

    pub fn validate_type(&self, t: &CableType) -> Result<()> {
        text("name", &t.name, 120, true)?;
        text("conductors", &t.conductors, 40, false)?;
        text("voltage", &t.voltage, 40, false)?;
        positive("outer_diameter_mm", t.outer_diameter_mm)?;
        if t.outer_diameter_mm > 500.0 {
            return Err(Error::invalid(
                "outer_diameter_mm",
                "outer diameter above 500 mm",
            ));
        }
        non_negative("cross_section_mm2", t.cross_section_mm2)?;
        non_negative("weight_kg_per_m", t.weight_kg_per_m)?;
        non_negative("min_bend_factor", t.min_bend_factor)?;
        if !self.categories.iter().any(|c| c.id == t.category) {
            return Err(Error::not_found("category", &t.category).with("field", "category"));
        }
        Ok(())
    }

    pub fn validate_equipment(&self, e: &Equipment) -> Result<()> {
        text("tag", &e.tag, 60, true)?;
        text("name", &e.name, 120, false)?;
        text("location", &e.location, 120, false)?;
        finite("x", e.x)?;
        finite("y", e.y)?;
        finite("z", e.z)?;
        if self
            .equipment
            .iter()
            .any(|o| o.id != e.id && o.tag.eq_ignore_ascii_case(&e.tag))
        {
            return Err(
                Error::new("duplicate_tag", format!("tag {} is used twice", e.tag))
                    .with("field", "tag")
                    .with("key", e.tag.clone()),
            );
        }
        if let Some(n) = &e.node {
            if self.node(n).is_none() {
                return Err(Error::not_found("node", n).with("field", "node"));
            }
        }
        Ok(())
    }

    pub fn validate_node(&self, n: &Node) -> Result<()> {
        text("name", &n.name, 80, false)?;
        finite("x", n.x)?;
        finite("y", n.y)?;
        finite("z", n.z)?;
        Ok(())
    }

    pub fn validate_segment(&self, s: &Segment) -> Result<()> {
        text("name", &s.name, 80, false)?;
        if self.node(&s.from).is_none() {
            return Err(Error::not_found("node", &s.from).with("field", "from"));
        }
        if self.node(&s.to).is_none() {
            return Err(Error::not_found("node", &s.to).with("field", "to"));
        }
        if s.from == s.to {
            return Err(
                Error::new("same_node", "a segment needs two different nodes").with("field", "to"),
            );
        }
        positive("width_mm", s.width_mm)?;
        if !s.round() {
            positive("height_mm", s.height_mm)?;
        }
        if let Some(m) = s.max_fill_percent {
            percent("max_fill_percent", m)?;
        }
        for c in s
            .allowed
            .iter()
            .chain(s.compartments.iter().flat_map(|c| c.allowed.iter()))
        {
            if !self.categories.iter().any(|x| &x.id == c) {
                return Err(Error::not_found("category", c).with("field", "allowed"));
            }
        }
        if s.round() && !s.compartments.is_empty() {
            return Err(
                Error::new("conduit_compartments", "a conduit has no compartments")
                    .with("field", "compartments"),
            );
        }
        if !s.compartments.is_empty() {
            let mut total = 0.0;
            for c in &s.compartments {
                text("compartment", &c.name, 20, true)?;
                positive("compartment_width", c.width_mm)?;
                total += c.width_mm;
            }
            if total > s.width_mm + 1e-6 {
                return Err(Error::new(
                    "compartments_too_wide",
                    "the compartments are wider than the tray",
                )
                .with("field", "compartments")
                .with("total", total)
                .with("width", s.width_mm));
            }
        }
        Ok(())
    }

    pub fn validate_cable(&self, c: &Cable) -> Result<()> {
        text("tag", &c.tag, 60, true)?;
        text("system", &c.system, 40, false)?;
        text("drum", &c.drum, 40, false)?;
        text("notes", &c.notes, 500, false)?;
        non_negative("extra_reserve_m", c.extra_reserve_m)?;
        if self.cable_type(&c.type_id).is_none() {
            return Err(Error::not_found("cable type", &c.type_id).with("field", "type_id"));
        }
        if self.equip(&c.from).is_none() {
            return Err(Error::not_found("equipment", &c.from).with("field", "from"));
        }
        if self.equip(&c.to).is_none() {
            return Err(Error::not_found("equipment", &c.to).with("field", "to"));
        }
        if c.from == c.to {
            return Err(
                Error::new("same_equipment", "source and destination are the same")
                    .with("field", "to"),
            );
        }
        for w in &c.waypoints {
            if self.node(w).is_none() {
                return Err(Error::not_found("node", w).with("field", "waypoints"));
            }
        }
        if c.waypoints.len() > 20 {
            return Err(Error::invalid("waypoints", "at most 20 waypoints"));
        }
        if self
            .cables
            .iter()
            .any(|o| o.id != c.id && o.tag.eq_ignore_ascii_case(&c.tag))
        {
            return Err(
                Error::new("duplicate_tag", format!("tag {} is used twice", c.tag))
                    .with("field", "tag")
                    .with("key", c.tag.clone()),
            );
        }
        Ok(())
    }

    pub fn validate_drums(&self) -> Result<()> {
        let total: u64 = self.drums.iter().map(|d| d.count as u64).sum();
        if total > MAX_DRUMS as u64 {
            return Err(
                Error::new("too_many_drums", format!("at most {MAX_DRUMS} drums"))
                    .with("max", MAX_DRUMS as u64),
            );
        }
        let mut seen = HashSet::new();
        for d in &self.drums {
            text("drum_name", &d.name, 30, true)?;
            length("drum_length_m", d.length_m)?;
            if d.count == 0 {
                return Err(Error::invalid("drum_count", "at least one drum"));
            }
            for l in d.labels() {
                if !seen.insert(l.to_lowercase()) {
                    return Err(
                        Error::new("duplicate_drum", format!("drum {l} exists twice"))
                            .with("key", l),
                    );
                }
            }
        }
        Ok(())
    }

    pub fn check_loaded(&self) -> Result<()> {
        if self.format != FORMAT {
            return Err(Error::new("wrong_format", "not an OpenCable project"));
        }
        if self.version > VERSION {
            return Err(Error::new("newer_format", "project from a newer OpenCable")
                .with("version", self.version as u64));
        }
        Self::validate_categories(&self.categories, &self.rules)?;
        self.validate_drums()?;
        let mut ids = HashSet::new();
        for id in self
            .nodes
            .iter()
            .map(|n| &n.id)
            .chain(self.segments.iter().map(|s| &s.id))
            .chain(self.cables.iter().map(|c| &c.id))
            .chain(self.equipment.iter().map(|e| &e.id))
            .chain(self.cable_types.iter().map(|t| &t.id))
            .chain(self.drums.iter().map(|d| &d.id))
        {
            if id.is_empty() || !ids.insert(id.as_str()) {
                return Err(Error::new(
                    "duplicate_id",
                    format!("id '{id}' is empty or used twice"),
                )
                .with("key", id.clone()));
            }
        }
        let nodes: HashMap<&str, ()> = self.nodes.iter().map(|n| (n.id.as_str(), ())).collect();
        for s in &self.segments {
            if !nodes.contains_key(s.from.as_str()) || !nodes.contains_key(s.to.as_str()) {
                return Err(Error::new(
                    "dangling_segment",
                    format!("segment {} refers to a missing node", s.id),
                )
                .with("key", s.id.clone()));
            }
        }
        Ok(())
    }
}
