// OpenFile: Tests für das Backend (node --test tests/filemanager/)
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const os = require('os');
const http = require('http');
const crypto = require('crypto');
const { Worker } = require('worker_threads');
const { execFileSync, spawnSync } = require('child_process');

const FM = path.join(__dirname, '..', '..', 'electron', 'filemanager');
const safe = require(path.join(FM, 'safe.cjs'));
const fsops = require(path.join(FM, 'fsops.cjs'));
const zip = require(path.join(FM, 'zip.cjs'));
const { Queue, makeOps } = require(path.join(FM, 'queue.cjs'));
const { History } = require(path.join(FM, 'history.cjs'));
const remote = require(path.join(FM, 'remote.cjs'));
const storage = require(path.join(FM, '..', 'storage.cjs'));

const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'openfile-test-'));
fs.chmodSync(tmpRoot, 0o755);
test.after(() => fs.rmSync(tmpRoot, { recursive: true, force: true }));
const T = (...p) => path.join(tmpRoot, ...p);
const sha = (f) => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
const trashed = [];
const shell = { trashItem: async (p) => { trashed.push(p); fs.rmSync(p, { recursive: true, force: true }); } };

function setup() {
  const events = [];
  const history = new History(T('hist-' + Math.random().toString(36).slice(2) + '.jsonl'), (m) => events.push(m));
  const queue = new Queue({ emit: (m) => events.push(m), history, shell });
  return { queue, history, events, ops: makeOps(queue, { shell }) };
}
const waitOp = (queue, id, onConflict) => new Promise((resolve) => {
  const iv = setInterval(() => {
    const op = queue.ops.get(id);
    if (op.conflict && onConflict && op.decide) onConflict(op);
    if (['fertig', 'fehler', 'abgebrochen'].includes(op.status)) { clearInterval(iv); resolve(op); }
  }, 5);
});
function job(name, args, onMsg) {
  return new Promise((resolve, reject) => {
    const w = new Worker(path.join(FM, 'worker.cjs'), { workerData: { job: name, args } });
    const partial = [];
    w.on('message', (m) => { onMsg?.(m); if (m.type === 'partial') partial.push(...m.items); if (m.type === 'done') resolve({ ...m.result, partial }); if (m.type === 'error') reject(new Error(m.message)); });
    w.on('error', reject);
  });
}

test('Namen und Pfade werden geprüft', () => {
  assert.equal(safe.nameError('ok.txt'), '');
  assert.ok(safe.nameError('..'));
  assert.ok(safe.nameError('a/b'));
  assert.ok(safe.nameError(''));
  assert.ok(safe.nameError('x'.repeat(256)));
  assert.throws(() => safe.childOf(tmpRoot, '../böse'), /Ungültig|Zeichen|Schrägstrich/);
  assert.throws(() => safe.safeRelJoin(tmpRoot, '../../etc/passwd'), /Unsicher/);
  assert.throws(() => safe.safeRelJoin(tmpRoot, 'a/../../x'), /Unsicher/);
  assert.equal(safe.safeRelJoin(tmpRoot, 'a/b/c.txt'), T('a', 'b', 'c.txt'));
  assert.throws(() => safe.absPath('relativ/pfad'), /vollständig/);
  assert.throws(() => safe.absPath('/a\0b'), /ungültige/);
  assert.equal(safe.isInside('/a/b', '/a/b/c'), true);
  assert.equal(safe.isInside('/a/b', '/a/bc'), false);
  assert.equal(safe.uniqueName('a.txt', (n) => ['a.txt', 'a (2).txt'].includes(n)), 'a (3).txt');
});

test('100 000 Einträge: Ordner wird vollständig und in Teilen gelesen', async (t) => {
  const d = T('gross');
  fs.mkdirSync(d);
  const t0 = Date.now();
  for (let i = 0; i < 100000; i++) fs.writeFileSync(path.join(d, `datei-${String(i).padStart(6, '0')}.txt`), i % 100 === 0 ? 'x'.repeat(i % 977) : '');
  const made = Date.now() - t0;
  let chunks = 0, n = 0;
  const t1 = Date.now();
  const r = await fsops.listDir(d, { chunk: 5000, onChunk: (items) => { chunks++; n += items.length; } });
  const ms = Date.now() - t1;
  t.diagnostic(`100 000 Dateien angelegt in ${made} ms, gelesen in ${ms} ms (${chunks} Teile)`);
  assert.equal(r.total, 100000);
  assert.equal(n, 100000);
  assert.ok(chunks >= 20);
  const before = process.memoryUsage().heapUsed;
  await fsops.listDir(d, { chunk: 2000, onChunk: () => {} });
  t.diagnostic(`Heap-Zuwachs beim Lesen ohne Sammeln: ${Math.round((process.memoryUsage().heapUsed - before) / 1048576)} MB`);
});

