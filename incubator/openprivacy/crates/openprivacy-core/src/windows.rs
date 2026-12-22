use crate::change::{catalog, policy_effect, unsupported, Effect, Setting, WINDOWS_VERSION};
use crate::model::{Category, Entry, EntryState, Item, Platform, ReadStatus, SourceRead, State};
use crate::reg::{filetime_to_unix, Read, RegValue, Source, StartupFolder};
use crate::text::Tx;

pub const DATACOLL_POLICY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection";
pub const DATACOLL_SETTING: &str =
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection";
pub const DIAGTRACK: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\DiagTrack";
pub const ADV_USER: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo";
pub const ADV_POLICY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo";
pub const CONSENT_HKLM: &str =
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
pub const CONSENT_HKCU: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
pub const APP_PRIVACY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy";
pub const SYSTEM_POLICY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System";
pub const PRIVACY_USER: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Privacy";
pub const CLOUD_POLICY: &str = r"HKCU\Software\Policies\Microsoft\Windows\CloudContent";
pub const URL_ASSOC: &str = r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations";

pub fn source(key: &str, name: &str, r: &Read<RegValue>, tx: &Tx) -> SourceRead {
    let (status, raw, detail) = match r {
        Read::Ok(v) => (ReadStatus::Read, Some(v.display()), None),
        Read::Missing => (ReadStatus::Missing, None, Some(tx.t("status.missing"))),
        Read::Denied => (ReadStatus::Denied, None, Some(tx.t("status.denied"))),
        Read::Error(e) => (ReadStatus::Error, None, Some(e.clone())),
    };
    SourceRead {
        location: key.to_string(),
        name: name.to_string(),
        status,
        raw,
        detail,
    }
}

fn read(
    s: &dyn Source,
    key: &str,
    name: &str,
    tx: &Tx,
    out: &mut Vec<SourceRead>,
) -> Option<RegValue> {
    let r = s.value(key, name);
    out.push(source(key, name, &r, tx));
    r.ok()
}

fn item(id: &str, category: Category, tx: &Tx) -> Item {
    Item {
        id: id.to_string(),
        category,
        platform: Platform::Windows,
        title: tx.t(&format!("{id}.title")),
        state: State::NotSet,
        value: tx.t("not_set"),
        meaning: tx.t(&format!("{id}.meaning")),
        change: tx.t(&format!("{id}.change")),
        note: None,
        sources: Vec::new(),
        entries: Vec::new(),
        setting: None,
    }
}

fn all_unreadable(sources: &[SourceRead]) -> bool {
    !sources.is_empty()
        && sources
            .iter()
            .all(|s| matches!(s.status, ReadStatus::Denied | ReadStatus::Error))
}

pub fn telemetry_level(v: u32, tx: &Tx) -> String {
    match v {
        0..=3 => tx.t(&format!("telemetry.{v}")),
        _ => tx.f("unknown_value", &[("v", &v.to_string())]),
    }
}

pub fn telemetry(s: &dyn Source, tx: &Tx) -> Item {
    let mut it = item("telemetry", Category::Diagnostics, tx);
    let policy = read(s, DATACOLL_POLICY, "AllowTelemetry", tx, &mut it.sources);
    let setting = read(s, DATACOLL_SETTING, "AllowTelemetry", tx, &mut it.sources);
    let max = read(
        s,
        DATACOLL_SETTING,
        "MaxTelemetryAllowed",
        tx,
        &mut it.sources,
    );
    let (level, key) = match (
        policy.as_ref().and_then(RegValue::as_u32),
        setting.as_ref().and_then(RegValue::as_u32),
    ) {
        (Some(p), _) => (Some(p), "set_by_policy"),
        (None, Some(v)) => (Some(v), "set_in_settings"),
        _ => (None, ""),
    };
    match level {
        Some(l) => {
            it.value = tx.f(key, &[("v", &telemetry_level(l, tx))]);
            it.state = match l {
                0 | 1 => State::Limited,
                2 | 3 => State::On,
                _ => State::Info,
            };
        }
        None if all_unreadable(&it.sources) => {
            it.state = State::Unavailable;
            it.value = tx.t("unreadable");
        }
        None => it.value = tx.t("telemetry.not_set"),
    }
    if let Some(m) = max.as_ref().and_then(RegValue::as_u32) {
        it.note = Some(tx.f("telemetry.max", &[("v", &telemetry_level(m, tx))]));
    }
    it
}

