use openprivacy_core::change::{
    self, apply, catalog, find, plan, read_journal, restore, EntryState, Registry, Setting,
};
use openprivacy_core::fake::{FakeState, MemRegistry};
use openprivacy_core::reg::{RawValue, Read, REG_DWORD, REG_SZ};
use openprivacy_core::text::{Lang, Tx};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const EN: Tx = Tx(Lang::En);

fn setting(id: &str) -> Setting {
    find(&catalog(), id).unwrap().clone()
}

fn journal(dir: &Path) -> PathBuf {
    change::journal_path(dir)
}

#[test]
fn plan_apply_verify_restore_existing_value() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("app_launches");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let p = plan(&reg, &s, &EN);
    assert!(p.can_apply, "{:?}", p.blocked);
    assert_eq!(p.current_state, "On");
    assert_eq!(p.proposed_state, "Off");
    assert_eq!(
        p.preview,
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\Start_TrackProgs = REG_DWORD 0x00000000 (0)"
    );
    assert!(
        p.plan_id.starts_with("app_launches-") && p.plan_id.len() == "app_launches-".len() + 12
    );
    assert_eq!(plan(&reg, &s, &EN).plan_id, p.plan_id);

    let o = apply(&reg, &jp, &s, &p.plan_id, &EN, 1_800_000_000).unwrap();
    assert!(o.ok, "{}", o.message);
    assert_eq!(o.code, "applied");
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(0)));
    let e = o.entry.unwrap();
    assert_eq!(e.state, EntryState::Applied);
    assert_eq!(e.verified, Some(true));
    assert!(e.original.existed);
    assert_eq!(e.original.vtype, Some(REG_DWORD));
    assert_eq!(e.original.data.as_deref(), Some("01000000"));
    assert_eq!(e.written.data.as_deref(), Some("00000000"));

    let j = read_journal(&jp).unwrap();
    assert_eq!(j.entries.len(), 1);
    assert_eq!(j.entries[0], e);

    let r = restore(&reg, &jp, &catalog(), &e.id, false, &EN, 1_800_000_100).unwrap();
    assert!(r.ok, "{}", r.message);
    assert_eq!(r.code, "restored");
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(1)));
    let e = read_journal(&jp).unwrap().entries.remove(0);
    assert_eq!(e.state, EntryState::Restored);
    assert_eq!(e.restore.as_ref().unwrap().verified, Some(true));
    let again = restore(&reg, &jp, &catalog(), &e.id, false, &EN, 1_800_000_200).unwrap();
    assert_eq!((again.ok, again.code.as_str()), (false, "already_restored"));
}

#[test]
fn restore_of_an_absent_value_deletes_it() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("language_list");
    let p = plan(&reg, &s, &EN);
    assert_eq!(p.current_display, "not present");
    assert_eq!(p.current.as_ref().map(|c| c.existed), Some(false));
    let o = apply(&reg, &jp, &s, &p.plan_id, &EN, 10).unwrap();
    assert!(o.ok, "{}", o.message);
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(1)));
    let id = o.entry.unwrap().id;
    let r = restore(&reg, &jp, &catalog(), &id, false, &EN, 11).unwrap();
    assert!(r.ok, "{}", r.message);
    assert_eq!(reg.get(&s.key, &s.name), Read::Missing);
    assert!(r.message.contains(
        r"delete value HKCU\Control Panel\International\User Profile\HttpAcceptLanguageOptOut"
    ));
}

#[test]
fn stale_plan_is_refused_and_nothing_is_written() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("online_speech");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let p = plan(&reg, &s, &EN);
    reg.put(&s.key, &s.name, RawValue::dword(7));
    let o = apply(&reg, &jp, &s, &p.plan_id, &EN, 20).unwrap();
    assert_eq!((o.ok, o.code.as_str()), (false, "stale_plan"));
    assert!(o.message.contains("no longer matches"));
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(7)));
    assert!(!jp.exists());
    let o = apply(&reg, &jp, &s, "online_speech-000000000000", &EN, 21).unwrap();
    assert_eq!(o.code, "stale_plan");
    let p = plan(&reg, &s, &EN);
    reg.put(&s.policies[0].key, &s.policies[0].name, RawValue::dword(1));
    assert_ne!(plan(&reg, &s, &EN).plan_id, p.plan_id);
}