test('Unicode, lange Pfade, Verknüpfungsschleife', async () => {
  const d = T('unicode');
  const names = ['Ärger über Öl.txt', '日本語ファイル.md', 'emoji 🎉.png', 'ﬁle-ligatur', 'Ελληνικά', 'נתונים.csv'];
  fs.mkdirSync(d);
  for (const n of names) fs.writeFileSync(path.join(d, n), n);
  let deep = d;
  while (deep.length < 1200) { deep = path.join(deep, 'sehr-langer-ordnername-' + 'x'.repeat(40)); }
  fs.mkdirSync(deep, { recursive: true });
  fs.writeFileSync(path.join(deep, 'tief.txt'), 'tief');
  fs.symlinkSync(d, path.join(d, 'schleife'));
  const items = [];
  await fsops.listDir(d, { onChunk: (x) => items.push(...x) });
  for (const n of names) assert.ok(items.some((x) => x.n === n), n);
  const loop = items.find((x) => x.n === 'schleife');
  assert.equal(loop.l, 1);
  assert.equal(loop.d, 1);
  const r = await job('analyze', { root: d });
  assert.equal(r.links, 1);
  assert.ok(r.count < 1000, 'Schleife wurde nicht verfolgt');
  const s = await job('search', { roots: [d], name: 'tief.txt' });
  assert.equal(s.partial.length, 1);
  assert.ok(s.partial[0].path.length > 1200);
});

test('Kopieren: Konflikte werden nie still überschrieben', async () => {
  const { queue, ops } = setup();
  const a = T('k-quelle'), b = T('k-ziel');
  fs.mkdirSync(path.join(a, 'sub'), { recursive: true });
  fs.mkdirSync(b);
  fs.writeFileSync(path.join(a, 'eins.txt'), 'neu');
  fs.writeFileSync(path.join(a, 'sub', 'zwei.txt'), 'zwei');
  fs.writeFileSync(path.join(b, 'eins.txt'), 'alt');
  const seen = [];
  let op = await waitOp(queue, ops.copy([path.join(a, 'eins.txt')], b, { policy: 'ask' }), (o) => { seen.push(o.conflict); queue.decide(o.id, 'skip'); });
  assert.equal(op.status, 'fertig');
  assert.equal(seen.length, 1);
  assert.equal(fs.readFileSync(path.join(b, 'eins.txt'), 'utf8'), 'alt');
  op = await waitOp(queue, ops.copy([path.join(a, 'eins.txt')], b, { policy: 'rename' }));
  assert.equal(fs.readFileSync(path.join(b, 'eins (2).txt'), 'utf8'), 'neu');
  assert.equal(fs.readFileSync(path.join(b, 'eins.txt'), 'utf8'), 'alt');
  op = await waitOp(queue, ops.copy([path.join(a, 'eins.txt')], b, { policy: 'overwrite', verify: true }));
  assert.equal(fs.readFileSync(path.join(b, 'eins.txt'), 'utf8'), 'neu');
  op = await waitOp(queue, ops.copy([a], b, { policy: 'skip', verify: true }));
  assert.equal(op.status, 'fertig');
  assert.equal(fs.readFileSync(path.join(b, 'k-quelle', 'sub', 'zwei.txt'), 'utf8'), 'zwei');
  assert.throws(() => ops.copy([a], path.join(a, 'sub')), /in sich selbst/);
  op = await waitOp(queue, ops.copy([path.join(a, 'eins.txt')], a, {}));
  assert.ok(fs.existsSync(path.join(a, 'eins - Kopie.txt')));
  assert.deepEqual(fs.readdirSync(b).filter((n) => n.startsWith('.openfile')), []);
});

