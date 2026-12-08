// Baut OpenRecover als eigenes Programm: release/recover/OpenRecover (Ordner) und OpenRecover-<version>-win-x64.zip.
import fs from 'fs';
import path from 'path';
import { execFileSync } from 'child_process';

const pkg = JSON.parse(fs.readFileSync('package.json', 'utf8'));
const NL = String.fromCharCode(13, 10);
const base = path.resolve('release', 'recover');
const builder = path.resolve('node_modules', '.bin', process.platform === 'win32' ? 'electron-builder.cmd' : 'electron-builder');
execFileSync(builder, ['--win', 'dir', '--x64', '--config', 'build/exe-recover.json'], { stdio: 'inherit', shell: process.platform === 'win32' });

const src = path.join(base, 'win-unpacked');
if (!fs.existsSync(path.join(src, 'OpenRecover.exe'))) { console.error('OpenRecover.exe fehlt in ' + src); process.exit(1); }
const out = path.join(base, 'OpenRecover');
fs.rmSync(out, { recursive: true, force: true });
fs.cpSync(src, out, { recursive: true });
fs.mkdirSync(path.join(out, 'Daten'), { recursive: true });
fs.writeFileSync(path.join(out, 'LIESMICH.txt'), [
  `OpenRecover ${pkg.version} – Datenrettung aus OpenSuite, als eigenes Programm`,
  '',
  'Starten: OpenRecover.exe doppelklicken. Keine Installation nötig.',
  'Der Ordner lässt sich auf einen USB-Stick kopieren; Sitzungen liegen in "Daten".',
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

const zip = path.join(base, `OpenRecover-${pkg.version}-win-x64.zip`);
fs.rmSync(zip, { force: true });
if (process.platform === 'win32') execFileSync('powershell.exe', ['-NoProfile', '-Command', `Compress-Archive -Path '${out}' -DestinationPath '${zip}' -CompressionLevel Optimal`], { stdio: 'inherit' });
else execFileSync('zip', ['-qr', zip, 'OpenRecover'], { cwd: base, stdio: 'inherit' });
console.log(zip);
