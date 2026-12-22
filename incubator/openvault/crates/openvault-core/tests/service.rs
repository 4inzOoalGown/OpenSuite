use openvault_core::crypto::{KdfParams, MIN_M_KIB};
use openvault_core::service::{Clock, Host, MemoryClipboard, SLEEP_GAP_MS};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

const FAST: KdfParams = KdfParams {
    m_kib: MIN_M_KIB,
    t: 1,
    p: 1,
};
const PW: &str = "Synthetic-Master-Pw-42";

struct Fake(AtomicI64);
impl Clock for Fake {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}
impl Fake {
    fn add(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

struct T {
    dir: tempfile::TempDir,
    h: Host,
    clock: Arc<Fake>,
    clip: Arc<MemoryClipboard>,
}

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(Fake(AtomicI64::new(1_796_299_200_000)));
    let clip = Arc::new(MemoryClipboard::default());
    let h = Host::new(dir.path().join("vault.ovault"), clock.clone(), clip.clone());
    h.run(
        "create",
        &json!({ "password": PW, "kdf": FAST, "allow_weak": true }),
    )
    .unwrap();
    T {
        dir,
        h,
        clock,
        clip,
    }
}

fn pass(t: &T, ms: i64) -> Option<&'static str> {
    let mut left = ms;
    let mut out = None;
    while left > 0 {
        let step = left.min(1000);
        t.clock.add(step);
        left -= step;
        if let Some(r) = t.h.tick() {
            out.get_or_insert(r);
        }
    }
    out
}

fn call(h: &Host, cmd: &str, args: Value) -> Value {
    h.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
}

fn code(h: &Host, cmd: &str, args: Value) -> String {
    h.run(cmd, &args).unwrap_err().code.to_string()
}

fn add_login(h: &Host, title: &str, user: &str, pw: &str) -> String {
    call(h, "add", json!({ "item": { "title": title, "username": user, "password": pw, "urls": ["https://example.test/login"] } }))["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn create_refuses_weak_kdf_without_confirmation_and_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let h = Host::system(
        dir.path().join("v.ovault"),
        Arc::new(MemoryClipboard::default()),
    );
    assert_eq!(
        code(&h, "create", json!({ "password": "x", "kdf": FAST })),
        "kdf_weak"
    );
    assert_eq!(
        code(
            &h,
            "create",
            json!({ "password": "", "kdf": FAST, "allow_weak": true })
        ),
        "required"
    );
    assert_eq!(
        code(
            &h,
            "create",
            json!({ "password": "x", "kdf": { "m_kib": 1024, "t": 1, "p": 1 }, "allow_weak": true })
        ),
        "kdf_out_of_bounds"
    );
    assert!(!dir.path().join("v.ovault").exists());
    call(
        &h,
        "create",
        json!({ "password": "x", "kdf": FAST, "allow_weak": true }),
    );
    assert_eq!(
        code(
            &h,
            "create",
            json!({ "password": "y", "kdf": FAST, "allow_weak": true })
        ),
        "vault_exists"
    );
}

#[test]
fn list_and_detail_carry_no_secrets_reveal_does() {
    let t = setup();
    let id = add_login(
        &t.h,
        "Synthetic Bank",
        "jane.synthetic",
        "Zq9!synthetic-SECRET-pw",
    );
    call(
        &t.h,
        "update",
        json!({ "id": id, "item": { "notes": "SECRET-NOTE-123", "totp": "otpauth://totp/Bank:jane?secret=JBSWY3DPEHPK3PXP&issuer=Bank" } }),
    );
    let list = call(&t.h, "list", json!({}));
    let get = call(&t.h, "get", json!({ "id": id }));
    for v in [&list, &get] {
        let s = v.to_string();
        assert!(
            !s.contains("SECRET") && !s.contains("JBSWY3DPEHPK3PXP"),
            "{s}"
        );
    }
    assert_eq!(get["has_password"], true);
    assert_eq!(get["totp_info"]["issuer"], "Bank");
    assert_eq!(list["items"][0]["title"], "Synthetic Bank");
    assert_eq!(
        call(&t.h, "reveal", json!({ "id": id, "field": "password" }))["value"],
        "Zq9!synthetic-SECRET-pw"
    );
    assert_eq!(
        call(&t.h, "reveal", json!({ "id": id, "field": "notes" }))["value"],
        "SECRET-NOTE-123"
    );
    let code = call(&t.h, "reveal", json!({ "id": id, "field": "totp_code" }));
    assert_eq!(code["code"].as_str().unwrap().len(), 6);
    assert_eq!(code["period"], 30);
}

