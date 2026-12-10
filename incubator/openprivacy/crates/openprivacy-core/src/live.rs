use crate::reg::{Read, RegValue, Source, StartupFolder};
use std::io;
use std::path::PathBuf;
use winreg::enums::*;
use winreg::RegKey;

pub struct LiveRegistry;

fn map_err<T>(e: io::Error) -> Read<T> {
    match e.kind() {
        io::ErrorKind::NotFound => Read::Missing,
        io::ErrorKind::PermissionDenied => Read::Denied,
        _ => Read::Error(e.to_string()),
    }
}

fn open(key: &str) -> Result<RegKey, io::Error> {
    let (root, rest) = key.split_once('\\').unwrap_or((key, ""));
    let hkey = match root.to_ascii_uppercase().as_str() {
        "HKLM" => HKEY_LOCAL_MACHINE,
        "HKCU" => HKEY_CURRENT_USER,
        "HKCR" => HKEY_CLASSES_ROOT,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown hive")),
    };
    RegKey::predef(hkey).open_subkey_with_flags(rest, KEY_READ | KEY_WOW64_64KEY)
}

fn convert(v: &winreg::RegValue) -> RegValue {
    crate::reg::decode(v.vtype.clone() as u32, &v.bytes)
}

impl Source for LiveRegistry {
    fn value(&self, key: &str, name: &str) -> Read<RegValue> {
        match open(key).and_then(|k| k.get_raw_value(name)) {
            Ok(v) => Read::Ok(convert(&v)),
            Err(e) => map_err(e),
        }
    }

    fn values(&self, key: &str) -> Read<Vec<(String, RegValue)>> {
        match open(key) {
            Ok(k) => Read::Ok(
                k.enum_values()
                    .filter_map(Result::ok)
                    .map(|(n, v)| (n, convert(&v)))
                    .collect(),
            ),
            Err(e) => map_err(e),
        }
    }

    fn subkeys(&self, key: &str) -> Read<Vec<String>> {
        match open(key) {
            Ok(k) => Read::Ok(k.enum_keys().filter_map(Result::ok).collect()),
            Err(e) => map_err(e),
        }
    }

    fn startup_folder(&self, which: StartupFolder) -> (String, Read<Vec<String>>) {
        let base = match which {
            StartupFolder::User => std::env::var_os("APPDATA")
                .map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs\Startup")),
            StartupFolder::Common => std::env::var_os("ProgramData")
                .map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs\StartUp")),
        };
        let Some(dir) = base else {
            return (String::new(), Read::Missing);
        };
        let r = match std::fs::read_dir(&dir) {
            Ok(rd) => {
                let mut l: Vec<String> = rd
                    .filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
                l.sort();
                Read::Ok(l)
            }
            Err(e) => map_err(e),
        };
        (dir.display().to_string(), r)
    }

    fn tasks_csv(&self) -> Read<String> {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let exe = PathBuf::from(root).join(r"System32\schtasks.exe");
        match std::process::Command::new(exe)
            .args(["/query", "/fo", "csv", "/nh"])
            .creation_flags(0x0800_0000)
            .output()
        {
            Ok(o) if o.status.success() => {
                Read::Ok(String::from_utf8_lossy(&o.stdout).into_owned())
            }
            Ok(o) => Read::Error(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => Read::Error(e.to_string()),
        }
    }
}
