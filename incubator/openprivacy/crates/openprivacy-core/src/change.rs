use crate::reg::{RawValue, Read, RegValue};
use crate::text::Tx;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

pub trait Registry {
    fn get(&self, key: &str, name: &str) -> Read<RawValue>;
    fn set(&self, key: &str, name: &str, value: &RawValue) -> Result<(), String>;
    fn delete(&self, key: &str, name: &str) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum PolicyKind {
    AnyValue,
    UserChoiceWhen(u32),
    Shown,
}

#[derive(Clone, Debug)]
pub struct PolicyRule {
    pub key: String,
    pub name: String,
    pub kind: PolicyKind,
}

#[derive(Clone, Debug)]
pub struct Setting {
    pub id: String,
    pub key: String,
    pub name: String,
    pub on: u32,
    pub off: u32,
    pub policies: Vec<PolicyRule>,
    pub min_build: Option<u32>,
    pub doc: String,
}

pub const INTL_USER: &str = r"HKCU\Control Panel\International\User Profile";
pub const EXPLORER_ADV: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
pub const EXPLORER_POLICY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
pub const SPEECH_USER: &str =
    r"HKCU\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy";
pub const SPEECH_POLICY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\InputPersonalization";
pub const START_POLICY_DEVICE: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer";
pub const START_POLICY_USER: &str = r"HKCU\Software\Policies\Microsoft\Windows\Explorer";
pub const WINDOWS_VERSION: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
pub const WINDOWS_11: u32 = 22_000;
pub const DOC_SETTINGS_11: &str =
    "https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-windows-11";
pub const DOC_CONNECTIONS: &str = "https://learn.microsoft.com/en-us/windows/privacy/manage-connections-from-windows-operating-system-components-to-microsoft-services";

pub fn catalog() -> Vec<Setting> {
    vec![
        Setting {
            id: "language_list".into(),
            key: INTL_USER.into(),
            name: "HttpAcceptLanguageOptOut".into(),
            on: 0,
            off: 1,
            policies: vec![],
            min_build: None,
            doc: DOC_CONNECTIONS.into(),
        },
        Setting {
            id: "app_launches".into(),
            key: EXPLORER_ADV.into(),
            name: "Start_TrackProgs".into(),
            on: 1,
            off: 0,
            policies: vec![PolicyRule {
                key: EXPLORER_POLICY.into(),
                name: "NoInstrumentation".into(),
                kind: PolicyKind::AnyValue,
            }],
            min_build: None,
            doc: DOC_CONNECTIONS.into(),
        },
        Setting {
            id: "online_speech".into(),
            key: SPEECH_USER.into(),
            name: "HasAccepted".into(),
            on: 1,
            off: 0,
            policies: vec![PolicyRule {
                key: SPEECH_POLICY.into(),
                name: "AllowInputPersonalization".into(),
                kind: PolicyKind::UserChoiceWhen(1),
            }],
            min_build: None,
            doc: DOC_CONNECTIONS.into(),
        },
        Setting {
            id: "start_recommendations".into(),
            key: EXPLORER_ADV.into(),
            name: "Start_IrisRecommendations".into(),
            on: 1,
            off: 0,
            policies: [START_POLICY_DEVICE, START_POLICY_USER]
                .iter()
                .map(|key| PolicyRule {
                    key: (*key).into(),
                    name: "HideRecommendedSection".into(),
                    kind: PolicyKind::Shown,
                })
                .collect(),
            min_build: Some(WINDOWS_11),
            doc: DOC_SETTINGS_11.into(),
        },
    ]
}

pub fn find<'a>(settings: &'a [Setting], id: &str) -> Option<&'a Setting> {
    settings.iter().find(|s| s.id == id)
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    None,
    UserChoice,
    Managed,
    Unknown,
    Noted,
}

