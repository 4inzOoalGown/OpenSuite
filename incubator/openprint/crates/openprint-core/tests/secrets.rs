use openprint_core::secrets::{Backend, Keychain};

#[test]
fn system_keychain_roundtrip_when_available() {
    let k = Keychain { disabled: false };
    let account = format!("test:{}", std::process::id());
    match k.set(&account, "SYNTHETIC-SECRET") {
        Ok(()) => {
            assert_eq!(
                k.get(&account).unwrap().as_deref(),
                Some("SYNTHETIC-SECRET")
            );
            k.delete(&account).unwrap();
            assert_eq!(k.get(&account).unwrap(), None);
            eprintln!("system keychain: round trip verified");
        }
        Err(e) => {
            assert_eq!(e.code, "keychain_unavailable");
            eprintln!(
                "system keychain not available here ({}); round trip not verified",
                e.message
            );
        }
    }
}
