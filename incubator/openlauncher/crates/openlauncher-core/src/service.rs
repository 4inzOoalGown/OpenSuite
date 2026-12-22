use crate::env::Env;
use crate::launch::{self, Plan, Spawner, SystemSpawner};
use crate::library::{self, Entry, Library, Meta, SizeInfo};
use crate::playlog::{self, EndReason, Record, Session, Stats};
use crate::playstats::{self, Period, Zone};
use crate::stores::{self, Extra, Game, StoreId};
use crate::{now_ms, size, transfer, Error, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Background,
    Foreground,
}

#[derive(Debug, Clone, Serialize)]
pub struct Running {
    pub session: String,
    pub key: String,
    pub name: String,
    pub started: i64,
    pub pid: u32,
    pub tracked: bool,
}

#[derive(Default)]
struct State {
    running: Vec<Running>,
}

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub env: Env,
    pub spawner: Arc<dyn Spawner>,
    pub wait: Wait,
    pub beat_interval: std::time::Duration,
    state: Arc<Mutex<State>>,
    lock: Arc<Mutex<()>>,
}

impl Host {
    pub fn new(data: PathBuf, env: Env, spawner: Arc<dyn Spawner>, wait: Wait) -> Host {
        Host {
            data,
            env,
            spawner,
            wait,
            beat_interval: std::time::Duration::from_millis(playlog::BEAT_INTERVAL_MS),
            state: Arc::new(Mutex::new(State::default())),
            lock: Arc::new(Mutex::new(())),
        }
    }
    pub fn system(data: PathBuf, wait: Wait) -> Host {
        Host::new(data, Env::system(), Arc::new(SystemSpawner), wait)
    }
    fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn running(&self) -> Vec<Running> {
        self.state().running.clone()
    }
    pub fn shutdown(&self) -> Result<usize> {
        let at = now_ms();
        let closed: Vec<Running> = std::mem::take(&mut self.state().running);
        let recs: Vec<Record> = closed
            .iter()
            .filter(|r| r.tracked)
            .map(|r| Record::End {
                session: r.session.clone(),
                at,
                exit: None,
                reason: Some(EndReason::LauncherClosed),
            })
            .collect();
        if !recs.is_empty() {
            playlog::append(&self.data, &recs)?;
        }
        for r in &closed {
            playlog::remove_beat(&self.data, &r.session);
        }
        Ok(recs.len())
    }
    pub fn recover(&self) -> Result<usize> {
        let skip: Vec<String> = self.running().into_iter().map(|r| r.session).collect();
        Ok(playlog::recover(&self.data, now_ms(), &skip)?.len())
    }
    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn path_arg(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = need(args, key)?;
    let p = p.trim();
    if p.is_empty() {
        return Err(Error::required(key));
    }
    Ok(PathBuf::from(p))
}

#[derive(Debug, Clone, Serialize)]
pub struct GameView {
    #[serde(flatten)]
    pub game: Game,
    pub favourite: bool,
    pub tags: Vec<String>,
    pub size: Option<SizeInfo>,
    #[serde(flatten)]
    pub stats: Stats,
    pub entry: Option<Entry>,
    pub running: bool,
}

pub fn extra_dirs(lib: &Library) -> Extra {
    lib.settings
        .extra_dirs
        .iter()
        .map(|(k, v)| (*k, v.iter().map(PathBuf::from).collect()))
        .collect()
}

struct Snapshot {
    lib: Library,
    games: Vec<Game>,
    stores: Vec<stores::StoreReport>,
    sessions: Vec<Session>,
    bad_lines: usize,
}

impl Host {
    fn snapshot(&self, scan: bool) -> Result<Snapshot> {
        let lib = library::load(&self.data)?;
        let (mut games, stores) = if scan {
            let s = stores::scan_all(&self.env, &extra_dirs(&lib));
            (s.games, s.stores)
        } else {
            (Vec::new(), Vec::new())
        };
        games.extend(lib.entries.iter().map(library::entry_game));
        let log = playlog::read(&self.data)?;
        Ok(Snapshot {
            lib,
            games,
            stores,
            sessions: playlog::sessions(&log),
            bad_lines: log.bad_lines,
        })
    }

    fn find(&self, key: &str) -> Result<(Snapshot, Game)> {
        let manual = key.starts_with(library::KEY_PREFIX);
        let s = self.snapshot(!manual)?;
        let g = s
            .games
            .iter()
            .find(|g| g.key == key)
            .cloned()
            .ok_or_else(|| Error::not_found("game", key))?;
        Ok((s, g))
    }

