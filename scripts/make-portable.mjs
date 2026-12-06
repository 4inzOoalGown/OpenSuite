// Macht aus release/win-unpacked den portablen Ordner "OpenSuite" (für USB-Sticks) und eine ZIP-Datei dazu.
import fs from 'fs';
import path from 'path';
import { execFileSync } from 'child_process';

const pkg = JSON.parse(fs.readFileSync('package.json', 'utf8'));
const src = path.resolve('release', 'win-unpacked');
if (!fs.existsSync(path.join(src, 'OpenSuite.exe'))) { console.error('release/win-unpacked/OpenSuite.exe fehlt – zuerst electron-builder --win dir'); process.exit(1); }
const out = path.resolve('release', 'OpenSuite');
fs.rmSync(out, { recursive: true, force: true });
// kopieren statt umbenennen: Windows (Virenscanner) hält frisch gebaute Ordner oft kurz fest
fs.cpSync(src, out, { recursive: true });
try { fs.rmSync(src, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 }); } catch { /* bleibt liegen, stört nicht */ }
fs.mkdirSync(path.join(out, 'Daten'), { recursive: true });
fs.writeFileSync(path.join(out, 'LIESMICH.txt'), [
  `OpenSuite ${pkg.version} – portable Version`,
  '',
  'Starten: OpenSuite.exe doppelklicken. Keine Installation nötig.',
  '',
  'Den ganzen Ordner "OpenSuite" auf einen USB-Stick (oder irgendwohin) kopieren.',
  'Alle Einstellungen und die Leuchtenbibliothek des Lichtplaners liegen im Ordner "Daten"',
  'gleich daneben und wandern mit. Auf dem PC wird nichts installiert.',
  '',
  'Windows zeigt beim ersten Start eventuell "Der Computer wurde durch Windows geschützt",',
  'weil das Programm nicht mit einem gekauften Zertifikat signiert ist:',
  '"Weitere Informationen" > "Trotzdem ausführen".',
  '',
  'Enthalten: Lichtplaner, Dateikonverter, Lichtberechnung, Beleuchtungsplaner,',
  'Elektroplaner-Toolbox, Schema-Generator, Ordner-Vorlagen, QR-Codes.',
  '',
  'Ordner-Vorlagen legen neue Projektordner standardmässig neben dem Ordner',
  '"OpenSuite" an, auf dem Stick also direkt auf dem Laufwerk.',
  '',
].join('\r\n'));
const zip = path.resolve('release', `OpenSuite-Portable-${pkg.version}.zip`);
fs.rmSync(zip, { force: true });
// Windows-eigenes tar (bsdtar) schreibt ZIP
execFileSync(path.join(process.env.SystemRoot || 'C:\Windows', 'System32', 'tar.exe'), ['-a', '-cf', zip, '-C', path.resolve('release'), 'OpenSuite'], { stdio: 'ignore' });
console.log(`Portabler Ordner: ${out}\nZIP: ${zip} (${(fs.statSync(zip).size / 1048576).toFixed(0)} MB)`);
