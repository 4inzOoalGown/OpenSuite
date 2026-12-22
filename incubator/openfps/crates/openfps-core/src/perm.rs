use serde::Serialize;

pub const PERF_LOG_USERS_SID: &str = "S-1-5-32-559";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Access {
    pub applies: bool,
    pub elevated: Option<bool>,
    pub perf_log_users: Option<bool>,
    pub ok: Option<bool>,
    pub note: Option<String>,
}

pub fn in_perf_log_users(whoami_csv: &str) -> bool {
    whoami_csv.lines().any(|l| {
        l.split(',').any(|f| {
            f.trim()
                .trim_matches('"')
                .eq_ignore_ascii_case(PERF_LOG_USERS_SID)
        })
    })
}

pub fn combine(elevated: Option<bool>, perf: Option<bool>) -> Option<bool> {
    match (elevated, perf) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

pub fn classify_stderr(text: &str) -> Option<&'static str> {
    let l = text.to_ascii_lowercase();
    if l.contains("access denied")
        || l.contains("access is denied")
        || l.contains("performance log users")
        || l.contains("requires elevat")
    {
        Some("presentmon.denied")
    } else if l.contains("already running") || l.contains("session with the same name") {
        Some("presentmon.session")
    } else {
        None
    }
}

#[cfg(windows)]
fn elevated() -> Option<bool> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut e = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let r = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut e as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        r.ok()?;
        Some(e.TokenIsElevated != 0)
    }
}

#[cfg(windows)]
fn whoami_groups() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let exe = std::path::Path::new(&root)
        .join("System32")
        .join("whoami.exe");
    let out = std::process::Command::new(exe)
        .args(["/groups", "/fo", "csv", "/nh"])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn check() -> Access {
    #[cfg(windows)]
    {
        let e = elevated();
        let p = whoami_groups().map(|t| in_perf_log_users(&t));
        Access {
            applies: true,
            elevated: e,
            perf_log_users: p,
            ok: combine(e, p),
            note: None,
        }
    }
    #[cfg(not(windows))]
    Access {
        applies: false,
        elevated: None,
        perf_log_users: None,
        ok: None,
        note: Some("PresentMon and ETW exist on Windows only".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOAMI: &str = "\"Everyone\",\"Well-known group\",\"S-1-1-0\",\"Mandatory group, Enabled by default, Enabled group\"\n\"BUILTIN\\Administrators\",\"Alias\",\"S-1-5-32-544\",\"Group used for deny only\"\n\"BUILTIN\\Users\",\"Alias\",\"S-1-5-32-545\",\"Mandatory group, Enabled by default, Enabled group\"\n";

    #[test]
    fn group_membership_from_whoami_csv() {
        assert!(!in_perf_log_users(WHOAMI));
        let with = format!("{WHOAMI}\"VORDEFINIERT\\Leistungsprotokollbenutzer\",\"Alias\",\"S-1-5-32-559\",\"Verbindliche Gruppe\"\n");
        assert!(in_perf_log_users(&with));
    }

    #[test]
    fn combined_access() {
        assert_eq!(combine(Some(false), Some(false)), Some(false));
        assert_eq!(combine(Some(false), Some(true)), Some(true));
        assert_eq!(combine(Some(true), None), Some(true));
        assert_eq!(combine(None, Some(false)), None);
    }

    #[test]
    fn stderr_classification() {
        assert_eq!(
            classify_stderr("error: failed to start trace session (access denied)."),
            Some("presentmon.denied")
        );
        assert_eq!(classify_stderr("warning: something"), None);
    }
}
