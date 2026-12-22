use super::{Collected, SoftwareItem};
use crate::obs::Observation;
use crate::parse::linux as p;
use crate::probe::{Cmd, Probe, ReadErr};
use serde_json::{json, Value};

const OS_RELEASE: &str = "/etc/os-release";
const SSHD: &str = "/etc/ssh/sshd_config";
const LOGIN_DEFS: &str = "/etc/login.defs";
const PASSWD: &str = "/etc/passwd";
const SUDOERS: &str = "/etc/sudoers";

pub const WRITABLE_ROOTS: &[&str] = &[
    "/etc",
    "/usr/bin",
    "/usr/sbin",
    "/usr/local/bin",
    "/usr/local/sbin",
    "/usr/lib/systemd",
    "/boot",
];
pub const SUID_ROOTS: &[&str] = &[
    "/usr/bin",
    "/usr/sbin",
    "/usr/local/bin",
    "/usr/local/sbin",
    "/usr/lib",
    "/usr/libexec",
    "/opt",
    "/bin",
    "/sbin",
];
const WALK_MAX: usize = 200_000;

fn file(path: &str) -> String {
    format!("file {path}")
}

fn cmd<'a>(id: &'a str, program: &'a str, args: &[&str]) -> Cmd<'a> {
    Cmd {
        id,
        program,
        args: args.iter().map(|s| s.to_string()).collect(),
    }
}

fn exists(pr: &dyn Probe, path: &str) -> bool {
    pr.stat(path).is_ok()
}

pub fn collect(pr: &dyn Probe, c: &mut Collected, progress: &dyn Fn(&str)) {
    let admin = pr.is_admin();
    progress("system");
    c.timed("system", |c| system(pr, c));
    progress("updates");
    c.timed("updates", |c| updates(pr, c, admin));
    progress("firewall");
    c.timed("firewall", |c| firewall(pr, c, admin));
    progress("encryption");
    c.timed("encryption", |c| encryption(pr, c, admin));
    progress("remote");
    c.timed("remote", |c| ssh(pr, c, admin));
    c.timed("listeners", |c| listeners(pr, c, admin));
    progress("accounts");
    c.timed("accounts", |c| accounts(pr, c, admin));
    progress("permissions");
    c.timed("permissions", |c| permissions(pr, c, admin));
    progress("kernel");
    c.timed("kernel", |c| kernel(pr, c, admin));
    progress("software");
    c.timed("software", |c| software(pr, c, admin));
}

pub fn collect_for(pr: &dyn Probe, c: &mut Collected, check: &str) {
    let admin = pr.is_admin();
    match check.split('.').nth(1).unwrap_or("") {
        "os" => system(pr, c),
        "updates" => updates(pr, c, admin),
        "firewall" => firewall(pr, c, admin),
        "encryption" => encryption(pr, c, admin),
        "ssh" => ssh(pr, c, admin),
        "net" => listeners(pr, c, admin),
        "accounts" | "sudo" | "policy" => accounts(pr, c, admin),
        "perm" => permissions(pr, c, admin),
        "kernel" | "mac" | "boot" => kernel(pr, c, admin),
        "software" => software(pr, c, admin),
        _ => {}
    }
}

fn system(pr: &dyn Probe, c: &mut Collected) {
    let id = "linux.os.release";
    let mut src = OS_RELEASE;
    let r = pr.read(OS_RELEASE).or_else(|_| {
        src = "/usr/lib/os-release";
        pr.read(src)
    });
    c.push(match r {
        Ok(t) => {
            let m = p::os_release(&t);
            let name = m
                .get("PRETTY_NAME")
                .cloned()
                .or_else(|| {
                    m.get("NAME").map(|n| {
                        format!("{n} {}", m.get("VERSION_ID").cloned().unwrap_or_default())
                    })
                })
                .unwrap_or_else(|| "unknown".into());
            Observation::ok(
                id,
                json!({ "name": name, "id": m.get("ID"), "version_id": m.get("VERSION_ID") }),
                t,
                file(src),
            )
        }
        Err(e) => Observation::from_err(id, &e, file(OS_RELEASE), None),
    });
    let k = "/proc/sys/kernel/osrelease";
    c.push(match pr.read(k) {
        Ok(t) => Observation::ok("linux.os.kernel", t.trim(), t.trim(), file(k)),
        Err(e) => Observation::from_err("linux.os.kernel", &e, file(k), None),
    });
}

