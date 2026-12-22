import type { Finding, Rule } from './api';
import type { Lang } from './i18n';

export type Page = 'windows_update' | 'firewall' | 'virus_protection' | 'device_encryption' | 'remote_desktop' | 'optional_features' | 'sign_in_options' | 'recovery' | 'autoplay';
export interface PlainText { what: string; why: string; steps: string[] }
export interface Plain { page?: Page; en: PlainText; de: PlainText }

const p = (what: string, why: string, ...steps: string[]): PlainText => ({ what, why, steps });

const CMD_EN = 'Open a terminal and run the command shown under Details.';
const CMD_DE = 'Öffnen Sie ein Terminal und führen Sie den Befehl aus den Details aus.';

const firewallOn = (en: string, de: string, enNet: string, deNet: string): Plain => ({
  page: 'firewall',
  en: p(`The Windows firewall is switched off for ${en}.`, 'The firewall keeps strangers on the same network away from your computer. Without it, every open program can be reached.',
    'Open Windows Security and choose Firewall & network protection.', `Click ${enNet}.`, 'Switch Microsoft Defender Firewall on.'),
  de: p(`Die Windows-Firewall ist für ${de} ausgeschaltet.`, 'Die Firewall hält Fremde im gleichen Netz von Ihrem Computer fern. Ohne sie ist jedes offene Programm erreichbar.',
    'Öffnen Sie Windows-Sicherheit und wählen Sie Firewall- und Netzwerkschutz.', `Klicken Sie auf ${deNet}.`, 'Schalten Sie die Microsoft Defender Firewall ein.'),
});

const firewallIn = (en: string, de: string, enTab: string, deTab: string): Plain => ({
  page: 'firewall',
  en: p(`The firewall lets in unknown connections in ${en}.`, 'Other devices can then reach programs on this computer that you never wanted to share.',
    'Open Windows Security and choose Firewall & network protection.', 'Click Advanced settings and confirm the prompt.', `Click Windows Defender Firewall Properties and open the tab ${enTab}.`, 'Set Inbound connections to Block (default) and click OK.'),
  de: p(`Die Firewall lässt unbekannte Verbindungen in ${de} herein.`, 'Andere Geräte können dann Programme auf diesem Computer erreichen, die Sie nie freigeben wollten.',
    'Öffnen Sie Windows-Sicherheit und wählen Sie Firewall- und Netzwerkschutz.', 'Klicken Sie auf Erweiterte Einstellungen und bestätigen Sie die Abfrage.', `Klicken Sie auf Windows Defender Firewalleigenschaften und öffnen Sie das Register ${deTab}.`, 'Stellen Sie Eingehende Verbindungen auf Blocken (Standard) und klicken Sie auf OK.'),
});

const uac = (enWhat: string, deWhat: string, enWhy: string, deWhy: string, enLast: string, deLast: string): Plain => ({
  en: p(enWhat, enWhy, 'Open the Start menu and type UAC.', 'Open Change User Account Control settings.', enLast),
  de: p(deWhat, deWhy, 'Öffnen Sie das Startmenü und tippen Sie UAC.', 'Öffnen Sie Einstellungen der Benutzerkontensteuerung ändern.', deLast),
});

const sshd = (enWhat: string, deWhat: string, enWhy: string, deWhy: string, line: string, enFirst?: string, deFirst?: string): Plain => ({
  en: p(enWhat, enWhy, ...(enFirst ? [enFirst] : []), `Add the line ${line} to a file in /etc/ssh/sshd_config.d/.`, 'Check and reload the SSH server with the command shown under Details. Keep your current session open until a new login works.'),
  de: p(deWhat, deWhy, ...(deFirst ? [deFirst] : []), `Tragen Sie die Zeile ${line} in eine Datei in /etc/ssh/sshd_config.d/ ein.`, 'Prüfen und laden Sie den SSH-Server mit dem Befehl aus den Details neu. Lassen Sie die aktuelle Sitzung offen, bis eine neue Anmeldung klappt.'),
});

const mode = (file: string, enWhy: string, deWhy: string): Plain => ({
  en: p(`Too many users have access to the system file ${file}.`, enWhy, CMD_EN),
  de: p(`Zu viele Benutzer haben Zugriff auf die Systemdatei ${file}.`, deWhy, CMD_DE),
});

