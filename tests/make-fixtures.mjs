// Erzeugt Testdateien für die Konverter-Prüfung
import fs from 'fs';
import path from 'path';
import { execFileSync } from 'child_process';
import { PDFDocument, StandardFonts, rgb } from 'pdf-lib';
import * as XLSX from 'xlsx';
import ffmpeg from 'ffmpeg-static';

const D = path.resolve('tests/fixtures');
const w = (n, d) => fs.writeFileSync(path.join(D, n), d);

// Vektor-PDF: Linie 100,100 → 300,100 pt (rot), Rechteck, Kreis aus Bézierkurven, Text
{
  const pdf = await PDFDocument.create();
  const p = pdf.addPage([595.28, 841.89]);
  const f = await pdf.embedFont(StandardFonts.Helvetica);
  p.drawLine({ start: { x: 100, y: 100 }, end: { x: 300, y: 100 }, thickness: 1, color: rgb(1, 0, 0) });
  p.drawRectangle({ x: 100, y: 200, width: 200, height: 100, borderColor: rgb(0, 0, 0), borderWidth: 1 });
  p.drawCircle({ x: 400, y: 400, size: 50, borderColor: rgb(0, 0, 1), borderWidth: 1 });
  p.drawText('Grundriss EG Wohnung', { x: 100, y: 700, size: 14, font: f });
  const p2 = pdf.addPage([595.28, 841.89]);
  p2.drawText('Seite zwei', { x: 50, y: 50, size: 10, font: f });
  p2.drawLine({ start: { x: 0, y: 0 }, end: { x: 100, y: 100 }, thickness: 1 });
  w('plan.pdf', await pdf.save());
}

// DXF mit LWPOLYLINE (Bulge), ARC, CIRCLE, Block-INSERT, MTEXT, Layerfarbe
w('zeichnung.dxf', [
  '0','SECTION','2','TABLES','0','TABLE','2','LAYER','70','2',
  '0','LAYER','2','WAND','70','0','62','1','6','CONTINUOUS',
  '0','LAYER','2','TUER','70','0','62','3','6','CONTINUOUS','0','ENDTAB','0','ENDSEC',
  '0','SECTION','2','BLOCKS',
  '0','BLOCK','8','0','2','TUERBLOCK','70','0','10','0','20','0','30','0',
  '0','LINE','8','TUER','10','0','20','0','30','0','11','900','21','0','31','0',
  '0','ARC','8','TUER','10','0','20','0','30','0','40','900','50','0','51','90',
  '0','ENDBLK','8','0','0','ENDSEC',
  '0','SECTION','2','ENTITIES',
  '0','LWPOLYLINE','8','WAND','90','4','70','1','10','0','20','0','10','5000','20','0','10','5000','20','4000','42','1','10','0','20','4000',
  '0','CIRCLE','8','0','10','2500','20','2000','30','0','40','300',
  '0','INSERT','8','TUER','2','TUERBLOCK','10','1000','20','0','30','0','50','90',
  '0','MTEXT','8','0','10','200','20','3800','30','0','40','250','1','Wohnen \\PKüche',
  '0','TEXT','8','0','10','200','20','200','30','0','40','200','1','Raum 1 %%c 20',
  '0','ENDSEC','0','EOF',''].join('\r\n'));

// SVG mit Pfad (Kurve, Bogen), Gruppe mit Transform, Kreis, Text
w('logo.svg', `<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="100mm" viewBox="0 0 200 100">
<rect x="10" y="10" width="80" height="40" fill="none" stroke="#000"/>
<path d="M100 50 C120 10 160 10 180 50 A20 20 0 0 1 140 50 Z" fill="#c00"/>
<g transform="translate(50 75) rotate(45)"><line x1="-10" y1="0" x2="10" y2="0" stroke="blue"/></g>
<circle cx="150" cy="80" r="10" fill="none" stroke="green"/>
<text x="20" y="90" font-size="8">Öffnung Ø 20</text>
</svg>`);

// Daten
w('kunden.csv', '﻿Name;Ort;Betrag;Aktiv\r\nMüller;Zürich;1234,50;true\r\nSchmid;"Bern; Altstadt";99;false\r\n"Meier ""Hans""";Basel;0,5;true\r\n');
w('projekt.json', JSON.stringify({ projekt: 'OpenLux', version: 3, raeume: [{ name: 'Büro', flaeche: 22.04, leuchten: { typ: 'Panel', anzahl: 6 } }, { name: 'Küche', flaeche: 12.5, leuchten: { typ: 'Downlight', anzahl: 4 } }] }, null, 2));
w('config.yaml', 'server:\n  host: nas.local\n  ports: [80, 443]\nbenutzer:\n  - name: anna\n    rolle: admin\n  - name: ben\n    rolle: gast\n');
w('katalog.xml', '<?xml version="1.0"?><katalog><artikel id="1"><name>Panel 60</name><preis>89.5</preis></artikel><artikel id="2"><name>Downlight</name><preis>45</preis></artikel></katalog>');
{
  const wb = XLSX.utils.book_new();
  XLSX.utils.book_append_sheet(wb, XLSX.utils.json_to_sheet([{ Raum: 'Büro', Lux: 500 }, { Raum: 'Flur', Lux: 100 }]), 'Räume');
  XLSX.utils.book_append_sheet(wb, XLSX.utils.json_to_sheet([{ Typ: 'Panel', W: 30 }]), 'Leuchten');
  w('liste.xlsx', XLSX.write(wb, { type: 'buffer', bookType: 'xlsx' }));
}
w('notiz.md', '# Einkauf\n\nFür die **Werkstatt** brauchen wir:\n\n- Schrauben M6\n- Kabel 3×1.5 mm²\n  - rot\n  - blau\n\n| Teil | Anzahl |\n|---|---|\n| Dübel | 20 |\n\n```\ncode zeile\n```\n');
w('seite.html', '<html><body><h1>Titel</h1><p>Ein <a href="https://example.org">Link</a> und Text.</p><script>alert(1)</script><ul><li>eins</li><li>zwei</li></ul></body></html>');

// 3D: STL (ASCII, Tetraeder) und OBJ
w('teil.stl', `solid t
facet normal 0 0 -1
 outer loop
  vertex 0 0 0
  vertex 10 0 0
  vertex 0 10 0
 endloop
endfacet
facet normal 0 -1 0
 outer loop
  vertex 0 0 0
  vertex 0 0 10
  vertex 10 0 0
 endloop
endfacet
facet normal -1 0 0
 outer loop
  vertex 0 0 0
  vertex 0 10 0
  vertex 0 0 10
 endloop
endfacet
facet normal 1 1 1
 outer loop
  vertex 10 0 0
  vertex 0 0 10
  vertex 0 10 0
 endloop
endfacet
endsolid t
`);
w('wuerfel.obj', 'v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\nf 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 5 1 4 8\n');

// Audio/Video mit dem echten ffmpeg
execFileSync(ffmpeg, ['-hide_banner', '-loglevel', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc=duration=2:size=320x240:rate=15', '-f', 'lavfi', '-i', 'sine=frequency=440:duration=2', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-shortest', path.join(D, 'clip.mp4')]);
execFileSync(ffmpeg, ['-hide_banner', '-loglevel', 'error', '-y', '-f', 'lavfi', '-i', 'sine=frequency=330:duration=3', path.join(D, 'ton.wav')]);
console.log('ok', fs.readdirSync(D).join(', '));
