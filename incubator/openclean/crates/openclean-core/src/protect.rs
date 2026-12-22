use std::path::Path;

const SYSTEM_ROOTS: &[&str] = &[
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib32",
    "/lib64",
    "/opt",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/snap",
    "/srv",
    "/sys",
    "/usr",
    "/var/lib",
    "/System",
    "/Library",
    "/Applications",
];

const WINDOWS_ROOTS: &[&str] = &[
    "\\windows",
    "\\program files",
    "\\program files (x86)",
    "\\programdata",
    "\\recovery",
    "\\system volume information",
    "\\$recycle.bin",
];

const CREDENTIALS: &[&[&str]] = &[
    &[".ssh"],
    &[".gnupg"],
    &[".password-store"],
    &[".aws"],
    &[".kube"],
    &[".docker"],
    &["keyrings"],
    &[".local", "share", "keyrings"],
    &["microsoft", "credentials"],
    &["microsoft", "protect"],
    &["microsoft", "crypto"],
    &["microsoft", "vault"],
    &["1password"],
    &["bitwarden"],
    &["keepassxc"],
];

const BROWSER_PROFILES: &[&[&str]] = &[
    &["google", "chrome", "user data"],
    &["microsoft", "edge", "user data"],
    &["bravesoftware"],
    &["vivaldi", "user data"],
    &["mozilla", "firefox"],
    &[".mozilla"],
    &[".config", "google-chrome"],
    &[".config", "chromium"],
    &[".config", "microsoft-edge"],
    &[".config", "bravesoftware"],
    &["opera software"],
    &[".thunderbird"],
    &["thunderbird", "profiles"],
];

const DOCUMENT_EXTS: &[&str] = &[
    "doc", "docx", "odt", "rtf", "pdf", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "txt",
    "md", "pages", "numbers", "key", "jpg", "jpeg", "png", "heic", "raw", "cr2", "nef", "dng",
    "psd", "svg", "mp3", "flac", "wav", "mp4", "mov", "mkv", "kdbx", "pem", "key", "p12", "pfx",
    "ovpn", "wallet", "dwg", "dxf", "step", "stp", "ifc", "blend",
];

fn components(p: &Path) -> Vec<String> {
    p.to_string_lossy()
        .to_lowercase()
        .split(['/', '\\'])
        .filter(|c| !c.is_empty() && *c != "." && !c.ends_with(':'))
        .map(str::to_string)
        .collect()
}

fn contains_seq(hay: &[String], needle: &[&str]) -> bool {
    needle.len() <= hay.len()
        && hay
            .windows(needle.len())
            .any(|w| w.iter().zip(needle).all(|(a, b)| a == b))
}

pub fn protected(path: &Path) -> Option<&'static str> {
    let s = path.to_string_lossy().replace('\\', "/");
    if SYSTEM_ROOTS
        .iter()
        .any(|r| s == *r || s.starts_with(&format!("{r}/")))
    {
        return Some("system location");
    }
    let lower = path.to_string_lossy().to_lowercase().replace('/', "\\");
    let no_drive = lower
        .split_once(':')
        .map(|(_, r)| r.to_string())
        .unwrap_or(lower.clone());
    if WINDOWS_ROOTS
        .iter()
        .any(|r| no_drive == *r || no_drive.starts_with(&format!("{r}\\")))
    {
        return Some("system location");
    }
    let c = components(path);
    if CREDENTIALS.iter().any(|n| contains_seq(&c, n)) {
        return Some("credentials");
    }
    if BROWSER_PROFILES.iter().any(|n| contains_seq(&c, n)) {
        return Some("browser profile");
    }
    None
}

pub fn is_document(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| DOCUMENT_EXTS.contains(&e.as_str()))
}
