import { createServer } from 'node:http';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const tr = (tag, s) => `${tag}[${s}]`;

export async function startFake() {
  const log = [];
  const server = createServer((req, res) => {
    let body = '';
    req.on('data', (c) => (body += c));
    req.on('end', () => {
      let j = {};
      try { j = body ? JSON.parse(body) : {}; } catch { j = {}; }
      log.push({ method: req.method, path: req.url, auth: req.headers.authorization ?? null, goog: req.headers['x-goog-api-key'] ?? null, body: j });
      const send = (status, v) => { res.writeHead(status, { 'content-type': 'application/json' }); res.end(JSON.stringify(v)); };
      if (req.method === 'GET' && req.url === '/languages') return send(200, [{ code: 'en', name: 'English' }, { code: 'de', name: 'German' }]);
      if (req.method === 'POST' && req.url === '/translate') return send(200, { translatedText: (j.q ?? []).map((x) => tr('LT', x)) });
      if (req.method === 'POST' && req.url === '/v2/translate') {
        if (!String(req.headers.authorization ?? '').startsWith('DeepL-Auth-Key ')) return send(403, { message: 'Forbidden' });
        return send(200, { translations: (j.text ?? []).map((x) => ({ detected_source_language: 'EN', text: tr('DL', x) })) });
      }
      if (req.method === 'POST' && req.url === '/language/translate/v2') {
        if (!req.headers['x-goog-api-key']) return send(403, { error: { message: 'API key missing' } });
        return send(200, { data: { translations: (j.q ?? []).map((x) => ({ translatedText: tr('GT', x) })) } });
      }
      send(404, { error: 'not found' });
    });
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${server.address().port}`;
  return { base, log, close: () => new Promise((r) => server.close(r)) };
}

export const GUIDE = '# Settings\n\nOpen the door.\n\nRun `make install` to build.\n';
export const PO = 'msgid ""\nmsgstr ""\n"Content-Type: text/plain; charset=UTF-8\\n"\n\nmsgid "Settings"\nmsgstr ""\n\nmsgid "Open the door."\nmsgstr ""\n';
export const TMX = '<?xml version="1.0" encoding="UTF-8"?>\n<tmx version="1.4"><header srclang="en" datatype="plaintext" segtype="sentence" adminlang="en" o-tmf="synthetic" creationtool="synthetic" creationtoolversion="1"/><body>\n<tu><tuv xml:lang="en"><seg>Close the window.</seg></tuv><tuv xml:lang="de"><seg>Schliesse das Fenster.</seg></tuv></tu>\n<tu><tuv xml:lang="en"><seg>Save the file.</seg></tuv><tuv xml:lang="de"><seg>Speichere die Datei.</seg></tuv></tu>\n</body></tmx>\n';

const crc32 = (b) => { let c = ~0; for (const x of b) { c ^= x; for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (c & 1 ? 0xedb88320 : 0); } return ~c >>> 0; };

export function zip(files) {
  const local = [];
  const central = [];
  let at = 0;
  for (const [name, text] of files) {
    const n = Buffer.from(name);
    const b = Buffer.from(text);
    const h = Buffer.alloc(26);
    h.writeUInt16LE(20, 0);
    h.writeUInt16LE(33, 8);
    h.writeUInt32LE(crc32(b), 10);
    h.writeUInt32LE(b.length, 14);
    h.writeUInt32LE(b.length, 18);
    h.writeUInt16LE(n.length, 22);
    const pos = Buffer.alloc(14);
    pos.writeUInt32LE(at, 10);
    local.push(Buffer.from('PK\x03\x04', 'latin1'), h, n, b);
    central.push(Buffer.from('PK\x01\x02\x14\x00', 'latin1'), h, pos, n);
    at += 30 + n.length + b.length;
  }
  const c = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.write('PK\x05\x06', 'latin1');
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(c.length, 12);
  end.writeUInt32LE(at, 16);
  return Buffer.concat([...local, c, end]);
}

const OFFICE = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const relsXml = (list) => `<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${list.map(([id, kind, to]) => `<Relationship Id="${id}" Type="${OFFICE}/${kind}" Target="${to}"/>`).join('')}</Relationships>`;
const SHEET = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main';
export const XLSX = [
  ['_rels/.rels', relsXml([['r1', 'officeDocument', 'xl/workbook.xml']])],
  ['xl/workbook.xml', `<workbook xmlns="${SHEET}" xmlns:r="${OFFICE}"><sheets><sheet name="Plan" sheetId="1" r:id="r1"/></sheets></workbook>`],
  ['xl/_rels/workbook.xml.rels', relsXml([['r1', 'worksheet', 'worksheets/sheet1.xml'], ['r2', 'sharedStrings', 'sharedStrings.xml']])],
  ['xl/sharedStrings.xml', `<sst xmlns="${SHEET}"><si><t>Settings</t></si><si><t>Open the door.</t></si></sst>`],
  ['xl/worksheets/sheet1.xml', `<worksheet xmlns="${SHEET}"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>42</v></c></row><row r="2"><c r="A2" t="s"><v>1</v></c><c r="B2" t="str"><f>A1&amp;"x"</f><v>Settingsx</v></c></row></sheetData></worksheet>`],
];
const DRAW = 'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"';
export const PPTX = [
  ['_rels/.rels', relsXml([['r1', 'officeDocument', 'ppt/presentation.xml']])],
  ['ppt/presentation.xml', `<p:presentation ${DRAW} xmlns:r="${OFFICE}"><p:sldIdLst><p:sldId id="256" r:id="r1"/></p:sldIdLst></p:presentation>`],
  ['ppt/_rels/presentation.xml.rels', relsXml([['r1', 'slide', 'slides/slide1.xml']])],
  ['ppt/slides/slide1.xml', `<p:sld ${DRAW}><a:p><a:r><a:t>Settings</a:t></a:r></a:p></p:sld>`],
  ['ppt/slides/_rels/slide1.xml.rels', relsXml([['r1', 'notesSlide', '../notesSlides/notesSlide1.xml']])],
  ['ppt/notesSlides/notesSlide1.xml', `<p:notes ${DRAW}><a:p><a:r><a:t>Open the door.</a:t></a:r></a:p></p:notes>`],
];
const ODF = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"';
export const ODT = [
  ['mimetype', 'application/vnd.oasis.opendocument.text'],
  ['content.xml', `<office:document-content ${ODF}><office:body><office:text><text:h>Settings</text:h><text:p>Open the door.</text:p></office:text></office:body></office:document-content>`],
];
export const REPORT = 'Open the red door; close it. Pay 1,234.50 to {name} now.\n\nVisit https://example.com today.\n\nSave the file.\n\nSave the file.\n';

export function makeDocs(dir) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'guide.md'), GUIDE);
  writeFileSync(join(dir, 'short.md'), 'Settings\n');
  writeFileSync(join(dir, 'app.po'), PO);
  writeFileSync(join(dir, 'notes.rtf'), '{\\rtf1 synthetic}');
  writeFileSync(join(dir, 'memory.tmx'), TMX);
  writeFileSync(join(dir, 'words.csv'), 'source,target\nwindow,Fenster\nfile,Datei\n');
  writeFileSync(join(dir, 'glossary.csv'), 'source;target;note\nTerminal;Terminal;keep\nDocument;Dokument;\n');
  writeFileSync(join(dir, 'report.txt'), REPORT);
  writeFileSync(join(dir, 'plan.xlsx'), zip(XLSX));
  writeFileSync(join(dir, 'talk.pptx'), zip(PPTX));
  writeFileSync(join(dir, 'letter.odt'), zip(ODT));
}
