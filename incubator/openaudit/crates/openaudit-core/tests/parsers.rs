mod common;
use common::{read, read_raw};
use openaudit_core::parse::{linux as l, windows as w};

#[test]
fn os_release_and_login_defs() {
    let m = l::os_release(&read("hosts/linux-weak/files/etc/os-release"));
    assert_eq!(m["PRETTY_NAME"], "Debian GNU/Linux 12 (bookworm)");
    assert_eq!(m["ID"], "debian");
    let kv = l::key_values(&read("hosts/linux-weak/files/etc/login.defs"));
    assert_eq!(kv["PASS_MAX_DAYS"], ("99999".to_string(), 2));
    assert_eq!(kv["UMASK"].0, "002");
}

#[test]
fn sshd_first_value_wins_includes_and_match_blocks() {
    let main = read("hosts/linux-weak/files/etc/ssh/sshd_config");
    let inc = read("hosts/linux-weak/files/etc/ssh/sshd_config.d/10-fixture.conf");
    let mut cfg = l::SshdConfig::default();
    let mut asked = Vec::new();
    let mut reader = |p: &str| {
        asked.push(p.to_string());
        vec![(
            "/etc/ssh/sshd_config.d/10-fixture.conf".to_string(),
            inc.clone(),
        )]
    };
    l::sshd_config("/etc/ssh/sshd_config", &main, &mut reader, &mut cfg, 0);
    assert_eq!(asked, vec!["/etc/ssh/sshd_config.d/*.conf"]);
    let d = cfg.first("PasswordAuthentication").unwrap();
    assert_eq!(
        (d.value.as_str(), d.file.as_str(), d.line),
        ("yes", "/etc/ssh/sshd_config.d/10-fixture.conf", 1)
    );
    assert_eq!(cfg.first("permitrootlogin").unwrap().value, "yes");
    assert_eq!(cfg.match_blocks, 1);
    assert!(cfg.first("PermitEmptyPasswords").is_none());
    let mut c2 = l::SshdConfig::default();
    l::sshd_config(
        "x",
        "PermitRootLogin=\"no\"\n#PermitRootLogin yes\n",
        &mut |_| vec![],
        &mut c2,
        0,
    );
    assert_eq!(c2.first("permitrootlogin").unwrap().value, "no");
}

#[test]
fn passwd_never_needs_shadow() {
    let (e, bad) = l::passwd(&read("hosts/linux-weak/files/etc/passwd"));
    assert_eq!(bad, vec![6]);
    let uid0: Vec<_> = e
        .iter()
        .filter(|x| x.uid == 0)
        .map(|x| x.name.as_str())
        .collect();
    assert_eq!(uid0, ["root", "toor"]);
    let empty: Vec<_> = e
        .iter()
        .filter(|x| x.password_field_empty)
        .map(|x| x.name.as_str())
        .collect();
    assert_eq!(empty, ["svc-legacy"]);
    assert!(!l::is_login_shell("/usr/sbin/nologin") && l::is_login_shell("/bin/bash"));
}

#[test]
fn package_databases() {
    let p = l::dpkg_status(&read("hosts/linux-weak/files/var/lib/dpkg/status"));
    let names: Vec<_> = p
        .iter()
        .map(|x| format!("{} {}", x.name, x.version))
        .collect();
    assert_eq!(
        names,
        [
            "fixture-bash 5.2.15-2+b7",
            "fixture-openssh-server 1:9.2p1-2+deb12u3",
            "fixture-tzdata 2024a-0+deb12u1"
        ]
    );
    let r = l::rpm_qa(&read("parsers/rpm-qa.txt"));
    assert_eq!(r.len(), 2);
    assert_eq!(r[1].version, "2.39-15.fc40");
}

#[test]
fn apt_simulation_counts_security_updates() {
    let u = l::apt_simulate(&read("hosts/linux-weak/commands/apt-sim.out"));
    assert_eq!(u.len(), 3);
    assert_eq!(u.iter().filter(|x| x.security).count(), 2);
    assert_eq!(
        (u[0].from.as_str(), u[0].to.as_str()),
        ("3.0.11-1~deb12u1", "3.0.15-1~deb12u1")
    );
    let d = l::dnf_check_update(&read("parsers/dnf-check-update.txt"));
    assert_eq!(
        d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
        ["fixture-kernel", "fixture-openssl-libs", "fixture-old"]
    );
    let (s, ms) =
        l::apt_history_last(&read("hosts/linux-weak/files/var/log/apt/history.log")).unwrap();
    assert_eq!(s, "2026-10-02  09:01:10");
    assert_eq!(openaudit_core::iso(ms), "2026-10-02T09:01:10Z");
}

