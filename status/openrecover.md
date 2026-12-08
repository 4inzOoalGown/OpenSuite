# OpenRecover – Stand

## 1. Ziel

Datenrettung in OpenSuite: gelöschte Dateien und verlorene Partitionen auf Festplatten, SSDs, USB-Sticks, Speicherkarten und Abbildern finden und auf einen anderen Datenträger retten. Die Quelle wird dabei nur gelesen.

## 2. Fertig und getestet

- Engine (`src/modules/recover/engine/`, TypeScript, läuft im Web Worker): NTFS, FAT12/16/32, exFAT, ext2/3/4, GPT/MBR, verlorene Partitionen, zerstörter NTFS-Bootsektor über die Sicherungskopie, Tiefensuche nach rund 30 Dateitypen mit Strukturprüfung, Zustand je Datei (intakt, teilweise, beschädigt, ungeprüft), Sitzungen zum Anhalten und Fortsetzen.
- Desktop-Backend (`electron/recover*.cjs`): nur lesender Zugriff, Admin-Helfer nur für Lesen (Windows UAC, Linux pkexec, macOS osascript), Laufwerksliste und SMART, Ziel muss auf einem anderen physischen Datenträger liegen, freier Platz wird geprüft, nichts wird überschrieben, Kontrolllesen mit SHA-256, Bericht als HTML/CSV/JSON, Abbild mit Fehlerkarte.
- Oberfläche (`src/modules/recover/`): Quellenwahl, Übersicht, Fundliste mit Filtern, Vorschau (Bild, Video, Audio, PDF, Text, Hex), Rettung. Im Browser nur Abbilder, Rettung als Download oder ZIP.
- Tests: `npm run test:recover`, 170 Prüfungen (108 Engine, 62 Backend) an Abbildern, die mit den echten Linux-Treibern erzeugt wurden; jede gerettete Testdatei ist bitgleich mit dem Original. Dazu ein Fall im Selbsttest und ein Electron-Durchlauf unter Linux.
- Doku in allen vier READMEs.

## Eigenes Programm: OpenRecover.exe

