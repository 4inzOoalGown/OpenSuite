import { mkdirSync, writeFileSync, utimesSync } from 'node:fs';
import { dirname, join } from 'node:path';

const table = new Uint32Array(256).map((_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = table[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

export function zip(entries) {
  const locals = [];
  const central = [];
  let offset = 0;
  for (const [name, content] of entries) {
    const n = Buffer.from(name, 'utf8');
    const data = Buffer.from(content, 'utf8');
    const crc = crc32(data);
    const h = Buffer.alloc(30);
    h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(20, 4); h.writeUInt16LE(0x0800, 6); h.writeUInt16LE(0, 8);
    h.writeUInt16LE(0, 10); h.writeUInt16LE(0x21, 12); h.writeUInt32LE(crc, 14); h.writeUInt32LE(data.length, 18); h.writeUInt32LE(data.length, 22);
    h.writeUInt16LE(n.length, 26); h.writeUInt16LE(0, 28);
    const c = Buffer.alloc(46);
    c.writeUInt32LE(0x02014b50, 0); c.writeUInt16LE(20, 4); c.writeUInt16LE(20, 6); c.writeUInt16LE(0x0800, 8); c.writeUInt16LE(0, 10);
    c.writeUInt16LE(0, 12); c.writeUInt16LE(0x21, 14); c.writeUInt32LE(crc, 16); c.writeUInt32LE(data.length, 20); c.writeUInt32LE(data.length, 24);
    c.writeUInt16LE(n.length, 28); c.writeUInt32LE(offset, 42);
    locals.push(h, n, data);
    central.push(c, n);
    offset += 30 + n.length + data.length;
  }
  const cd = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(entries.length, 8); end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(cd.length, 12); end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, cd, end]);
}

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

export function docx(paragraphs) {
  const body = paragraphs.map((p) => p === '\f' ? '<w:p><w:r><w:br w:type="page"/></w:r></w:p>' : `<w:p><w:r><w:t xml:space="preserve">${esc(p)}</w:t></w:r></w:p>`).join('');
  return zip([
    ['[Content_Types].xml', '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'],
    ['word/document.xml', `<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>${body}</w:body></w:document>`],
  ]);
}

export function pdf(pages) {
  const objs = [];
  const pageIds = pages.map((_, i) => 4 + i * 2);
  objs[1] = '<< /Type /Catalog /Pages 2 0 R >>';
  objs[2] = `<< /Type /Pages /Kids [${pageIds.map((i) => `${i} 0 R`).join(' ')}] /Count ${pages.length} >>`;
  objs[3] = '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>';
  pages.forEach((lines, i) => {
    const text = lines.map((l, j) => `${j ? '0 -16 Td ' : ''}(${l.replace(/[\\()]/g, (m) => '\\' + m)}) Tj`).join('\n');
    const stream = `BT /F1 11 Tf 72 740 Td\n${text}\nET`;
    objs[pageIds[i]] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents ${pageIds[i] + 1} 0 R >>`;
    objs[pageIds[i] + 1] = `<< /Length ${Buffer.byteLength(stream, 'latin1')} >>\nstream\n${stream}\nendstream`;
  });
  let out = '%PDF-1.4\n';
  const offs = [];
  for (let i = 1; i < objs.length; i++) {
    offs[i] = Buffer.byteLength(out, 'latin1');
    out += `${i} 0 obj\n${objs[i]}\nendobj\n`;
  }
  const xref = Buffer.byteLength(out, 'latin1');
  out += `xref\n0 ${objs.length}\n0000000000 65535 f \n${offs.slice(1).map((o) => `${String(o).padStart(10, '0')} 00000 n \n`).join('')}`;
  out += `trailer\n<< /Size ${objs.length} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return Buffer.from(out, 'latin1');
}

export const MARKER = 'zebracornsecret';
export const DAY = new Date(Date.UTC(2026, 2, 12, 10, 0, 0));

const filler = (seed, n) => {
  const words = ['ledger', 'river', 'window', 'garden', 'harbour', 'signal', 'meadow', 'copper', 'lantern', 'orbit', 'pepper', 'canvas', 'saddle', 'timber', 'velvet'];
  let x = seed;
  const out = [];
  for (let i = 0; i < n; i++) { x = (x * 1103515245 + 12345) & 0x7fffffff; out.push(words[x % words.length]); }
  return out.join(' ');
};

export function makeCorpus(root) {
  const w = (rel, data) => { const p = join(root, rel); mkdirSync(dirname(p), { recursive: true }); writeFileSync(p, data); utimesSync(p, DAY, DAY); return p; };
  w('manuals/heat-pump.pdf', pdf([
    ['Heat pump installation manual', 'Mount the outdoor unit on a level concrete base.', 'Keep thirty centimetres of free space around the fan.'],
    ['Service schedule', 'The compressor maintenance interval is eighteen months.', 'Replace the refrigerant filter during every compressor service.'],
  ]));
  w('contracts/lease.docx', docx([
    'Mietvertrag für die Wohnung an der Seestrasse 12.',
    'Die Kündigungsfrist beträgt drei Monate auf das Ende eines Quartals.',
    '\f',
    'Die Nebenkosten werden jährlich abgerechnet.',
  ]));
  w('notes/garden.md', `# Garden plan\n\nPlant the tomatoes after the last frost in May.\nWater the raspberries twice a week.\n\nThe shed code is ${MARKER}.\n`);
  w('notes/travel.html', '<html><head><title>Travel checklist</title></head><body><h1>Travel checklist</h1><p>Pack the passport, the rail pass and the charger.</p><p>Book the night train to Vienna two weeks ahead.</p></body></html>');
  w('notes/meeting.txt', ['Project meeting minutes', '', 'Decision: the budget review moves to Thursday.', 'Action: Anna prepares the supplier comparison.', 'Action: Ben checks the invoice archive.'].join('\n'));
  w('archive/log.txt', Array.from({ length: 1400 }, (_, i) => `Entry ${i + 1}: ${filler(i + 7, 120)}.`).join('\n\n'));
  w('archive/old-budget.xls', Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 0, 0, 0, 0]));
  w('node_modules/pkg/readme.txt', 'compressor maintenance in a dependency folder that must be excluded');
  return { indexed: 6, problems: 1 };
}

export function makeMore(root) {
  const w = (rel, data) => { const p = join(root, rel); mkdirSync(dirname(p), { recursive: true }); writeFileSync(p, data); utimesSync(p, DAY, DAY); };
  const b64 = Buffer.from('Artikel: Wolfram-Dichtung\nMenge: 12').toString('base64');
  w('mail/offerte.eml', ['From: "Anna Muster" <anna@example.org>', 'To: ben@example.org', 'Subject: =?utf-8?Q?Offerte_f=C3=BCr_die_W=C3=A4rmepumpe?=', 'Date: Thu, 12 Mar 2026 10:15:00 +0100', 'MIME-Version: 1.0', 'Content-Type: multipart/mixed; boundary="b"', '',
    '--b', 'Content-Type: text/html; charset=utf-8', '', '<p>Die Lieferfrist beträgt sechs Wochen.</p><img src="http://127.0.0.1:9/pixel.png"><script>document.title="pwned"</script>',
    '--b', 'Content-Type: text/plain; name="liste.txt"', 'Content-Disposition: attachment; filename="liste.txt"', 'Content-Transfer-Encoding: base64', '', b64, '--b--', ''].join('\r\n'));
  w('briefe/kuendigung.rtf', '{\\rtf1\\ansi\\ansicpg1252{\\fonttbl{\\f0 Arial;}}{\\info{\\title Abo beenden}}Hiermit k\\\'fcndige ich das Zeitungsabonnement.\\par}');
  w('buecher/garten.epub', zip([
    ['META-INF/container.xml', '<container><rootfiles><rootfile full-path="c.opf"/></rootfiles></container>'],
    ['c.opf', '<package><metadata><dc:title xmlns:dc="d">Gartenbuch</dc:title></metadata><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/><item id="b" href="b.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>'],
    ['a.xhtml', '<html><head><title/></head><body><p>Vorwort</p></body></html>'],
    ['b.xhtml', '<html><body><h1>Kompost</h1><p>Eierschalen gehören zerkleinert auf den Komposthaufen.</p></body></html>'],
  ]));
  const rel = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
  const slide = (t) => `<p:sld xmlns:p="p" xmlns:a="a"><p:sp><a:p><a:r><a:t>${t}</a:t></a:r></a:p></p:sp></p:sld>`;
  w('folien/start.pptx', zip([
    ['ppt/presentation.xml', '<p:presentation xmlns:p="p" xmlns:r="r"><p:sldId r:id="r1"/></p:presentation>'],
    ['ppt/_rels/presentation.xml.rels', '<Relationships><Relationship Id="r1" Target="slides/slide1.xml"/></Relationships>'],
    ['ppt/slides/slide1.xml', slide('Projektstart')],
    ['ppt/slides/_rels/slide1.xml.rels', `<Relationships><Relationship Id="r1" Type="${rel}/notesSlide" Target="../notesSlides/n1.xml"/></Relationships>`],
    ['ppt/notesSlides/n1.xml', slide('Sponsoren namentlich verdanken')],
  ]));
  return 4;
}