#[test]
fn policy_managed_settings_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("app_launches");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    reg.put(&s.policies[0].key, "NoInstrumentation", RawValue::dword(0));
    let p = plan(&reg, &s, &EN);
    assert!(p.managed && !p.can_apply);
    let b = p.blocked.clone().unwrap();
    assert_eq!(b.code, "policy_managed");
    assert!(b.message.starts_with(
        r"Managed by your organisation: HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\NoInstrumentation = 0"
    ));
    let o = apply(&reg, &jp, &s, &p.plan_id, &EN, 30).unwrap();
    assert_eq!((o.ok, o.code.as_str()), (false, "policy_managed"));
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(1)));
    assert!(!jp.exists());

    let sp = setting("online_speech");
    reg.put(&sp.key, &sp.name, RawValue::dword(1));
    reg.put(
        &sp.policies[0].key,
        &sp.policies[0].name,
        RawValue::dword(1),
    );
    let p = plan(&reg, &sp, &EN);
    assert!(p.can_apply && !p.managed);
    assert_eq!(p.policies[0].text, "Set, leaves the choice to the user");
    reg.put(
        &sp.policies[0].key,
        &sp.policies[0].name,
        RawValue::dword(0),
    );
    let p = plan(&reg, &sp, &EN);
    assert_eq!(p.blocked.unwrap().code, "policy_managed");

    let denied = MemRegistry::new(FakeState {
        denied: vec![sp.policies[0].key.clone()],
        ..Default::default()
    });
    denied.put(&sp.key, &sp.name, RawValue::dword(1));
    let p = plan(&denied, &sp, &EN);
    assert_eq!(p.blocked.unwrap().code, "policy_unknown");
}

#[test]
fn restore_is_refused_while_a_policy_manages_the_setting() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("app_launches");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let p = plan(&reg, &s, &EN);
    let id = apply(&reg, &jp, &s, &p.plan_id, &EN, 35)
        .unwrap()
        .entry
        .unwrap()
        .id;
    reg.put(&s.policies[0].key, &s.policies[0].name, RawValue::dword(1));
    let r = restore(&reg, &jp, &catalog(), &id, true, &EN, 36).unwrap();
    assert_eq!((r.ok, r.code.as_str()), (false, "policy_managed"));
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(0)));
}

#[test]
fn journal_is_written_before_the_registry_write() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let (j2, s2) = (jp.clone(), seen.clone());
    let reg = MemRegistry::empty().with_hook(Box::new(move |key, name| {
        let j = read_journal(&j2).unwrap();
        let e = j
            .entries
            .last()
            .expect("journal entry exists before the write");
        assert_eq!((e.key.as_str(), e.name.as_str()), (key, name));
        s2.lock()
            .unwrap()
            .push(format!("{:?} existed={}", e.state, e.original.existed));
    }));
    let s = setting("language_list");
    reg.put(&s.key, &s.name, RawValue::dword(0));
    let p = plan(&reg, &s, &EN);
    let id = apply(&reg, &jp, &s, &p.plan_id, &EN, 40)
        .unwrap()
        .entry
        .unwrap()
        .id;
    restore(&reg, &jp, &catalog(), &id, false, &EN, 41).unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        ["Pending existed=true", "RestorePending existed=true"]
    );
    let names: Vec<String> = std::fs::read_dir(jp.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["journal.json"]);
}

#[test]
fn failed_verification_is_reported_not_claimed() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::new(FakeState {
        corrupt_writes: true,
        ..Default::default()
    });
    let s = setting("online_speech");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let p = plan(&reg, &s, &EN);
    let o = apply(&reg, &jp, &s, &p.plan_id, &EN, 50).unwrap();
    assert_eq!((o.ok, o.code.as_str()), (false, "verify_failed"));
    assert!(o
        .message
        .starts_with("Verification failed: reading back gave"));
    let e = o.entry.unwrap();
    assert_eq!(
        (e.state, e.verified),
        (EntryState::VerifyFailed, Some(false))
    );
    assert_ne!(e.readback.as_ref().unwrap().data, e.written.data);
    reg.configure(|st| st.corrupt_writes = false);
    let r = restore(&reg, &jp, &catalog(), &e.id, false, &EN, 51).unwrap();
    assert!(r.ok, "{}", r.message);
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(1)));
}