test('Abbrechen mitten in einer grossen Datei hinterlässt keine Reste', async () => {
  const { queue, ops } = setup();
  const src = T('gross.bin'), dst = T('abbruch-ziel');
  fs.mkdirSync(dst);
  const fd = fs.openSync(src, 'w'); fs.ftruncateSync(fd, 1024 * 1048576); fs.closeSync(fd);
  const id = ops.copy([src], dst, { verify: true });
  await new Promise((r) => { const iv = setInterval(() => { if (queue.ops.get(id).bytesDone > 20 * 1048576) { clearInterval(iv); r(); } }, 2); });
  queue.cancel(id);
  const op = await waitOp(queue, id);
  assert.equal(op.status, 'abgebrochen');
  assert.deepEqual(fs.readdirSync(dst), []);
  fs.rmSync(src);
});

test('Verschieben und Rückgängig, Umbenennen mehrerer Dateien', async () => {
  const { queue, ops, history } = setup();
  const a = T('v-a'), b = T('v-b');
  fs.mkdirSync(a); fs.mkdirSync(b);
  fs.writeFileSync(path.join(a, 'x.txt'), 'x');
  const op = await waitOp(queue, ops.move([path.join(a, 'x.txt')], b, {}));
  assert.equal(op.status, 'fertig');
  assert.ok(fs.existsSync(path.join(b, 'x.txt')));
  const u = await history.undo(null, shell);
  assert.equal(u.done, 1);
  assert.ok(fs.existsSync(path.join(a, 'x.txt')));
  for (const n of ['1.jpg', '2.jpg', '3.jpg']) fs.writeFileSync(path.join(a, n), n);
  const done = await fsops.renameMany([{ from: path.join(a, '1.jpg'), to: '2.jpg' }, { from: path.join(a, '2.jpg'), to: '3.jpg' }, { from: path.join(a, '3.jpg'), to: '1.jpg' }]);
  assert.equal(done.length, 3);
  assert.equal(fs.readFileSync(path.join(a, '2.jpg'), 'utf8'), '1.jpg');
  await assert.rejects(fsops.renameMany([{ from: path.join(a, '1.jpg'), to: 'x.txt' }]), /gibt es schon/);
  await assert.rejects(fsops.renameMany([{ from: path.join(a, '1.jpg'), to: 'q' }, { from: path.join(a, '2.jpg'), to: 'q' }]), /denselben Namen/);
});

test('Verschieben mit Überspringen behält die Quelle, Rückgängig trifft nur Verschobenes', async () => {
  const { queue, ops, history } = setup();
  const a = T('m-a'), b = T('m-b');
  fs.mkdirSync(path.join(a, 'fotos'), { recursive: true }); fs.mkdirSync(path.join(b, 'fotos'), { recursive: true });
  fs.writeFileSync(path.join(a, 'fotos', 'eins.jpg'), 'QUELLE'); fs.writeFileSync(path.join(a, 'fotos', 'zwei.jpg'), 'zwei');
  fs.writeFileSync(path.join(b, 'fotos', 'eins.jpg'), 'ZIEL'); fs.writeFileSync(path.join(b, 'fotos', 'alt.jpg'), 'alt');
  const op = await waitOp(queue, ops.move([path.join(a, 'fotos')], b, { policy: 'skip' }));
  assert.equal(op.status, 'fertig');
  assert.equal(fs.readFileSync(path.join(a, 'fotos', 'eins.jpg'), 'utf8'), 'QUELLE');
  assert.equal(fs.readFileSync(path.join(b, 'fotos', 'eins.jpg'), 'utf8'), 'ZIEL');
  assert.ok(fs.existsSync(path.join(b, 'fotos', 'zwei.jpg')));
  await history.undo(null, shell);
  assert.ok(fs.existsSync(path.join(a, 'fotos', 'zwei.jpg')));
  assert.deepEqual(fs.readdirSync(path.join(b, 'fotos')).sort(), ['alt.jpg', 'eins.jpg']);
  const op2 = await waitOp(queue, ops.move([path.join(a, 'fotos', 'eins.jpg')], path.join(b, 'fotos'), { policy: 'rename' }));
  assert.equal(op2.status, 'fertig');
  assert.equal(fs.readFileSync(path.join(b, 'fotos', 'eins (2).jpg'), 'utf8'), 'QUELLE');
  await history.undo(null, shell);
  assert.equal(fs.readFileSync(path.join(a, 'fotos', 'eins.jpg'), 'utf8'), 'QUELLE');
  assert.equal(fs.readFileSync(path.join(b, 'fotos', 'eins.jpg'), 'utf8'), 'ZIEL');
});

