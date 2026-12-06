// USB-Stick: Stick einrichten (Symbol, Name, Startdatei) und automatischer Start beim Einstecken auf eigenen PCs.
// Windows startet seit Windows 7 nichts mehr von selbst von USB-Sticks (Schutz vor Viren). Der automatische Start
// läuft deshalb über einen kleinen Wächter im Benutzerkonto (ohne Administratorrechte), der nur Sticks startet,
// deren Seriennummer auf diesem PC freigegeben wurde.
const fs = require('fs');
const path = require('path');
const { execFile, spawn } = require('child_process');

const ps = (cmd) => new Promise((r) => execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', cmd], { windowsHide: true, timeout: 20000 }, (err, out) => r(err ? '' : String(out).trim())));
const LOCAL = () => path.join(process.env.LOCALAPPDATA || '', 'OpenSuite-Autostart');
const RUN_KEY = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run';
const RUN_NAME = 'OpenSuite USB';

function stickInfo(app) {
  const exe = process.execPath, root = path.parse(exe).root; // z. B. "E:\"
  return { exe, root, drive: root.replace(/\\$/, ''), rel: path.relative(root, exe), packaged: app.isPackaged };
}
async function driveInfo(drive) {
  const out = await ps(`$d = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='${drive}'"; "$($d.DriveType)|$($d.VolumeSerialNumber)|$($d.VolumeName)"`);
  const [type, serial, name] = out.split('|');
  return { removable: type === '2', serial: serial || '', name: name || '' };
}

const WATCH = (allowed) => String.raw`
# OpenSuite: startet OpenSuite, wenn ein freigegebener Stick eingesteckt wird
$allowed = @(${allowed.map((s) => `'${s}'`).join(',')})
Register-WmiEvent -Class Win32_VolumeChangeEvent -SourceIdentifier OpenSuiteVol | Out-Null
while ($true) {
  $e = Wait-Event -SourceIdentifier OpenSuiteVol
  try {
    if ($e.SourceEventArgs.NewEvent.EventType -eq 2) {
      $d = $e.SourceEventArgs.NewEvent.DriveName
      Start-Sleep -Milliseconds 800
      $disk = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='$d'"
      if ($allowed -contains $disk.VolumeSerialNumber) {
        $exe = @("$d\OpenSuite\OpenSuite.exe", "$d\OpenSuite.exe") + @(Get-ChildItem "$d\" -Directory -ErrorAction SilentlyContinue | ForEach-Object { Join-Path $_.FullName 'OpenSuite.exe' }) | Where-Object { Test-Path $_ } | Select-Object -First 1
        if ($exe) { Start-Process -FilePath $exe }
      }
    }
  } catch {}
  Remove-Event -SourceIdentifier OpenSuiteVol -ErrorAction SilentlyContinue
}`;

async function watcherRunning() {
  return (await ps(`(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -like '*OpenSuite-Autostart*watch.ps1*' } | Measure-Object).Count`)) !== '0';
}
async function stopWatcher() {
  await ps(`Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -like '*OpenSuite-Autostart*watch.ps1*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }`);
}
function allowedList() { try { return JSON.parse(fs.readFileSync(path.join(LOCAL(), 'sticks.json'), 'utf8')); } catch { return []; } }

module.exports = function register(ipcMain, { app }) {
  ipcMain.handle('usb-info', async () => {
    const s = stickInfo(app), d = await driveInfo(s.drive);
    const allowed = allowedList();
    return { ...s, ...d, autostart: !!d.serial && allowed.includes(d.serial), watcher: await watcherRunning(), autorun: fs.existsSync(path.join(s.root, 'autorun.inf')) };
  });
  // Stick einrichten: Name und Symbol im Explorer, „OpenSuite starten“ ganz oben auf dem Stick
  ipcMain.handle('usb-setup', async () => {
    const s = stickInfo(app), d = await driveInfo(s.drive);
    if (!s.packaged) throw new Error('Nur in der fertigen App auf dem Stick möglich.');
    if (!d.removable) throw new Error('OpenSuite läuft nicht von einem USB-Stick.');
    const inf = path.join(s.root, 'autorun.inf');
    try { await new Promise((r) => execFile('attrib', ['-h', '-r', inf], () => r())); } catch { /* neu */ }
    fs.writeFileSync(inf, ['[AutoRun]', 'label=OpenSuite', `icon=${s.rel},0`, ''].join('\r\n'));
    await new Promise((r) => execFile('attrib', ['+h', inf], () => r()));
    fs.writeFileSync(path.join(s.root, 'OpenSuite starten.cmd'), ['@echo off', `start "" "%~d0\\${s.rel}"`, ''].join('\r\n'));
    await ps(`$v = Get-Volume -DriveLetter '${s.drive[0]}' -ErrorAction SilentlyContinue; if ($v) { Set-Volume -DriveLetter '${s.drive[0]}' -NewFileSystemLabel 'OpenSuite' -ErrorAction SilentlyContinue }`);
    return true;
  });
  // automatischer Start auf diesem PC ein/aus (nur für diesen Stick)
  ipcMain.handle('usb-autostart', async (_e, on) => {
    const s = stickInfo(app), d = await driveInfo(s.drive);
    const dir = LOCAL(); fs.mkdirSync(dir, { recursive: true });
    let allowed = allowedList();
    if (on) { if (!d.serial) throw new Error('Seriennummer des Sticks nicht lesbar.'); if (!allowed.includes(d.serial)) allowed.push(d.serial); }
    else allowed = allowed.filter((x) => x !== d.serial);
    fs.writeFileSync(path.join(dir, 'sticks.json'), JSON.stringify(allowed));
    await stopWatcher();
    if (allowed.length) {
      const script = path.join(dir, 'watch.ps1');
      fs.writeFileSync(script, WATCH(allowed));
      const cmd = `powershell.exe -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File "${script}"`;
      await new Promise((r) => execFile('reg', ['add', RUN_KEY, '/v', RUN_NAME, '/t', 'REG_SZ', '/d', cmd, '/f'], { windowsHide: true }, () => r()));
      spawn('powershell.exe', ['-NoProfile', '-WindowStyle', 'Hidden', '-ExecutionPolicy', 'Bypass', '-File', script], { detached: true, stdio: 'ignore', windowsHide: true }).unref();
    } else {
      await new Promise((r) => execFile('reg', ['delete', RUN_KEY, '/v', RUN_NAME, '/f'], { windowsHide: true }, () => r()));
      try { fs.rmSync(dir, { recursive: true, force: true }); } catch { /* bleibt */ }
    }
    return allowed.includes(d.serial);
  });
};
