// Macht aus release/win-unpacked den portablen Ordner "OpenSuite" (für USB-Sticks) und eine ZIP-Datei dazu.
import fs from 'fs';
import path from 'path';
import { execFileSync } from 'child_process';

const pkg = JSON.parse(fs.readFileSync('package.json', 'utf8'));
const NL = String.fromCharCode(13, 10); // Windows-Zeilenende für die Textdateien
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
  'Schema-Generator, Ordner-Vorlagen, QR-Codes, 3D-Druck,',
  '3D-Scanning (mit COLMAP), IFC-Modelle, PC-Analyse, Berechnungen, Dokumente (PDF),',
  'NAS & Daten, Datenrettung, Zeichnen (2D-CAD), Schaltungen, Notizen, Projekt-Checklisten,',
  'Baustellenfotos (mit Fotobericht als PDF), Netzwerk-Werkzeuge, Sprache zu Text',
  '(offline mit whisper.cpp) mit Sitzungsprotokoll durch eine lokale KI.',
  'iPhone-Fotos (HEIC) und AutoCAD-Pläne (DWG) lassen sich öffnen und umwandeln. PDF, Scans und Fotos von Plänen werden zu DXF oder DWG.',
  '',
  'KI-PROTOKOLL',
  'In "Sprache zu Text" einmal "KI-Modell laden" (2.9 GB, landet in Daten/Werkzeuge).',
  'Danach macht "Zusammenfassen" aus dem erkannten Text ein Protokoll mit Beschlüssen',
  'und Pendenzen. Läuft auf dem PC (Grafikkarte, sonst Prozessor), nichts geht ins Internet.',
  'Braucht beim Rechnen rund 4 GB Arbeitsspeicher. Ergebnis immer prüfen.',
  '',
  'WEB-APP',
  'Die Browser-Version läuft auch auf dem Handy: https://4inzooalgown.github.io/OpenSuite/',
  '(im Browser-Menü "Zum Startbildschirm", danach auch ohne Internet).',
  '',
  'STICK EINRICHTEN UND AUTOSTART',
  'Einstellungen > USB-Stick: "Stick einrichten" gibt dem Laufwerk den Namen und das',
  'Symbol von OpenSuite und legt "OpenSuite starten.cmd" auf den Stick.',
  'Windows startet Programme von USB-Sticks aus Sicherheitsgründen nie von selbst.',
  'Darum gibt es "Autostart auf diesem PC": Auf jedem eigenen PC einmal einschalten,',
  'dann öffnet sich OpenSuite beim Einstecken DIESES Sticks (erkannt an der',
  'Seriennummer, fremde Sticks werden ignoriert). Läuft ohne Admin-Rechte und lässt',
  'sich dort jederzeit wieder ausschalten.',
  'Beim Start fragt OpenSuite oben rechts klein "Als Admin ausführen?" (abschaltbar).',
  '',
  'UPDATES',
  'Beim Start fragt OpenSuite GitHub, ob es eine neuere Version gibt (ohne Internet',
  'passiert nichts). Wenn ja, erscheint unten rechts "Update verfügbar". Mit',
  '"Jetzt aktualisieren" lädt OpenSuite die neue Version, schliesst sich, ein kleines',
  'Fenster kopiert die neuen Dateien und OpenSuite startet neu. Der Ordner "Daten"',
  'bleibt dabei unverändert. Stick erst abziehen, wenn OpenSuite wieder offen ist.',
  'Abschaltbar unter Einstellungen > Updates.',
  '',
  'DATENRETTUNG',
  'Findet gelöschte Dateien auf Festplatten, SSDs, USB-Sticks und in Abbildern',
  '(NTFS, FAT, exFAT, ext4, Tiefensuche nach Dateitypen, verlorene Partitionen).',
  'Der Datenträger wird nur gelesen. Gerettet wird nur auf einen ANDEREN Datenträger.',
  'Für das Lesen von Datenträgern fragt Windows nach Administratorrechten; dafür',
  'startet nur ein kleiner Lese-Helfer mit diesen Rechten, nicht die ganze Suite.',
  'Auf dem betroffenen Laufwerk nichts mehr speichern. Bietet Windows an, es zu',
  'formatieren oder zu reparieren: ablehnen. Sitzungen liegen in Daten/OpenRecover.',
  '',
  'DATEN SICHERN',
  'Einstellungen > Daten sichern: alles in eine ZIP-Datei. Im Programm "NAS & Daten"',
  'lässt sich die Sicherung aufs NAS legen und auf einem neuen Stick wieder holen.',
  '',
  'Ordner-Vorlagen legen neue Projektordner standardmässig neben dem Ordner',
  '"OpenSuite" an, auf dem Stick also direkt auf dem Laufwerk.',
  '',
].join(NL));
fs.writeFileSync(path.join(out, 'DRITTANBIETER.txt'), [
  'OpenSuite verwendet folgende Open-Source-Programme und -Bibliotheken:',
  '',
  'Electron (MIT) – Chromium (BSD und weitere, siehe LICENSES.chromium.html)',
  'FFmpeg über ffmpeg-static (GPL) – Audio und Video',
  'COLMAP 4.2.1 (BSD, Copyright ETH Zurich and UNC Chapel Hill) – 3D aus Fotos, Ordner resources/colmap',
  'OpenMVS 2.4.0 (AGPL-3.0, Quellcode: https://github.com/cdcseacave/openMVS) – dichtes 3D-Netz, Ordner resources/openmvs (Prozessor) und resources/openmvs-cuda (NVIDIA), unverändert',
  'whisper.cpp (MIT, https://github.com/ggml-org/whisper.cpp) – Sprache zu Text, Ordner resources/whisper',
  'Whisper-Sprachmodell "small" von OpenAI (MIT), Ordner resources/whisper-models',
  'OpenBLAS (BSD-3) – Rechenbibliothek von whisper.cpp',
  'Herstellerliste der Netzwerkkarten: IEEE OUI-Register (öffentliche Daten der IEEE Registration Authority)',
  'llama.cpp (MIT, https://github.com/ggml-org/llama.cpp) – lokale KI für Sitzungsprotokolle, Ordner resources/llama',
  'Sprachmodell Qwen3.5-4B (Apache-2.0, Alibaba Qwen) – wird erst auf Wunsch geladen, nicht mitgeliefert',
  'libheif über libheif-js (LGPL-3.0) – iPhone-Fotos (HEIC) lesen',
  'LibreDWG über @mlightcad/libredwg-web (GPL-3.0) – DWG lesen',
  'GNU LibreDWG 0.15.9565 (GPL-3.0-or-later, https://github.com/LibreDWG/libredwg, Quellcode: https://github.com/LibreDWG/libredwg/releases/tag/0.15.9565) – DWG schreiben (dxf2dwg), Ordner resources/libredwg',
  'OpenCascade über occt-import-js (LGPL-2.1) – STEP/IGES lesen',
  'web-ifc (MPL-2.0) – IFC lesen',
  'manifold-3d (Apache-2.0) – Körper verrechnen im 3D-Druck',
  'three.js (MIT), pdf.js (Apache-2.0), pdf-lib (MIT), SheetJS (Apache-2.0), mammoth (BSD-2), marked (MIT),',
  'turndown (MIT), yaml (ISC), fast-xml-parser (MIT), smol-toml (BSD-3), dxf-parser (MIT), imagetracerjs (Unlicense),',
  'gifenc (MIT), UTIF (MIT), jszip (MIT/GPLv3), qrcode (MIT), jsQR (Apache-2.0), React (MIT)',
  'Schriften Barlow und Barlow Semi Condensed (SIL Open Font License 1.1)',
  'Datenrettung: eigene Leser für Partitionen, NTFS, FAT, exFAT, ext4 und Dateisignaturen (Teil von OpenSuite, GPL-3.0-or-later),',
  'keine fremden Bibliotheken. Optional unter Linux: smartctl (smartmontools, GPL-2.0) für SMART-Werte, wird nicht mitgeliefert.',
  '',
  'COLMAP: Redistribution and use in source and binary forms, with or without modification, are permitted',
  'provided that the conditions of the BSD license are met (see https://colmap.github.io/license.html).',
  '',
].join(NL));
const zip = path.resolve('release', `OpenSuite-Portable-${pkg.version}.zip`);
fs.rmSync(zip, { force: true });
// Windows-eigenes tar (bsdtar) schreibt ZIP
execFileSync(path.join(process.env.SystemRoot || 'C:/Windows', 'System32', 'tar.exe'), ['-a', '-cf', zip, '-C', path.resolve('release'), 'OpenSuite'], { stdio: 'ignore' });
console.log(`Portabler Ordner: ${out}\nZIP: ${zip} (${(fs.statSync(zip).size / 1048576).toFixed(0)} MB)`);