#[test]
fn update_keeps_untouched_fields_and_records_history() {
    let t = setup();
    let id = add_login(&t.h, "Mail", "u", "first-password-1");
    t.clock.add(1000);
    call(
        &t.h,
        "update",
        json!({ "id": id, "item": { "title": "Mail 2" } }),
    );
    assert_eq!(
        call(&t.h, "reveal", json!({ "id": id, "field": "password" }))["value"],
        "first-password-1"
    );
    call(
        &t.h,
        "update",
        json!({ "id": id, "item": { "password": "second-password-2" } }),
    );
    let h = call(&t.h, "reveal", json!({ "id": id, "field": "history" }));
    assert_eq!(h["value"][0]["password"], "first-password-1");
    let d = call(&t.h, "get", json!({ "id": id }));
    assert_eq!(
        (d["title"].as_str(), d["history"].as_u64()),
        (Some("Mail 2"), Some(1))
    );
    assert_eq!(
        code(&t.h, "update", json!({ "id": id, "item": { "title": "" } })),
        "required"
    );
    assert_eq!(call(&t.h, "get", json!({ "id": id }))["title"], "Mail 2");
    assert_eq!(
        code(&t.h, "update", json!({ "id": id, "item": { "bogus": 1 } })),
        "invalid"
    );
}

#[test]
fn copy_puts_value_on_clipboard_and_clears_only_our_value() {
    let t = setup();
    let id = add_login(&t.h, "Shop", "buyer", "clip-SECRET-1");
    let r = call(&t.h, "copy", json!({ "id": id, "field": "password" }));
    assert_eq!(r["clear_in_ms"], 30_000);
    assert_eq!(t.clip.get_text().as_deref(), Some("clip-SECRET-1"));
    assert_eq!(pass(&t, 29_000), None);
    assert_eq!(t.clip.get_text().as_deref(), Some("clip-SECRET-1"));
    pass(&t, 1_000);
    assert_eq!(t.clip.get_text(), None);
    call(&t.h, "copy", json!({ "id": id, "field": "username" }));
    openvault_core::service::Clipboard::set(&*t.clip, "something the user copied later").unwrap();
    assert_eq!(pass(&t, 31_000), None);
    assert_eq!(
        t.clip.get_text().as_deref(),
        Some("something the user copied later")
    );
    assert_eq!(
        code(&t.h, "copy", json!({ "id": id, "field": "notes" })),
        "nothing_to_copy"
    );
}

trait Text {
    fn get_text(&self) -> Option<String>;
}
impl Text for MemoryClipboard {
    fn get_text(&self) -> Option<String> {
        openvault_core::service::Clipboard::get(self).map(|s| s.to_string())
    }
}

#[test]
fn idle_lock_sleep_lock_and_manual_lock() {
    let t = setup();
    let id = add_login(&t.h, "A", "b", "c-password");
    call(
        &t.h,
        "save_settings",
        json!({ "settings": { "lock_minutes": 2, "clipboard_seconds": 60, "lock_on_sleep": true } }),
    );
    call(&t.h, "copy", json!({ "id": id, "field": "password" }));
    assert_eq!(pass(&t, 60_000), None);
    call(&t.h, "status", json!({}));
    call(&t.h, "totp_codes", json!({}));
    assert_eq!(pass(&t, 59_000), None);
    let st = call(&t.h, "status", json!({}));
    assert_eq!(st["lock_in_ms"], 1000);
    assert_eq!(pass(&t, 1_000), Some("idle"));
    assert_eq!(
        t.clip.get_text(),
        None,
        "locking clears our clipboard value"
    );
    let st = call(&t.h, "status", json!({}));
    assert_eq!(
        (
            st["unlocked"].as_bool(),
            st["lock_reason"].as_str(),
            st["items"].is_null()
        ),
        (Some(false), Some("idle"), true)
    );
    for (cmd, a) in [
        ("list", json!({})),
        ("reveal", json!({ "id": id, "field": "password" })),
        ("copy", json!({ "id": id, "field": "password" })),
        ("report", json!({})),
        ("totp_codes", json!({})),
    ] {
        assert_eq!(code(&t.h, cmd, a), "locked", "{cmd}");
    }
    call(&t.h, "unlock", json!({ "password": PW }));
    t.h.tick();
    t.clock.add(SLEEP_GAP_MS + 1);
    assert_eq!(t.h.tick(), Some("sleep"));
    call(&t.h, "unlock", json!({ "password": PW }));
    call(
        &t.h,
        "save_settings",
        json!({ "settings": { "lock_minutes": 60, "clipboard_seconds": 30, "lock_on_sleep": false } }),
    );
    t.h.tick();
    t.clock.add(SLEEP_GAP_MS + 1);
    assert_eq!(t.h.tick(), None);
    call(&t.h, "lock", json!({}));
    assert_eq!(call(&t.h, "status", json!({}))["lock_reason"], "manual");
}

