pub mod change;
pub mod export;
pub mod fake;
pub mod linux;
#[cfg(windows)]
pub mod live;
pub mod model;
pub mod reg;
#[cfg(windows)]
pub mod regwrite;
pub mod service;
pub mod snapshot;
pub mod text;
pub mod windows;

use change::Registry;
use model::{Changes, Inventory, Item, Origin, Platform};
use std::path::PathBuf;
use text::{Lang, Tx};

pub const EXAMPLE_FIXTURE: &str = include_str!("../fixtures/windows-11-synthetic.json");

#[derive(Clone, Debug)]
pub enum Mode {
    Live,
    Example,
    Fixture(PathBuf),
}

pub fn host_os() -> &'static str {
    std::env::consts::OS
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn base(lang: Lang, origin: Origin, platform: Option<Platform>) -> Inventory {
    let tx = Tx(lang);
    Inventory {
        app: "OpenPrivacy".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        lang: lang.code().into(),
        host_os: host_os().into(),
        platform,
        origin,
        fixture: None,
        collected_at: now(),
        read_only: tx.t("read_only"),
        notice: None,
        changes: Changes {
            available: false,
            simulated: false,
            reason: None,
        },
        items: Vec::new(),
    }
}

pub const FAKE_ENV: &str = "OPENPRIVACY_FAKE_REGISTRY";

pub fn fake_registry_path() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var_os(FAKE_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub enum Backend {
    Simulated(fake::MemRegistry),
    #[cfg(windows)]
    Live(regwrite::WinRegistry),
    None(String),
}

impl Backend {
    pub fn registry(&self) -> Result<&dyn Registry, String> {
        match self {
            Backend::Simulated(r) => Ok(r),
            #[cfg(windows)]
            Backend::Live(r) => Ok(r),
            Backend::None(why) => Err(why.clone()),
        }
    }
}

pub fn backend(lang: Lang) -> Backend {
    if let Some(p) = fake_registry_path() {
        return match fake::MemRegistry::open(&p) {
            Ok(r) => Backend::Simulated(r),
            Err(e) => Backend::None(e),
        };
    }
    live_backend(lang)
}

#[cfg(windows)]
fn live_backend(_lang: Lang) -> Backend {
    Backend::Live(regwrite::WinRegistry::new(
        change::catalog()
            .into_iter()
            .map(|s| (s.key, s.name))
            .collect(),
    ))
}

#[cfg(not(windows))]
fn live_backend(lang: Lang) -> Backend {
    Backend::None(Tx(lang).t("chg.not_available"))
}

fn changes_for(origin: Origin, lang: Lang) -> Changes {
    let tx = Tx(lang);
    match origin {
        Origin::Fixture => Changes {
            available: false,
            simulated: false,
            reason: Some(tx.t("chg.fixture")),
        },
        Origin::Simulated => Changes {
            available: true,
            simulated: true,
            reason: None,
        },
        Origin::Live => match live_backend(lang) {
            Backend::None(why) => Changes {
                available: false,
                simulated: false,
                reason: Some(why),
            },
            _ => Changes {
                available: true,
                simulated: false,
                reason: None,
            },
        },
    }
}

pub fn from_fixture(text: &str, lang: Lang) -> Result<Inventory, String> {
    let f = reg::Fixture::parse(text)?;
    let mut inv = base(lang, Origin::Fixture, Some(Platform::Windows));
    inv.items = windows::inventory(&f, &Tx(lang));
    inv.fixture = Some(f.description.clone());
    inv.changes = changes_for(Origin::Fixture, lang);
    Ok(inv)
}

pub fn linux_inventory(paths: &linux::LinuxPaths, lang: Lang) -> Inventory {
    let mut inv = base(lang, Origin::Live, Some(Platform::Linux));
    inv.notice = Some(Tx(lang).t("notice.linux"));
    inv.items = linux::inventory(paths, &Tx(lang));
    inv.changes = changes_for(Origin::Live, lang);
    inv
}

pub fn collect(mode: &Mode, lang: Lang) -> Result<Inventory, String> {
    match mode {
        Mode::Example => from_fixture(EXAMPLE_FIXTURE, lang),
        Mode::Fixture(p) => {
            let t = std::fs::read_to_string(p)
                .map_err(|e| format!("cannot read {}: {e}", p.display()))?;
            from_fixture(&t, lang)
        }
        Mode::Live => match fake_registry_path() {
            Some(p) => simulated(&p, lang),
            None => Ok(live(lang)),
        },
    }
}

pub fn simulated(path: &std::path::Path, lang: Lang) -> Result<Inventory, String> {
    let r = fake::MemRegistry::open(path)?;
    let tx = Tx(lang);
    let mut inv = base(lang, Origin::Simulated, Some(Platform::Windows));
    inv.items = windows::inventory(&r, &tx);
    inv.fixture = Some(r.snapshot().description);
    inv.notice = Some(tx.f("notice.simulated", &[("p", &path.display().to_string())]));
    inv.changes = changes_for(Origin::Simulated, lang);
    Ok(inv)
}

pub fn settings(lang: Lang) -> Result<(Option<Platform>, Vec<Item>), String> {
    match fake_registry_path() {
        Some(p) => {
            let r = fake::MemRegistry::open(&p)?;
            let items = windows::settings(&r, &Tx(lang));
            Ok((Some(Platform::Windows), items))
        }
        None => Ok(live_settings(lang)),
    }
}

#[cfg(windows)]
fn live_settings(lang: Lang) -> (Option<Platform>, Vec<Item>) {
    let items = windows::settings(&live::LiveRegistry, &Tx(lang));
    (Some(Platform::Windows), items)
}

#[cfg(target_os = "linux")]
fn live_settings(lang: Lang) -> (Option<Platform>, Vec<Item>) {
    let items = linux::inventory(&linux::LinuxPaths::from_env(), &Tx(lang));
    (Some(Platform::Linux), items)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn live_settings(_lang: Lang) -> (Option<Platform>, Vec<Item>) {
    (None, Vec::new())
}

#[cfg(windows)]
fn live(lang: Lang) -> Inventory {
    let mut inv = base(lang, Origin::Live, Some(Platform::Windows));
    inv.items = windows::inventory(&live::LiveRegistry, &Tx(lang));
    inv.changes = changes_for(Origin::Live, lang);
    inv
}

#[cfg(target_os = "linux")]
fn live(lang: Lang) -> Inventory {
    linux_inventory(&linux::LinuxPaths::from_env(), lang)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn live(lang: Lang) -> Inventory {
    let mut inv = base(lang, Origin::Live, None);
    inv.notice = Some(Tx(lang).t("notice.other"));
    inv.changes = changes_for(Origin::Live, lang);
    inv
}
