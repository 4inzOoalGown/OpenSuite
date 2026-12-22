pub mod computer;
pub mod export;
pub mod linux;
#[cfg(windows)]
pub mod live;
pub mod model;
pub mod service;
pub mod snapshot;
pub mod text;
pub mod windows;

use model::{Inventory, Origin, Platform};
use std::io::Read;
use std::path::{Path, PathBuf};
use text::Lang;

pub const EXAMPLE_FIXTURE: &str = include_str!("../fixtures/windows-wmi-synthetic.json");

const MAX_FIXTURE: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub enum Mode {
    Live,
    Example,
    Fixture(PathBuf),
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn base(lang: Lang, origin: Origin, platform: Option<Platform>, source: &str) -> Inventory {
    Inventory {
        app: "OpenDriver".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        lang: lang.code().into(),
        host_os: std::env::consts::OS.into(),
        platform,
        origin,
        fixture: None,
        source: source.into(),
        collected_at: now(),
        read_only: text::read_only(lang),
        notice: None,
        errors: Vec::new(),
        devices: Vec::new(),
        modules: Vec::new(),
    }
}

pub fn from_wmi(snap: &windows::WmiSnapshot, lang: Lang, origin: Origin) -> Inventory {
    let mut inv = base(
        lang,
        origin,
        Some(Platform::Windows),
        "WMI: Win32_PnPEntity, Win32_PnPSignedDriver",
    );
    inv.devices = windows::devices(snap, lang);
    inv.errors = snap.errors.clone();
    inv.fixture = snap
        .description
        .clone()
        .filter(|_| origin == Origin::Fixture);
    inv
}

pub fn from_fixture(text: &str, lang: Lang) -> Result<Inventory, String> {
    let snap: windows::WmiSnapshot =
        serde_json::from_str(text).map_err(|e| format!("invalid fixture: {e}"))?;
    Ok(from_wmi(&snap, lang, Origin::Fixture))
}

pub fn from_linux(roots: &linux::Roots, lang: Lang, fixture: Option<String>) -> Inventory {
    let origin = if fixture.is_some() {
        Origin::Fixture
    } else {
        Origin::Live
    };
    let src = format!("{} + {}", roots.sys.display(), roots.proc_modules.display());
    let mut inv = base(lang, origin, Some(Platform::Linux), &src);
    let mut s = linux::scan(roots, lang);
    linux::identify(roots, &mut s.devices);
    inv.devices = s.devices;
    inv.modules = s.modules;
    inv.errors = s.errors;
    inv.fixture = fixture;
    inv
}

pub fn linux_roots_from_env(lang: Lang) -> (linux::Roots, Option<String>) {
    let mut r = linux::Roots::system();
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let mut fixture = None;
    if let Some(s) = var("OPENDRIVER_SYS_ROOT") {
        fixture = Some(text::sysfs_label(lang, &s.display().to_string()));
        r.sys = s;
    }
    if let Some(p) = var("OPENDRIVER_PROC_MODULES") {
        r.proc_modules = p;
    }
    if let Some(d) = var("OPENDRIVER_IDS_DIR") {
        r.ids_dirs = vec![d];
    }
    (r, fixture)
}

fn fixture_text(p: &Path) -> Result<String, String> {
    let mut t = String::new();
    std::fs::File::open(p)
        .and_then(|f| f.take(MAX_FIXTURE + 1).read_to_string(&mut t))
        .map_err(|e| format!("cannot read {}: {e}", p.display()))?;
    if t.len() as u64 > MAX_FIXTURE {
        return Err(format!("cannot read {}: file too large", p.display()));
    }
    Ok(t)
}

pub fn collect(mode: &Mode, lang: Lang) -> Result<Inventory, String> {
    match mode {
        Mode::Example => from_fixture(EXAMPLE_FIXTURE, lang).map(|mut inv| {
            inv.fixture = Some(text::example_label(lang));
            inv
        }),
        Mode::Fixture(p) => from_fixture(&fixture_text(p)?, lang),
        Mode::Live => Ok(live(lang)),
    }
}

#[cfg(windows)]
fn live(lang: Lang) -> Inventory {
    from_wmi(&live::snapshot(), lang, Origin::Live)
}

#[cfg(target_os = "linux")]
fn live(lang: Lang) -> Inventory {
    let (r, fixture) = linux_roots_from_env(lang);
    from_linux(&r, lang, fixture)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn live(lang: Lang) -> Inventory {
    let mut inv = base(lang, Origin::Live, None, "");
    inv.notice = Some(text::notice_other(lang));
    inv
}
