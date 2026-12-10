use openvault_core::crypto::{KdfParams, MIN_M_KIB, TAG};
use openvault_core::item::Item;
use openvault_core::vault::*;

const FAST: KdfParams = KdfParams {
    m_kib: MIN_M_KIB,
    t: 1,
    p: 1,
};

fn sample() -> (Vec<u8>, Vault) {
    let mut v = Vault::create("correct horse", FAST, 1_700_000_000_000).unwrap();
    let mut it = Item::new("id1".into(), 1);
    it.title = "Synthetic Mail".into();
    it.password = "SYNTH-pw-7781".into();
    v.payload.items.push(it);
    let bytes = v.seal().unwrap();
    (bytes, v)
}

#[test]
fn round_trip() {
    let (bytes, _) = sample();
    assert_eq!(&bytes[..8], &MAGIC);
    let v = Vault::open(&bytes, "correct horse").unwrap();
    assert_eq!(v.payload.items.len(), 1);
    assert_eq!(v.payload.items[0].password, "SYNTH-pw-7781");
    assert_eq!(v.header.kdf, FAST);
    assert!(
        !bytes.windows(13).any(|w| w == b"SYNTH-pw-7781"),
        "plaintext in file"
    );
    assert!(
        !bytes.windows(14).any(|w| w == b"Synthetic Mail"),
        "title in file"
    );
}

#[test]
fn every_save_uses_a_fresh_nonce() {
    let (a, mut v) = sample();
    let b = v.seal().unwrap();
    assert_eq!(a[..OFF_PAYLOAD_NONCE], b[..OFF_PAYLOAD_NONCE]);
    assert_ne!(
        a[OFF_PAYLOAD_NONCE..HEADER_LEN],
        b[OFF_PAYLOAD_NONCE..HEADER_LEN]
    );
    assert_ne!(a[HEADER_LEN..], b[HEADER_LEN..]);
}

#[test]
fn wrong_password() {
    let (bytes, _) = sample();
    let e = Vault::open(&bytes, "correct horsE").err().unwrap();
    assert_eq!(e.code, "wrong_password_or_damaged");
    assert!(!e.message.contains("horsE"));
    assert_eq!(Vault::open(&bytes, "").err().unwrap().code, "required");
}

fn field_of(off: usize) -> &'static str {
    match off {
        0..=7 => "magic",
        8..=9 => "version",
        10 => "kdf_id",
        11..=22 => "kdf_params",
        23 => "salt_len",
        24..=55 => "salt",
        56 => "cipher",
        57..=72 => "vault_id",
        73..=96 => "wrap_nonce",
        97..=144 => "wrapped_key",
        _ => "payload_nonce",
    }
}

#[test]
fn every_header_byte_is_authenticated() {
    let (bytes, _) = sample();
    let mut seen = std::collections::BTreeMap::new();
    for off in 0..HEADER_LEN {
        let mut t = bytes.clone();
        t[off] ^= 0x01;
        let e = Vault::open(&t, "correct horse")
            .err()
            .unwrap_or_else(|| panic!("byte {off} ({}) not detected", field_of(off)));
        let want: &[&str] = match field_of(off) {
            "magic" => &["not_a_vault"],
            "version" => &["unsupported_version"],
            "kdf_id" | "cipher" => &["unsupported_algorithm"],
            "salt_len" => &["damaged"],
            "kdf_params" => &["wrong_password_or_damaged", "damaged"],
            "payload_nonce" => &["damaged"],
            _ => &["wrong_password_or_damaged"],
        };
        assert!(
            want.contains(&e.code),
            "byte {off} ({}): {}",
            field_of(off),
            e.code
        );
        seen.insert(field_of(off), e.code);
    }
    assert_eq!(seen.len(), 11);
}