#[test]
fn failed_write_is_journalled_and_not_restorable() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::new(FakeState {
        fail_writes: true,
        ..Default::default()
    });
    let s = setting("app_launches");
    let p = plan(&reg, &s, &EN);
    let o = apply(&reg, &jp, &s, &p.plan_id, &EN, 60).unwrap();
    assert_eq!((o.ok, o.code.as_str()), (false, "write_failed"));
    let e = o.entry.unwrap();
    assert_eq!(e.state, EntryState::WriteFailed);
    assert_eq!(e.error.as_deref(), Some("simulated write failure"));
    let r = restore(&reg, &jp, &catalog(), &e.id, false, &EN, 61).unwrap();
    assert_eq!(r.code, "nothing_written");
}

#[test]
fn restore_refuses_a_value_changed_by_someone_else_unless_confirmed() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("app_launches");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let p = plan(&reg, &s, &EN);
    let id = apply(&reg, &jp, &s, &p.plan_id, &EN, 70)
        .unwrap()
        .entry
        .unwrap()
        .id;
    reg.put(&s.key, &s.name, RawValue::dword(5));
    let r = restore(&reg, &jp, &catalog(), &id, false, &EN, 71).unwrap();
    assert_eq!((r.ok, r.code.as_str()), (false, "conflict"));
    assert!(r.message.contains("changed by someone else"));
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(5)));
    let r = restore(&reg, &jp, &catalog(), &id, true, &EN, 72).unwrap();
    assert!(r.ok, "{}", r.message);
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(1)));
    let e = read_journal(&jp).unwrap().entries.remove(0);
    assert!(e.restore.unwrap().forced);
}

#[test]
fn restore_when_the_original_is_back_writes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("app_launches");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let p = plan(&reg, &s, &EN);
    let id = apply(&reg, &jp, &s, &p.plan_id, &EN, 80)
        .unwrap()
        .entry
        .unwrap()
        .id;
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let r = restore(&reg, &jp, &catalog(), &id, false, &EN, 81).unwrap();
    assert_eq!((r.ok, r.code.as_str()), (true, "already_original"));
}

#[test]
fn no_change_and_unexpected_types_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("language_list");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let p = plan(&reg, &s, &EN);
    assert_eq!(p.blocked.as_ref().unwrap().code, "no_change");
    assert_eq!(
        apply(&reg, &jp, &s, &p.plan_id, &EN, 90).unwrap().code,
        "no_change"
    );
    let sz = RawValue {
        vtype: REG_SZ,
        data: vec![b'1', 0, 0, 0],
    };
    reg.put(&s.key, &s.name, sz.clone());
    let p = plan(&reg, &s, &EN);
    assert_eq!(p.blocked.unwrap().code, "unexpected_type");
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(sz));
    assert!(!jp.exists());
}

#[test]
fn journal_keeps_exact_type_and_data_of_any_original() {
    let d = tempfile::tempdir().unwrap();
    let jp = journal(d.path());
    let reg = MemRegistry::empty();
    let s = setting("online_speech");
    reg.put(&s.key, &s.name, RawValue::dword(0x1234_5678));
    let p = plan(&reg, &s, &EN);
    assert_eq!(p.current_state, "Unknown value 305419896");
    let id = apply(&reg, &jp, &s, &p.plan_id, &EN, 95)
        .unwrap()
        .entry
        .unwrap()
        .id;
    let text = std::fs::read_to_string(&jp).unwrap();
    assert!(text.contains("\"data\": \"78563412\""), "{text}");
    restore(&reg, &jp, &catalog(), &id, false, &EN, 96).unwrap();
    assert_eq!(
        reg.get(&s.key, &s.name),
        Read::Ok(RawValue {
            vtype: REG_DWORD,
            data: vec![0x78, 0x56, 0x34, 0x12]
        })
    );
}

#[test]
fn simulated_registry_file_persists_writes() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("fake.json");
    std::fs::write(
        &f,
        r#"{ "description": "test", "keys": { "HKCU\\Control Panel\\International\\User Profile": { "HttpAcceptLanguageOptOut": { "type": 4, "data": "00000000" } } } }"#,
    )
    .unwrap();
    let reg = MemRegistry::open(&f).unwrap();
    let s = setting("language_list");
    let p = plan(&reg, &s, &EN);
    assert_eq!(p.current_state, "On");
    apply(
        &reg,
        &change::journal_path(d.path()),
        &s,
        &p.plan_id,
        &EN,
        1,
    )
    .unwrap();
    let again = MemRegistry::open(&f).unwrap();
    assert_eq!(again.get(&s.key, &s.name), Read::Ok(RawValue::dword(1)));
}

