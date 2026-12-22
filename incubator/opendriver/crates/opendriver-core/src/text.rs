use crate::computer::Missing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    De,
}

impl Lang {
    pub fn parse(s: Option<&str>) -> Lang {
        match s {
            Some(l) if l.to_ascii_lowercase().starts_with("de") => Lang::De,
            _ => Lang::En,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::De => "de",
        }
    }
    pub fn pick(self, en: &str, de: &str) -> String {
        match self {
            Lang::En => en.to_string(),
            Lang::De => de.to_string(),
        }
    }
}

pub fn read_only(l: Lang) -> String {
    l.pick(
        "Read-only inventory: OpenDriver only reads the list of devices and drivers. It does not install, update, replace or download drivers and changes nothing on this computer.",
        "Nur-Lese-Inventar: OpenDriver liest nur die Liste der Geräte und Treiber. Es installiert, aktualisiert, ersetzt oder lädt keine Treiber herunter und ändert nichts an diesem Computer.",
    )
}

pub fn example_label(l: Lang) -> String {
    l.pick(
        "synthetic Windows 11 WMI rows written by hand for tests and screenshots; not read from a real computer",
        "synthetische, von Hand geschriebene Windows-11-WMI-Zeilen für Tests und Bildschirmfotos; nicht von einem echten Computer gelesen",
    )
}

pub fn sysfs_label(l: Lang, path: &str) -> String {
    l.pick(
        &format!("sysfs tree at {path}"),
        &format!("sysfs-Baum unter {path}"),
    )
}

pub fn notice_other(l: Lang) -> String {
    l.pick(
        "Driver inventory is available on Windows and Linux only.",
        "Das Treiberinventar ist nur unter Windows und Linux verfügbar.",
    )
}

pub fn snapshot_empty(l: Lang) -> String {
    l.pick(
        "No devices were read, so no snapshot was saved.",
        "Es wurden keine Geräte gelesen, daher wurde kein Schnappschuss gespeichert.",
    )
}

pub fn snapshot_full(l: Lang, limit: usize) -> String {
    l.pick(
        &format!("{limit} snapshots saved by hand exist already. Discard one of them first."),
        &format!("Es gibt schon {limit} von Hand gespeicherte Schnappschüsse. Verwerfen Sie zuerst einen davon."),
    )
}

pub fn snapshot_unreadable(l: Lang, id: &str, detail: &str) -> String {
    l.pick(
        &format!("Snapshot {id} cannot be read: {detail}"),
        &format!("Schnappschuss {id} ist nicht lesbar: {detail}"),
    )
}

pub fn snapshot_platforms(l: Lang) -> String {
    l.pick(
        "The two inventories come from different operating systems and cannot be compared.",
        "Die zwei Inventare stammen von verschiedenen Betriebssystemen und können nicht verglichen werden.",
    )
}

pub fn missing(l: Lang, m: Missing) -> String {
    match m {
        Missing::NotReported => l.pick(
            "not available: not reported by the source",
            "nicht verfügbar: von der Quelle nicht gemeldet",
        ),
        Missing::NeedsRoot => l.pick(
            "not available: only root can read this",
            "nicht verfügbar: nur root kann das lesen",
        ),
        Missing::Failed => l.pick(
            "not available: reading failed",
            "nicht verfügbar: Lesen fehlgeschlagen",
        ),
    }
}

pub fn left_out(l: Lang) -> String {
    l.pick(
        "Not read for this overview: serial numbers, asset tags, UUIDs, computer name, user name, MAC and IP addresses.",
        "Für diese Übersicht nicht gelesen: Seriennummern, Inventarnummern, UUIDs, Computername, Benutzername, MAC- und IP-Adressen.",
    )
}

pub fn computer_no_rows(l: Lang) -> String {
    l.pick(
        "This fixture file has no data for this page.",
        "Diese Fixture-Datei enthält keine Daten für diese Seite.",
    )
}

