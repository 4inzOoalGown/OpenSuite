---
name: release
description: Neue Version veröffentlichen, portable ZIP bauen, GitHub Release mit Änderungen schreiben, Versionsnummer erhöhen. Verwenden bei "Release", "neue Version", "veröffentlichen", "Update rausgeben", "Portable bauen", "EXE bauen".
---

# Neue Version veröffentlichen

## 1. Version festlegen
- `version` in `package.json` erhöhen (`0.9.0` → `0.9.1` für Fehlerbehebungen, `0.10.0` für neue Funktionen).
- Den Updater nicht brechen: Tag heisst `v<version>`, die ZIP muss `OpenSuite-Portable-<version>.zip` heissen (sucht `electron/update.cjs` mit `^OpenSuite-Portable-.*\.zip$`).

## 2. Prüfen
Skill `pruefen` komplett, inklusive `npm test`.

## 3. Bauen (unter Windows)
```bash
npm ci
npm run dist
```
Ergebnis: `release/OpenSuite/` und die ZIP. `release/OpenSuite/OpenSuite.exe` einmal starten. `electron-builder --win` braucht Windows: ohne Windows-PC über einen GitHub-Actions-Job mit `runs-on: windows-latest` bauen und die ZIP als Release-Datei hochladen.

## 4. Texte
- README.md: Abschnitt "Neu in <version>" oben einfügen oder ergänzen, kurze Punkte aus Nutzersicht ("Netzwerk: Geräte zeigen jetzt den Hersteller"). Ältere "Neu in"-Abschnitte kürzen.
- LIESMICH-Text in `scripts/make-portable.mjs` anpassen, falls neue Programme dazukamen.
- Danach Skill `readme-sprachen`.

## 5. Commit, Tag, Release
```bash
git commit -am "Version 0.9.1"
git tag v0.9.1
git push && git push --tags
```
Release auf GitHub (`gh release create v0.9.1 release/OpenSuite-Portable-0.9.1.zip --title "OpenSuite 0.9.1" --notes-file notes.md`).
Release-Text: dieselben Punkte wie "Neu in", auf Deutsch, ohne KI-Floskeln. Die Notizen zeigt der Updater in der App an.

Erst taggen und veröffentlichen, wenn ich zugestimmt habe. Ein veröffentlichtes Release erreicht alle Nutzer über den Updater.

## 6. Web-Version
Push auf `main` baut die Browser-Version automatisch (`.github/workflows/pages.yml`). Danach kurz die GitHub-Pages-Seite öffnen.
