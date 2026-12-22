use openprivacy_core::change::{
    apply, catalog, find, journal_path, plan, read_journal, restore, Journal,
};
use openprivacy_core::fake::MemRegistry;
use openprivacy_core::model::{Entry, EntryState, Platform};
use openprivacy_core::reg::{RawValue, REG_SZ};
use openprivacy_core::snapshot::{
    check_with, compare_with, folder, list, load, record_with, save, take, Change, Comparison,
    Snapshot, LIMIT, MAX_BYTES, NOW,
};
use openprivacy_core::text::{Lang, Tx};
use openprivacy_core::{service, windows};
use serde_json::json;
use std::path::{Path, PathBuf};

const EN: Tx = Tx(Lang::En);
const T0: i64 = 1_800_000_000;
const ADV: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const SPEECH: &str = r"HKCU\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy";
const VERSION: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_ONCE: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce";

fn text(s: &str) -> RawValue {
    let data: Vec<u8> = s
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    RawValue {
        vtype: REG_SZ,
        data,
    }
}

fn registry() -> MemRegistry {
    let r = MemRegistry::empty();
    r.put(VERSION, "CurrentBuildNumber", text("26200"));
    r.put(ADV, "Start_TrackProgs", RawValue::dword(1));
    r.put(ADV, "Start_IrisRecommendations", RawValue::dword(1));
    r.put(SPEECH, "HasAccepted", RawValue::dword(1));
    r
}

fn snap(r: &MemRegistry, at: i64) -> Snapshot {
    let en = windows::settings(r, &Tx(Lang::En));
    let de = windows::settings(r, &Tx(Lang::De));
    take("live", at, Some(Platform::Windows), &en, &de)
}

fn dir(d: &tempfile::TempDir) -> PathBuf {
    folder(d.path(), "live")
}

fn ids(dir: &Path) -> Vec<String> {
    let all = list(dir, "live").unwrap();
    all.into_iter().map(|e| e.id).collect()
}

fn compared(a: &Snapshot, b: &Snapshot, j: Journal, lang: Lang) -> Comparison {
    compare_with(("a", a), ("b", b), Ok(j), lang).unwrap()
}

fn only(c: &Comparison) -> &Change {
    assert_eq!(c.changes.len(), 1, "{:?}", c.changes);
    &c.changes[0]
}

fn set(r: &MemRegistry, data: &Path, id: &str, at: i64) -> String {
    let all = catalog();
    let s = find(&all, id).unwrap();
    let p = plan(r, s, &EN);
    let o = apply(r, &journal_path(data), s, &p.plan_id, &EN, at).unwrap();
    assert!(o.ok, "{}", o.message);
    o.entry.unwrap().id
}

#[test]
fn first_unchanged_and_changed() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let r = registry();
    assert_eq!(check_with(&dir, &snap(&r, T0)).unwrap().state, "first");
    let c = check_with(&dir, &snap(&r, T0 + 1)).unwrap();
    assert_eq!((c.state, c.changes), ("unchanged", 0));
    assert_eq!(ids(&dir).len(), 1);

    r.put(ADV, "Start_TrackProgs", RawValue::dword(0));
    let c = check_with(&dir, &snap(&r, T0 + 2)).unwrap();
    assert_eq!((c.state, c.changes, c.from_at), ("changed", 1, Some(T0)));
    let (from, to) = (c.from.unwrap(), c.to.unwrap());
    assert_eq!(ids(&dir), [to.clone(), from.clone()]);
    let (a, b) = (
        load(&dir, "live", &from).unwrap(),
        load(&dir, "live", &to).unwrap(),
    );
    let c = compared(&a, &b, Journal::default(), Lang::En);
    let x = only(&c);
    assert_eq!((x.id.as_str(), x.by_app), ("app_launches", Some(false)));
    assert_eq!((x.before.as_str(), x.after.as_str()), ("On", "Off"));
    assert_eq!(x.location, format!(r"{ADV}\Start_TrackProgs"));
    assert_eq!(x.values[0].before, "1 (REG_DWORD 0x00000001)");
    let c = compared(&a, &b, Journal::default(), Lang::De);
    assert_eq!(
        (only(&c).before.as_str(), only(&c).after.as_str()),
        ("Ein", "Aus")
    );
    assert_eq!(
        check_with(&dir, &snap(&r, T0 + 3)).unwrap().state,
        "unchanged"
    );
}

