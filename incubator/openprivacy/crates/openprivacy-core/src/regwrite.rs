use crate::change::Registry;
use crate::reg::{RawValue, Read};
use std::io;
use winreg::enums::{
    RegType, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_READ,
    KEY_SET_VALUE, KEY_WOW64_64KEY,
};
use winreg::RegKey;

pub struct WinRegistry {
    writable: Vec<(String, String)>,
}

fn map_err<T>(e: io::Error) -> Read<T> {
    match e.kind() {
        io::ErrorKind::NotFound => Read::Missing,
        io::ErrorKind::PermissionDenied => Read::Denied,
        _ => Read::Error(e.to_string()),
    }
}

fn split(key: &str) -> (String, &str) {
    let (root, rest) = key.split_once('\\').unwrap_or((key, ""));
    (root.to_ascii_uppercase(), rest)
}

fn reg_type(t: u32) -> Option<RegType> {
    Some(match t {
        0 => RegType::REG_NONE,
        1 => RegType::REG_SZ,
        2 => RegType::REG_EXPAND_SZ,
        3 => RegType::REG_BINARY,
        4 => RegType::REG_DWORD,
        5 => RegType::REG_DWORD_BIG_ENDIAN,
        6 => RegType::REG_LINK,
        7 => RegType::REG_MULTI_SZ,
        8 => RegType::REG_RESOURCE_LIST,
        9 => RegType::REG_FULL_RESOURCE_DESCRIPTOR,
        10 => RegType::REG_RESOURCE_REQUIREMENTS_LIST,
        11 => RegType::REG_QWORD,
        _ => return None,
    })
}

impl WinRegistry {
    pub fn new(writable: Vec<(String, String)>) -> WinRegistry {
        WinRegistry { writable }
    }

    fn user_key(&self, key: &str, name: &str) -> Result<String, String> {
        let (root, rest) = split(key);
        if root != "HKCU" || rest.is_empty() {
            return Err(format!(
                "refused: only HKCU values may be written, not {key}"
            ));
        }
        if !self
            .writable
            .iter()
            .any(|(k, n)| k.eq_ignore_ascii_case(key) && n.eq_ignore_ascii_case(name))
        {
            return Err(format!("refused: {key}\\{name} is not a supported setting"));
        }
        Ok(rest.to_string())
    }
}

impl Registry for WinRegistry {
    fn get(&self, key: &str, name: &str) -> Read<RawValue> {
        let (root, rest) = split(key);
        let hkey = match root.as_str() {
            "HKLM" => HKEY_LOCAL_MACHINE,
            "HKCU" => HKEY_CURRENT_USER,
            "HKCR" => HKEY_CLASSES_ROOT,
            _ => return Read::Error(format!("unknown hive in {key}")),
        };
        match RegKey::predef(hkey)
            .open_subkey_with_flags(rest, KEY_READ | KEY_WOW64_64KEY)
            .and_then(|k| k.get_raw_value(name))
        {
            Ok(v) => Read::Ok(RawValue {
                vtype: v.vtype.clone() as u32,
                data: v.bytes.to_vec(),
            }),
            Err(e) => map_err(e),
        }
    }

    fn set(&self, key: &str, name: &str, value: &RawValue) -> Result<(), String> {
        let rest = self.user_key(key, name)?;
        let vtype = reg_type(value.vtype)
            .ok_or_else(|| format!("refused: unknown registry type {}", value.vtype))?;
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(&rest, KEY_SET_VALUE | KEY_QUERY_VALUE | KEY_WOW64_64KEY)
            .map_err(|e| e.to_string())?;
        k.set_raw_value(
            name,
            &winreg::RegValue {
                bytes: value.data.clone().into(),
                vtype,
            },
        )
        .map_err(|e| e.to_string())
    }

    fn delete(&self, key: &str, name: &str) -> Result<(), String> {
        let rest = self.user_key(key, name)?;
        let k = match RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(&rest, KEY_SET_VALUE | KEY_WOW64_64KEY)
        {
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        match k.delete_value(name) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}
