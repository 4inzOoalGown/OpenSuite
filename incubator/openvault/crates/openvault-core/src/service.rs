use crate::crypto::{self, KdfParams};
use crate::item::{self, Field, Input, Item, Kind};
use crate::store::{self, Fault, Step};
use crate::vault::{self, Header, Settings, Vault, HEADER_LEN, MAX_FILE};
use crate::{csvio, generator, qr, report, strength, totp, Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use zeroize::Zeroizing;

pub const SLEEP_GAP_MS: i64 = 30_000;
pub const PASSIVE: &[&str] = &[
    "status",
    "tick",
    "totp_codes",
    "generate",
    "strength",
    "parse_otpauth",
    "clipboard_test",
];

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        crate::now_ms()
    }
}

pub trait Clipboard: Send + Sync {
    fn set(&self, text: &str) -> std::result::Result<(), String>;
    fn get(&self) -> Option<Zeroizing<String>>;
    fn clear(&self) -> std::result::Result<(), String>;
}

#[derive(Default)]
pub struct MemoryClipboard(Mutex<Option<Zeroizing<String>>>);
impl Clipboard for MemoryClipboard {
    fn set(&self, text: &str) -> std::result::Result<(), String> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Zeroizing::new(text.to_string()));
        Ok(())
    }
    fn get(&self) -> Option<Zeroizing<String>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn clear(&self) -> std::result::Result<(), String> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }
}

pub struct NoClipboard;
impl Clipboard for NoClipboard {
    fn set(&self, _: &str) -> std::result::Result<(), String> {
        Err("no clipboard in this environment".into())
    }
    fn get(&self) -> Option<Zeroizing<String>> {
        None
    }
    fn clear(&self) -> std::result::Result<(), String> {
        Ok(())
    }
}

struct Session {
    vault: Vault,
    digest: [u8; 32],
}

struct Clip {
    digest: [u8; 32],
    clear_at: i64,
}

#[derive(Default)]
struct State {
    session: Option<Session>,
    last_activity: i64,
    last_tick: i64,
    lock_reason: Option<&'static str>,
    clip: Option<Clip>,
    idle_override_ms: Option<i64>,
    fault: Option<(Step, Fault)>,
}

#[derive(Clone)]
pub struct Host {
    pub path: PathBuf,
    clock: Arc<dyn Clock>,
    clipboard: Arc<dyn Clipboard>,
    state: Arc<Mutex<State>>,
    test_mode: bool,
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|_| Error::invalid(key, format!("invalid value for {key}"))),
    }
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn secret_arg(args: &Value, key: &str) -> Result<Zeroizing<String>> {
    match args.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Ok(Zeroizing::new(s.clone())),
        Some(Value::String(_)) | None | Some(Value::Null) => Err(Error::required(key)),
        Some(_) => Err(Error::invalid(key, format!("invalid value for {key}"))),
    }
}

fn abs_path(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = need(args, key)?;
    let p = p.trim();
    if p.is_empty() {
        return Err(Error::required(key));
    }
    let pb = PathBuf::from(p);
    if !pb.is_absolute() {
        return Err(
            Error::new("not_absolute", format!("not an absolute path: {p}"))
                .with("path", p)
                .with("field", key),
        );
    }
    Ok(pb)
}

fn kdf_json(k: &KdfParams) -> Value {
    json!({ "m_kib": k.m_kib, "t": k.t, "p": k.p, "weak": k.is_weak() })
}

impl Host {
    pub fn new(path: PathBuf, clock: Arc<dyn Clock>, clipboard: Arc<dyn Clipboard>) -> Host {
        Host {
            path,
            clock,
            clipboard,
            state: Arc::new(Mutex::new(State::default())),
            test_mode: false,
        }
    }

    pub fn system(path: PathBuf, clipboard: Arc<dyn Clipboard>) -> Host {
        Host::new(path, Arc::new(SystemClock), clipboard)
    }

    pub fn with_test_mode(mut self) -> Host {
        self.test_mode = true;
        self
    }

    pub fn set_idle_override_ms(&self, ms: Option<i64>) {
        self.st().idle_override_ms = ms;
    }

    pub fn set_fault(&self, f: Option<(Step, Fault)>) {
        self.st().fault = f;
    }

