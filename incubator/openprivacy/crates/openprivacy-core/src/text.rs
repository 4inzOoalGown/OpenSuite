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
}

pub struct Tx(pub Lang);

impl Tx {
    pub fn t(&self, key: &str) -> String {
        let row = TEXT.iter().find(|r| r.0 == key);
        match (row, self.0) {
            (Some(r), Lang::En) => r.1.to_string(),
            (Some(r), Lang::De) => r.2.to_string(),
            (None, _) => key.to_string(),
        }
    }
    pub fn f(&self, key: &str, vars: &[(&str, &str)]) -> String {
        let mut s = self.t(key);
        for (k, v) in vars {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }
}

pub fn keys() -> impl Iterator<Item = &'static str> {
    TEXT.iter().map(|r| r.0)
}

pub fn row(key: &str) -> Option<(&'static str, &'static str)> {
    TEXT.iter().find(|r| r.0 == key).map(|r| (r.1, r.2))
}

const TEXT: &[(&str, &str, &str)] = &[
    ("read_only", "OpenPrivacy reads settings and changes nothing on its own. Only the few per-user preferences marked «Change» can be changed, one at a time, after you approve the exact registry write; the original value is recorded so you can restore it. It is not a security hardening tool and never touches antivirus, firewall, Windows Update or other protections.", "OpenPrivacy liest Einstellungen und ändert von sich aus nichts. Nur die wenigen benutzerbezogenen Einstellungen mit «Ändern» lassen sich ändern, einzeln und erst nachdem Sie den genauen Registrierungseintrag bestätigt haben; der ursprüngliche Wert wird aufgezeichnet, damit Sie ihn wiederherstellen können. Es ist kein Werkzeug zur Sicherheitshärtung und greift nie in Virenschutz, Firewall, Windows Update oder andere Schutzfunktionen ein."),
    ("notice.simulated", "Test mode: simulated Windows registry from {p}. Nothing on this computer is read or changed.", "Testmodus: simulierte Windows-Registrierung aus {p}. Auf diesem Computer wird nichts gelesen oder geändert."),
    ("notice.linux", "Windows-only inventory; on Linux these checks are not available. The Linux items below are read-only extras and are labelled as Linux.", "Nur-Windows-Inventar; unter Linux sind diese Prüfungen nicht verfügbar. Die Linux-Einträge unten sind zusätzliche, nur gelesene Angaben und als Linux gekennzeichnet."),
    ("notice.other", "Windows-only inventory; on this operating system these checks are not available.", "Nur-Windows-Inventar; auf diesem Betriebssystem sind diese Prüfungen nicht verfügbar."),
    ("fixture", "Fixture data: {d}", "Testdaten (Fixture): {d}"),

    ("status.missing", "not present", "nicht vorhanden"),
    ("status.denied", "access denied", "Zugriff verweigert"),
    ("set_by_policy", "{v}, set by policy", "{v}, durch Richtlinie gesetzt"),
    ("set_in_settings", "{v}, set in Settings", "{v}, in den Einstellungen gesetzt"),
    ("not_set", "Not set", "Nicht gesetzt"),
    ("unknown_value", "Unknown value {v}", "Unbekannter Wert {v}"),
    ("unreadable", "Could not be read", "Konnte nicht gelesen werden"),
    ("on", "On", "Ein"),
    ("off", "Off", "Aus"),

    ("telemetry.title", "Diagnostic data level (telemetry)", "Stufe der Diagnosedaten (Telemetrie)"),
    ("telemetry.0", "Security (0)", "Sicherheit (0)"),
    ("telemetry.1", "Required (1)", "Erforderlich (1)"),
    ("telemetry.2", "Enhanced (2)", "Erweitert (2)"),
    ("telemetry.3", "Optional (3)", "Optional (3)"),
    ("telemetry.not_set", "Not set: the choice made during Windows setup applies", "Nicht gesetzt: es gilt die Wahl bei der Windows-Einrichtung"),
    ("telemetry.max", "The maximum allowed level (MaxTelemetryAllowed) is {v}.", "Die höchste erlaubte Stufe (MaxTelemetryAllowed) ist {v}."),
    ("telemetry.meaning", "Windows sends diagnostic data to Microsoft. Required (1) covers the device, its settings and whether it works correctly. Optional (3) adds data about websites, app and feature use and enhanced error reporting. Enhanced (2) exists only on Windows 10. Security (0) is only honoured on Enterprise, Education and Server editions; other editions treat it as Required. A policy value wins over the value written by Settings.", "Windows sendet Diagnosedaten an Microsoft. Erforderlich (1) umfasst das Gerät, seine Einstellungen und ob es richtig funktioniert. Optional (3) fügt Daten über Websites, App- und Funktionsnutzung sowie erweiterte Fehlerberichte hinzu. Erweitert (2) gibt es nur unter Windows 10. Sicherheit (0) gilt nur in den Editionen Enterprise, Education und Server; andere Editionen behandeln es wie Erforderlich. Ein Richtlinienwert hat Vorrang vor dem Wert aus den Einstellungen."),
    ("telemetry.change", "Settings > Privacy & security > Diagnostics & feedback > Diagnostic data: switch «Send optional diagnostic data» on or off (Windows 10: Settings > Privacy > Diagnostics & feedback). If a policy is set, the switch is greyed out; the policy is changed by your administrator or in the Local Group Policy Editor under Computer Configuration > Administrative Templates > Windows Components > Data Collection and Preview Builds > Allow Diagnostic Data.", "Einstellungen > Datenschutz und Sicherheit > Diagnose und Feedback > Diagnosedaten: «Optionale Diagnosedaten senden» ein- oder ausschalten (Windows 10: Einstellungen > Datenschutz > Diagnose und Feedback). Ist eine Richtlinie gesetzt, ist der Schalter grau; die Richtlinie ändert Ihre IT-Abteilung oder der Editor für lokale Gruppenrichtlinien unter Computerkonfiguration > Administrative Vorlagen > Windows-Komponenten > Datensammlung und Vorabversionen > Diagnosedaten zulassen."),

    ("diagtrack.title", "Telemetry service DiagTrack (start type)", "Telemetriedienst DiagTrack (Starttyp)"),
    ("diagtrack.2", "Automatic (2)", "Automatisch (2)"),
    ("diagtrack.2d", "Automatic, delayed start (2)", "Automatisch, verzögerter Start (2)"),
    ("diagtrack.3", "Manual (3)", "Manuell (3)"),
    ("diagtrack.4", "Disabled (4)", "Deaktiviert (4)"),
    ("diagtrack.missing", "Service not installed", "Dienst nicht installiert"),
    ("diagtrack.meaning", "DiagTrack («Connected User Experiences and Telemetry») is the Windows service that collects and sends diagnostic data. Start type 2 = automatic, 3 = manual, 4 = disabled. Only the stored start type is read, not whether the service is running at this moment.", "DiagTrack («Benutzererfahrung und Telemetrie im verbundenen Modus») ist der Windows-Dienst, der Diagnosedaten sammelt und sendet. Starttyp 2 = automatisch, 3 = manuell, 4 = deaktiviert. Gelesen wird nur der gespeicherte Starttyp, nicht ob der Dienst gerade läuft."),
    ("diagtrack.change", "Windows Settings has no switch for this service; the amount of data is set with the diagnostic data level above. The service is listed in the Services console (services.msc). OpenPrivacy does not change services.", "In den Windows-Einstellungen gibt es für diesen Dienst keinen Schalter; die Datenmenge wird über die Stufe der Diagnosedaten oben eingestellt. Der Dienst erscheint in der Dienste-Konsole (services.msc). OpenPrivacy ändert keine Dienste."),

    ("advertising.title", "Advertising ID", "Werbe-ID"),
    ("advertising.policy", "Off, turned off by policy", "Aus, durch Richtlinie ausgeschaltet"),
    ("advertising.meaning", "The advertising ID is a per-user identifier that apps can use to show personalised ads. Enabled 1 = on, 0 = off. The policy DisabledByGroupPolicy = 1 turns it off for every user.", "Die Werbe-ID ist eine Kennung pro Benutzer, mit der Apps personalisierte Werbung zeigen können. Enabled 1 = ein, 0 = aus. Die Richtlinie DisabledByGroupPolicy = 1 schaltet sie für alle Benutzer aus."),
    ("advertising.change", "Settings > Privacy & security > General: «Let apps show me personalised ads by using my advertising ID» (Windows 10: Settings > Privacy > General).", "Einstellungen > Datenschutz und Sicherheit > Allgemein: «Apps das Anzeigen personalisierter Werbung mithilfe meiner Werbungs-ID erlauben» (Windows 10: Einstellungen > Datenschutz > Allgemein)."),

    ("location.title", "Location access", "Standortzugriff"),
    ("webcam.title", "Camera access", "Kamerazugriff"),
    ("microphone.title", "Microphone access", "Mikrofonzugriff"),
    ("perm.device_off", "Off for the whole device", "Für das ganze Gerät aus"),
    ("perm.user_off", "Off for this user", "Für diesen Benutzer aus"),
    ("perm.policy_allow", "Always allowed by policy", "Durch Richtlinie immer erlaubt"),
    ("perm.policy_deny", "Always denied by policy", "Durch Richtlinie immer verweigert"),
    ("perm.on", "On: {a} of {n} listed apps allowed", "Ein: {a} von {n} aufgeführten Apps erlaubt"),
    ("perm.desktop", "Desktop app (NonPackaged), last use recorded by Windows", "Desktop-App (NonPackaged), letzte Nutzung von Windows erfasst"),
    ("perm.no_stop", "No end time recorded (possibly in use)", "Keine Endzeit erfasst (möglicherweise in Gebrauch)"),
    ("perm.meaning", "The device-wide value (HKLM) switches access off for every user. The per-user value (HKCU) is «Let apps access …». Each app has its own Allow or Deny entry below. Desktop apps are listed under NonPackaged with the time they last used the device, as recorded by Windows. An AppPrivacy policy (0 = user decides, 1 = always allow, 2 = always deny) overrides all of these.", "Der Wert für das ganze Gerät (HKLM) schaltet den Zugriff für alle Benutzer aus. Der Wert pro Benutzer (HKCU) entspricht «Apps Zugriff … erlauben». Darunter hat jede App einen eigenen Eintrag Allow (erlaubt) oder Deny (verweigert). Desktop-Apps stehen unter NonPackaged mit dem Zeitpunkt der letzten Nutzung, wie ihn Windows erfasst. Eine AppPrivacy-Richtlinie (0 = Benutzer entscheidet, 1 = immer erlauben, 2 = immer verweigern) hat Vorrang."),
    ("location.change", "Settings > Privacy & security > Location: «Location services» (whole device, needs administrator rights), «Let apps access your location» and the list of apps (Windows 10: Settings > Privacy > Location).", "Einstellungen > Datenschutz und Sicherheit > Standort: «Ortungsdienste» (ganzes Gerät, braucht Administratorrechte), «Apps den Zugriff auf Ihren Standort gestatten» und die App-Liste (Windows 10: Einstellungen > Datenschutz > Position)."),
    ("webcam.change", "Settings > Privacy & security > Camera: «Camera access», «Let apps access your camera», «Let desktop apps access your camera» and the list of apps (Windows 10: Settings > Privacy > Camera).", "Einstellungen > Datenschutz und Sicherheit > Kamera: «Kamerazugriff», «Apps Zugriff auf Ihre Kamera gewähren», «Desktop-Apps Zugriff auf Ihre Kamera gewähren» und die App-Liste (Windows 10: Einstellungen > Datenschutz > Kamera)."),
    ("microphone.change", "Settings > Privacy & security > Microphone: «Microphone access», «Let apps access your microphone», «Let desktop apps access your microphone» and the list of apps (Windows 10: Settings > Privacy > Microphone).", "Einstellungen > Datenschutz und Sicherheit > Mikrofon: «Mikrofonzugriff», «Apps Zugriff auf Ihr Mikrofon gewähren», «Desktop-Apps Zugriff auf Ihr Mikrofon gewähren» und die App-Liste (Windows 10: Einstellungen > Datenschutz > Mikrofon)."),

    ("activity.title", "Activity history", "Aktivitätsverlauf"),
    ("activity.off_policy", "Off by policy ({what})", "Durch Richtlinie aus ({what})"),
    ("activity.on_policy", "Allowed by policy", "Durch Richtlinie erlaubt"),
    ("activity.not_set", "No policy set: the switch in Settings decides", "Keine Richtlinie: der Schalter in den Einstellungen entscheidet"),
    ("activity.note", "OpenPrivacy reads only the policy values. The per-user switch in Settings is not read in this version.", "OpenPrivacy liest nur die Richtlinienwerte. Der Schalter pro Benutzer in den Einstellungen wird in dieser Version nicht gelesen."),
    ("activity.meaning", "Activity history stores which apps, files and websites you used. The policies are EnableActivityFeed, PublishUserActivities (store on this device) and UploadUserActivities (send to Microsoft); 0 = not allowed, 1 = allowed.", "Der Aktivitätsverlauf speichert, welche Apps, Dateien und Websites Sie verwendet haben. Die Richtlinien heissen EnableActivityFeed, PublishUserActivities (auf diesem Gerät speichern) und UploadUserActivities (an Microsoft senden); 0 = nicht erlaubt, 1 = erlaubt."),
    ("activity.change", "Settings > Privacy & security > Activity history: «Store my activity history on this device» (Windows 10: Settings > Privacy > Activity history). Policies are changed by your administrator or in the Local Group Policy Editor under Computer Configuration > Administrative Templates > System > OS Policies.", "Einstellungen > Datenschutz und Sicherheit > Aktivitätsverlauf: «Meinen Aktivitätsverlauf auf diesem Gerät speichern» (Windows 10: Einstellungen > Datenschutz > Aktivitätsverlauf). Richtlinien ändert Ihre IT-Abteilung oder der Editor für lokale Gruppenrichtlinien unter Computerkonfiguration > Administrative Vorlagen > System > Betriebssystemrichtlinien."),

    ("tailored.title", "Tailored experiences", "Massgeschneiderte Benutzererfahrungen"),
    ("tailored.policy", "Off, turned off by policy", "Aus, durch Richtlinie ausgeschaltet"),
    ("tailored.meaning", "With tailored experiences, Microsoft uses your diagnostic data to offer personalised tips, ads and recommendations. TailoredExperiencesWithDiagnosticDataEnabled 1 = on, 0 = off. The policy DisableTailoredExperiencesWithDiagnosticData = 1 turns it off.", "Mit massgeschneiderten Benutzererfahrungen verwendet Microsoft Ihre Diagnosedaten für persönliche Tipps, Werbung und Empfehlungen. TailoredExperiencesWithDiagnosticDataEnabled 1 = ein, 0 = aus. Die Richtlinie DisableTailoredExperiencesWithDiagnosticData = 1 schaltet sie aus."),
    ("tailored.change", "Settings > Privacy & security > Diagnostics & feedback > Tailored experiences (Windows 10: Settings > Privacy > Diagnostics & feedback).", "Einstellungen > Datenschutz und Sicherheit > Diagnose und Feedback > Massgeschneiderte Benutzererfahrungen (Windows 10: Einstellungen > Datenschutz > Diagnose und Feedback)."),

    ("startup.title", "Startup apps", "Autostart-Apps"),
    ("startup.value", "{n} entries, {d} switched off", "{n} Einträge, {d} ausgeschaltet"),
    ("startup.runonce", "Runs once at the next sign-in", "Läuft einmal bei der nächsten Anmeldung"),
    ("startup.folder", "Shortcut in the Startup folder", "Verknüpfung im Autostart-Ordner"),
    ("startup.approved", "StartupApproved: {raw}", "StartupApproved: {raw}"),
    ("startup.meaning", "Programs in the Run keys and in the Startup folders start when you sign in. RunOnce entries run once at the next sign-in and are then removed by Windows. Task Manager and Settings store an on/off state in StartupApproved: first byte 02 = enabled, 03 = disabled.", "Programme in den Run-Schlüsseln und in den Autostart-Ordnern starten bei der Anmeldung. RunOnce-Einträge laufen einmal bei der nächsten Anmeldung und werden dann von Windows entfernt. Task-Manager und Einstellungen speichern einen Ein/Aus-Zustand in StartupApproved: erstes Byte 02 = aktiviert, 03 = deaktiviert."),
    ("startup.change", "Settings > Apps > Startup, or Task Manager > Startup apps; there an entry can be switched off without deleting it. The personal Startup folder opens with Win+R and shell:startup.", "Einstellungen > Apps > Autostart oder Task-Manager > Autostart-Apps; dort lässt sich ein Eintrag ausschalten, ohne ihn zu löschen. Den persönlichen Autostart-Ordner öffnet Win+R mit shell:startup."),

    ("tasks.title", "Scheduled tasks (summary)", "Geplante Aufgaben (Übersicht)"),
    ("tasks.value", "{n} tasks: {m} from Microsoft, {o} other", "{n} Aufgaben: {m} von Microsoft, {o} andere"),
    ("tasks.source", "Read-only query: schtasks /query /fo csv /nh", "Nur lesende Abfrage: schtasks /query /fo csv /nh"),
    ("tasks.next", "Next run: {v}", "Nächste Ausführung: {v}"),
    ("tasks.meaning", "Scheduled tasks start programs at set times or events. The list comes from the read-only query «schtasks /query» and contains only the tasks the current user may see. Tasks outside \\Microsoft\\ were usually installed by other programs (updaters, vendor tools); only those are listed one by one. Status and next run time are shown as Windows reports them, in the language of Windows.", "Geplante Aufgaben starten Programme zu festen Zeiten oder bei Ereignissen. Die Liste stammt aus der nur lesenden Abfrage «schtasks /query» und enthält nur Aufgaben, die der aktuelle Benutzer sehen darf. Aufgaben ausserhalb von \\Microsoft\\ stammen meist von anderen Programmen (Updater, Herstellerwerkzeuge); nur diese werden einzeln aufgeführt. Status und nächste Ausführung erscheinen so, wie Windows sie meldet, in der Sprache von Windows."),
    ("tasks.change", "Task Scheduler (taskschd.msc) shows every task with its triggers and actions. Windows Settings has no page for scheduled tasks. Tasks under \\Microsoft\\ belong to Windows; switching them off can break Windows features.", "Die Aufgabenplanung (taskschd.msc) zeigt jede Aufgabe mit Auslösern und Aktionen. In den Windows-Einstellungen gibt es dafür keine Seite. Aufgaben unter \\Microsoft\\ gehören zu Windows; sie auszuschalten kann Windows-Funktionen stören."),

    ("browser.title", "Default web browser", "Standardbrowser"),
    ("browser.unknown", "Unknown app ({p})", "Unbekannte App ({p})"),
    ("browser.differs", "http and https open different apps: {a} / {b}", "http und https öffnen verschiedene Apps: {a} / {b}"),
    ("browser.meaning", "The app Windows opens for http and https links. Windows stores it as a ProgId in UserChoice (or UserChoiceLatest on newer versions); the name is derived from the ProgId.", "Die App, die Windows für http- und https-Links öffnet. Windows speichert sie als ProgId in UserChoice (auf neueren Versionen UserChoiceLatest); der Name wird aus der ProgId abgeleitet."),
    ("browser.change", "Settings > Apps > Default apps > choose the browser > «Set default» (Windows 10: Settings > Apps > Default apps > Web browser).", "Einstellungen > Apps > Standard-Apps > Browser wählen > «Als Standard festlegen» (Windows 10: Einstellungen > Apps > Standard-Apps > Webbrowser)."),

    ("language_list.title", "Websites can access my language list", "Websites dürfen auf meine Sprachliste zugreifen"),
    ("language_list.meaning", "Lets websites show locally relevant content by reading the list of languages set in Windows. Microsoft documents HttpAcceptLanguageOptOut = 1 (REG_DWORD) to turn it off; without the value the Windows default applies.", "Erlaubt Websites, anhand der in Windows eingestellten Sprachliste lokal passende Inhalte zu zeigen. Microsoft dokumentiert HttpAcceptLanguageOptOut = 1 (REG_DWORD) zum Ausschalten; ohne den Wert gilt die Windows-Voreinstellung."),
    ("language_list.change", "Settings > Privacy & security > General: «Let websites show me locally relevant content by accessing my language list» (Windows 10: Settings > Privacy > General).", "Einstellungen > Datenschutz und Sicherheit > Allgemein: «Websites den Zugriff auf meine Sprachliste gestatten, um die Anzeige lokal relevanter Inhalte zu ermöglichen» (Windows 10: Einstellungen > Datenschutz > Allgemein)."),
    ("language_list.no_policy", "Microsoft documents no Group Policy for this setting.", "Microsoft dokumentiert für diese Einstellung keine Gruppenrichtlinie."),
    ("app_launches.title", "Track app launches for Start and search", "App-Starts für Start und Suche verfolgen"),
    ("app_launches.meaning", "Windows records which apps you start to improve Start and search results. Start_TrackProgs 1 = on, 0 = off. The user policy «Turn off user tracking» (NoInstrumentation) overrides the switch.", "Windows merkt sich, welche Apps Sie starten, um Start und Suchergebnisse zu verbessern. Start_TrackProgs 1 = ein, 0 = aus. Die Benutzerrichtlinie «Benutzerprotokollierung deaktivieren» (NoInstrumentation) hat Vorrang vor dem Schalter."),
    ("app_launches.change", "Settings > Privacy & security > General: «Let Windows improve Start and search results by tracking app launches» (Windows 10: Settings > Privacy > General).", "Einstellungen > Datenschutz und Sicherheit > Allgemein: «Windows erlauben, Start- und Suchergebnisse durch Nachverfolgen von App-Starts zu verbessern» (Windows 10: Einstellungen > Datenschutz > Allgemein)."),
    ("online_speech.title", "Online speech recognition", "Online-Spracherkennung"),
    ("online_speech.meaning", "Sends your voice to Microsoft's online speech services for dictation and voice apps. HasAccepted 1 = on, 0 = off. The device policy AllowInputPersonalization = 0 turns it off for every user; 1 leaves the choice to the user.", "Sendet Ihre Stimme für Diktat und Sprach-Apps an die Online-Sprachdienste von Microsoft. HasAccepted 1 = ein, 0 = aus. Die Geräterichtlinie AllowInputPersonalization = 0 schaltet sie für alle Benutzer aus; 1 überlässt die Wahl dem Benutzer."),
    ("online_speech.change", "Settings > Privacy & security > Speech: «Online speech recognition» (Windows 10: Settings > Privacy > Speech).", "Einstellungen > Datenschutz und Sicherheit > Spracherkennung: «Online-Spracherkennung» (Windows 10: Einstellungen > Datenschutz > Spracherkennung)."),
    ("start_recommendations.title", "Recommendations for tips and apps in Start", "Empfehlungen für Tipps und Apps im Startmenü"),
    ("start_recommendations.meaning", "Windows 11 shows tips, shortcuts, suggested apps and more in the Start menu. Start_IrisRecommendations 1 = on, 0 = off; without the value the Windows default applies. If HideRecommendedSection is present, your organisation may manage the Recommended section of the Start menu.", "Windows 11 zeigt im Startmenü Tipps, Verknüpfungen, vorgeschlagene Apps und mehr. Start_IrisRecommendations 1 = ein, 0 = aus; ohne den Wert gilt die Windows-Voreinstellung. Ist HideRecommendedSection vorhanden, verwaltet möglicherweise Ihre Organisation den Bereich «Empfohlen» im Startmenü."),
    ("start_recommendations.change", "Settings > Personalization > Start: «Show recommendations for tips, shortcuts, new apps, and more» (Windows 11; the wording differs a little between versions).", "Einstellungen > Personalisierung > Start: «Empfehlungen für Tipps, Verknüpfungen, neue Apps und mehr anzeigen» (Windows 11; der Wortlaut ist je nach Version etwas anders)."),

    ("snap.fixture", "Snapshots are kept only for this computer, not for fixture data.", "Schnappschüsse gibt es nur für diesen Computer, nicht für Fixture-Daten."),
    ("snap.unreadable", "Snapshot {id} cannot be read: {d}", "Schnappschuss {id} ist nicht lesbar: {d}"),
    ("snap.platforms", "The two snapshots come from different operating systems and cannot be compared.", "Die zwei Schnappschüsse stammen von verschiedenen Betriebssystemen und können nicht verglichen werden."),
    ("snap.not_listed", "Not listed", "Nicht aufgeführt"),

    ("chg.unsupported_short", "Not available: Windows 11 only", "Nicht verfügbar: nur Windows 11"),
    ("chg.unsupported", "This setting exists only in Windows 11. This computer has Windows build {b}.", "Diese Einstellung gibt es nur in Windows 11. Dieser Computer hat den Windows-Build {b}."),
    ("chg.build_unknown", "This setting exists only in Windows 11, and the Windows version could not be read.", "Diese Einstellung gibt es nur in Windows 11, und die Windows-Version konnte nicht gelesen werden."),
    ("chg.noted", "Possibly managed by your organisation: {src} = {v}. This is shown for information and does not stop a change.", "Möglicherweise von Ihrer Organisation verwaltet: {src} = {v}. Das ist nur ein Hinweis und verhindert keine Änderung."),
    ("chg.effect.noted", "For information; does not stop the change", "Nur ein Hinweis; verhindert die Änderung nicht"),
    ("chg.absent", "not present", "nicht vorhanden"),
    ("chg.not_set", "Not set (Windows default)", "Nicht gesetzt (Windows-Voreinstellung)"),
    ("chg.unexpected_short", "Unexpected value type", "Unerwarteter Werttyp"),
    ("chg.managed", "Managed by your organisation: {src} = {v}. OpenPrivacy does not change this setting.", "Von Ihrer Organisation verwaltet: {src} = {v}. OpenPrivacy ändert diese Einstellung nicht."),
    ("chg.managed_value", "{v}, managed by your organisation", "{v}, von Ihrer Organisation verwaltet"),
    ("chg.policy_unknown", "The policy {src} could not be read, so it is unknown whether your organisation manages this setting. Nothing is changed.", "Die Richtlinie {src} konnte nicht gelesen werden; daher ist unbekannt, ob Ihre Organisation diese Einstellung verwaltet. Es wird nichts geändert."),
    ("chg.policy_unknown_note", "A policy for this setting could not be read; changes are refused until it can be checked.", "Eine Richtlinie für diese Einstellung konnte nicht gelesen werden; Änderungen werden abgelehnt, bis sie geprüft werden kann."),
    ("chg.unreadable", "The current value could not be read ({v}). Nothing is changed.", "Der aktuelle Wert konnte nicht gelesen werden ({v}). Es wird nichts geändert."),
    ("chg.unexpected", "The current value {v} has an unexpected type. Nothing is changed; use Windows Settings instead.", "Der aktuelle Wert {v} hat einen unerwarteten Typ. Es wird nichts geändert; verwenden Sie die Windows-Einstellungen."),
    ("chg.no_change", "The setting is already off. There is nothing to change.", "Die Einstellung ist bereits aus. Es gibt nichts zu ändern."),
    ("chg.stale", "The approved plan {given} no longer matches the current state (now {now}). The value or a policy changed since the plan was made. Nothing was changed; create a new plan.", "Der bestätigte Plan {given} passt nicht mehr zum aktuellen Zustand (jetzt {now}). Der Wert oder eine Richtlinie hat sich seit dem Plan geändert. Es wurde nichts geändert; erstellen Sie einen neuen Plan."),
    ("chg.write_failed", "Writing failed: {e}. The journal entry is marked as failed.", "Schreiben fehlgeschlagen: {e}. Der Journaleintrag ist als fehlgeschlagen markiert."),
    ("chg.applied", "Changed and verified by reading back: {v}", "Geändert und durch Zurücklesen geprüft: {v}"),
    ("chg.verify_failed", "Verification failed: reading back gave {v}. The change is not confirmed.", "Prüfung fehlgeschlagen: Zurücklesen ergab {v}. Die Änderung ist nicht bestätigt."),
    ("chg.entry_missing", "Journal entry {id} not found.", "Journaleintrag {id} nicht gefunden."),
    ("chg.already_restored", "This change was already restored.", "Diese Änderung wurde bereits wiederhergestellt."),
    ("chg.nothing_written", "Nothing was written for this entry, so there is nothing to restore.", "Für diesen Eintrag wurde nichts geschrieben; es gibt nichts wiederherzustellen."),
    ("chg.damaged_entry", "The journal entry does not contain a usable original value. Nothing is changed.", "Der Journaleintrag enthält keinen verwendbaren ursprünglichen Wert. Es wird nichts geändert."),
    ("chg.already_original", "The value already has its original state; nothing was written.", "Der Wert hat bereits seinen ursprünglichen Zustand; es wurde nichts geschrieben."),
    ("chg.conflict", "The value was changed by someone else since OpenPrivacy set it: it is now {now}, OpenPrivacy wrote {set}. Restore only if you are sure; confirm to overwrite it.", "Der Wert wurde seit der Änderung durch OpenPrivacy von anderer Seite geändert: jetzt {now}, OpenPrivacy schrieb {set}. Stellen Sie nur wieder her, wenn Sie sicher sind; bestätigen Sie das Überschreiben."),
    ("chg.remove_value", "delete value {v}", "Wert {v} löschen"),
    ("chg.restored", "Restored and verified: {v}", "Wiederhergestellt und geprüft: {v}"),
    ("chg.not_available", "Changes are not available on this system: OpenPrivacy changes only Windows per-user registry preferences.", "Änderungen sind auf diesem System nicht verfügbar: OpenPrivacy ändert nur benutzerbezogene Einstellungen in der Windows-Registrierung."),
    ("chg.fixture", "Changes are only possible on this computer, not on fixture data.", "Änderungen sind nur auf diesem Computer möglich, nicht bei Fixture-Daten."),
    ("chg.unknown_setting", "Unknown or unsupported setting: {id}", "Unbekannte oder nicht unterstützte Einstellung: {id}"),
    ("chg.effect.none", "Not set: no policy", "Nicht gesetzt: keine Richtlinie"),
    ("chg.effect.user_choice", "Set, leaves the choice to the user", "Gesetzt, überlässt die Wahl dem Benutzer"),
    ("chg.effect.managed", "Managed by your organisation", "Von Ihrer Organisation verwaltet"),
    ("chg.effect.unknown", "Could not be read", "Konnte nicht gelesen werden"),
    ("html.simulated", "Simulated registry (test mode), not this computer", "Simulierte Registrierung (Testmodus), nicht dieser Computer"),

    ("lx_autostart.title", "Autostart entries (Linux, XDG)", "Autostart-Einträge (Linux, XDG)"),
    ("lx_autostart.user_override", "Replaces the system entry of the same name", "Ersetzt den gleichnamigen Systemeintrag"),
    ("lx_autostart.only", "Only in: {v}", "Nur in: {v}"),
    ("lx_autostart.not", "Not in: {v}", "Nicht in: {v}"),
    ("lx_autostart.meaning", "Desktop environments (GNOME, KDE Plasma, Xfce and others) start the programs described by .desktop files in ~/.config/autostart and /etc/xdg/autostart when you log in. A file in ~/.config/autostart with the same name replaces the system file. Hidden=true or X-GNOME-Autostart-enabled=false switch an entry off.", "Desktop-Umgebungen (GNOME, KDE Plasma, Xfce und andere) starten bei der Anmeldung die Programme aus den .desktop-Dateien in ~/.config/autostart und /etc/xdg/autostart. Eine gleichnamige Datei in ~/.config/autostart ersetzt die Systemdatei. Hidden=true oder X-GNOME-Autostart-enabled=false schalten einen Eintrag aus."),
    ("lx_autostart.change", "GNOME: Tweaks > Startup Applications; KDE Plasma: System Settings > Autostart; Xfce: Settings > Session and Startup > Application Autostart.", "GNOME: Optimierungen (Tweaks) > Startprogramme; KDE Plasma: Systemeinstellungen > Autostart; Xfce: Einstellungen > Sitzung und Startverhalten > Automatisch gestartete Anwendungen."),

    ("lx_browser.title", "Default web browser (Linux, XDG)", "Standardbrowser (Linux, XDG)"),
    ("lx_browser.meaning", "Desktop environments open links with the application listed for x-scheme-handler/http and x-scheme-handler/https in mimeapps.list. The file in ~/.config wins over the system file.", "Desktop-Umgebungen öffnen Links mit der Anwendung, die in mimeapps.list für x-scheme-handler/http und x-scheme-handler/https eingetragen ist. Die Datei in ~/.config hat Vorrang vor der Systemdatei."),
    ("lx_browser.change", "GNOME: Settings > Default Applications (newer versions: Settings > Apps > Default Apps); KDE Plasma: System Settings > Default Applications; or the browser's own «Make default» button.", "GNOME: Einstellungen > Standardanwendungen (neuere Versionen: Einstellungen > Apps > Standard-Apps); KDE Plasma: Systemeinstellungen > Standardanwendungen; oder die Schaltfläche «Als Standard festlegen» im Browser."),
    ("state.on", "On", "Ein"),
    ("state.off", "Off", "Aus"),
    ("state.limited", "Limited", "Eingeschränkt"),
    ("state.not_set", "Not set", "Nicht gesetzt"),
    ("state.info", "Info", "Info"),
    ("state.unavailable", "Unavailable", "Nicht verfügbar"),
    ("entry.allow", "Allowed", "Erlaubt"),
    ("entry.deny", "Denied", "Verweigert"),
    ("entry.enabled", "Enabled", "Aktiviert"),
    ("entry.disabled", "Disabled", "Deaktiviert"),
    ("entry.unknown", "Unknown", "Unbekannt"),
    ("entry.listed", "Listed", "Aufgeführt"),
    ("read.read", "read", "gelesen"),
    ("read.missing", "not present", "nicht vorhanden"),
    ("read.denied", "access denied", "Zugriff verweigert"),
    ("read.error", "error", "Fehler"),
    ("html.title", "OpenPrivacy report", "OpenPrivacy-Bericht"),
    ("html.generated", "Read at", "Gelesen am"),
    ("html.os", "Operating system", "Betriebssystem"),
    ("html.origin", "Data", "Daten"),
    ("html.live", "Read from this computer", "Von diesem Computer gelesen"),
    ("html.setting", "Setting", "Einstellung"),
    ("html.state", "State", "Zustand"),
    ("html.value", "Value", "Wert"),
    ("html.meaning", "What it means", "Bedeutung"),
    ("html.change", "How to change it", "So ändern Sie es"),
    ("html.sources", "Where it was read", "Wo es gelesen wurde"),
    ("html.location", "Location", "Ort"),
    ("html.name", "Name", "Name"),
    ("html.raw", "Raw value", "Rohwert"),
    ("html.entries", "Entries", "Einträge"),
    ("html.detail", "Detail", "Detail"),
    ("html.last_used", "Last used (UTC)", "Zuletzt verwendet (UTC)"),
    ("html.note", "Note", "Hinweis"),
    ("html.summary", "Summary", "Übersicht"),
];