#[test]
fn catalog_is_small_per_user_and_documented() {
    let c = catalog();
    assert!((3..=6).contains(&c.len()));
    let forbidden = [
        "defender",
        "firewall",
        "windowsupdate",
        "update",
        "services",
        "apphost",
        "smartscreen",
        "policies",
        "currentcontrolset",
        "security",
    ];
    for s in &c {
        assert!(s.key.starts_with(r"HKCU\"), "{}", s.key);
        let k = s.key.to_ascii_lowercase();
        for f in forbidden {
            assert!(!k.contains(f), "{} contains {f}", s.key);
        }
        assert!(
            s.doc.starts_with("https://learn.microsoft.com/"),
            "{}",
            s.doc
        );
        assert_ne!(s.on, s.off);
        for lang in [Lang::En, Lang::De] {
            let tx = Tx(lang);
            for part in ["title", "meaning", "change"] {
                let k = format!("{}.{part}", s.id);
                assert_ne!(tx.t(&k), k, "missing text {k}");
            }
        }
    }
}

#[cfg(not(windows))]
#[test]
fn changes_are_not_available_on_this_system() {
    let d = tempfile::tempdir().unwrap();
    let args = serde_json::json!({ "lang": "en", "setting": "language_list" });
    let e = openprivacy_core::service::dispatch(d.path(), "change_plan", &args).unwrap_err();
    assert!(
        e.starts_with("Changes are not available on this system"),
        "{e}"
    );
    for cmd in ["change_apply", "change_restore"] {
        let e = openprivacy_core::service::dispatch(d.path(), cmd, &args).unwrap_err();
        assert!(e.contains("not available on this system"), "{e}");
    }
    let l = openprivacy_core::service::dispatch(d.path(), "change_list", &args).unwrap();
    assert_eq!(l["available"], false);
    assert_eq!(l["settings"].as_array().unwrap().len(), 4);
    let j = openprivacy_core::service::dispatch(d.path(), "change_journal", &args).unwrap();
    assert_eq!(j["entries"].as_array().unwrap().len(), 0);
    let inv = openprivacy_core::service::dispatch(d.path(), "inventory", &args).unwrap();
    assert_eq!(inv["changes"]["available"], false);
}

fn windows(build: &str) -> MemRegistry {
    let reg = MemRegistry::empty();
    let data = build.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
    reg.put(
        change::WINDOWS_VERSION,
        "CurrentBuildNumber",
        RawValue {
            vtype: REG_SZ,
            data: data.collect(),
        },
    );
    reg
}

#[test]
fn start_recommendations_exist_only_in_windows_11() {
    let s = setting("start_recommendations");
    for reg in [windows("19045"), windows("x"), MemRegistry::empty()] {
        reg.put(&s.key, &s.name, RawValue::dword(1));
        let p = plan(&reg, &s, &EN);
        assert!(!p.can_apply);
        assert_eq!(p.blocked.unwrap().code, "unsupported");
        let items = openprivacy_core::windows::inventory(&reg, &EN);
        let i = items.iter().find(|i| i.id == s.id).unwrap();
        assert_eq!(i.state, openprivacy_core::model::State::Unavailable);
        assert!(i.setting.is_none());
        assert!(i.note.as_ref().unwrap().contains("only in Windows 11"));
    }
    let d = tempfile::tempdir().unwrap();
    let reg = windows("22000");
    let p = plan(&reg, &s, &EN);
    assert!(p.can_apply, "{:?}", p.blocked);
    let o = apply(&reg, &journal(d.path()), &s, &p.plan_id, &EN, 1).unwrap();
    assert!(o.ok, "{}", o.message);
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(0)));
}

#[test]
fn the_unconfirmed_start_policy_is_shown_and_does_not_block() {
    let s = setting("start_recommendations");
    let reg = windows("26200");
    reg.put(&s.key, &s.name, RawValue::dword(1));
    let note = |reg: &MemRegistry| {
        let items = openprivacy_core::windows::inventory(reg, &EN);
        items.into_iter().find(|i| i.id == s.id).unwrap().note
    };
    assert_eq!(note(&reg), None);
    reg.put(
        change::START_POLICY_DEVICE,
        "HideRecommendedSection",
        RawValue::dword(1),
    );
    let n = note(&reg).unwrap();
    assert!(
        n.starts_with("Possibly managed by your organisation: HKLM"),
        "{n}"
    );
    let p = plan(&reg, &s, &EN);
    assert!(p.can_apply && !p.managed);
    assert_eq!(p.policies[0].effect, change::Effect::Noted);
}
