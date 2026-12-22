use crate::detect::{read_uninstall, UninstallEntry};
use crate::error::{Error, Result};
use crate::hub::{run_program, Launched};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SUITE_APPS: &[&str] = &[
    "OpenAsset",
    "OpenAudit",
    "OpenBIM",
    "OpenBackup",
    "OpenBench",
    "OpenCable",
    "OpenCalc",
    "OpenClean",
    "OpenDNS",
    "OpenDisk",
    "OpenDriver",
    "OpenFPS",
    "OpenGarage",
    "OpenIndex",
    "OpenLauncher",
    "OpenLearn",
    "OpenMesh3D",
    "OpenMonitor",
    "OpenNet",
    "OpenOBD",
    "OpenOCR",
    "OpenParts",
    "OpenPhoto",
    "OpenPrint",
    "OpenPrivacy",
    "OpenRecover",
    "OpenSchema",
    "OpenSearch",
    "OpenSync",
    "OpenTransfer",
    "OpenTranslate",
    "OpenVault",
];

pub const FIXTURE_ENV: &str = "OPENHUB_LOCAL_APPS_FIXTURE";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LocalApp {
    pub name: String,
    pub version: Option<String>,
    pub exe: String,
    pub folder: String,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Skipped {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LocalApps {
    pub supported: bool,
    pub reason: Option<String>,
    pub test_data: bool,
    pub apps: Vec<LocalApp>,
    pub skipped: Vec<Skipped>,
}

fn unquote(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .unwrap_or(t)
        .trim()
}

fn program_path(icon: &str) -> String {
    let t = unquote(icon);
    let t = match t.rfind(',') {
        Some(i)
            if t[i + 1..]
                .trim()
                .trim_start_matches('-')
                .chars()
                .all(|c| c.is_ascii_digit()) =>
        {
            &t[..i]
        }
        _ => t,
    };
    unquote(t).to_string()
}

fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
        || (p.starts_with('/') && !p.starts_with("//"))
}

fn norm_dir(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn split(p: &str) -> (&str, &str) {
    match p.rfind(['\\', '/']) {
        Some(i) => (&p[..i], &p[i + 1..]),
        None => ("", p),
    }
}

pub fn resolve(
    e: &UninstallEntry,
    exists: &dyn Fn(&Path) -> bool,
) -> std::result::Result<(String, String), String> {
    let folder = match e.location.as_deref().map(unquote).filter(|s| !s.is_empty()) {
        Some(l) => l.to_string(),
        None => {
            let u = e
                .uninstaller
                .as_deref()
                .map(unquote)
                .filter(|s| !s.is_empty())
                .ok_or("the uninstall entry names no install folder")?;
            split(u).0.to_string()
        }
    };
    if !is_absolute(&folder) {
        return Err("the install folder is not an absolute local path".into());
    }
    let exe = program_path(
        e.icon
            .as_deref()
            .ok_or("the uninstall entry names no program (DisplayIcon)")?,
    );
    if !is_absolute(&exe) {
        return Err("the program path is not an absolute local path".into());
    }
    let (dir, file) = split(&exe);
    if !file.to_lowercase().ends_with(".exe") {
        return Err("the program is not an .exe file".into());
    }
    if file.to_lowercase().starts_with("uninstall") {
        return Err("the program path points to the uninstaller".into());
    }
    if norm_dir(dir) != norm_dir(&folder) {
        return Err("the program is not directly in the install folder".into());
    }
    if !exists(Path::new(&exe)) {
        return Err("the program file is missing".into());
    }
    Ok((exe, folder))
}

pub fn match_local(
    entries: &[UninstallEntry],
    exists: &dyn Fn(&Path) -> bool,
) -> (Vec<LocalApp>, Vec<Skipped>) {
    let mut apps: Vec<LocalApp> = vec![];
    let mut skipped = vec![];
    for e in entries {
        let Some(name) = SUITE_APPS
            .iter()
            .find(|n| n.eq_ignore_ascii_case(e.display_name.trim()))
        else {
            continue;
        };
        if apps.iter().any(|a| a.name == *name) {
            continue;
        }
        match resolve(e, exists) {
            Ok((exe, folder)) => apps.push(LocalApp {
                name: name.to_string(),
                version: e.version.clone(),
                exe,
                folder,
                scope: e.scope.clone(),
            }),
            Err(reason) => skipped.push(Skipped {
                name: name.to_string(),
                reason,
            }),
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    skipped.retain(|s| !apps.iter().any(|a| a.name == s.name));
    (apps, skipped)
}

fn fixture() -> Option<PathBuf> {
    if std::env::var("OPENHUB_DEV_TOOLS").as_deref() != Ok("1") {
        return None;
    }
    std::env::var_os(FIXTURE_ENV).map(PathBuf::from)
}

pub fn local_apps() -> LocalApps {
    let exists = |p: &Path| p.is_file();
    let (entries, test_data) = match fixture() {
        Some(f) => {
            let entries: Vec<UninstallEntry> = std::fs::read(&f)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            (Ok(entries), true)
        }
        None => (read_uninstall(), false),
    };
    match entries {
        Ok(entries) => {
            let (apps, skipped) = match_local(&entries, &exists);
            LocalApps {
                supported: true,
                reason: None,
                test_data,
                apps,
                skipped,
            }
        }
        Err(reason) => LocalApps {
            supported: false,
            reason: Some(reason),
            test_data,
            apps: vec![],
            skipped: vec![],
        },
    }
}

pub fn launch_local(name: &str, watch: Duration) -> Result<(LocalApp, Launched)> {
    let l = local_apps();
    if !l.supported {
        return Err(Error::Refused(l.reason.unwrap_or_else(|| {
            "programs installed on this computer are only listed on Windows".into()
        })));
    }
    let app = l
        .apps
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| Error::NotFound(format!("{name} is not installed on this computer, or its uninstall entry does not name a usable program")))?;
    let launched = run_program(PathBuf::from(&app.exe), watch)?;
    Ok((app, launched))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(
        name: &str,
        location: Option<&str>,
        icon: Option<&str>,
        uninstaller: Option<&str>,
    ) -> UninstallEntry {
        UninstallEntry {
            key: name.into(),
            display_name: name.into(),
            version: Some("0.1.0".into()),
            publisher: None,
            location: location.map(str::to_string),
            scope: "user".into(),
            icon: icon.map(str::to_string),
            uninstaller: uninstaller.map(str::to_string),
        }
    }

    const BASE: &str = r"C:\Users\me\AppData\Local\OpenCalc";

    #[test]
    fn a_tauri_nsis_entry_resolves_to_its_program() {
        let e = entry(
            "OpenCalc",
            None,
            Some(r"C:\Users\me\AppData\Local\OpenCalc\opencalc-app.exe"),
            Some(r#""C:\Users\me\AppData\Local\OpenCalc\uninstall.exe""#),
        );
        let (exe, folder) = resolve(&e, &|_| true).unwrap();
        assert_eq!(exe, r"C:\Users\me\AppData\Local\OpenCalc\opencalc-app.exe");
        assert_eq!(folder, BASE);
    }

    #[test]
    fn icon_index_and_quotes_are_removed() {
        assert_eq!(program_path(r#""C:\A\b.exe",0"#), r"C:\A\b.exe");
        assert_eq!(program_path(r"C:\A\b.exe,-101"), r"C:\A\b.exe");
        assert_eq!(program_path(r"C:\A,B\b.exe"), r"C:\A,B\b.exe");
    }

    #[test]
    fn unsafe_or_unusable_entries_are_refused_with_a_reason() {
        let refused = |e: UninstallEntry| resolve(&e, &|_| true).unwrap_err();
        assert!(refused(entry("OpenCalc", Some(BASE), None, None)).contains("names no program"));
        assert!(refused(entry(
            "OpenCalc",
            Some(BASE),
            Some(r"C:\Windows\System32\cmd.exe"),
            None
        ))
        .contains("not directly in the install folder"));
        assert!(refused(entry(
            "OpenCalc",
            Some(BASE),
            Some(r"C:\Users\me\AppData\Local\OpenCalc\sub\x.exe"),
            None
        ))
        .contains("not directly"));
        assert!(refused(entry(
            "OpenCalc",
            Some(BASE),
            Some(r"C:\Users\me\AppData\Local\OpenCalc\uninstall.exe"),
            None
        ))
        .contains("uninstaller"));
        assert!(refused(entry(
            "OpenCalc",
            Some(BASE),
            Some(r"C:\Users\me\AppData\Local\OpenCalc\run.bat"),
            None
        ))
        .contains(".exe"));
        assert!(refused(entry(
            "OpenCalc",
            Some(r"\\server\share\OpenCalc"),
            Some(r"\\server\share\OpenCalc\a.exe"),
            None
        ))
        .contains("absolute local path"));
        assert!(refused(entry(
            "OpenCalc",
            Some(r"OpenCalc"),
            Some(r"OpenCalc\a.exe"),
            None
        ))
        .contains("absolute local path"));
        assert!(refused(entry("OpenCalc", None, Some(r"C:\X\a.exe"), None))
            .contains("no install folder"));
        let e = entry(
            "OpenCalc",
            Some(BASE),
            Some(r"C:\Users\me\AppData\Local\OpenCalc\opencalc-app.exe"),
            None,
        );
        assert!(resolve(&e, &|_| false).unwrap_err().contains("missing"));
    }

    #[test]
    fn only_exact_suite_names_are_listed_and_openhub_itself_is_not() {
        let ok = |n: &str| {
            entry(
                n,
                Some(&format!(r"C:\L\{n}")),
                Some(&format!(r"C:\L\{n}\{}-app.exe", n.to_lowercase())),
                None,
            )
        };
        let entries = vec![
            ok("OpenCalc"),
            ok("opennet"),
            ok("OpenCalc Pro"),
            ok("OpenHub"),
            ok("Something Else"),
            entry("OpenVault", Some(r"C:\L\OpenVault"), None, None),
            ok("OpenCalc"),
        ];
        let (apps, skipped) = match_local(&entries, &|_| true);
        let names: Vec<_> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["OpenCalc", "OpenNet"]);
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].name, "OpenVault");
    }

    #[test]
    fn the_list_matches_the_ecosystem_registry_when_it_is_present() {
        let reg = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../ecosystem/registry.json");
        let Ok(text) = std::fs::read_to_string(&reg) else {
            return;
        };
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut want: Vec<String> = v["projects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| {
                p["location"]
                    .as_str()
                    .is_some_and(|l| l.starts_with("OpenSuite/incubator/"))
            })
            .map(|p| p["name"].as_str().unwrap().to_string())
            .filter(|n| n != "OpenUI" && n != "OpenHub")
            .collect();
        want.sort_by_key(|n| n.to_lowercase());
        let mut have: Vec<String> = SUITE_APPS.iter().map(|s| s.to_string()).collect();
        have.sort_by_key(|n| n.to_lowercase());
        assert_eq!(have, want);
    }
}
