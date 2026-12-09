pub mod export;
pub mod linux;
#[cfg(windows)]
pub mod live;
pub mod model;
pub mod reg;
pub mod service;
pub mod text;
pub mod windows;

use model::{Inventory, Origin, Platform};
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
        items: Vec::new(),
    }
}

pub fn from_fixture(text: &str, lang: Lang) -> Result<Inventory, String> {
    let f = reg::Fixture::parse(text)?;
    let mut inv = base(lang, Origin::Fixture, Some(Platform::Windows));
    inv.items = windows::inventory(&f, &Tx(lang));
    inv.fixture = Some(f.description.clone());
    Ok(inv)
}

pub fn linux_inventory(paths: &linux::LinuxPaths, lang: Lang) -> Inventory {
    let mut inv = base(lang, Origin::Live, Some(Platform::Linux));
    inv.notice = Some(Tx(lang).t("notice.linux"));
    inv.items = linux::inventory(paths, &Tx(lang));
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
        Mode::Live => Ok(live(lang)),
    }
}

#[cfg(windows)]
fn live(lang: Lang) -> Inventory {
    let mut inv = base(lang, Origin::Live, Some(Platform::Windows));
    inv.items = windows::inventory(&live::LiveRegistry, &Tx(lang));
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
    inv
}
