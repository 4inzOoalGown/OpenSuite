---
name: sicherheit
description: Code auf Sicherheitsprobleme prüfen - Electron, IPC, Passwörter, Downloads, externe Programme, Abhängigkeiten. Verwenden bei "Sicherheit", "sicher?", "Passwort speichern", "Zugangsdaten", "npm audit", vor einem Release oder wenn neue IPC-Kanäle oder Netzwerkfunktionen dazukommen.
---

# Sicherheits-Check

Ergebnis als Liste: Problem, Datei:Zeile, wie schlimm (hoch/mittel/klein), Vorschlag. Erst berichten, dann nach Zustimmung beheben.

## Electron
- Alle `BrowserWindow`: `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`. Kein `webSecurity: false`.
- `preload.cjs` gibt nur einzelne Funktionen frei, nie `ipcRenderer`, `require`, `fs`, `child_process`.
- `ipcMain.handle`: Argumente prüfen (Typ, erlaubte Werte). Pfade aus dem Renderer nicht blind lesen, schreiben oder löschen.
- `shell.openExternal` nur mit `https:`/`http:`, `shell.openPath` nur mit Pfaden, die die App selbst kennt.
- Fremde Inhalte (HTML aus Dateien, Markdown, SVG) bereinigt anzeigen oder in einem Fenster mit `javascript: false`.

## Externe Programme
- `execFile`/`spawn` mit Argument-Array. Kein `exec` mit Benutzereingabe im String, kein `shell: true` damit.
- PowerShell-Skripte: Werte als Parameter übergeben, nicht in den Skripttext einsetzen.

## Zugangsdaten (NAS, WebDAV, SMB, WLAN)
- Passwörter nie in `localStorage`, Einstellungen, Backups oder Logs. Wenn speichern gewünscht: `safeStorage` von Electron.
- Keine Zugangsdaten in Fehlermeldungen oder `console.log`.
- `insecure` (TLS-Prüfung aus) nur auf ausdrücklichen Wunsch und sichtbar markiert.

## Downloads und Updates
- Nur über HTTPS, Timeout setzen, Grösse prüfen.
- Heruntergeladene Modelle/Werkzeuge: Prüfsumme (SHA-256) vergleichen, wenn bekannt.
- ZIP entpacken: keine Pfade mit `..` oder absoluten Pfaden zulassen (Zip-Slip).

## Repo
- Keine Tokens, Passwörter, `.env`, privaten E-Mails im Code oder Verlauf (`git log -p | grep -iE "token|passw|secret"`).
- `npm audit --omit=dev` ansehen; nur echte Probleme melden, nicht jede Warnung.
- Abhängigkeiten von fremden URLs (z. B. `xlsx` vom CDN) bewusst halten und Version festnageln.
