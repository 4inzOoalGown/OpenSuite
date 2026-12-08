// Macht aus release/openlab/win-unpacked den portablen Ordner "OpenLab" und eine ZIP-Datei dazu.
import fs from 'fs';
import path from 'path';
import { execFileSync } from 'child_process';
import crypto from 'crypto';

const version = process.env.OPENLAB_VERSION || '0.1.0';
const NL = String.fromCharCode(13, 10);
const base = path.resolve('release', 'openlab');
const src = path.join(base, 'win-unpacked');
if (!fs.existsSync(path.join(src, 'OpenLab.exe'))) { console.error('release/openlab/win-unpacked/OpenLab.exe fehlt – zuerst electron-builder --config build/exe-lab.json --win dir'); process.exit(1); }
const solo = /--solo/.test(fs.readFileSync(path.join('electron', 'main.cjs'), 'utf8'));
const out = path.join(base, 'OpenLab');
fs.rmSync(out, { recursive: true, force: true });
fs.cpSync(src, out, { recursive: true });
fs.writeFileSync(path.join(out, 'LIESMICH.txt'), [
  `OpenLab ${version} – virtuelles Elektroniklabor aus OpenSuite, portable Version`,
  '',
  solo ? 'Starten: OpenLab.exe doppelklicken. Es öffnet sich direkt das Elektroniklabor.'
    : 'Starten: OpenLab.exe doppelklicken. Diese Version öffnet noch den OpenSuite-Starter; dort "OpenLab" wählen.',
  'Keine Installation nötig. Einstellungen und Projekte legt OpenLab im Ordner "Daten" gleich daneben an.',
  'Ein Update ersetzt nur die Programmdateien, der Ordner "Daten" bleibt.',
  '',
  'Windows zeigt beim ersten Start eventuell "Der Computer wurde durch Windows geschützt",',
  'weil das Programm nicht mit einem gekauften Zertifikat signiert ist:',
  '"Weitere Informationen" > "Trotzdem ausführen".',
  '',
  'Alle Messwerte sind Ergebnisse der Simulation, keine Messungen an echter Hardware.',
  'Das Programm prüft keine Schutzmassnahmen und keine Installationsvorschriften.',
  'Netzspannung nie an einem echten Steckbrett aufbauen.',
  '',
  'Quellcode und Anleitung: https://github.com/4inzOoalGown/OpenSuite (docs/openlab.md)',
  '',
].join(NL));
fs.writeFileSync(path.join(out, 'DRITTANBIETER.txt'), [
  'OpenLab verwendet folgende Open-Source-Programme und -Bibliotheken:',
  '',
  'Electron (MIT) – Chromium (BSD und weitere, siehe LICENSES.chromium.html)',
  'Die Oberfläche ist die von OpenSuite und enthält deren Bibliotheken:',
  'libheif über libheif-js (LGPL-3.0), LibreDWG über @mlightcad/libredwg-web (GPL-3.0),',
  'OpenCascade über occt-import-js (LGPL-2.1), web-ifc (MPL-2.0), manifold-3d (Apache-2.0),',
  'three.js (MIT), pdf.js (Apache-2.0), pdf-lib (MIT), SheetJS (Apache-2.0), mammoth (BSD-2), marked (MIT),',
  'turndown (MIT), yaml (ISC), fast-xml-parser (MIT), smol-toml (BSD-3), dxf-parser (MIT), imagetracerjs (Unlicense),',
  'gifenc (MIT), UTIF (MIT), jszip (MIT/GPLv3), qrcode (MIT), jsQR (Apache-2.0), React (MIT)',
  'Schriften Barlow und Barlow Semi Condensed (SIL Open Font License 1.1)',
  '',
].join(NL));
const name = `OpenLab-${version}-windows-x64-portable.zip`;
const zip = path.join(base, name);
fs.rmSync(zip, { force: true });
if (process.platform === 'win32') execFileSync(path.join(process.env.SystemRoot || 'C:/Windows', 'System32', 'tar.exe'), ['-a', '-cf', zip, '-C', base, 'OpenLab'], { stdio: 'ignore' });
else execFileSync('zip', ['-qr', zip, 'OpenLab'], { cwd: base, stdio: 'ignore' });
const sum = crypto.createHash('sha256').update(fs.readFileSync(zip)).digest('hex');
fs.writeFileSync(path.join(base, 'SHA256SUMS.txt'), `${sum}  ${name}\n`);
if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `solo=${solo}\nzip=${zip}\n`);
console.log(`Portabler Ordner: ${out}\nZIP: ${zip} (${(fs.statSync(zip).size / 1048576).toFixed(0)} MB)\nSHA256: ${sum}\nDirektstart: ${solo ? 'ja' : 'nein, main.cjs kennt --solo noch nicht'}`);