pub const PROBLEMS: &[(u32, &str, &str)] = &[
    (1, "This device is not configured correctly.", "Dieses Gerät ist nicht richtig konfiguriert."),
    (3, "The driver for this device might be corrupted, or the system may be running low on memory or other resources.", "Der Treiber für dieses Gerät ist möglicherweise beschädigt, oder dem System fehlen Arbeitsspeicher oder andere Ressourcen."),
    (9, "Windows cannot identify this hardware because it does not have a valid hardware identification number.", "Windows kann diese Hardware nicht erkennen, weil sie keine gültige Hardwarekennung hat."),
    (10, "This device cannot start.", "Das Gerät kann nicht gestartet werden."),
    (12, "This device cannot find enough free resources that it can use.", "Das Gerät findet nicht genügend freie Ressourcen."),
    (14, "This device cannot work properly until you restart your computer.", "Das Gerät funktioniert erst nach einem Neustart des Computers richtig."),
    (16, "Windows cannot identify all the resources this device uses.", "Windows kann nicht alle Ressourcen erkennen, die dieses Gerät verwendet."),
    (18, "Reinstall the drivers for this device.", "Die Treiber für dieses Gerät müssen neu installiert werden."),
    (19, "Windows cannot start this hardware device because its configuration information in the registry is incomplete or damaged.", "Windows kann das Gerät nicht starten, weil seine Konfiguration in der Registrierung unvollständig oder beschädigt ist."),
    (21, "Windows is removing this device.", "Windows entfernt dieses Gerät."),
    (22, "This device is disabled.", "Dieses Gerät ist deaktiviert."),
    (24, "This device is not present, is not working properly, or does not have all its drivers installed.", "Das Gerät ist nicht vorhanden, funktioniert nicht richtig oder nicht alle Treiber sind installiert."),
    (28, "The drivers for this device are not installed.", "Die Treiber für dieses Gerät sind nicht installiert."),
    (29, "This device is disabled because the firmware of the device did not give it the required resources.", "Das Gerät ist deaktiviert, weil die Firmware ihm nicht die nötigen Ressourcen zugewiesen hat."),
    (31, "This device is not working properly because Windows cannot load the drivers required for this device.", "Das Gerät funktioniert nicht richtig, weil Windows die nötigen Treiber nicht laden kann."),
    (32, "A driver (service) for this device has been disabled.", "Ein Treiber (Dienst) für dieses Gerät wurde deaktiviert."),
    (33, "Windows cannot determine which resources are required for this device.", "Windows kann nicht ermitteln, welche Ressourcen dieses Gerät braucht."),
    (34, "Windows cannot determine the settings for this device.", "Windows kann die Einstellungen für dieses Gerät nicht ermitteln."),
    (35, "The system firmware does not include enough information to configure and use this device.", "Die System-Firmware enthält nicht genügend Angaben, um dieses Gerät zu konfigurieren und zu verwenden."),
    (36, "This device is requesting a PCI interrupt but is configured for an ISA interrupt (or the other way round).", "Das Gerät fordert einen PCI-Interrupt an, ist aber für einen ISA-Interrupt konfiguriert (oder umgekehrt)."),
    (37, "Windows cannot initialize the device driver for this hardware.", "Windows kann den Gerätetreiber für diese Hardware nicht initialisieren."),
    (38, "Windows cannot load the device driver because a previous instance of the driver is still in memory.", "Windows kann den Gerätetreiber nicht laden, weil eine frühere Instanz noch im Speicher ist."),
    (39, "Windows cannot load the device driver for this hardware. The driver may be corrupted or missing.", "Windows kann den Gerätetreiber nicht laden. Der Treiber ist möglicherweise beschädigt oder fehlt."),
    (40, "Windows cannot access this hardware because its service key information in the registry is missing or recorded incorrectly.", "Windows kann nicht auf die Hardware zugreifen, weil ihr Dienstschlüssel in der Registrierung fehlt oder falsch ist."),
    (41, "Windows loaded the device driver for this hardware but cannot find the hardware device.", "Windows hat den Gerätetreiber geladen, findet aber das Gerät nicht."),
    (42, "Windows cannot load the device driver because there is a duplicate device already running in the system.", "Windows kann den Gerätetreiber nicht laden, weil bereits ein gleiches Gerät im System läuft."),
    (43, "Windows has stopped this device because it has reported problems.", "Windows hat das Gerät angehalten, weil es Probleme gemeldet hat."),
    (44, "An application or service has shut down this hardware device.", "Eine Anwendung oder ein Dienst hat das Gerät heruntergefahren."),
    (45, "This hardware device is not connected to the computer at the moment.", "Das Gerät ist zurzeit nicht mit dem Computer verbunden."),
    (46, "Windows cannot gain access to this hardware device because the operating system is shutting down.", "Windows kann nicht auf das Gerät zugreifen, weil das Betriebssystem herunterfährt."),
    (47, "Windows cannot use this hardware device because it has been prepared for safe removal but has not been removed.", "Windows kann das Gerät nicht verwenden, weil es für das sichere Entfernen vorbereitet, aber nicht entfernt wurde."),
    (48, "The software for this device has been blocked from starting because it is known to have problems with Windows.", "Die Software für dieses Gerät wurde blockiert, weil sie bekannte Probleme mit Windows hat."),
    (49, "Windows cannot start new hardware devices because the system hive is too large.", "Windows kann keine neuen Geräte starten, weil die System-Registrierungsstruktur zu gross ist."),
    (50, "Windows cannot apply all of the properties for this device.", "Windows kann nicht alle Eigenschaften für dieses Gerät anwenden."),
    (51, "This device is currently waiting on another device or set of devices to start.", "Das Gerät wartet darauf, dass ein anderes Gerät oder andere Geräte starten."),
    (52, "Windows cannot verify the digital signature for the drivers required for this device.", "Windows kann die digitale Signatur der Treiber für dieses Gerät nicht überprüfen."),
    (53, "This device has been reserved for use by the Windows kernel debugger.", "Das Gerät ist für den Windows-Kerneldebugger reserviert."),
    (54, "This device has failed and is undergoing a reset.", "Das Gerät ist ausgefallen und wird zurückgesetzt."),
];