    fn st(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_unlocked(&self) -> bool {
        self.st().session.is_some()
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        if !PASSIVE.contains(&cmd) {
            let now = self.clock.now_ms();
            let mut st = self.st();
            st.last_activity = now;
        }
        match cmd {
            "status" => Ok(self.status()),
            "tick" => Ok(json!({ "locked": self.tick() })),
            "touch" => Ok(Value::Null),
            "create" => self.create(args),
            "unlock" => self.unlock(args),
            "lock" => {
                self.lock("manual");
                Ok(Value::Null)
            }
            "generate" => {
                let o: generator::Options = arg(args, "options")?.unwrap_or_default();
                let g = generator::generate(&o)?;
                Ok(json!({ "password": g.password.as_str(), "entropy_bits": g.entropy_bits, "pool": g.pool }))
            }
            "strength" => {
                let pw = Zeroizing::new(arg::<String>(args, "password")?.unwrap_or_default());
                let inputs: Vec<String> = arg(args, "inputs")?.unwrap_or_default();
                let refs: Vec<&str> = inputs.iter().map(String::as_str).collect();
                serde_json::to_value(strength::estimate(&pw, &refs)).map_err(|_| Error::new("encode", "encode"))
            }
            "parse_otpauth" => {
                let uri = secret_arg(args, "uri")?;
                Ok(serde_json::to_value(totp::Totp::parse(&uri)?.info()).unwrap_or(Value::Null))
            }
            "read_totp_qr" => self
                .read_totp_qr(args)
                .map_err(|e| e.with("field", "totp")),
            "calibrate" => self.calibrate(args),
            "clipboard_test" if self.test_mode => Ok(json!(self.clipboard.get().map(|s| s.to_string()))),
            "test_idle" if self.test_mode => {
                self.set_idle_override_ms(arg(args, "ms")?);
                Ok(Value::Null)
            }
            "list" => self.with(|s| Ok(list(&s.vault))),
            "get" => {
                let id: String = need(args, "id")?;
                self.with(|s| Ok(serde_json::to_value(find(&s.vault, &id)?.detail()).unwrap_or(Value::Null)))
            }
            "reveal" => self.reveal(args),
            "copy" => self.copy(args),
            "copy_value" => {
                let v = secret_arg(args, "value")?;
                let secs = self.with(|s| Ok(s.vault.payload.settings.clipboard_seconds))?;
                self.put_clipboard(&v, secs)
            }
            "add" => self.add(args),
            "update" => self.update(args),
            "delete" => {
                let ids: Vec<String> = need(args, "ids")?;
                self.mutate(|v, _| {
                    let before = v.payload.items.len();
                    v.payload.items.retain(|i| !ids.contains(&i.id));
                    Ok(json!({ "deleted": before - v.payload.items.len() }))
                })
            }
            "set_favourite" => {
                let id: String = need(args, "id")?;
                let fav: bool = need(args, "favourite")?;
                self.mutate(|v, now| {
                    let it = find_mut(v, &id)?;
                    it.favourite = fav;
                    it.updated = now;
                    it.rev += 1;
                    Ok(Value::Null)
                })
            }
            "move" => {
                let ids: Vec<String> = need(args, "ids")?;
                let folder = item::clean_folder(&arg::<String>(args, "folder")?.unwrap_or_default())?;
                self.mutate(|v, now| {
                    if !folder.is_empty() && !v.payload.folders.contains(&folder) {
                        v.payload.folders.push(folder.clone());
                    }
                    let mut n = 0;
                    for it in v.payload.items.iter_mut().filter(|i| ids.contains(&i.id)) {
                        it.folder = folder.clone();
                        it.updated = now;
                        it.rev += 1;
                        n += 1;
                    }
                    Ok(json!({ "moved": n }))
                })
            }
            "add_folder" => {
                let name = item::clean_folder(&need::<String>(args, "name")?)?;
                if name.is_empty() {
                    return Err(Error::required("name"));
                }
                self.mutate(|v, _| {
                    if v.payload.folders.iter().any(|f| f.eq_ignore_ascii_case(&name)) {
                        return Err(Error::new("folder_exists", "a folder with this name exists").with("name", name.clone()));
                    }
                    v.payload.folders.push(name.clone());
                    Ok(Value::Null)
                })
            }
            "rename_folder" => {
                let from: String = need(args, "from")?;
                let to = item::clean_folder(&need::<String>(args, "to")?)?;
                if to.is_empty() {
                    return Err(Error::required("to"));
                }
                self.mutate(|v, now| {
                    if !folders(v).contains_key(&from) {
                        return Err(Error::not_found("folder", &from));
                    }
                    if from != to && v.payload.folders.iter().any(|f| f.eq_ignore_ascii_case(&to)) {
                        return Err(Error::new("folder_exists", "a folder with this name exists").with("name", to.clone()));
                    }
                    v.payload.folders.retain(|f| f != &from);
                    v.payload.folders.push(to.clone());
                    for it in v.payload.items.iter_mut().filter(|i| i.folder == from) {
                        it.folder = to.clone();
                        it.updated = now;
                        it.rev += 1;
                    }
                    Ok(Value::Null)
                })
            }
            "delete_folder" => {
                let name: String = need(args, "name")?;
                self.mutate(|v, now| {
                    v.payload.folders.retain(|f| f != &name);
                    for it in v.payload.items.iter_mut().filter(|i| i.folder == name) {
                        it.folder.clear();
                        it.updated = now;
                        it.rev += 1;
                    }
                    Ok(Value::Null)
                })
            }
            "totp_codes" => self.totp_codes(),
            "report" => {
                let now = self.clock.now_ms();
                self.with(|s| Ok(serde_json::to_value(report::build(&s.vault.payload.items, now)).unwrap_or(Value::Null)))
            }
            "settings" => self.with(|s| Ok(json!({ "settings": s.vault.payload.settings, "kdf": kdf_json(&s.vault.header.kdf) }))),
            "save_settings" => {
                let new: Settings = need(args, "settings")?;
                new.check()?;
                self.mutate(|v, _| {
                    v.payload.settings = new.clone();
                    Ok(json!(new))
                })
            }
            "change_password" => self.change_password(args),
            "backup" => self.backup(args),
            "export_csv" => self.export_csv(args),
            "import_preview" => self.import(args, false),
            "import_commit" => self.import(args, true),
            _ => Err(Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd)),
        }
    }

