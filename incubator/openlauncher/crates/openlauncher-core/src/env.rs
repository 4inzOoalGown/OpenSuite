use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Linux,
    Windows,
    Macos,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        }
    }
    pub fn parse(s: &str) -> Option<Os> {
        match s.to_ascii_lowercase().as_str() {
            "linux" => Some(Os::Linux),
            "windows" => Some(Os::Windows),
            "macos" => Some(Os::Macos),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Env {
    pub os: Os,
    pub home: Option<PathBuf>,
    pub xdg_config: Option<PathBuf>,
    pub xdg_data: Option<PathBuf>,
    pub appdata: Option<PathBuf>,
    pub local_appdata: Option<PathBuf>,
    pub program_data: Option<PathBuf>,
    pub program_files: Option<PathBuf>,
    pub program_files_x86: Option<PathBuf>,
    pub system_drive: Option<PathBuf>,
    pub scan_root: Option<PathBuf>,
}

fn var(k: &str) -> Option<PathBuf> {
    std::env::var_os(k)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

impl Env {
    pub fn system() -> Env {
        if let Some(root) = var("OPENLAUNCHER_SCAN_ROOT") {
            return Env::under(&root, Os::current());
        }
        let os = Os::current();
        let home = var("HOME").or_else(|| var("USERPROFILE"));
        let xdg_config =
            var("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|h| h.join(".config")));
        let xdg_data =
            var("XDG_DATA_HOME").or_else(|| home.as_ref().map(|h| h.join(".local").join("share")));
        Env {
            os,
            xdg_config,
            xdg_data,
            appdata: var("APPDATA"),
            local_appdata: var("LOCALAPPDATA"),
            program_data: var("ProgramData").or_else(|| var("PROGRAMDATA")),
            program_files: var("ProgramFiles"),
            program_files_x86: var("ProgramFiles(x86)"),
            system_drive: var("SystemDrive").map(|d| {
                let mut s = d.into_os_string();
                s.push("\\");
                PathBuf::from(s)
            }),
            home,
            scan_root: None,
        }
    }

    pub fn under(root: &Path, os: Os) -> Env {
        let home = root.join("home");
        let win = os == Os::Windows;
        Env {
            os,
            xdg_config: Some(home.join(".config")),
            xdg_data: Some(home.join(".local").join("share")),
            appdata: win.then(|| home.join("AppData").join("Roaming")),
            local_appdata: win.then(|| home.join("AppData").join("Local")),
            program_data: win.then(|| root.join("ProgramData")),
            program_files: win.then(|| root.join("Program Files")),
            program_files_x86: win.then(|| root.join("Program Files (x86)")),
            system_drive: win.then(|| root.join("C")),
            home: Some(home),
            scan_root: Some(root.to_path_buf()),
        }
    }

    pub fn home_join(&self, parts: &[&str]) -> Option<PathBuf> {
        self.home.as_ref().map(|h| join(h, parts))
    }
}

pub fn join(base: &Path, parts: &[&str]) -> PathBuf {
    let mut p = base.to_path_buf();
    for x in parts {
        p.push(x);
    }
    p
}