pub fn problem_meaning(code: u32, l: Lang) -> String {
    match PROBLEMS.iter().find(|p| p.0 == code) {
        Some(p) => l.pick(p.1, p.2),
        None => l.pick(
            &format!("Problem code {code}; this code is not in OpenDriver's list. See Microsoft's list of Device Manager error codes."),
            &format!("Problemcode {code}; dieser Code ist nicht in der Liste von OpenDriver. Siehe die Liste der Geräte-Manager-Fehlercodes von Microsoft."),
        ),
    }
}

pub fn taint_meaning(c: char, l: Lang) -> String {
    match c {
        'P' => l.pick(
            "P: proprietary (non-GPL) module",
            "P: proprietäres (nicht GPL) Modul",
        ),
        'O' => l.pick(
            "O: out-of-tree module (not built with the kernel)",
            "O: externes Modul (nicht mit dem Kernel gebaut)",
        ),
        'F' => l.pick(
            "F: module was force-loaded",
            "F: Modul wurde erzwungen geladen",
        ),
        'C' => l.pick(
            "C: staging driver (not yet of full quality)",
            "C: Staging-Treiber (noch nicht in voller Qualität)",
        ),
        'E' => l.pick(
            "E: unsigned module on a kernel that supports module signing",
            "E: unsigniertes Modul auf einem Kernel mit Modulsignierung",
        ),
        c => l.pick(
            &format!("{c}: other taint flag"),
            &format!("{c}: anderes Taint-Kennzeichen"),
        ),
    }
}
