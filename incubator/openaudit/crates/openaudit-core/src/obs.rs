use crate::probe::ReadErr;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObsState {
    Ok,
    Unknown,
    NeedsAdmin,
    NotApplicable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub id: String,
    pub state: ObsState,
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub raw: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Observation {
    pub fn ok(
        id: &str,
        value: impl Into<Value>,
        raw: impl Into<String>,
        source: impl Into<String>,
    ) -> Observation {
        Observation {
            id: id.into(),
            state: ObsState::Ok,
            value: value.into(),
            raw: crate::excerpt(&raw.into(), 4000),
            source: source.into(),
            reason: None,
            reason_code: None,
            note: None,
        }
    }
    pub fn unknown(
        id: &str,
        code: &str,
        reason: impl Into<String>,
        source: impl Into<String>,
    ) -> Observation {
        Observation {
            id: id.into(),
            state: ObsState::Unknown,
            value: Value::Null,
            raw: String::new(),
            source: source.into(),
            reason: Some(reason.into()),
            reason_code: Some(code.into()),
            note: None,
        }
    }
    pub fn needs_admin(
        id: &str,
        reason: impl Into<String>,
        source: impl Into<String>,
    ) -> Observation {
        Observation {
            state: ObsState::NeedsAdmin,
            ..Observation::unknown(id, "needs_admin", reason, source)
        }
    }
    pub fn not_applicable(
        id: &str,
        code: &str,
        reason: impl Into<String>,
        source: impl Into<String>,
    ) -> Observation {
        Observation {
            state: ObsState::NotApplicable,
            ..Observation::unknown(id, code, reason, source)
        }
    }
    pub fn from_err(
        id: &str,
        e: &ReadErr,
        source: impl Into<String>,
        admin: Option<bool>,
    ) -> Observation {
        let source = source.into();
        match e {
            ReadErr::Denied if admin == Some(true) => Observation::unknown(
                id,
                "denied_as_admin",
                "Access was denied although OpenAudit runs with administrator rights (for example a container or a security policy)",
                source,
            ),
            ReadErr::Denied => Observation::needs_admin(
                id,
                "Access denied: this check needs administrator rights. OpenAudit does not elevate itself.",
                source,
            ),
            ReadErr::NotFound => Observation::unknown(id, "not_found", "The file or program does not exist on this system", source),
            ReadErr::Timeout => Observation::unknown(id, "timeout", "The command did not finish in time", source),
            ReadErr::TooLarge(n) => Observation::unknown(id, "too_large", format!("The file is too large to read ({n} bytes)"), source),
            ReadErr::Other(s) => Observation::unknown(id, "read_error", s.clone(), source),
        }
    }
    pub fn with_note(mut self, note: impl Into<String>) -> Observation {
        self.note = Some(note.into());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    System,
    Updates,
    Firewall,
    Malware,
    Encryption,
    Accounts,
    Policy,
    Remote,
    Permissions,
    Kernel,
    Boot,
    Software,
    Dependencies,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::System => "system",
            Category::Updates => "updates",
            Category::Firewall => "firewall",
            Category::Malware => "malware",
            Category::Encryption => "encryption",
            Category::Accounts => "accounts",
            Category::Policy => "policy",
            Category::Remote => "remote",
            Category::Permissions => "permissions",
            Category::Kernel => "kernel",
            Category::Boot => "boot",
            Category::Software => "software",
            Category::Dependencies => "dependencies",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogEntry {
    pub id: &'static str,
    pub os: &'static str,
    pub category: Category,
    pub kind: &'static str,
    pub en: &'static str,
    pub de: &'static str,
}

macro_rules! cat {
    ($id:expr, $os:expr, $c:ident, $k:expr, $en:expr, $de:expr) => {
        CatalogEntry {
            id: $id,
            os: $os,
            category: Category::$c,
            kind: $k,
            en: $en,
            de: $de,
        }
    };
}

pub const CATALOG: &[CatalogEntry] = &[
    cat!(
        "linux.os.release",
        "linux",
        System,
        "text",
        "Operating system release (/etc/os-release)",
        "Betriebssystem-Version (/etc/os-release)"
    ),
    cat!(
        "linux.os.kernel",
        "linux",
        System,
        "text",
        "Running kernel version",
        "Laufende Kernel-Version"
    ),
    cat!(
        "linux.updates.pending",
        "linux",
        Updates,
        "number",
        "Pending package updates (from the local package cache)",
        "Ausstehende Paket-Updates (aus dem lokalen Paket-Cache)"
    ),
    cat!(
        "linux.updates.security_pending",
        "linux",
        Updates,
        "number",
        "Pending security updates (from the local package cache)",
        "Ausstehende Sicherheits-Updates (aus dem lokalen Paket-Cache)"
    ),
    cat!(
        "linux.updates.cache_age",
        "linux",
        Updates,
        "timestamp",
        "Last refresh of the package lists",
        "Letzte Aktualisierung der Paketlisten"
    ),
    cat!(
        "linux.updates.last_install",
        "linux",
        Updates,
        "timestamp",
        "Last package installation or upgrade",
        "Letzte Paketinstallation oder -aktualisierung"
    ),
    cat!(
        "linux.updates.reboot_required",
        "linux",
        Updates,
        "bool",
        "Restart required after updates",
        "Neustart nach Updates erforderlich"
    ),
    cat!(
        "linux.updates.automatic",
        "linux",
        Updates,
        "bool",
        "Automatic security updates configured",
        "Automatische Sicherheits-Updates eingerichtet"
    ),
    cat!(
        "linux.firewall.active",
        "linux",
        Firewall,
        "bool",
        "Host firewall active",
        "Host-Firewall aktiv"
    ),
    cat!(
        "linux.firewall.input_policy",
        "linux",
        Firewall,
        "text",
        "Default policy for incoming connections",
        "Standardregel für eingehende Verbindungen"
    ),
    cat!(
        "linux.encryption.root",
        "linux",
        Encryption,
        "bool",
        "Root file system on an encrypted (LUKS/dm-crypt) device",
        "Root-Dateisystem auf verschlüsseltem Gerät (LUKS/dm-crypt)"
    ),
    cat!(
        "linux.ssh.permit_root_login",
        "linux",
        Remote,
        "text",
        "SSH server: PermitRootLogin",
        "SSH-Server: PermitRootLogin"
    ),
    cat!(
        "linux.ssh.password_authentication",
        "linux",
        Remote,
        "text",
        "SSH server: PasswordAuthentication",
        "SSH-Server: PasswordAuthentication"
    ),
    cat!(
        "linux.ssh.permit_empty_passwords",
        "linux",
        Remote,
        "text",
        "SSH server: PermitEmptyPasswords",
        "SSH-Server: PermitEmptyPasswords"
    ),
    cat!(
        "linux.ssh.x11_forwarding",
        "linux",
        Remote,
        "text",
        "SSH server: X11Forwarding",
        "SSH-Server: X11Forwarding"
    ),
    cat!(
        "linux.ssh.max_auth_tries",
        "linux",
        Remote,
        "number",
        "SSH server: MaxAuthTries",
        "SSH-Server: MaxAuthTries"
    ),
    cat!(
        "linux.net.listeners",
        "linux",
        Remote,
        "list",
        "TCP ports listening on non-loopback addresses (this computer only)",
        "TCP-Ports, die auf Nicht-Loopback-Adressen lauschen (nur dieser Computer)"
    ),
    cat!(
        "linux.sudo.nopasswd",
        "linux",
        Accounts,
        "list",
        "sudo rules without password (NOPASSWD)",
        "sudo-Regeln ohne Passwort (NOPASSWD)"
    ),
    cat!(
        "linux.accounts.uid0",
        "linux",
        Accounts,
        "list",
        "Accounts with user ID 0",
        "Konten mit Benutzer-ID 0"
    ),
    cat!(
        "linux.accounts.empty_password_field",
        "linux",
        Accounts,
        "list",
        "Accounts with an empty password field in /etc/passwd",
        "Konten mit leerem Passwortfeld in /etc/passwd"
    ),
    cat!(
        "linux.accounts.interactive",
        "linux",
        Accounts,
        "list",
        "Accounts with an interactive login shell",
        "Konten mit interaktiver Login-Shell"
    ),
    cat!(
        "linux.policy.pass_max_days",
        "linux",
        Policy,
        "number",
        "Maximum password age (PASS_MAX_DAYS)",
        "Maximales Passwortalter (PASS_MAX_DAYS)"
    ),
    cat!(
        "linux.policy.pass_min_days",
        "linux",
        Policy,
        "number",
        "Minimum password age (PASS_MIN_DAYS)",
        "Minimales Passwortalter (PASS_MIN_DAYS)"
    ),
    cat!(
        "linux.policy.pass_warn_age",
        "linux",
        Policy,
        "number",
        "Password expiry warning (PASS_WARN_AGE)",
        "Warnung vor Passwortablauf (PASS_WARN_AGE)"
    ),
    cat!(
        "linux.policy.encrypt_method",
        "linux",
        Policy,
        "text",
        "Password hashing method for new passwords (ENCRYPT_METHOD)",
        "Hash-Verfahren für neue Passwörter (ENCRYPT_METHOD)"
    ),
    cat!(
        "linux.policy.umask",
        "linux",
        Policy,
        "text",
        "Default umask for new accounts (UMASK)",
        "Standard-umask für neue Konten (UMASK)"
    ),
    cat!(
        "linux.perm.world_writable",
        "linux",
        Permissions,
        "list",
        "World-writable files and folders in system folders",
        "Für alle beschreibbare Dateien und Ordner in Systemordnern"
    ),
    cat!(
        "linux.perm.suid",
        "linux",
        Permissions,
        "list",
        "Programs with the SUID bit in system folders",
        "Programme mit SUID-Bit in Systemordnern"
    ),
    cat!(
        "linux.perm.passwd_mode",
        "linux",
        Permissions,
        "mode",
        "Permissions of /etc/passwd",
        "Berechtigungen von /etc/passwd"
    ),
    cat!(
        "linux.perm.shadow_mode",
        "linux",
        Permissions,
        "mode",
        "Permissions of /etc/shadow (metadata only, content is never read)",
        "Berechtigungen von /etc/shadow (nur Metadaten, der Inhalt wird nie gelesen)"
    ),
    cat!(
        "linux.perm.sudoers_mode",
        "linux",
        Permissions,
        "mode",
        "Permissions of /etc/sudoers",
        "Berechtigungen von /etc/sudoers"
    ),
    cat!(
        "linux.perm.sshd_config_mode",
        "linux",
        Permissions,
        "mode",
        "Permissions of /etc/ssh/sshd_config",
        "Berechtigungen von /etc/ssh/sshd_config"
    ),
    cat!(
        "linux.perm.crontab_mode",
        "linux",
        Permissions,
        "mode",
        "Permissions of /etc/crontab",
        "Berechtigungen von /etc/crontab"
    ),
    cat!(
        "linux.kernel.aslr",
        "linux",
        Kernel,
        "number",
        "Address space layout randomisation (kernel.randomize_va_space)",
        "Adressraum-Randomisierung (kernel.randomize_va_space)"
    ),
    cat!(
        "linux.kernel.kptr_restrict",
        "linux",
        Kernel,
        "number",
        "Kernel pointer hiding (kernel.kptr_restrict)",
        "Verbergen von Kernel-Zeigern (kernel.kptr_restrict)"
    ),
    cat!(
        "linux.kernel.dmesg_restrict",
        "linux",
        Kernel,
        "number",
        "Kernel log access restricted (kernel.dmesg_restrict)",
        "Zugriff auf Kernel-Log eingeschränkt (kernel.dmesg_restrict)"
    ),
    cat!(
        "linux.kernel.protected_symlinks",
        "linux",
        Kernel,
        "number",
        "Symlink protection (fs.protected_symlinks)",
        "Symlink-Schutz (fs.protected_symlinks)"
    ),
    cat!(
        "linux.kernel.protected_hardlinks",
        "linux",
        Kernel,
        "number",
        "Hardlink protection (fs.protected_hardlinks)",
        "Hardlink-Schutz (fs.protected_hardlinks)"
    ),
    cat!(
        "linux.kernel.ip_forward",
        "linux",
        Kernel,
        "number",
        "IPv4 forwarding (net.ipv4.ip_forward)",
        "IPv4-Weiterleitung (net.ipv4.ip_forward)"
    ),
    cat!(
        "linux.kernel.accept_redirects",
        "linux",
        Kernel,
        "number",
        "ICMP redirects accepted (net.ipv4.conf.all.accept_redirects)",
        "ICMP-Redirects akzeptiert (net.ipv4.conf.all.accept_redirects)"
    ),
    cat!(
        "linux.kernel.syncookies",
        "linux",
        Kernel,
        "number",
        "TCP SYN cookies (net.ipv4.tcp_syncookies)",
        "TCP-SYN-Cookies (net.ipv4.tcp_syncookies)"
    ),
    cat!(
        "linux.mac.enabled",
        "linux",
        Kernel,
        "text",
        "Mandatory access control (AppArmor or SELinux)",
        "Mandatory Access Control (AppArmor oder SELinux)"
    ),
    cat!(
        "linux.boot.secure_boot",
        "linux",
        Boot,
        "bool",
        "UEFI Secure Boot",
        "UEFI Secure Boot"
    ),
    cat!(
        "linux.software.packages",
        "linux",
        Software,
        "inventory",
        "Installed packages (dpkg or rpm database)",
        "Installierte Pakete (dpkg- oder rpm-Datenbank)"
    ),
    cat!(
        "windows.os.version",
        "windows",
        System,
        "text",
        "Windows edition, version and build",
        "Windows-Edition, Version und Build"
    ),
    cat!(
        "windows.updates.last_install",
        "windows",
        Updates,
        "timestamp",
        "Last installed Windows update (hotfix list)",
        "Zuletzt installiertes Windows-Update (Hotfix-Liste)"
    ),
    cat!(
        "windows.updates.reboot_pending",
        "windows",
        Updates,
        "bool",
        "Restart pending after updates",
        "Neustart nach Updates ausstehend"
    ),
    cat!(
        "windows.firewall.domain.enabled",
        "windows",
        Firewall,
        "bool",
        "Windows Firewall: domain profile enabled",
        "Windows-Firewall: Domänenprofil aktiviert"
    ),
    cat!(
        "windows.firewall.private.enabled",
        "windows",
        Firewall,
        "bool",
        "Windows Firewall: private profile enabled",
        "Windows-Firewall: privates Profil aktiviert"
    ),
    cat!(
        "windows.firewall.public.enabled",
        "windows",
        Firewall,
        "bool",
        "Windows Firewall: public profile enabled",
        "Windows-Firewall: öffentliches Profil aktiviert"
    ),
    cat!(
        "windows.firewall.domain.inbound",
        "windows",
        Firewall,
        "text",
        "Windows Firewall: domain profile default inbound action",
        "Windows-Firewall: Domänenprofil, Standardaktion eingehend"
    ),
    cat!(
        "windows.firewall.private.inbound",
        "windows",
        Firewall,
        "text",
        "Windows Firewall: private profile default inbound action",
        "Windows-Firewall: privates Profil, Standardaktion eingehend"
    ),
    cat!(
        "windows.firewall.public.inbound",
        "windows",
        Firewall,
        "text",
        "Windows Firewall: public profile default inbound action",
        "Windows-Firewall: öffentliches Profil, Standardaktion eingehend"
    ),
    cat!(
        "windows.defender.realtime",
        "windows",
        Malware,
        "bool",
        "Microsoft Defender real-time protection",
        "Microsoft Defender Echtzeitschutz"
    ),
    cat!(
        "windows.defender.signatures",
        "windows",
        Malware,
        "timestamp",
        "Microsoft Defender signature update",
        "Microsoft Defender Signatur-Update"
    ),
    cat!(
        "windows.bitlocker.system",
        "windows",
        Encryption,
        "text",
        "BitLocker protection of the system drive",
        "BitLocker-Schutz des Systemlaufwerks"
    ),
    cat!(
        "windows.uac.enabled",
        "windows",
        Accounts,
        "number",
        "User Account Control (EnableLUA)",
        "Benutzerkontensteuerung (EnableLUA)"
    ),
    cat!(
        "windows.uac.consent_admin",
        "windows",
        Accounts,
        "number",
        "UAC prompt for administrators (ConsentPromptBehaviorAdmin)",
        "UAC-Abfrage für Administratoren (ConsentPromptBehaviorAdmin)"
    ),
    cat!(
        "windows.uac.secure_desktop",
        "windows",
        Accounts,
        "number",
        "UAC prompt on the secure desktop (PromptOnSecureDesktop)",
        "UAC-Abfrage auf dem sicheren Desktop (PromptOnSecureDesktop)"
    ),
    cat!(
        "windows.smb1.server",
        "windows",
        Remote,
        "bool",
        "SMB 1.0 server protocol enabled",
        "SMB-1.0-Serverprotokoll aktiviert"
    ),
    cat!(
        "windows.rdp.enabled",
        "windows",
        Remote,
        "bool",
        "Remote Desktop connections allowed",
        "Remotedesktop-Verbindungen erlaubt"
    ),
    cat!(
        "windows.rdp.nla",
        "windows",
        Remote,
        "number",
        "Remote Desktop requires Network Level Authentication",
        "Remotedesktop verlangt Authentifizierung auf Netzwerkebene"
    ),
    cat!(
        "windows.accounts.guest_enabled",
        "windows",
        Accounts,
        "bool",
        "Built-in Guest account enabled",
        "Integriertes Gastkonto aktiviert"
    ),
    cat!(
        "windows.accounts.admin_enabled",
        "windows",
        Accounts,
        "bool",
        "Built-in Administrator account enabled",
        "Integriertes Administratorkonto aktiviert"
    ),
    cat!(
        "windows.accounts.no_password_required",
        "windows",
        Accounts,
        "list",
        "Enabled local accounts that do not require a password",
        "Aktivierte lokale Konten ohne Passwortpflicht"
    ),
    cat!(
        "windows.accounts.local",
        "windows",
        Accounts,
        "list",
        "Enabled local accounts and last logon",
        "Aktivierte lokale Konten und letzte Anmeldung"
    ),
    cat!(
        "windows.policy.min_password_length",
        "windows",
        Policy,
        "number",
        "Minimum password length (net accounts)",
        "Minimale Passwortlänge (net accounts)"
    ),
    cat!(
        "windows.policy.lockout_threshold",
        "windows",
        Policy,
        "number",
        "Account lockout threshold (net accounts)",
        "Kontosperrungsschwelle (net accounts)"
    ),
    cat!(
        "windows.policy.max_password_age",
        "windows",
        Policy,
        "number",
        "Maximum password age in days (net accounts)",
        "Maximales Passwortalter in Tagen (net accounts)"
    ),
    cat!(
        "windows.boot.secure_boot",
        "windows",
        Boot,
        "bool",
        "UEFI Secure Boot",
        "UEFI Secure Boot"
    ),
    cat!(
        "windows.autorun.drive_types",
        "windows",
        Policy,
        "number",
        "AutoRun disabled for drive types (NoDriveTypeAutoRun)",
        "AutoRun für Laufwerkstypen deaktiviert (NoDriveTypeAutoRun)"
    ),
    cat!(
        "windows.autoplay.disabled",
        "windows",
        Policy,
        "number",
        "AutoPlay disabled for the current user",
        "Automatische Wiedergabe für den aktuellen Benutzer deaktiviert"
    ),
    cat!(
        "windows.net.listeners",
        "windows",
        Remote,
        "list",
        "TCP ports listening on non-loopback addresses (this computer only)",
        "TCP-Ports, die auf Nicht-Loopback-Adressen lauschen (nur dieser Computer)"
    ),
    cat!(
        "windows.software.installed",
        "windows",
        Software,
        "inventory",
        "Installed software (Uninstall registry keys)",
        "Installierte Software (Uninstall-Registrierungsschlüssel)"
    ),
    cat!(
        "macos.not_implemented",
        "macos",
        System,
        "text",
        "macOS checks",
        "macOS-Prüfungen"
    ),
];

pub fn catalog(id: &str) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|c| c.id == id)
}
