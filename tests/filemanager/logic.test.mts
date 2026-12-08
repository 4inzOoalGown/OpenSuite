// OpenFile: Tests für die Logik (node --experimental-strip-types --test tests/filemanager/)
import test from 'node:test';
import assert from 'node:assert/strict';
import type { Entry } from '../../src/modules/filemanager/logic.ts';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
const src = stripTypeScriptTypes(readFileSync(new URL('../../src/modules/filemanager/logic.ts', import.meta.url), 'utf8'));
const L: typeof import('../../src/modules/filemanager/logic.ts') = await import('data:text/javascript;base64,' + Buffer.from(src).toString('base64'));
const { applyPattern, baseName, crumbs, diffLines, filterEntries, formatSize, joinPath, kindOf, parentPath, parseChecksumFile, planRename, RENAME_DEFAULTS, sortEntries, squarify } = L;

test('Pfade unter Windows und Linux', () => {
  assert.equal(parentPath('C:\\Users\\Anna'), 'C:\\Users');
  assert.equal(parentPath('C:\\Users'), 'C:\\');
  assert.equal(parentPath('C:\\'), null);
  assert.equal(parentPath('\\\\NAS\\Daten\\Projekte'), '\\\\NAS\\Daten');
  assert.equal(parentPath('\\\\NAS\\Daten'), null);
  assert.equal(parentPath('/home/anna'), '/home');
  assert.equal(parentPath('/home'), '/');
  assert.equal(parentPath('/'), null);
  assert.equal(joinPath('C:\\', 'x'), 'C:\\x');
  assert.equal(joinPath('/home', 'ä ö'), '/home/ä ö');
  assert.equal(baseName('C:\\a\\b.txt'), 'b.txt');
  assert.deepEqual(crumbs('C:\\a\\b').map((c) => c.path), ['C:\\', 'C:\\a', 'C:\\a\\b']);
  assert.deepEqual(crumbs('/x/y').map((c) => c.label), ['/', 'x', 'y']);
});

test('Sortieren natürlich, Ordner zuerst, Filter mit Platzhaltern', () => {
  const e = (name: string, dir = false, size = 0, mtime = 0, hidden = false): Entry => ({ name, path: '/' + name, dir, size, mtime, hidden });
  const list = [e('Datei10.txt', false, 5), e('datei2.txt', false, 50), e('Ordner', true), e('.versteckt', false, 1, 0, true), e('Ärger.pdf', false, 9)];
  assert.deepEqual(sortEntries(list, 'name', false).map((x) => x.name), ['Ordner', '.versteckt', 'Ärger.pdf', 'datei2.txt', 'Datei10.txt']);
  assert.deepEqual(sortEntries(list, 'size', true).map((x) => x.name)[1], 'datei2.txt');
  assert.equal(filterEntries(list, '', false).length, 4);
  assert.deepEqual(filterEntries(list, '*.txt', true).map((x) => x.name).sort(), ['Datei10.txt', 'datei2.txt']);
  assert.equal(kindOf({ name: 'x.STL', dir: false }), '3d');
  assert.equal(formatSize(1536), '1,5 KB');
  assert.equal(formatSize(5 * 1024 ** 3), '5,0 GB');
});

test('Massenumbenennung: Muster, Zähler, Konflikte', () => {
  const items = ['IMG_001.JPG', 'IMG_002.JPG', 'IMG_003.JPG'].map((n, i) => ({ name: n, path: '/Fotos/' + n, mtime: Date.UTC(2026, 0, 2 + i, 9) }));
  const o = { ...RENAME_DEFAULTS, pattern: 'Baustelle [P] [C:2]', caseMode: 'lower' as const };
  const rows = planRename(items, o, ['anderes.txt']);
  assert.deepEqual(rows.map((r) => r.to), ['baustelle fotos 01.jpg', 'baustelle fotos 02.jpg', 'baustelle fotos 03.jpg']);
  assert.ok(rows.every((r) => !r.error && r.changed));
  const same = planRename(items, { ...RENAME_DEFAULTS, pattern: 'gleich' });
  assert.ok(same.every((r) => r.error === 'doppelt'));
  const clash = planRename(items.slice(0, 1), { ...RENAME_DEFAULTS, pattern: 'anderes', keepExt: false }, ['anderes']);
  assert.equal(clash[0].error, 'gibt es schon');
  const swap = planRename([{ name: 'a', path: '/a', mtime: 0 }, { name: 'b', path: '/b', mtime: 0 }], { ...RENAME_DEFAULTS, find: 'a', replace: 'b', pattern: '[N]' }, ['a', 'b']);
  assert.equal(swap[0].error, 'doppelt');
  assert.equal(applyPattern({ name: 'Bericht.final.docx', path: '/x/Bericht.final.docx', mtime: 0 }, 0, { ...RENAME_DEFAULTS, find: '\\.final', replace: '', regex: true }), 'Bericht.docx');
  assert.equal(applyPattern({ name: 'a:b', path: '/a:b', mtime: 0 }, 0, RENAME_DEFAULTS), 'a:b');
  assert.equal(planRename([{ name: 'x', path: '/x', mtime: 0 }], { ...RENAME_DEFAULTS, pattern: 'a?b' })[0].error, 'ungültige Zeichen');
});

test('Treemap füllt die Fläche ohne Überlappung', () => {
  const items = [600, 600, 400, 300, 200, 100, 100, 50, 0].map((size, i) => ({ size, i }));
  const r = squarify(items, { x: 0, y: 0, w: 600, h: 400 });
  assert.equal(r.length, 8);
  const area = r.reduce((a, x) => a + x.w * x.h, 0);
  assert.ok(Math.abs(area - 240000) < 1);
  for (const x of r) { assert.ok(x.x >= -1e-6 && x.y >= -1e-6 && x.x + x.w <= 600 + 1e-6 && x.y + x.h <= 400 + 1e-6); }
  for (let i = 0; i < r.length; i++) for (let j = i + 1; j < r.length; j++) {
    const a = r[i], b = r[j];
    const ov = Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
    assert.ok(ov < 1e-6);
  }
});

test('Zeilenvergleich', () => {
  const a = ['eins', 'zwei', 'drei', 'vier'], b = ['eins', 'zwei neu', 'drei', 'vier', 'fünf'];
  const ops = diffLines(a, b)!;
  assert.deepEqual(ops.map((o) => o.t).join(''), '=-+==+');
  assert.deepEqual(diffLines([], ['x'])!.map((o) => o.t), ['+']);
  assert.deepEqual(diffLines(['x'], [])!.map((o) => o.t), ['-']);
  const big = Array.from({ length: 3000 }, (_, i) => 'z' + i);
  const big2 = big.map((x, i) => (i % 500 === 0 ? x + '!' : x));
  assert.equal(diffLines(big, big2)!.filter((o) => o.t !== '=').length, 12);
});

test('Prüfsummendateien lesen', () => {
  const r = parseChecksumFile(`e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  leer.txt
d41d8cd98f00b204e9800998ecf8427e *bin.dat
SHA256 (Datei mit Leerzeichen.iso) = E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`);
  assert.deepEqual(r.map((x) => x.algo), ['sha256', 'md5', 'sha256']);
  assert.equal(r[2].name, 'Datei mit Leerzeichen.iso');
});
