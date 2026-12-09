use super::{list_files, read_text, safe_id, Game, Launch, StoreId, StoreReport};
use crate::env::{join, Env, Os};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn manifest_dirs(env: &Env) -> Vec<PathBuf> {
    let tail = ["Epic", "EpicGamesLauncher", "Data", "Manifests"];
    match env.os {
        Os::Windows => env.program_data.iter().map(|p| join(p, &tail)).collect(),
        Os::Macos => env
            .home_join(&["Library", "Application Support"])
            .map(|p| join(&p, &tail))
            .into_iter()
            .collect(),
        Os::Linux => Vec::new(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub app_name: String,
    pub display_name: Option<String>,
    pub install_location: Option<String>,
    pub launch_executable: Option<String>,
    pub install_size: Option<u64>,
    pub namespace: Option<String>,
    pub item_id: Option<String>,
    pub version: Option<String>,
    pub incomplete: bool,
    pub dlc: bool,
}

pub fn parse_item(text: &str) -> Result<Item, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(String::from)
    };
    let app_name = s("AppName").ok_or("no AppName")?;
    if !safe_id(&app_name) {
        return Err(format!("invalid AppName {app_name:?}"));
    }
    let main = s("MainGameAppName");
    Ok(Item {
        dlc: main.as_ref().is_some_and(|m| m != &app_name),
        display_name: s("DisplayName"),
        install_location: s("InstallLocation"),
        launch_executable: s("LaunchExecutable"),
        install_size: v.get("InstallSize").and_then(Value::as_u64),
        namespace: s("CatalogNamespace").filter(|x| safe_id(x)),
        item_id: s("CatalogItemId").filter(|x| safe_id(x)),
        version: s("AppVersionString"),
        incomplete: v
            .get("bIsIncompleteInstall")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        app_name,
    })
}

pub fn url(item: &Item) -> String {
    match (&item.namespace, &item.item_id) {
        (Some(ns), Some(id)) => format!(
            "com.epicgames.launcher://apps/{ns}%3A{id}%3A{}?action=launch&silent=true",
            item.app_name
        ),
        _ => format!(
            "com.epicgames.launcher://apps/{}?action=launch&silent=true",
            item.app_name
        ),
    }
}

pub fn game(item: &Item, source: &Path) -> Game {
    let mut g = Game::new(
        StoreId::Epic,
        format!("epic:{}", item.app_name),
        item.app_name.clone(),
        item.display_name
            .clone()
            .unwrap_or_else(|| item.app_name.clone()),
        Launch::Url { url: url(item) },
    );
    if item.display_name.is_none() {
        g.issues.push("name_missing".into());
    }
    if item.incomplete {
        g.issues.push("not_fully_installed".into());
    }
    g.install_dir = item.install_location.clone();
    g.reported_size = item.install_size.filter(|s| *s > 0);
    g.version = item.version.clone();
    g.source = Some(source.display().to_string());
    if let Some(exe) = &item.launch_executable {
        g.platform = Some(
            if exe.to_ascii_lowercase().ends_with(".exe") {
                "windows"
            } else {
                "native"
            }
            .into(),
        );
    }
    g
}

pub fn scan(env: &Env, extra: &[PathBuf]) -> (Vec<Game>, StoreReport) {
    let mut r = StoreReport::new(StoreId::Epic);
    if env.os == Os::Linux {
        r.note = Some("epic_linux");
    }
    let mut games = Vec::new();
    let dirs = manifest_dirs(env)
        .into_iter()
        .map(|p| (p, false))
        .chain(extra.iter().map(|p| (p.clone(), true)));
    for (dir, is_extra) in dirs {
        if !r.search(&dir, is_extra) {
            continue;
        }
        let files = match list_files(&dir, |n| n.to_ascii_lowercase().ends_with(".item")) {
            Ok(f) => f,
            Err(e) => {
                r.problem(&dir, format!("folder not readable: {e}"));
                continue;
            }
        };
        for f in files {
            match read_text(&f)
                .map_err(|e| e.to_string())
                .and_then(|t| parse_item(&t))
            {
                Ok(item) if item.dlc => {}
                Ok(item) => games.push(game(&item, &f)),
                Err(e) => r.problem(&f, e),
            }
        }
    }
    (games, r)
}