pub fn diagtrack(s: &dyn Source, tx: &Tx) -> Item {
    let mut it = item("diagtrack", Category::Diagnostics, tx);
    let start = read(s, DIAGTRACK, "Start", tx, &mut it.sources);
    let delayed = read(s, DIAGTRACK, "DelayedAutostart", tx, &mut it.sources)
        .and_then(|v| v.as_u32())
        == Some(1);
    match start.as_ref().and_then(RegValue::as_u32) {
        Some(2) => {
            it.state = State::On;
            it.value = tx.t(if delayed {
                "diagtrack.2d"
            } else {
                "diagtrack.2"
            });
        }
        Some(3) => {
            it.state = State::On;
            it.value = tx.t("diagtrack.3");
        }
        Some(4) => {
            it.state = State::Off;
            it.value = tx.t("diagtrack.4");
        }
        Some(v) => {
            it.state = State::Info;
            it.value = tx.f("unknown_value", &[("v", &v.to_string())]);
        }
        None if all_unreadable(&it.sources[..1]) => {
            it.state = State::Unavailable;
            it.value = tx.t("unreadable");
        }
        None => {
            it.state = State::NotSet;
            it.value = tx.t("diagtrack.missing");
        }
    }
    it
}

fn on_off(it: &mut Item, v: Option<u32>, tx: &Tx) {
    match v {
        Some(1) => {
            it.state = State::On;
            it.value = tx.t("on");
        }
        Some(0) => {
            it.state = State::Off;
            it.value = tx.t("off");
        }
        Some(x) => {
            it.state = State::Info;
            it.value = tx.f("unknown_value", &[("v", &x.to_string())]);
        }
        None if all_unreadable(&it.sources) => {
            it.state = State::Unavailable;
            it.value = tx.t("unreadable");
        }
        None => {}
    }
}

pub fn advertising(s: &dyn Source, tx: &Tx) -> Item {
    let mut it = item("advertising", Category::Advertising, tx);
    let policy = read(s, ADV_POLICY, "DisabledByGroupPolicy", tx, &mut it.sources);
    let user = read(s, ADV_USER, "Enabled", tx, &mut it.sources);
    if policy.and_then(|v| v.as_u32()) == Some(1) {
        it.state = State::Off;
        it.value = tx.t("advertising.policy");
    } else {
        on_off(&mut it, user.and_then(|v| v.as_u32()), tx);
    }
    it
}

pub fn tailored(s: &dyn Source, tx: &Tx) -> Item {
    let mut it = item("tailored", Category::Advertising, tx);
    let policy = read(
        s,
        CLOUD_POLICY,
        "DisableTailoredExperiencesWithDiagnosticData",
        tx,
        &mut it.sources,
    );
    let user = read(
        s,
        PRIVACY_USER,
        "TailoredExperiencesWithDiagnosticDataEnabled",
        tx,
        &mut it.sources,
    );
    if policy.and_then(|v| v.as_u32()) == Some(1) {
        it.state = State::Off;
        it.value = tx.t("tailored.policy");
    } else {
        on_off(&mut it, user.and_then(|v| v.as_u32()), tx);
    }
    it
}

