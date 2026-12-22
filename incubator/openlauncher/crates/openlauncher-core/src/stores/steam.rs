use super::{list_dirs, list_files, read_bytes, read_text, Game, Launch, StoreId, StoreReport};
use crate::env::{join, Env, Os};
use crate::{binvdf, vdf};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const REDIST_APPID: &str = "228980";
pub const SHORTCUT_PREFIX: &str = "steam:shortcut:";
const MAX_NAME: usize = 200;

pub fn roots(env: &Env) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match env.os {
        Os::Linux => {
            if let Some(d) = &env.xdg_data {
                out.push(d.join("Steam"));
            }
            for parts in [
                &[".steam", "steam"][..],
                &[".steam", "root"],
                &[
                    ".var",
                    "app",
                    "com.valvesoftware.Steam",
                    ".local",
                    "share",
                    "Steam",
                ],
                &["snap", "steam", "common", ".local", "share", "Steam"],
            ] {
                if let Some(p) = env.home_join(parts) {
                    out.push(p);
                }
            }
        }
        Os::Windows => {
            for base in [&env.program_files_x86, &env.program_files]
                .into_iter()
                .flatten()
            {
                out.push(base.join("Steam"));
            }
        }
        Os::Macos => {
            if let Some(p) = env.home_join(&["Library", "Application Support", "Steam"]) {
                out.push(p);
            }
        }
    }
    out
}

