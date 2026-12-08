// Baut OpenRecover als eigenes Programm: release/recover/OpenRecover (Ordner), OpenRecover-<version>-windows-x64-portable.zip und SHA256SUMS.txt.
// Version: OPENRECOVER_VERSION oder extraMetadata.version aus build/exe-recover.json.
import fs from 'fs';
import path from 'path';
import { execFileSync } from 'child_process';
import crypto from 'crypto';

const cfg = JSON.parse(fs.readFileSync('build/exe-recover.json', 'utf8'));
const version = process.env.OPENRECOVER_VERSION || cfg.extraMetadata.version;
if (!/^\d+\.\d+\.\d+$/.test(version)) { console.error('Ungültige Version: ' + version); process.exit(1); }
const NL = String.fromCharCode(13, 10);
const base = path.resolve('release', 'recover');
const builder = path.resolve('node_modules', '.bin', process.platform === 'win32' ? 'electron-builder.cmd' : 'electron-builder');
execFileSync(builder, ['--win', 'dir', '--x64', '--config', 'build/exe-recover.json', `-c.extraMetadata.version=${version}`], { stdio: 'inherit', shell: process.platform === 'win32' });

const src = path.join(base, 'win-unpacked');
if (!fs.existsSync(path.join(src, 'OpenRecover.exe'))) { console.error('OpenRecover.exe fehlt in ' + src); process.exit(1); }
const out = path.join(base, 'OpenRecover');
fs.rmSync(out, { recursive: true, force: true });
fs.cpSync(src, out, { recursive: true });
fs.writeFileSync(path.join(out, 'LIESMICH.txt'), [
  `OpenRecover ${version} – Datenrettung aus OpenSuite, als eigenes Programm`,
  '',
  'Starten: OpenRecover.exe doppelklicken. Keine Installation nötig.',
  'Der Ordner lässt sich auf einen USB-Stick kopieren. Sitzungen und Einstellungen legt',
  'OpenRecover im Unterordner "Daten" an; ein Update ersetzt nur die Programmdateien.',
  'Am besten NICHT auf das Laufwerk kopieren, von dem gerettet werden soll.',
  '',
  'Windows zeigt beim ersten Start eventuell "Der Computer wurde durch Windows geschützt",',
  'weil das Programm nicht mit einem gekauften Zertifikat signiert ist:',
  '"Weitere Informationen" > "Trotzdem ausführen".',
  '',
  'Festplatten, SSDs, USB-Sticks und Speicherkarten werden nur gelesen, nie verändert.',
  'Für das Lesen fragt Windows nach Administratorrechten; die bekommt nur ein kleiner',
  'Lese-Helfer, nicht das ganze Programm. Abbilder (.img, .dd, .raw) gehen ohne Adminrechte.',
  'Gerettet wird nur auf einen ANDEREN Datenträger. Auf dem betroffenen Laufwerk nichts',
  'mehr speichern. Bietet Windows an, es zu formatieren oder zu reparieren: ablehnen.',
  '',
  'Dasselbe Programm steckt auch in OpenSuite (Programm "Datenrettung").',
  'Quellcode und Lizenz (GPL-3.0-or-later): https://github.com/4inzOoalGown/OpenSuite',
  '',
].join(NL));

const name = `OpenRecover-${version}-windows-x64-portable.zip`;
const zip = path.join(base, name);
fs.rmSync(zip, { force: true });
if (process.platform === 'win32') execFileSync('powershell.exe', ['-NoProfile', '-Command', `Compress-Archive -Path '${out}\\*' -DestinationPath '${zip}' -CompressionLevel Optimal`], { stdio: 'inherit' });
else execFileSync('zip', ['-qr', zip, '.'], { cwd: out, stdio: 'inherit' });
fs.writeFileSync(path.join(base, 'SHA256SUMS.txt'), `${crypto.createHash('sha256').update(fs.readFileSync(zip)).digest('hex')}  ${name}\n`);
fs.writeFileSync(path.join(base, 'NOTES.md'), [
  `Datenrettung aus OpenSuite als eigenes Programm (Windows, x64, portabel).`,
  '',
  `ZIP entpacken und \`OpenRecover.exe\` starten. Prüfsumme in \`SHA256SUMS.txt\`.`,
  '',
  'Unsigniert: Windows SmartScreen zeigt beim ersten Start „Der Computer wurde durch Windows geschützt“. „Weitere Informationen“ > „Trotzdem ausführen“.',
  '',
  'Datenträger werden nur gelesen. Für das Lesen von Festplatten fragt Windows nach Administratorrechten, die nur ein kleiner Lese-Helfer bekommt. Gerettet wird nur auf einen anderen Datenträger.',
  '',
].join('\n'));
console.log(zip);