const sysctl = (enWhat: string, deWhat: string, enWhy: string, deWhy: string, line: string): Plain => ({
  en: p(enWhat, enWhy, `Add the line ${line} to the file /etc/sysctl.d/90-openaudit-review.conf.`, 'Load it with the command shown under Details.'),
  de: p(deWhat, deWhy, `Tragen Sie die Zeile ${line} in die Datei /etc/sysctl.d/90-openaudit-review.conf ein.`, 'Laden Sie sie mit dem Befehl aus den Details.'),
});

export const PLAIN: Record<string, Plain> = {
  'OA-W-002': {
    page: 'windows_update',
    en: p('Windows has not been updated for a long time.', 'Updates close known holes. Attackers look for computers where they are still open.', 'Open Windows Update.', 'Click Check for updates and install everything offered.', 'Restart the computer when asked.'),
    de: p('Windows wurde lange nicht aktualisiert.', 'Updates schliessen bekannte Lücken. Angreifer suchen Computer, bei denen sie noch offen sind.', 'Öffnen Sie Windows Update.', 'Klicken Sie auf Nach Updates suchen und installieren Sie alles.', 'Starten Sie den Computer neu, wenn Windows danach fragt.'),
  },
  'OA-W-003': {
    page: 'windows_update',
    en: p('Windows is waiting for a restart.', 'Updates that are already installed only protect you after a restart.', 'Save your work.', 'Open Windows Update and click Restart now, or restart from the Start menu.'),
    de: p('Windows wartet auf einen Neustart.', 'Bereits installierte Updates schützen Sie erst nach einem Neustart.', 'Speichern Sie Ihre Arbeit.', 'Öffnen Sie Windows Update und klicken Sie auf Jetzt neu starten, oder starten Sie über das Startmenü neu.'),
  },
  'OA-W-004': firewallOn('company networks', 'Firmennetze', 'Domain network', 'Domänennetzwerk'),
  'OA-W-005': firewallOn('home and private networks', 'private Netze (zum Beispiel zu Hause)', 'Private network', 'Privates Netzwerk'),
  'OA-W-006': firewallOn('public networks such as hotels and cafés', 'öffentliche Netze (zum Beispiel im Hotel oder Café)', 'Public network', 'Öffentliches Netzwerk'),
  'OA-W-007': firewallIn('company networks', 'Firmennetzen', 'Domain Profile', 'Domänenprofil'),
  'OA-W-008': firewallIn('private networks', 'privaten Netzen', 'Private Profile', 'Privates Profil'),
  'OA-W-009': firewallIn('public networks', 'öffentlichen Netzen', 'Public Profile', 'Öffentliches Profil'),
  'OA-W-010': {
    page: 'virus_protection',
    en: p('The built-in virus protection is not watching.', 'Harmful files are then not stopped when you open them. If you use another antivirus program, check that it is running.', 'Open Windows Security and choose Virus & threat protection.', 'Click Manage settings.', 'Switch Real-time protection on.'),
    de: p('Der eingebaute Virenschutz passt nicht auf.', 'Schädliche Dateien werden dann beim Öffnen nicht gestoppt. Wenn Sie ein anderes Virenschutzprogramm nutzen, prüfen Sie, ob es läuft.', 'Öffnen Sie Windows-Sicherheit und wählen Sie Viren- und Bedrohungsschutz.', 'Klicken Sie auf Einstellungen verwalten.', 'Schalten Sie den Echtzeitschutz ein.'),
  },
  'OA-W-011': {
    page: 'virus_protection',
    en: p('The virus protection is out of date.', 'It only recognises new threats with current data.', 'Open Windows Security and choose Virus & threat protection.', 'Click Protection updates.', 'Click Check for updates.'),
    de: p('Der Virenschutz ist veraltet.', 'Neue Bedrohungen erkennt er nur mit aktuellen Daten.', 'Öffnen Sie Windows-Sicherheit und wählen Sie Viren- und Bedrohungsschutz.', 'Klicken Sie auf Schutzupdates.', 'Klicken Sie auf Nach Updates suchen.'),
  },
  'OA-W-012': {
    page: 'device_encryption',
    en: p('The drive with Windows is not encrypted.', 'If the computer is lost or stolen, anyone can read your files, even without your password.', 'Open Settings > Privacy & security > Device encryption.', 'Switch Device encryption on. If this page is missing, search for BitLocker in the Start menu.', 'Keep the recovery key somewhere safe, not only on this computer.'),
    de: p('Das Laufwerk mit Windows ist nicht verschlüsselt.', 'Geht der Computer verloren oder wird er gestohlen, kann jeder Ihre Dateien lesen, auch ohne Ihr Passwort.', 'Öffnen Sie Einstellungen > Datenschutz und Sicherheit > Geräteverschlüsselung.', 'Schalten Sie die Geräteverschlüsselung ein. Fehlt diese Seite, suchen Sie im Startmenü nach BitLocker.', 'Bewahren Sie den Wiederherstellungsschlüssel sicher auf, nicht nur auf diesem Computer.'),
  },
  'OA-W-013': uac('Windows no longer asks before programs change the system.', 'Windows fragt nicht mehr, bevor Programme das System ändern.', 'A harmful program can then take over the computer without you noticing.', 'Ein schädliches Programm kann den Computer dann unbemerkt übernehmen.', 'Move the slider to the second position from the top, click OK and restart.', 'Schieben Sie den Regler auf die zweite Stufe von oben, klicken Sie auf OK und starten Sie neu.'),
  'OA-W-014': uac('Programs get administrator rights without asking you.', 'Programme erhalten Administratorrechte, ohne Sie zu fragen.', 'A harmful program can then change everything on this computer.', 'Ein schädliches Programm kann dann alles auf diesem Computer ändern.', 'Move the slider to the second position from the top and click OK.', 'Schieben Sie den Regler auf die zweite Stufe von oben und klicken Sie auf OK.'),
  'OA-W-015': uac('The security prompt of Windows is not protected.', 'Die Sicherheitsabfrage von Windows ist nicht geschützt.', 'Other programs could click Yes for you.', 'Andere Programme könnten für Sie auf Ja klicken.', 'Move the slider to the second position from the top, so that the screen goes dark for the prompt, and click OK.', 'Schieben Sie den Regler auf die zweite Stufe von oben, damit der Bildschirm bei der Abfrage dunkel wird, und klicken Sie auf OK.'),
  'OA-W-016': {
    page: 'optional_features',
    en: p('A very old way of sharing files (SMB 1.0) is switched on.', 'Known computer worms have spread through it. Only very old devices still need it.', 'Open Settings > System > Optional features and click More Windows features.', 'Remove the tick at SMB 1.0/CIFS File Sharing Support.', 'Click OK and restart.'),
    de: p('Eine sehr alte Art der Dateifreigabe (SMB 1.0) ist eingeschaltet.', 'Bekannte Computerwürmer haben sich darüber verbreitet. Nur sehr alte Geräte brauchen sie noch.', 'Öffnen Sie Einstellungen > System > Optionale Features und klicken Sie auf Mehr Windows-Features.', 'Entfernen Sie das Häkchen bei Unterstützung für die SMB 1.0/CIFS-Dateifreigabe.', 'Klicken Sie auf OK und starten Sie neu.'),
  },
  'OA-W-018': {
    page: 'remote_desktop',
    en: p('Remote Desktop accepts connections before anyone has signed in.', 'Strangers can then reach the sign-in screen and try to attack it.', 'Open Settings > System > Remote Desktop.', 'If you do not use it, switch Remote Desktop off.', 'Otherwise open the arrow next to it and tick Require devices to use Network Level Authentication to connect.'),
    de: p('Remotedesktop nimmt Verbindungen an, bevor sich jemand angemeldet hat.', 'Fremde erreichen so den Anmeldebildschirm und können ihn angreifen.', 'Öffnen Sie Einstellungen > System > Remotedesktop.', 'Wenn Sie es nicht nutzen, schalten Sie Remotedesktop aus.', 'Sonst öffnen Sie den Pfeil daneben und wählen Sie, dass Geräte die Authentifizierung auf Netzwerkebene verwenden müssen.'),
  },
  'OA-W-019': {
    en: p('The guest account is switched on.', 'Anyone can use this computer without a personal account.', 'Right-click the Start button and open Computer Management.', 'Open Local Users and Groups > Users.', 'Double-click Guest, tick Account is disabled and click OK. Windows Home does not have this page; use the command shown under Details.'),
    de: p('Das Gastkonto ist eingeschaltet.', 'Jeder kann diesen Computer ohne eigenes Konto benutzen.', 'Klicken Sie mit der rechten Maustaste auf Start und öffnen Sie die Computerverwaltung.', 'Öffnen Sie Lokale Benutzer und Gruppen > Benutzer.', 'Doppelklicken Sie auf Gast, wählen Sie Konto ist deaktiviert und klicken Sie auf OK. Bei Windows Home fehlt diese Seite; nehmen Sie den Befehl aus den Details.'),
  },
  'OA-W-020': {
    en: p('The built-in administrator account is switched on.', 'Everyone knows its name, and Windows does not ask before it changes something.', 'Make sure that you have your own account with administrator rights.', 'Right-click the Start button and open Computer Management.', 'Open Local Users and Groups > Users, double-click Administrator, tick Account is disabled and click OK.'),
    de: p('Das eingebaute Administratorkonto ist eingeschaltet.', 'Jeder kennt seinen Namen, und Windows fragt dort vor Änderungen nicht nach.', 'Stellen Sie sicher, dass Sie ein eigenes Konto mit Administratorrechten haben.', 'Klicken Sie mit der rechten Maustaste auf Start und öffnen Sie die Computerverwaltung.', 'Öffnen Sie Lokale Benutzer und Gruppen > Benutzer, doppelklicken Sie auf Administrator, wählen Sie Konto ist deaktiviert und klicken Sie auf OK.'),
  },
  'OA-W-021': {
    page: 'sign_in_options',
    en: p('At least one account may be used without a password.', 'Anyone at this computer could sign in and see everything in that account.', 'Sign in with the account listed under Details.', 'Open Settings > Accounts > Sign-in options.', 'Choose Password and set one.', 'Then run the command shown under Details as administrator, so that Windows always requires a password.'),
    de: p('Mindestens ein Konto lässt sich eventuell ohne Passwort benutzen.', 'Jeder an diesem Computer könnte sich anmelden und alles in diesem Konto sehen.', 'Melden Sie sich mit dem Konto an, das in den Details steht.', 'Öffnen Sie Einstellungen > Konten > Anmeldeoptionen.', 'Wählen Sie Kennwort und legen Sie eines fest.', 'Führen Sie danach den Befehl aus den Details als Administrator aus, damit Windows immer ein Passwort verlangt.'),
  },
  'OA-W-023': {
    en: p('Windows allows short passwords.', 'Short passwords can be guessed quickly.', 'Open the Start menu, type cmd and choose Run as administrator.', 'Run the command shown under Details.', 'Change passwords that are shorter than 12 characters.'),
    de: p('Windows erlaubt kurze Passwörter.', 'Kurze Passwörter sind schnell erraten.', 'Öffnen Sie das Startmenü, tippen Sie cmd und wählen Sie Als Administrator ausführen.', 'Führen Sie den Befehl aus den Details aus.', 'Ändern Sie Passwörter, die kürzer als 12 Zeichen sind.'),
  },
  'OA-W-024': {
    en: p('Windows does not stop someone who keeps guessing passwords.', 'Without a sensible limit, a program can try thousands of passwords.', 'Open the Start menu, type cmd and choose Run as administrator.', 'Run the command shown under Details.'),
    de: p('Windows stoppt niemanden, der immer wieder Passwörter ausprobiert.', 'Ohne sinnvolle Grenze kann ein Programm Tausende Passwörter testen.', 'Öffnen Sie das Startmenü, tippen Sie cmd und wählen Sie Als Administrator ausführen.', 'Führen Sie den Befehl aus den Details aus.'),
  },
  'OA-W-026': {
    page: 'recovery',
    en: p('Secure Boot is switched off.', 'Harmful software could start before Windows and hide from the virus protection.', 'If the drive is encrypted, have your recovery key ready.', 'Open Settings > System > Recovery and click Restart now at Advanced startup.', 'Choose Troubleshoot > Advanced options > UEFI Firmware Settings.', 'Switch Secure Boot on, save and restart.'),
    de: p('Sicherer Start (Secure Boot) ist ausgeschaltet.', 'Schadsoftware könnte vor Windows starten und sich vor dem Virenschutz verstecken.', 'Ist das Laufwerk verschlüsselt, halten Sie den Wiederherstellungsschlüssel bereit.', 'Öffnen Sie Einstellungen > System > Wiederherstellung und klicken Sie bei Erweiterter Start auf Jetzt neu starten.', 'Wählen Sie Problembehandlung > Erweiterte Optionen > UEFI-Firmwareeinstellungen.', 'Schalten Sie Secure Boot ein, speichern Sie und starten Sie neu.'),
  },
  'OA-W-027': {
    en: p('Programs on USB sticks and discs may start by themselves.', 'A prepared USB stick could run harmful software as soon as you plug it in.', 'On Windows Pro: open the Start menu, type gpedit.msc and open it.', 'Open Computer Configuration > Administrative Templates > Windows Components > AutoPlay Policies.', 'Set Turn off Autoplay to Enabled for all drives.'),
    de: p('Programme auf USB-Sticks und Discs starten eventuell von selbst.', 'Ein präparierter USB-Stick könnte beim Einstecken Schadsoftware starten.', 'Bei Windows Pro: Öffnen Sie das Startmenü, tippen Sie gpedit.msc und öffnen Sie es.', 'Öffnen Sie Computerkonfiguration > Administrative Vorlagen > Windows-Komponenten > Richtlinien für die automatische Wiedergabe.', 'Stellen Sie Autoplay deaktivieren für alle Laufwerke auf Aktiviert.'),
  },
  'OA-W-028': {
    page: 'autoplay',
    en: p('Windows opens USB sticks and memory cards by itself.', 'That makes it easy to open something harmful by mistake.', 'Open Settings > Bluetooth & devices > AutoPlay.', 'Switch Use AutoPlay for all media and devices off.'),
    de: p('Windows öffnet USB-Sticks und Speicherkarten von selbst.', 'So öffnet man leicht aus Versehen etwas Schädliches.', 'Öffnen Sie Einstellungen > Bluetooth und Geräte > Automatische Wiedergabe.', 'Schalten Sie die automatische Wiedergabe für alle Medien und Geräte aus.'),
  },
  'OA-L-003': { en: p('Security updates are waiting to be installed.', 'They close known holes that attackers can use until then.', CMD_EN), de: p('Sicherheits-Updates warten auf die Installation.', 'Sie schliessen bekannte Lücken, die Angreifer bis dahin nutzen können.', CMD_DE) },
  'OA-L-004': { en: p('Updates are waiting to be installed.', 'The longer you wait, the harder later security updates become.', CMD_EN), de: p('Updates warten auf die Installation.', 'Je länger Sie warten, desto schwieriger werden spätere Sicherheits-Updates.', CMD_DE) },
  'OA-L-005': { en: p('This computer has not looked for new updates for a while.', 'It may be missing updates without telling you.', CMD_EN), de: p('Dieser Computer hat länger nicht nach neuen Updates gesucht.', 'Es können Updates fehlen, ohne dass Sie es merken.', CMD_DE) },
  'OA-L-006': { en: p('No updates have been installed for a long time.', 'Known holes stay open until updates are installed.', CMD_EN, 'Switch on automatic updates, so that it does not happen again.'), de: p('Es wurden lange keine Updates installiert.', 'Bekannte Lücken bleiben offen, bis Updates installiert sind.', CMD_DE, 'Schalten Sie automatische Updates ein, damit es nicht wieder vorkommt.') },
  'OA-L-007': { en: p('The computer needs a restart.', 'Updates that are already installed only work after a restart.', 'Save your work.', 'Restart the computer.'), de: p('Der Computer braucht einen Neustart.', 'Bereits installierte Updates wirken erst nach einem Neustart.', 'Speichern Sie Ihre Arbeit.', 'Starten Sie den Computer neu.') },
  'OA-L-008': { en: p('Security updates are not installed automatically.', 'Known holes stay open until someone thinks of it.', CMD_EN, 'Answer the question about automatic updates with Yes.'), de: p('Sicherheits-Updates werden nicht automatisch installiert.', 'Bekannte Lücken bleiben offen, bis jemand daran denkt.', CMD_DE, 'Beantworten Sie die Frage nach automatischen Updates mit Ja.') },
  'OA-L-009': { en: p('No firewall is active.', 'Every program that waits for connections can be reached from the network.', 'If you use this computer over the network, allow that service first.', CMD_EN), de: p('Es ist keine Firewall aktiv.', 'Jedes Programm, das auf Verbindungen wartet, ist aus dem Netz erreichbar.', 'Wenn Sie den Computer über das Netz bedienen, erlauben Sie zuerst diesen Dienst.', CMD_DE) },
  'OA-L-010': { en: p('The firewall lets in unknown connections.', 'It should only let in what you have allowed.', 'Allow the services that you need first, for example SSH.', CMD_EN), de: p('Die Firewall lässt unbekannte Verbindungen herein.', 'Sie sollte nur hereinlassen, was Sie erlaubt haben.', 'Erlauben Sie zuerst die Dienste, die Sie brauchen, zum Beispiel SSH.', CMD_DE) },
  'OA-L-011': { en: p('The system drive is not encrypted.', 'If the computer is lost or stolen, anyone can read your files.', 'Make a backup of your files and check it.', 'Choose encryption (LUKS) when you next install the system. Switching it on later is difficult.'), de: p('Das Systemlaufwerk ist nicht verschlüsselt.', 'Geht der Computer verloren oder wird er gestohlen, kann jeder Ihre Dateien lesen.', 'Sichern Sie Ihre Dateien und prüfen Sie die Sicherung.', 'Wählen Sie bei der nächsten Installation die Verschlüsselung (LUKS). Nachträglich ist sie schwierig.') },
  'OA-L-012': sshd('The main administrator (root) can sign in over the network with a password.', 'Der Hauptadministrator (root) kann sich mit Passwort über das Netz anmelden.', 'Attackers constantly try passwords for exactly this account.', 'Angreifer probieren genau für dieses Konto ständig Passwörter aus.', 'PermitRootLogin no', 'Make sure that you can sign in with another account that may use sudo.', 'Stellen Sie sicher, dass Sie sich mit einem anderen Konto anmelden können, das sudo benutzen darf.'),
  'OA-L-013': sshd('Signing in over the network works with just a password.', 'Die Anmeldung über das Netz klappt mit einem blossen Passwort.', 'Passwords can be guessed; a key file cannot.', 'Passwörter lassen sich erraten, eine Schlüsseldatei nicht.', 'PasswordAuthentication no', 'Set up SSH keys for every user and test them.', 'Richten Sie für alle Benutzer SSH-Schlüssel ein und testen Sie sie.'),
  'OA-L-014': sshd('Accounts without a password can sign in over the network.', 'Konten ohne Passwort können sich über das Netz anmelden.', 'Anyone who knows the account name gets in.', 'Wer den Kontonamen kennt, kommt hinein.', 'PermitEmptyPasswords no'),
  'OA-L-015': sshd('Remote sessions may use your screen.', 'Fernsitzungen dürfen Ihren Bildschirm benutzen.', 'A manipulated server could watch or control windows. Most people do not need this.', 'Ein manipulierter Server könnte Fenster mitlesen oder steuern. Die meisten brauchen das nicht.', 'X11Forwarding no'),
  'OA-L-016': sshd('Too many password attempts are allowed per connection.', 'Pro Verbindung sind zu viele Passwortversuche erlaubt.', 'This makes it easier to guess passwords.', 'Das macht es leichter, Passwörter zu erraten.', 'MaxAuthTries 4'),
  'OA-L-018': { en: p('Some users can become administrator without a password.', 'Any program that runs as such a user can then take over the computer unnoticed.', CMD_EN, 'Remove NOPASSWD from the lines that do not need it.'), de: p('Einige Benutzer werden ohne Passwort zum Administrator.', 'Jedes Programm dieser Benutzer kann den Computer dann unbemerkt übernehmen.', CMD_DE, 'Entfernen Sie NOPASSWD aus den Zeilen, die es nicht brauchen.') },
  'OA-L-019': { en: p('Another account has the full rights of the main administrator.', 'This is unusual and can be a sign of a break-in.', 'Look under Details which account it is.', 'Find out who created it and why.', 'Remove the account if nobody needs it. If you cannot explain it, ask a specialist.'), de: p('Ein weiteres Konto hat alle Rechte des Hauptadministrators.', 'Das ist ungewöhnlich und kann auf einen Einbruch hinweisen.', 'Sehen Sie in den Details nach, welches Konto es ist.', 'Finden Sie heraus, wer es angelegt hat und warum.', 'Entfernen Sie das Konto, wenn es niemand braucht. Können Sie es nicht erklären, fragen Sie eine Fachperson.') },
  'OA-L-020': { en: p('An account has no password.', 'Anyone at this computer can sign in with it.', 'Look under Details which account it is.', 'Set a password with sudo passwd and the account name, or lock the account with the command shown there.'), de: p('Ein Konto hat kein Passwort.', 'Jeder an diesem Computer kann sich damit anmelden.', 'Sehen Sie in den Details nach, welches Konto es ist.', 'Legen Sie mit sudo passwd und dem Kontonamen ein Passwort fest, oder sperren Sie das Konto mit dem Befehl dort.') },
  'OA-L-022': { en: p('Passwords of new accounts stay valid for a very long time.', 'A password that someone has found out keeps working.', 'Set PASS_MAX_DAYS to 365 in the file /etc/login.defs.', 'For existing accounts use the command shown under Details.'), de: p('Passwörter neuer Konten bleiben sehr lange gültig.', 'Ein bekannt gewordenes Passwort funktioniert dann weiter.', 'Setzen Sie PASS_MAX_DAYS in der Datei /etc/login.defs auf 365.', 'Für bestehende Konten nehmen Sie den Befehl aus den Details.') },
  'OA-L-024': { en: p('Users are warned too late that their password expires.', 'They can be locked out by surprise.', 'Set PASS_WARN_AGE to 7 in the file /etc/login.defs.'), de: p('Benutzer werden zu spät gewarnt, dass ihr Passwort abläuft.', 'Sie können überraschend ausgesperrt werden.', 'Setzen Sie PASS_WARN_AGE in der Datei /etc/login.defs auf 7.') },
  'OA-L-025': { en: p('Passwords are stored in an outdated way.', 'If someone steals the password file, the passwords are easy to work out.', 'Set ENCRYPT_METHOD to YESCRYPT or SHA512 in the file /etc/login.defs.', 'Change the passwords afterwards; only then are they stored in the new way.'), de: p('Passwörter werden veraltet gespeichert.', 'Stiehlt jemand die Passwortdatei, lassen sich die Passwörter leicht herausfinden.', 'Setzen Sie ENCRYPT_METHOD in der Datei /etc/login.defs auf YESCRYPT oder SHA512.', 'Ändern Sie danach die Passwörter; erst dann werden sie neu gespeichert.') },
  'OA-L-026': { en: p('New files may be changed by other users.', 'Others on this computer could alter your files.', 'Set UMASK to 027 in the file /etc/login.defs.', 'Sign out and in again.'), de: p('Neue Dateien können eventuell von anderen Benutzern geändert werden.', 'Andere an diesem Computer könnten Ihre Dateien verändern.', 'Setzen Sie UMASK in der Datei /etc/login.defs auf 027.', 'Melden Sie sich ab und wieder an.') },
  'OA-L-027': { en: p('Every user can change certain system files.', 'A harmful program could replace parts of the system.', 'Look under Details which files are listed and why they are open.', 'Remove the write permission with the command shown there.'), de: p('Jeder Benutzer kann bestimmte Systemdateien ändern.', 'Ein schädliches Programm könnte Teile des Systems austauschen.', 'Sehen Sie in den Details nach, welche Dateien es sind und warum sie offen sind.', 'Entfernen Sie das Schreibrecht mit dem Befehl dort.') },
  'OA-L-028': { en: p('Unexpected programs run with administrator rights.', 'A mistake in such a program gives an attacker full control. It may also have been planted.', 'Look under Details which programs are listed.', 'Find out which package they belong to with dpkg -S and the path.', 'Take the special right away with the command shown there if it is not needed.'), de: p('Unerwartete Programme laufen mit Administratorrechten.', 'Ein Fehler in so einem Programm gibt Angreifern die volle Kontrolle. Es kann auch eingeschleust sein.', 'Sehen Sie in den Details nach, welche Programme es sind.', 'Finden Sie mit dpkg -S und dem Pfad heraus, zu welchem Paket sie gehören.', 'Entziehen Sie das Sonderrecht mit dem Befehl dort, wenn es nicht nötig ist.') },
  'OA-L-029': mode('/etc/passwd', 'It lists all accounts. Whoever can change it can make themselves administrator.', 'Sie enthält alle Konten. Wer sie ändern kann, macht sich selbst zum Administrator.'),
  'OA-L-030': mode('/etc/shadow', 'It holds the protected passwords of all accounts.', 'Sie enthält die geschützten Passwörter aller Konten.'),
  'OA-L-031': mode('/etc/sudoers', 'It decides who may become administrator.', 'Sie legt fest, wer Administrator werden darf.'),
  'OA-L-032': mode('/etc/ssh/sshd_config', 'It decides who may sign in over the network.', 'Sie legt fest, wer sich über das Netz anmelden darf.'),
  'OA-L-033': mode('/etc/crontab', 'It holds tasks that run with administrator rights.', 'Sie enthält Aufgaben, die mit Administratorrechten laufen.'),
  'OA-L-034': sysctl('A basic protection against break-ins through program errors is not fully on.', 'Ein Grundschutz gegen Einbrüche über Programmfehler ist nicht ganz eingeschaltet.', 'With it, programs lie at random places in memory, which makes attacks much harder.', 'Damit liegen Programme an zufälligen Stellen im Speicher, was Angriffe viel schwerer macht.', 'kernel.randomize_va_space = 2'),
  'OA-L-035': sysctl('The system reveals internal memory addresses.', 'Das System verrät interne Speicheradressen.', 'They help attackers to get administrator rights.', 'Sie helfen Angreifern, Administratorrechte zu bekommen.', 'kernel.kptr_restrict = 1'),
  'OA-L-036': sysctl('Every user can read the internal system log.', 'Jeder Benutzer kann das interne Systemprotokoll lesen.', 'It can contain details that help an attacker.', 'Es kann Einzelheiten enthalten, die einem Angreifer helfen.', 'kernel.dmesg_restrict = 1'),
  'OA-L-037': sysctl('A protection against tricks with file links is off.', 'Ein Schutz gegen Tricks mit Datei-Verknüpfungen ist aus.', 'Another user could make a system program change the wrong file.', 'Ein anderer Benutzer könnte ein Systemprogramm dazu bringen, die falsche Datei zu ändern.', 'fs.protected_symlinks = 1'),
  'OA-L-038': sysctl('Users can create links to files that belong to others.', 'Benutzer können Verknüpfungen auf fremde Dateien anlegen.', 'This can be used to get around permissions.', 'Damit lassen sich Berechtigungen umgehen.', 'fs.protected_hardlinks = 1'),
  'OA-L-039': sysctl('This computer passes on network traffic like a router.', 'Dieser Computer leitet Netzwerkverkehr weiter wie ein Router.', 'That is only useful for routers, VPNs, containers and virtual machines. If you use none of these, switch it off.', 'Das ist nur für Router, VPN, Container und virtuelle Maschinen sinnvoll. Nutzen Sie nichts davon, schalten Sie es aus.', 'net.ipv4.ip_forward = 0'),
  'OA-L-040': sysctl('Other devices can redirect the traffic of this computer.', 'Andere Geräte können den Verkehr dieses Computers umleiten.', 'Someone on the same network could read along.', 'Jemand im gleichen Netz könnte mitlesen.', 'net.ipv4.conf.all.accept_redirects = 0'),
  'OA-L-041': sysctl('A protection against overload from the network is off.', 'Ein Schutz gegen Überlastung aus dem Netz ist aus.', 'Someone could make the computer unreachable with many half-open connections.', 'Jemand könnte den Computer mit vielen halboffenen Verbindungen lahmlegen.', 'net.ipv4.tcp_syncookies = 1'),
  'OA-L-042': { en: p('Programs are not kept within limits (AppArmor or SELinux is off).', 'If one program is taken over, it can do more damage.', 'On Debian, Ubuntu and SUSE: install and enable AppArmor.', 'On Fedora and Red Hat: set SELINUX=enforcing in the file /etc/selinux/config.', 'Restart the computer.'), de: p('Programme werden nicht eingeschränkt (AppArmor oder SELinux ist aus).', 'Wird ein Programm übernommen, kann es mehr Schaden anrichten.', 'Bei Debian, Ubuntu und SUSE: Installieren und aktivieren Sie AppArmor.', 'Bei Fedora und Red Hat: Setzen Sie SELINUX=enforcing in der Datei /etc/selinux/config.', 'Starten Sie den Computer neu.') },
  'OA-L-043': { en: p('Secure Boot is switched off.', 'Harmful software could start before the system and stay hidden.', 'Restart the computer and open the firmware settings (often with F2 or Del).', 'Switch Secure Boot on, save and restart.'), de: p('Sicherer Start (Secure Boot) ist ausgeschaltet.', 'Schadsoftware könnte vor dem System starten und verborgen bleiben.', 'Starten Sie den Computer neu und öffnen Sie die Firmware-Einstellungen (oft mit F2 oder Entf).', 'Schalten Sie Secure Boot ein, speichern Sie und starten Sie neu.') },
};

const THRESHOLDS = new Set(['gte', 'lte', 'range', 'subset_of', 'max_count', 'max_age_days', 'mode_max']);

export function plainFor(f: Finding, builtin: Rule[]): Plain | null {
  const r = builtin.find((x) => x.id === f.rule);
  if (!r || r.check !== f.check || r.op !== f.op) return null;
  if (!THRESHOLDS.has(f.op) && JSON.stringify(r.expected ?? null) !== JSON.stringify(f.expected ?? null)) return null;
  return Object.hasOwn(PLAIN, f.rule) ? PLAIN[f.rule] : null;
}

export const plainText = (p: Plain, lang: Lang) => p[lang];
