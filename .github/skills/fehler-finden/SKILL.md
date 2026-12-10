---
name: fehler-finden
description: Fehler, Absturz oder falsches Verhalten finden und beheben. Verwenden bei "geht nicht", "Fehler", "stürzt ab", "weisses Fenster", "startet nicht", "hängt", Fehlermeldung oder Stacktrace.
---

# Fehler finden und beheben

## Vorgehen
1. **Nachstellen.** Genau herausfinden, wann es passiert: Browser oder Desktop-App, Entwicklerversion oder portable EXE, welche Datei, welcher Klick. Ohne Nachstellen keine Vermutungen als Lösung verkaufen.
2. **Meldung lesen.** Ganze Fehlermeldung und Stacktrace. In der Desktop-App: DevTools (`npm run app:dev`) für den Renderer, Terminal für den Hauptprozess.
3. **Eingrenzen.** Letzte Änderungen ansehen (`git log -p -5 -- <datei>`), Eingabe verkleinern, bis der Fehler am kleinsten Fall auftritt.
4. **Ursache beheben**, nicht das Symptom verstecken. Kein leeres `catch {}`, das den Fehler schluckt, ausser es ist wirklich egal (dann ein kurzes Etikett dazu).
5. **Prüfen** mit Skill `pruefen`. Wenn möglich einen Selbsttest-Fall ergänzen, der den Fehler vorher gezeigt hätte.

## Häufige Ursachen in diesem Projekt
- **Weisses Fenster / Modul lädt nicht:** Fehler beim `lazy(() => import(...))`, falscher Pfad oder Laufzeitfehler beim Rendern. Konsole im Renderer ansehen.
- **`desktop` ist `undefined`:** Code läuft im Browser oder die Methode fehlt in `electron/preload.cjs`.
- **IPC-Fehler "No handler registered":** Kanal in `ipcMain.handle` fehlt, Tippfehler im Kanalnamen oder die `.cjs`-Datei ist in `main.cjs` nicht registriert.
- **Windows-Pfade:** Leerzeichen, Umlaute, Pfade über 260 Zeichen, Netzlaufwerke, USB-Stick mit FAT32 (Dateien > 4 GB, keine Sonderzeichen). Externe Programme (ffmpeg, whisper) nicht mit solchen Pfaden füttern: kurze Temp-Kopie.
- **Virenscanner sperrt Dateien:** `fs.rmSync` mit `maxRetries`, kopieren statt umbenennen.
- **Nur in der portablen Version:** Ressourcen fehlen im Paket (electron-builder `files`/`extraResources`), schreibgeschützter Ordner, `app.isPackaged` verhält sich anders.
- **Nur im Browser (GitHub Pages):** Pfade ohne `base`, Node-Module im Renderer, WASM-Dateien nicht im `public/`.
- **Speicher:** Grosse Dateien komplett in den Speicher gelesen; Streams oder Teilstücke verwenden.

## Antwort an mich
Kurz: was die Ursache war, was geändert wurde, wie es geprüft wurde. Keine langen Erklärungen im Code.
