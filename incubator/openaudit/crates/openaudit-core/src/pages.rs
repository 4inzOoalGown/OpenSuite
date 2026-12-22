use crate::{Error, Result};

pub const PAGES: &[(&str, &str)] = &[
    ("windows_update", "ms-settings:windowsupdate"),
    ("firewall", "windowsdefender://network"),
    ("virus_protection", "windowsdefender://threat"),
    ("device_encryption", "ms-settings:deviceencryption"),
    ("remote_desktop", "ms-settings:remotedesktop"),
    ("optional_features", "ms-settings:optionalfeatures"),
    ("sign_in_options", "ms-settings:signinoptions"),
    ("recovery", "ms-settings:recovery"),
    ("autoplay", "ms-settings:autoplay"),
];

pub const CAN_OPEN: bool = cfg!(windows);

pub fn address(key: &str) -> Result<&'static str> {
    PAGES
        .iter()
        .find(|p| p.0 == key)
        .map(|p| p.1)
        .ok_or_else(|| Error::not_found("settings page", key))
}

pub fn open(key: &str) -> Result<()> {
    launch(address(key)?)
}

#[cfg(windows)]
fn launch(address: &'static str) -> Result<()> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let exe = std::path::Path::new(&root).join("explorer.exe");
    std::process::Command::new(&exe)
        .arg(address)
        .spawn()
        .map(|_| ())
        .map_err(|e| Error::io(&exe, &e))
}

#[cfg(not(windows))]
fn launch(_: &'static str) -> Result<()> {
    Err(Error::new(
        "windows_only",
        "Settings pages can only be opened on Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_built_in_addresses() {
        for (k, a) in PAGES {
            assert_eq!(address(k).unwrap(), *a);
            assert!(a.starts_with("ms-settings:") || a.starts_with("windowsdefender://"));
        }
        for bad in [
            "",
            "ms-settings:windowsupdate",
            "windowsdefender://threat",
            "calc.exe",
            "https://example.org",
            "firewall ",
        ] {
            assert_eq!(address(bad).unwrap_err().code, "not_found", "{bad}");
        }
    }
}
