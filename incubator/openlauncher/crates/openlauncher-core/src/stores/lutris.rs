use super::{list_files, read_text, Game, Launch, StoreId, StoreReport};
use crate::env::{Env, Os};
use std::path::{Path, PathBuf};
use yaml_rust2::{Yaml, YamlLoader};

pub fn game_dirs(env: &Env) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if env.os != Os::Linux {
        return out;
    }
    out.extend(
        env.xdg_config
            .as_ref()
            .map(|c| c.join("lutris").join("games")),
    );
    out.extend(
        env.xdg_data
            .as_ref()
            .map(|c| c.join("lutris").join("games")),
    );
    out.extend(env.home_join(&[
        ".var",
        "app",
        "net.lutris.Lutris",
        "config",
        "lutris",
        "games",
    ]));
    out.extend(env.home_join(&[
        ".var",
        "app",
        "net.lutris.Lutris",
        "data",
        "lutris",
        "games",
    ]));
    out
}

pub fn slug_from_file(stem: &str) -> Option<String> {
    let slug = match stem.rsplit_once('-') {
        Some((a, b)) if !a.is_empty() && !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()) => {
            a
        }
        _ => stem,
    };
    let ok = !slug.is_empty()
        && slug.len() <= 200
        && slug.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        });
    ok.then(|| slug.to_string())
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Config {
    pub exe: Option<String>,
    pub args: Option<String>,
    pub working_dir: Option<String>,
    pub prefix: Option<String>,
    pub runner: Option<String>,
}

pub fn parse_config(text: &str) -> Result<Config, String> {
    let docs = YamlLoader::load_from_str(text).map_err(|e| format!("not valid YAML: {e}"))?;
    let Some(doc) = docs.first() else {
        return Ok(Config::default());
    };
    if !matches!(doc, Yaml::Hash(_) | Yaml::Null) {
        return Err("expected a mapping at the top level".into());
    }
    let game = &doc["game"];
    let s = |y: &Yaml| match y {
        Yaml::String(s) => Some(s.trim().to_string()).filter(|x| !x.is_empty()),
        Yaml::Integer(i) => Some(i.to_string()),
        _ => None,
    };
    let runner = [
        "wine",
        "linux",
        "dosbox",
        "steam",
        "scummvm",
        "retroarch",
        "mame",
    ]
    .into_iter()
    .find(|r| !doc[*r].is_badvalue())
    .map(String::from);
    Ok(Config {
        exe: s(&game["exe"]).or_else(|| s(&game["main_file"])),
        args: s(&game["args"]),
        working_dir: s(&game["working_dir"]),
        prefix: s(&game["prefix"]),
        runner,
    })
}

pub fn url(slug: &str) -> String {
    format!("lutris:rungame/{slug}")
}

fn game(slug: &str, c: &Config, source: &Path) -> Game {
    let mut g = Game::new(
        StoreId::Lutris,
        format!("lutris:{slug}"),
        slug.to_string(),
        slug.to_string(),
        Launch::Url { url: url(slug) },
    );
    g.issues.push("name_from_file".into());
    g.install_dir = c
        .working_dir
        .clone()
        .or_else(|| {
            c.exe
                .as_deref()
                .and_then(|e| Path::new(e).parent())
                .filter(|p| p.is_absolute())
                .map(|p| p.display().to_string())
        })
        .or_else(|| c.prefix.clone());
    g.runner = c.runner.clone();
    g.source = Some(source.display().to_string());
    g
}

pub fn scan(env: &Env, extra: &[PathBuf]) -> (Vec<Game>, StoreReport) {
    let mut r = StoreReport::new(StoreId::Lutris);
    if env.os != Os::Linux {
        r.note = Some("lutris_linux");
    }
    let mut games = Vec::new();
    let dirs = game_dirs(env)
        .into_iter()
        .map(|p| (p, false))
        .chain(extra.iter().map(|p| (p.clone(), true)));
    for (dir, is_extra) in dirs {
        if !r.search(&dir, is_extra) {
            continue;
        }
        let files = match list_files(&dir, |n| {
            let l = n.to_ascii_lowercase();
            l.ends_with(".yml") || l.ends_with(".yaml")
        }) {
            Ok(f) => f,
            Err(e) => {
                r.problem(&dir, format!("folder not readable: {e}"));
                continue;
            }
        };
        for f in files {
            let stem = f
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let Some(slug) = slug_from_file(&stem) else {
                r.problem(&f, "file name is not a Lutris game slug");
                continue;
            };
            match read_text(&f)
                .map_err(|e| e.to_string())
                .and_then(|t| parse_config(&t))
            {
                Ok(c) => games.push(game(&slug, &c, &f)),
                Err(e) => r.problem(&f, e),
            }
        }
    }
    (games, r)
}