    fn view(
        &self,
        s: &Snapshot,
        stats: &std::collections::HashMap<String, Stats>,
        g: &Game,
    ) -> GameView {
        let m = s.lib.meta.get(&g.key).cloned().unwrap_or_default();
        let running = self.state().running.iter().any(|r| r.key == g.key);
        GameView {
            favourite: m.favourite,
            tags: m.tags,
            size: m.size,
            stats: stats.get(&g.key).cloned().unwrap_or_default(),
            entry: if g.store == StoreId::Manual {
                s.lib.entries.iter().find(|e| e.id == g.id).cloned()
            } else {
                None
            },
            running,
            game: g.clone(),
        }
    }

    fn library(&self) -> Result<Value> {
        let s = self.snapshot(true)?;
        let stats = playlog::stats(&s.sessions);
        let games: Vec<GameView> = s.games.iter().map(|g| self.view(&s, &stats, g)).collect();
        let mut tags: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for g in &games {
            for t in &g.tags {
                tags.entry(t.to_lowercase())
                    .or_insert_with(|| (t.clone(), 0))
                    .1 += 1;
            }
        }
        Ok(json!({
            "games": games,
            "stores": s.stores,
            "tags": tags.into_values().map(|(name, count)| json!({ "name": name, "count": count })).collect::<Vec<_>>(),
            "running": self.running(),
            "scanned_at": now_ms(),
            "bad_log_lines": s.bad_lines,
        }))
    }

    fn plan_for(&self, lib: &Library, g: &Game) -> (Plan, bool) {
        let p = launch::plan(&g.launch, crate::env::Os::current());
        let confirmed = !p.needs_confirm
            || lib.meta.get(&g.key).and_then(|m| m.confirmed.as_deref())
                == Some(p.fingerprint.as_str());
        (p, confirmed)
    }

    fn game(&self, key: &str, limit: usize) -> Result<Value> {
        let (s, g) = self.find(key)?;
        let stats = playlog::stats(&s.sessions);
        let (plan, confirmed) = self.plan_for(&s.lib, &g);
        let sessions: Vec<&Session> = s
            .sessions
            .iter()
            .filter(|x| x.key == key)
            .take(limit)
            .collect();
        Ok(json!({
            "game": self.view(&s, &stats, &g),
            "plan": plan,
            "confirmed": confirmed,
            "sessions": sessions,
        }))
    }

    fn update_meta(&self, key: &str, f: impl FnOnce(&mut Meta) -> Result<()>) -> Result<Meta> {
        let _g = self.guard();
        let mut lib = library::load(&self.data)?;
        let m = lib.meta.entry(key.to_string()).or_default();
        f(m)?;
        let out = m.clone();
        library::save(&self.data, &lib)?;
        Ok(out)
    }

    fn save_entry(&self, args: &Value) -> Result<Value> {
        let e: Value = need(args, "entry")?;
        let s = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let tags: Vec<String> = arg(&e, "tags")?.unwrap_or_default();
        let tags = library::clean_tags(&tags)?;
        let _g = self.guard();
        let mut lib = library::load(&self.data)?;
        let id = match arg::<String>(&e, "id")?.filter(|x| !x.is_empty()) {
            Some(id) => {
                if !lib.entries.iter().any(|x| x.id == id) {
                    return Err(Error::not_found("entry", &id));
                }
                id
            }
            None => library::new_id(&lib),
        };
        let added_at = lib
            .entries
            .iter()
            .find(|x| x.id == id)
            .map(|x| x.added_at)
            .unwrap_or_else(now_ms);
        let entry = library::validate(&Entry {
            id: id.clone(),
            name: s("name"),
            program: s("program"),
            args: s("args"),
            working_dir: s("working_dir"),
            added_at,
        })?;
        match lib.entries.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = entry.clone(),
            None => lib.entries.push(entry.clone()),
        }
        let key = format!("{}{id}", library::KEY_PREFIX);
        lib.meta.entry(key.clone()).or_default().tags = tags;
        library::save(&self.data, &lib)?;
        Ok(json!({ "key": key, "entry": entry }))
    }

    fn delete_entry(&self, key: &str) -> Result<Value> {
        let id = key.strip_prefix(library::KEY_PREFIX).ok_or_else(|| {
            Error::new("not_manual", "only manual entries can be removed").with("key", key)
        })?;
        let _g = self.guard();
        let mut lib = library::load(&self.data)?;
        let before = lib.entries.len();
        lib.entries.retain(|e| e.id != id);
        if lib.entries.len() == before {
            return Err(Error::not_found("entry", id));
        }
        lib.meta.remove(key);
        library::save(&self.data, &lib)?;
        Ok(Value::Null)
    }

