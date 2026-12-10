use crate::destination::{self, Mount, Probe, Status};
use crate::fsutil::{read_limited, write_atomic};
use crate::profiles::{self, Profile};
use crate::{Error, FreeSpace, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::Mutex;

pub const MIN_MINUTES: u32 = 1;
pub const MAX_MINUTES: u32 = 40_320;
const STATE_FILE: &str = "schedule-state.json";
static STATE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Every {
    Hourly,
    #[default]
    Daily,
    Weekly,
    Custom,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum VerifyMode {
    #[default]
    Off,
    Sampled,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Notify {
    pub success: bool,
    pub failure: bool,
    pub missed: bool,
}

impl Default for Notify {
    fn default() -> Self {
        Notify {
            success: true,
            failure: true,
            missed: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Schedule {
    pub enabled: bool,
    pub every: Every,
    pub minutes: u32,
    pub run_missed: bool,
    pub verify: VerifyMode,
    pub verify_every: Every,
    pub verify_minutes: u32,
    pub sample_percent: u8,
    pub notify: Notify,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule {
            enabled: false,
            every: Every::Daily,
            minutes: 60,
            run_missed: true,
            verify: VerifyMode::Off,
            verify_every: Every::Weekly,
            verify_minutes: 1440,
            sample_percent: 10,
            notify: Notify::default(),
        }
    }
}

impl Schedule {
    pub fn validate(&self) -> Result<()> {
        for (e, m) in [
            (self.every, self.minutes),
            (self.verify_every, self.verify_minutes),
        ] {
            if e == Every::Custom && !(MIN_MINUTES..=MAX_MINUTES).contains(&m) {
                return Err(Error::Refused(format!(
                    "the interval must be between {MIN_MINUTES} and {MAX_MINUTES} minutes"
                )));
            }
        }
        if !(1..=100).contains(&self.sample_percent) {
            return Err(Error::Refused(
                "the verification sample must be between 1 and 100 %".into(),
            ));
        }
        Ok(())
    }

    fn backup_key(&self) -> String {
        format!("{:?}/{}", self.every, self.minutes)
    }

    fn verify_key(&self) -> String {
        format!(
            "{:?}/{}/{:?}",
            self.verify_every, self.verify_minutes, self.verify
        )
    }
}

pub fn interval_ms(every: Every, minutes: u32) -> i64 {
    match every {
        Every::Hourly => 3_600_000,
        Every::Daily => 86_400_000,
        Every::Weekly => 7 * 86_400_000,
        Every::Custom => minutes.clamp(MIN_MINUTES, MAX_MINUTES) as i64 * 60_000,
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Backup,
    Verify,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Scheduled,
    Missed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Run {
    pub at: i64,
    pub finished: i64,
    pub reason: Reason,
    pub outcome: String,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub report: Option<String>,
    #[serde(default)]
    pub snapshot: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ProfileState {
    pub base: i64,
    pub verify_base: i64,
    pub key: String,
    pub verify_key: String,
    pub last_backup: Option<Run>,
    pub last_verify: Option<Run>,
    pub missed: Option<i64>,
    pub destination: Option<Status>,
    pub repo_id: Option<String>,
}

pub type State = BTreeMap<String, ProfileState>;

pub fn load_state(data: &Path) -> State {
    read_limited(&data.join(STATE_FILE), 4 << 20)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save_state(data: &Path, s: &State) -> Result<()> {
    std::fs::create_dir_all(data)?;
    write_atomic(
        &data.join(STATE_FILE),
        &serde_json::to_vec_pretty(s).unwrap(),
    )
    .map_err(|e| Error::Io(format!("cannot save the schedule state: {e}")))
}

pub fn update<T>(data: &Path, f: impl FnOnce(&mut State) -> T) -> Result<T> {
    let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = load_state(data);
    let r = f(&mut st);
    save_state(data, &st)?;
    Ok(r)
}

pub fn next_backup(s: &Schedule, st: &ProfileState) -> Option<i64> {
    if !s.enabled || st.base == 0 {
        return None;
    }
    let last = st.last_backup.as_ref().map(|r| r.at).unwrap_or(0);
    Some(st.base.max(last) + interval_ms(s.every, s.minutes))
}

pub fn next_verify(s: &Schedule, st: &ProfileState) -> Option<i64> {
    if !s.enabled || s.verify == VerifyMode::Off || st.verify_base == 0 {
        return None;
    }
    let last = st.last_verify.as_ref().map(|r| r.at).unwrap_or(0);
    Some(st.verify_base.max(last) + interval_ms(s.verify_every, s.verify_minutes))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub profile: String,
    pub kind: JobKind,
    pub reason: Reason,
    pub slot: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Success,
    Failure,
    Unavailable,
    Missed,
    MissedRun,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Event {
    pub profile: String,
    pub name: String,
    pub kind: EventKind,
    pub job: JobKind,
    pub at: i64,
    pub slot: i64,
    pub message: String,
    pub notify: bool,
}

fn event(p: &Profile, kind: EventKind, job: JobKind, at: i64, slot: i64, message: String) -> Event {
    let n = &p.schedule.notify;
    let notify = match kind {
        EventKind::Success => n.success,
        EventKind::Failure | EventKind::Unavailable => n.failure,
        EventKind::Missed | EventKind::MissedRun => n.missed,
    };
    Event {
        profile: p.id.clone(),
        name: p.name.clone(),
        kind,
        job,
        at,
        slot,
        message,
        notify,
    }
}

pub fn anchor(now: i64, profiles: &[Profile], state: &mut State) {
    state.retain(|id, _| profiles.iter().any(|p| &p.id == id));
    for p in profiles {
        let s = &p.schedule;
        let st = state.entry(p.id.clone()).or_default();
        if !s.enabled {
            st.base = 0;
            st.verify_base = 0;
            st.key.clear();
            st.verify_key.clear();
            continue;
        }
        if st.base == 0 || st.key != s.backup_key() {
            st.base = now;
            st.key = s.backup_key();
        }
        if s.verify == VerifyMode::Off {
            st.verify_base = 0;
            st.verify_key.clear();
        } else if st.verify_base == 0 || st.verify_key != s.verify_key() {
            st.verify_base = now;
            st.verify_key = s.verify_key();
        }
    }
}

pub fn plan(
    now: i64,
    started: i64,
    profiles: &[Profile],
    state: &mut State,
) -> (Vec<Due>, Vec<Event>) {
    let mut due = Vec::new();
    let mut events = Vec::new();
    anchor(now, profiles, state);
    for p in profiles {
        let s = &p.schedule;
        if !s.enabled {
            continue;
        }
        let st = state.entry(p.id.clone()).or_default();
        for kind in [JobKind::Backup, JobKind::Verify] {
            let next = match kind {
                JobKind::Backup => next_backup(s, st),
                JobKind::Verify => next_verify(s, st),
            };
            let Some(next) = next else { continue };
            if now < next {
                continue;
            }
            let missed = next < started;
            if missed && !s.run_missed {
                events.push(event(
                    p,
                    EventKind::Missed,
                    kind,
                    now,
                    next,
                    "the scheduled run was missed while the app was closed; it runs again at the next interval".into(),
                ));
                st.missed = Some(next);
                match kind {
                    JobKind::Backup => st.base = now,
                    JobKind::Verify => st.verify_base = now,
                }
                continue;
            }
            if missed {
                st.missed = Some(next);
                events.push(event(
                    p,
                    EventKind::MissedRun,
                    kind,
                    now,
                    next,
                    "the scheduled run was missed while the app was closed; it runs now".into(),
                ));
            }
            due.push(Due {
                profile: p.id.clone(),
                kind,
                reason: if missed {
                    Reason::Missed
                } else {
                    Reason::Scheduled
                },
                slot: next,
            });
        }
    }
    (due, events)
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub outcome: String,
    pub message: Option<String>,
    pub report: Option<String>,
    pub snapshot: Option<String>,
    pub repo_id: Option<String>,
}

pub struct Ctx<'a> {
    pub data: &'a Path,
    pub clock: &'a dyn Fn() -> i64,
    pub started: i64,
    pub mounts: &'a [Mount],
    pub write_probe: &'a dyn Fn(&Path) -> io::Result<()>,
    pub free: &'a FreeSpace,
}

pub type Runner<'r> = dyn FnMut(&Profile, JobKind, &Due) -> Option<Outcome> + 'r;

pub fn tick(cx: &Ctx, runner: &mut Runner) -> Result<Vec<Event>> {
    let profiles = profiles::list(cx.data)?;
    let now = (cx.clock)();
    let (due, mut events, state) = update(cx.data, |st| {
        let (d, e) = plan(now, cx.started, &profiles, st);
        (d, e, st.clone())
    })?;
    for d in due {
        let Some(p) = profiles.iter().find(|p| p.id == d.profile) else {
            continue;
        };
        let at = (cx.clock)();
        let probe = Probe {
            mounts: cx.mounts,
            write: cx.write_probe,
            free: cx.free,
            now: at,
        };
        let known = state.get(&p.id).and_then(|s| s.repo_id.clone());
        let status =
            destination::check(Path::new(&p.repo), &p.destination, known.as_deref(), &probe);
        let run = if !status.available {
            events.push(event(
                p,
                EventKind::Unavailable,
                d.kind,
                at,
                d.slot,
                status.message.clone(),
            ));
            Run {
                at,
                finished: at,
                reason: d.reason,
                outcome: "destination_unavailable".into(),
                message: Some(status.message.clone()),
                report: None,
                snapshot: None,
            }
        } else {
            let Some(o) = runner(p, d.kind, &d) else {
                events.retain(|e| {
                    !(e.profile == p.id && e.job == d.kind && e.kind == EventKind::MissedRun)
                });
                continue;
            };
            let ok = matches!(o.outcome.as_str(), "completed" | "warnings");
            let msg = o.message.clone().unwrap_or_else(|| o.outcome.clone());
            events.push(event(
                p,
                if ok {
                    EventKind::Success
                } else {
                    EventKind::Failure
                },
                d.kind,
                (cx.clock)(),
                d.slot,
                msg,
            ));
            if let Some(id) = &o.repo_id {
                let id = id.clone();
                update(cx.data, |st| {
                    st.entry(p.id.clone()).or_default().repo_id = Some(id)
                })?;
            }
            Run {
                at,
                finished: (cx.clock)(),
                reason: d.reason,
                outcome: o.outcome,
                message: o.message,
                report: o.report,
                snapshot: o.snapshot,
            }
        };
        update(cx.data, |all| {
            let st = all.entry(p.id.clone()).or_default();
            st.destination = Some(status);
            match d.kind {
                JobKind::Backup => st.last_backup = Some(run),
                JobKind::Verify => st.last_verify = Some(run),
            }
        })?;
    }
    Ok(events)
}