#[test]
fn header_field_values_changed_consistently_are_detected() {
    let (bytes, _) = sample();
    let mut t = bytes.clone();
    t[OFF_M..OFF_M + 4].copy_from_slice(&(MIN_M_KIB * 2).to_le_bytes());
    assert_eq!(
        Vault::open(&t, "correct horse").err().unwrap().code,
        "wrong_password_or_damaged"
    );
    let mut t = bytes.clone();
    t[OFF_T..OFF_T + 4].copy_from_slice(&2u32.to_le_bytes());
    assert_eq!(
        Vault::open(&t, "correct horse").err().unwrap().code,
        "wrong_password_or_damaged"
    );
    let mut t = bytes.clone();
    t[OFF_M..OFF_M + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    let e = Vault::open(&t, "correct horse").err().unwrap();
    assert_eq!(
        (e.code, e.params["reason"].as_str()),
        ("damaged", Some("kdf_params"))
    );
    let mut t = bytes.clone();
    t[OFF_ID] ^= 0xff;
    assert_eq!(
        Vault::open(&t, "correct horse").err().unwrap().code,
        "wrong_password_or_damaged"
    );
    let mut t = bytes.clone();
    t[OFF_VERSION..OFF_VERSION + 2].copy_from_slice(&2u16.to_le_bytes());
    let e = Vault::open(&t, "correct horse").err().unwrap();
    assert_eq!(
        (e.code, e.params["version"].as_u64()),
        ("unsupported_version", Some(2))
    );
}

#[test]
fn ciphertext_and_tag_tampering() {
    let (bytes, _) = sample();
    let n = bytes.len();
    for off in [
        HEADER_LEN,
        HEADER_LEN + 1,
        (HEADER_LEN + n) / 2,
        n - TAG - 1,
        n - TAG,
        n - 1,
    ] {
        let mut t = bytes.clone();
        t[off] ^= 0x40;
        let e = Vault::open(&t, "correct horse").err().unwrap();
        assert_eq!(
            (e.code, e.params["reason"].as_str()),
            ("damaged", Some("payload")),
            "offset {off}"
        );
    }
    let mut t = bytes.clone();
    t.push(0);
    assert_eq!(
        Vault::open(&t, "correct horse").err().unwrap().code,
        "damaged"
    );
    for cut in [
        n - 1,
        HEADER_LEN + TAG,
        HEADER_LEN + TAG - 1,
        HEADER_LEN,
        20,
        8,
    ] {
        let e = Vault::open(&bytes[..cut], "correct horse").err().unwrap();
        assert_eq!(e.code, "damaged", "cut {cut}");
    }
    assert_eq!(
        Vault::open(&bytes[..4], "correct horse")
            .err()
            .unwrap()
            .code,
        "not_a_vault"
    );
    assert_eq!(
        Vault::open(b"hello world, not a vault at all", "x")
            .err()
            .unwrap()
            .code,
        "not_a_vault"
    );
}

#[test]
fn swapping_payloads_between_vaults_is_detected() {
    let (a, _) = sample();
    let (b, _) = sample();
    let mut mixed = a[..HEADER_LEN].to_vec();
    mixed.extend_from_slice(&b[HEADER_LEN..]);
    assert_eq!(
        Vault::open(&mixed, "correct horse").err().unwrap().code,
        "damaged"
    );
}

#[test]
fn password_change_rewraps_the_same_key() {
    let (_, mut v) = sample();
    let old_id = v.header.vault_id;
    let old_salt = v.header.salt;
    assert!(v.verify_password("correct horse").unwrap());
    assert!(!v.verify_password("wrong").unwrap());
    let strong = KdfParams {
        m_kib: MIN_M_KIB * 2,
        t: 2,
        p: 1,
    };
    v.change_password("battery staple", strong).unwrap();
    assert_ne!(v.header.salt, old_salt);
    assert_eq!(v.header.vault_id, old_id);
    let bytes = v.seal().unwrap();
    assert_eq!(
        Vault::open(&bytes, "correct horse").err().unwrap().code,
        "wrong_password_or_damaged"
    );
    let w = Vault::open(&bytes, "battery staple").unwrap();
    assert_eq!(w.header.kdf, strong);
    assert_eq!(w.payload.items[0].password, "SYNTH-pw-7781");
    let older = v.reopen(&bytes).unwrap();
    assert_eq!(older.payload.items.len(), 1);
}

#[test]
fn reopen_refuses_other_vaults() {
    let (_, v) = sample();
    let (other, _) = sample();
    assert_eq!(v.reopen(&other).err().unwrap().code, "other_vault");
}

#[test]
fn default_kdf_is_argon2id_64mib() {
    let k = KdfParams::default();
    assert_eq!((k.m_kib, k.t, k.p), (65536, 3, 1));
    assert!(!k.is_weak());
}
