use crate::history::{device_key, uncorrected_errors, DeviceSnapshot, Snapshot};
use crate::{report, Avail, Device, Health, Inventory, SmartAttribute};
use serde::{Deserialize, Serialize};

pub const TREND_DAYS: u64 = 30;
pub const WEAR_NOTICE: f64 = 90.0;
pub const WEAR_LIMIT: f64 = 100.0;

pub const REALLOCATED: u8 = 5;
pub const PENDING: u8 = 197;
pub const OFFLINE_UNCORRECTABLE: u8 = 198;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    NotAssessable,
    Good,
    Watch,
    Act,
}

impl Level {
    pub fn id(self) -> &'static str {
        match self {
            Level::NotAssessable => "not_assessable",
            Level::Good => "good",
            Level::Watch => "watch",
            Level::Act => "act",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Level::NotAssessable => "Not assessable",
            Level::Good => "Good",
            Level::Watch => "Watch",
            Level::Act => "Act now",
        }
    }
    pub fn summary(self) -> &'static str {
        match self {
            Level::NotAssessable => {
                "The values needed for an assessment cannot be read, so nothing can be said about this drive."
            }
            Level::Good => "The values the drive reports show no problem.",
            Level::Watch => "Some values the drive reports need watching.",
            Level::Act => "The drive reports a problem that needs action now.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Replace,
    Cool,
    Observe,
    KeepBackup,
}