test('Gleicher Ordner über anderen Pfad, Gross/klein, Wiederholen am richtigen Ort', { skip: process.platform === 'win32' }, async () => {
  const { queue, ops } = setup();
  const real = T('s-real'); fs.mkdirSync(real); fs.symlinkSync(real, T('s-link'));
  fs.writeFileSync(path.join(real, 'arbeit.docx'), 'wichtig');
  const op = await waitOp(queue, ops.move([path.join(T('s-link'), 'arbeit.docx')], real, { policy: 'overwrite' }));
  assert.equal(op.status, 'fertig');
  assert.equal(fs.readFileSync(path.join(real, 'arbeit.docx'), 'utf8'), 'wichtig');
  fs.writeFileSync(path.join(real, 'readme'), 'klein'); fs.writeFileSync(path.join(real, 'README'), 'GROSS');
  await assert.rejects(fsops.rename(path.join(real, 'readme'), 'README'), /gibt es/);
  assert.equal(fs.readFileSync(path.join(real, 'README'), 'utf8'), 'GROSS');
});

test('Archiv-Einträge werden nie als Optionen an tar übergeben', { skip: process.platform === 'win32' || !fs.existsSync('/usr/bin/tar') }, async () => {
  const { queue, ops } = setup();
  const d = T('tar-evil'); fs.mkdirSync(path.join(d, 'in'), { recursive: true });
  fs.writeFileSync(path.join(d, 'in', 'p.sh'), `touch ${path.join(d, 'PWNED')}\n`);
  fs.writeFileSync(path.join(d, 'in', '--to-command=sh'), '');
  execFileSync('tar', ['-cf', path.join(d, 'evil.tar'), '-C', path.join(d, 'in'), 'p.sh', '--', '--to-command=sh']);
  const op = await waitOp(queue, ops.extract(path.join(d, 'evil.tar'), path.join(d, 'out'), { entries: ['--to-command=sh'] }));
  assert.ok(!fs.existsSync(path.join(d, 'PWNED')));
  assert.notEqual(op.status, 'abgebrochen');
});

test('Papierkorb und endgültiges Löschen nur mit Bestätigung', async () => {
  const { queue, ops } = setup();
  const d = T('weg'); fs.mkdirSync(path.join(d, 'innen'), { recursive: true }); fs.writeFileSync(path.join(d, 'innen', 'a'), 'a');
  fs.symlinkSync('/', path.join(d, 'innen', 'wurzel'));
  assert.throws(() => ops.remove([d]), /bestätigt/);
  assert.throws(() => ops.remove(['/'], true), /Laufwerk/);
  const op = await waitOp(queue, ops.remove([d], true));
  assert.equal(op.status, 'fertig');
  assert.ok(!fs.existsSync(d));
  assert.ok(fs.existsSync('/etc'), 'Verknüpfung wurde nicht verfolgt');
  const f = T('papierkorb.txt'); fs.writeFileSync(f, '1');
  await waitOp(queue, ops.trash([f]));
  assert.ok(trashed.includes(f));
});

test('ZIP: packen, lesen, entpacken, Prüfsummen stimmen', async () => {
  const { queue, ops } = setup();
  const src = T('zip-quelle');
  fs.mkdirSync(path.join(src, 'Ordner ä'), { recursive: true });
  fs.writeFileSync(path.join(src, 'Ordner ä', 'text.txt'), 'Hallo Welt '.repeat(1000));
  fs.writeFileSync(path.join(src, 'zufall.bin'), crypto.randomBytes(300000));
  fs.writeFileSync(path.join(src, 'leer.txt'), '');
  const out = T('archiv.zip');
  let op = await waitOp(queue, ops.compress([src], out, {}));
  assert.equal(op.status, 'fertig', JSON.stringify(op.errors));
  const l = await zip.list(out);
  assert.ok(l.entries.some((e) => e.name === 'zip-quelle/Ordner ä/text.txt'));
  const unz = spawnSync('python3', ['-c', 'import zipfile,sys; z=zipfile.ZipFile(sys.argv[1]); print(z.testzip()); print(len(z.namelist()))', out], { encoding: 'utf8' });
  if (unz.status === 0) assert.match(unz.stdout, /^None/);
  const dst = T('zip-ziel');
  op = await waitOp(queue, ops.extract(out, dst, {}));
  assert.equal(op.status, 'fertig', JSON.stringify(op.errors));
  for (const f of ['Ordner ä/text.txt', 'zufall.bin', 'leer.txt']) assert.equal(sha(path.join(dst, 'zip-quelle', f)), sha(path.join(src, f)));
  op = await waitOp(queue, ops.extract(out, dst, { policy: 'ask' }), (o) => queue.decide(o.id, 'skip', true));
  assert.equal(fs.readFileSync(path.join(dst, 'zip-quelle', 'Ordner ä', 'text.txt'), 'utf8').length, 11000);
  const part = await zip.readEntry(out, l.entries.find((e) => e.name.endsWith('text.txt')), 100);
  assert.equal(part.truncated, true);
  assert.equal(part.data.length, 100);
});

