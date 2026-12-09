use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Signature {
    Valid { signer: Option<String> },
    Unsigned,
    Invalid { reason: String },
    Unavailable { reason: String },
}

impl std::fmt::Display for Signature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Signature::Valid { signer: Some(s) } => {
                write!(f, "Authenticode signature valid, signed by {s}")
            }
            Signature::Valid { signer: None } => write!(f, "Authenticode signature valid"),
            Signature::Unsigned => write!(f, "no Authenticode signature"),
            Signature::Invalid { reason } => {
                write!(f, "Authenticode signature not trusted: {reason}")
            }
            Signature::Unavailable { reason } => write!(f, "Authenticode not checked: {reason}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Publisher {
    Trusted { name: String },
    Mismatch { expected: String, reason: String },
    Unchecked { expected: String, reason: String },
    Unconfigured,
}

impl Publisher {
    pub fn refused(&self) -> bool {
        matches!(self, Publisher::Mismatch { .. })
    }
}

impl std::fmt::Display for Publisher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Publisher::Trusted { name } => write!(f, "trusted publisher {name}"),
            Publisher::Mismatch { expected, reason } => {
                write!(f, "publisher {expected} expected: {reason}")
            }
            Publisher::Unchecked { expected, reason } => {
                write!(f, "publisher {expected} not checked: {reason}")
            }
            Publisher::Unconfigured => write!(f, "no expected publisher in the catalogue"),
        }
    }
}

pub fn publisher(expected: Option<&str>, sig: &Signature) -> Publisher {
    let Some(expected) = expected else {
        return Publisher::Unconfigured;
    };
    let expected = expected.to_string();
    match sig {
        Signature::Valid { signer: Some(s) } if *s == expected => {
            Publisher::Trusted { name: expected }
        }
        Signature::Valid { signer: Some(s) } => Publisher::Mismatch {
            expected,
            reason: format!("signed by {s}"),
        },
        Signature::Valid { signer: None } => Publisher::Mismatch {
            expected,
            reason: "the signer name could not be read".into(),
        },
        Signature::Unsigned => Publisher::Mismatch {
            expected,
            reason: "the file has no Authenticode signature".into(),
        },
        Signature::Invalid { reason } => Publisher::Mismatch {
            expected,
            reason: format!("the Authenticode signature is not trusted: {reason}"),
        },
        Signature::Unavailable { reason } => Publisher::Unchecked {
            expected,
            reason: reason.clone(),
        },
    }
}

#[cfg(not(windows))]
pub fn check(_path: &Path) -> Signature {
    Signature::Unavailable {
        reason: "Authenticode is only checked on Windows".into(),
    }
}

#[cfg(windows)]
pub fn check(path: &Path) -> Signature {
    use std::mem::size_of;
    use windows::core::{GUID, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{HANDLE, HWND};
    use windows::Win32::Security::Cryptography::{
        CertGetNameStringW, CERT_NAME_SIMPLE_DISPLAY_TYPE,
    };
    use windows::Win32::Security::WinTrust::{
        WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
        WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
        WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    };

    const TRUST_E_NOSIGNATURE: i32 = 0x800B0100u32 as i32;
    const TRUST_E_SUBJECT_FORM_UNKNOWN: i32 = 0x800B0003u32 as i32;
    const TRUST_E_PROVIDER_UNKNOWN: i32 = 0x800B0001u32 as i32;

    let wide = HSTRING::from(path.as_os_str());
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide.as_ptr()),
        hFile: HANDLE::default(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    let mut action: GUID = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let status = unsafe {
        WinVerifyTrust(
            HWND(-1isize as *mut _),
            &mut action,
            &mut data as *mut _ as *mut _,
        )
    };
    let result = match status {
        0 => {
            let signer = unsafe {
                let prov = WTHelperProvDataFromStateData(data.hWVTStateData);
                if prov.is_null() {
                    None
                } else {
                    let sgnr = WTHelperGetProvSignerFromChain(prov, 0, false, 0);
                    if sgnr.is_null() || (*sgnr).csCertChain == 0 || (*sgnr).pasCertChain.is_null()
                    {
                        None
                    } else {
                        let cert = (*(*sgnr).pasCertChain).pCert;
                        let mut buf = [0u16; 256];
                        let n = CertGetNameStringW(
                            cert,
                            CERT_NAME_SIMPLE_DISPLAY_TYPE,
                            0,
                            None,
                            Some(&mut buf),
                        );
                        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
                    }
                }
            };
            Signature::Valid { signer }
        }
        TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN => {
            Signature::Unsigned
        }
        other => Signature::Invalid {
            reason: format!(
                "{}",
                windows::core::Error::from_hresult(windows::core::HRESULT(other))
            ),
        },
    };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe {
        WinVerifyTrust(
            HWND(-1isize as *mut _),
            &mut action,
            &mut data as *mut _ as *mut _,
        );
    }
    result
}
