use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

pub fn start_menu_folder() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    std::env::var_os("APPDATA").map(|a| {
        PathBuf::from(a)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("OpenHub")
    })
}

pub fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    let clean = clean.trim().trim_end_matches('.').trim();
    let clean = if clean.is_empty() { "app" } else { clean };
    format!("{clean}.lnk")
}

pub fn shell_path(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    struct Com(bool);
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn com() -> Com {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Com(hr.is_ok())
    }

    fn err(what: &str, e: windows::core::Error) -> Error {
        Error::Io(std::io::Error::other(format!("{what}: {e}")))
    }

    pub fn create(lnk: &Path, target: &Path, workdir: &Path, description: &str) -> Result<()> {
        let _c = com();
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| err("shell link", e))?;
            link.SetPath(&HSTRING::from(shell_path(target).as_os_str()))
                .map_err(|e| err("shortcut target", e))?;
            link.SetWorkingDirectory(&HSTRING::from(shell_path(workdir).as_os_str()))
                .map_err(|e| err("shortcut folder", e))?;
            link.SetDescription(&HSTRING::from(description))
                .map_err(|e| err("shortcut description", e))?;
            let file: IPersistFile = link.cast().map_err(|e| err("shortcut file", e))?;
            file.Save(&HSTRING::from(lnk.as_os_str()), true)
                .map_err(|e| err("saving the shortcut", e))?;
        }
        Ok(())
    }

    pub fn target_of(lnk: &Path) -> Result<PathBuf> {
        let _c = com();
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| err("shell link", e))?;
            let file: IPersistFile = link.cast().map_err(|e| err("shortcut file", e))?;
            file.Load(&HSTRING::from(lnk.as_os_str()), STGM_READ)
                .map_err(|e| err("reading the shortcut", e))?;
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0)
                .map_err(|e| err("shortcut target", e))?;
            let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            Ok(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
        }
    }
}

#[cfg(windows)]
pub use imp::{create, target_of};

#[cfg(not(windows))]
pub fn create(_lnk: &Path, _target: &Path, _workdir: &Path, _description: &str) -> Result<()> {
    Err(Error::Refused("shortcuts are only made on Windows".into()))
}

#[cfg(not(windows))]
pub fn target_of(_lnk: &Path) -> Result<PathBuf> {
    Err(Error::Refused("shortcuts are only read on Windows".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefixes_are_removed_for_the_shell() {
        assert_eq!(
            shell_path(Path::new(r"\\?\C:\Users\a\app.exe")),
            PathBuf::from(r"C:\Users\a\app.exe")
        );
        assert_eq!(
            shell_path(Path::new(r"\\?\UNC\server\share\app.exe")),
            PathBuf::from(r"\\server\share\app.exe")
        );
        assert_eq!(
            shell_path(Path::new(r"\\?\Volume{1}\app.exe")),
            PathBuf::from(r"\\?\Volume{1}\app.exe")
        );
        assert_eq!(
            shell_path(Path::new(r"C:\plain\app.exe")),
            PathBuf::from(r"C:\plain\app.exe")
        );
    }
}