test('ZIP: Pfad aus dem Archiv heraus (Zip Slip) und beschädigte Daten werden abgewiesen', async () => {
  const { queue, ops } = setup();
  const py = spawnSync('python3', ['-c', `
import zipfile,sys
z=zipfile.ZipFile(sys.argv[1],'w',zipfile.ZIP_DEFLATED)
z.writestr('../ausbruch.txt','boese'); z.writestr('ok/gut.txt','gut'*100); z.writestr('/absolut.txt','x'); z.close()`, T('slip.zip')]);
  if (py.status !== 0) return;
  const dst = T('slip-ziel');
  const op = await waitOp(queue, ops.extract(T('slip.zip'), dst, {}));
  assert.ok(!fs.existsSync(T('ausbruch.txt')));
  assert.ok(op.errors.some((e) => /Unsicher/.test(e.msg)));
  assert.ok(fs.existsSync(path.join(dst, 'ok', 'gut.txt')));
  assert.ok(fs.existsSync(path.join(dst, 'absolut.txt')));
  const buf = fs.readFileSync(T('slip.zip'));
  const l = await zip.list(T('slip.zip'));
  const e = l.entries.find((x) => x.name === 'ok/gut.txt');
  const h = buf.readUInt16LE(e.lho + 26) + buf.readUInt16LE(e.lho + 28);
  buf[e.lho + 30 + h + 2] ^= 0xff;
  fs.writeFileSync(T('kaputt.zip'), buf);
  await assert.rejects(zip.readEntry(T('kaputt.zip'), e), /CRC|invalid|beschädigt|incorrect/i);
});

test('Analyse, Suche, Duplikate, Vergleich, Prüfsummen', async () => {
  const d = T('werkzeuge');
  fs.mkdirSync(path.join(d, 'a', 'leer', 'auch-leer'), { recursive: true });
  fs.mkdirSync(path.join(d, 'b'));
  fs.writeFileSync(path.join(d, 'a', 'eins.txt'), 'Inhalt mit Suchwort Zebra');
  fs.writeFileSync(path.join(d, 'b', 'kopie.txt'), 'Inhalt mit Suchwort Zebra');
  fs.writeFileSync(path.join(d, 'b', 'gross.dat'), Buffer.alloc(200000, 7));
  fs.writeFileSync(path.join(d, 'b', 'anders.dat'), Buffer.alloc(200000, 8));
  fs.linkSync(path.join(d, 'b', 'gross.dat'), path.join(d, 'a', 'hardlink.dat'));
  const an = await job('analyze', { root: d });
  assert.equal(an.tree.size, 25 + 25 + 200000 * 3);
  assert.equal(an.empty.length, 1);
  assert.ok(an.empty[0].path.endsWith('leer'));
  assert.equal(an.large[0].size, 200000);
  const s1 = await job('search', { roots: [d], name: '*.txt' });
  assert.equal(s1.found, 2);
  const s2 = await job('search', { roots: [d], text: 'zebra' });
  assert.equal(s2.found, 2);
  const s3 = await job('search', { roots: [d], exts: ['dat'], minSize: 1000 });
  assert.equal(s3.found, 3);
  const du = await job('dupes', { roots: [d] });
  assert.equal(du.groups.length, 1, 'Hardlinks sind keine Duplikate');
  assert.equal(du.groups[0].files.length, 2);
  const cs = await job('checksums', { files: [path.join(d, 'a', 'eins.txt')], algos: ['md5', 'sha256', 'crc32'] });
  assert.equal(cs.rows[0].sums.sha256, crypto.createHash('sha256').update('Inhalt mit Suchwort Zebra').digest('hex'));
  assert.equal(cs.rows[0].sums.crc32, (require('zlib').crc32('Inhalt mit Suchwort Zebra') >>> 0).toString(16).padStart(8, '0'));
  const cf = await job('compareFiles', { a: path.join(d, 'b', 'gross.dat'), b: path.join(d, 'b', 'anders.dat') });
  assert.equal(cf.equal, false); assert.equal(cf.first, 0);
  const l = T('cmp-l'), r = T('cmp-r');
  for (const x of [l, r]) fs.mkdirSync(x);
  fs.writeFileSync(path.join(l, 'gleich'), '1'); fs.writeFileSync(path.join(r, 'gleich'), '1');
  fs.writeFileSync(path.join(l, 'nurlinks'), '1'); fs.writeFileSync(path.join(r, 'nurrechts'), '1');
  fs.writeFileSync(path.join(l, 'anders'), '12'); fs.writeFileSync(path.join(r, 'anders'), '1');
  const cd = await job('compareDirs', { left: l, right: r, mode: 'inhalt' });
  const st = Object.fromEntries(cd.rows.map((x) => [x.rel, x.status]));
  assert.equal(st.gleich, 'gleich'); assert.equal(st.nurlinks, 'nur-links'); assert.equal(st.nurrechts, 'nur-rechts'); assert.match(st.anders, /neuer/);
  const idx = T('index.gz');
  const bi = await job('buildIndex', { root: d, file: idx });
  assert.ok(bi.count >= 8);
  const qi = await job('queryIndex', { files: [idx], q: { name: 'kopie' } });
  assert.equal(qi.found, 1);
});