fn allow_deny(v: Option<&RegValue>) -> EntryState {
    match v.and_then(RegValue::as_str) {
        Some(s) if s.eq_ignore_ascii_case("allow") => EntryState::Allow,
        Some(s) if s.eq_ignore_ascii_case("deny") => EntryState::Deny,
        _ => EntryState::Unknown,
    }
}

fn find<'a>(vals: &'a [(String, RegValue)], name: &str) -> Option<&'a RegValue> {
    vals.iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v)
}

fn consent_entry(
    key: &str,
    name: String,
    vals: &[(String, RegValue)],
    desktop: bool,
    tx: &Tx,
) -> Entry {
    let value = find(vals, "Value");
    let start = find(vals, "LastUsedTimeStart").and_then(RegValue::as_u64);
    let stop = find(vals, "LastUsedTimeStop").and_then(RegValue::as_u64);
    let mut detail = Vec::new();
    if desktop {
        detail.push(tx.t("perm.desktop"));
    }
    if start.is_some_and(|s| s > 0) && stop == Some(0) {
        detail.push(tx.t("perm.no_stop"));
    }
    let state = match allow_deny(value) {
        EntryState::Unknown if desktop => EntryState::Listed,
        s => s,
    };
    Entry {
        name: if desktop {
            name.replace('#', "\\")
        } else {
            name
        },
        value: value.map(RegValue::display).unwrap_or_else(|| "–".into()),
        state,
        location: key.to_string(),
        detail: (!detail.is_empty()).then(|| detail.join("; ")),
        last_used: start.and_then(filetime_to_unix),
    }
}

pub fn permission(s: &dyn Source, cap: &str, tx: &Tx) -> Item {
    let mut it = item(cap, Category::Permissions, tx);
    it.meaning = tx.t("perm.meaning");
    let policy_name = match cap {
        "location" => "LetAppsAccessLocation",
        "webcam" => "LetAppsAccessCamera",
        _ => "LetAppsAccessMicrophone",
    };
    let policy = read(s, APP_PRIVACY, policy_name, tx, &mut it.sources);
    let hklm = format!(r"{CONSENT_HKLM}\{cap}");
    let hkcu = format!(r"{CONSENT_HKCU}\{cap}");
    let device = read(s, &hklm, "Value", tx, &mut it.sources);
    let user = read(s, &hkcu, "Value", tx, &mut it.sources);
    if cap != "location" {
        read(
            s,
            &format!(r"{hkcu}\NonPackaged"),
            "Value",
            tx,
            &mut it.sources,
        );
    }

    if let Read::Ok(apps) = s.subkeys(&hkcu) {
        for app in apps {
            let key = format!(r"{hkcu}\{app}");
            if app.eq_ignore_ascii_case("NonPackaged") {
                if let Read::Ok(list) = s.subkeys(&key) {
                    for exe in list {
                        let k = format!(r"{key}\{exe}");
                        let vals = s.values(&k).ok().unwrap_or_default();
                        it.entries.push(consent_entry(&k, exe, &vals, true, tx));
                    }
                }
            } else {
                let vals = s.values(&key).ok().unwrap_or_default();
                it.entries.push(consent_entry(&key, app, &vals, false, tx));
            }
        }
    }

    let allowed = it
        .entries
        .iter()
        .filter(|e| matches!(e.state, EntryState::Allow | EntryState::Listed))
        .count();
    match policy.and_then(|v| v.as_u32()) {
        Some(1) => {
            it.state = State::On;
            it.value = tx.t("perm.policy_allow");
            return it;
        }
        Some(2) => {
            it.state = State::Off;
            it.value = tx.t("perm.policy_deny");
            return it;
        }
        _ => {}
    }
    match (allow_deny(device.as_ref()), allow_deny(user.as_ref())) {
        (EntryState::Deny, _) => {
            it.state = State::Off;
            it.value = tx.t("perm.device_off");
        }
        (_, EntryState::Deny) => {
            it.state = State::Off;
            it.value = tx.t("perm.user_off");
        }
        (EntryState::Allow, _) | (_, EntryState::Allow) => {
            it.state = State::On;
            it.value = tx.f(
                "perm.on",
                &[
                    ("a", &allowed.to_string()),
                    ("n", &it.entries.len().to_string()),
                ],
            );
        }
        _ if all_unreadable(&it.sources) => {
            it.state = State::Unavailable;
            it.value = tx.t("unreadable");
        }
        _ => {}
    }
    it
}