fn updates(pr: &dyn Probe, c: &mut Collected, admin: Option<bool>) {
    let apt = exists(pr, "/usr/bin/apt-get");
    let dnf = !apt && exists(pr, "/usr/bin/dnf");
    if apt {
        let k = cmd(
            "apt-sim",
            "apt-get",
            &["-s", "-o", "Debug::NoLocking=1", "upgrade"],
        );
        let src = format!("command {}", k.display());
        match pr.run(&k) {
            Ok(o) if o.code == Some(0) => {
                let ups = p::apt_simulate(&o.stdout);
                let lines: Vec<String> = o
                    .stdout
                    .lines()
                    .filter(|l| l.starts_with("Inst "))
                    .map(String::from)
                    .collect();
                let raw = if lines.is_empty() {
                    o.stdout
                        .lines()
                        .rev()
                        .take(3)
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    lines.join("\n")
                };
                let note = "Counted against the package lists last downloaded by apt; OpenAudit does not refresh them.";
                c.push(
                    Observation::ok("linux.updates.pending", ups.len(), raw.clone(), src.clone())
                        .with_note(note),
                );
                let sec: Vec<String> = ups
                    .iter()
                    .filter(|u| u.security)
                    .map(|u| format!("{} {} -> {}", u.name, u.from, u.to))
                    .collect();
                c.push(
                    Observation::ok(
                        "linux.updates.security_pending",
                        sec.len(),
                        sec.join("\n"),
                        src,
                    )
                    .with_note(note),
                );
            }
            Ok(o) => {
                for id in ["linux.updates.pending", "linux.updates.security_pending"] {
                    c.push(Observation::unknown(
                        id,
                        "command_failed",
                        format!("exit code {:?}: {}", o.code, o.stderr.trim()),
                        src.clone(),
                    ));
                }
            }
            Err(e) => {
                for id in ["linux.updates.pending", "linux.updates.security_pending"] {
                    c.push(Observation::from_err(id, &e, src.clone(), admin));
                }
            }
        }
        let lists = "/var/lib/apt/lists";
        match pr.list(lists) {
            Ok(names) => {
                let newest = names
                    .iter()
                    .filter(|n| n.ends_with("Release"))
                    .filter_map(|n| pr.stat(&format!("{lists}/{n}")).ok())
                    .filter_map(|m| m.mtime.map(|t| (t, m.path)))
                    .max();
                c.push(match newest {
                    Some((t, path)) => Observation::ok("linux.updates.cache_age", t, format!("{path} modified {}", crate::iso(t)), format!("file metadata {lists}/*Release")),
                    None => Observation::unknown("linux.updates.cache_age", "no_data", "No Release files in the apt list folder (package lists were never downloaded)", file(lists)),
                });
            }
            Err(e) => c.push(Observation::from_err(
                "linux.updates.cache_age",
                &e,
                file(lists),
                admin,
            )),
        }
    } else if dnf {
        let k = cmd("dnf-check", "dnf", &["-C", "-q", "check-update"]);
        let src = format!("command {}", k.display());
        match pr.run(&k) {
            Ok(o) if o.code == Some(0) || o.code == Some(100) => {
                let ups = p::dnf_check_update(&o.stdout);
                c.push(Observation::ok("linux.updates.pending", ups.len(), crate::excerpt(&o.stdout, 3000), src.clone()).with_note("Counted against the cached repository metadata; OpenAudit does not refresh it."));
                c.push(Observation::unknown(
                    "linux.updates.security_pending",
                    "not_supported",
                    "dnf check-update does not tell security updates apart",
                    src,
                ));
            }
            Ok(o) => {
                for id in ["linux.updates.pending", "linux.updates.security_pending"] {
                    c.push(Observation::unknown(
                        id,
                        "command_failed",
                        format!("exit code {:?}: {}", o.code, o.stderr.trim()),
                        src.clone(),
                    ));
                }
            }
            Err(e) => {
                for id in ["linux.updates.pending", "linux.updates.security_pending"] {
                    c.push(Observation::from_err(id, &e, src.clone(), admin));
                }
            }
        }
        c.push(Observation::unknown(
            "linux.updates.cache_age",
            "not_supported",
            "Only implemented for apt",
            "OpenAudit",
        ));
    } else {
        for id in [
            "linux.updates.pending",
            "linux.updates.security_pending",
            "linux.updates.cache_age",
        ] {
            c.push(Observation::unknown(
                id,
                "no_package_manager",
                "Neither apt-get nor dnf was found",
                "file /usr/bin/apt-get, /usr/bin/dnf",
            ));
        }
    }

    let hist = "/var/log/apt/history.log";
    let dpkg_log = "/var/log/dpkg.log";
    let dnf_log = "/var/log/dnf.rpm.log";
    let last = if apt {
        match pr.read(hist).ok().and_then(|t| p::apt_history_last(&t)) {
            Some((d, ms)) => Ok((ms, format!("End-Date: {d}"), hist)),
            None => match pr.read(dpkg_log) {
                Ok(t) => t
                    .lines()
                    .rev()
                    .find(|l| l.contains(" status installed "))
                    .and_then(|l| crate::parse_datetime_ms(&l[..l.len().min(19)]).map(|ms| (ms, l.to_string(), dpkg_log)))
                    .ok_or(ReadErr::Other("no installation recorded in the current apt and dpkg logs (logs may have been rotated)".into())),
                Err(e) => Err(e),
            },
        }
    } else if dnf {
        match pr.read(dnf_log) {
            Ok(t) => t
                .lines()
                .rev()
                .find(|l| {
                    l.contains("Upgrade") || l.contains("Installed") || l.contains("Upgraded")
                })
                .and_then(|l| {
                    crate::parse_datetime_ms(l.split_whitespace().next().unwrap_or(""))
                        .map(|ms| (ms, l.to_string(), dnf_log))
                })
                .ok_or(ReadErr::Other("no installation in the dnf log".into())),
            Err(e) => Err(e),
        }
    } else {
        Err(ReadErr::NotFound)
    };
    c.push(match last {
        Ok((ms, raw, src)) => Observation::ok("linux.updates.last_install", ms, raw, file(src))
            .with_note("Times in the log are local time without zone; read as UTC."),
        Err(ReadErr::Other(s)) => Observation::unknown(
            "linux.updates.last_install",
            "no_data",
            s,
            file(if dnf { dnf_log } else { hist }),
        ),
        Err(e) => Observation::from_err(
            "linux.updates.last_install",
            &e,
            file(if dnf { dnf_log } else { hist }),
            admin,
        ),
    });

    let rr = "/var/run/reboot-required";
    let rr_id = "linux.updates.reboot_required";
    if apt {
        c.push(match pr.read(rr) {
            Ok(t) => {
                let pkgs = pr.read("/var/run/reboot-required.pkgs").unwrap_or_default();
                Observation::ok(
                    rr_id,
                    true,
                    format!("{}\n{}", t.trim(), pkgs.trim()),
                    file(rr),
                )
            }
            Err(ReadErr::NotFound) => {
                Observation::ok(rr_id, false, "file does not exist", file(rr)).with_note(
                    "Debian and Ubuntu packages create this file when they need a restart.",
                )
            }
            Err(e) => Observation::from_err(rr_id, &e, file(rr), admin),
        });
    } else if exists(pr, "/usr/bin/needs-restarting") {
        let k = cmd("needs-restarting", "needs-restarting", &["-r"]);
        let src = format!("command {}", k.display());
        c.push(match pr.run(&k) {
            Ok(o) if o.code == Some(0) || o.code == Some(1) => {
                Observation::ok(rr_id, o.code == Some(1), o.stdout.trim(), src)
            }
            Ok(o) => Observation::unknown(
                rr_id,
                "command_failed",
                format!("exit code {:?}", o.code),
                src,
            ),
            Err(e) => Observation::from_err(rr_id, &e, src, admin),
        });
    } else {
        c.push(Observation::unknown(
            rr_id,
            "not_supported",
            "No reboot-required marker for this distribution",
            file(rr),
        ));
    }

    let au = "linux.updates.automatic";
    if apt {
        let dir = "/etc/apt/apt.conf.d";
        let mut setting: Option<(String, String)> = None;
        match pr.list(dir) {
            Ok(names) => {
                for n in names {
                    let path = format!("{dir}/{n}");
                    let Ok(t) = pr.read(&path) else { continue };
                    for (i, l) in t.lines().enumerate() {
                        let l = l.trim();
                        if l.starts_with("//") || l.starts_with('#') {
                            continue;
                        }
                        if let Some(rest) = l.strip_prefix("APT::Periodic::Unattended-Upgrade") {
                            let v = rest
                                .trim()
                                .trim_end_matches(';')
                                .trim()
                                .trim_matches('"')
                                .to_string();
                            setting = Some((v, format!("{path}:{}: {l}", i + 1)));
                        }
                    }
                }
                let installed = pr.stat("/usr/bin/unattended-upgrade").is_ok();
                c.push(match setting {
                    Some((v, raw)) => {
                        let on = v != "0" && !v.eq_ignore_ascii_case("false") && installed;
                        Observation::ok(
                            au,
                            on,
                            format!(
                                "{raw}\n/usr/bin/unattended-upgrade {}",
                                if installed {
                                    "exists"
                                } else {
                                    "does not exist"
                                }
                            ),
                            file(&format!("{dir}/*")),
                        )
                    }
                    None => Observation::ok(
                        au,
                        false,
                        "APT::Periodic::Unattended-Upgrade is not set",
                        file(&format!("{dir}/*")),
                    ),
                });
            }
            Err(e) => c.push(Observation::from_err(au, &e, file(dir), admin)),
        }
    } else if dnf {
        let conf = "/etc/dnf/automatic.conf";
        let k = cmd(
            "systemctl-dnf-automatic",
            "systemctl",
            &["is-enabled", "dnf-automatic-install.timer"],
        );
        let apply = pr.read(conf).ok().and_then(|t| {
            t.lines()
                .find(|l| l.trim_start().starts_with("apply_updates"))
                .map(|l| l.trim().to_string())
        });
        let timer = pr.run(&k).ok().map(|o| o.stdout.trim().to_string());
        let on = timer.as_deref() == Some("enabled")
            || apply
                .as_deref()
                .is_some_and(|l| l.ends_with("yes") || l.ends_with("True") || l.ends_with("true"))
                && pr
                    .run(&cmd(
                        "systemctl-dnf-automatic-timer",
                        "systemctl",
                        &["is-enabled", "dnf-automatic.timer"],
                    ))
                    .ok()
                    .is_some_and(|o| o.stdout.trim() == "enabled");
        c.push(Observation::ok(
            au,
            on,
            format!(
                "{}\ndnf-automatic-install.timer: {}",
                apply.unwrap_or_else(|| "apply_updates not set".into()),
                timer.unwrap_or_else(|| "unknown".into())
            ),
            format!("{} and {}", file(conf), k.display()),
        ));
    } else {
        c.push(Observation::unknown(
            au,
            "no_package_manager",
            "Neither apt-get nor dnf was found",
            "OpenAudit",
        ));
    }
}

