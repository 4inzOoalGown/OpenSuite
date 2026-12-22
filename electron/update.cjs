// Updates über GitHub-Releases: beim Start nachsehen, auf Wunsch die portable ZIP laden und einspielen.
// Einspielen geht nicht, solange OpenSuite läuft: ein kleines PowerShell-Skript wartet, bis OpenSuite zu ist,
// kopiert die neuen Dateien über die alten (der Ordner "Daten" bleibt unberührt) und startet OpenSuite neu.
const fs = require('fs');
const path = require('path');
const os = require('os');
const { spawn, execFileSync } = require('child_process');

const REPO = '4inzOoalGown/OpenSuite';
const API = () => process.env.OS_UPDATE_URL || `https://api.github.com/repos/${REPO}/releases/latest`;
const num = (v) => String(v || '').replace(/^v/i, '').split(/[.-]/).slice(0, 3).map((x) => parseInt(x, 10) || 0);
const newer = (a, b) => { const x = num(a), y = num(b); for (let i = 0; i < 3; i++) { if (x[i] !== y[i]) return x[i] > y[i]; } return false; };

module.exports = function register(ipcMain, { app }) {
  const installDir = () => path.dirname(process.execPath);
  const canWrite = () => {
    if (!app.isPackaged) return false;
    try { const t = path.join(installDir(), '.opensuite-schreibtest'); fs.writeFileSync(t, ''); fs.rmSync(t); return true; } catch { return false; }
  };
  let latest = null;

  ipcMain.handle('update-check', async () => {
    const current = app.getVersion();
    if (!app.isPackaged && !process.env.OS_UPDATE_URL) return { current, newer: false, reason: 'Entwicklerversion' };
    const ctl = new AbortController(); const t = setTimeout(() => ctl.abort(), 8000);
    try {
      const r = await fetch(API(), { headers: { 'User-Agent': 'OpenSuite-Updater', Accept: 'application/vnd.github+json' }, signal: ctl.signal });
      if (!r.ok) return { current, newer: false, reason: `GitHub antwortet nicht (${r.status})` };
      const j = await r.json();
      const asset = (j.assets || []).find((a) => /^OpenSuite-Portable-.*\.zip$/i.test(a.name));
      latest = { version: String(j.tag_name || '').replace(/^v/i, ''), notes: String(j.body || ''), page: j.html_url || `https://github.com/${REPO}/releases`, asset: asset ? { name: asset.name, size: asset.size, url: asset.browser_download_url } : null };
      return { current, newer: newer(latest.version, current), ...latest, canInstall: !!asset && canWrite() };
    } catch (e) {
      return { current, newer: false, reason: e.name === 'AbortError' ? 'keine Antwort (offline?)' : 'offline oder GitHub nicht erreichbar' };
    } finally { clearTimeout(t); }
  });

  let cancel = null;
  ipcMain.handle('update-cancel', () => { if (cancel) cancel.abort(); });
  ipcMain.handle('update-install', async (e) => {
    if (!latest?.asset) throw new Error('Zuerst nach Updates suchen.');
    if (!canWrite()) throw new Error('In den Programmordner kann nicht geschrieben werden. Bitte die ZIP von GitHub von Hand entpacken.');
    const send = (stage, pct) => { if (!e.sender.isDestroyed()) e.sender.send('update-progress', { stage, pct }); };
    const work = path.join(os.tmpdir(), `opensuite-update-${latest.version}`);
    fs.rmSync(work, { recursive: true, force: true }); fs.mkdirSync(work, { recursive: true });
    const zip = path.join(work, latest.asset.name);
    cancel = new AbortController();
    try {
      // 1. laden
      const r = await fetch(latest.asset.url, { headers: { 'User-Agent': 'OpenSuite-Updater' }, signal: cancel.signal });
      if (!r.ok || !r.body) throw new Error(`Download fehlgeschlagen (${r.status})`);
      const total = Number(r.headers.get('content-length') || latest.asset.size || 0);
      const out = fs.createWriteStream(zip); let got = 0;
      const reader = r.body.getReader();
      for (;;) {
        const { done, value } = await reader.read(); if (done) break;
        got += value.length;
        if (!out.write(Buffer.from(value))) await new Promise((res) => out.once('drain', res));
        send(`Laden: ${Math.round(got / 1048576)} von ${Math.round(total / 1048576)} MB`, total ? got / total : -1);
      }
      await new Promise((res, rej) => out.end((err) => (err ? rej(err) : res())));
      if (total && got !== total) throw new Error('Download unvollständig. Bitte nochmals versuchen.');
      // 2. entpacken und prüfen
      send('Entpacken', -1);
      const tar = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tar.exe');
      await new Promise((res, rej) => { const p = spawn(tar, ['-xf', zip, '-C', work], { windowsHide: true }); p.on('error', (e) => rej(new Error('Entpacken nicht möglich: ' + e.message))); p.on('close', (c) => (c === 0 ? res() : rej(new Error('ZIP konnte nicht entpackt werden.')))); p.on('error', rej); });
      fs.rmSync(zip, { force: true });
      const src = path.join(work, 'OpenSuite');
      if (!fs.existsSync(path.join(src, 'OpenSuite.exe')) || !fs.existsSync(path.join(src, 'resources', 'app.asar'))) throw new Error('Die heruntergeladene Version ist unvollständig.');
      // 3. Skript schreiben und starten, dann OpenSuite schliessen
      const script = path.join(work, 'einspielen.ps1');
      fs.writeFileSync(script, '\ufeff' + SCRIPT, 'utf8');
      const dst = installDir();
      const args = ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', script, '-Src', src, '-Dst', dst, '-Work', work, '-Version', latest.version, '-AppPid', String(process.pid)];
      if (process.env.OS_UPDATE_QUIET) args.push('-Quiet');
      launchDetached(args, !!process.env.OS_UPDATE_QUIET);
      send('OpenSuite wird geschlossen und aktualisiert …', 1);
      setTimeout(() => app.quit(), 600);
      return true;
    } catch (err) {
      try { fs.rmSync(work, { recursive: true, force: true }); } catch { /* bleibt im Temp-Ordner */ }
      if (err.name === 'AbortError') throw new Error('Abgebrochen.');
      throw err;
    } finally { cancel = null; }
  });
};

