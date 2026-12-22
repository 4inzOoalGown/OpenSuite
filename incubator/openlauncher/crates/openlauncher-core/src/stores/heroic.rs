use super::{list_files, read_text, safe_id, url_encode, Game, Launch, StoreId, StoreReport};
use crate::env::{join, Env, Os};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn config_dirs(env: &Env) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match env.os {
        Os::Linux => {
            out.extend(env.xdg_config.as_ref().map(|c| c.join("heroic")));
            out.extend(env.home_join(&[
                ".var",
                "app",
                "com.heroicgameslauncher.hgl",
                "config",
                "heroic",
            ]));
        }
        Os::Windows => out.extend(env.appdata.as_ref().map(|a| a.join("heroic"))),
        Os::Macos => out.extend(env.home_join(&["Library", "Application Support", "heroic"])),
    }
    out
}

pub fn url(runner: &str, app: &str) -> String {
    format!(
        "heroic://launch?appName={}&runner={runner}",
        url_encode(app)
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub runner: &'static str,
    pub app_name: String,
    pub title: Option<String>,
    pub install_path: Option<String>,
    pub size: Option<u64>,
    pub platform: Option<String>,
    pub version: Option<String>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
}

pub fn parse_legendary(text: &str) -> Result<Vec<Installed>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let map = v
        .as_object()
        .ok_or("expected an object of installed games")?;
    let mut out = Vec::new();
    for (k, g) in map {
        let app = s(g, "app_name").unwrap_or_else(|| k.clone());
        if !safe_id(&app) || g.get("is_dlc").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        out.push(Installed {
            runner: "legendary",
            title: s(g, "title"),
            install_path: s(g, "install_path"),
            size: g.get("install_size").and_then(Value::as_u64),
            platform: s(g, "platform"),
            version: s(g, "version"),
            app_name: app,
        });
    }
    out.sort_by(|a, b| a.app_name.cmp(&b.app_name));
    Ok(out)
}

pub fn parse_gog_installed(text: &str) -> Result<Vec<Installed>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let list = v
        .get("installed")
        .and_then(Value::as_array)
        .ok_or("no installed list")?;
    Ok(list
        .iter()
        .filter_map(|g| {
            let app = s(g, "appName")?;
            safe_id(&app).then(|| Installed {
                runner: "gog",
                title: None,
                install_path: s(g, "install_path"),
                size: None,
                platform: s(g, "platform"),
                version: s(g, "version"),
                app_name: app,
            })
        })
        .collect())
}

pub fn parse_gog_titles(text: &str) -> HashMap<String, String> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return HashMap::new();
    };
    v.get("games")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|g| Some((s(g, "app_name")?, s(g, "title")?)))
        .collect()
}

fn title_from_info(install: &str, app: &str) -> Option<String> {
    let p = Path::new(install).join(format!("goggame-{app}.info"));
    let t = read_text(&p).ok()?;
    super::gog::parse_info(&t).ok()?.name
}

fn game(i: &Installed, source: &Path) -> Game {
    let mut g = Game::new(
        StoreId::Heroic,
        format!("heroic:{}:{}", i.runner, i.app_name),
        i.app_name.clone(),
        i.title.clone().unwrap_or_else(|| i.app_name.clone()),
        Launch::Url {
            url: url(i.runner, &i.app_name),
        },
    );
    if i.title.is_none() {
        g.issues.push("name_missing".into());
    }
    g.runner = Some(i.runner.into());
    g.install_dir = i.install_path.clone();
    g.reported_size = i.size.filter(|s| *s > 0);
    g.platform = i.platform.clone();
    g.version = i.version.clone();
    g.source = Some(source.display().to_string());
    g
}

pub fn scan(env: &Env, extra: &[PathBuf]) -> (Vec<Game>, StoreReport) {
    let mut r = StoreReport::new(StoreId::Heroic);
    let mut games = Vec::new();
    let dirs = config_dirs(env)
        .into_iter()
        .map(|p| (p, false))
        .chain(extra.iter().map(|p| (p.clone(), true)));
    for (dir, is_extra) in dirs {
        let leg = join(&dir, &["legendaryConfig", "legendary", "installed.json"]);
        let gog = join(&dir, &["gog_store", "installed.json"]);
        let a = r.search(&leg, is_extra);
        let b = r.search(&gog, is_extra);
        if !a && !b && dir.is_dir() {
            r.search(&dir, is_extra);
        }
        if a {
            match read_text(&leg)
                .map_err(|e| e.to_string())
                .and_then(|t| parse_legendary(&t))
            {
                Ok(list) => games.extend(list.iter().map(|i| game(i, &leg))),
                Err(e) => r.problem(&leg, e),
            }
        }
        if b {
            let titles = list_files(&dir.join("gog_store"), |n| n == "library.json")
                .ok()
                .and_then(|f| f.first().and_then(|p| read_text(p).ok()))
                .map(|t| parse_gog_titles(&t))
                .unwrap_or_default();
            match read_text(&gog)
                .map_err(|e| e.to_string())
                .and_then(|t| parse_gog_installed(&t))
            {
                Ok(list) => {
                    for mut i in list {
                        i.title = titles.get(&i.app_name).cloned().or_else(|| {
                            i.install_path
                                .as_deref()
                                .and_then(|p| title_from_info(p, &i.app_name))
                        });
                        games.push(game(&i, &gog));
                    }
                }
                Err(e) => r.problem(&gog, e),
            }
        }
    }
    (games, r)
}
