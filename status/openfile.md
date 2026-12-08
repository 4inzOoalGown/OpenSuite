# OpenFile – Stand

## Ziel
Ein Dateimanager in OpenSuite, der den Windows-Explorer ersetzt: zwei Bereiche mit Tabs, Vorschau, Werkzeuge und Netzwerkzugriff (SMB, WebDAV, SFTP), auch bei Ordnern mit über 100 000 Einträgen flüssig.

## Fertig und getestet
- Zwei Bereiche mit Tabs, Lesezeichen, Verlauf, Suche, Filter, Sortierung; virtuelle Listen (100 000 Einträge in rund 1 s, rund 35 DOM-Zeilen)
- Kopieren/Verschieben im Hintergrund mit Warteschlange, Konfliktregeln, Wiederholen, Rückgängig; Papierkorb
- Vorschau für Bilder, Text, Markdown, PDF, docx, Code; Audio/Video werden gestreamt statt ganz gelesen
- Werkzeuge: Mehrfach-Umbenennen, Prüfsummen (auch SFV), Duplikate, Ordner- und Dateivergleich, Belegungskarte, Archive (zip/tar/7z)
- Netzwerk: SMB, WebDAV, SFTP; Zugangsdaten im gemeinsamen Tresor, Schlüssel nur als nicht exportierbarer CryptoKey im Speicher (gilt jetzt auch für NAS & Daten)
- Abgesichertes IPC (Methoden-Whitelist, Absenderprüfung), Worker für lange Aufgaben
- Tests: tsc sauber, Backend 17/17, Logik + Tresor 8/8, Electron-e2e 22 Schritte grün, Vite-Build sauber
- Doku: docs/openfile.md

## Eigene Exe (Windows)
- Paket: `OpenFile-Portable-<Version>.zip` mit Ordner `OpenFile`: `OpenFile.exe` (kleine Starter-Exe), `app\` (OpenSuite-Programmdateien), `LIESMICH.txt`, `DRITTANBIETER.txt`. Daten landen in `OpenFile\Daten`.
- `OpenFile.exe` startet `app\OpenSuite.exe --solo=filemanager --data-dir=<Ordner>\Daten`. Unsigniert, Hinweis auf die SmartScreen-Warnung steht in LIESMICH.txt.
- Gebaut mit eigener Konfiguration `build/exe-filemanager.json` (ohne Fremdprogramme aus vendor/ und programs/, ohne ffmpeg) und `build/exe-filemanager/pack.mjs` (Starter-Exe mit csc, ZIP). package.json unverändert.
- Workflow `.github/workflows/exe-filemanager.yml` auf windows-latest: läuft bei Änderungen an diesen Dateien auf feature/openfile und main; Download als Artefakt „OpenFile-Portable“ im jeweiligen Lauf unter Actions (30 Tage). Von Hand gestartet mit „draft“ hängt er das ZIP an ein Entwurf-Release `openfile-v<Version>` (nie veröffentlicht, nicht als neueste Version markiert). Von Hand starten lässt er sich erst, wenn die Workflow-Datei in main ist.
- Auf Windows getestet (nur in der CI): Build, Starter-Exe kompiliert, ZIP 159 MB, `OpenSuite.exe --report` startet und nutzt den Daten-Ordner, OpenFile ist in der Programmliste. Von Hand auf einem echten PC noch nicht getestet.

## Angefangen, aber nicht fertig
- Der Solo-Start (`--solo=filemanager`) kommt aus main. Bis main mit dieser Änderung in feature/openfile gemergt ist, öffnet das Paket noch die normale OpenSuite-Übersicht.

## Fehlt noch / nächste Schritte
1. main mit dem Solo-Start mergen, Paket neu bauen und auf einem PC doppelklicken
2. Test unter echtem Windows (Laufwerke, UNC-Pfade, Groß-/Kleinschreibung, Papierkorb)
3. Ordner beobachten und Ansicht automatisch aktualisieren
4. Ziehen aus OpenFile in den Explorer bzw. andere Programme
5. Dateien direkt an andere OpenSuite-Programme übergeben
6. Kopieren direkt von Server zu Server; Vorschau auf dem NAS ohne Herunterladen
7. Dateien zu vorhandenen Archiven hinzufügen, verschlüsselte ZIPs
8. Prüfsummen-Tabelle ebenfalls virtuell

## Bekannte Probleme / offene Fragen
- Der Selbsttest meldet „Unbekanntes Programm: lux“ (war schon vor OpenFile so).
- Gemeinsame Dateien, die angefasst wurden (beim Zusammenführen auf Konflikte achten): src/suite/modules.tsx, src/suite/settings.ts, electron/storage.cjs, src/modules/storage/vault.ts, src/modules/storage/StorageModule.tsx, README.md. package.json unverändert.
- Wird ein OpenFile-Release veröffentlicht, darf es nicht „Latest“ sein, sonst sieht der OpenSuite-Updater es statt des OpenSuite-Releases.
- Der eingebaute Updater ersetzt `app\` durch das volle OpenSuite; OpenFile.exe startet danach weiter nur OpenFile.
- Frage an den Nutzer: soll OpenFile auf Wunsch als Standard-Dateimanager von Windows eingetragen werden?

## Zweig und Stand
- Zweig: feature/openfile
- Letzter Commit vor dieser Fassung: 5dd4a9c (OpenFile als eigene Exe)
- CI: OpenFile-Exe grün (Windows-Build mit Starttest); keine Test-CI für die Unit-/e2e-Tests, die laufen lokal
- Bereit für main: aus meiner Sicht ja, nach einem kurzen Test unter Windows
