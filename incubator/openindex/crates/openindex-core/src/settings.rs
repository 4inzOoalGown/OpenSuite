use crate::{write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "settings.json";

pub const DEFAULT_EXCLUDE: &[&str] = &[
    "**/.git/**",
    "**/node_modules/**",
    "**/~$*",
    "**/*.tmp",
    "**/.~lock.*",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Generation {
    pub enabled: bool,
    pub endpoint: String,
    pub model: String,
    pub max_passages: usize,
    pub timeout_secs: u64,
}

impl Default for Generation {
    fn default() -> Self {
        Generation {
            enabled: false,
            endpoint: String::new(),
            model: String::new(),
            max_passages: 5,
            timeout_secs: 120,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub exclude: Vec<String>,
    pub generation: Generation,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            exclude: DEFAULT_EXCLUDE.iter().map(|s| s.to_string()).collect(),
            generation: Generation::default(),
        }
    }
}

pub fn load(data: &Path) -> Result<Settings> {
    let p = data.join(FILE);
    match std::fs::read(&p) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| {
            Error::new("settings_corrupt", format!("{}: {e}", p.display()))
                .with("path", p.display().to_string())
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(Error::io(&p, &e)),
    }
}

pub fn validate(s: &Settings) -> Result<()> {
    crate::scan::globs(&s.exclude, "exclude")?;
    let g = &s.generation;
    if g.max_passages == 0 || g.max_passages > crate::llm::MAX_PASSAGES {
        return Err(
            Error::invalid("max_passages", "max_passages must be 1 to 8")
                .with("max", crate::llm::MAX_PASSAGES as u64),
        );
    }
    if g.timeout_secs == 0 || g.timeout_secs > 900 {
        return Err(Error::invalid(
            "timeout_secs",
            "timeout must be 1 to 900 seconds",
        ));
    }
    if g.model.len() > 200 || g.model.chars().any(char::is_control) {
        return Err(Error::invalid("model", "model name is not valid"));
    }
    if !g.endpoint.trim().is_empty() {
        crate::llm::Endpoint::parse(&g.endpoint)?;
    } else if g.enabled {
        return Err(Error::required("endpoint"));
    }
    Ok(())
}

pub fn save(data: &Path, s: &Settings) -> Result<()> {
    validate(s)?;
    let bytes = serde_json::to_vec_pretty(s).map_err(|e| Error::new("io", e.to_string()))?;
    write_atomic(&data.join(FILE), &bytes)
}