    fn read_header(&self) -> Option<std::result::Result<Header, Error>> {
        use std::io::Read;
        let mut f = std::fs::File::open(&self.path).ok()?;
        let mut b = vec![0u8; HEADER_LEN + crypto::TAG];
        let mut n = 0;
        while n < b.len() {
            match f.read(&mut b[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(_) => break,
            }
        }
        b.truncate(n);
        Some(Header::decode(&b))
    }

    pub fn status(&self) -> Value {
        let now = self.clock.now_ms();
        let (unlocked, settings, count, vault_id, kdf_open, reason, last, clip, idle) = {
            let st = self.st();
            let s = st.session.as_ref();
            (
                s.is_some(),
                s.map(|s| s.vault.payload.settings.clone()),
                s.map(|s| s.vault.payload.items.len()),
                s.map(|s| s.vault.header.vault_id_hex()),
                s.map(|s| s.vault.header.kdf),
                st.lock_reason,
                st.last_activity,
                st.clip.as_ref().map(|c| (c.clear_at - now).max(0)),
                st.idle_override_ms,
            )
        };
        let exists = self.path.exists();
        let header = if unlocked { None } else { self.read_header() };
        let (kdf, header_error) = match (&kdf_open, &header) {
            (Some(k), _) => (Some(*k), None),
            (None, Some(Ok(h))) => (Some(h.kdf), None),
            (None, Some(Err(e))) => (
                None,
                Some(json!({ "code": e.code, "message": e.message, "params": e.params })),
            ),
            (None, None) => (None, None),
        };
        let lock_in = settings
            .as_ref()
            .map(|s| (idle.unwrap_or(i64::from(s.lock_minutes) * 60_000) - (now - last)).max(0));
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "path": self.path.display().to_string(),
            "exists": exists,
            "backup_exists": store::backup_path(&self.path).exists(),
            "unlocked": unlocked,
            "vault_id": vault_id,
            "kdf": kdf.as_ref().map(kdf_json),
            "header_error": header_error,
            "items": count,
            "settings": settings,
            "lock_reason": reason,
            "lock_in_ms": lock_in,
            "clipboard_in_ms": clip,
            "default_kdf": kdf_json(&KdfParams::default()),
            "os": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
        })
    }

    pub fn tick(&self) -> Option<&'static str> {
        let now = self.clock.now_ms();
        let mut reason = None;
        let clear;
        {
            let mut st = self.st();
            let prev = st.last_tick;
            st.last_tick = now;
            if let Some(s) = &st.session {
                let set = &s.vault.payload.settings;
                let idle_ms = st
                    .idle_override_ms
                    .unwrap_or(i64::from(set.lock_minutes) * 60_000);
                if set.lock_on_sleep && prev > 0 && now - prev > SLEEP_GAP_MS {
                    reason = Some("sleep");
                } else if now - st.last_activity >= idle_ms {
                    reason = Some("idle");
                }
            }
            clear = matches!(&st.clip, Some(c) if c.clear_at <= now);
        }
        if let Some(r) = reason {
            self.lock(r);
        } else if clear {
            self.clear_clipboard_if_ours();
        }
        reason
    }

    pub fn lock(&self, reason: &'static str) {
        let had = {
            let mut st = self.st();
            let s = st.session.take();
            if s.is_some() {
                st.lock_reason = Some(reason);
            }
            s.is_some()
        };
        if had {
            self.clear_clipboard_if_ours();
        }
    }

    fn clear_clipboard_if_ours(&self) {
        let clip = self.st().clip.take();
        if let Some(c) = clip {
            if let Some(cur) = self.clipboard.get() {
                if crypto::ct_eq(&crypto::sha256(cur.as_bytes()), &c.digest) {
                    let _ = self.clipboard.clear();
                }
            }
        }
    }

    fn put_clipboard(&self, value: &str, secs: u32) -> Result<Value> {
        if value.is_empty() {
            return Err(Error::new("nothing_to_copy", "the field is empty"));
        }
        self.clipboard
            .set(value)
            .map_err(|_| Error::new("clipboard_unavailable", "the clipboard is not available"))?;
        let now = self.clock.now_ms();
        let ms = i64::from(secs) * 1000;
        self.st().clip = Some(Clip {
            digest: crypto::sha256(value.as_bytes()),
            clear_at: now + ms,
        });
        Ok(json!({ "clear_in_ms": ms }))
    }

    fn with<T>(&self, f: impl FnOnce(&Session) -> Result<T>) -> Result<T> {
        let st = self.st();
        let s = st.session.as_ref().ok_or_else(Error::locked)?;
        f(s)
    }

    fn mutate(&self, f: impl FnOnce(&mut Vault, i64) -> Result<Value>) -> Result<Value> {
        let now = self.clock.now_ms();
        let mut st = self.st();
        let fault = st.fault;
        let s = st.session.as_mut().ok_or_else(Error::locked)?;
        let out = f(&mut s.vault, now)?;
        match self.save(s, fault) {
            Ok(()) => Ok(out),
            Err(e) => {
                if let Ok(bytes) = store::read_limited(&self.path, MAX_FILE) {
                    if crypto::ct_eq(&crypto::sha256(&bytes), &s.digest) {
                        if let Ok(v) = s.vault.reopen(&bytes) {
                            s.vault = v;
                        }
                    }
                }
                Err(e)
            }
        }
    }

    fn save(&self, s: &mut Session, fault: Option<(Step, Fault)>) -> Result<()> {
        let current = store::read_limited(&self.path, MAX_FILE)?;
        if !crypto::ct_eq(&crypto::sha256(&current), &s.digest) {
            return Err(Error::new("changed_on_disk", "the vault file was changed by another program since it was opened; nothing was written. Lock and unlock to load the current file."));
        }
        let bytes = s.vault.seal()?;
        let check = |b: &[u8]| s.vault.reopen(b).map(|_| ());
        store::write_atomic(&self.path, &bytes, true, &check, &mut |step| match fault {
            Some((at, f)) if at == step => f,
            _ => Fault::None,
        })?;
        s.digest = crypto::sha256(&bytes);
        Ok(())
    }

    fn create(&self, args: &Value) -> Result<Value> {
        if self.path.exists() {
            return Err(
                Error::new("vault_exists", "a vault exists already at this path")
                    .with("path", self.path.display().to_string()),
            );
        }
        let pw = secret_arg(args, "password")?;
        let kdf: KdfParams = arg(args, "kdf")?.unwrap_or_default();
        kdf.check_new(arg(args, "allow_weak")?.unwrap_or(false))?;
        let t0 = Instant::now();
        let mut v = Vault::create(&pw, kdf, self.clock.now_ms())?;
        let ms = t0.elapsed().as_millis() as u64;
        let bytes = v.seal()?;
        let check = |b: &[u8]| v.reopen(b).map(|_| ());
        store::write_atomic(&self.path, &bytes, false, &check, &mut |_| Fault::None)?;
        let digest = crypto::sha256(&bytes);
        let mut st = self.st();
        st.session = Some(Session { vault: v, digest });
        st.lock_reason = None;
        st.last_activity = self.clock.now_ms();
        Ok(json!({ "kdf_ms": ms }))
    }

    fn unlock(&self, args: &Value) -> Result<Value> {
        let pw = secret_arg(args, "password")?;
        if self.is_unlocked() {
            return Ok(json!({ "kdf_ms": 0, "already": true }));
        }
        if !self.path.exists() {
            return Err(Error::new("no_vault", "no vault exists at this path")
                .with("path", self.path.display().to_string()));
        }
        let bytes = store::read_limited(&self.path, MAX_FILE)?;
        let t0 = Instant::now();
        let v = Vault::open(&bytes, &pw)?;
        let ms = t0.elapsed().as_millis() as u64;
        let mut st = self.st();
        st.session = Some(Session {
            vault: v,
            digest: crypto::sha256(&bytes),
        });
        st.lock_reason = None;
        st.last_activity = self.clock.now_ms();
        st.last_tick = 0;
        Ok(json!({ "open_ms": ms }))
    }

    fn calibrate(&self, args: &Value) -> Result<Value> {
        let m: u32 = arg(args, "m_kib")?.unwrap_or(crypto::RECOMMENDED_M_KIB);
        let target: u64 = arg(args, "target_ms")?.unwrap_or(500).clamp(100, 5000);
        let probe = KdfParams {
            m_kib: m,
            t: 1,
            p: 1,
        };
        probe.check_bounds()?;
        let t0 = Instant::now();
        crypto::derive(b"calibration", &[0u8; crypto::SALT], &probe)?;
        let one = (t0.elapsed().as_millis() as u64).max(1);
        let t = (target.div_ceil(one) as u32).clamp(3, crypto::MAX_T);
        let k = KdfParams { m_kib: m, t, p: 1 };
        Ok(json!({ "kdf": kdf_json(&k), "pass_ms": one, "estimated_ms": one * u64::from(t) }))
    }

    fn reveal(&self, args: &Value) -> Result<Value> {
        let id: String = need(args, "id")?;
        let field: Field = need(args, "field")?;
        let now = self.clock.now_ms();
        self.with(|s| {
            let it = find(&s.vault, &id)?;
            Ok(match field {
                Field::Password => json!({ "value": it.password }),
                Field::Username => json!({ "value": it.username }),
                Field::Notes => json!({ "value": it.notes }),
                Field::Totp => json!({ "value": it.totp }),
                Field::TotpCode => {
                    let t = totp::Totp::parse(&it.totp).map_err(|_| Error::new("no_totp", "this item has no TOTP secret"))?;
                    json!(t.code((now / 1000) as u64))
                }
                Field::History => json!({ "value": it.history.iter().map(|h| json!({ "password": h.password, "until": h.until })).collect::<Vec<_>>() }),
            })
        })
    }

    fn copy(&self, args: &Value) -> Result<Value> {
        let id: String = need(args, "id")?;
        let field: Field = need(args, "field")?;
        let now = self.clock.now_ms();
        let (value, secs) = self.with(|s| {
            let it = find(&s.vault, &id)?;
            let v = match field {
                Field::Password => Zeroizing::new(it.password.clone()),
                Field::Username => Zeroizing::new(it.username.clone()),
                Field::Notes => Zeroizing::new(it.notes.clone()),
                Field::TotpCode => {
                    let t = totp::Totp::parse(&it.totp)
                        .map_err(|_| Error::new("no_totp", "this item has no TOTP secret"))?;
                    Zeroizing::new(t.code((now / 1000) as u64).code)
                }
                Field::Totp | Field::History => {
                    return Err(Error::invalid("field", "this field cannot be copied"))
                }
            };
            Ok((v, s.vault.payload.settings.clipboard_seconds))
        })?;
        self.put_clipboard(&value, secs)
    }

    fn add(&self, args: &Value) -> Result<Value> {
        let mut input: Input = need(args, "item")?;
        self.mutate(move |v, now| {
            let mut it = Item::new(crate::random_id(), now);
            input.apply(&mut it, now)?;
            if !it.folder.is_empty() && !v.payload.folders.contains(&it.folder) {
                v.payload.folders.push(it.folder.clone());
            }
            let id = it.id.clone();
            v.payload.items.push(it);
            Ok(json!({ "id": id }))
        })
    }

    fn update(&self, args: &Value) -> Result<Value> {
        let id: String = need(args, "id")?;
        let mut input: Input = need(args, "item")?;
        self.mutate(move |v, now| {
            let it = find_mut(v, &id)?;
            let mut copy = it.clone();
            input.apply(&mut copy, now)?;
            *it = copy;
            let d = serde_json::to_value(it.detail()).unwrap_or(Value::Null);
            let folder = it.folder.clone();
            if !folder.is_empty() && !v.payload.folders.contains(&folder) {
                v.payload.folders.push(folder);
            }
            Ok(d)
        })
    }

    fn read_totp_qr(&self, args: &Value) -> Result<Value> {
        if !self.is_unlocked() {
            return Err(Error::locked());
        }
        let bytes = match args.get("image") {
            Some(Value::String(s)) => qr::from_base64(s)?,
            _ => {
                let path = abs_path(args, "path")?;
                Zeroizing::new(store::read_limited(&path, qr::MAX_IMAGE)?)
            }
        };
        let t = qr::read_totp(&bytes)?;
        if !self.is_unlocked() {
            return Err(Error::locked());
        }
        Ok(json!({ "value": t.to_uri() }))
    }

    fn totp_codes(&self) -> Result<Value> {
        let now = self.clock.now_ms();
        self.with(|s| {
            let mut out = Vec::new();
            for it in s.vault.payload.items.iter().filter(|i| !i.totp.is_empty()) {
                if let Ok(t) = totp::Totp::parse(&it.totp) {
                    let c = t.code((now / 1000) as u64);
                    out.push(json!({ "id": it.id, "title": it.title, "username": it.username, "issuer": t.issuer, "account": t.account, "code": c.code, "period": c.period, "remaining": c.remaining, "digits": c.digits }));
                }
            }
            Ok(json!({ "codes": out, "now": now }))
        })
    }

    fn change_password(&self, args: &Value) -> Result<Value> {
        let current = secret_arg(args, "current")?;
        let new = secret_arg(args, "new")?;
        let kdf: Option<KdfParams> = arg(args, "kdf")?;
        let allow_weak: bool = arg(args, "allow_weak")?.unwrap_or(false);
        if let Some(k) = &kdf {
            k.check_new(allow_weak)?;
        }
        let ok = self.with(|s| s.vault.verify_password(&current))?;
        if !ok {
            return Err(Error::new(
                "wrong_password",
                "the current password is not correct",
            ));
        }
        let t0 = Instant::now();
        let out = self.mutate(|v, _| {
            let k = kdf.unwrap_or(v.header.kdf);
            v.change_password(&new, k)?;
            Ok(json!({ "kdf": kdf_json(&k) }))
        });
        let mut out = out?;
        out["ms"] = json!(t0.elapsed().as_millis() as u64);
        Ok(out)
    }

    fn backup(&self, args: &Value) -> Result<Value> {
        let path = abs_path(args, "path")?;
        if path == self.path {
            return Err(Error::new("file_exists", "choose a different file")
                .with("path", path.display().to_string()));
        }
        let mut st = self.st();
        let s = st.session.as_mut().ok_or_else(Error::locked)?;
        let bytes = s.vault.seal()?;
        let check = |b: &[u8]| s.vault.reopen(b).map(|_| ());
        store::write_new(&path, &bytes, &check)?;
        Ok(
            json!({ "path": path.display().to_string(), "bytes": bytes.len(), "items": s.vault.payload.items.len() }),
        )
    }

    fn export_csv(&self, args: &Value) -> Result<Value> {
        let path = abs_path(args, "path")?;
        if arg::<bool>(args, "confirm_plaintext")? != Some(true) {
            return Err(Error::new(
                "confirm_required",
                "a plaintext export needs explicit confirmation",
            ));
        }
        let (bytes, n) = self.with(|s| {
            Ok((
                csvio::export(&s.vault.payload.items),
                s.vault.payload.items.len(),
            ))
        })?;
        let expect = bytes.clone();
        store::write_new(&path, &bytes, &move |b: &[u8]| {
            if b == expect.as_slice() {
                Ok(())
            } else {
                Err(Error::new("verify_failed", "verify"))
            }
        })?;
        Ok(json!({ "path": path.display().to_string(), "items": n }))
    }

    fn import(&self, args: &Value, commit: bool) -> Result<Value> {
        let path = abs_path(args, "path")?;
        let format: csvio::Format = arg(args, "format")?.unwrap_or_default();
        let skip_dupes: bool = arg(args, "skip_duplicates")?.unwrap_or(true);
        let target = item::clean_folder(&arg::<String>(args, "folder")?.unwrap_or_default())?;
        if !self.is_unlocked() {
            return Err(Error::locked());
        }
        let bytes = Zeroizing::new(store::read_limited(&path, csvio::MAX_IMPORT)?);
        let now = self.clock.now_ms();
        let parsed = csvio::parse(&bytes, format, now)?;
        let existing = self.with(|s| Ok(csvio::count_by(s.vault.payload.items.iter())))?;
        let mut seen = existing;
        let mut keep: Vec<Item> = Vec::new();
        let mut dupes = 0usize;
        for mut it in parsed.items {
            let k = csvio::duplicate_key(&it);
            let n = seen.entry(k).or_insert(0);
            if *n > 0 && skip_dupes {
                dupes += 1;
                continue;
            }
            *n += 1;
            if !target.is_empty() {
                it.folder = if it.folder.is_empty() {
                    target.clone()
                } else {
                    format!("{target}/{}", it.folder)
                };
                it.folder = item::clean_folder(&it.folder).unwrap_or_else(|_| target.clone());
            }
            keep.push(it);
        }
        let mut new_folders: Vec<String> = keep
            .iter()
            .map(|i| i.folder.clone())
            .filter(|f| !f.is_empty())
            .collect();
        new_folders.sort();
        new_folders.dedup();
        let summary = json!({
            "format": parsed.format,
            "columns": parsed.columns,
            "items": keep.len(),
            "logins": keep.iter().filter(|i| i.kind == Kind::Login).count(),
            "notes": keep.iter().filter(|i| i.kind == Kind::Note).count(),
            "with_totp": keep.iter().filter(|i| !i.totp.is_empty()).count(),
            "duplicates": dupes,
            "folders": new_folders,
            "problems": parsed.problems,
            "titles": keep.iter().take(200).map(|i| json!({ "title": i.title, "username": i.username, "folder": i.folder, "kind": i.kind })).collect::<Vec<_>>(),
        });
        if !commit {
            return Ok(summary);
        }
        let n = keep.len();
        self.mutate(move |v, _| {
            for f in &new_folders {
                if !v.payload.folders.contains(f) {
                    v.payload.folders.push(f.clone());
                }
            }
            v.payload.items.append(&mut keep);
            Ok(Value::Null)
        })?;
        let mut s = summary;
        s["imported"] = json!(n);
        Ok(s)
    }
}

