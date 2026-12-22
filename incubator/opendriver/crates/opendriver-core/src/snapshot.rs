use crate::export::{civil, csv_line, stamp, status, write_new};
use crate::model::{fnv, Device, Inventory, Origin, Platform, Status};
use crate::text::{self, Lang};
use crate::{collect, linux_roots_from_env, Mode};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "opendriver-snapshot";
pub const VERSION: u32 = 1;
pub const LIMIT: usize = 50;
pub const MAX_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_DEVICES: usize = 20_000;
pub const NOW: &str = "now";
const MAX_LISTED: usize = 200;
const MAX_TEXT: usize = 1024;
const MAX_TIME: i64 = 253_402_300_799;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Auto,
    Manual,
}

impl Kind {
    fn code(self) -> &'static str {
        match self {
            Kind::Auto => "auto",
            Kind::Manual => "manual",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct SnapDevice {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inf: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem_code: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub format: String,
    pub version: u32,
    pub kind: Kind,
    pub created_at: i64,
    pub platform: Option<Platform>,
    pub origin: Origin,
    pub store: String,
    pub source: String,
    pub errors: Vec<String>,
    pub devices: Vec<SnapDevice>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Unreadable {
    pub reason: &'static str,
    pub detail: String,
}

fn bad(reason: &'static str, detail: impl ToString) -> Unreadable {
    Unreadable {
        reason,
        detail: detail.to_string(),
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub created_at: i64,
    pub devices: Option<usize>,
    pub errors: usize,
    pub unreadable: Option<Unreadable>,
}

fn cut(s: &str) -> String {
    s.chars().take(MAX_TEXT).collect()
}

fn snap_device(d: &Device) -> SnapDevice {
    let o = |x: &Option<String>| x.as_deref().map(cut);
    SnapDevice {
        id: cut(&d.id),
        name: cut(&d.name),
        class: o(&d.class),
        driver: o(&d.driver),
        provider: o(&d.provider),
        version: o(&d.version),
        date: o(&d.date),
        inf: o(&d.inf),
        signer: o(&d.signer),
        signed: d.signed,
        status: d.status,
        problem_code: d.problem.as_ref().map(|p| p.code),
        hw: o(&d.track.hw),
        serial_hash: o(&d.track.serial),
        location: o(&d.track.location),
    }
}

pub fn take(inv: &Inventory, store: &str, kind: Kind) -> Snapshot {
    Snapshot {
        format: FORMAT.into(),
        version: VERSION,
        kind,
        created_at: inv.collected_at,
        platform: inv.platform,
        origin: inv.origin,
        store: store.into(),
        source: cut(&inv.source),
        errors: inv.errors.iter().take(20).map(|e| cut(e)).collect(),
        devices: inv.devices.iter().map(snap_device).collect(),
    }
}

pub fn store(mode: &Mode) -> String {
    let named = |k: &str, p: &str| format!("{k}-{:016x}", fnv(p));
    match mode {
        Mode::Example => "example".into(),
        Mode::Fixture(p) => named("file", &p.to_string_lossy()),
        Mode::Live => {
            let (roots, fixture) = linux_roots_from_env(Lang::En);
            if cfg!(target_os = "linux") && fixture.is_some() {
                named("sysfs", &roots.sys.to_string_lossy())
            } else {
                "live".into()
            }
        }
    }
}

pub fn folder(data: &Path, store: &str) -> PathBuf {
    data.join("snapshots").join(store)
}

fn secs(stamp: &str) -> Option<i64> {
    let b = stamp.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if b.len() != 15 || b[8] != b'-' || !digits(0..8) || !digits(9..15) {
        return None;
    }
    let n = |r: std::ops::Range<usize>| stamp[r].parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(4..6)?, n(6..8)?);
    let (h, mi, s) = (n(9..11)?, n(11..13)?, n(13..15)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 59 {
        return None;
    }
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60 + s)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Name {
    id: String,
    order: (i64, u32),
    kind: Kind,
}

fn parse_id(id: &str) -> Option<Name> {
    let (rest, kind) = match id.strip_suffix("-auto") {
        Some(r) => (r, Kind::Auto),
        None => (id.strip_suffix("-manual")?, Kind::Manual),
    };
    let time = secs(rest.get(..15)?)?;
    let n = match rest.get(15..)? {
        "" => 1,
        more => {
            let digits = more.strip_prefix('-')?;
            if digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            digits.parse().ok()?
        }
    };
    Some(Name {
        id: id.into(),
        order: (time, n),
        kind,
    })
}

fn names(dir: &Path) -> Result<Vec<Name>, String> {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", dir.display())),
    };
    let mut out: Vec<Name> = rd
        .filter_map(Result::ok)
        .filter_map(|e| parse_id(e.file_name().to_str()?.strip_suffix(".json")?))
        .collect();
    out.sort_by_key(|n| n.order);
    Ok(out)
}

fn file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

pub fn load(dir: &Path, store: &str, id: &str) -> Result<Snapshot, Unreadable> {
    #[derive(Deserialize)]
    struct Head {
        format: String,
        version: u32,
    }
    parse_id(id).ok_or_else(|| bad("damaged", "invalid name"))?;
    let p = file(dir, id);
    let meta = std::fs::symlink_metadata(&p).map_err(|e| bad("io", e))?;
    if !meta.is_file() {
        return Err(bad("io", "not a regular file"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&p)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| bad("io", e))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(bad("too_large", format!("more than {MAX_BYTES} bytes")));
    }
    let head: Head = serde_json::from_slice(&bytes).map_err(|e| bad("damaged", e))?;
    if head.format != FORMAT {
        return Err(bad("damaged", "not an OpenDriver snapshot"));
    }
    if head.version > VERSION {
        return Err(bad("newer", format!("version {}", head.version)));
    }
    let s: Snapshot = serde_json::from_slice(&bytes).map_err(|e| bad("damaged", e))?;
    if s.store != store {
        return Err(bad("other_source", &s.store));
    }
    if s.devices.len() > MAX_DEVICES || !(0..=MAX_TIME).contains(&s.created_at) {
        return Err(bad("damaged", "values out of range"));
    }
    Ok(s)
}

fn entry(name: &Name, r: Result<Snapshot, Unreadable>) -> Entry {
    let (kind, created_at, devices, errors, unreadable) = match r {
        Ok(s) => (
            s.kind,
            s.created_at,
            Some(s.devices.len()),
            s.errors.len(),
            None,
        ),
        Err(u) => (name.kind, name.order.0, None, 0, Some(u)),
    };
    Entry {
        id: name.id.clone(),
        kind,
        created_at,
        devices,
        errors,
        unreadable,
    }
}

pub fn list(dir: &Path, store: &str) -> Result<Vec<Entry>, String> {
    Ok(names(dir)?
        .iter()
        .rev()
        .take(MAX_LISTED)
        .map(|n| entry(n, load(dir, store, &n.id)))
        .collect())
}

fn droppable(dir: &Path, store: &str, n: &Name) -> bool {
    n.kind == Kind::Auto && !load(dir, store, &n.id).is_ok_and(|s| s.kind == Kind::Manual)
}

pub enum SaveError {
    Full,
    Failed(String),
}

pub fn save(dir: &Path, snap: &Snapshot) -> Result<Entry, SaveError> {
    let fail = SaveError::Failed;
    if snap.devices.len() > MAX_DEVICES {
        return Err(fail(format!("more than {MAX_DEVICES} devices")));
    }
    let content = serde_json::to_string(snap).map_err(|e| fail(e.to_string()))?;
    if content.len() as u64 > MAX_BYTES {
        return Err(fail(format!("snapshot is larger than {MAX_BYTES} bytes")));
    }
    let present = names(dir).map_err(fail)?;
    if present.len() >= LIMIT {
        let kept = present
            .iter()
            .filter(|n| !droppable(dir, &snap.store, n))
            .count();
        if kept >= LIMIT {
            return Err(SaveError::Full);
        }
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| fail(format!("cannot create {}: {e}", dir.display())))?;
    let time = stamp(snap.created_at);
    let used: HashSet<(i64, u32)> = present.iter().map(|n| n.order).collect();
    let id = (1..=9999)
        .find(|n| secs(&time).is_some_and(|t| !used.contains(&(t, *n))))
        .map(|n| match n {
            1 => format!("{time}-{}", snap.kind.code()),
            n => format!("{time}-{n}-{}", snap.kind.code()),
        })
        .ok_or_else(|| fail(format!("no free name for {time}")))?;
    write_new(&file(dir, &id), &content, false).map_err(fail)?;
    prune(dir, &snap.store, &id).map_err(fail)?;
    let name = parse_id(&id).ok_or_else(|| fail(format!("invalid name: {id}")))?;
    Ok(entry(&name, load(dir, &snap.store, &id)))
}

fn prune(dir: &Path, store: &str, keep: &str) -> Result<(), String> {
    let all = names(dir)?;
    let mut over = all.len().saturating_sub(LIMIT);
    for n in &all {
        if over == 0 {
            break;
        }
        if n.id != keep && droppable(dir, store, n) {
            let p = file(dir, &n.id);
            std::fs::remove_file(&p).map_err(|e| format!("cannot remove {}: {e}", p.display()))?;
            over -= 1;
        }
    }
    Ok(())
}

pub fn discard(dir: &Path, id: &str) -> Result<(), String> {
    parse_id(id).ok_or_else(|| format!("invalid snapshot: {id}"))?;
    let p = file(dir, id);
    std::fs::remove_file(&p).map_err(|e| format!("cannot remove {}: {e}", p.display()))
}

pub fn create(data: &Path, mode: &Mode, lang: Lang) -> Result<Entry, String> {
    let store = store(mode);
    let inv = collect(mode, lang)?;
    if inv.devices.is_empty() {
        return Err(text::snapshot_empty(lang));
    }
    save(&folder(data, &store), &take(&inv, &store, Kind::Manual)).map_err(|e| match e {
        SaveError::Full => text::snapshot_full(lang, LIMIT),
        SaveError::Failed(e) => e,
    })
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct AutoResult {
    pub state: &'static str,
    pub error: Option<String>,
}

pub fn auto(data: &Path, mode: &Mode, inv: &Inventory) -> AutoResult {
    let state = |state| AutoResult { state, error: None };
    let partial = inv.platform == Some(Platform::Windows) && !inv.errors.is_empty();
    if inv.devices.is_empty() || partial {
        return state("incomplete");
    }
    let store = store(mode);
    let dir = folder(data, &store);
    let snap = take(inv, &store, Kind::Auto);
    let newest = match names(&dir) {
        Ok(n) => n
            .iter()
            .rev()
            .take(MAX_LISTED)
            .find_map(|n| load(&dir, &store, &n.id).ok()),
        Err(e) => {
            return AutoResult {
                state: "failed",
                error: Some(e),
            }
        }
    };
    if newest.is_some_and(|n| {
        n.platform == snap.platform && changes(&n.devices, &snap.devices, Lang::En).is_empty()
    }) {
        return state("unchanged");
    }
    match save(&dir, &snap) {
        Ok(_) => state("saved"),
        Err(SaveError::Full) => state("full"),
        Err(SaveError::Failed(e)) => AutoResult {
            state: "failed",
            error: Some(e),
        },
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Added,
    Removed,
    Moved,
    Driver,
    Status,
    Signature,
}

impl What {
    fn code(self) -> &'static str {
        match self {
            What::Added => "added",
            What::Removed => "removed",
            What::Moved => "moved",
            What::Driver => "driver",
            What::Status => "status",
            What::Signature => "signature",
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FieldChange {
    pub what: What,
    pub field: &'static str,
    pub old: Option<String>,
    pub new: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub key: String,
    pub id: String,
    pub previous_id: Option<String>,
    pub name: String,
    pub class: Option<String>,
    pub what: Vec<What>,
    pub fields: Vec<FieldChange>,
}

type Value = (What, &'static str, Option<String>);

fn values(d: &SnapDevice, lang: Lang) -> Vec<Value> {
    let yes_no = |b: bool| if b { "yes" } else { "no" }.to_string();
    vec![
        (
            What::Status,
            "status",
            d.status
                .filter(|s| *s != Status::Unknown)
                .map(|s| status(Some(s)).to_string()),
        ),
        (
            What::Status,
            "problem_code",
            d.problem_code
                .map(|c| format!("{c}: {}", text::problem_meaning(c, lang))),
        ),
        (What::Driver, "driver", d.driver.clone()),
        (What::Driver, "provider", d.provider.clone()),
        (What::Driver, "version", d.version.clone()),
        (What::Driver, "date", d.date.clone()),
        (What::Driver, "inf", d.inf.clone()),
        (What::Signature, "signed", d.signed.map(yes_no)),
        (What::Signature, "signer", d.signer.clone()),
    ]
}

fn usb_port(d: &SnapDevice) -> Option<u32> {
    let mut parts = d.id.split('\\');
    let bus = parts.next()?;
    let instance = parts.nth(1)?;
    if !bus.eq_ignore_ascii_case("USB") || instance.as_bytes().get(1) == Some(&b'&') {
        return None;
    }
    let port = d.location.as_deref()?.strip_prefix("Port_#")?;
    port.split('.').next()?.parse().ok()
}

fn differs(a: &Option<String>, b: &Option<String>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a != b)
}

fn identity(d: &SnapDevice) -> Option<(&str, &str)> {
    Some((d.hw.as_deref()?, d.serial_hash.as_deref()?))
}

fn by_identity(devices: &[&SnapDevice]) -> HashMap<(String, String), Option<usize>> {
    let mut m = HashMap::new();
    for (i, d) in devices.iter().enumerate() {
        if let Some((h, s)) = identity(d) {
            m.entry((h.to_string(), s.to_string()))
                .and_modify(|e| *e = None)
                .or_insert(Some(i));
        }
    }
    m
}

fn unique(devices: &[SnapDevice]) -> (Vec<&SnapDevice>, HashMap<String, usize>) {
    let mut out = Vec::with_capacity(devices.len());
    let mut index = HashMap::with_capacity(devices.len());
    for d in devices {
        index.entry(d.id.to_ascii_lowercase()).or_insert_with(|| {
            out.push(d);
            out.len() - 1
        });
    }
    (out, index)
}

fn single(d: &SnapDevice, what: What, lang: Lang) -> Change {
    let fields = values(d, lang)
        .into_iter()
        .filter(|(_, _, v)| v.is_some())
        .map(|(_, field, v)| {
            let (old, new) = if what == What::Added {
                (None, v)
            } else {
                (v, None)
            };
            FieldChange {
                what,
                field,
                old,
                new,
            }
        })
        .collect();
    Change {
        key: format!("{}:{}", what.code(), d.id),
        id: d.id.clone(),
        previous_id: None,
        name: d.name.clone(),
        class: d.class.clone(),
        what: vec![what],
        fields,
    }
}

fn pair(a: &SnapDevice, b: &SnapDevice, lang: Lang) -> Option<Change> {
    let other_id = !a.id.eq_ignore_ascii_case(&b.id);
    let ports = usb_port(a).zip(usb_port(b));
    let mut fields = Vec::new();
    if other_id || ports.is_some_and(|(x, y)| x != y) {
        let place = |d: &SnapDevice| {
            if other_id {
                Some(d.id.clone())
            } else {
                d.location.clone()
            }
        };
        fields.push(FieldChange {
            what: What::Moved,
            field: "location",
            old: place(a),
            new: place(b),
        });
    }
    for ((what, field, old), (_, _, new)) in values(a, lang).into_iter().zip(values(b, lang)) {
        if old != new {
            fields.push(FieldChange {
                what,
                field,
                old,
                new,
            });
        }
    }
    let mut what: Vec<What> = Vec::new();
    for f in &fields {
        if !what.contains(&f.what) {
            what.push(f.what);
        }
    }
    (!fields.is_empty()).then(|| Change {
        key: format!("changed:{}", b.id),
        id: b.id.clone(),
        previous_id: other_id.then(|| a.id.clone()),
        name: b.name.clone(),
        class: b.class.clone().or_else(|| a.class.clone()),
        what,
        fields,
    })
}

pub fn changes(from: &[SnapDevice], to: &[SnapDevice], lang: Lang) -> Vec<Change> {
    let (from, index) = unique(from);
    let (to, _) = unique(to);
    let mut left: Vec<bool> = vec![true; from.len()];
    let mut out = Vec::new();
    let mut fresh = Vec::new();
    for (i, b) in to.iter().enumerate() {
        match index
            .get(&b.id.to_ascii_lowercase())
            .map(|j| (*j, from[*j]))
            .filter(|(_, a)| !differs(&a.hw, &b.hw) && !differs(&a.serial_hash, &b.serial_hash))
        {
            Some((j, a)) => {
                left[j] = false;
                out.extend(pair(a, b, lang));
            }
            None => fresh.push(i),
        }
    }
    let (old, new) = (by_identity(&from), by_identity(&to));
    for i in fresh {
        let b = to[i];
        let twin = identity(b)
            .map(|(h, s)| (h.to_string(), s.to_string()))
            .filter(|k| new.get(k) == Some(&Some(i)))
            .and_then(|k| old.get(&k).copied().flatten())
            .filter(|j| left[*j]);
        match twin {
            Some(j) => {
                left[j] = false;
                out.extend(pair(from[j], b, lang));
            }
            None => out.push(single(b, What::Added, lang)),
        }
    }
    for (j, a) in from.iter().enumerate() {
        if left[j] {
            out.push(single(a, What::Removed, lang));
        }
    }
    let mut spelling: HashMap<String, String> = HashMap::new();
    for d in to.iter().chain(&from) {
        if let Some(c) = &d.class {
            spelling
                .entry(c.to_lowercase())
                .or_insert_with(|| c.clone());
        }
    }
    for c in &mut out {
        c.class = c
            .class
            .take()
            .map(|x| spelling.get(&x.to_lowercase()).cloned().unwrap_or(x));
    }
    let order = |c: &Change| {
        (
            c.class.is_none(),
            c.class.as_deref().unwrap_or("").to_lowercase(),
            c.name.to_lowercase(),
        )
    };
    out.sort_by_cached_key(order);
    out
}

#[derive(Serialize, Clone, Debug)]
pub struct Side {
    pub id: String,
    pub at: i64,
    pub devices: usize,
    pub errors: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Comparison {
    pub from: Side,
    pub to: Side,
    pub changes: Vec<Change>,
}

fn side(dir: &Path, store: &str, mode: &Mode, id: &str, lang: Lang) -> Result<Snapshot, String> {
    if id == NOW {
        return Ok(take(&collect(mode, lang)?, store, Kind::Manual));
    }
    load(dir, store, id).map_err(|u| text::snapshot_unreadable(lang, id, &u.detail))
}

pub fn compare(
    data: &Path,
    mode: &Mode,
    from: &str,
    to: &str,
    lang: Lang,
) -> Result<Comparison, String> {
    let store = store(mode);
    let dir = folder(data, &store);
    let a = side(&dir, &store, mode, from, lang)?;
    let b = side(&dir, &store, mode, to, lang)?;
    if a.platform != b.platform {
        return Err(text::snapshot_platforms(lang));
    }
    let head = |id: &str, s: &Snapshot| Side {
        id: id.into(),
        at: s.created_at,
        devices: s.devices.len(),
        errors: s.errors.clone(),
    };
    Ok(Comparison {
        from: head(from, &a),
        to: head(to, &b),
        changes: changes(&a.devices, &b.devices, lang),
    })
}

pub const CSV_HEADER: &[&str] = &[
    "change",
    "class",
    "device",
    "field",
    "before",
    "after",
    "id",
    "previous_id",
    "before_time",
    "after_time",
];

fn iso(secs: i64) -> String {
    let (y, m, d, h, mi, s) = civil(secs);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

pub fn csv(c: &Comparison) -> String {
    let mut out = format!("\u{feff}{}\r\n", CSV_HEADER.join(","));
    let mut line = |x: &Change, what: What, field: &str, old: Option<&str>, new: Option<&str>| {
        out.push_str(&csv_line(&[
            what.code().into(),
            x.class.clone().unwrap_or_default(),
            x.name.clone(),
            field.into(),
            old.unwrap_or_default().into(),
            new.unwrap_or_default().into(),
            x.id.clone(),
            x.previous_id.clone().unwrap_or_default(),
            iso(c.from.at),
            iso(c.to.at),
        ]));
    };
    for x in &c.changes {
        if let [what @ (What::Added | What::Removed)] = x.what[..] {
            let v = x.fields.iter().find(|f| f.field == "version");
            line(
                x,
                what,
                "version",
                v.and_then(|f| f.old.as_deref()),
                v.and_then(|f| f.new.as_deref()),
            );
            continue;
        }
        for f in &x.fields {
            line(x, f.what, f.field, f.old.as_deref(), f.new.as_deref());
        }
    }
    out
}

pub fn overview(data: &Path, mode: &Mode) -> Result<serde_json::Value, String> {
    let store = store(mode);
    let dir = folder(data, &store);
    Ok(serde_json::json!({
        "folder": dir,
        "limit": LIMIT,
        "items": list(&dir, &store)?,
    }))
}
