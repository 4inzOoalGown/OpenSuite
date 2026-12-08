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

## Angefangen, aber nicht fertig
- Nichts Größeres offen.

## Fehlt noch / nächste Schritte
1. Test unter echtem Windows (Laufwerke, UNC-Pfade, Groß-/Kleinschreibung, Papierkorb)
2. Ordner beobachten und Ansicht automatisch aktualisieren
3. Ziehen aus OpenFile in den Explorer bzw. andere Programme
4. Dateien direkt an andere OpenSuite-Programme übergeben
5. Kopieren direkt von Server zu Server; Vorschau auf dem NAS ohne Herunterladen
6. Dateien zu vorhandenen Archiven hinzufügen, verschlüsselte ZIPs
7. Prüfsummen-Tabelle ebenfalls virtuell

## Bekannte Probleme / offene Fragen
- Der Selbsttest meldet „Unbekanntes Programm: lux“ (war schon vor OpenFile so).
- Gemeinsame Dateien, die angefasst wurden (beim Zusammenführen auf Konflikte achten): src/suite/modules.tsx, src/suite/settings.ts, electron/storage.cjs, src/modules/storage/vault.ts, src/modules/storage/StorageModule.tsx, README.md. package.json unverändert.
- Frage an den Nutzer: soll OpenFile auf Wunsch als Standard-Dateimanager von Windows eingetragen werden?

## Zweig und Stand
- Zweig: feature/openfile
- Letzter Commit vor dieser Datei: 333cfbc
- CI: nur pages.yml, keine Test-CI; Tests laufen lokal
- Bereit für main: aus meiner Sicht ja, nach einem kurzen Test unter Windows