pub fn activity(s: &dyn Source, tx: &Tx) -> Item {
    let mut it = item("activity", Category::Activity, tx);
    let names = [
        "EnableActivityFeed",
        "PublishUserActivities",
        "UploadUserActivities",
    ];
    let vals: Vec<Option<u32>> = names
        .iter()
        .map(|n| read(s, SYSTEM_POLICY, n, tx, &mut it.sources).and_then(|v| v.as_u32()))
        .collect();
    let off: Vec<&str> = names
        .iter()
        .zip(&vals)
        .filter(|(_, v)| **v == Some(0))
        .map(|(n, _)| *n)
        .collect();
    if !off.is_empty() {
        let feed_or_publish = vals[0] == Some(0) || vals[1] == Some(0);
        it.state = if feed_or_publish {
            State::Off
        } else {
            State::Limited
        };
        it.value = tx.f("activity.off_policy", &[("what", &off.join(", "))]);
    } else if vals.iter().any(|v| v.is_some()) {
        it.state = State::On;
        it.value = tx.t("activity.on_policy");
    } else if all_unreadable(&it.sources) {
        it.state = State::Unavailable;
        it.value = tx.t("unreadable");
    } else {
        it.value = tx.t("activity.not_set");
        it.note = Some(tx.t("activity.note"));
    }
    it
}

pub fn approved_state(v: Option<&RegValue>) -> EntryState {
    match v {
        Some(RegValue::Binary(b)) if !b.is_empty() => match b[0] {
            0x02 | 0x06 => EntryState::Enabled,
            0x03 | 0x07 => EntryState::Disabled,
            x if x % 2 == 0 => EntryState::Enabled,
            _ => EntryState::Disabled,
        },
        _ => EntryState::Enabled,
    }
}