fn firewall(pr: &dyn Probe, c: &mut Collected, admin: Option<bool>) {
    let mut sources: Vec<String> = Vec::new();
    let mut raw: Vec<String> = Vec::new();
    let mut active: Option<bool> = None;
    let mut policy: Option<String> = None;
    let mut denied = false;
    let mut any_tool = false;
    let set_active = |a: &mut Option<bool>, v: bool| *a = Some(a.unwrap_or(false) || v);

    let ufw = "/etc/ufw/ufw.conf";
    if let Ok(t) = pr.read(ufw) {
        any_tool = true;
        sources.push(file(ufw));
        if let Some((on, line)) = p::ufw_enabled(&t) {
            raw.push(format!("ufw: {line}"));
            set_active(&mut active, on);
            if on {
                let d = pr.read("/etc/default/ufw").ok().and_then(|t| {
                    t.lines()
                        .find(|l| l.starts_with("DEFAULT_INPUT_POLICY="))
                        .map(|l| p::unquote(&l[21..]).to_ascii_lowercase())
                });
                if let Some(d) = d {
                    raw.push(format!("ufw: DEFAULT_INPUT_POLICY={d}"));
                    policy = Some(d);
                }
            }
        }
    }
    let k = cmd(
        "systemctl-firewalld",
        "systemctl",
        &["is-active", "firewalld"],
    );
    if exists(pr, "/usr/sbin/firewalld") || exists(pr, "/usr/bin/firewall-cmd") {
        any_tool = true;
        if let Ok(o) = pr.run(&k) {
            sources.push(format!("command {}", k.display()));
            raw.push(format!("firewalld: {}", o.stdout.trim()));
            set_active(&mut active, o.stdout.trim() == "active");
        }
    }
    let nft = cmd("nft", "nft", &["list", "ruleset"]);
    match pr.run(&nft) {
        Ok(o) if o.code == Some(0) => {
            any_tool = true;
            sources.push(format!("command {}", nft.display()));
            let s = p::nft_ruleset(&o.stdout);
            raw.push(format!(
                "nft: {} tables, {} input chains, input policy {}, {} input rules",
                s.tables,
                s.input_chains,
                s.input_policy.as_deref().unwrap_or("none"),
                s.input_rules
            ));
            let on = s.input_chains > 0
                && (s.input_rules > 0 || s.input_policy.as_deref().is_some_and(|p| p != "accept"));
            set_active(&mut active, on);
            if let Some(pp) = s.input_policy {
                if policy.as_deref() != Some("drop") && policy.as_deref() != Some("reject") {
                    policy = Some(pp);
                }
            }
        }
        Ok(o) => {
            any_tool = true;
            let e = o.stderr.to_ascii_lowercase();
            raw.push(format!("nft: exit {:?}: {}", o.code, o.stderr.trim()));
            if e.contains("permission denied") || e.contains("operation not permitted") {
                denied = true;
            }
        }
        Err(ReadErr::NotFound) => {}
        Err(e) => raw.push(format!("nft: {}", e.text())),
    }
    if policy.is_none() {
        let ipt = cmd("iptables", "iptables", &["-S", "INPUT"]);
        match pr.run(&ipt) {
            Ok(o) if o.code == Some(0) => {
                any_tool = true;
                sources.push(format!("command {}", ipt.display()));
                let s = p::iptables_s(&o.stdout);
                raw.push(format!(
                    "iptables: INPUT policy {}, {} rules",
                    s.input_policy.as_deref().unwrap_or("?"),
                    s.input_rules
                ));
                set_active(
                    &mut active,
                    s.input_rules > 0 || s.input_policy.as_deref().is_some_and(|p| p != "accept"),
                );
                policy = s.input_policy;
            }
            Ok(o) => {
                any_tool = true;
                let e = o.stderr.to_ascii_lowercase();
                raw.push(format!("iptables: exit {:?}: {}", o.code, o.stderr.trim()));
                if e.contains("permission denied")
                    || e.contains("must be root")
                    || e.contains("operation not permitted")
                {
                    denied = true;
                }
            }
            Err(ReadErr::NotFound) => {}
            Err(e) => raw.push(format!("iptables: {}", e.text())),
        }
    }
    let src = if sources.is_empty() {
        "file /etc/ufw/ufw.conf, commands systemctl is-active firewalld, nft list ruleset, iptables -S INPUT".to_string()
    } else {
        sources.join("; ")
    };
    let raw = raw.join("\n");
    let fallback = |id: &str| -> Observation {
        if denied {
            let mut o = Observation::from_err(id, &ReadErr::Denied, src.clone(), admin);
            o.raw = raw.clone();
            o
        } else if !any_tool {
            Observation::unknown(
                id,
                "no_firewall_tool",
                "No firewall tool or configuration (ufw, firewalld, nftables, iptables) was found",
                src.clone(),
            )
        } else {
            let mut o = Observation::unknown(
                id,
                "no_data",
                "The firewall state could not be read",
                src.clone(),
            );
            o.raw = raw.clone();
            o
        }
    };
    c.push(match active {
        Some(true) => Observation::ok("linux.firewall.active", true, raw.clone(), src.clone()),
        Some(false) if !denied => {
            Observation::ok("linux.firewall.active", false, raw.clone(), src.clone())
        }
        _ => fallback("linux.firewall.active"),
    });
    c.push(match &policy {
        Some(pp) => Observation::ok(
            "linux.firewall.input_policy",
            pp.as_str(),
            raw.clone(),
            src.clone(),
        ),
        None if active == Some(false) && !denied => Observation::ok(
            "linux.firewall.input_policy",
            "accept",
            raw.clone(),
            src.clone(),
        )
        .with_note("No active firewall: incoming connections are not filtered."),
        None => fallback("linux.firewall.input_policy"),
    });
}