pub fn policy_effect(rule: &PolicyRule, r: &Read<RegValue>) -> Effect {
    match (r, &rule.kind) {
        (Read::Missing, _) => Effect::None,
        (_, PolicyKind::Shown) => Effect::Noted,
        (Read::Ok(_), PolicyKind::AnyValue) => Effect::Managed,
        (Read::Ok(v), PolicyKind::UserChoiceWhen(u)) if v.as_u32() == Some(*u) => {
            Effect::UserChoice
        }
        (Read::Ok(_), PolicyKind::UserChoiceWhen(_)) => Effect::Managed,
        (Read::Denied | Read::Error(_), _) => Effect::Unknown,
    }
}

pub fn unsupported(s: &Setting, build: &Read<RegValue>, tx: &Tx) -> Option<String> {
    let min = s.min_build?;
    let number = match build {
        Read::Ok(v) => v.as_str().and_then(|b| b.trim().parse::<u32>().ok()),
        _ => None,
    };
    match number {
        Some(n) if n >= min => None,
        Some(n) => Some(tx.f("chg.unsupported", &[("b", &n.to_string())])),
        None => Some(tx.t("chg.build_unknown")),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PolicyCheck {
    pub location: String,
    pub name: String,
    pub raw: Option<String>,
    pub detail: Option<String>,
    pub effect: Effect,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub existed: bool,
    #[serde(rename = "type")]
    pub vtype: Option<u32>,
    pub type_name: Option<String>,
    pub data: Option<String>,
    pub display: String,
}

impl Recorded {
    pub fn of(v: Option<&RawValue>, tx: &Tx) -> Recorded {
        match v {
            Some(v) => Recorded {
                existed: true,
                vtype: Some(v.vtype),
                type_name: Some(v.type_name()),
                data: Some(crate::reg::hex_string(&v.data, "")),
                display: v.display(),
            },
            None => Recorded {
                existed: false,
                vtype: None,
                type_name: None,
                data: None,
                display: tx.t("chg.absent"),
            },
        }
    }

    pub fn raw(&self) -> Option<RawValue> {
        let (t, d) = (self.vtype?, self.data.as_ref()?);
        let bytes = d
            .as_bytes()
            .chunks(2)
            .map(|p| {
                std::str::from_utf8(p)
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
            })
            .collect::<Option<Vec<u8>>>()?;
        Some(RawValue {
            vtype: t,
            data: bytes,
        })
    }

    pub fn same(&self, r: &Read<RawValue>) -> bool {
        match r {
            Read::Ok(v) => self.existed && self.raw().as_ref() == Some(v),
            Read::Missing => !self.existed,
            _ => false,
        }
    }
}

fn read_display(r: &Read<RawValue>, tx: &Tx) -> String {
    match r {
        Read::Ok(v) => v.display(),
        Read::Missing => tx.t("chg.absent"),
        Read::Denied => tx.t("status.denied"),
        Read::Error(e) => e.clone(),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Blocked {
    pub code: String,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Plan {
    pub plan_id: String,
    pub setting: String,
    pub title: String,
    pub meaning: String,
    pub change: String,
    pub doc: String,
    pub key: String,
    pub name: String,
    pub current: Option<Recorded>,
    pub current_display: String,
    pub current_state: String,
    pub proposed: Recorded,
    pub proposed_state: String,
    pub preview: String,
    pub policies: Vec<PolicyCheck>,
    pub policy_note: Option<String>,
    pub managed: bool,
    pub can_apply: bool,
    pub blocked: Option<Blocked>,
}

pub fn state_text(s: &Setting, v: Option<u32>, present: bool, tx: &Tx) -> String {
    match v {
        Some(x) if x == s.off => tx.t("off"),
        Some(x) if x == s.on => tx.t("on"),
        Some(x) => tx.f("unknown_value", &[("v", &x.to_string())]),
        None if present => tx.t("chg.unexpected_short"),
        None => tx.t("chg.not_set"),
    }
}

pub fn preview(s: &Setting, v: &RawValue) -> String {
    format!(
        "{}\\{} = {} 0x{} ({})",
        s.key,
        s.name,
        v.type_name(),
        v.as_dword()
            .map(|d| format!("{d:08x}"))
            .unwrap_or_else(|| crate::reg::hex_string(&v.data, "")),
        v.as_dword().map(|d| d.to_string()).unwrap_or_default()
    )
}

fn fingerprint(s: &Setting, current: &Read<RawValue>, policies: &[PolicyCheck]) -> String {
    let mut h = Sha256::new();
    let cur = match current {
        Read::Ok(v) => format!("ok:{}:{}", v.vtype, crate::reg::hex_string(&v.data, "")),
        Read::Missing => "missing".into(),
        Read::Denied => "denied".into(),
        Read::Error(e) => format!("error:{e}"),
    };
    let pol: Vec<String> = policies
        .iter()
        .map(|p| format!("{}\\{}={:?}:{:?}", p.location, p.name, p.raw, p.effect))
        .collect();
    h.update(format!(
        "openprivacy-plan-v1\n{}\n{}\n{}\n{}\n{}\n{}",
        s.id,
        s.key.to_ascii_lowercase(),
        s.name.to_ascii_lowercase(),
        cur,
        s.off,
        pol.join("\n")
    ));
    let d = h.finalize();
    format!("{}-{}", s.id, crate::reg::hex_string(&d[..6], ""))
}

pub fn policy_checks(reg: &dyn Registry, s: &Setting, tx: &Tx) -> Vec<PolicyCheck> {
    s.policies
        .iter()
        .map(|p| {
            let r = reg.get(&p.key, &p.name);
            let decoded = r.clone().map(|v| v.decode());
            let effect = policy_effect(p, &decoded);
            PolicyCheck {
                location: p.key.clone(),
                name: p.name.clone(),
                raw: match &r {
                    Read::Ok(v) => Some(v.display()),
                    _ => None,
                },
                detail: match &r {
                    Read::Ok(_) => None,
                    other => Some(read_display(other, tx)),
                },
                effect,
                text: tx.t(&format!("chg.effect.{}", effect_key(effect))),
            }
        })
        .collect()
}

fn effect_key(e: Effect) -> &'static str {
    match e {
        Effect::None => "none",
        Effect::UserChoice => "user_choice",
        Effect::Managed => "managed",
        Effect::Unknown => "unknown",
        Effect::Noted => "noted",
    }
}

pub fn plan(reg: &dyn Registry, s: &Setting, tx: &Tx) -> Plan {
    let current = reg.get(&s.key, &s.name);
    let policies = policy_checks(reg, s, tx);
    let proposed = RawValue::dword(s.off);
    let managed_by = policies.iter().find(|p| p.effect == Effect::Managed);
    let unknown = policies.iter().find(|p| p.effect == Effect::Unknown);
    let cur_dword = match &current {
        Read::Ok(v) => v.as_dword(),
        _ => None,
    };
    let build = reg
        .get(WINDOWS_VERSION, "CurrentBuildNumber")
        .map(|v| v.decode());
    let blocked = if let Some(why) = unsupported(s, &build, tx) {
        Some(("unsupported", why))
    } else if let Some(p) = managed_by {
        Some((
            "policy_managed",
            tx.f(
                "chg.managed",
                &[
                    ("src", &format!("{}\\{}", p.location, p.name)),
                    ("v", p.raw.as_deref().unwrap_or("")),
                ],
            ),
        ))
    } else if let Some(p) = unknown {
        Some((
            "policy_unknown",
            tx.f(
                "chg.policy_unknown",
                &[("src", &format!("{}\\{}", p.location, p.name))],
            ),
        ))
    } else {
        match &current {
            Read::Denied | Read::Error(_) => Some((
                "unreadable",
                tx.f("chg.unreadable", &[("v", &read_display(&current, tx))]),
            )),
            Read::Ok(v) if v.as_dword().is_none() => Some((
                "unexpected_type",
                tx.f("chg.unexpected", &[("v", &v.display())]),
            )),
            Read::Ok(v) if *v == proposed => Some(("no_change", tx.t("chg.no_change"))),
            _ => None,
        }
    };
    Plan {
        plan_id: fingerprint(s, &current, &policies),
        setting: s.id.clone(),
        title: tx.t(&format!("{}.title", s.id)),
        meaning: tx.t(&format!("{}.meaning", s.id)),
        change: tx.t(&format!("{}.change", s.id)),
        doc: s.doc.clone(),
        key: s.key.clone(),
        name: s.name.clone(),
        current: match &current {
            Read::Ok(v) => Some(Recorded::of(Some(v), tx)),
            Read::Missing => Some(Recorded::of(None, tx)),
            _ => None,
        },
        current_display: read_display(&current, tx),
        current_state: state_text(s, cur_dword, matches!(current, Read::Ok(_)), tx),
        proposed: Recorded::of(Some(&proposed), tx),
        proposed_state: tx.t("off"),
        preview: preview(s, &proposed),
        policy_note: s
            .policies
            .is_empty()
            .then(|| tx.t(&format!("{}.no_policy", s.id))),
        managed: managed_by.is_some(),
        can_apply: blocked.is_none(),
        blocked: blocked.map(|(c, m)| Blocked {
            code: c.into(),
            message: m,
        }),
        policies,
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntryState {
    Pending,
    Applied,
    WriteFailed,
    VerifyFailed,
    RestorePending,
    Restored,
    RestoreFailed,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RestoreRecord {
    pub at: i64,
    pub forced: bool,
    pub found: Recorded,
    pub wrote: String,
    pub verified: Option<bool>,
    pub readback: Option<Recorded>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct JournalEntry {
    pub id: String,
    pub setting: String,
    pub key: String,
    pub name: String,
    pub plan_id: String,
    pub recorded_at: i64,
    pub original: Recorded,
    pub written: Recorded,
    pub state: EntryState,
    pub verified: Option<bool>,
    pub readback: Option<Recorded>,
    pub error: Option<String>,
    pub restore: Option<RestoreRecord>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Journal {
    pub version: u32,
    pub entries: Vec<JournalEntry>,
}

pub fn journal_path(data: &Path) -> PathBuf {
    data.join("changes").join("journal.json")
}

pub fn read_journal(path: &Path) -> Result<Journal, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => serde_json::from_str(&t)
            .map_err(|e| format!("journal {} is damaged: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Journal {
            version: 1,
            entries: Vec::new(),
        }),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path
        .parent()
        .ok_or_else(|| format!("no folder for {}", path.display()))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        std::process::id()
    ));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", path.display()));
    }
    Ok(())
}

pub fn save_journal(path: &Path, j: &Journal) -> Result<(), String> {
    let text = serde_json::to_string_pretty(j).map_err(|e| e.to_string())?;
    write_atomic(path, text.as_bytes())
}

fn update(
    path: &Path,
    id: &str,
    f: impl FnOnce(&mut JournalEntry),
) -> Result<JournalEntry, String> {
    let mut j = read_journal(path)?;
    let e = j
        .entries
        .iter_mut()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("journal entry {id} not found"))?;
    f(e);
    let out = e.clone();
    save_journal(path, &j)?;
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Outcome {
    pub ok: bool,
    pub code: String,
    pub message: String,
    pub entry: Option<JournalEntry>,
    pub plan: Option<Plan>,
}

fn refuse(code: &str, message: String, plan: Option<Plan>) -> Outcome {
    Outcome {
        ok: false,
        code: code.into(),
        message,
        entry: None,
        plan,
    }
}

fn new_id(j: &Journal, setting: &str, now: i64) -> String {
    let base = format!("{now}-{setting}");
    let mut id = base.clone();
    let mut n = 2;
    while j.entries.iter().any(|e| e.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

pub fn apply(
    reg: &dyn Registry,
    journal: &Path,
    s: &Setting,
    approve: &str,
    tx: &Tx,
    now: i64,
) -> Result<Outcome, String> {
    let p = plan(reg, s, tx);
    if let Some(b) = p.blocked.clone() {
        return Ok(refuse(&b.code, b.message, Some(p)));
    }
    if approve.trim() != p.plan_id {
        return Ok(refuse(
            "stale_plan",
            tx.f(
                "chg.stale",
                &[("given", approve.trim()), ("now", &p.plan_id)],
            ),
            Some(p),
        ));
    }
    let original = p.current.clone().unwrap_or_else(|| Recorded::of(None, tx));
    let target = RawValue::dword(s.off);
    let mut j = read_journal(journal)?;
    j.version = 1;
    let id = new_id(&j, &s.id, now);
    j.entries.push(JournalEntry {
        id: id.clone(),
        setting: s.id.clone(),
        key: s.key.clone(),
        name: s.name.clone(),
        plan_id: p.plan_id.clone(),
        recorded_at: now,
        original,
        written: Recorded::of(Some(&target), tx),
        state: EntryState::Pending,
        verified: None,
        readback: None,
        error: None,
        restore: None,
    });
    save_journal(journal, &j)?;
    if let Err(e) = reg.set(&s.key, &s.name, &target) {
        let entry = update(journal, &id, |x| {
            x.state = EntryState::WriteFailed;
            x.error = Some(e.clone());
        })?;
        return Ok(Outcome {
            ok: false,
            code: "write_failed".into(),
            message: tx.f("chg.write_failed", &[("e", &e)]),
            entry: Some(entry),
            plan: Some(p),
        });
    }
    let back = reg.get(&s.key, &s.name);
    let ok = matches!(&back, Read::Ok(v) if *v == target);
    let readback = match &back {
        Read::Ok(v) => Recorded::of(Some(v), tx),
        Read::Missing => Recorded::of(None, tx),
        other => Recorded {
            existed: false,
            vtype: None,
            type_name: None,
            data: None,
            display: read_display(other, tx),
        },
    };
    let shown = readback.display.clone();
    let entry = update(journal, &id, |x| {
        x.state = if ok {
            EntryState::Applied
        } else {
            EntryState::VerifyFailed
        };
        x.verified = Some(ok);
        x.readback = Some(readback);
    })?;
    Ok(Outcome {
        ok,
        code: if ok { "applied" } else { "verify_failed" }.into(),
        message: if ok {
            tx.f("chg.applied", &[("v", &p.preview)])
        } else {
            tx.f("chg.verify_failed", &[("v", &shown)])
        },
        entry: Some(entry),
        plan: Some(p),
    })
}

pub fn restore(
    reg: &dyn Registry,
    journal: &Path,
    settings: &[Setting],
    entry_id: &str,
    force: bool,
    tx: &Tx,
    now: i64,
) -> Result<Outcome, String> {
    let j = read_journal(journal)?;
    let Some(e) = j.entries.iter().find(|e| e.id == entry_id).cloned() else {
        return Ok(refuse(
            "not_found",
            tx.f("chg.entry_missing", &[("id", entry_id)]),
            None,
        ));
    };
    match e.state {
        EntryState::Restored => {
            return Ok(refuse(
                "already_restored",
                tx.t("chg.already_restored"),
                None,
            ))
        }
        EntryState::WriteFailed => {
            return Ok(refuse("nothing_written", tx.t("chg.nothing_written"), None))
        }
        _ => {}
    }
    if let Some(s) = find(settings, &e.setting) {
        let pol = policy_checks(reg, s, tx);
        if let Some(p) = pol.iter().find(|p| p.effect == Effect::Managed) {
            return Ok(refuse(
                "policy_managed",
                tx.f(
                    "chg.managed",
                    &[
                        ("src", &format!("{}\\{}", p.location, p.name)),
                        ("v", p.raw.as_deref().unwrap_or("")),
                    ],
                ),
                None,
            ));
        }
    }
    let Some(original_raw) = (if e.original.existed {
        e.original.raw().map(Some)
    } else {
        Some(None)
    }) else {
        return Ok(refuse("damaged_entry", tx.t("chg.damaged_entry"), None));
    };
    let current = reg.get(&e.key, &e.name);
    if matches!(current, Read::Denied | Read::Error(_)) {
        return Ok(refuse(
            "unreadable",
            tx.f("chg.unreadable", &[("v", &read_display(&current, tx))]),
            None,
        ));
    }
    let found = match &current {
        Read::Ok(v) => Recorded::of(Some(v), tx),
        _ => Recorded::of(None, tx),
    };
    if e.original.same(&current) {
        let entry = update(journal, &e.id, |x| {
            x.state = EntryState::Restored;
            x.restore = Some(RestoreRecord {
                at: now,
                forced: force,
                found: found.clone(),
                wrote: String::new(),
                verified: Some(true),
                readback: Some(found.clone()),
                error: None,
            });
        })?;
        return Ok(Outcome {
            ok: true,
            code: "already_original".into(),
            message: tx.t("chg.already_original"),
            entry: Some(entry),
            plan: None,
        });
    }
    let expected_ok =
        e.written.same(&current) || e.readback.as_ref().is_some_and(|r| r.same(&current));
    if !expected_ok && !force {
        return Ok(refuse(
            "conflict",
            tx.f(
                "chg.conflict",
                &[("now", &found.display), ("set", &e.written.display)],
            ),
            None,
        ));
    }
    let wrote = match &original_raw {
        Some(v) => format!("{}\\{} = {}", e.key, e.name, v.display()),
        None => tx.f(
            "chg.remove_value",
            &[("v", &format!("{}\\{}", e.key, e.name))],
        ),
    };
    update(journal, &e.id, |x| {
        x.state = EntryState::RestorePending;
        x.restore = Some(RestoreRecord {
            at: now,
            forced: force && !expected_ok,
            found: found.clone(),
            wrote: wrote.clone(),
            verified: None,
            readback: None,
            error: None,
        });
    })?;
    let res = match &original_raw {
        Some(v) => reg.set(&e.key, &e.name, v),
        None => reg.delete(&e.key, &e.name),
    };
    if let Err(err) = res {
        let entry = update(journal, &e.id, |x| {
            x.state = EntryState::RestoreFailed;
            if let Some(r) = x.restore.as_mut() {
                r.error = Some(err.clone());
            }
        })?;
        return Ok(Outcome {
            ok: false,
            code: "restore_failed".into(),
            message: tx.f("chg.write_failed", &[("e", &err)]),
            entry: Some(entry),
            plan: None,
        });
    }
    let back = reg.get(&e.key, &e.name);
    let ok = e.original.same(&back);
    let rb = match &back {
        Read::Ok(v) => Recorded::of(Some(v), tx),
        Read::Missing => Recorded::of(None, tx),
        other => Recorded {
            existed: false,
            vtype: None,
            type_name: None,
            data: None,
            display: read_display(other, tx),
        },
    };
    let shown = rb.display.clone();
    let entry = update(journal, &e.id, |x| {
        x.state = if ok {
            EntryState::Restored
        } else {
            EntryState::RestoreFailed
        };
        if let Some(r) = x.restore.as_mut() {
            r.verified = Some(ok);
            r.readback = Some(rb);
        }
    })?;
    Ok(Outcome {
        ok,
        code: if ok {
            "restored"
        } else {
            "restore_verify_failed"
        }
        .into(),
        message: if ok {
            tx.f("chg.restored", &[("v", &wrote)])
        } else {
            tx.f("chg.verify_failed", &[("v", &shown)])
        },
        entry: Some(entry),
        plan: None,
    })
}