pub fn startup(s: &dyn Source, tx: &Tx) -> Item {
    let mut it = item("startup", Category::Startup, tx);
    it.state = State::Info;
    let run = r"Software\Microsoft\Windows\CurrentVersion";
    let approved = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
    let keys = [
        (
            format!(r"HKCU\{run}\Run"),
            Some(format!(r"HKCU\{approved}\Run")),
            false,
        ),
        (format!(r"HKCU\{run}\RunOnce"), None, true),
        (
            format!(r"HKLM\{run}\Run"),
            Some(format!(r"HKLM\{approved}\Run")),
            false,
        ),
        (format!(r"HKLM\{run}\RunOnce"), None, true),
        (
            r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run".to_string(),
            Some(format!(r"HKLM\{approved}\Run32")),
            false,
        ),
    ];
    for (key, appr, once) in &keys {
        let r = s.values(key);
        let approvals = appr
            .as_ref()
            .and_then(|a| s.values(a).ok())
            .unwrap_or_default();
        it.sources.push(SourceRead {
            location: key.clone(),
            name: "*".into(),
            status: status_of(&r),
            raw: match &r {
                Read::Ok(v) => Some(format!("{} values", v.len())),
                _ => None,
            },
            detail: detail_of(&r, tx),
        });
        if let Read::Ok(vals) = r {
            for (name, v) in vals {
                if name.is_empty() {
                    continue;
                }
                let a = find(&approvals, &name);
                let mut detail = Vec::new();
                if *once {
                    detail.push(tx.t("startup.runonce"));
                }
                if let Some(a) = a {
                    detail.push(tx.f("startup.approved", &[("raw", &a.display())]));
                }
                it.entries.push(Entry {
                    name,
                    value: v
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| v.display()),
                    state: approved_state(a),
                    location: key.clone(),
                    detail: (!detail.is_empty()).then(|| detail.join("; ")),
                    last_used: None,
                });
            }
        }
    }
    for (which, hive) in [
        (StartupFolder::User, "HKCU"),
        (StartupFolder::Common, "HKLM"),
    ] {
        let (path, r) = s.startup_folder(which);
        let approvals = s
            .values(&format!(r"{hive}\{approved}\StartupFolder"))
            .ok()
            .unwrap_or_default();
        it.sources.push(SourceRead {
            location: path.clone(),
            name: "*".into(),
            status: status_of(&r),
            raw: match &r {
                Read::Ok(v) => Some(format!("{} files", v.len())),
                _ => None,
            },
            detail: detail_of(&r, tx),
        });
        if let Read::Ok(files) = r {
            for f in files {
                if f.eq_ignore_ascii_case("desktop.ini") {
                    continue;
                }
                let a = find(&approvals, &f);
                let mut detail = vec![tx.t("startup.folder")];
                if let Some(a) = a {
                    detail.push(tx.f("startup.approved", &[("raw", &a.display())]));
                }
                it.entries.push(Entry {
                    value: format!(r"{path}\{f}"),
                    name: f,
                    state: approved_state(a),
                    location: path.clone(),
                    detail: Some(detail.join("; ")),
                    last_used: None,
                });
            }
        }
    }
    let disabled = it
        .entries
        .iter()
        .filter(|e| e.state == EntryState::Disabled)
        .count();
    it.value = tx.f(
        "startup.value",
        &[
            ("n", &it.entries.len().to_string()),
            ("d", &disabled.to_string()),
        ],
    );
    if all_unreadable(&it.sources) {
        it.state = State::Unavailable;
        it.value = tx.t("unreadable");
    }
    it
}

fn status_of<T>(r: &Read<T>) -> ReadStatus {
    match r {
        Read::Ok(_) => ReadStatus::Read,
        Read::Missing => ReadStatus::Missing,
        Read::Denied => ReadStatus::Denied,
        Read::Error(_) => ReadStatus::Error,
    }
}

fn detail_of<T>(r: &Read<T>, tx: &Tx) -> Option<String> {
    match r {
        Read::Ok(_) => None,
        Read::Missing => Some(tx.t("status.missing")),
        Read::Denied => Some(tx.t("status.denied")),
        Read::Error(e) => Some(e.clone()),
    }
}

pub fn parse_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut cell)),
            (c, _) => cell.push(c),
        }
    }
    out.push(cell);
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub name: String,
    pub next_run: String,
    pub status: String,
}

pub fn parse_tasks(csv: &str) -> Vec<Task> {
    let mut out: Vec<Task> = Vec::new();
    for line in csv.lines() {
        let f = parse_csv_line(line.trim_end_matches('\r'));
        if f.len() < 3 || !f[0].starts_with('\\') {
            continue;
        }
        if out.iter().any(|t| t.name == f[0]) {
            continue;
        }
        out.push(Task {
            name: f[0].clone(),
            next_run: f[1].clone(),
            status: f[2].clone(),
        });
    }
    out
}

