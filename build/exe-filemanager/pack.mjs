// OpenFile portabel: Starter-Exe, App-Ordner, ZIP
import fs from 'fs';
import path from 'path';
import { execFileSync } from 'child_process';

const pkg = JSON.parse(fs.readFileSync('package.json', 'utf8'));
const here = path.resolve('build', 'exe-filemanager');
const rel = path.resolve('release', 'openfile');
const src = path.join(rel, 'win-unpacked');
if (!fs.existsSync(path.join(src, 'OpenSuite.exe'))) { console.error('release/openfile/win-unpacked/OpenSuite.exe fehlt'); process.exit(1); }
const out = path.join(rel, 'OpenFile');
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });
fs.cpSync(src, path.join(out, 'app'), { recursive: true });

const NL = String.fromCharCode(13, 10);
const ver = pkg.version.replace(/[^0-9.]/g, '') || '0.0.0';
const info = path.join(rel, 'Version.cs');
fs.writeFileSync(info, [
  'using System.Reflection;',
  '[assembly: AssemblyTitle("OpenFile")]',
  '[assembly: AssemblyProduct("OpenFile")]',
  '[assembly: AssemblyDescription("OpenFile – Dateimanager aus OpenSuite")]',
  `[assembly: AssemblyVersion("${ver}.0")]`,
  `[assembly: AssemblyFileVersion("${ver}.0")]`,
  '',
].join(NL));
const win = process.env.SystemRoot || 'C:/Windows';
const csc = path.join(win, 'Microsoft.NET', 'Framework64', 'v4.0.30319', 'csc.exe');
execFileSync(csc, ['/nologo', '/codepage:65001', '/target:winexe', '/optimize+', `/win32icon:${path.join(here, 'icon.ico')}`, `/out:${path.join(out, 'OpenFile.exe')}`, path.join(here, 'Start.cs'), info], { stdio: 'inherit' });
fs.rmSync(info, { force: true });

fs.writeFileSync(path.join(out, 'LIESMICH.txt'), [
  `OpenFile ${pkg.version} – portable Version`,
  '',
  'Starten: OpenFile.exe doppelklicken. Keine Installation nötig.',
  'Den ganzen Ordner "OpenFile" entpacken und zusammen lassen, auch auf einem USB-Stick.',
  'Einstellungen, Lesezeichen und der Tresor für Netzwerk-Zugänge liegen im Ordner "Daten"',
  'neben OpenFile.exe und wandern mit. Auf dem PC wird nichts installiert.',
  '',
  'Windows zeigt beim ersten Start eventuell "Der Computer wurde durch Windows geschützt",',
  'weil das Programm nicht mit einem gekauften Zertifikat signiert ist:',
  '"Weitere Informationen" > "Trotzdem ausführen".',
  '',
  'OpenFile ist ein Programm aus OpenSuite: https://github.com/4inzOoalGown/OpenSuite',
  'Im Ordner "app" liegt die OpenSuite-Programmdatei, OpenFile.exe startet sie nur mit OpenFile.',
  '',
].join(NL));
fs.writeFileSync(path.join(out, 'DRITTANBIETER.txt'), [
  'OpenFile verwendet folgende Open-Source-Programme und -Bibliotheken:',
  '',
  'Electron (MIT) – Chromium (BSD und weitere, siehe app/LICENSES.chromium.html)',
  'pdf.js (Apache-2.0), mammoth (BSD-2), marked (MIT), jszip (MIT/GPLv3), React (MIT)',
  'Mitgelieferte OpenSuite-Oberfläche: three.js (MIT), pdf-lib (MIT), SheetJS (Apache-2.0), turndown (MIT),',
  'yaml (ISC), fast-xml-parser (MIT), smol-toml (BSD-3), dxf-parser (MIT), imagetracerjs (Unlicense), gifenc (MIT),',
  'UTIF (MIT), qrcode (MIT), jsQR (Apache-2.0), libheif-js (LGPL-3.0), @mlightcad/libredwg-web (GPL-3.0),',
  'occt-import-js (LGPL-2.1), web-ifc (MPL-2.0), manifold-3d (Apache-2.0), FFmpeg.wasm (GPL)',
  'Schriften Barlow und Barlow Semi Condensed (SIL Open Font License 1.1)',
  '',
].join(NL));

const zip = path.join(rel, `OpenFile-Portable-${pkg.version}.zip`);
fs.rmSync(zip, { force: true });
execFileSync(path.join(win, 'System32', 'tar.exe'), ['-a', '-cf', zip, '-C', rel, 'OpenFile'], { stdio: 'ignore' });
console.log(`ZIP: ${zip} (${(fs.statSync(zip).size / 1048576).toFixed(0)} MB)`);
