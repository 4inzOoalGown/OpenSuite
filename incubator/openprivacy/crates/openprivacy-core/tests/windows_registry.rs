#![cfg(windows)]

use openprivacy_core::change::{
    apply, catalog, plan, read_journal, restore, EntryState, PolicyKind, PolicyRule, Registry,
    Setting,
};
use openprivacy_core::reg::{RawValue, Read, REG_DWORD};
use openprivacy_core::regwrite::WinRegistry;
use openprivacy_core::text::{Lang, Tx};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const EN: Tx = Tx(Lang::En);
const PARENT: &str = r"Software\OpenPrivacyTest";

struct FixtureKey {
    sub: String,
}

impl FixtureKey {
    fn new() -> FixtureKey {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sub = format!(r"{PARENT}\t{}-{nanos:x}", std::process::id());
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        assert!(
            hkcu.open_subkey(&sub).is_err(),
            "fixture key exists already"
        );
        hkcu.create_subkey(&sub).unwrap();
        FixtureKey { sub }
    }

    fn full(&self, rest: &str) -> String {
        format!(r"HKCU\{}{rest}", self.sub)
    }

    fn raw(&self, rest: &str, name: &str) -> Option<winreg::RegValue<'static>> {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(format!("{}{rest}", self.sub), KEY_READ)
            .ok()?
            .get_raw_value(name)
            .ok()
    }

    fn put(&self, rest: &str, name: &str, v: u32) {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(format!("{}{rest}", self.sub), KEY_WRITE)
            .unwrap();
        k.set_value(name, &v).unwrap();
    }
}

impl Drop for FixtureKey {
    fn drop(&mut self) {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(&self.sub);
        if let Ok(p) = hkcu.open_subkey(PARENT) {
            if p.enum_keys().next().is_none() && p.enum_values().next().is_none() {
                drop(p);
                let _ = hkcu.delete_subkey(PARENT);
            }
        }
    }
}

fn test_setting(fx: &FixtureKey) -> Setting {
    Setting {
        id: "fixture_probe".into(),
        key: fx.full(r"\Prefs"),
        name: "Probe".into(),
        on: 1,
        off: 0,
        policies: vec![PolicyRule {
            key: fx.full(r"\Policy"),
            name: "Managed".into(),
            kind: PolicyKind::AnyValue,
        }],
        min_build: None,
        doc: "https://learn.microsoft.com/".into(),
    }
}

#[test]
fn real_registry_backend_on_a_disposable_hkcu_fixture_key() {
    let real: Vec<(String, String)> = catalog().into_iter().map(|s| (s.key, s.name)).collect();
    let fx = FixtureKey::new();
    let s = test_setting(&fx);
    assert!(!real.iter().any(|(k, _)| k.eq_ignore_ascii_case(&s.key)));
    let reg = WinRegistry::new(vec![(s.key.clone(), s.name.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let jp = dir.path().join("journal.json");
    let mut setting_list = catalog();
    setting_list.push(s.clone());

    let p = plan(&reg, &s, &EN);
    assert!(p.can_apply, "{:?}", p.blocked);
    assert_eq!(p.current_display, "not present");
    let o = apply(&reg, &jp, &s, &p.plan_id, &EN, 1).unwrap();
    assert!(o.ok, "{}", o.message);
    let v = fx.raw(r"\Prefs", "Probe").unwrap();
    assert_eq!(
        (v.vtype.clone() as u32, v.bytes.to_vec()),
        (REG_DWORD, vec![0, 0, 0, 0])
    );
    let id = o.entry.unwrap().id;
    let r = restore(&reg, &jp, &setting_list, &id, false, &EN, 2).unwrap();
    assert!(r.ok, "{}", r.message);
    assert!(
        fx.raw(r"\Prefs", "Probe").is_none(),
        "restore deletes an absent original"
    );

    fx.put(r"\Prefs", "Probe", 0x1234_5678);
    let p = plan(&reg, &s, &EN);
    let o = apply(&reg, &jp, &s, &p.plan_id, &EN, 3).unwrap();
    assert!(o.ok, "{}", o.message);
    assert_eq!(reg.get(&s.key, &s.name), Read::Ok(RawValue::dword(0)));
    let id = o.entry.unwrap().id;
    fx.put(r"\Prefs", "Probe", 9);
    let r = restore(&reg, &jp, &setting_list, &id, false, &EN, 4).unwrap();
    assert_eq!(r.code, "conflict");
    let r = restore(&reg, &jp, &setting_list, &id, true, &EN, 5).unwrap();
    assert!(r.ok, "{}", r.message);
    let v = fx.raw(r"\Prefs", "Probe").unwrap();
    assert_eq!(
        (v.vtype.clone() as u32, v.bytes.to_vec()),
        (REG_DWORD, vec![0x78, 0x56, 0x34, 0x12])
    );
    let j = read_journal(&jp).unwrap();
    assert!(j.entries.iter().all(|e| e.state == EntryState::Restored));

    fx.put(r"\Policy", "Managed", 1);
    let p = plan(&reg, &s, &EN);
    assert_eq!(p.blocked.unwrap().code, "policy_managed");

    assert!(reg
        .set(&s.key, "Other", &RawValue::dword(1))
        .unwrap_err()
        .starts_with("refused"));
    assert!(reg
        .set(
            r"HKLM\SOFTWARE\OpenPrivacyTest",
            "Probe",
            &RawValue::dword(1)
        )
        .unwrap_err()
        .starts_with("refused"));
    let foreign = WinRegistry::new(real);
    assert!(foreign
        .set(&s.key, &s.name, &RawValue::dword(1))
        .unwrap_err()
        .starts_with("refused"));
}