fn find<'a>(v: &'a Vault, id: &str) -> Result<&'a Item> {
    v.payload
        .items
        .iter()
        .find(|i| i.id == id)
        .ok_or_else(|| Error::not_found("item", id))
}

fn find_mut<'a>(v: &'a mut Vault, id: &str) -> Result<&'a mut Item> {
    v.payload
        .items
        .iter_mut()
        .find(|i| i.id == id)
        .ok_or_else(|| Error::not_found("item", id))
}

fn folders(v: &Vault) -> BTreeMap<String, usize> {
    let mut m: BTreeMap<String, usize> = v.payload.folders.iter().map(|f| (f.clone(), 0)).collect();
    for it in &v.payload.items {
        if !it.folder.is_empty() {
            *m.entry(it.folder.clone()).or_insert(0) += 1;
        }
    }
    m
}

fn list(v: &Vault) -> Value {
    let items: Vec<item::Meta> = v.payload.items.iter().map(Item::meta).collect();
    let mut tags: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for it in &v.payload.items {
        for t in &it.tags {
            tags.entry(t.to_lowercase())
                .or_insert_with(|| (t.clone(), 0))
                .1 += 1;
        }
    }
    json!({
        "items": items,
        "folders": folders(v).into_iter().map(|(name, count)| json!({ "name": name, "count": count })).collect::<Vec<_>>(),
        "tags": tags.into_values().map(|(name, count)| json!({ "name": name, "count": count })).collect::<Vec<_>>(),
    })
}

pub fn default_path(base: &Path) -> PathBuf {
    base.join("vault.ovault")
}

pub fn header_of(path: &Path) -> Result<Header> {
    let b = store::read_limited(path, MAX_FILE)?;
    vault::Header::decode(&b)
}