#[test]
fn wrong_password_is_distinct_from_damage_and_errors_hide_the_password() {
    let t = setup();
    call(&t.h, "lock", json!({}));
    let e =
        t.h.run("unlock", &json!({ "password": "Synthetic-Master-Pw-43" }))
            .unwrap_err();
    assert_eq!(e.code, "wrong_password_or_damaged");
    assert!(!e.to_json().contains("Synthetic-Master"));
    let path = t.dir.path().join("vault.ovault");
    let mut b = std::fs::read(&path).unwrap();
    let n = b.len();
    b[n - 3] ^= 1;
    std::fs::write(&path, &b).unwrap();
    assert_eq!(code(&t.h, "unlock", json!({ "password": PW })), "damaged");
    std::fs::write(&path, b"plain text").unwrap();
    assert_eq!(
        code(&t.h, "unlock", json!({ "password": PW })),
        "not_a_vault"
    );
    let st = call(&t.h, "status", json!({}));
    assert_eq!(st["header_error"]["code"], "not_a_vault");
}

#[test]
fn change_password_and_kdf() {
    let t = setup();
    add_login(&t.h, "A", "b", "c-password");
    assert_eq!(
        code(
            &t.h,
            "change_password",
            json!({ "current": "nope", "new": "n2" })
        ),
        "wrong_password"
    );
    let strong = json!({ "m_kib": MIN_M_KIB * 2, "t": 2, "p": 1 });
    assert_eq!(
        code(
            &t.h,
            "change_password",
            json!({ "current": PW, "new": "n2", "kdf": strong })
        ),
        "kdf_weak"
    );
    let r = call(
        &t.h,
        "change_password",
        json!({ "current": PW, "new": "New-Synthetic-Pw", "kdf": strong, "allow_weak": true }),
    );
    assert_eq!(r["kdf"]["m_kib"], MIN_M_KIB * 2);
    call(&t.h, "lock", json!({}));
    assert_eq!(
        code(&t.h, "unlock", json!({ "password": PW })),
        "wrong_password_or_damaged"
    );
    call(&t.h, "unlock", json!({ "password": "New-Synthetic-Pw" }));
    assert_eq!(
        call(&t.h, "list", json!({}))["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let st = call(&t.h, "status", json!({}));
    assert_eq!(st["kdf"]["t"], 2);
}

#[test]
fn folders_tags_favourites() {
    let t = setup();
    let a = add_login(&t.h, "A", "", "pw-a-1234");
    let b = add_login(&t.h, "B", "", "pw-b-1234");
    call(&t.h, "add_folder", json!({ "name": "Work" }));
    assert_eq!(
        code(&t.h, "add_folder", json!({ "name": "work" })),
        "folder_exists"
    );
    call(&t.h, "move", json!({ "ids": [a, b], "folder": "Work" }));
    call(
        &t.h,
        "update",
        json!({ "id": a, "item": { "tags": ["Finance", "finance", "Shared"] } }),
    );
    call(&t.h, "set_favourite", json!({ "id": b, "favourite": true }));
    call(
        &t.h,
        "rename_folder",
        json!({ "from": "Work", "to": "Office" }),
    );
    let l = call(&t.h, "list", json!({}));
    assert_eq!(l["folders"], json!([{ "name": "Office", "count": 2 }]));
    assert_eq!(
        l["tags"],
        json!([{ "name": "Finance", "count": 1 }, { "name": "Shared", "count": 1 }])
    );
    assert_eq!(l["items"][1]["favourite"], true);
    call(&t.h, "delete_folder", json!({ "name": "Office" }));
    let l = call(&t.h, "list", json!({}));
    assert_eq!(l["folders"], json!([]));
    assert_eq!(l["items"][0]["folder"], "");
    call(&t.h, "delete", json!({ "ids": [a] }));
    assert_eq!(
        call(&t.h, "list", json!({}))["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(code(&t.h, "get", json!({ "id": a })), "not_found");
}

#[test]
fn totp_codes_follow_the_clock() {
    let t = setup();
    let id = call(&t.h, "add", json!({ "item": { "title": "RFC", "totp": "otpauth://totp/RFC:test?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8" } }))["id"].as_str().unwrap().to_string();
    t.clock.0.store(59_000, Ordering::SeqCst);
    let c = call(&t.h, "totp_codes", json!({}));
    assert_eq!(c["codes"][0]["code"], "94287082");
    assert_eq!(c["codes"][0]["remaining"], 1);
    t.clock.0.store(1_111_111_109_000, Ordering::SeqCst);
    assert_eq!(
        call(&t.h, "reveal", json!({ "id": id, "field": "totp_code" }))["code"],
        "07081804"
    );
    assert_eq!(
        call(
            &t.h,
            "parse_otpauth",
            json!({ "uri": "otpauth://totp/A:b?secret=JBSWY3DPEHPK3PXP" })
        )["issuer"],
        "A"
    );
    assert_eq!(
        code(
            &t.h,
            "add",
            json!({ "item": { "title": "x", "totp": "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP" } })
        ),
        "totp_invalid"
    );
}

#[test]
fn security_report() {
    let t = setup();
    add_login(&t.h, "One", "u1", "password1");
    add_login(&t.h, "Two", "u2", "Shared-Long-Passphrase-Example-77");
    add_login(&t.h, "Three", "u3", "Shared-Long-Passphrase-Example-77");
    call(
        &t.h,
        "add",
        json!({ "item": { "title": "Plain", "username": "u", "password": "Xk7#pQ2!vL9@wR4$", "urls": ["http://intranet.example.test"] } }),
    );
    call(
        &t.h,
        "add",
        json!({ "item": { "kind": "note", "title": "Note", "notes": "n" } }),
    );
    t.clock.add(400 * 86_400_000);
    add_login(&t.h, "Fresh", "u4", "Another-Unique-Long-Passphrase-31");
    let r = call(&t.h, "report", json!({}));
    assert_eq!(r["logins"], 5);
    assert_eq!(
        r["weak"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["title"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["One"]
    );
    assert_eq!(r["reused"].as_array().unwrap().len(), 1);
    assert_eq!(r["reused"][0].as_array().unwrap().len(), 2);
    assert_eq!(r["old"].as_array().unwrap().len(), 4);
    assert_eq!(r["insecure_url"][0]["title"], "Plain");
    assert!(!r.to_string().contains("Shared-Long"));
}

fn write(dir: &Path, name: &str, s: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, s).unwrap();
    p.display().to_string()
}

#[test]
fn import_generic_bitwarden_keepassxc_keepass2() {
    let t = setup();
    let d = t.dir.path();
    let generic = write(d, "generic.csv", "\u{feff}Title,Username,Password,URL,Notes,Folder,Tags,TOTP\nMail,ann@example.test,pw-mail-1,https://mail.example.test,\"line1\nline2\",Personal,\"a, b\",JBSWY3DPEHPK3PXP\n,,,,,,,\n,bob,pw-2,https://shop.example.test/x,,,,\n,,,,only a note,,,\n");
    let bw = write(d, "bw.csv", "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\nSocial,1,login,Synthetic Social,,\"pin: 1234\",0,\"https://a.example.test,https://b.example.test\",carol,pw-bw-1,\n,,note,Synthetic Note,secret note text,,0,,,,\n,,card,Synthetic Card,,,0,,,,\n");
    let kx = write(d, "kx.csv", "\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\",\"Icon\",\"Last Modified\",\"Created\"\n\"Root/Email\",\"Synthetic KX\",\"dave\",\"pw-kx-1\",\"https://kx.example.test\",\"\",\"otpauth://totp/KX:dave?secret=JBSWY3DPEHPK3PXP\",\"0\",\"2024-01-01T00:00:00Z\",\"2024-01-01T00:00:00Z\"\n\"Root\",\"Top\",\"eve\",\"pw-kx-2\",\"\",\"\",\"not-a-secret!\",\"0\",\"\",\"\"\n");
    let k2 = write(d, "k2.csv", "\"Account\",\"Login Name\",\"Password\",\"Web Site\",\"Comments\"\n\"Synthetic K2\",\"frank\",\"pw-k2-1\",\"https://k2.example.test\",\"c\"\n");
    let p = call(
        &t.h,
        "import_preview",
        json!({ "path": generic, "format": "auto" }),
    );
    assert_eq!(p["format"], "generic");
    assert_eq!(p["items"], 2);
    assert_eq!(p["titles"][1]["title"], "shop.example.test");
    assert_eq!(p["problems"][0]["code"], "no_title");
    assert!(!p.to_string().contains("pw-mail-1"));
    assert_eq!(
        call(&t.h, "list", json!({}))["items"]
            .as_array()
            .unwrap()
            .len(),
        0,
        "preview writes nothing"
    );
    let p = call(&t.h, "import_preview", json!({ "path": bw }));
    assert_eq!(
        (
            p["format"].as_str(),
            p["logins"].as_u64(),
            p["notes"].as_u64()
        ),
        (Some("bitwarden"), Some(1), Some(1))
    );
    assert_eq!(p["problems"][0]["code"], "unsupported_type");
    let p = call(&t.h, "import_preview", json!({ "path": kx }));
    assert_eq!(
        (p["format"].as_str(), p["with_totp"].as_u64()),
        (Some("keepassxc"), Some(1))
    );
    assert_eq!(p["problems"][0]["code"], "totp_skipped");
    assert_eq!(p["folders"], json!(["Email"]));
    let p = call(&t.h, "import_preview", json!({ "path": k2 }));
    assert_eq!(p["format"], "keepass2");
    for f in [&generic, &bw, &kx, &k2] {
        call(&t.h, "import_commit", json!({ "path": f, "folder": "" }));
    }
    let l = call(&t.h, "list", json!({}));
    let items = l["items"].as_array().unwrap();
    assert_eq!(items.len(), 7);
    let find = |title: &str| {
        items
            .iter()
            .find(|i| i["title"] == title)
            .unwrap_or_else(|| panic!("{title}"))
            .clone()
    };
    let mail = find("Mail");
    assert_eq!(
        (
            mail["folder"].as_str(),
            mail["tags"].clone(),
            mail["has_totp"].as_bool()
        ),
        (Some("Personal"), json!(["a", "b"]), Some(true))
    );
    let id = mail["id"].as_str().unwrap();
    assert_eq!(
        call(&t.h, "reveal", json!({ "id": id, "field": "notes" }))["value"],
        "line1\nline2"
    );
    let social = find("Synthetic Social");
    assert_eq!(
        (social["favourite"].as_bool(), social["folder"].as_str()),
        (Some(true), Some("Social"))
    );
    let sid = social["id"].as_str().unwrap();
    assert_eq!(
        call(&t.h, "get", json!({ "id": sid }))["urls"],
        json!(["https://a.example.test", "https://b.example.test"])
    );
    assert_eq!(
        call(&t.h, "reveal", json!({ "id": sid, "field": "notes" }))["value"],
        "pin: 1234"
    );
    assert_eq!(find("Synthetic Note")["kind"], "note");
    assert_eq!(find("Synthetic KX")["folder"], "Email");
    assert_eq!(find("Top")["folder"], "");
    assert_eq!(find("Synthetic K2")["username"], "frank");
    let again = call(&t.h, "import_commit", json!({ "path": k2 }));
    assert_eq!(
        (again["imported"].as_u64(), again["duplicates"].as_u64()),
        (Some(0), Some(1))
    );
    let bad = write(d, "bad.csv", "a,b\n1,2\n");
    assert_eq!(
        code(&t.h, "import_preview", json!({ "path": bad })),
        "csv_no_columns"
    );
    assert_eq!(
        code(&t.h, "import_preview", json!({ "path": "relative.csv" })),
        "not_absolute"
    );
    std::fs::write(d.join("latin1.csv"), b"title,password\nCaf\xe9,x\n").unwrap();
    assert_eq!(
        code(
            &t.h,
            "import_preview",
            json!({ "path": d.join("latin1.csv").display().to_string() })
        ),
        "csv_not_utf8"
    );
}

#[test]
fn import_browser_exports() {
    let t = setup();
    let d = t.dir.path();
    let chromium = write(d, "chrome.csv", "name,url,username,password,note\nshop.example.test,https://shop.example.test/login,anna,pw-chrome-1,\"line1\nline2\"\n,https://forum.example.test/x,bob,pw-chrome-2,\n,android://c2lnbmF0dXJl==@com.example.app/,eve,pw-chrome-3,\n");
    let opera = write(
        d,
        "opera.csv",
        "\u{feff}\"name\",\"url\",\"username\",\"password\"\r\n\"a.example.test\",\"https://a.example.test/\",\"kim\",\"pw-opera-1\"\r\n",
    );
    let firefox = write(d, "firefox.csv", "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\"https://news.example.test\",\"carol\",\"pw-ff-1\",,\"https://news.example.test\",\"{11111111-1111-1111-1111-111111111111}\",\"1700000000000\",\"1710000000000\",\"1705000000000\"\n\"chrome://FirefoxAccounts\",\"0123abcd\",\"{\"\"token\"\":\"\"pw-ff-internal\"\"}\",\"Firefox Accounts credentials\",,\"{2}\",\"1700000000000\",\"1700000000000\",\"1700000000000\"\n\"http://router.example.test:8080\",\"admin\",\"pw-ff-2\",\"Router\",,\"{3}\",\"\",\"\",\"99999999999999999999\"\n\"https://later.example.test\",\"dora\",\"pw-ff-3\",,,\"{4}\",\"\",\"\",\"9000000000000\"\n");
    let apple = write(d, "Passwords.csv", "Title,URL,Username,Password,Notes,OTPAuth\nExample (dave),https://apple.example.test/,dave,pw-apple-1,a note,otpauth://totp/Example:dave?secret=JBSWY3DPEHPK3PXP&issuer=Example\nCounter,https://hotp.example.test/,erin,pw-apple-2,,otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP&counter=1\n");
    for (file, format, items, titles, problems) in [
        (
            &chromium,
            "chromium",
            3,
            json!(["shop.example.test", "forum.example.test", "com.example.app"]),
            json!([]),
        ),
        (&opera, "chromium", 1, json!(["a.example.test"]), json!([])),
        (
            &firefox,
            "firefox",
            3,
            json!([
                "news.example.test",
                "router.example.test:8080",
                "later.example.test"
            ]),
            json!([{ "row": 3, "code": "browser_internal", "field": null }]),
        ),
        (
            &apple,
            "apple",
            2,
            json!(["Example (dave)", "Counter"]),
            json!([{ "row": 3, "code": "totp_skipped", "field": "totp" }]),
        ),
    ] {
        let p = call(&t.h, "import_preview", json!({ "path": file }));
        assert_eq!(p["format"], format);
        assert_eq!(p["items"], items);
        let got: Vec<&Value> = p["titles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| &x["title"])
            .collect();
        assert_eq!(json!(got), titles);
        assert_eq!(p["problems"], problems);
        assert!(!p.to_string().contains("pw-"));
        assert_eq!(
            call(&t.h, "import_commit", json!({ "path": file }))["imported"],
            items
        );
        let again = call(&t.h, "import_preview", json!({ "path": file }));
        assert_eq!(
            (again["items"].as_u64(), again["duplicates"].as_u64()),
            (Some(0), Some(items))
        );
        assert!(Path::new(file).exists());
    }
    call(&t.h, "lock", json!({}));
    call(&t.h, "unlock", json!({ "password": PW }));
    let l = call(&t.h, "list", json!({}));
    let find = |user: &str| {
        l["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["username"] == user)
            .unwrap()
            .clone()
    };
    assert_eq!(find("carol")["password_changed"], 1_705_000_000_000i64);
    for u in ["admin", "dora", "anna"] {
        assert_eq!(find(u)["password_changed"], 1_796_299_200_000i64, "{u}");
    }
    let show = |user: &str, field: &str| {
        call(
            &t.h,
            "reveal",
            json!({ "id": find(user)["id"], "field": field }),
        )["value"]
            .clone()
    };
    assert_eq!(show("anna", "notes"), "line1\nline2");
    assert_eq!(show("carol", "password"), "pw-ff-1");
    assert_eq!(show("dave", "notes"), "a note");
    assert!(show("dave", "totp")
        .as_str()
        .unwrap()
        .contains("secret=JBSWY3DPEHPK3PXP"));
    assert_eq!(show("erin", "totp"), "");
}

#[test]
fn similar_headers_of_other_managers_stay_generic() {
    let t = setup();
    for (i, head) in [
        "url,username,password,totp,extra,name,grouping,fav",
        "Title,URL,Username,Password,Notes,TOTP",
        "name,url,username,password,folder",
        "name,username,password,url",
    ]
    .iter()
    .enumerate()
    {
        let f = write(t.dir.path(), &format!("{i}.csv"), &format!("{head}\n"));
        let p = call(&t.h, "import_preview", json!({ "path": f }));
        assert_eq!(p["format"], "generic", "{head}");
    }
}

fn qr_png(text: &str) -> Vec<u8> {
    let code = qrcode::QrCode::new(text).unwrap();
    let (w, colors) = (code.width() as u32, code.to_colors());
    let img = image::GrayImage::from_fn((w + 8) * 4, (w + 8) * 4, |x, y| {
        let (x, y) = ((x / 4).wrapping_sub(4), (y / 4).wrapping_sub(4));
        let dark = x < w && y < w && colors[(y * w + x) as usize] == qrcode::Color::Dark;
        image::Luma([if dark { 0 } else { 255 }])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn totp_from_a_qr_image_is_saved_only_with_the_item() {
    let t = setup();
    let img = qr_png("otpauth://totp/Example:anna?secret=JBSWY3DPEHPK3PXP&issuer=Example");
    let file = t.dir.path().join("qr.png");
    std::fs::write(&file, &img).unwrap();
    let before = std::fs::read(&t.h.path).unwrap();
    let a = call(&t.h, "read_totp_qr", json!({ "path": file }));
    let b = call(
        &t.h,
        "read_totp_qr",
        json!({ "image": data_encoding::BASE64.encode(&img) }),
    );
    assert_eq!(a, b);
    assert!(a["value"]
        .as_str()
        .unwrap()
        .starts_with("otpauth://totp/Example:anna?secret=JBSWY3DPEHPK3PXP"));
    assert_eq!(std::fs::read(&t.h.path).unwrap(), before);
    assert_eq!(std::fs::read(&file).unwrap(), img);
    assert_eq!(std::fs::read_dir(t.dir.path()).unwrap().count(), 2);
    let big = t.dir.path().join("big.png");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(openvault_core::qr::MAX_IMAGE as u64 + 1)
        .unwrap();
    for (args, want) in [
        (json!({ "path": big }), "too_large"),
        (json!({ "path": "qr.png" }), "not_absolute"),
        (json!({ "path": t.dir.path().join("none.png") }), "io"),
        (json!({ "path": t.h.path }), "image_format"),
        (json!({ "image": 5 }), "required"),
    ] {
        let e = t.h.run("read_totp_qr", &args).unwrap_err();
        assert_eq!((e.code, &e.params["field"]), (want, &json!("totp")));
    }
    call(&t.h, "lock", json!({}));
    assert_eq!(
        code(&t.h, "read_totp_qr", json!({ "path": file })),
        "locked"
    );
}

#[test]
fn backup_and_plaintext_export() {
    let t = setup();
    add_login(&t.h, "A", "b", "export-SECRET-1");
    let d = t.dir.path();
    let bak = d.join("copy.ovault");
    let r = call(&t.h, "backup", json!({ "path": bak.display().to_string() }));
    assert_eq!(r["items"], 1);
    assert_eq!(
        code(&t.h, "backup", json!({ "path": bak.display().to_string() })),
        "file_exists"
    );
    let other = Host::system(bak.clone(), Arc::new(MemoryClipboard::default()));
    call(&other, "unlock", json!({ "password": PW }));
    assert_eq!(call(&other, "list", json!({}))["items"][0]["title"], "A");
    let csv = d.join("plain.csv");
    assert_eq!(
        code(
            &t.h,
            "export_csv",
            json!({ "path": csv.display().to_string() })
        ),
        "confirm_required"
    );
    assert!(!csv.exists());
    call(
        &t.h,
        "export_csv",
        json!({ "path": csv.display().to_string(), "confirm_plaintext": true }),
    );
    let text = std::fs::read_to_string(&csv).unwrap();
    assert!(text.starts_with("kind,title,username,password") && text.contains("export-SECRET-1"));
    let again = Host::system(d.join("re.ovault"), Arc::new(MemoryClipboard::default()));
    call(
        &again,
        "create",
        json!({ "password": "x", "kdf": FAST, "allow_weak": true }),
    );
    let p = call(
        &again,
        "import_commit",
        json!({ "path": csv.display().to_string() }),
    );
    assert_eq!(p["imported"], 1);
}

#[test]
fn generator_and_strength_commands_need_no_unlock() {
    let t = setup();
    call(&t.h, "lock", json!({}));
    let g = call(&t.h, "generate", json!({ "options": { "length": 32 } }));
    assert_eq!(g["password"].as_str().unwrap().chars().count(), 32);
    assert!(g["entropy_bits"].as_f64().unwrap() > 200.0);
    let w = call(
        &t.h,
        "generate",
        json!({ "options": { "mode": "words", "words": 5, "separator": "." } }),
    );
    assert_eq!(w["password"].as_str().unwrap().split('.').count(), 5);
    let s = call(&t.h, "strength", json!({ "password": "password" }));
    assert_eq!(s["score"], 0);
    assert_eq!(
        code(
            &t.h,
            "generate",
            json!({ "options": { "lower": false, "upper": false, "digits": false, "symbols": false } })
        ),
        "gen_no_charset"
    );
    let c = call(
        &t.h,
        "calibrate",
        json!({ "m_kib": MIN_M_KIB, "target_ms": 100 }),
    );
    assert!(c["kdf"]["t"].as_u64().unwrap() >= 3);
}

#[test]
fn settings_validation() {
    let t = setup();
    assert_eq!(
        code(
            &t.h,
            "save_settings",
            json!({ "settings": { "lock_minutes": 0, "clipboard_seconds": 30, "lock_on_sleep": true } })
        ),
        "out_of_range"
    );
    assert_eq!(
        code(
            &t.h,
            "save_settings",
            json!({ "settings": { "lock_minutes": 5, "clipboard_seconds": 1, "lock_on_sleep": true } })
        ),
        "out_of_range"
    );
    let s = call(&t.h, "settings", json!({}));
    assert_eq!(s["settings"]["clipboard_seconds"], 30);
    assert_eq!(s["kdf"]["m_kib"], MIN_M_KIB);
    assert_eq!(code(&t.h, "frobnicate", json!({})), "unknown_command");
}

#[test]
fn test_hooks_exist_only_in_test_mode() {
    let t = setup();
    assert_eq!(code(&t.h, "clipboard_test", json!({})), "unknown_command");
    assert_eq!(
        code(&t.h, "test_idle", json!({ "ms": 1000 })),
        "unknown_command"
    );
    let h = Host::new(
        t.dir.path().join("vault.ovault"),
        t.clock.clone(),
        t.clip.clone(),
    )
    .with_test_mode();
    call(&h, "unlock", json!({ "password": PW }));
    call(&h, "test_idle", json!({ "ms": 3000 }));
    let mut locked = None;
    for _ in 0..4 {
        t.clock.add(1000);
        locked = locked.or(h.tick());
    }
    assert_eq!(locked, Some("idle"));
    assert_eq!(call(&h, "clipboard_test", json!({})), Value::Null);
}