// Das Skript muss OpenSuite überleben. Über WMI gestartet hängt es nicht an OpenSuite
// (wird OpenSuite aus einem Programm mit Job-Objekt gestartet, würde es sonst mit beendet).
function launchDetached(args, hidden) {
  const cl = ['powershell.exe', ...args].map((a) => (/[\s"]/.test(a) ? `"${a}"` : a)).join(' ');
  try {
    const ps = `$si = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{ ShowWindow = [uint16]${hidden ? 0 : 1} }
$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $env:OS_UPD_CMD; ProcessStartupInformation = $si }
exit [int]$r.ReturnValue`;
    execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', ps], { env: { ...process.env, OS_UPD_CMD: cl }, windowsHide: true, timeout: 30000, stdio: 'ignore' });
  } catch {
    spawn('powershell.exe', args, { detached: true, stdio: 'ignore', windowsHide: hidden }).unref();
  }
}

// Läuft in einem kleinen Konsolenfenster, damit man sieht, dass noch kopiert wird (Stick nicht abziehen).
const SCRIPT = String.raw`param([string]$Src, [string]$Dst, [string]$Work, [string]$Version, [int]$AppPid = 0, [switch]$Quiet)
$Host.UI.RawUI.WindowTitle = "OpenSuite Update"
$t0 = Get-Date
$exe = Join-Path $Dst 'OpenSuite.exe'
function Say($t) { if (-not $Quiet) { Write-Host $t } }
Say "OpenSuite wird auf Version $Version aktualisiert."
Say "Bitte den Stick nicht abziehen."
Say ""
Say "Warte, bis OpenSuite geschlossen ist ..."
$until = (Get-Date).AddMinutes(10)
$apps = Join-Path $Dst 'resources\openapps\OpenApps.exe'
function OpenApps { Get-Process OpenApps -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $apps } }
function Running { ($AppPid -and (Get-Process -Id $AppPid -ErrorAction SilentlyContinue)) -or (Get-Process OpenSuite -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) }
while ((Running) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 500 }
if (Running) {
  Say "OpenSuite ist noch offen. Update abgebrochen, es wurde nichts geaendert."
  if (-not $Quiet) { Start-Sleep 8 }
  exit 1
}
OpenApps | ForEach-Object { $_.CloseMainWindow() | Out-Null }
$wait = (Get-Date).AddSeconds(20)
while ((OpenApps) -and (Get-Date) -lt $wait) { Start-Sleep -Milliseconds 500 }
OpenApps | Stop-Process -Force
Start-Sleep -Milliseconds 800
Say "Kopiere neue Dateien ..."
$log = Join-Path $Work 'kopieren.log'
# alles ausser Daten ueberschreiben, alte Dateien neben der exe bleiben liegen
robocopy $Src $Dst /E /XD (Join-Path $Src 'resources') (Join-Path $Src 'locales') (Join-Path $Src 'Daten') /FFT /R:3 /W:2 /NP /NFL /NDL /LOG:$log | Out-Null
$a = $LASTEXITCODE
# Programmteile genau spiegeln (alte Dateien weg)
robocopy (Join-Path $Src 'resources') (Join-Path $Dst 'resources') /MIR /FFT /R:3 /W:2 /NP /NFL /NDL /LOG+:$log | Out-Null
$b = $LASTEXITCODE
robocopy (Join-Path $Src 'locales') (Join-Path $Dst 'locales') /MIR /FFT /R:3 /W:2 /NP /NFL /NDL /LOG+:$log | Out-Null
$c = $LASTEXITCODE
if ($a -ge 8 -or $b -ge 8 -or $c -ge 8) {
  $keep = Join-Path $Dst 'Daten\Update-Fehler.log'
  Copy-Item $log $keep -ErrorAction SilentlyContinue
  Say ""
  Say "Beim Kopieren gab es Fehler (Protokoll: Daten\Update-Fehler.log)."
  Say "Die neue Version liegt noch in: $Src"
  if (-not $Quiet) { Read-Host "Enter druecken" | Out-Null }
  Start-Process $exe -WorkingDirectory $Dst
  exit 2
}
$sec = [int]((Get-Date) - $t0).TotalSeconds
Add-Content -Path (Join-Path $Dst 'Daten\Update.log') -Value ("{0:yyyy-MM-dd HH:mm}  Version {1} eingespielt in {2} s" -f (Get-Date), $Version, $sec) -ErrorAction SilentlyContinue
Say "Fertig. OpenSuite startet neu."
Start-Process $exe -WorkingDirectory $Dst
Start-Sleep 2
Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
`;
