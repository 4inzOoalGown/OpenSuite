use super::{Collected, SoftwareItem};
use crate::obs::Observation;
use crate::parse::windows::{self as w, RegKey};
use crate::probe::{Cmd, Probe};
use serde_json::{json, Map, Value};

pub const PS_SCRIPT: &str = r#"$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$r=[ordered]@{}
function ms($d){ try { if($d){ ([DateTimeOffset]([datetime]$d)).ToUnixTimeMilliseconds() } else { $null } } catch { $null } }
function sec($n,[scriptblock]$b){ try { $r[$n]=@{ok=(& $b)} } catch { $r[$n]=@{error="$($_.CategoryInfo.Category)";message="$($_.Exception.Message)"} } }
sec 'os' { $o=Get-CimInstance Win32_OperatingSystem; @{caption="$($o.Caption)";version="$($o.Version)";build="$($o.BuildNumber)"} }
sec 'hotfix' { @(Get-CimInstance Win32_QuickFixEngineering | ForEach-Object { @{id="$($_.HotFixID)";installed=(ms $_.InstalledOn);installed_raw="$($_.InstalledOn)";description="$($_.Description)"} }) }
sec 'firewall' { @(Get-NetFirewallProfile | ForEach-Object { @{name="$($_.Name)";enabled="$($_.Enabled)";inbound="$($_.DefaultInboundAction)";outbound="$($_.DefaultOutboundAction)"} }) }
sec 'defender' { $m=Get-MpComputerStatus; @{realtime=$m.RealTimeProtectionEnabled;antivirus=$m.AntivirusEnabled;service=$m.AMServiceEnabled;signatures=(ms $m.AntivirusSignatureLastUpdated);version="$($m.AntivirusSignatureVersion)"} }
sec 'bitlocker' { @(Get-CimInstance -Namespace 'root\cimv2\Security\MicrosoftVolumeEncryption' -ClassName Win32_EncryptableVolume | ForEach-Object { @{drive="$($_.DriveLetter)";protection=$_.ProtectionStatus;conversion=$_.ConversionStatus} }) }
sec 'systemdrive' { "$env:SystemDrive" }
sec 'smb' { $s=Get-SmbServerConfiguration; @{smb1=$s.EnableSMB1Protocol} }
sec 'users' { @(Get-LocalUser | ForEach-Object { @{name="$($_.Name)";enabled=$_.Enabled;password_required=$_.PasswordRequired;last_logon=(ms $_.LastLogon);sid="$($_.SID)"} }) }
sec 'listen' { @(Get-NetTCPConnection -State Listen | ForEach-Object { @{address="$($_.LocalAddress)";port=$_.LocalPort} }) }
sec 'software' { @(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -and -not $_.SystemComponent } | ForEach-Object { @{name="$($_.DisplayName)";version="$($_.DisplayVersion)";publisher="$($_.Publisher)";date="$($_.InstallDate)";key="$($_.PSPath)"} }) }
$r | ConvertTo-Json -Depth 5 -Compress
"#;

const PS_SRC: &str = "PowerShell (read-only cmdlets: Get-CimInstance, Get-NetFirewallProfile, Get-MpComputerStatus, Get-SmbServerConfiguration, Get-LocalUser, Get-NetTCPConnection, Get-ItemProperty)";

fn ps_cmd(script: &str) -> Cmd<'static> {
    Cmd {
        id: "powershell-audit",
        program: "powershell.exe",
        args: vec![
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-ExecutionPolicy".into(),
            "RemoteSigned".into(),
            "-EncodedCommand".into(),
            w::base64_utf16le(script),
        ],
    }
}

pub fn reg_id(key: &str) -> String {
    format!("reg {key}")
}

enum Reg {
    Found(RegKey, String),
    Missing,
    Failed(Observation),
}