    fn compute_size(&self, key: &str) -> Result<Value> {
        let (_, g) = self.find(key)?;
        let dir = g.install_dir.clone().ok_or_else(|| {
            Error::new("no_install_dir", "the install folder is not known").with("key", key)
        })?;
        let r = size::measure(Path::new(&dir)).map_err(|e| {
            Error::new("install_dir_unavailable", format!("{dir}: {e}"))
                .with("path", dir.clone())
                .with("detail", e.to_string())
        })?;
        let info = SizeInfo {
            bytes: r.bytes,
            files: r.files,
            skipped: r.skipped,
            at: now_ms(),
            path: dir,
        };
        let i2 = info.clone();
        self.update_meta(key, move |m| {
            m.size = Some(i2);
            Ok(())
        })?;
        Ok(json!({ "size": info, "dirs": r.dirs, "ms": r.ms }))
    }

    fn launch(&self, args: &Value) -> Result<Value> {
        let key: String = need(args, "key")?;
        let fingerprint: String = need(args, "fingerprint")?;
        let confirm: bool = arg(args, "confirm")?.unwrap_or(false);
        let (s, g) = self.find(&key)?;
        let (plan, confirmed) = self.plan_for(&s.lib, &g);
        if plan.kind == "none" {
            return Err(
                Error::new("not_launchable", "this game cannot be started from here")
                    .with("reason", plan.reason.clone().unwrap_or_default()),
            );
        }
        if plan.fingerprint != fingerprint {
            return Err(Error::new(
                "plan_changed",
                "the launch command changed; check it again",
            ));
        }
        if !confirmed && !confirm {
            return Err(Error::new(
                "confirm_required",
                "confirm the command before the first launch",
            )
            .with("command", plan.display.clone()));
        }
        if self
            .state()
            .running
            .iter()
            .any(|r| r.key == key && r.tracked)
        {
            return Err(
                Error::new("already_running", format!("{} is already running", g.name))
                    .with("name", g.name.clone()),
            );
        }
        if !confirmed {
            let fp = plan.fingerprint.clone();
            self.update_meta(&key, move |m| {
                m.confirmed = Some(fp);
                Ok(())
            })?;
        }
        let mut child = self.spawner.spawn(&plan).map_err(|e| {
            Error::new("spawn_failed", format!("{}: {e}", plan.program))
                .with("program", plan.program.clone())
                .with("detail", e.to_string())
        })?;
        let started = now_ms();
        let session = playlog::new_session(started);
        playlog::append(
            &self.data,
            &[Record::Start {
                session: session.clone(),
                key: key.clone(),
                at: started,
                tracked: plan.tracked,
                command: plan.display.clone(),
            }],
        )?;
        let info = Running {
            session: session.clone(),
            key: key.clone(),
            name: g.name.clone(),
            started,
            pid: child.id(),
            tracked: plan.tracked,
        };
        if plan.tracked {
            let _ = playlog::write_beat(&self.data, &session, started);
            self.state().running.push(info);
            let (data, state, sess, every) = (
                self.data.clone(),
                self.state.clone(),
                session.clone(),
                self.beat_interval,
            );
            std::thread::spawn(move || loop {
                std::thread::sleep(every);
                let st = state.lock().unwrap_or_else(|e| e.into_inner());
                if !st.running.iter().any(|r| r.session == sess) {
                    break;
                }
                let _ = playlog::write_beat(&data, &sess, now_ms());
            });
        }
        let data = self.data.clone();
        let state = self.state.clone();
        let tracked = plan.tracked;
        let sess = session.clone();
        let finish = move |exit: Option<i32>| -> Option<i64> {
            let mine = {
                let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                let n = st.running.len();
                st.running.retain(|r| r.session != sess);
                n != st.running.len()
            };
            if !tracked || !mine {
                return None;
            }
            let end = now_ms();
            let _ = playlog::append(
                &data,
                &[Record::End {
                    session: sess.clone(),
                    at: end,
                    exit,
                    reason: None,
                }],
            );
            playlog::remove_beat(&data, &sess);
            Some(end - started)
        };
        match self.wait {
            Wait::Foreground => {
                let exit = child.wait().ok().flatten();
                let d = finish(exit);
                Ok(
                    json!({ "session": session, "tracked": tracked, "command": plan.display, "exit": exit, "duration_ms": d, "finished": true }),
                )
            }
            Wait::Background => {
                std::thread::spawn(move || {
                    let exit = child.wait().ok().flatten();
                    finish(exit);
                });
                Ok(
                    json!({ "session": session, "tracked": tracked, "command": plan.display, "finished": false }),
                )
            }
        }
    }

