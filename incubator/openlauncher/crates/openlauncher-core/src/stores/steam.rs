use super::{list_files, read_text, Game, Launch, StoreId, StoreReport};
use crate::env::{join, Env, Os};
use crate::vdf;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const REDIST_APPID: &str = "228980";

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
    let candidates = roots(env)
        .into_iter()
        .map(|p| (p, false))
        .chain(extra.iter().map(|p| (p.clone(), true)));
    for (root, is_extra) in candidates {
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
    (games, r)
}
