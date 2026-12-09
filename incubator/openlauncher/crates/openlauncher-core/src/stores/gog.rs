use super::{list_dirs, list_files, native_path, read_text, Game, Launch, StoreId, StoreReport};
use crate::env::{Env, Os};
use crate::launch::split_args;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn default_dirs(env: &Env) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match env.os {
        Os::Windows => {
            for base in [&env.program_files_x86, &env.program_files]
                .into_iter()
                .flatten()
            {
                out.push(base.join("GOG Galaxy").join("Games"));
            }
            if let Some(d) = &env.system_drive {
                out.push(d.join("GOG Games"));
            }
        }
        Os::Linux => out.extend(env.home_join(&["GOG Games"])),
        Os::Macos => {}
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayTask {
    pub path: String,
    pub arguments: Option<String>,
    pub working_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub game_id: String,
    pub name: Option<String>,
    pub dlc: bool,
    pub task: Option<PlayTask>,
    pub version: Option<String>,
}

pub fn parse_info(text: &str) -> Result<Info, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let id = |k: &str| match v.get(k) {
        Some(Value::String(s)) => Some(s.trim().to_string()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };
    let game_id = id("gameId").filter(|s| !s.is_empty()).ok_or("no gameId")?;
    if !game_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid gameId {game_id:?}"));
    }
    let root = id("rootGameId");
    let tasks = v
        .get("playTasks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let file_task = |t: &&Value| t.get("type").and_then(Value::as_str) == Some("FileTask");
    let primary = tasks
        .iter()
        .filter(file_task)
        .find(|t| t.get("isPrimary").and_then(Value::as_bool) == Some(true))
        .or_else(|| {
            tasks
                .iter()
                .filter(file_task)
                .find(|t| t.get("category").and_then(Value::as_str) == Some("game"))
        });
    let task = primary.and_then(|t| {
        let s = |k: &str| {
            t.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(String::from)
        };
        Some(PlayTask {
            path: s("path")?,
            arguments: s("arguments"),
            working_dir: s("workingDir"),
        })
    });
    Ok(Info {
        dlc: root
            .as_ref()
            .is_some_and(|r| !r.is_empty() && r != &game_id),
        name: v
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(String::from),
        version: id("version").or_else(|| id("buildId")),
        game_id,
        task,
    })
}

pub fn exec_launch(dir: &Path, task: &PlayTask, os: Os) -> Launch {
    if os != Os::Windows && task.path.to_ascii_lowercase().ends_with(".exe") {
        return Launch::None {
            reason: "windows_program".into(),
        };
    }
    let cwd = task
        .working_dir
        .as_deref()
        .map(|w| native_path(dir, w))
        .unwrap_or_else(|| dir.to_path_buf());
    Launch::Exec {
        program: native_path(dir, &task.path).display().to_string(),
        args: task
            .arguments
            .as_deref()
            .map(split_args)
            .unwrap_or_default(),
        cwd: Some(cwd.display().to_string()),
    }
}

pub fn info_game(info: &Info, dir: &Path, source: &Path, os: Os) -> Game {
    let launch = match &info.task {
        Some(t) => exec_launch(dir, t, os),
        None => Launch::None {
            reason: "no_play_task".into(),
        },
    };
    let mut g = Game::new(
        StoreId::Gog,
        format!("gog:{}", info.game_id),
        info.game_id.clone(),
        info.name.clone().unwrap_or_else(|| info.game_id.clone()),
        launch,
    );
    if info.name.is_none() {
        g.issues.push("name_missing".into());
    }
    g.install_dir = Some(dir.display().to_string());
    g.version = info.version.clone();
    g.source = Some(source.display().to_string());
    g
}

pub fn parse_gameinfo(text: &str) -> Option<(String, Option<String>)> {
    let mut lines = text.lines().map(str::trim);
    let name = lines.next().filter(|x| !x.is_empty())?.to_string();
    let version = lines.next().filter(|x| !x.is_empty()).map(String::from);
    Some((name, version))
}

fn scan_game_dir(dir: &Path, os: Os, r: &mut StoreReport, games: &mut Vec<Game>) {
    let infos = list_files(dir, |n| {
        let l = n.to_ascii_lowercase();
        l.starts_with("goggame-") && l.ends_with(".info")
    })
    .unwrap_or_default();
    for f in &infos {
        match read_text(f)
            .map_err(|e| e.to_string())
            .and_then(|t| parse_info(&t))
        {
            Ok(i) if i.dlc => {}
            Ok(i) => games.push(info_game(&i, dir, f, os)),
            Err(e) => r.problem(f, e),
        }
    }
    let gi = dir.join("gameinfo");
    if infos.is_empty() && gi.is_file() && dir.join("start.sh").is_file() {
        let folder = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match read_text(&gi).ok().as_deref().and_then(parse_gameinfo) {
            Some((name, version)) => {
                let mut g = Game::new(
                    StoreId::Gog,
                    format!("gog:dir:{folder}"),
                    folder,
                    name,
                    Launch::Exec {
                        program: dir.join("start.sh").display().to_string(),
                        args: Vec::new(),
                        cwd: Some(dir.display().to_string()),
                    },
                );
                g.install_dir = Some(dir.display().to_string());
                g.version = version;
                g.platform = Some("linux".into());
                g.source = Some(gi.display().to_string());
                games.push(g);
            }
            None => r.problem(&gi, "empty gameinfo file"),
        }
    }
}

pub fn scan(env: &Env, extra: &[PathBuf]) -> (Vec<Game>, StoreReport) {
    let mut r = StoreReport::new(StoreId::Gog);
    let mut games = Vec::new();
    let dirs = default_dirs(env)
        .into_iter()
        .map(|p| (p, false))
        .chain(extra.iter().map(|p| (p.clone(), true)));
    for (dir, is_extra) in dirs {
        if !r.search(&dir, is_extra) {
            continue;
        }
        scan_game_dir(&dir, env.os, &mut r, &mut games);
        match list_dirs(&dir) {
            Ok(subs) => {
                for s in subs {
                    scan_game_dir(&s, env.os, &mut r, &mut games);
                }
            }
            Err(e) => r.problem(&dir, format!("folder not readable: {e}")),
        }
    }
    (games, r)
}
