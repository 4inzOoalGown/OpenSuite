---
name: pruefen
description: Prüfen, ob eine Änderung wirklich funktioniert, bevor sie als fertig gilt. Verwenden nach jeder Code-Änderung und bei "testen", "läuft es?", "prüfen", "Selbsttest", "geht das kaputt?".
---

# Prüfen, bevor "fertig" gesagt wird

## Immer
```bash
npm run typecheck
npm run build
```
Beides muss ohne Fehler durchlaufen. Warnungen lesen, nicht ignorieren, wenn sie die geänderten Dateien betreffen.

## Je nach Änderung
| Geändert | Zusätzlich |
|---|---|
| Umwandlung (`src/modules/convert/`) | Browser-Selbsttest: `npm run dev`, dann in der Konsole `(await import('/tests/selftest.ts')).run()` |
| Desktop-Teil (`electron/`) | `npm test` (baut und startet `electron . --selftest`), Ergebnis auf der Konsole lesen |
| Oberfläche | `npm run dev`, Modul öffnen, hell und dunkel, schmales Fenster, leere Eingabe, falsche Eingabe |
| Portable Version | `npm run dist`, dann `release/OpenSuite/OpenSuite.exe` starten und prüfen, dass Daten in `Daten/` landen |
| Web-Version | `npx vite build` ohne Electron muss gehen (so baut GitHub Pages) |

Fehlen Testdateien: `npm run fixtures` erzeugt sie.

Copilot im Browser arbeitet auf Linux ohne Bildschirm: Electron dort mit `xvfb-run npm test` starten. Was nur unter Windows geht (portable EXE, Windows-Pfade, PowerShell), als "nicht geprüft" melden.

## Neue Tests
- Neue Umwandlung oder Formatfunktion: Fall in `tests/selftest.ts` ergänzen (Ergebnis an den ersten Bytes prüfen, wie die bestehenden `magicOk`-Fälle).
- Neue Desktop-Funktion: Fall in `electron/selftest.cjs`.
- Kleine Testdateien nach `tests/fixtures/`; grosse (IFC, STEP, DWG) sind in `.gitignore` und werden erzeugt oder lokal gehalten.

## Ehrlich berichten
Am Schluss kurz auflisten:
- was ausgeführt wurde und mit welchem Ergebnis,
- was nicht geprüft werden konnte (z. B. nur unter Windows, braucht Hardware, KNX, NAS) und warum.

Nie "funktioniert" schreiben, wenn es nicht ausgeführt wurde.
