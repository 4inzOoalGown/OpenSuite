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

- Name: `OpenRecover.exe` im Ordner `OpenRecover` (portabel, Sitzungen in `OpenRecover/Daten`), als ZIP `OpenRecover-<version>-win-x64.zip`. Unsigniert: Windows SmartScreen warnt beim ersten Start („Weitere Informationen“ > „Trotzdem ausführen“), steht auch in `LIESMICH.txt`.
- Bauen: `npm run dist:recover` (vite build, dann `scripts/make-recover.mjs` mit eigener electron-builder-Konfiguration `build/exe-recover.json`). Ausser einer Zeile in package.json keine Änderung an gemeinsamen Dateien; `electron/main.cjs` ist unverändert.
- Direktstart: Die exe heisst OpenRecover, also öffnet sie über die Namensregel von `--solo` (kommt aus main) direkt die Datenrettung. Solange dieser Zweig main mit `--solo` noch nicht enthält, öffnet die exe die Suite-Übersicht.
- Admin-Helfer: liegt ausserhalb des asar (`resources/app.asar.unpacked/electron/recover-helper.cjs`) und wird mit `OpenRecover.exe` selbst gestartet (ELECTRON_RUN_AS_NODE), funktioniert also ohne OpenSuite.
- CI: `.github/workflows/recover-exe.yml` baut auf `windows-latest`, startet die fertige exe und prüft sie (siehe unten), lädt den Ordner als Artefakt `OpenRecover-win-x64` hoch. Download: GitHub > Actions > „OpenRecover.exe“ > letzter Lauf > Artifacts. Release nur als Entwurf beim manuellen Start mit „entwurf“; veröffentlichen tut der Nutzer selbst.
- Auf Windows wirklich getestet (im CI-Runner, mit der fertigen exe): ERGEBNIS_EXE

## 3. Angefangen, aber nicht fertig

- Windows und macOS: Laufwerksliste, Admin-Helfer und SMART sind geschrieben, aber nur mit nachgebildeten Systemausgaben getestet, nicht an echten Geräten.

## 4. Fehlt noch / nächste Schritte

1. Auf echtem Windows-PC und Mac ausprobieren: Laufwerke auflisten, Adminrechte anfordern, Abbild und USB-Stick durchsuchen, auf anderes Laufwerk retten.
2. Installationspakete für macOS und Linux (das Portable-Paket ist nur für Windows).
3. Weitere Dateisysteme (APFS, HFS+, ReFS) und RAID/LVM; bisher findet dort nur die Tiefensuche etwas.

## 5. Bekannte Probleme / offene Fragen

- Die interne SSD von Macs mit Apple-Chip oder T2-Chip ist immer hardwareverschlüsselt; ein Rohscan findet dort praktisch nichts. Die App weist darauf hin.
- Unter macOS kann zusätzlich „Festplattenvollzugriff“ für OpenSuite nötig sein (ungetestet).
- Frage an den Nutzer: Soll der Zweig nach einem Test auf echter Hardware nach main, oder schon vorher?

## 6. Zweig und CI

- Zweig: `feature/openrecover`. Die frühere andere OpenRecover-Version ist per Merge ersetzt; ihre Commits stehen noch in der Geschichte, ihre Dateien nicht.
- Letzter Commit vor diesem Eintrag: `c0def37` (Recover-Tests: Pfade auch unter Windows).
- CI (`.github/workflows/recover.yml`, Linux, Windows, macOS): für `c0def37` Linux grün (108 + 62), Windows grün (108 + 59, drei Shell-Tests werden dort übersprungen); macOS lief nicht, weil GitHub keinen Mac-Runner bereitgestellt hat (ein Lauf davor war auf macOS grün).
- Bereit für main: aus Code-Sicht ja; vorher wäre ein kurzer Test auf echter Windows- und Mac-Hardware gut.
- `feature/openrecover-engine` wird nicht mehr gebraucht: alle Commits stecken auch in `feature/openrecover`. Löschen ging von hier aus nicht (Verbindung abgebrochen), bitte auf GitHub löschen.