fn encryption(pr: &dyn Probe, c: &mut Collected, admin: Option<bool>) {
    let id = "linux.encryption.root";
    let k = cmd(
        "lsblk",
        "lsblk",
        &["-J", "-o", "NAME,TYPE,FSTYPE,MOUNTPOINT"],
    );
    let src = format!("command {}", k.display());
    c.push(match pr.run(&k) {
        Ok(o) if o.code == Some(0) => match p::lsblk_root(&o.stdout) {
            Ok(Some(r)) => Observation::ok(id, r.encrypted, r.chain.join(" > "), src),
            Ok(None) => {
                let root = pr.read("/proc/self/mounts").ok().and_then(|t| t.lines().find(|l| l.split_whitespace().nth(1) == Some("/")).map(String::from)).unwrap_or_default();
                let mut o = Observation::unknown(id, "no_root_device", "The root file system is not on a block device listed by lsblk (for example a container, overlay or network file system)", src);
                o.raw = root;
                o
            }
            Err(e) => Observation::unknown(id, "parse_error", e, src),
        },
        Ok(o) => Observation::unknown(id, "command_failed", format!("exit code {:?}: {}", o.code, o.stderr.trim()), src),
        Err(e) => Observation::from_err(id, &e, src, admin),
    });
}

fn ssh(pr: &dyn Probe, c: &mut Collected, admin: Option<bool>) {
    let ids = [
        "linux.ssh.permit_root_login",
        "linux.ssh.password_authentication",
        "linux.ssh.permit_empty_passwords",
        "linux.ssh.x11_forwarding",
        "linux.ssh.max_auth_tries",
    ];
    let text = match pr.read(SSHD) {
        Ok(t) => t,
        Err(ReadErr::NotFound) => {
            for id in ids {
                c.push(Observation::not_applicable(
                    id,
                    "no_ssh_server",
                    "No SSH server configuration found (the SSH server is probably not installed)",
                    file(SSHD),
                ));
            }
            return;
        }
        Err(e) => {
            for id in ids {
                c.push(Observation::from_err(id, &e, file(SSHD), admin));
            }
            return;
        }
    };
    let mut cfg = p::SshdConfig::default();
    let mut reader = |pat: &str| -> Vec<(String, String)> {
        let full = if pat.starts_with('/') {
            pat.to_string()
        } else {
            format!("/etc/ssh/{pat}")
        };
        let (dir, name) = full.rsplit_once('/').unwrap_or(("/etc/ssh", &full));
        if !name.contains('*') && !name.contains('?') {
            return pr
                .read(&full)
                .map(|t| vec![(full.clone(), t)])
                .unwrap_or_default();
        }
        pr.list(dir)
            .unwrap_or_default()
            .into_iter()
            .filter(|n| p::glob_match(name, n))
            .filter_map(|n| {
                let f = format!("{dir}/{n}");
                pr.read(&f).ok().map(|t| (f, t))
            })
            .collect()
    };
    p::sshd_config(SSHD, &text, &mut reader, &mut cfg, 0);
    let defaults = [
        ("permitrootlogin", "prohibit-password"),
        ("passwordauthentication", "yes"),
        ("permitemptypasswords", "no"),
        ("x11forwarding", "no"),
        ("maxauthtries", "6"),
    ];
    for (id, (key, def)) in ids.iter().zip(defaults) {
        let o = match cfg.first(key) {
            Some(d) => {
                let v: Value = if key == "maxauthtries" {
                    d.value
                        .parse::<u64>()
                        .map(Value::from)
                        .unwrap_or(Value::from(d.value.clone()))
                } else {
                    Value::from(d.value.to_ascii_lowercase())
                };
                Observation::ok(
                    id,
                    v,
                    format!("{}:{}: {} {}", d.file, d.line, key, d.value),
                    file(&d.file),
                )
            }
            None => {
                let v: Value = if key == "maxauthtries" {
                    Value::from(6)
                } else {
                    Value::from(def)
                };
                Observation::ok(
                    id,
                    v,
                    format!("{key} is not set in {SSHD} or its Include files"),
                    file(SSHD),
                )
                .with_note(format!(
                    "Not set: the OpenSSH default '{def}' applies (OpenSSH 7.0 or newer)."
                ))
            }
        };
        let o = if cfg.match_blocks > 0 {
            o.clone().with_note(format!("{} {} Match blocks can override this for some connections; they are not evaluated.", o.note.clone().unwrap_or_default(), cfg.match_blocks).trim().to_string())
        } else {
            o
        };
        c.push(o);
    }
}