fn reg(pr: &dyn Probe, key: &str, admin: Option<bool>, id: &str) -> Reg {
    let rid = reg_id(key);
    let c = Cmd {
        id: &rid,
        program: "reg",
        args: vec!["query".into(), key.into()],
    };
    let src = format!("registry {key} (reg query)");
    match pr.run(&c) {
        Ok(o) if o.code == Some(0) => match w::reg_query(&o.stdout).into_iter().next() {
            Some(k) => Reg::Found(k, o.stdout),
            None => Reg::Failed(Observation::unknown(
                id,
                "parse_error",
                "reg query output not understood",
                src,
            )),
        },
        Ok(o) if o.code == Some(1) => Reg::Missing,
        Ok(o) => Reg::Failed(Observation::unknown(
            id,
            "command_failed",
            format!("exit code {:?}: {}", o.code, o.stderr.trim()),
            src,
        )),
        Err(e) => Reg::Failed(Observation::from_err(id, &e, src, admin)),
    }
}

fn reg_dword(
    pr: &dyn Probe,
    c: &mut Collected,
    id: &str,
    key: &str,
    name: &str,
    default: Option<(u64, &str)>,
    admin: Option<bool>,
) -> Option<u64> {
    let src = format!("registry {key}\\{name}");
    let (o, v) = match reg(pr, key, admin, id) {
        Reg::Found(k, _) => match k.get(name).and_then(|v| v.dword().map(|d| (d, v.clone()))) {
            Some((d, v)) => (
                Observation::ok(
                    id,
                    d,
                    format!("{}\n    {}    {}    {}", k.path, v.name, v.kind, v.data),
                    src,
                ),
                Some(d),
            ),
            None => missing(id, &src, default),
        },
        Reg::Missing => missing(id, &src, default),
        Reg::Failed(o) => (o, None),
    };
    c.push(o);
    v
}

fn missing(id: &str, src: &str, default: Option<(u64, &str)>) -> (Observation, Option<u64>) {
    match default {
        Some((d, why)) => (
            Observation::ok(id, d, "value not set", src).with_note(format!("Not set: {why}")),
            Some(d),
        ),
        None => (
            Observation::unknown(id, "not_set", "The registry value is not set", src),
            None,
        ),
    }
}

#[allow(clippy::result_large_err)]
fn section<'a>(
    ps: &'a Result<(Map<String, Value>, String), Observation>,
    name: &str,
) -> Result<&'a Value, Observation> {
    match ps {
        Err(o) => Err(o.clone()),
        Ok((m, _)) => match m.get(name) {
            Some(s) if s.get("ok").is_some() => Ok(&s["ok"]),
            Some(s) => {
                let cat = s["error"].as_str().unwrap_or("");
                let msg = s["message"].as_str().unwrap_or("").to_string();
                let src = format!("PowerShell section {name}");
                Err(match cat {
                    "PermissionDenied" => Observation::needs_admin("", format!("Access denied: needs administrator rights. OpenAudit does not elevate itself. ({msg})"), src),
                    "ObjectNotFound" => Observation::unknown("", "not_available", format!("Not available on this system: {msg}"), src),
                    _ => Observation::unknown("", "command_failed", format!("{cat}: {msg}"), src),
                })
            }
            None => Err(Observation::unknown(
                "",
                "no_data",
                format!("PowerShell returned no {name} section"),
                PS_SRC,
            )),
        },
    }
}

fn with_id(mut o: Observation, id: &str) -> Observation {
    o.id = id.into();
    o
}