#[test]
fn own_changes_are_named_and_a_reset_by_windows_is_noticed() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let r = registry();
    let start = snap(&r, T0);
    check_with(&dir, &start).unwrap();
    let id = set(&r, d.path(), "start_recommendations", T0 + 10);
    let own = snap(&r, T0 + 10);
    record_with(&dir, own.clone(), "start_recommendations").unwrap();
    assert_eq!(ids(&dir).len(), 2);
    assert_eq!(
        check_with(&dir, &snap(&r, T0 + 20)).unwrap().state,
        "unchanged"
    );
    let journal = || read_journal(&journal_path(d.path())).unwrap();
    let c = compared(&start, &own, journal(), Lang::En);
    assert_eq!(only(&c).by_app, Some(true));
    assert_eq!(only(&c).values[0].journal.as_ref().unwrap().id, id);

    r.put(ADV, "Start_IrisRecommendations", RawValue::dword(1));
    r.put(SPEECH, "HasAccepted", RawValue::dword(0));
    let later = snap(&r, T0 + 30);
    let c = check_with(&dir, &later).unwrap();
    assert_eq!((c.state, c.changes), ("changed", 2));
    let c = compared(&own, &later, journal(), Lang::En);
    assert!(
        c.changes.iter().all(|x| x.by_app == Some(false)),
        "{:?}",
        c.changes
    );

    let c = compared(&own, &start, journal(), Lang::En);
    assert_eq!(only(&c).by_app, None, "reversed");
    let c = compare_with(("a", &start), ("b", &own), Err("damaged".into()), Lang::En).unwrap();
    assert_eq!(only(&c).by_app, None);
    assert_eq!(c.journal_error.as_deref(), Some("damaged"));
}

#[test]
fn a_restore_counts_as_an_own_change() {
    let d = tempfile::tempdir().unwrap();
    let r = registry();
    let id = set(&r, d.path(), "app_launches", T0);
    let a = snap(&r, T0 + 5);
    let jp = journal_path(d.path());
    let o = restore(&r, &jp, &catalog(), &id, false, &EN, T0 + 10).unwrap();
    assert!(o.ok, "{}", o.message);
    let c = compared(&a, &snap(&r, T0 + 10), read_journal(&jp).unwrap(), Lang::En);
    assert_eq!(only(&c).by_app, Some(true));
}

#[test]
fn recording_an_own_change_keeps_other_differences_for_the_next_start() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let r = registry();
    check_with(&dir, &snap(&r, T0)).unwrap();
    r.put(SPEECH, "HasAccepted", RawValue::dword(0));
    r.put(ADV, "Start_TrackProgs", RawValue::dword(0));
    record_with(&dir, snap(&r, T0 + 1), "app_launches").unwrap();
    let c = check_with(&dir, &snap(&r, T0 + 2)).unwrap();
    assert_eq!((c.state, c.changes), ("changed", 1));
}

#[test]
fn unreadable_values_are_skipped_and_do_not_replace_the_last_good_snapshot() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let r = registry();
    let a = snap(&r, T0);
    check_with(&dir, &a).unwrap();
    r.configure(|s| s.denied.push(SPEECH.into()));
    let b = snap(&r, T0 + 1);
    let c = compared(&a, &b, Journal::default(), Lang::En);
    assert_eq!((c.changes.len(), c.skipped), (0, 1));
    assert_eq!(check_with(&dir, &b).unwrap().state, "unchanged");
    r.put(ADV, "Start_TrackProgs", RawValue::dword(0));
    let c = check_with(&dir, &snap(&r, T0 + 2)).unwrap();
    assert_eq!((c.changes, c.to.as_deref()), (1, Some(NOW)));
    assert_eq!(ids(&dir).len(), 1);
    r.configure(|s| s.denied.clear());
    r.put(SPEECH, "HasAccepted", RawValue::dword(0));
    assert_eq!(check_with(&dir, &snap(&r, T0 + 3)).unwrap().changes, 2);
}

#[test]
fn startup_entries_are_compared_without_run_once_and_command_lines() {
    let r = registry();
    r.put(RUN, "Gone", text("gone.exe"));
    r.put(RUN, "Stays", text("old.exe"));
    let a = snap(&r, T0);
    r.configure(|s| {
        s.keys.get_mut(RUN).unwrap().remove("Gone");
    });
    r.put(RUN, "Stays", text("new.exe"));
    r.put(RUN, "Added", text("added.exe --token secret"));
    r.put(RUN_ONCE, "Once", text("once.exe"));
    let b = snap(&r, T0 + 1);
    assert!(!serde_json::to_string(&b).unwrap().contains("secret"));
    let c = compared(&a, &b, Journal::default(), Lang::En);
    let mut got: Vec<_> = c
        .changes
        .iter()
        .map(|x| {
            (
                x.entry.clone().unwrap(),
                x.before.as_str(),
                x.after.as_str(),
            )
        })
        .collect();
    got.sort();
    assert_eq!(
        got,
        [
            ("Added".to_string(), "Not listed", "Enabled"),
            ("Gone".to_string(), "Enabled", "Not listed")
        ]
    );
}

