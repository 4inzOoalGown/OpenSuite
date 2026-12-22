use crate::change::{journal_path, read_journal, EntryState as JournalState, Journal, Recorded};
use crate::export::{entry_key, stamp, write_new};
use crate::model::{EntryState, Item, Platform, ReadStatus};
use crate::text::{Lang, Tx};
use crate::{fake_registry_path, now, settings};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "openprivacy-snapshot";
pub const VERSION: u32 = 1;
pub const LIMIT: usize = 50;
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_ROWS: usize = 20_000;
pub const NOW: &str = "now";
const MAX_LISTED: usize = 200;
const MAX_TEXT: usize = 1024;
const MAX_TIME: i64 = 253_402_300_799;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Text {
    pub en: String,
    pub de: String,
}

impl Text {
    fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::En => &self.en,
            Lang::De => &self.de,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SnapSource {
    pub location: String,
    pub name: String,
    pub status: ReadStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SnapEntry {
    pub location: String,
    pub name: String,
    pub state: EntryState,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SnapItem {
    pub id: String,
    pub value: Text,
    pub sources: Vec<SnapSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<SnapEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub format: String,
    pub version: u32,
    pub created_at: i64,
    pub platform: Option<Platform>,
    pub store: String,
    pub items: Vec<SnapItem>,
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
    pub created_at: i64,
    pub unreadable: Option<Unreadable>,
}

fn cut(s: &str) -> String {
    s.chars().take(MAX_TEXT).collect()
}

fn tracked(state: EntryState, location: &str) -> bool {
    matches!(
        state,
        EntryState::Allow | EntryState::Deny | EntryState::Enabled | EntryState::Disabled
    ) && !location.to_ascii_lowercase().ends_with(r"\runonce")
}

fn snap_item(i: &Item, de: &[Item]) -> SnapItem {
    let german = de.iter().find(|d| d.id == i.id);
    SnapItem {
        id: cut(&i.id),
        value: Text {
            en: cut(&i.value),
            de: cut(german.map_or(&i.value, |d| &d.value)),
        },
        sources: i
            .sources
            .iter()
            .map(|s| SnapSource {
                location: cut(&s.location),
                name: cut(&s.name),
                status: s.status,
                raw: s.raw.as_deref().map(cut),
            })
            .collect(),
        entries: i
            .entries
            .iter()
            .filter(|e| tracked(e.state, &e.location))
            .map(|e| SnapEntry {
                location: cut(&e.location),
                name: cut(&e.name),
                state: e.state,
            })
            .collect(),
    }
}

pub fn take(
    store: &str,
    at: i64,
    platform: Option<Platform>,
    en: &[Item],
    de: &[Item],
) -> Snapshot {
    Snapshot {
        format: FORMAT.into(),
        version: VERSION,
        created_at: at,
        platform,
        store: store.into(),
        items: en.iter().map(|i| snap_item(i, de)).collect(),
    }
}

fn current(store: &str) -> Result<Snapshot, String> {
    let at = now();
    let (platform, en) = settings(Lang::En)?;
    let (_, de) = settings(Lang::De)?;
    Ok(take(store, at, platform, &en, &de))
}

pub fn store() -> String {
    match fake_registry_path() {
        Some(p) => {
            let d = Sha256::digest(p.to_string_lossy().as_bytes());
            format!("simulated-{}", crate::reg::hex_string(&d[..8], ""))
        }
        None => "live".into(),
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

struct Name {
    id: String,
    order: (i64, u32),
}

fn parse_id(id: &str) -> Option<Name> {
    let time = secs(id.get(..15)?)?;
    let n = match id.get(15..)? {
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

fn row_count(items: &[SnapItem]) -> usize {
    items
        .iter()
        .map(|i| 1 + i.sources.len() + i.entries.len())
        .sum()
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
        return Err(bad("damaged", "not an OpenPrivacy snapshot"));
    }
    if head.version > VERSION {
        return Err(bad("newer", format!("version {}", head.version)));
    }
    let s: Snapshot = serde_json::from_slice(&bytes).map_err(|e| bad("damaged", e))?;
    if s.store != store {
        return Err(bad("other_source", cut(&s.store)));
    }
    if row_count(&s.items) > MAX_ROWS || !(0..=MAX_TIME).contains(&s.created_at) {
        return Err(bad("damaged", "values out of range"));
    }
    Ok(s)
}

pub fn list(dir: &Path, store: &str) -> Result<Vec<Entry>, String> {
    Ok(names(dir)?
        .into_iter()
        .rev()
        .take(MAX_LISTED)
        .map(|n| {
            let (created_at, unreadable) = match load(dir, store, &n.id) {
                Ok(s) => (s.created_at, None),
                Err(u) => (n.order.0, Some(u)),
            };
            Entry {
                id: n.id,
                created_at,
                unreadable,
            }
        })
        .collect())
}

fn newest(dir: &Path, snap: &Snapshot) -> Result<Option<(String, Snapshot)>, String> {
    Ok(names(dir)?
        .into_iter()
        .rev()
        .take(MAX_LISTED)
        .find_map(|n| load(dir, &snap.store, &n.id).ok().map(|s| (n.id, s)))
        .filter(|(_, s)| s.platform == snap.platform))
}

pub fn save(dir: &Path, snap: &Snapshot) -> Result<String, String> {
    if row_count(&snap.items) > MAX_ROWS {
        return Err(format!("more than {MAX_ROWS} values"));
    }
    let content = serde_json::to_string(snap).map_err(|e| e.to_string())?;
    if content.len() as u64 > MAX_BYTES {
        return Err(format!("snapshot is larger than {MAX_BYTES} bytes"));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let (time, n) = match names(dir)?.last() {
        Some(last) if last.order.0 >= snap.created_at => (last.order.0, last.order.1 + 1),
        _ => (snap.created_at, 1),
    };
    let id = match n {
        1 => stamp(time),
        2..=9999 => format!("{}-{n}", stamp(time)),
        _ => return Err(format!("no free name for {}", stamp(time))),
    };
    write_new(&file(dir, &id), &content, false)?;
    let all = names(dir)?;
    for n in all.iter().take(all.len().saturating_sub(LIMIT)) {
        let p = file(dir, &n.id);
        std::fs::remove_file(&p).map_err(|e| format!("cannot remove {}: {e}", p.display()))?;
    }
    Ok(id)
}

fn readable(s: &SnapSource) -> bool {
    matches!(s.status, ReadStatus::Read | ReadStatus::Missing)
}

fn same_source(a: &SnapSource, b: &SnapSource) -> bool {
    a.location.eq_ignore_ascii_case(&b.location) && a.name.eq_ignore_ascii_case(&b.name)
}

type Pair<'a> = (&'a SnapSource, &'a SnapSource);

fn common<'a>(a: &'a SnapItem, b: &'a SnapItem) -> Vec<Pair<'a>> {
    let twin = |x: &'a SnapSource| b.sources.iter().find(|y| same_source(x, y)).map(|y| (x, y));
    a.sources.iter().filter_map(twin).collect()
}

struct EntryDiff<'a> {
    entry: &'a SnapEntry,
    before: Option<EntryState>,
    after: Option<EntryState>,
}

struct ItemDiff<'a> {
    before: &'a SnapItem,
    after: &'a SnapItem,
    values: Vec<Pair<'a>>,
    entries: Vec<EntryDiff<'a>>,
}

struct Diff<'a> {
    items: Vec<ItemDiff<'a>>,
    skipped: usize,
}

impl Diff<'_> {
    fn count(&self) -> usize {
        self.items
            .iter()
            .map(|i| usize::from(!i.values.is_empty()) + i.entries.len())
            .sum()
    }
}

fn entry_diff<'a>(a: &'a SnapItem, b: &'a SnapItem) -> Vec<EntryDiff<'a>> {
    let key = |e: &SnapEntry| (e.location.to_lowercase(), e.name.to_lowercase());
    let index = |i: &SnapItem| {
        let mut m = HashMap::new();
        for e in &i.entries {
            m.entry(key(e)).or_insert(e.state);
        }
        m
    };
    let (old, new) = (index(a), index(b));
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in b.entries.iter().chain(&a.entries) {
        let k = key(entry);
        let (before, after) = (old.get(&k).copied(), new.get(&k).copied());
        if before != after && seen.insert(k) {
            out.push(EntryDiff {
                entry,
                before,
                after,
            });
        }
    }
    out
}

fn diff<'a>(from: &'a Snapshot, to: &'a Snapshot) -> Diff<'a> {
    let mut out = Diff {
        items: Vec::new(),
        skipped: 0,
    };
    for after in &to.items {
        let Some(before) = from.items.iter().find(|i| i.id == after.id) else {
            continue;
        };
        let (known, unread): (Vec<Pair>, Vec<Pair>) = common(before, after)
            .into_iter()
            .partition(|(x, y)| readable(x) && readable(y));
        out.skipped += unread.len();
        let values: Vec<Pair> = known
            .into_iter()
            .filter(|(x, y)| !x.name.starts_with('*') && (x.status, &x.raw) != (y.status, &y.raw))
            .collect();
        let entries = if unread.is_empty() {
            entry_diff(before, after)
        } else {
            Vec::new()
        };
        if !values.is_empty() || !entries.is_empty() {
            out.items.push(ItemDiff {
                before,
                after,
                values,
                entries,
            });
        }
    }
    out
}

fn known(s: &Snapshot, id: &str, x: &SnapSource) -> bool {
    s.items
        .iter()
        .filter(|i| i.id == id)
        .flat_map(|i| &i.sources)
        .any(|y| same_source(x, y) && readable(y))
}

fn lost(old: &Snapshot, new: &Snapshot) -> bool {
    new.items.iter().any(|i| {
        i.sources
            .iter()
            .any(|y| !readable(y) && known(old, &i.id, y))
    })
}

fn gained(old: &Snapshot, new: &Snapshot) -> bool {
    new.items.iter().any(|i| {
        i.sources
            .iter()
            .any(|y| readable(y) && !known(old, &i.id, y))
    })
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct Check {
    pub state: &'static str,
    pub from: Option<String>,
    pub from_at: Option<i64>,
    pub to: Option<String>,
    pub changes: usize,
}

pub fn check_with(dir: &Path, snap: &Snapshot) -> Result<Check, String> {
    let state = |state| Check {
        state,
        ..Check::default()
    };
    if snap.items.is_empty() {
        return Ok(state("unavailable"));
    }
    let Some((from, old)) = newest(dir, snap)? else {
        save(dir, snap)?;
        return Ok(state("first"));
    };
    let changes = diff(&old, snap).count();
    let keep = !lost(&old, snap) && (changes > 0 || gained(&old, snap));
    let saved = if keep { Some(save(dir, snap)?) } else { None };
    if changes == 0 {
        return Ok(state("unchanged"));
    }
    Ok(Check {
        state: "changed",
        from: Some(from),
        from_at: Some(old.created_at),
        to: Some(saved.unwrap_or_else(|| NOW.into())),
        changes,
    })
}

pub fn check(data: &Path) -> Result<Check, String> {
    let store = store();
    check_with(&folder(data, &store), &current(&store)?)
}

pub fn record_with(dir: &Path, snap: Snapshot, id: &str) -> Result<(), String> {
    let Some((_, old)) = newest(dir, &snap)? else {
        return save(dir, &snap).map(|_| ());
    };
    let Some(item) = snap.items.into_iter().find(|i| i.id == id) else {
        return Ok(());
    };
    let mut next = old.clone();
    next.created_at = snap.created_at;
    match next.items.iter_mut().find(|i| i.id == id) {
        Some(i) => *i = item,
        None => next.items.push(item),
    }
    if lost(&old, &next) || (diff(&old, &next).count() == 0 && !gained(&old, &next)) {
        return Ok(());
    }
    save(dir, &next).map(|_| ())
}

pub fn record(data: &Path, setting: &str) -> Result<(), String> {
    let store = store();
    record_with(&folder(data, &store), current(&store)?, setting)
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct JournalRef {
    pub id: String,
    pub at: i64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ValueChange {
    pub location: String,
    pub name: String,
    pub before: String,
    pub after: String,
    pub journal: Option<JournalRef>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub id: String,
    pub item: String,
    pub title: String,
    pub entry: Option<String>,
    pub location: String,
    pub before: String,
    pub after: String,
    pub by_app: Option<bool>,
    pub values: Vec<ValueChange>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Side {
    pub id: String,
    pub at: i64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Comparison {
    pub from: Side,
    pub to: Side,
    pub changes: Vec<Change>,
    pub skipped: usize,
    pub journal_error: Option<String>,
}

fn shown(r: &Recorded) -> Option<Option<String>> {
    if r.existed {
        r.raw().map(|v| Some(cut(&v.decode().display())))
    } else {
        Some(None)
    }
}

fn written_by_app(j: &Journal, s: &SnapSource, from: i64, to: i64) -> Option<JournalRef> {
    let mut last: Option<(i64, &str, &Recorded)> = None;
    for e in &j.entries {
        if !e.key.eq_ignore_ascii_case(&s.location) || !e.name.eq_ignore_ascii_case(&s.name) {
            continue;
        }
        let apply = (e.state != JournalState::WriteFailed).then_some((e.recorded_at, &e.written));
        let restore = e
            .restore
            .as_ref()
            .filter(|r| !r.wrote.is_empty() && r.error.is_none())
            .map(|r| (r.at, &e.original));
        for (at, value) in apply.into_iter().chain(restore) {
            if (from..=to).contains(&at) && last.is_none_or(|l| at >= l.0) {
                last = Some((at, &e.id, value));
            }
        }
    }
    let (at, id, value) = last?;
    (shown(value)? == s.raw).then(|| JournalRef { id: id.into(), at })
}

pub fn compare_with(
    (from, a): (&str, &Snapshot),
    (to, b): (&str, &Snapshot),
    journal: Result<Journal, String>,
    lang: Lang,
) -> Result<Comparison, String> {
    let tx = Tx(lang);
    if a.platform != b.platform {
        return Err(tx.t("snap.platforms"));
    }
    let d = diff(a, b);
    let usable = journal
        .as_ref()
        .ok()
        .filter(|_| a.created_at <= b.created_at && (from != NOW || to == NOW));
    let raw = |s: &SnapSource| s.raw.clone().unwrap_or_else(|| tx.t("chg.absent"));
    let state = |s: Option<EntryState>| tx.t(s.map_or("snap.not_listed", entry_key));
    let mut changes = Vec::new();
    for i in &d.items {
        let id = &i.after.id;
        let title = tx.t(&format!("{id}.title"));
        let values: Vec<ValueChange> = i
            .values
            .iter()
            .map(|(x, y)| ValueChange {
                location: y.location.clone(),
                name: y.name.clone(),
                before: raw(x),
                after: raw(y),
                journal: usable.and_then(|j| written_by_app(j, y, a.created_at, b.created_at)),
            })
            .collect();
        if let Some(v) = values.first() {
            let mut before = i.before.value.get(lang).to_string();
            let mut after = i.after.value.get(lang).to_string();
            if before == after {
                before = format!("{before} · {}", v.before);
                after = format!("{after} · {}", v.after);
            }
            changes.push(Change {
                id: id.clone(),
                item: id.clone(),
                title: title.clone(),
                entry: None,
                location: format!("{}\\{}", v.location, v.name),
                before,
                after,
                by_app: usable.map(|_| values.iter().all(|v| v.journal.is_some())),
                values,
            });
        }
        for e in &i.entries {
            changes.push(Change {
                id: format!("{id}:{}:{}", e.entry.location, e.entry.name),
                item: id.clone(),
                title: title.clone(),
                entry: Some(e.entry.name.clone()),
                location: e.entry.location.clone(),
                before: state(e.before),
                after: state(e.after),
                by_app: usable.map(|_| false),
                values: Vec::new(),
            });
        }
    }
    let side = |id: &str, s: &Snapshot| Side {
        id: id.into(),
        at: s.created_at,
    };
    Ok(Comparison {
        from: side(from, a),
        to: side(to, b),
        changes,
        skipped: d.skipped,
        journal_error: journal.err(),
    })
}

pub fn compare(data: &Path, from: &str, to: &str, lang: Lang) -> Result<Comparison, String> {
    let store = store();
    let dir = folder(data, &store);
    let side = |id: &str| {
        if id == NOW {
            return current(&store);
        }
        load(&dir, &store, id)
            .map_err(|u| Tx(lang).f("snap.unreadable", &[("id", &cut(id)), ("d", &u.detail)]))
    };
    let (a, b) = (side(from)?, side(to)?);
    let journal = read_journal(&journal_path(data));
    compare_with((from, &a), (to, &b), journal, lang)
}

pub fn overview(data: &Path) -> Result<serde_json::Value, String> {
    let store = store();
    let dir = folder(data, &store);
    Ok(serde_json::json!({
        "folder": dir,
        "limit": LIMIT,
        "items": list(&dir, &store)?,
    }))
}