pub fn library_paths(text: &str) -> Result<Vec<String>, vdf::ParseError> {
    let n = vdf::parse(text)?;
    let Some(top) = n.get("libraryfolders") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (k, v) in top.entries() {
        if !k.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let p = match v {
            vdf::Node::Str(s) => Some(s.as_str()),
            vdf::Node::Obj(_) => v.str("path"),
        };
        if let Some(p) = p.filter(|p| !p.trim().is_empty()) {
            out.push(p.to_string());
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppManifest {
    pub appid: String,
    pub name: Option<String>,
    pub installdir: Option<String>,
    pub size_on_disk: Option<u64>,
    pub state_flags: Option<u32>,
    pub build_id: Option<String>,
}

pub fn parse_manifest(text: &str) -> Result<AppManifest, String> {
    let n = vdf::parse(text).map_err(|e| e.to_string())?;
    let a = n.get("AppState").ok_or("no AppState section")?;
    let appid = a.str("appid").ok_or("no appid")?.trim().to_string();
    if appid.is_empty() || !appid.bytes().all(|b| b.is_ascii_digit()) || appid.len() > 12 {
        return Err(format!("invalid appid {appid:?}"));
    }
    let s = |k: &str| {
        a.str(k)
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(String::from)
    };
    Ok(AppManifest {
        appid,
        name: s("name"),
        installdir: s("installdir"),
        size_on_disk: a.str("SizeOnDisk").and_then(|x| x.trim().parse().ok()),
        state_flags: a.str("StateFlags").and_then(|x| x.trim().parse().ok()),
        build_id: s("buildid"),
    })
}

pub fn url(appid: &str) -> String {
    format!("steam://rungameid/{appid}")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shortcut {
    pub appid: Option<u32>,
    pub name: Option<String>,
    pub exe: String,
    pub start_dir: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shortcuts {
    pub list: Vec<Shortcut>,
    pub hidden: usize,
    pub damaged: usize,
}

fn clean_name(s: &str) -> Option<String> {
    let t: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_NAME)
        .collect();
    Some(t.trim().to_string()).filter(|x| !x.is_empty())
}

pub fn parse_shortcuts(bytes: &[u8]) -> Result<Shortcuts, String> {
    let root = binvdf::parse(bytes).map_err(|e| e.to_string())?;
    let top = match root.get("shortcuts") {
        Some(t @ binvdf::Value::Obj(_)) => t,
        _ => return Err("no shortcuts section".into()),
    };
    let mut out = Shortcuts::default();
    for (_, e) in top.entries() {
        let appid = e.int("appid").map(|x| x as u32).filter(|x| *x != 0);
        let name = e.str("AppName").and_then(clean_name);
        if appid.is_none() && name.is_none() {
            out.damaged += 1;
            continue;
        }
        if e.int("IsHidden").is_some_and(|x| x != 0) || e.str("IsHidden") == Some("1") {
            out.hidden += 1;
            continue;
        }
        out.list.push(Shortcut {
            appid,
            name,
            exe: e.str("Exe").unwrap_or_default().to_string(),
            start_dir: e
                .str("StartDir")
                .map(|d| d.trim().trim_matches('"').to_string())
                .filter(|d| Path::new(d).is_absolute()),
        });
    }
    Ok(out)
}

pub fn shortcut_game_id(appid: u32) -> u64 {
    (u64::from(appid) << 32) | 0x0200_0000
}

fn fnv(parts: &[&str]) -> u64 {
    parts
        .iter()
        .flat_map(|p| p.bytes().chain([0]))
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

fn shortcut_game(s: &Shortcut, source: &Path) -> Game {
    let (id, launch) = match s.appid {
        Some(a) => (
            a.to_string(),
            Launch::Url {
                url: url(&shortcut_game_id(a).to_string()),
            },
        ),
        None => (
            format!(
                "x{:016x}",
                fnv(&[s.name.as_deref().unwrap_or_default(), &s.exe])
            ),
            Launch::None {
                reason: "steam_shortcut_no_id".into(),
            },
        ),
    };
    let mut g = Game::new(
        StoreId::Steam,
        format!("{SHORTCUT_PREFIX}{id}"),
        id.clone(),
        s.name.clone().unwrap_or(id),
        launch,
    );
    if s.name.is_none() {
        g.issues.push("name_missing".into());
    }
    g.added_by_user = true;
    g.install_dir = s.start_dir.clone();
    g.source = Some(source.display().to_string());
    g
}

fn scan_shortcuts(candidates: &[(PathBuf, bool)], r: &mut StoreReport, games: &mut Vec<Game>) {
    let mut seen = HashSet::new();
    for (root, extra) in candidates {
        let dir = root.join("userdata");
        if !r.search(&dir, *extra) || !seen.insert(canonical(&dir)) {
            continue;
        }
        let users = match list_dirs(&dir) {
            Ok(u) => u,
            Err(e) => {
                r.problem(&dir, format!("user folder not readable: {e}"));
                continue;
            }
        };
        for u in users {
            if !u
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
            {
                continue;
            }
            let f = join(&u, &["config", "shortcuts.vdf"]);
            if !r.search(&f, *extra) {
                continue;
            }
            match read_bytes(&f)
                .map_err(|e| e.to_string())
                .and_then(|b| parse_shortcuts(&b))
            {
                Err(e) => r.problem(&f, e),
                Ok(s) => {
                    if s.damaged > 0 {
                        r.problem(
                            &f,
                            format!("entries without name and appid skipped: {}", s.damaged),
                        );
                    }
                    if s.hidden > 0 {
                        r.skip(&f, "hidden_in_steam", s.hidden);
                    }
                    games.extend(s.list.iter().map(|x| shortcut_game(x, &f)));
                }
            }
        }
    }
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn add_lib(libs: &mut Vec<PathBuf>, p: PathBuf) {
    if !libs.contains(&p) {
        libs.push(p);
    }
}

pub fn scan(env: &Env, extra: &[PathBuf]) -> (Vec<Game>, StoreReport) {
    let mut r = StoreReport::new(StoreId::Steam);
    let mut libraries: Vec<PathBuf> = Vec::new();
    let candidates: Vec<(PathBuf, bool)> = roots(env)
        .into_iter()
        .map(|p| (p, false))
        .chain(extra.iter().map(|p| (p.clone(), true)))
        .collect();
    for (root, is_extra) in candidates.iter().cloned() {
        let lf = join(&root, &["steamapps", "libraryfolders.vdf"]);
        let found = r.search(&lf, is_extra);
        if !found {
            if is_extra && root.join("steamapps").is_dir() {
                r.found = true;
                add_lib(&mut libraries, root.clone());
            }
            continue;
        }
        add_lib(&mut libraries, root.clone());
        match read_text(&lf) {
            Err(e) => r.problem(&lf, e.to_string()),
            Ok(t) => match library_paths(&t) {
                Err(e) => r.problem(&lf, e.to_string()),
                Ok(paths) => {
                    for p in paths {
                        add_lib(&mut libraries, PathBuf::from(p));
                    }
                }
            },
        }
    }
    let mut seen_libs = HashSet::new();
    let mut seen_apps = HashSet::new();
    let mut games = Vec::new();
    for lib in libraries {
        if !seen_libs.insert(canonical(&lib)) {
            continue;
        }
        let apps = lib.join("steamapps");
        let files = match list_files(&apps, |n| {
            let l = n.to_ascii_lowercase();
            l.starts_with("appmanifest_") && l.ends_with(".acf")
        }) {
            Ok(f) => f,
            Err(e) => {
                r.problem(&apps, format!("library folder not readable: {e}"));
                continue;
            }
        };
        for f in files {
            let m = match read_text(&f)
                .map_err(|e| e.to_string())
                .and_then(|t| parse_manifest(&t))
            {
                Ok(m) => m,
                Err(e) => {
                    r.problem(&f, e);
                    continue;
                }
            };
            if m.appid == REDIST_APPID || !seen_apps.insert(m.appid.clone()) {
                continue;
            }
            let name = m
                .name
                .clone()
                .or_else(|| m.installdir.clone())
                .unwrap_or_else(|| m.appid.clone());
            let mut g = Game::new(
                StoreId::Steam,
                format!("steam:{}", m.appid),
                m.appid.clone(),
                name,
                Launch::Url { url: url(&m.appid) },
            );
            if m.name.is_none() {
                g.issues.push("name_missing".into());
            }
            g.install_dir = m
                .installdir
                .as_ref()
                .map(|d| join(&apps, &["common", d]).display().to_string());
            g.reported_size = m.size_on_disk.filter(|s| *s > 0);
            g.version = m.build_id.clone();
            if m.state_flags.is_some_and(|f| f & 4 == 0) {
                g.issues.push("not_fully_installed".into());
            }
            g.source = Some(f.display().to_string());
            games.push(g);
        }
    }
    scan_shortcuts(&candidates, &mut r, &mut games);
    (games, r)
}