pub fn tasks(s: &dyn Source, tx: &Tx) -> Item {
    let mut it = item("tasks", Category::Tasks, tx);
    let r = s.tasks_csv();
    it.sources.push(SourceRead {
        location: "schtasks.exe".into(),
        name: tx.t("tasks.source"),
        status: status_of(&r),
        raw: match &r {
            Read::Ok(t) => Some(format!("{} lines", t.lines().count())),
            _ => None,
        },
        detail: detail_of(&r, tx),
    });
    match r {
        Read::Ok(csv) => {
            let list = parse_tasks(&csv);
            let ms = list
                .iter()
                .filter(|t| t.name.to_ascii_lowercase().starts_with(r"\microsoft\"))
                .count();
            it.state = State::Info;
            it.value = tx.f(
                "tasks.value",
                &[
                    ("n", &list.len().to_string()),
                    ("m", &ms.to_string()),
                    ("o", &(list.len() - ms).to_string()),
                ],
            );
            for t in list
                .into_iter()
                .filter(|t| !t.name.to_ascii_lowercase().starts_with(r"\microsoft\"))
            {
                it.entries.push(Entry {
                    name: t.name,
                    value: t.status,
                    state: EntryState::Listed,
                    location: "schtasks".into(),
                    detail: Some(tx.f("tasks.next", &[("v", &t.next_run)])),
                    last_used: None,
                });
            }
        }
        _ => {
            it.state = State::Unavailable;
            it.value = tx.t("unreadable");
        }
    }
    it
}

pub fn browser_name(prog_id: &str) -> Option<&'static str> {
    let p = prog_id.to_ascii_lowercase();
    let table: &[(&str, &str)] = &[
        ("msedgehtm", "Microsoft Edge"),
        ("msedgebhtml", "Microsoft Edge Beta"),
        ("msedgedhtml", "Microsoft Edge Dev"),
        (
            "appxq0fevzme2pys62n3e0fbqa7peapykr8v",
            "Microsoft Edge (legacy)",
        ),
        ("chromehtml", "Google Chrome"),
        ("chromebhtml", "Google Chrome Beta"),
        ("chromiumhtm", "Chromium"),
        ("firefoxurl", "Mozilla Firefox"),
        ("bravehtml", "Brave"),
        ("operastable", "Opera"),
        ("operagxstable", "Opera GX"),
        ("vivaldihtm", "Vivaldi"),
        ("librewolfhtm", "LibreWolf"),
        ("waterfoxurl", "Waterfox"),
        ("iexplore.assocfile.url", "Internet Explorer"),
        ("ie.http", "Internet Explorer"),
        ("torbrowserurl", "Tor Browser"),
    ];
    table
        .iter()
        .find(|(k, _)| {
            p == *k || p.starts_with(&format!("{k}-")) || p.starts_with(&format!("{k}."))
        })
        .map(|(_, v)| *v)
}

fn prog_id(s: &dyn Source, scheme: &str, tx: &Tx, out: &mut Vec<SourceRead>) -> Option<String> {
    let k = format!(r"{URL_ASSOC}\{scheme}\UserChoice");
    if let Some(v) = read(s, &k, "ProgId", tx, out).and_then(|v| v.as_str().map(str::to_string)) {
        return Some(v);
    }
    let k = format!(r"{URL_ASSOC}\{scheme}\UserChoiceLatest");
    read(s, &k, "ProgId", tx, out).and_then(|v| v.as_str().map(str::to_string))
}

pub fn browser(s: &dyn Source, tx: &Tx) -> Item {
    let mut it = item("browser", Category::Defaults, tx);
    let https = prog_id(s, "https", tx, &mut it.sources);
    let http = prog_id(s, "http", tx, &mut it.sources);
    let name = |p: &str, out: &mut Vec<SourceRead>| -> String {
        if let Some(n) = browser_name(p) {
            return n.to_string();
        }
        let k = format!(r"HKCR\{p}\Application");
        match read(s, &k, "ApplicationName", tx, out).and_then(|v| v.as_str().map(str::to_string)) {
            Some(n) if !n.starts_with('@') && !n.is_empty() => n,
            _ => tx.f("browser.unknown", &[("p", p)]),
        }
    };
    match (https, http) {
        (Some(a), Some(b)) if !a.eq_ignore_ascii_case(&b) => {
            let (na, nb) = (name(&a, &mut it.sources), name(&b, &mut it.sources));
            it.state = State::Info;
            it.value = if na == nb {
                na
            } else {
                tx.f("browser.differs", &[("a", &nb), ("b", &na)])
            };
        }
        (Some(p), _) | (None, Some(p)) => {
            it.state = State::Info;
            it.value = name(&p, &mut it.sources);
        }
        (None, None) if all_unreadable(&it.sources) => {
            it.state = State::Unavailable;
            it.value = tx.t("unreadable");
        }
        (None, None) => {}
    }
    it
}

pub fn preference(s: &dyn Source, set: &Setting, tx: &Tx) -> Item {
    let category = match set.id.as_str() {
        "start_recommendations" => Category::Advertising,
        _ => Category::General,
    };
    let mut it = item(&set.id, category, tx);
    let build = s.value(WINDOWS_VERSION, "CurrentBuildNumber");
    if let Some(why) = unsupported(set, &build, tx) {
        it.state = State::Unavailable;
        it.value = tx.t("chg.unsupported_short");
        it.note = Some(why);
        return it;
    }
    it.setting = Some(set.id.clone());
    let mut managed = None;
    let mut unknown = false;
    let mut noted = false;
    for p in &set.policies {
        let r = s.value(&p.key, &p.name);
        it.sources.push(source(&p.key, &p.name, &r, tx));
        match policy_effect(p, &r) {
            Effect::Managed => {
                managed.get_or_insert((format!("{}\\{}", p.key, p.name), r.ok()));
            }
            Effect::Noted if matches!(r, Read::Ok(_)) => {
                managed.get_or_insert((format!("{}\\{}", p.key, p.name), r.ok()));
                noted = true;
            }
            Effect::Unknown => unknown = true,
            _ => {}
        }
    }
    let user = read(s, &set.key, &set.name, tx, &mut it.sources);
    let v = user.as_ref().and_then(RegValue::as_u32);
    match v {
        Some(x) if x == set.off => {
            it.state = State::Off;
            it.value = tx.t("off");
        }
        Some(x) if x == set.on => {
            it.state = State::On;
            it.value = tx.t("on");
        }
        Some(x) => {
            it.state = State::Info;
            it.value = tx.f("unknown_value", &[("v", &x.to_string())]);
        }
        None if user.is_some() => {
            it.state = State::Info;
            it.value = tx.t("chg.unexpected_short");
        }
        None if all_unreadable(&it.sources) => {
            it.state = State::Unavailable;
            it.value = tx.t("unreadable");
        }
        None => it.value = tx.t("chg.not_set"),
    }
    if let Some((src, raw)) = managed {
        it.state = State::Limited;
        it.value = tx.f("chg.managed_value", &[("v", &it.value)]);
        it.note = Some(tx.f(
            if noted { "chg.noted" } else { "chg.managed" },
            &[
                ("src", &src),
                ("v", &raw.map(|r| r.display()).unwrap_or_default()),
            ],
        ));
    } else if unknown {
        it.note = Some(tx.t("chg.policy_unknown_note"));
    } else if set.policies.is_empty() {
        it.note = Some(tx.t(&format!("{}.no_policy", set.id)));
    }
    it
}

pub fn inventory(s: &dyn Source, tx: &Tx) -> Vec<Item> {
    items(s, tx, true)
}

pub fn settings(s: &dyn Source, tx: &Tx) -> Vec<Item> {
    items(s, tx, false)
}

fn items(s: &dyn Source, tx: &Tx, with_tasks: bool) -> Vec<Item> {
    let mut items = vec![
        telemetry(s, tx),
        diagtrack(s, tx),
        advertising(s, tx),
        tailored(s, tx),
        permission(s, "location", tx),
        permission(s, "webcam", tx),
        permission(s, "microphone", tx),
        activity(s, tx),
        startup(s, tx),
    ];
    if with_tasks {
        items.push(tasks(s, tx));
    }
    items.push(browser(s, tx));
    items.extend(catalog().iter().map(|set| preference(s, set, tx)));
    items
}