test('Fehlende Rechte: Ordner wird gemeldet, Rest wird kopiert', { skip: process.platform === 'win32' }, async (t) => {
  const d = T('rechte');
  fs.mkdirSync(path.join(d, 'gesperrt'), { recursive: true });
  fs.writeFileSync(path.join(d, 'frei.txt'), 'frei');
  fs.writeFileSync(path.join(d, 'gesperrt', 'geheim.txt'), 'geheim');
  fs.chmodSync(path.join(d, 'gesperrt'), 0o000);
  fs.mkdirSync(T('rechte-ziel')); fs.chmodSync(T('rechte-ziel'), 0o777);
  const script = `
    const path=require('path'); const { Queue, makeOps } = require(${JSON.stringify(path.join(FM, 'queue.cjs'))});
    const fsops = require(${JSON.stringify(path.join(FM, 'fsops.cjs'))});
    const q = new Queue({ emit(){}, history: { add(){} }, shell: {} }); const ops = makeOps(q, { shell: {} });
    (async () => {
      let listErr = ''; try { await fsops.listDir(${JSON.stringify(path.join(d, 'gesperrt'))}); } catch (e) { listErr = e.message; }
      const id = ops.copy([${JSON.stringify(d)}], ${JSON.stringify(T('rechte-ziel'))}, { policy: 'skip' });
      const iv = setInterval(() => { const o = q.ops.get(id); if (['fertig','fehler','abgebrochen'].includes(o.status)) { clearInterval(iv); console.log(JSON.stringify({ status: o.status, errors: o.errors, listErr })); } }, 5);
    })();`;
  let r;
  if (process.getuid && process.getuid() === 0) {
    const setpriv = ['/usr/bin/setpriv', '/bin/setpriv'].find((f) => fs.existsSync(f));
    if (!setpriv) return t.skip('setpriv fehlt');
    r = spawnSync(setpriv, ['--reuid=65534', '--regid=65534', '--clear-groups', process.execPath, '-e', script], { encoding: 'utf8' });
  } else r = spawnSync(process.execPath, ['-e', script], { encoding: 'utf8' });
  fs.chmodSync(path.join(d, 'gesperrt'), 0o755);
  const out = JSON.parse(r.stdout.trim().split('\n').pop());
  assert.match(out.listErr, /Keine Berechtigung/);
  assert.equal(out.status, 'fehler');
  assert.ok(out.errors.some((e) => /Keine Berechtigung/.test(e.msg)));
  assert.equal(fs.readFileSync(T('rechte-ziel', 'rechte', 'frei.txt'), 'utf8'), 'frei');
});

