use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UninstallEntry {
    pub key: String,
    pub display_name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    pub scope: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub uninstaller: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ExternalApp {
    pub id: String,
    pub display_name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub location: Option<String>,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct External {
    pub supported: bool,
    pub reason: Option<String>,
    pub apps: Vec<ExternalApp>,
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect()
}

pub fn matches_name(display: &str, app_name: &str) -> bool {
    let d = words(display);
    let a = words(app_name);
    !a.is_empty() && d.len() >= a.len() && d[..a.len()] == a[..] && {
        let rest = &d[a.len()..];
        rest.iter().all(|w| {
            w.chars().all(|c| c.is_ascii_digit())
                || matches!(
                    w.as_str(),
                    "x64" | "x86" | "arm64" | "user" | "machine" | "version"
                )
        })
    }
}

pub fn match_entries(entries: &[UninstallEntry], apps: &[(String, String)]) -> Vec<ExternalApp> {
    let mut out: Vec<ExternalApp> = vec![];
    for e in entries {
        if let Some((id, _)) = apps.iter().find(|(_, n)| matches_name(&e.display_name, n)) {
            if out
                .iter()
                .any(|x| x.id == *id && x.scope == e.scope && x.version == e.version)
            {
                continue;
            }
            out.push(ExternalApp {
                id: id.clone(),
                display_name: e.display_name.clone(),
                version: e.version.clone(),
                publisher: e.publisher.clone(),
                location: e.location.clone(),
                scope: e.scope.clone(),
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id).then(a.scope.cmp(&b.scope)));
    out
}

pub fn external(apps: &[(String, String)]) -> External {
    match read_uninstall() {
        Ok(entries) => External {
            supported: true,
            reason: None,
            apps: match_entries(&entries, apps),
        },
        Err(reason) => External {
            supported: false,
            reason: Some(reason),
            apps: vec![],
        },
    }
}

pub const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[cfg(not(windows))]
pub fn read_uninstall() -> std::result::Result<Vec<UninstallEntry>, String> {
    Err("the Windows uninstall list only exists on Windows".into())
}

#[cfg(windows)]
pub fn read_uninstall() -> std::result::Result<Vec<UninstallEntry>, String> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let mut out = vec![];
    for (hive, scope) in [(HKEY_CURRENT_USER, "user"), (HKEY_LOCAL_MACHINE, "machine")] {
        out.extend(read_key(hive, UNINSTALL, scope));
    }
    Ok(out)
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub fn read_key(
    hive: windows::Win32::System::Registry::HKEY,
    path: &str,
    scope: &str,
) -> Vec<UninstallEntry> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, KEY_READ,
    };
    let mut out = vec![];
    let mut root = HKEY::default();
    let p = wide(path);
    if unsafe { RegOpenKeyExW(hive, PCWSTR(p.as_ptr()), Some(0), KEY_READ, &mut root) }.is_err() {
        return out;
    }
    let mut i = 0u32;
    loop {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        let r = unsafe {
            RegEnumKeyExW(
                root,
                i,
                Some(windows::core::PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if r.is_err() {
            break;
        }
        i += 1;
        let key = String::from_utf16_lossy(&name[..len as usize]);
        let mut sub = HKEY::default();
        let kp = wide(&key);
        if unsafe { RegOpenKeyExW(root, PCWSTR(kp.as_ptr()), Some(0), KEY_READ, &mut sub) }.is_err()
        {
            continue;
        }
        if let Some(display_name) = value(sub, "DisplayName") {
            out.push(UninstallEntry {
                key: key.clone(),
                display_name,
                version: value(sub, "DisplayVersion"),
                publisher: value(sub, "Publisher"),
                location: value(sub, "InstallLocation"),
                scope: scope.into(),
                icon: value(sub, "DisplayIcon"),
                uninstaller: value(sub, "UninstallString"),
            });
        }
        unsafe {
            let _ = RegCloseKey(sub);
        }
    }
    unsafe {
        let _ = RegCloseKey(root);
    }
    out
}

#[cfg(windows)]
fn value(key: windows::Win32::System::Registry::HKEY, name: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let n = wide(name);
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            key,
            PCWSTR::null(),
            PCWSTR(n.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if r.is_err() {
        return None;
    }
    let chars = (size as usize / 2).saturating_sub(1).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..chars]).trim().to_string();
    (!s.is_empty()).then_some(s)
}
