use crate::model::{Category, Entry, EntryState, Item, Platform, ReadStatus, SourceRead, State};
use crate::text::Tx;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct LinuxPaths {
    pub config_home: PathBuf,
    pub config_dirs: Vec<PathBuf>,
    pub data_home: PathBuf,
}

impl LinuxPaths {
    pub fn from_env() -> LinuxPaths {
        let var = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let home = var("HOME").unwrap_or_else(|| PathBuf::from("/"));
        let config_dirs = std::env::var("XDG_CONFIG_DIRS")
            .ok()
            .filter(|v| !v.is_empty())
            .map(|v| {
                v.split(':')
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_else(|| vec![PathBuf::from("/etc/xdg")]);
        LinuxPaths {
            config_home: var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")),
            config_dirs,
            data_home: var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")),
        }
    }
}

pub fn parse_ini(text: &str, section: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut inside = false;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if l.starts_with('[') && l.ends_with(']') {
            inside = &l[1..l.len() - 1] == section;
            continue;
        }
        if inside {
            if let Some((k, v)) = l.split_once('=') {
                out.entry(k.trim().to_string())
                    .or_insert_with(|| v.trim().to_string());
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct DesktopEntry {
    pub name: String,
    pub exec: String,
    pub enabled: bool,
    pub only_show_in: Option<String>,
    pub not_show_in: Option<String>,
}

pub fn parse_desktop(file_name: &str, text: &str) -> DesktopEntry {
    let m = parse_ini(text, "Desktop Entry");
    let falsy = |k: &str| m.get(k).is_some_and(|v| v.eq_ignore_ascii_case("false"));
    let truthy = |k: &str| m.get(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    DesktopEntry {
        name: m
            .get("Name")
            .cloned()
            .unwrap_or_else(|| file_name.trim_end_matches(".desktop").to_string()),
        exec: m.get("Exec").cloned().unwrap_or_default(),
        enabled: !(truthy("Hidden") || falsy("X-GNOME-Autostart-enabled")),
        only_show_in: m.get("OnlyShowIn").cloned(),
        not_show_in: m.get("NotShowIn").cloned(),
    }
}

fn read_status(e: &std::io::Error) -> ReadStatus {
    match e.kind() {
        std::io::ErrorKind::NotFound => ReadStatus::Missing,
        std::io::ErrorKind::PermissionDenied => ReadStatus::Denied,
        _ => ReadStatus::Error,
    }
}

fn desktop_files(dir: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(n, _)| n.ends_with(".desktop"))
        .collect();
    out.sort();
    Ok(out)
}

pub fn autostart(p: &LinuxPaths, tx: &Tx) -> Item {
    let mut it = Item {
        id: "lx_autostart".into(),
        category: Category::Startup,
        platform: Platform::Linux,
        title: tx.t("lx_autostart.title"),
        state: State::Info,
        value: String::new(),
        meaning: tx.t("lx_autostart.meaning"),
        change: tx.t("lx_autostart.change"),
        note: None,
        sources: Vec::new(),
        entries: Vec::new(),
        setting: None,
    };
    let mut dirs = vec![(p.config_home.join("autostart"), true)];
    dirs.extend(p.config_dirs.iter().map(|d| (d.join("autostart"), false)));
    let mut seen: Vec<String> = Vec::new();
    for (dir, user) in dirs {
        let loc = dir.display().to_string();
        match desktop_files(&dir) {
            Err(e) => it.sources.push(SourceRead {
                location: loc,
                name: "*.desktop".into(),
                status: read_status(&e),
                raw: None,
                detail: Some(match read_status(&e) {
                    ReadStatus::Missing => tx.t("status.missing"),
                    ReadStatus::Denied => tx.t("status.denied"),
                    _ => e.to_string(),
                }),
            }),
            Ok(files) => {
                it.sources.push(SourceRead {
                    location: loc,
                    name: "*.desktop".into(),
                    status: ReadStatus::Read,
                    raw: Some(format!("{} files", files.len())),
                    detail: None,
                });
                for (name, path) in files {
                    let overridden = seen.contains(&name);
                    if overridden {
                        continue;
                    }
                    let text = match std::fs::read_to_string(&path) {
                        Ok(t) => t,
                        Err(e) => {
                            it.entries.push(Entry {
                                name: name.clone(),
                                value: String::new(),
                                state: EntryState::Unknown,
                                location: path.display().to_string(),
                                detail: Some(e.to_string()),
                                last_used: None,
                            });
                            seen.push(name);
                            continue;
                        }
                    };
                    let d = parse_desktop(&name, &text);
                    let mut detail = Vec::new();
                    if user
                        && p.config_dirs
                            .iter()
                            .any(|c| c.join("autostart").join(&name).exists())
                    {
                        detail.push(tx.t("lx_autostart.user_override"));
                    }
                    if let Some(v) = &d.only_show_in {
                        detail.push(tx.f("lx_autostart.only", &[("v", v)]));
                    }
                    if let Some(v) = &d.not_show_in {
                        detail.push(tx.f("lx_autostart.not", &[("v", v)]));
                    }
                    it.entries.push(Entry {
                        name: d.name,
                        value: d.exec,
                        state: if d.enabled {
                            EntryState::Enabled
                        } else {
                            EntryState::Disabled
                        },
                        location: path.display().to_string(),
                        detail: (!detail.is_empty()).then(|| detail.join("; ")),
                        last_used: None,
                    });
                    seen.push(name);
                }
            }
        }
    }
    let off = it
        .entries
        .iter()
        .filter(|e| e.state == EntryState::Disabled)
        .count();
    it.value = tx.f(
        "startup.value",
        &[
            ("n", &it.entries.len().to_string()),
            ("d", &off.to_string()),
        ],
    );
    it
}

pub fn browser(p: &LinuxPaths, tx: &Tx) -> Item {
    let mut it = Item {
        id: "lx_browser".into(),
        category: Category::Defaults,
        platform: Platform::Linux,
        title: tx.t("lx_browser.title"),
        state: State::NotSet,
        value: tx.t("not_set"),
        meaning: tx.t("lx_browser.meaning"),
        change: tx.t("lx_browser.change"),
        note: None,
        sources: Vec::new(),
        entries: Vec::new(),
        setting: None,
    };
    let mut files = vec![p.config_home.join("mimeapps.list")];
    files.extend(p.config_dirs.iter().map(|d| d.join("mimeapps.list")));
    files.push(p.data_home.join("applications/mimeapps.list"));
    let mut found: Option<String> = None;
    for f in files {
        let loc = f.display().to_string();
        match std::fs::read_to_string(&f) {
            Err(e) => it.sources.push(SourceRead {
                location: loc,
                name: "x-scheme-handler/https".into(),
                status: read_status(&e),
                raw: None,
                detail: Some(match read_status(&e) {
                    ReadStatus::Missing => tx.t("status.missing"),
                    ReadStatus::Denied => tx.t("status.denied"),
                    _ => e.to_string(),
                }),
            }),
            Ok(text) => {
                let m = parse_ini(&text, "Default Applications");
                for scheme in ["x-scheme-handler/https", "x-scheme-handler/http"] {
                    let v = m.get(scheme).cloned();
                    it.sources.push(SourceRead {
                        location: loc.clone(),
                        name: scheme.into(),
                        status: if v.is_some() {
                            ReadStatus::Read
                        } else {
                            ReadStatus::Missing
                        },
                        raw: v.clone(),
                        detail: v.is_none().then(|| tx.t("status.missing")),
                    });
                    if found.is_none() {
                        found = v
                            .and_then(|s| s.split(';').find(|x| !x.is_empty()).map(str::to_string));
                    }
                }
            }
        }
    }
    if let Some(app) = found {
        it.state = State::Info;
        it.value = app;
    }
    it
}

pub fn inventory(p: &LinuxPaths, tx: &Tx) -> Vec<Item> {
    vec![autostart(p, tx), browser(p, tx)]
}