test('WebDAV: abgebrochene Verbindung wird erkannt, keine Teildatei bleibt liegen', async () => {
  const body = crypto.randomBytes(400000);
  const srv = http.createServer((req, res) => {
    if (req.url.includes('abbruch')) { res.writeHead(200, { 'Content-Length': body.length }); res.write(body.subarray(0, 100000)); setTimeout(() => req.socket.destroy(), 30); return; }
    res.writeHead(200, { 'Content-Length': body.length }); res.end(body);
  });
  await new Promise((r) => srv.listen(0, '127.0.0.1', r));
  const url = `http://127.0.0.1:${srv.address().port}/`;
  const { queue } = setup();
  const r = remote.makeRemoteOps(queue);
  const dst = T('dav-ziel'); fs.mkdirSync(dst);
  let op = await waitOp(queue, r.davDownload({ url }, [{ path: 'abbruch.bin', name: 'abbruch.bin', size: body.length }], dst, {}));
  assert.equal(op.status, 'fehler');
  assert.match(op.errors[0].msg, /unterbrochen|aborted|reset|socket/i);
  assert.deepEqual(fs.readdirSync(dst), []);
  op = await waitOp(queue, r.davDownload({ url }, [{ path: 'ganz.bin', name: 'ganz.bin', size: body.length }], dst, {}));
  assert.equal(op.status, 'fertig', JSON.stringify(op.errors));
  assert.ok(fs.readFileSync(path.join(dst, 'ganz.bin')).equals(body));
  const ac = new AbortController();
  const p = storage.dav({ url }, 'GET', 'ganz.bin', { toFile: path.join(dst, 'x'), signal: ac.signal });
  ac.abort();
  await assert.rejects(p, /Abgebrochen/);
  const diag = await remote.diagnose({ kind: 'webdav', url });
  assert.ok(diag[0].ok && diag[1].ok);
  assert.ok(diag.some((s) => /Verschlüsselung/.test(s.step) && !s.ok));
  srv.close();
  const d2 = await remote.diagnose({ kind: 'webdav', url: 'http://127.0.0.1:1/' });
  assert.equal(d2[1].ok, false);
});

test('Medien-Vorschau: Stream mit Bereichen, nur mit Token und richtigem Host', async () => {
  const media = require(path.join(FM, 'media.cjs'));
  const f = T('film.mp4'); fs.writeFileSync(f, Buffer.from(Array.from({ length: 1000 }, (_, i) => i % 256)));
  const u = await media.url(f);
  const get = (url, headers = {}) => new Promise((resolve, reject) => http.get(url, { headers }, (res) => { const c = []; res.on('data', (x) => c.push(x)); res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body: Buffer.concat(c) })); }).on('error', reject));
  const all = await get(u);
  assert.equal(all.status, 200); assert.equal(all.body.length, 1000); assert.equal(all.headers['content-type'], 'video/mp4');
  const part = await get(u, { Range: 'bytes=100-199' });
  assert.equal(part.status, 206); assert.equal(part.headers['content-range'], 'bytes 100-199/1000'); assert.equal(part.body[0], 100); assert.equal(part.body.length, 100);
  assert.equal((await get(u.replace(/\/[^/]+$/, '/falsch'))).status, 404);
  assert.equal((await get(u, { Host: 'evil.example' })).status, 403);
  await assert.rejects(media.url(T('notiz.txt')), /nicht gefunden|Keine Audio/);
  media.drop(u);
  assert.equal((await get(u)).status, 404);
  media.close();
});

test('SFTP: Ausgabe von ls -la wird gelesen', () => {
  const items = remote.parseLs(`sftp> ls -la "/home"
drwxr-xr-x    5 anna     users        4096 Mar  3 10:12 .
drwxr-xr-x    3 root     root         4096 Jan  1  2024 ..
-rw-r--r--    1 anna     users       12345 Mar  3 10:12 Bericht mit Leerzeichen.pdf
lrwxrwxrwx    1 anna     users          11 Feb  2  2025 link -> /tmp/ziel
drwx------    2 anna     users        4096 Dec 24  2023 .ssh`);
  assert.equal(items.length, 3);
  assert.equal(items[0].n, 'Bericht mit Leerzeichen.pdf');
  assert.equal(items[0].s, 12345);
  assert.equal(items[1].l, 1); assert.equal(items[1].n, 'link');
  assert.equal(items[2].d, 1); assert.equal(items[2].h, 1);
});
