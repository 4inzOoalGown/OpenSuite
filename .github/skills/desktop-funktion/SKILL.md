---
name: desktop-funktion
description: Neue Funktion der Electron-Desktop-App einbauen, die Node, Dateisystem, Netzwerk oder externe Programme (ffmpeg, whisper, PowerShell) braucht. Verwenden bei IPC, ipcMain, preload, window.opensuite, "nur in der Desktop-App", "Programm starten", "Datei auf dem Stick speichern".
---

# Desktop-Funktion über IPC

Der Renderer (React) hat keinen Node-Zugriff (`contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`). Das bleibt so. Jede Desktop-Funktion braucht vier Stellen:

## 1. Hauptprozess: `electron/<bereich>.cjs`
```js
module.exports = function register(ipcMain, { app }) {
  ipcMain.handle('bereich-aktion', async (e, arg) => {
    // Eingaben prüfen
    return ergebnis;
  });
};
```
- Passt es zu einer bestehenden Datei (`net.cjs`, `system.cjs`, `backup.cjs`, …), dort ergänzen.
- Neue Datei in `electron/main.cjs` registrieren: `require('./<bereich>.cjs')(ipcMain, { app });`
- Kanalnamen: kleinbuchstaben-mit-bindestrich, Bereich vorne (`net-scan`, `speech-run`).

## 2. Preload: `electron/preload.cjs`
```js
bereichAktion: (arg) => ipcRenderer.invoke('bereich-aktion', arg),
onBereichProgress: (cb) => { const f = (_e, p) => cb(p); ipcRenderer.on('bereich-progress', f); return () => ipcRenderer.removeListener('bereich-progress', f); },
```
Nie `ipcRenderer` selbst oder ganze Node-Module weitergeben.

## 3. Typen: `src/suite/platform.ts`
Methode im Interface `DesktopApi` ergänzen, mit genauen Typen statt `any`. Optional (`?`), wenn sie nicht in jeder Version da ist.

## 4. Aufruf im Modul
```ts
import { desktop, isDesktop } from '../../suite/platform';
if (!desktop) { /* Browser-Ersatz oder Hinweis */ return; }
const off = desktop.onBereichProgress((p) => setPct(p.pct));
try { const r = await desktop.bereichAktion(x); } finally { off(); }
```
Listener immer wieder abmelden (Rückgabewert aufrufen, auch in `useEffect`-Cleanup).

## Regeln für den Hauptprozess
- Externe Programme mit `execFile`/`spawn` und Argument-Array starten, nie `exec` mit zusammengebautem String. Kein `shell: true` mit Benutzereingaben.
- Pfade mit `path.join`/`path.resolve` bauen. Windows: Leerzeichen, Umlaute und lange Pfade (> 260 Zeichen) einplanen; bei Problemen in einen kurzen Temp-Pfad kopieren.
- Portable Version: Daten nur in den Datenordner neben der EXE (`app.getPath('userData')` zeigt dorthin), nichts nach `%APPDATA%` schreiben.
- Lange Arbeiten: Fortschritt mit `e.sender.send('<bereich>-progress', …)` senden, vorher `e.sender.isDestroyed()` prüfen. Abbrechen über einen eigenen `-cancel`-Kanal.
- Fehler als `throw new Error('verständlicher deutscher Text')`, der Renderer zeigt ihn an.
- Downloads mit Timeout (`AbortController`) und klarer Meldung bei offline.

## Prüfen
`npm run typecheck`, dann `npm run app` und die Funktion von Hand ausprobieren. Wenn sinnvoll, einen Fall in `electron/selftest.cjs` ergänzen und `npm test` laufen lassen.