pub fn listener_obs(pr: &dyn Probe) -> Observation {
    let id = "linux.net.listeners";
    let mut all = Vec::new();
    let mut read_any = false;
    let mut err = None;
    for f in ["/proc/net/tcp", "/proc/net/tcp6"] {
        match pr.read(f) {
            Ok(t) => {
                read_any = true;
                all.extend(p::proc_net_tcp(&t));
            }
            Err(e) => err = Some(e),
        }
    }
    if !read_any {
        return Observation::from_err(
            id,
            &err.unwrap_or(ReadErr::NotFound),
            "file /proc/net/tcp, /proc/net/tcp6",
            None,
        );
    }
    all.sort();
    all.dedup();
    let open: Vec<Value> = all
        .iter()
        .filter(|l| !l.loopback())
        .map(|l| json!({ "address": l.address, "port": l.port }))
        .collect();
    let raw = all.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n");
    Observation::ok(id, Value::Array(open), raw, "file /proc/net/tcp, /proc/net/tcp6").with_note("Sockets of this computer in LISTEN state; no other host is contacted. Inside a network namespace (container) only that namespace is visible.")
}

fn listeners(pr: &dyn Probe, c: &mut Collected, _admin: Option<bool>) {
    c.push(listener_obs(pr));
}

fn accounts(pr: &dyn Probe, c: &mut Collected, admin: Option<bool>) {
    match pr.read(PASSWD) {
        Ok(t) => {
            let (entries, bad) = p::passwd(&t);
            let note = (!bad.is_empty()).then(|| {
                format!(
                    "Lines not understood: {}",
                    bad.iter()
                        .map(|b| b.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            });
            let uid0: Vec<&p::PasswdEntry> = entries.iter().filter(|e| e.uid == 0).collect();
            let empty: Vec<&p::PasswdEntry> =
                entries.iter().filter(|e| e.password_field_empty).collect();
            let inter: Vec<&p::PasswdEntry> = entries
                .iter()
                .filter(|e| p::is_login_shell(&e.shell))
                .collect();
            let line = |e: &p::PasswdEntry| {
                format!(
                    "{PASSWD}:{}: {} uid={} shell={}",
                    e.line, e.name, e.uid, e.shell
                )
            };
            for (id, list) in [
                ("linux.accounts.uid0", &uid0),
                ("linux.accounts.empty_password_field", &empty),
                ("linux.accounts.interactive", &inter),
            ] {
                let v: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
                let mut o = Observation::ok(
                    id,
                    json!(v),
                    list.iter().map(|e| line(e)).collect::<Vec<_>>().join("\n"),
                    file(PASSWD),
                );
                if let Some(n) = &note {
                    o = o.with_note(n.clone());
                }
                c.push(o);
            }
        }
        Err(e) => {
            for id in [
                "linux.accounts.uid0",
                "linux.accounts.empty_password_field",
                "linux.accounts.interactive",
            ] {
                c.push(Observation::from_err(id, &e, file(PASSWD), admin));
            }
        }
    }
    match pr.read(SUDOERS) {
        Ok(t) => {
            let mut lines = p::sudoers_nopasswd(SUDOERS, &t);
            let mut files = vec![SUDOERS.to_string()];
            let mut denied = Vec::new();
            for dir in p::sudoers_includes(&t) {
                for n in pr.list(&dir).unwrap_or_default() {
                    if n.ends_with('~') || n.contains('.') {
                        continue;
                    }
                    let f = format!("{dir}/{n}");
                    match pr.read(&f) {
                        Ok(x) => {
                            lines.extend(p::sudoers_nopasswd(&f, &x));
                            files.push(f);
                        }
                        Err(_) => denied.push(f),
                    }
                }
            }
            let v: Vec<String> = lines
                .iter()
                .map(|l| {
                    l.split_once(": ")
                        .map(|x| x.1.to_string())
                        .unwrap_or_default()
                })
                .collect();
            let mut o = Observation::ok(
                "linux.sudo.nopasswd",
                json!(v),
                if lines.is_empty() {
                    format!("no NOPASSWD rules in {}", files.join(", "))
                } else {
                    lines.join("\n")
                },
                format!("file {}", files.join(", ")),
            );
            if !denied.is_empty() {
                o = o.with_note(format!("Not readable: {}", denied.join(", ")));
            }
            c.push(o);
        }
        Err(ReadErr::NotFound) => c.push(Observation::not_applicable(
            "linux.sudo.nopasswd",
            "no_sudo",
            "sudo is not configured on this system",
            file(SUDOERS),
        )),
        Err(e) => c.push(Observation::from_err(
            "linux.sudo.nopasswd",
            &e,
            file(SUDOERS),
            admin,
        )),
    }
    match pr.read(LOGIN_DEFS) {
        Ok(t) => {
            let kv = p::key_values(&t);
            for (id, key, num) in [
                ("linux.policy.pass_max_days", "PASS_MAX_DAYS", true),
                ("linux.policy.pass_min_days", "PASS_MIN_DAYS", true),
                ("linux.policy.pass_warn_age", "PASS_WARN_AGE", true),
                ("linux.policy.encrypt_method", "ENCRYPT_METHOD", false),
                ("linux.policy.umask", "UMASK", false),
            ] {
                c.push(match kv.get(key) {
                    Some((v, line)) => {
                        let val: Value = if num {
                            v.parse::<i64>()
                                .map(Value::from)
                                .unwrap_or(Value::from(v.clone()))
                        } else {
                            Value::from(v.to_ascii_uppercase())
                        };
                        Observation::ok(
                            id,
                            val,
                            format!("{LOGIN_DEFS}:{line}: {key} {v}"),
                            file(LOGIN_DEFS),
                        )
                    }
                    None => Observation::unknown(
                        id,
                        "not_set",
                        format!("{key} is not set in {LOGIN_DEFS}"),
                        file(LOGIN_DEFS),
                    ),
                });
            }
        }
        Err(e) => {
            for id in [
                "linux.policy.pass_max_days",
                "linux.policy.pass_min_days",
                "linux.policy.pass_warn_age",
                "linux.policy.encrypt_method",
                "linux.policy.umask",
            ] {
                c.push(Observation::from_err(id, &e, file(LOGIN_DEFS), admin));
            }
        }
    }
}

fn permissions(pr: &dyn Probe, c: &mut Collected, admin: Option<bool>) {
    for (id, path) in [
        ("linux.perm.passwd_mode", PASSWD),
        ("linux.perm.shadow_mode", "/etc/shadow"),
        ("linux.perm.sudoers_mode", SUDOERS),
        ("linux.perm.sshd_config_mode", SSHD),
        ("linux.perm.crontab_mode", "/etc/crontab"),
    ] {
        c.push(match pr.stat(path) {
            Ok(m) => Observation::ok(
                id,
                m.mode_str(),
                format!(
                    "{path} mode {} owner uid {} gid {}",
                    m.mode_str(),
                    m.uid,
                    m.gid
                ),
                format!("file metadata {path}"),
            ),
            Err(ReadErr::NotFound) => Observation::not_applicable(
                id,
                "not_found",
                "The file does not exist on this system",
                format!("file metadata {path}"),
            ),
            Err(e) => Observation::from_err(id, &e, format!("file metadata {path}"), admin),
        });
    }
    let mut ww = Vec::new();
    let mut visited = 0;
    let mut truncated = false;
    let mut denied = 0;
    for root in WRITABLE_ROOTS {
        if pr.stat(root).map(|m| m.kind != 'd').unwrap_or(true) {
            continue;
        }
        let w = pr.walk(root, WALK_MAX, 8);
        visited += w.visited;
        truncated |= w.truncated;
        denied += w.denied;
        for m in w.entries {
            let world = m.mode & 0o002 != 0;
            let sticky = m.mode & 0o1000 != 0;
            if (m.kind == 'f' && world) || (m.kind == 'd' && world && !sticky) {
                ww.push(m);
            }
        }
    }
    let src = format!("file metadata under {}", WRITABLE_ROOTS.join(", "));
    let v: Vec<String> = ww.iter().map(|m| m.path.clone()).collect();
    let mut o = Observation::ok(
        "linux.perm.world_writable",
        json!(v),
        ww.iter()
            .map(|m| format!("{} {} {}", m.mode_str(), m.kind, m.path))
            .collect::<Vec<_>>()
            .join("\n"),
        src,
    );
    o = o.with_note(format!(
        "{visited} entries examined (symbolic links not followed){}{}",
        if truncated {
            "; stopped at the entry limit"
        } else {
            ""
        },
        if denied > 0 {
            format!("; {denied} folders not readable")
        } else {
            String::new()
        }
    ));
    c.push(o);

    let mut suid = Vec::new();
    let mut visited = 0;
    let mut truncated = false;
    for root in SUID_ROOTS {
        if pr.stat(root).map(|m| m.kind != 'd').unwrap_or(true) {
            continue;
        }
        let w = pr.walk(root, WALK_MAX, 6);
        visited += w.visited;
        truncated |= w.truncated;
        suid.extend(
            w.entries
                .into_iter()
                .filter(|m| m.kind == 'f' && m.mode & 0o4000 != 0),
        );
    }
    suid.sort_by(|a, b| a.path.cmp(&b.path));
    let v: Vec<String> = suid.iter().map(|m| m.path.clone()).collect();
    c.push(
        Observation::ok(
            "linux.perm.suid",
            json!(v),
            suid.iter()
                .map(|m| format!("{} uid {} {}", m.mode_str(), m.uid, m.path))
                .collect::<Vec<_>>()
                .join("\n"),
            format!("file metadata under {}", SUID_ROOTS.join(", ")),
        )
        .with_note(format!(
            "{visited} entries examined{}",
            if truncated {
                "; stopped at the entry limit"
            } else {
                ""
            }
        )),
    );
}

fn kernel(pr: &dyn Probe, c: &mut Collected, admin: Option<bool>) {
    for (id, path) in [
        ("linux.kernel.aslr", "/proc/sys/kernel/randomize_va_space"),
        (
            "linux.kernel.kptr_restrict",
            "/proc/sys/kernel/kptr_restrict",
        ),
        (
            "linux.kernel.dmesg_restrict",
            "/proc/sys/kernel/dmesg_restrict",
        ),
        (
            "linux.kernel.protected_symlinks",
            "/proc/sys/fs/protected_symlinks",
        ),
        (
            "linux.kernel.protected_hardlinks",
            "/proc/sys/fs/protected_hardlinks",
        ),
        ("linux.kernel.ip_forward", "/proc/sys/net/ipv4/ip_forward"),
        (
            "linux.kernel.accept_redirects",
            "/proc/sys/net/ipv4/conf/all/accept_redirects",
        ),
        (
            "linux.kernel.syncookies",
            "/proc/sys/net/ipv4/tcp_syncookies",
        ),
    ] {
        c.push(match pr.read(path) {
            Ok(t) => match t.trim().parse::<i64>() {
                Ok(n) => Observation::ok(id, n, t.trim(), file(path)),
                Err(_) => Observation::unknown(
                    id,
                    "parse_error",
                    format!("not a number: {}", t.trim()),
                    file(path),
                ),
            },
            Err(e) => Observation::from_err(id, &e, file(path), admin),
        });
    }
    let aa = "/sys/module/apparmor/parameters/enabled";
    let se = "/sys/fs/selinux/enforce";
    let mac = match (pr.read(aa), pr.read(se)) {
        (_, Ok(s)) => Observation::ok(
            "linux.mac.enabled",
            if s.trim() == "1" {
                "selinux-enforcing"
            } else {
                "selinux-permissive"
            },
            format!("{se}: {}", s.trim()),
            file(se),
        ),
        (Ok(a), _) => Observation::ok(
            "linux.mac.enabled",
            if a.trim() == "Y" { "apparmor" } else { "none" },
            format!("{aa}: {}", a.trim()),
            file(aa),
        ),
        (Err(ReadErr::NotFound), Err(ReadErr::NotFound)) => Observation::ok(
            "linux.mac.enabled",
            "none",
            "neither AppArmor nor SELinux is present in /sys",
            format!("{}, {}", file(aa), file(se)),
        ),
        (Err(e), _) => Observation::from_err("linux.mac.enabled", &e, file(aa), admin),
    };
    c.push(mac);
    let efi = "/sys/firmware/efi";
    let vars = "/sys/firmware/efi/efivars";
    let id = "linux.boot.secure_boot";
    c.push(match pr.list(vars) {
        Ok(names) => match names.iter().find(|n| n.starts_with("SecureBoot-")) {
            Some(n) => {
                let f = format!("{vars}/{n}");
                match pr.read_bytes(&f) {
                    Ok(b) => match p::efi_secure_boot(&b) {
                        Some(on) => Observation::ok(id, on, format!("{f}: {:02x?}", b), file(&f)),
                        None => Observation::unknown(
                            id,
                            "parse_error",
                            format!("unexpected length {}", b.len()),
                            file(&f),
                        ),
                    },
                    Err(e) => Observation::from_err(id, &e, file(&f), admin),
                }
            }
            None => Observation::unknown(
                id,
                "no_data",
                "The firmware does not report a SecureBoot variable",
                file(vars),
            ),
        },
        Err(ReadErr::NotFound) if pr.stat(efi).is_err() => Observation::unknown(
            id,
            "no_efi",
            "No UEFI firmware interface in /sys (legacy BIOS boot, or hidden inside a container)",
            file(efi),
        ),
        Err(e) => Observation::from_err(id, &e, file(vars), admin),
    });
}

fn software(pr: &dyn Probe, c: &mut Collected, admin: Option<bool>) {
    let id = "linux.software.packages";
    let status = "/var/lib/dpkg/status";
    match pr.read(status) {
        Ok(t) => {
            let pk = p::dpkg_status(&t);
            c.push(Observation::ok(
                id,
                pk.len(),
                format!("{} installed packages in {status}", pk.len()),
                file(status),
            ));
            c.software.extend(pk.into_iter().map(|p| SoftwareItem {
                name: p.name,
                version: p.version,
                publisher: String::new(),
                arch: p.arch,
                source: "dpkg".into(),
                installed: None,
            }));
            return;
        }
        Err(ReadErr::NotFound) => {}
        Err(e) => {
            c.push(Observation::from_err(id, &e, file(status), admin));
            return;
        }
    }
    let k = cmd(
        "rpm-qa",
        "rpm",
        &[
            "-qa",
            "--qf",
            "%{NAME}\\t%{VERSION}-%{RELEASE}\\t%{ARCH}\\n",
        ],
    );
    let src = format!("command {}", k.display());
    match pr.run(&k) {
        Ok(o) if o.code == Some(0) => {
            let pk = p::rpm_qa(&o.stdout);
            c.push(Observation::ok(
                id,
                pk.len(),
                format!("{} installed packages", pk.len()),
                src,
            ));
            c.software.extend(pk.into_iter().map(|p| SoftwareItem {
                name: p.name,
                version: p.version,
                publisher: String::new(),
                arch: p.arch,
                source: "rpm".into(),
                installed: None,
            }));
        }
        Ok(o) => c.push(Observation::unknown(
            id,
            "command_failed",
            format!("exit code {:?}: {}", o.code, o.stderr.trim()),
            src,
        )),
        Err(ReadErr::NotFound) => c.push(Observation::unknown(
            id,
            "no_package_manager",
            "Neither a dpkg database nor rpm was found",
            format!("{}, {src}", file(status)),
        )),
        Err(e) => c.push(Observation::from_err(id, &e, src, admin)),
    }
}