fn raw_json(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

#[allow(clippy::result_large_err)]
fn powershell(pr: &dyn Probe, script: &str, admin: Option<bool>) -> Ps {
    let k = ps_cmd(script);
    match pr.run(&k) {
        Ok(o) => {
            match serde_json::from_str::<Value>(o.stdout.trim().trim_start_matches('\u{feff}')) {
                Ok(Value::Object(m)) => Ok((m, o.stdout)),
                _ => Err(Observation::unknown(
                    "",
                    "command_failed",
                    format!(
                        "PowerShell output not understood (exit code {:?}): {}",
                        o.code,
                        crate::excerpt(o.stderr.trim(), 300)
                    ),
                    PS_SRC,
                )),
            }
        }
        Err(e) => Err(Observation::from_err("", &e, PS_SRC, admin)),
    }
}

fn script_for(sections: &[&str]) -> String {
    PS_SCRIPT
        .lines()
        .filter(|l| match l.strip_prefix("sec '") {
            Some(r) => sections.contains(&r.split('\'').next().unwrap_or("")),
            None => true,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn collect_for(pr: &dyn Probe, c: &mut Collected, check: &str) {
    let admin = pr.is_admin();
    let part = check.split('.').nth(1).unwrap_or("");
    let sections: &[&str] = match part {
        "os" => &["os"],
        "updates" if check.ends_with(".last_install") => &["hotfix"],
        "firewall" => &["firewall"],
        "defender" => &["defender"],
        "bitlocker" => &["systemdrive", "bitlocker"],
        "accounts" => &["users"],
        "smb1" => &["smb"],
        "net" => &["listen"],
        "software" => &["software"],
        _ => &[],
    };
    let ps: Ps = if sections.is_empty() {
        Err(Observation::unknown("", "no_data", "not run", PS_SRC))
    } else {
        powershell(pr, &script_for(sections), admin)
    };
    match part {
        "os" => system(pr, c, &ps, admin),
        "updates" => updates(pr, c, &ps, admin),
        "firewall" => firewall(pr, c, &ps, admin),
        "defender" | "bitlocker" | "uac" | "boot" | "autorun" | "autoplay" => {
            protection(pr, c, &ps, admin)
        }
        "accounts" | "policy" => accounts(pr, c, &ps, admin),
        "smb1" | "rdp" | "net" => remote(pr, c, &ps, admin),
        "software" => software(c, &ps),
        _ => {}
    }
}

pub fn collect(pr: &dyn Probe, c: &mut Collected, progress: &dyn Fn(&str)) {
    let admin = pr.is_admin();
    progress("powershell");
    let mut ps: Ps = Err(Observation::unknown("", "no_data", "not run", PS_SRC));
    c.timed("powershell", |_| ps = powershell(pr, PS_SCRIPT, admin));
    progress("system");
    c.timed("system", |c| system(pr, c, &ps, admin));
    progress("updates");
    c.timed("updates", |c| updates(pr, c, &ps, admin));
    progress("firewall");
    c.timed("firewall", |c| firewall(pr, c, &ps, admin));
    progress("protection");
    c.timed("protection", |c| protection(pr, c, &ps, admin));
    progress("accounts");
    c.timed("accounts", |c| accounts(pr, c, &ps, admin));
    progress("remote");
    c.timed("remote", |c| remote(pr, c, &ps, admin));
    progress("software");
    c.timed("software", |c| software(c, &ps));
}

type Ps = Result<(Map<String, Value>, String), Observation>;

fn system(pr: &dyn Probe, c: &mut Collected, ps: &Ps, admin: Option<bool>) {
    let id = "windows.os.version";
    let key = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let os = section(ps, "os");
    let regk = reg(pr, key, admin, id);
    let o = match (&os, regk) {
        (Ok(v), r) => {
            let (dv, ubr, rawreg) = match r {
                Reg::Found(k, raw) => (
                    k.get("DisplayVersion")
                        .map(|x| x.data.clone())
                        .unwrap_or_default(),
                    k.get("UBR").and_then(|x| x.dword()),
                    raw,
                ),
                _ => (String::new(), None, String::new()),
            };
            let build = v["build"].as_str().unwrap_or("").to_string();
            let name = format!(
                "{} {} (build {}{})",
                v["caption"].as_str().unwrap_or("Windows"),
                dv,
                build,
                ubr.map(|u| format!(".{u}")).unwrap_or_default()
            )
            .replace("  ", " ");
            Observation::ok(
                id,
                json!({ "name": name, "build": build, "display_version": dv, "ubr": ubr }),
                format!("{}\n{}", raw_json(v), crate::excerpt(&rawreg, 1500)),
                format!("CIM Win32_OperatingSystem; registry {key}"),
            )
        }
        (Err(e), Reg::Found(k, raw)) => {
            let get = |n: &str| k.get(n).map(|x| x.data.clone()).unwrap_or_default();
            let name = format!(
                "{} {} (build {}.{})",
                get("ProductName"),
                get("DisplayVersion"),
                get("CurrentBuild"),
                k.get("UBR").and_then(|x| x.dword()).unwrap_or(0)
            );
            Observation::ok(id, json!({ "name": name, "build": get("CurrentBuild"), "display_version": get("DisplayVersion") }), crate::excerpt(&raw, 2000), format!("registry {key}")).with_note(format!("CIM not available: {}", e.reason.clone().unwrap_or_default()))
        }
        (Err(e), _) => with_id(e.clone(), id),
    };
    c.push(o);
}

fn updates(pr: &dyn Probe, c: &mut Collected, ps: &Ps, admin: Option<bool>) {
    let id = "windows.updates.last_install";
    c.push(match section(ps, "hotfix") {
        Ok(v) => {
            let list = w::ps_list(v);
            let best = list.iter().filter_map(|h| h["installed"].as_i64().map(|t| (t, h))).max_by_key(|x| x.0);
            match best {
                Some((t, h)) => Observation::ok(id, t, format!("{} {} installed {}\n({} hotfixes listed)", h["id"].as_str().unwrap_or(""), h["description"].as_str().unwrap_or(""), h["installed_raw"].as_str().unwrap_or(""), list.len()), "CIM Win32_QuickFixEngineering (InstalledOn)").with_note("Only updates recorded as hotfixes are listed; Microsoft Store and Defender updates are not included."),
                None => Observation::unknown(id, "no_data", format!("No hotfix with an install date ({} entries)", list.len()), "CIM Win32_QuickFixEngineering"),
            }
        }
        Err(o) => with_id(o, id),
    });
    let rid = "windows.updates.reboot_pending";
    let keys = [
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
    ];
    let mut found = Vec::new();
    let mut fail = None;
    for k in keys {
        match reg(pr, k, admin, rid) {
            Reg::Found(key, _) => found.push(key.path),
            Reg::Missing => {}
            Reg::Failed(o) => fail = Some(o),
        }
    }
    let src = format!("registry {}", keys.join("; "));
    c.push(match (found.is_empty(), fail) {
        (false, _) => Observation::ok(rid, true, format!("present: {}", found.join("\n")), src),
        (true, None) => Observation::ok(rid, false, "neither key exists", src),
        (true, Some(o)) => o,
    });
}

fn firewall(pr: &dyn Probe, c: &mut Collected, ps: &Ps, admin: Option<bool>) {
    let profiles: Result<(Vec<w::FwProfile>, String, String), Observation> =
        match section(ps, "firewall") {
            Ok(v) => Ok((
                w::ps_list(v)
                    .iter()
                    .map(|p| w::FwProfile {
                        name: p["name"].as_str().unwrap_or("").to_ascii_lowercase(),
                        enabled: w::ps_bool(&p["enabled"]),
                        inbound: p["inbound"].as_str().map(w::normalize_action),
                        outbound: p["outbound"].as_str().map(w::normalize_action),
                    })
                    .collect(),
                raw_json(v),
                "Get-NetFirewallProfile".into(),
            )),
            Err(e) => {
                let k = Cmd {
                    id: "netsh-firewall",
                    program: "netsh",
                    args: vec!["advfirewall".into(), "show".into(), "allprofiles".into()],
                };
                let src = format!("command {}", k.display());
                match pr.run(&k) {
                    Ok(o) if o.code == Some(0) => {
                        let p = w::netsh_firewall(&o.stdout);
                        if p.is_empty() {
                            Err(Observation::unknown(
                                "",
                                "parse_error",
                                "netsh output not understood (only English output is parsed)",
                                src,
                            ))
                        } else {
                            Ok((
                                p,
                                o.stdout,
                                format!("{src} (fallback: {})", e.reason.unwrap_or_default()),
                            ))
                        }
                    }
                    Ok(o) => Err(Observation::unknown(
                        "",
                        "command_failed",
                        format!("exit code {:?}", o.code),
                        src,
                    )),
                    Err(er) => Err(Observation::from_err("", &er, src, admin)),
                }
            }
        };
    for prof in ["domain", "private", "public"] {
        let eid = format!("windows.firewall.{prof}.enabled");
        let iid = format!("windows.firewall.{prof}.inbound");
        match &profiles {
            Ok((list, raw, src)) => match list.iter().find(|p| p.name == prof) {
                Some(p) => {
                    c.push(match p.enabled {
                        Some(e) => Observation::ok(&eid, e, raw.clone(), src.clone()),
                        None => Observation::unknown(
                            &eid,
                            "parse_error",
                            "state not understood",
                            src.clone(),
                        ),
                    });
                    c.push(match &p.inbound {
                        Some(a) => Observation::ok(&iid, a.as_str(), raw.clone(), src.clone()),
                        None => Observation::unknown(
                            &iid,
                            "parse_error",
                            "inbound action not understood",
                            src.clone(),
                        ),
                    });
                }
                None => {
                    c.push(Observation::unknown(
                        &eid,
                        "no_data",
                        format!("profile {prof} not reported"),
                        src.clone(),
                    ));
                    c.push(Observation::unknown(
                        &iid,
                        "no_data",
                        format!("profile {prof} not reported"),
                        src.clone(),
                    ));
                }
            },
            Err(o) => {
                c.push(with_id(o.clone(), &eid));
                c.push(with_id(o.clone(), &iid));
            }
        }
    }
}

fn protection(pr: &dyn Probe, c: &mut Collected, ps: &Ps, admin: Option<bool>) {
    match section(ps, "defender") {
        Ok(v) => {
            let raw = raw_json(v);
            c.push(match w::ps_bool(&v["realtime"]) {
                Some(b) => Observation::ok("windows.defender.realtime", b, raw.clone(), "Get-MpComputerStatus RealTimeProtectionEnabled").with_note("If another antivirus product is installed, Defender real-time protection is normally off; check that product instead."),
                None => Observation::unknown("windows.defender.realtime", "no_data", "RealTimeProtectionEnabled not reported", "Get-MpComputerStatus"),
            });
            c.push(match v["signatures"].as_i64() {
                Some(t) => Observation::ok(
                    "windows.defender.signatures",
                    t,
                    raw,
                    "Get-MpComputerStatus AntivirusSignatureLastUpdated",
                ),
                None => Observation::unknown(
                    "windows.defender.signatures",
                    "no_data",
                    "AntivirusSignatureLastUpdated not reported",
                    "Get-MpComputerStatus",
                ),
            });
        }
        Err(o) => {
            c.push(with_id(o.clone(), "windows.defender.realtime"));
            c.push(with_id(o, "windows.defender.signatures"));
        }
    }
    let id = "windows.bitlocker.system";
    let drive = section(ps, "systemdrive")
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| "C:".into());
    c.push(match section(ps, "bitlocker") {
        Ok(v) => {
            let list = w::ps_list(v);
            match list.iter().find(|x| {
                x["drive"]
                    .as_str()
                    .is_some_and(|d| d.eq_ignore_ascii_case(&drive))
            }) {
                Some(x) => {
                    let st = match x["protection"].as_i64() {
                        Some(1) => "on",
                        Some(0) => "off",
                        Some(2) => "unknown",
                        _ => "unknown",
                    };
                    if st == "unknown" {
                        Observation::unknown(
                            id,
                            "no_data",
                            "ProtectionStatus is unknown (volume may be locked)",
                            "CIM Win32_EncryptableVolume",
                        )
                    } else {
                        Observation::ok(
                            id,
                            st,
                            raw_json(x),
                            "CIM Win32_EncryptableVolume ProtectionStatus",
                        )
                    }
                }
                None => Observation::ok(
                    id,
                    "off",
                    format!(
                        "system drive {drive} is not listed as an encryptable volume\n{}",
                        raw_json(v)
                    ),
                    "CIM Win32_EncryptableVolume",
                ),
            }
        }
        Err(o) => with_id(o, id),
    });
    let key = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";
    reg_dword(
        pr,
        c,
        "windows.uac.enabled",
        key,
        "EnableLUA",
        Some((1, "Windows enables UAC when EnableLUA is absent")),
        admin,
    );
    reg_dword(
        pr,
        c,
        "windows.uac.consent_admin",
        key,
        "ConsentPromptBehaviorAdmin",
        Some((
            5,
            "Windows default 5 (prompt for consent for non-Windows binaries)",
        )),
        admin,
    );
    reg_dword(
        pr,
        c,
        "windows.uac.secure_desktop",
        key,
        "PromptOnSecureDesktop",
        Some((1, "Windows default 1")),
        admin,
    );
    let sb = r"HKLM\SYSTEM\CurrentControlSet\Control\SecureBoot\State";
    let id = "windows.boot.secure_boot";
    c.push(match reg(pr, sb, admin, id) {
        Reg::Found(k, raw) => match k.get("UEFISecureBootEnabled").and_then(|v| v.dword()) {
            Some(d) => Observation::ok(
                id,
                d == 1,
                raw,
                format!("registry {sb}\\UEFISecureBootEnabled"),
            ),
            None => Observation::unknown(
                id,
                "not_set",
                "UEFISecureBootEnabled is not set",
                format!("registry {sb}"),
            ),
        },
        Reg::Missing => Observation::unknown(
            id,
            "no_efi",
            "The SecureBoot state key does not exist (legacy BIOS boot or not supported)",
            format!("registry {sb}"),
        ),
        Reg::Failed(o) => o,
    });
    let ex = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    let excu = r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    let id = "windows.autorun.drive_types";
    let lm = match reg(pr, ex, admin, id) {
        Reg::Found(k, _) => k
            .get("NoDriveTypeAutoRun")
            .and_then(|v| v.dword())
            .map(|d| (d, ex)),
        _ => None,
    };
    let cu = match reg(pr, excu, admin, id) {
        Reg::Found(k, _) => k
            .get("NoDriveTypeAutoRun")
            .and_then(|v| v.dword())
            .map(|d| (d, excu)),
        _ => None,
    };
    c.push(match lm.or(cu) {
        Some((d, k)) => Observation::ok(id, d, format!("{k}\n    NoDriveTypeAutoRun    REG_DWORD    0x{d:x}"), format!("registry {k}\\NoDriveTypeAutoRun")),
        None => Observation::ok(id, 0x91, "value not set in HKLM or HKCU", format!("registry {ex}\\NoDriveTypeAutoRun; {excu}\\NoDriveTypeAutoRun")).with_note("Not set: Windows default 0x91 (AutoRun off for unknown, network and removable drive types, still on for others)."),
    });
    reg_dword(
        pr,
        c,
        "windows.autoplay.disabled",
        r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers",
        "DisableAutoplay",
        Some((0, "Windows default 0 (AutoPlay on)")),
        admin,
    );
}

fn accounts(pr: &dyn Probe, c: &mut Collected, ps: &Ps, admin: Option<bool>) {
    match section(ps, "users") {
        Ok(v) => {
            let users = w::ps_list(v);
            let raw = raw_json(v);
            let by_rid = |rid: &str| {
                users
                    .iter()
                    .find(|u| u["sid"].as_str().is_some_and(|s| s.ends_with(rid)))
            };
            for (id, rid) in [
                ("windows.accounts.guest_enabled", "-501"),
                ("windows.accounts.admin_enabled", "-500"),
            ] {
                c.push(match by_rid(rid) {
                    Some(u) => Observation::ok(
                        id,
                        w::ps_bool(&u["enabled"]).unwrap_or(false),
                        format!(
                            "{} (SID …{rid}) enabled={}",
                            u["name"].as_str().unwrap_or(""),
                            u["enabled"]
                        ),
                        "Get-LocalUser",
                    ),
                    None => Observation::unknown(
                        id,
                        "no_data",
                        format!("No local account with RID {}", &rid[1..]),
                        "Get-LocalUser",
                    ),
                });
            }
            let enabled: Vec<&Value> = users
                .iter()
                .filter(|u| w::ps_bool(&u["enabled"]) == Some(true))
                .collect();
            let nopw: Vec<&str> = enabled
                .iter()
                .filter(|u| w::ps_bool(&u["password_required"]) == Some(false))
                .filter_map(|u| u["name"].as_str())
                .collect();
            c.push(Observation::ok("windows.accounts.no_password_required", json!(nopw), raw.clone(), "Get-LocalUser PasswordRequired").with_note("PasswordRequired=False means the account may have an empty password; it does not prove that the password is empty."));
            let list: Vec<Value> = enabled
                .iter()
                .map(|u| json!({ "name": u["name"], "last_logon": u["last_logon"] }))
                .collect();
            c.push(Observation::ok(
                "windows.accounts.local",
                Value::Array(list),
                raw,
                "Get-LocalUser (Name, Enabled, LastLogon)",
            ));
        }
        Err(o) => {
            for id in [
                "windows.accounts.guest_enabled",
                "windows.accounts.admin_enabled",
                "windows.accounts.no_password_required",
                "windows.accounts.local",
            ] {
                c.push(with_id(o.clone(), id));
            }
        }
    }
    let k = Cmd {
        id: "net-accounts",
        program: "net",
        args: vec!["accounts".into()],
    };
    let src = format!("command {}", k.display());
    let ids = [
        "windows.policy.min_password_length",
        "windows.policy.lockout_threshold",
        "windows.policy.max_password_age",
    ];
    match pr.run(&k) {
        Ok(o) if o.code == Some(0) => {
            let n = w::net_accounts(&o.stdout);
            let note = (n.matched_by == "position")
                .then_some("Output is not in English; values were read by line position.");
            let push = |c: &mut Collected, id: &str, v: Option<Value>| {
                let mut ob = match v {
                    Some(v) => Observation::ok(id, v, o.stdout.trim(), src.clone()),
                    None => Observation::unknown(
                        id,
                        "parse_error",
                        "net accounts output not understood",
                        src.clone(),
                    ),
                };
                if let Some(n) = note {
                    ob = ob.with_note(n);
                }
                c.push(ob);
            };
            push(c, ids[0], n.min_password_length.map(Value::from));
            push(c, ids[1], n.lockout_threshold.map(Value::from));
            push(
                c,
                ids[2],
                n.max_password_age_days
                    .map(|x| x.map(Value::from).unwrap_or(Value::from("unlimited"))),
            );
        }
        Ok(o) => {
            for id in ids {
                c.push(Observation::unknown(
                    id,
                    "command_failed",
                    format!("exit code {:?}: {}", o.code, o.stderr.trim()),
                    src.clone(),
                ));
            }
        }
        Err(e) => {
            for id in ids {
                c.push(Observation::from_err(id, &e, src.clone(), admin));
            }
        }
    }
}

fn remote(pr: &dyn Probe, c: &mut Collected, ps: &Ps, admin: Option<bool>) {
    c.push(match section(ps, "smb") {
        Ok(v) => match w::ps_bool(&v["smb1"]) {
            Some(b) => Observation::ok(
                "windows.smb1.server",
                b,
                raw_json(v),
                "Get-SmbServerConfiguration EnableSMB1Protocol",
            ),
            None => Observation::unknown(
                "windows.smb1.server",
                "no_data",
                "EnableSMB1Protocol not reported",
                "Get-SmbServerConfiguration",
            ),
        },
        Err(o) => with_id(o, "windows.smb1.server"),
    });
    let ts = r"HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server";
    let deny = reg_dword_value(pr, ts, "fDenyTSConnections", admin, "windows.rdp.enabled");
    let rdp_on = match deny {
        Ok((d, raw)) => {
            c.push(Observation::ok(
                "windows.rdp.enabled",
                d == 0,
                raw,
                format!("registry {ts}\\fDenyTSConnections"),
            ));
            Some(d == 0)
        }
        Err(o) => {
            c.push(o);
            None
        }
    };
    let rdp = r"HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp";
    if rdp_on == Some(false) {
        c.push(Observation::not_applicable(
            "windows.rdp.nla",
            "rdp_disabled",
            "Remote Desktop is not allowed on this computer",
            format!("registry {ts}\\fDenyTSConnections"),
        ));
    } else {
        reg_dword(
            pr,
            c,
            "windows.rdp.nla",
            rdp,
            "UserAuthentication",
            None,
            admin,
        );
    }
    c.push(match section(ps, "listen") {
        Ok(v) => {
            let mut l: Vec<(String, u64)> = w::ps_list(v)
                .iter()
                .filter_map(|x| Some((x["address"].as_str()?.to_string(), x["port"].as_u64()?)))
                .collect();
            l.sort();
            l.dedup();
            let open: Vec<Value> = l
                .iter()
                .filter(|(a, _)| !(a.starts_with("127.") || a == "::1"))
                .map(|(a, p)| json!({ "address": a, "port": p }))
                .collect();
            Observation::ok(
                "windows.net.listeners",
                Value::Array(open),
                l.iter()
                    .map(|(a, p)| format!("{a}:{p}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
                "Get-NetTCPConnection -State Listen",
            )
        }
        Err(o) => with_id(o, "windows.net.listeners"),
    });
}

#[allow(clippy::result_large_err)]
fn reg_dword_value(
    pr: &dyn Probe,
    key: &str,
    name: &str,
    admin: Option<bool>,
    id: &str,
) -> Result<(u64, String), Observation> {
    match reg(pr, key, admin, id) {
        Reg::Found(k, raw) => k
            .get(name)
            .and_then(|v| v.dword())
            .map(|d| (d, crate::excerpt(&raw, 1500)))
            .ok_or_else(|| {
                Observation::unknown(
                    id,
                    "not_set",
                    format!("{name} is not set"),
                    format!("registry {key}"),
                )
            }),
        Reg::Missing => Err(Observation::unknown(
            id,
            "not_found",
            "The registry key does not exist",
            format!("registry {key}"),
        )),
        Reg::Failed(o) => Err(o),
    }
}

fn software(c: &mut Collected, ps: &Ps) {
    let id = "windows.software.installed";
    match section(ps, "software") {
        Ok(v) => {
            let mut items: Vec<SoftwareItem> = w::ps_list(v)
                .iter()
                .filter_map(|x| {
                    let key = x["key"].as_str().unwrap_or("");
                    let scope = if key.contains("HKEY_CURRENT_USER") {
                        "HKCU"
                    } else if key.contains("WOW6432Node") {
                        "HKLM 32-bit"
                    } else {
                        "HKLM 64-bit"
                    };
                    Some(SoftwareItem {
                        name: x["name"].as_str()?.to_string(),
                        version: x["version"].as_str().unwrap_or("").to_string(),
                        publisher: x["publisher"].as_str().unwrap_or("").to_string(),
                        arch: scope.into(),
                        source: "registry".into(),
                        installed: x["date"]
                            .as_str()
                            .filter(|d| d.len() == 8)
                            .map(|d| format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])),
                    })
                })
                .collect();
            items.sort_by(|a, b| {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then(a.arch.cmp(&b.arch))
            });
            items.dedup();
            c.push(Observation::ok(id, items.len(), format!("{} entries", items.len()), "registry HKLM and HKCU ...\\Windows\\CurrentVersion\\Uninstall (64-bit, WOW6432Node, current user)"));
            c.software = items;
        }
        Err(o) => c.push(with_id(o, id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn script_keeps_only_the_needed_sections() {
        let s = script_for(&["firewall"]);
        assert!(s.contains("Get-NetFirewallProfile") && s.contains("ConvertTo-Json"));
        assert_eq!(s.lines().filter(|l| l.starts_with("sec '")).count(), 1);
        for n in [
            "os",
            "hotfix",
            "firewall",
            "defender",
            "bitlocker",
            "systemdrive",
            "smb",
            "users",
            "listen",
            "software",
        ] {
            assert!(script_for(&[n]).contains(&format!("sec '{n}'")), "{n}");
        }
    }
}
