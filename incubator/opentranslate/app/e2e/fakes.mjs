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

export function makeDocs(dir) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'guide.md'), GUIDE);
  writeFileSync(join(dir, 'short.md'), 'Settings\n');
  writeFileSync(join(dir, 'app.po'), PO);
  writeFileSync(join(dir, 'notes.rtf'), '{\\rtf1 synthetic}');
  writeFileSync(join(dir, 'memory.tmx'), TMX);
  writeFileSync(join(dir, 'words.csv'), 'source,target\nwindow,Fenster\nfile,Datei\n');
  writeFileSync(join(dir, 'glossary.csv'), 'source;target;note\nTerminal;Terminal;keep\nDocument;Dokument;\n');
}