- Paket: `OpenRecover-<version>-windows-x64-portable.zip`, darin oben `OpenRecover.exe` (kein Unterordner) und `LIESMICH.txt`, daneben im Release `SHA256SUMS.txt` (`<sha256>  <dateiname>`). Unsigniert: SmartScreen warnt beim ersten Start („Weitere Informationen“ > „Trotzdem ausführen“), steht in LIESMICH und in den Release-Notizen.
- Version und Tag: eigene Zählung `0.1.<Laufnummer des Workflows>`, Tag `openrecover-v<version>` (kollidiert nicht mit OpenSuite-Tags). Es gibt immer genau einen Entwurf; jeder neue Stand benennt ihn auf die höhere Version um und ersetzt ZIP und Prüfsummen. Veröffentlicht wird nichts.
- Download: GitHub > Releases > Entwurf „OpenRecover 0.1.x (Windows)“ (sichtbar für Berechtigte), zusätzlich als Actions-Artefakt `OpenRecover-win-x64`. Aktuell: `openrecover-v0.1.2` aus `43e2fd8`.
- Daten: Das Paket enthält keinen `Daten`-Ordner. OpenRecover legt `Daten\` beim ersten Start neben der exe an (Sitzungen, Einstellungen); ist der Ordner nicht beschreibbar, nimmt es das Benutzerprofil. Berichte landen im gewählten Zielordner. Ein Update ersetzt nur die Programmdateien.
- Bauen: `npm run dist:recover` (vite build, dann `scripts/make-recover.mjs` mit eigener electron-builder-Konfiguration `build/exe-recover.json`). Ausser einer Zeile in package.json keine Änderung an gemeinsamen Dateien; `electron/main.cjs` ist unverändert.
- Direktstart: Die exe heisst `OpenRecover.exe`, öffnet also über die Namensregel von `--solo` direkt `recover`. Diese Regel ist noch nicht in diesem Zweig: Bis main mit `--solo` hier hineingeführt ist, öffnet die exe die Suite-Übersicht (im Test so gesehen).
- Admin-Helfer: liegt ausserhalb des asar (`resources/app.asar.unpacked/electron/recover-helper.cjs`) und wird mit `OpenRecover.exe` selbst gestartet (ELECTRON_RUN_AS_NODE), braucht also OpenSuite nicht.
- CI: `.github/workflows/recover-exe.yml` auf `windows-latest`, bei Push auf diesen Zweig (nur bei Änderungen an Recover-Dateien) oder von Hand.
- Auf Windows wirklich getestet (CI-Runner Windows Server 2025, fertige `OpenRecover.exe`, 11 Prüfungen grün): Fenster startet; Laufwerksliste über PowerShell mit beiden echten NVMe-Platten, C: richtig als Systemlaufwerk; Abbild mit gelöschter Partitionstabelle über die Oberfläche geöffnet, Partition gefunden, Schnellsuche, `plan.pdf` bitgleich gerettet, Bericht geschrieben, Abbild unverändert; `\\.\PhysicalDrive0` nur lesend geöffnet und Sektor 0 gelesen (dabei einen Windows-Fehler gefunden und behoben); Ziel auf derselben Platte abgelehnt, Ziel D: erlaubt; SMART-Werte gelesen.
- Auf Windows NICHT getestet: die UAC-Abfrage und der Start des Admin-Helfers (der Runner läuft schon als Administrator), echte USB-Sticks und Festplatten mit gelöschten Daten, Windows 10/11 auf einem normalen PC, SmartScreen.

## 3. Angefangen, aber nicht fertig

- Windows: Laufwerksliste, Lesen, Zielprüfung und SMART im CI-Runner an echten Platten geprüft; UAC-Abfrage und Admin-Helfer noch nicht.
- macOS: Laufwerksliste, Admin-Helfer und SMART nur mit nachgebildeten Systemausgaben getestet.

## 4. Fehlt noch / nächste Schritte

1. main mit `--solo` in diesen Zweig holen, damit OpenRecover.exe direkt die Datenrettung öffnet.
2. Auf echtem Windows-PC und Mac ausprobieren: Laufwerke auflisten, Adminrechte anfordern, Abbild und USB-Stick durchsuchen, auf anderes Laufwerk retten.
3. Pakete für macOS und Linux (OpenRecover.exe gibt es nur für Windows).
4. Weitere Dateisysteme (APFS, HFS+, ReFS) und RAID/LVM; bisher findet dort nur die Tiefensuche etwas.

## 5. Bekannte Probleme / offene Fragen

- Die interne SSD von Macs mit Apple-Chip oder T2-Chip ist immer hardwareverschlüsselt; ein Rohscan findet dort praktisch nichts. Die App weist darauf hin.
- Unter macOS kann zusätzlich „Festplattenvollzugriff“ für OpenSuite nötig sein (ungetestet).
- Frage an den Nutzer: Soll der Zweig nach einem Test auf echter Hardware nach main, oder schon vorher?

## 6. Zweig und CI

- Zweig: `feature/openrecover`. Die frühere andere OpenRecover-Version ist per Merge ersetzt; ihre Commits stehen noch in der Geschichte, ihre Dateien nicht.
- Letzter Code-Commit vor diesem Eintrag: `43e2fd8` (OpenRecover.exe: Laufwerke unter Windows öffnen, Release-Entwurf mit Prüfsumme).
- CI: `recover-exe.yml` grün für `43e2fd8`. `recover.yml` (Linux, Windows, macOS) grün für `8fef757` (Linux 108 + 62, Windows 108 + 59, drei Shell-Tests werden dort übersprungen); der Lauf für `43e2fd8` wartete beim Schreiben noch auf einen Runner.
- Bereit für main: aus Code-Sicht ja; vorher wäre ein kurzer Test auf echter Windows- und Mac-Hardware gut.
- `feature/openrecover-engine` wird nicht mehr gebraucht: alle Commits stecken auch in `feature/openrecover`. Löschen ging von hier aus nicht (Verbindung abgebrochen), bitte auf GitHub löschen.