    fn save_settings(&self, args: &Value) -> Result<Value> {
        let raw: BTreeMap<String, Vec<String>> = need(args, "extra_dirs")?;
        let mut parsed = BTreeMap::new();
        for (k, v) in raw {
            let s = StoreId::parse(&k)
                .ok_or_else(|| Error::invalid("store", format!("unknown store {k}")))?;
            parsed.insert(s, v);
        }
        let clean = library::clean_extra(&parsed)?;
        let _g = self.guard();
        let mut lib = library::load(&self.data)?;
        lib.settings.extra_dirs = clean;
        library::save(&self.data, &lib)?;
        Ok(json!(lib.settings))
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        let v = match cmd {
            "info" => json!({
                "version": env!("CARGO_PKG_VERSION"),
                "data": self.data.display().to_string(),
                "library_file": library::path(&self.data).display().to_string(),
                "plays_file": playlog::path(&self.data).display().to_string(),
                "os": crate::env::Os::current(),
                "scan_root": self.env.scan_root.as_ref().map(|p| p.display().to_string()),
            }),
            "library" => self.library()?,
            "game" => self.game(
                &need::<String>(args, "key")?,
                arg(args, "limit")?.unwrap_or(100),
            )?,
            "save_entry" => self.save_entry(args)?,
            "delete_entry" => self.delete_entry(&need::<String>(args, "key")?)?,
            "set_favourite" => {
                let key: String = need(args, "key")?;
                let fav: bool = need(args, "favourite")?;
                self.find(&key)?;
                json!(self.update_meta(&key, |m| {
                    m.favourite = fav;
                    Ok(())
                })?)
            }
            "set_tags" => {
                let key: String = need(args, "key")?;
                let tags = library::clean_tags(&need::<Vec<String>>(args, "tags")?)?;
                self.find(&key)?;
                json!(self.update_meta(&key, |m| {
                    m.tags = tags;
                    Ok(())
                })?)
            }
            "compute_size" => self.compute_size(&need::<String>(args, "key")?)?,
            "launch_plan" => {
                let key: String = need(args, "key")?;
                let (s, g) = self.find(&key)?;
                let (plan, confirmed) = self.plan_for(&s.lib, &g);
                json!({ "plan": plan, "confirmed": confirmed, "name": g.name })
            }
            "launch" => self.launch(args)?,
            "running" => json!(self.running()),
            "sessions" => {
                let key: Option<String> = arg(args, "key")?;
                let limit: usize = arg(args, "limit")?.unwrap_or(500);
                let log = playlog::read(&self.data)?;
                let list: Vec<Session> = playlog::sessions(&log)
                    .into_iter()
                    .filter(|s| key.as_ref().is_none_or(|k| &s.key == k))
                    .take(limit)
                    .collect();
                json!(list)
            }
            "play_stats" => {
                let period: String = need(args, "period")?;
                let period = Period::parse(&period)
                    .ok_or_else(|| Error::invalid("period", format!("unknown period {period}")))?;
                let zone = Zone::new(need(args, "offsets")?)?;
                let now: i64 = arg(args, "now")?.unwrap_or_else(now_ms);
                if !(0..=playstats::MAX_TIME).contains(&now) {
                    return Err(Error::invalid("now", "now is out of range"));
                }
                let log = playlog::read(&self.data)?;
                json!(playstats::compute(
                    &playlog::sessions(&log),
                    period,
                    &zone,
                    now
                ))
            }
            "settings" => json!(library::load(&self.data)?.settings),
            "save_settings" => self.save_settings(args)?,
            "export" => {
                let dir = path_arg(args, "dir")?;
                let lib = library::load(&self.data)?;
                let log = playlog::read(&self.data)?;
                let doc = transfer::build(&lib, &log.records);
                let p = transfer::write(&dir, &doc)?;
                json!({ "path": p.display().to_string(), "entries": doc.entries.len(), "meta": doc.meta.len(), "plays": doc.plays.len() })
            }
            "import_preview" => json!(transfer::preview(&self.data, &path_arg(args, "path")?)?),
            "import_commit" => {
                let _g = self.guard();
                transfer::commit(&self.data, &path_arg(args, "path")?)?
            }
            _ => {
                return Err(
                    Error::new("unknown_command", format!("unknown command {cmd}"))
                        .with("command", cmd),
                )
            }
        };
        Ok(v)
    }
}