impl Action {
    pub fn id(self) -> &'static str {
        match self {
            Action::Replace => "replace",
            Action::Cool => "cool",
            Action::Observe => "observe",
            Action::KeepBackup => "keep_backup",
        }
    }
    pub fn text(self) -> &'static str {
        match self {
            Action::Replace => "Back up your data soon and plan to replace the drive.",
            Action::Cool => "Let the drive cool down and check the airflow or fan.",
            Action::Observe => {
                "Make sure your backup is up to date and check the drive again in a few days."
            }
            Action::KeepBackup => {
                "Keep an up-to-date backup; OpenDisk cannot warn you about this drive."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trend {
    Rising,
    Steady,
    NoHistory,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttributeRef {
    pub id: u8,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub rule: String,
    pub level: Level,
    pub value: Option<f64>,
    pub limit: Option<f64>,
    pub from: Option<f64>,
    pub since: Option<u64>,
    pub trend: Option<Trend>,
    pub attribute: Option<AttributeRef>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unread {
    pub subject: String,
    pub needed: bool,
    pub code: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assessment {
    pub level: Level,
    pub findings: Vec<Finding>,
    pub actions: Vec<Action>,
    pub unread: Vec<Unread>,
}

#[derive(Debug, Clone, Default)]
struct Hit {
    value: Option<f64>,
    limit: Option<f64>,
    from: Option<f64>,
    since: Option<u64>,
    trend: Option<Trend>,
    attribute: Option<AttributeRef>,
}

struct Ctx<'a> {
    h: &'a Health,
    now: u64,
    past: Vec<(u64, &'a DeviceSnapshot)>,
}

pub struct Rule {
    pub id: &'static str,
    pub level: Level,
    pub action: Action,
    pub when: &'static str,
    pub text: &'static str,
    pub source: &'static str,
    check: fn(&Ctx) -> Vec<Hit>,
}

const NVME: &str =
    "NVM Express Base Specification, SMART / Health Information log (02h), Critical Warning";
const NVME_SPARE: &str = "NVM Express Base Specification, SMART / Health Information log (02h), Available Spare and Available Spare Threshold";
const NVME_USED: &str =
    "NVM Express Base Specification, SMART / Health Information log (02h), Percentage Used";
const NVME_MEDIA: &str = "NVM Express Base Specification, SMART / Health Information log (02h), Media and Data Integrity Errors";
const FAST07: &str =
    "Pinheiro, Weber, Barroso: Failure Trends in a Large Disk Drive Population, USENIX FAST 2007";
const SFF: &str = "SFF-8035i, attribute value and threshold, pre-failure and advisory attributes";
const TEMP: &str = "Limit reported by the drive (NVMe WCTEMP / CCTEMP, ATA SCT, Windows storage temperature property)";
const MS: &str = "Microsoft, MSFT_PhysicalDisk, HealthStatus";
const COUNTERS: &str =
    "SCSI Primary Commands, error counter log pages; Microsoft, MSFT_StorageReliabilityCounter";

pub const RULES: &[Rule] = &[
    Rule {
        id: "nvme_spare",
        level: Level::Act,
        action: Action::Replace,
        when: "NVMe critical warning bit 0 is set",
        text: "The drive warns that its spare memory is running out.",
        source: NVME,
        check: |c| bit(c, 0),
    },
    Rule {
        id: "nvme_temperature",
        level: Level::Watch,
        action: Action::Cool,
        when: "NVMe critical warning bit 1 is set",
        text: "The drive warns that its temperature is outside its limits.",
        source: NVME,
        check: |c| bit(c, 1),
    },
    Rule {
        id: "nvme_reliability",
        level: Level::Act,
        action: Action::Replace,
        when: "NVMe critical warning bit 2 is set",
        text: "The drive warns that it is no longer reliable because of errors.",
        source: NVME,
        check: |c| bit(c, 2),
    },
    Rule {
        id: "nvme_read_only",
        level: Level::Act,
        action: Action::Replace,
        when: "NVMe critical warning bit 3 is set",
        text: "The drive has switched to read-only and accepts no new data.",
        source: NVME,
        check: |c| bit(c, 3),
    },
    Rule {
        id: "nvme_backup",
        level: Level::Act,
        action: Action::Replace,
        when: "NVMe critical warning bit 4 is set",
        text: "The drive's protection against power loss has failed.",
        source: NVME,
        check: |c| bit(c, 4),
    },
    Rule {
        id: "nvme_pmr",
        level: Level::Watch,
        action: Action::Observe,
        when: "NVMe critical warning bit 5 is set",
        text: "The drive warns that its persistent memory region is read-only or unreliable.",
        source: NVME,
        check: |c| bit(c, 5),
    },
    Rule {
        id: "nvme_other",
        level: Level::Watch,
        action: Action::Observe,
        when: "NVMe critical warning bit 6 or 7 is set (reserved in the specification)",
        text: "The drive reports a warning that OpenDisk does not know.",
        source: NVME,
        check: |c| hit(warning(c).is_some_and(|w| w & !KNOWN_BITS != 0)),
    },
    Rule {
        id: "spare_below",
        level: Level::Act,
        action: Action::Replace,
        when: "available spare is below the drive's own threshold",
        text: "Only {value} % spare memory is left; the drive's own limit is {limit} %.",
        source: NVME_SPARE,
        check: |c| {
            let n = &c.h.nvme;
            match (n.available_spare.value(), n.available_spare_threshold.value()) {
                (Some(v), Some(t)) if v < t => vec![with_limit((*v).into(), (*t).into())],
                _ => vec![],
            }
        },
    },
    Rule {
        id: "wear_90",
        level: Level::Watch,
        action: Action::Observe,
        when: "percentage used is 90 or more and below 100",
        text: "{value} % of the planned lifetime for writing is used.",
        source: "Early notice chosen by OpenDisk; the value is the drive's own Percentage Used",
        check: |c| wear(c, |v| (WEAR_NOTICE..WEAR_LIMIT).contains(&v)),
    },
    Rule {
        id: "wear_100",
        level: Level::Act,
        action: Action::Replace,
        when: "percentage used is 100 or more",
        text: "The planned lifetime for writing is used up ({value} %). The drive can keep working, but it is past the manufacturer's estimate.",
        source: NVME_USED,
        check: |c| wear(c, |v| v >= WEAR_LIMIT),
    },
    Rule {
        id: "media_errors",
        level: Level::Watch,
        action: Action::Observe,
        when: "media errors above 0, not risen",
        text: "Data errors counted by the drive: {value}.",
        source: NVME_MEDIA,
        check: |c| counter(c, media(c), |d| d.media_errors, false),
    },
    Rule {
        id: "media_errors_rising",
        level: Level::Act,
        action: Action::Replace,
        when: "media errors above 0 and risen",
        text: "Data errors on the drive are increasing: {from} on {since}, now {value}.",
        source: NVME_MEDIA,
        check: |c| counter(c, media(c), |d| d.media_errors, true),
    },
    Rule {
        id: "status_failed",
        level: Level::Act,
        action: Action::Replace,
        when: "SMART overall self-assessment failed (left out when smartctl only repeats a known NVMe warning bit)",
        text: "The drive's own overall check says \"failed\".",
        source: "ATA/ATAPI Command Set, SMART RETURN STATUS; SCSI informational exceptions; read through smartctl",
        check: |c| hit(status(c.h) == Some("failed") && !repeats_bits(c)),
    },
    Rule {
        id: "windows_warning",
        level: Level::Watch,
        action: Action::Observe,
        when: "Windows health status is Warning",
        text: "Windows reports a warning for this drive.",
        source: MS,
        check: |c| hit(status(c.h) == Some("warning")),
    },
    Rule {
        id: "windows_unhealthy",
        level: Level::Act,
        action: Action::Replace,
        when: "Windows health status is Unhealthy",
        text: "Windows reports this drive as unhealthy.",
        source: MS,
        check: |c| hit(status(c.h) == Some("unhealthy")),
    },
    Rule {
        id: "reallocated",
        level: Level::Watch,
        action: Action::Observe,
        when: "SMART 5 raw value above 0, not risen",
        text: "Damaged sectors that the drive replaced with spare ones: {value}.",
        source: FAST07,
        check: |c| counter(c, raw(c.h, REALLOCATED), |d| d.reallocated_sectors, false),
    },
    Rule {
        id: "reallocated_rising",
        level: Level::Act,
        action: Action::Replace,
        when: "SMART 5 raw value above 0 and risen",
        text: "The number of damaged sectors that were replaced is increasing: {from} on {since}, now {value}.",
        source: FAST07,
        check: |c| counter(c, raw(c.h, REALLOCATED), |d| d.reallocated_sectors, true),
    },
    Rule {
        id: "pending",
        level: Level::Watch,
        action: Action::Observe,
        when: "SMART 197 raw value above 0, not risen",
        text: "Sectors that are hard to read and wait to be checked: {value}.",
        source: FAST07,
        check: |c| counter(c, raw(c.h, PENDING), |d| d.pending_sectors, false),
    },
    Rule {
        id: "pending_rising",
        level: Level::Act,
        action: Action::Replace,
        when: "SMART 197 raw value above 0 and risen",
        text: "The number of sectors that are hard to read is increasing: {from} on {since}, now {value}.",
        source: FAST07,
        check: |c| counter(c, raw(c.h, PENDING), |d| d.pending_sectors, true),
    },
    Rule {
        id: "offline",
        level: Level::Watch,
        action: Action::Observe,
        when: "SMART 198 raw value above 0, not risen",
        text: "Sectors that the drive can no longer read: {value}.",
        source: FAST07,
        check: |c| {
            counter(c, raw(c.h, OFFLINE_UNCORRECTABLE), |d| d.offline_uncorrectable, false)
        },
    },
    Rule {
        id: "offline_rising",
        level: Level::Act,
        action: Action::Replace,
        when: "SMART 198 raw value above 0 and risen",
        text: "The number of unreadable sectors is increasing: {from} on {since}, now {value}.",
        source: FAST07,
        check: |c| {
            counter(c, raw(c.h, OFFLINE_UNCORRECTABLE), |d| d.offline_uncorrectable, true)
        },
    },
    Rule {
        id: "uncorrected",
        level: Level::Watch,
        action: Action::Observe,
        when: "uncorrected read and write errors above 0, not risen",
        text: "Read or write errors that the drive could not correct: {value}.",
        source: COUNTERS,
        check: |c| counter(c, uncorrected_errors(c.h), |d| d.uncorrected_errors, false),
    },
    Rule {
        id: "uncorrected_rising",
        level: Level::Act,
        action: Action::Replace,
        when: "uncorrected read and write errors above 0 and risen",
        text: "Read or write errors that the drive could not correct are increasing: {from} on {since}, now {value}.",
        source: COUNTERS,
        check: |c| counter(c, uncorrected_errors(c.h), |d| d.uncorrected_errors, true),
    },
    Rule {
        id: "attribute_prefail",
        level: Level::Act,
        action: Action::Replace,
        when: "a pre-failure SMART attribute is at or below its threshold (threshold 0 never triggers)",
        text: "The value \"{attribute}\" has fallen to {value}; the manufacturer's limit is {limit}. The drive may fail soon.",
        source: SFF,
        check: |c| attributes(c.h, true),
    },
    Rule {
        id: "attribute_old_age",
        level: Level::Watch,
        action: Action::Observe,
        when: "another SMART attribute is at or below its threshold (threshold 0 never triggers)",
        text: "The value \"{attribute}\" has fallen to {value}; the manufacturer's limit is {limit}. This points to age or heavy use.",
        source: SFF,
        check: |c| attributes(c.h, false),
    },
    Rule {
        id: "temperature_warning",
        level: Level::Watch,
        action: Action::Cool,
        when: "temperature at or above the drive's warning limit and below its critical limit",
        text: "The drive is too warm: {value} °C, its warning limit is {limit} °C.",
        source: TEMP,
        check: |c| match (temperature(c.h), critical(c.h)) {
            (Some(t), Some(max)) if t >= max => vec![],
            (Some(t), _) => match c.h.warning_temperature_c.value() {
                Some(w) if t >= *w => vec![with_limit(t, *w)],
                _ => vec![],
            },
            _ => vec![],
        },
    },
    Rule {
        id: "temperature_critical",
        level: Level::Act,
        action: Action::Cool,
        when: "temperature at or above the drive's critical limit",
        text: "The drive is much too hot: {value} °C, its critical limit is {limit} °C.",
        source: TEMP,
        check: |c| match (temperature(c.h), critical(c.h)) {
            (Some(t), Some(max)) if t >= max => vec![with_limit(t, max)],
            _ => vec![],
        },
    },
];

const KNOWN_BITS: u8 = 0b0011_1111;

fn hit(yes: bool) -> Vec<Hit> {
    if yes {
        vec![Hit::default()]
    } else {
        vec![]
    }
}

fn with_limit(value: f64, limit: f64) -> Hit {
    Hit {
        value: Some(value),
        limit: Some(limit),
        ..Hit::default()
    }
}

fn warning(c: &Ctx) -> Option<u8> {
    c.h.nvme.critical_warning.value().copied()
}

fn bit(c: &Ctx, n: u8) -> Vec<Hit> {
    hit(warning(c).is_some_and(|w| (w >> n) & 1 == 1))
}

fn repeats_bits(c: &Ctx) -> bool {
    warning(c).is_some_and(|w| w & KNOWN_BITS != 0)
}

fn status(h: &Health) -> Option<&str> {
    h.reported_status.value().map(|s| s.status.as_str())
}

fn temperature(h: &Health) -> Option<f64> {
    h.temperature_c.value().copied()
}

fn critical(h: &Health) -> Option<f64> {
    h.critical_temperature_c.value().copied()
}

fn media(c: &Ctx) -> Option<u64> {
    c.h.nvme.media_errors.value().copied()
}

fn wear(c: &Ctx, in_range: impl Fn(f64) -> bool) -> Vec<Hit> {
    let v =
        c.h.nvme
            .percentage_used
            .value()
            .or(c.h.wear_percent.value());
    match v.map(|v| f64::from(*v)) {
        Some(v) if in_range(v) => vec![Hit {
            value: Some(v),
            ..Hit::default()
        }],
        _ => vec![],
    }
}

pub fn raw(h: &Health, id: u8) -> Option<u64> {
    h.smart.value()?.iter().find(|a| a.id == id).map(|a| a.raw)
}

fn below(a: &SmartAttribute) -> Option<u8> {
    a.threshold
        .value()
        .copied()
        .filter(|t| *t > 0 && a.current <= *t)
}

fn attributes(h: &Health, prefailure: bool) -> Vec<Hit> {
    h.smart
        .value()
        .into_iter()
        .flatten()
        .filter(|a| a.prefailure == prefailure)
        .filter_map(|a| {
            let t = below(a)?;
            Some(Hit {
                attribute: Some(AttributeRef {
                    id: a.id,
                    name: a.name.clone(),
                }),
                ..with_limit(a.current.into(), t.into())
            })
        })
        .collect()
}

fn baseline(c: &Ctx, pick: fn(&DeviceSnapshot) -> Option<u64>) -> Option<(u64, u64)> {
    let from = c.now.saturating_sub(TREND_DAYS * 86_400);
    let known = || c.past.iter().filter_map(|(at, d)| Some((*at, pick(d)?)));
    known()
        .filter(|(at, _)| *at >= from)
        .min_by_key(|(at, _)| *at)
        .or_else(|| known().max_by_key(|(at, _)| *at))
}

fn counter(
    c: &Ctx,
    value: Option<u64>,
    pick: fn(&DeviceSnapshot) -> Option<u64>,
    rising: bool,
) -> Vec<Hit> {
    let Some(v) = value.filter(|v| *v > 0) else {
        return vec![];
    };
    let base = baseline(c, pick);
    let trend = match base {
        None => Trend::NoHistory,
        Some((_, old)) if v > old => Trend::Rising,
        Some(_) => Trend::Steady,
    };
    if (trend == Trend::Rising) != rising {
        return vec![];
    }
    vec![Hit {
        value: Some(v as f64),
        from: base.map(|b| b.1 as f64),
        since: base.map(|b| b.0),
        trend: Some(trend),
        ..Hit::default()
    }]
}

fn number(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

fn day(at: u64) -> String {
    report::utc(at).chars().take(10).collect()
}

fn finding(r: &Rule, h: Hit) -> Finding {
    let mut text = r.text.to_string();
    for (key, v) in [
        ("{value}", h.value),
        ("{limit}", h.limit),
        ("{from}", h.from),
    ] {
        if let Some(v) = v {
            text = text.replace(key, &number(v));
        }
    }
    if let Some(at) = h.since {
        text = text.replace("{since}", &day(at));
    }
    match (h.trend, h.since) {
        (Some(Trend::Steady), Some(at)) => {
            text.push_str(&format!(" It has not risen since {}.", day(at)));
        }
        (Some(Trend::NoHistory), _) => {
            text.push_str(" Without earlier readings OpenDisk cannot tell whether it is rising.");
        }
        _ => {}
    }
    if let Some(a) = &h.attribute {
        text = text.replace("{attribute}", &a.name);
    }
    Finding {
        rule: r.id.into(),
        level: r.level,
        value: h.value,
        limit: h.limit,
        from: h.from,
        since: h.since,
        trend: h.trend,
        attribute: h.attribute,
        text,
    }
}

fn note<T>(out: &mut Vec<Unread>, subject: &str, needed: bool, a: &Avail<T>) {
    if let Avail::Unavailable { reason, code } = a {
        out.push(Unread {
            subject: subject.into(),
            needed,
            code: code.clone().unwrap_or_default(),
            reason: reason.clone(),
        });
    }
}

fn is_nvme(d: &Device) -> bool {
    let n = &d.health.nvme;
    d.transport.value().map(String::as_str) == Some("nvme")
        || n.critical_warning.is_available()
        || n.percentage_used.is_available()
        || n.media_errors.is_available()
}

fn unread(d: &Device) -> Vec<Unread> {
    let h = &d.health;
    let n = &h.nvme;
    let mut out = vec![];
    let confirmed = matches!(status(h), Some("passed" | "healthy"));
    if is_nvme(d) {
        note(&mut out, "warning_bits", true, &n.critical_warning);
        note(&mut out, "spare", true, &n.available_spare);
        note(
            &mut out,
            "spare_threshold",
            true,
            &n.available_spare_threshold,
        );
        note(&mut out, "percentage_used", true, &n.percentage_used);
        note(&mut out, "media_errors", true, &n.media_errors);
    } else if let Some(list) = h.smart.value() {
        let missing: Avail<()> = Avail::coded("not_reported", "not reported by the drive");
        let limits = list
            .iter()
            .any(|a| a.threshold.value().is_some_and(|t| *t > 0));
        if !limits {
            note(&mut out, "thresholds", !confirmed, &missing);
        }
        for (subject, id) in [
            ("reallocated", REALLOCATED),
            ("pending", PENDING),
            ("offline", OFFLINE_UNCORRECTABLE),
        ] {
            if raw(h, id).is_none() {
                note(&mut out, subject, false, &missing);
            }
        }
        note(&mut out, "self_assessment", false, &h.reported_status);
    } else {
        let counted =
            h.errors.read_uncorrected.is_available() && h.errors.write_uncorrected.is_available();
        note(&mut out, "smart", !(confirmed && counted), &h.smart);
        note(&mut out, "self_assessment", true, &h.reported_status);
    }
    if temperature(h).is_none() {
        note(&mut out, "temperature", false, &h.temperature_c);
    } else if critical(h).is_none() && !h.warning_temperature_c.is_available() {
        note(
            &mut out,
            "temperature_limits",
            false,
            &h.warning_temperature_c,
        );
    }
    out
}

pub fn assess(d: &Device, source: &str, now: u64, history: &[Snapshot]) -> Assessment {
    let key = device_key(d);
    let ctx = Ctx {
        h: &d.health,
        now,
        past: history
            .iter()
            .filter(|s| s.source == source && s.at <= now)
            .filter_map(|s| Some((s.at, s.devices.iter().find(|x| x.key == key)?)))
            .collect(),
    };
    let mut found: Vec<(Action, Finding)> = RULES
        .iter()
        .flat_map(|r| {
            (r.check)(&ctx)
                .into_iter()
                .map(move |h| (r.action, finding(r, h)))
        })
        .collect();
    found.sort_by_key(|(_, f)| std::cmp::Reverse(f.level));
    let unread = unread(d);
    let level = match found.first() {
        Some((_, f)) => f.level,
        None if unread.iter().any(|u| u.needed) => Level::NotAssessable,
        None => Level::Good,
    };
    let mut actions: Vec<Action> = vec![];
    for (a, _) in &found {
        if !actions.contains(a) {
            actions.push(*a);
        }
    }
    if actions.contains(&Action::Replace) {
        actions.retain(|a| *a != Action::Observe);
    }
    if level == Level::NotAssessable {
        actions.push(Action::KeepBackup);
    }
    Assessment {
        level,
        findings: found.into_iter().map(|(_, f)| f).collect(),
        actions,
        unread,
    }
}

pub fn apply(inv: &mut Inventory, history: &[Snapshot]) {
    let (source, now) = (inv.source.clone(), inv.collected);
    if let Avail::Available { value } = &mut inv.devices {
        for d in value {
            d.assessment = Some(assess(d, &source, now, history));
        }
    }
}

pub fn subject_label(id: &str) -> &str {
    match id {
        "warning_bits" => "NVMe critical warning",
        "spare" => "Available spare",
        "spare_threshold" => "Available spare threshold",
        "percentage_used" => "Percentage used",
        "media_errors" => "Media errors",
        "thresholds" => "SMART thresholds",
        "reallocated" => "Reallocated sectors",
        "pending" => "Pending sectors",
        "offline" => "Offline uncorrectable sectors",
        "self_assessment" => "Overall self-assessment",
        "smart" => "SMART data",
        "temperature" => "Temperature",
        "temperature_limits" => "Temperature limits",
        other => other,
    }
}