#[test]
fn firewall_outputs() {
    let n = l::nft_ruleset(&read("parsers/nft-ruleset.txt"));
    assert_eq!(
        (
            n.tables,
            n.input_chains,
            n.input_policy.as_deref(),
            n.input_rules
        ),
        (2, 1, Some("drop"), 3)
    );
    let i = l::iptables_s(&read("parsers/iptables-s.txt"));
    assert_eq!(
        (i.input_policy.as_deref(), i.input_rules),
        (Some("drop"), 2)
    );
    assert_eq!(
        l::ufw_enabled("ENABLED=yes\n"),
        Some((true, "ENABLED=yes".into()))
    );
    assert_eq!(
        l::ufw_enabled(&read("hosts/linux-weak/files/etc/ufw/ufw.conf")).map(|x| x.0),
        Some(false)
    );
}

#[test]
fn lsblk_root_device() {
    let r = l::lsblk_root(&read("parsers/lsblk-luks.json"))
        .unwrap()
        .unwrap();
    assert!(r.encrypted);
    assert_eq!(r.chain.len(), 4);
    let r = l::lsblk_root(&read("hosts/linux-weak/commands/lsblk.out"))
        .unwrap()
        .unwrap();
    assert!(!r.encrypted);
    assert_eq!(
        l::lsblk_root(&read("parsers/lsblk-container.json")).unwrap(),
        None
    );
    assert!(l::lsblk_root("nope").is_err());
}

#[test]
fn listeners_and_sudoers() {
    let v = l::proc_net_tcp(&read("hosts/linux-weak/files/proc/net/tcp"));
    assert_eq!(
        v.iter().map(|x| x.text()).collect::<Vec<_>>(),
        ["0.0.0.0:22", "127.0.0.1:631"]
    );
    let s = l::sudoers_nopasswd("/etc/sudoers", &read("parsers/sudoers.txt"));
    assert_eq!(s.len(), 1);
    assert!(
        s[0].starts_with("/etc/sudoers:5: %admin ALL=(ALL)")
            && s[0].contains("NOPASSWD: /usr/bin/systemctl"),
        "{s:?}"
    );
    assert_eq!(
        l::sudoers_includes(&read("parsers/sudoers.txt")),
        ["/etc/sudoers.d"]
    );
    assert_eq!(l::efi_secure_boot(&[6, 0, 0, 0, 1]), Some(true));
    assert_eq!(l::efi_secure_boot(&[6, 0, 0]), None);
}

#[test]
fn reg_query_output() {
    let k = w::reg_query(&read_raw("parsers/reg-uninstall.txt"));
    assert_eq!(k.len(), 2);
    assert_eq!(
        k[0].get("DisplayName").unwrap().data,
        "Fixture App With  Two Spaces"
    );
    assert_eq!(k[0].get("estimatedsize").unwrap().dword(), Some(500));
    assert_eq!(k[0].get("").unwrap().kind, "REG_SZ");
    assert!(k[1].values.is_empty());
}

#[test]
fn net_accounts_english_and_by_position() {
    let en = w::net_accounts(&read_raw("parsers/net-accounts-en.txt"));
    assert_eq!(
        (
            en.min_password_length,
            en.max_password_age_days,
            en.lockout_threshold,
            en.matched_by.as_str()
        ),
        (Some(0), Some(Some(42)), Some(0), "label")
    );
    let de = w::net_accounts(&read_raw("parsers/net-accounts-de.txt"));
    assert_eq!(
        (
            de.min_password_length,
            de.max_password_age_days,
            de.lockout_threshold,
            de.matched_by.as_str()
        ),
        (Some(14), Some(None), Some(5), "position")
    );
    assert_eq!(w::net_accounts("garbage"), w::NetAccounts::default());
}

#[test]
fn netsh_profiles() {
    let p = w::netsh_firewall(&read_raw("parsers/netsh-allprofiles.txt"));
    assert_eq!(p.len(), 3);
    assert_eq!(
        (p[0].name.as_str(), p[0].enabled, p[0].inbound.as_deref()),
        ("domain", Some(true), Some("Block"))
    );
    assert_eq!(
        (p[2].name.as_str(), p[2].enabled, p[2].inbound.as_deref()),
        ("public", Some(false), Some("Allow"))
    );
}