#[test]
fn items_new_in_a_later_version_start_a_new_baseline_without_a_message() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let r = registry();
    let mut old = snap(&r, T0);
    old.items.retain(|i| i.id != "start_recommendations");
    save(&dir, &old).unwrap();
    assert_eq!(
        check_with(&dir, &snap(&r, T0 + 1)).unwrap().state,
        "unchanged"
    );
    assert_eq!(ids(&dir).len(), 2);
    r.put(ADV, "Start_IrisRecommendations", RawValue::dword(0));
    assert_eq!(check_with(&dir, &snap(&r, T0 + 2)).unwrap().changes, 1);
}

#[test]
fn damaged_files_are_listed_and_do_not_stop_the_rest() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let r = registry();
    let good = save(&dir, &snap(&r, T0)).unwrap();
    let write = |name: &str, body: &[u8]| std::fs::write(dir.join(name), body).unwrap();
    write("20300101-000000.json", b"{ not json");
    write("20300101-000001.json", &vec![b' '; MAX_BYTES as usize + 10]);
    write(
        "20300101-000002.json",
        br#"{"format":"openprivacy-snapshot","version":99}"#,
    );
    let mut other = snap(&r, T0);
    other.store = "simulated-00".into();
    write(
        "20300101-000003.json",
        serde_json::to_string(&other).unwrap().as_bytes(),
    );
    write("20300101-000004.json", "[".repeat(100_000).as_bytes());
    std::fs::create_dir(dir.join("20300101-000005.json")).unwrap();
    write("notes.txt", b"mine");
    write("20301399-000000.json", b"{}");
    let l = list(&dir, "live").unwrap();
    let reasons: Vec<_> = l
        .iter()
        .map(|e| e.unreadable.as_ref().map_or("ok", |u| u.reason))
        .collect();
    assert_eq!(
        reasons,
        [
            "io",
            "damaged",
            "other_source",
            "newer",
            "too_large",
            "damaged",
            "ok"
        ]
    );
    r.put(ADV, "Start_TrackProgs", RawValue::dword(0));
    let c = check_with(&dir, &snap(&r, T0 + 1)).unwrap();
    assert_eq!((c.changes, c.from), (1, Some(good)));
    assert_eq!(ids(&dir)[0], c.to.unwrap(), "newest by name");
    assert_eq!(std::fs::read(dir.join("notes.txt")).unwrap(), b"mine");
}

#[test]
fn ids_cannot_leave_the_folder() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let id = save(&dir, &snap(&registry(), T0)).unwrap();
    std::fs::copy(
        dir.join(format!("{id}.json")),
        d.path().join("outside.json"),
    )
    .unwrap();
    for bad in [
        "../../outside",
        "",
        "ä",
        "20270115-0800001",
        "20270115-080000-x",
        "20270115-080000-99999",
        "2027011é-080000",
    ] {
        assert!(load(&dir, "live", bad).is_err(), "{bad}");
    }
}

#[test]
fn the_oldest_snapshots_go_first_and_clock_changes_keep_the_order() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let r = registry();
    let first = save(&dir, &snap(&r, T0)).unwrap();
    for i in 1..=LIMIT as i64 {
        save(&dir, &snap(&r, T0 + i)).unwrap();
    }
    let all = ids(&dir);
    assert_eq!(all.len(), LIMIT);
    assert!(!all.contains(&first));
    let back = save(&dir, &snap(&r, T0 - 500)).unwrap();
    assert_eq!(ids(&dir)[0], back);
    assert_eq!(ids(&dir).len(), LIMIT);
}

#[test]
fn another_operating_system_is_not_compared() {
    let d = tempfile::tempdir().unwrap();
    let dir = dir(&d);
    let a = snap(&registry(), T0);
    save(&dir, &a).unwrap();
    let mut b = a.clone();
    b.platform = Some(Platform::Linux);
    b.created_at += 1;
    assert_eq!(check_with(&dir, &b).unwrap().state, "first");
    assert!(compare_with(("a", &a), ("b", &b), Ok(Journal::default()), Lang::En).is_err());
    b.items.clear();
    assert_eq!(check_with(&dir, &b).unwrap().state, "unavailable");
}

#[test]
fn entries_that_are_only_listed_are_not_tracked() {
    let r = registry();
    let mut items = windows::settings(&r, &EN);
    items[0].entries.push(Entry {
        name: "x".into(),
        value: String::new(),
        state: EntryState::Listed,
        location: "y".into(),
        detail: None,
        last_used: None,
    });
    let s = take("live", T0, Some(Platform::Windows), &items, &items);
    assert!(s.items[0].entries.is_empty());
    assert!(s.items.iter().all(|i| i.id != "tasks"));
}

#[test]
fn fixture_data_never_creates_a_snapshot() {
    let d = tempfile::tempdir().unwrap();
    for cmd in ["snapshot_check", "snapshot_list", "snapshot_compare"] {
        let e = service::dispatch(d.path(), cmd, &json!({ "example": true })).unwrap_err();
        assert!(e.contains("not for fixture data"), "{e}");
    }
    assert!(!d.path().join("snapshots").exists());
}
