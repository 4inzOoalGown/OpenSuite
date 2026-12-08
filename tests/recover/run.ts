// Prüft die OpenRecover-Engine an echten Dateisystem-Abbildern: node tests/recover/run.ts
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { BufSource, readAll } from '../../src/modules/recover/engine/source.ts';
import { Session } from '../../src/modules/recover/engine/scan.ts';
import { SIGS } from '../../src/modules/recover/engine/carve.ts';
import { readPartitions } from '../../src/modules/recover/engine/partitions.ts';
import type { Found, Source } from '../../src/modules/recover/engine/types.ts';

const here = fileURLToPath(new URL('.', import.meta.url));
const fx = (n: string) => new Uint8Array(readFileSync(here + '../fixtures/' + n));
const image = (n: string) => new Uint8Array(gunzipSync(readFileSync(here + 'images/' + n + '.img.gz')));
const sha = (b: Uint8Array) => createHash('sha256').update(b).digest('hex');
const ALL = SIGS.map((s) => s.id);

let fails = 0, oks = 0;
const ok = (cond: unknown, what: string, info = '') => {
  if (cond) { oks++; console.log(`  ok    ${what}`); } else { fails++; console.log(`  FEHLER ${what}${info ? '  ' + info : ''}`); }
};
const section = (t: string) => console.log(`\n${t}`);

async function session(b: Uint8Array | Source, name = 'test') {
  const src = b instanceof Uint8Array ? new BufSource(b) : b;
  const s = await Session.create(src, { kind: 'image', id: name, name, size: src.size });
  await s.analyze();
  return s;
}
const bytesOf = async (s: Session, f: Found) => readAll(s.fileSource(f));
// FAT/exFAT ohne langen Namen: das erste Zeichen ist nach dem Löschen verloren
const same = (a: string, b: string) => a === b || (a[0] === '_' && a.slice(1).toLowerCase() === b.slice(1).toLowerCase());
const find = (s: Session, name: string, part?: number) => s.state.files.find((f) => same(f.name, name) && f.deleted && (part === undefined || f.part === part));

const DELETED: [string, string][] = [
  ['Baustellenfoto Seestrasse.jpg', 'foto.jpg'], ['skizze.png', 'skizze.png'], ['plan.pdf', 'plan.pdf'],
  ['clip.mp4', 'clip.mp4'], ['offerte.docx', 'offerte.docx'], ['fragmentiert.jpg', 'foto.jpg'],
];

for (const [img, fs] of [['ntfs', 'ntfs'], ['fat32', 'fat32'], ['exfat', 'exfat'], ['ext4', 'ext']] as const) {
  section(`Schnellsuche ${img}`);
  const s = await session(image(img), img);
  ok(s.state.parts.length === 1 && s.state.parts[0].fs === fs, `Dateisystem erkannt (${fs})`, JSON.stringify(s.state.parts));
  await s.quick(0);
  for (const [name, orig] of DELETED) {
    const f = find(s, name);
    if (!f) { ok(false, `${name} gefunden`); continue; }
    const got = await bytesOf(s, f);
    ok(sha(got) === sha(fx(orig)), `${name}: SHA-256 wie Original`, `${f.status} ${JSON.stringify(f.runs)}`);
    ok(f.status === 'intact', `${name}: als intakt eingestuft`, `${f.status} ${f.notes.join(' | ')}`);
  }
  const docx = find(s, 'offerte.docx');
  ok(docx?.dir.endsWith('Projekt'), 'Ordnerpfad der gelöschten Datei erhalten', docx?.dir);
  const live = s.state.files.find((f) => f.name === 'liste.xlsx' && !f.deleted);
  ok(live && sha(await bytesOf(s, live)) === sha(fx('liste.xlsx')), 'vorhandene Datei liste.xlsx lesbar');
  if (img !== 'ntfs') ok(find(s, 'f1.bin') && find(s, 'f3.bin'), 'gelöschte f1.bin und f3.bin aufgeführt');
  if (img === 'fat32' || img === 'exfat') {
    const fr = find(s, 'fragmentiert.jpg')!;
    ok(fr.runs.length > 1, 'fragmentierte Datei über mehrere Bereiche zusammengesetzt', JSON.stringify(fr.runs));
  }
  const meta = await s.meta(find(s, 'offerte.docx')!);
  ok(meta.some(([k]) => k === 'Einträge im Archiv'), 'Metadaten der DOCX ausgelesen');
}

section('Partitionstabellen');
{
  const s = await session(image('disk-gpt'));
  ok(s.state.scheme === 'gpt' && s.state.parts.length === 3, 'GPT mit drei Partitionen');
  ok(s.state.parts.map((p) => p.fs).join() === 'fat32,ntfs,ext', 'Dateisysteme je Partition', s.state.parts.map((p) => p.fs).join());
  ok(s.state.parts[0].start === 2048 * 512 && s.state.parts[1].label === 'TEILB', 'Lage und Bezeichnung');
  await s.quick(0); await s.quick(1);
  const png = find(s, 'skizze.png', 0), pdf = find(s, 'plan.pdf', 1);
  ok(png && sha(await bytesOf(s, png)) === sha(fx('skizze.png')), 'skizze.png aus Partition 1 (FAT32)');
  ok(pdf && sha(await bytesOf(s, pdf)) === sha(fx('plan.pdf')), 'plan.pdf aus Partition 2 (NTFS)');
  const m = await session(image('disk-mbr'));
  ok(m.state.scheme === 'mbr' && m.state.parts.map((p) => p.fs).join() === 'fat32,ntfs', 'MBR mit FAT32 und NTFS');
}

section('Verlorene Partitionen');
{
  const s = await session(image('lost-partitions'));
  ok(s.state.parts.length === 0 || s.state.parts.every((p) => p.scheme !== 'gpt'), 'keine Partitionstabelle mehr vorhanden');
  const lost = await s.findLost();
  const starts = lost.map((p) => p.start / 512).sort((a, b) => a - b);
  ok(starts.join() === '2048,67584,133120', 'alle drei Partitionen wiedergefunden', starts.join());
  ok(lost.map((p) => p.fs).sort().join() === 'ext,fat32,ntfs', 'Dateisysteme erkannt', lost.map((p) => p.fs).join());
  const i = s.state.parts.findIndex((p) => p.fs === 'ntfs');
  await s.quick(i);
  const pdf = find(s, 'plan.pdf', i);
  ok(pdf && sha(await bytesOf(s, pdf)) === sha(fx('plan.pdf')), 'gelöschte Datei aus verlorener Partition wiederhergestellt');
}

section('Signatursuche (Carving)');
const carveImage = () => {
  const jpg = fx('foto.jpg'), png = fx('skizze.png'), pdf = fx('plan.pdf'), docx = fx('offerte.docx'), mp4 = fx('clip.mp4');
  const badPng = png.slice(); badPng[Math.floor(png.length / 2)] ^= 0xff;
  const holed = jpg.slice(); holed.fill(0, 8192, 8192 + 4096);
  const parts: [string, Uint8Array][] = [
    ['jpg', jpg], ['png', png], ['pdf', pdf], ['docx', docx], ['mp4', mp4],
    ['kurz', jpg.subarray(0, Math.floor(jpg.length / 2))], ['badpng', badPng], ['loch', holed],
  ];
  const at: Record<string, number> = {};
  let size = 1 << 20;
  for (const [, b] of parts) size += Math.ceil(b.length / 65536) * 65536 + 65536;
  const out = new Uint8Array(size);
  for (let i = 0; i < out.length; i += 4096) out[i] = (i * 7) & 0xff;
  let o = 1 << 20;
  for (const [n, b] of parts) { out.fill(0, o, o + Math.ceil(b.length / 65536) * 65536 + 65536); out.set(b, o); at[n] = o; o += Math.ceil(b.length / 65536) * 65536 + 65536; }
  return { out, at };
};
{
  const { out, at } = carveImage();
  const s = await session(out);
  await s.deep({ part: null, types: ALL, freeOnly: false });
  const by = (n: string) => s.state.files.find((f) => f.origin === 'carve' && f.runs[0][0] === at[n]);
  for (const [n, orig, ext] of [['jpg', 'foto.jpg', 'jpg'], ['png', 'skizze.png', 'png'], ['pdf', 'plan.pdf', 'pdf'], ['docx', 'offerte.docx', 'docx'], ['mp4', 'clip.mp4', 'mp4']]) {
    const f = by(n);
    ok(f && f.ext === ext && f.status === 'intact', `${orig}: gefunden und intakt`, f ? `${f.ext} ${f.status} ${f.notes.join(' | ')}` : 'fehlt');
    ok(f && sha(await bytesOf(s, f)) === sha(fx(orig)), `${orig}: SHA-256 wie Original`, f ? `${f.size} vs ${fx(orig).length}` : '');
  }
  ok(by('kurz')?.status === 'partial', 'abgeschnittenes JPEG: teilweise', by('kurz')?.status);
  ok(by('badpng')?.status === 'corrupt', 'PNG mit falscher Prüfsumme: beschädigt', by('badpng')?.status);
  ok(by('loch')?.status === 'partial', 'JPEG mit überschriebenem Block: teilweise', `${by('loch')?.status} ${by('loch')?.notes.join(' | ')}`);
  ok(!s.state.files.some((f) => f.status === 'intact' && !Object.values(at).includes(f.runs[0][0])), 'keine erfundenen intakten Funde');

  section('Abbrechen und Fortsetzen');
  const a = await session(out);
  const ac = new AbortController();
  let calls = 0;
  try {
    await a.deep({ part: null, types: ALL, freeOnly: false, chunk: 256 << 10 }, { signal: ac.signal, progress: () => { if (++calls === 2) ac.abort(); } });
    ok(false, 'Abbruch ausgelöst');
  } catch (e) { ok((e as Error).name === 'Aborted', 'Tiefensuche bricht ab'); }
  ok(a.state.deep && !a.state.deep.done && a.state.deep.pos > 0, 'Stand gespeichert', String(a.state.deep?.pos));
  const saved = JSON.parse(JSON.stringify(a.toJSON()));
  const b = await Session.restore(new BufSource(out), saved);
  await b.deep({ part: null, types: ALL, freeOnly: false, resume: true, chunk: 256 << 10 });
  const key = (x: Session) => x.state.files.filter((f) => f.origin === 'carve').map((f) => `${f.runs[0][0]}:${f.size}:${f.status}`).sort().join();
  ok(key(b) === key(s), 'fortgesetzte Suche liefert dasselbe wie eine durchgehende', `${key(b).length} vs ${key(s).length}`);
  let wrong = false;
  try { await Session.restore(new BufSource(image('fat32')), saved); } catch { wrong = true; }
  ok(wrong, 'Sitzung lässt sich nicht auf eine andere Quelle anwenden');
}

section('Beschädigte und ungewöhnliche Quellen');
{
  const nt = image('ntfs');
  const z = nt.slice(); z.fill(0, 0, 512);
  const s = await session(z);
  ok(s.state.parts.every((p) => p.fs !== 'ntfs'), 'NTFS ohne Bootsektor wird nicht als NTFS gelesen');
  const lost = await s.findLost();
  ok(lost.some((p) => p.fs === 'ntfs' && p.start === 0), 'NTFS über die Sicherungskopie des Bootsektors gefunden', JSON.stringify(lost.map((p) => [p.start, p.fs])));

  const r = await session(image('ntfs'));
  const v: any = await r.volume(0);
  const mftOff: number = v.mftRuns?.[0]?.[0];
  const c = nt.slice();
  const bad = typeof mftOff === 'number' ? mftOff : -1;
  if (bad > 0) for (let i = bad + 40 * 1024; i < bad + 60 * 1024; i++) c[i] = (i * 31) & 0xff;
  const cs = await session(c);
  let threw = false;
  try { await cs.quick(0); } catch { threw = true; }
  ok(!threw, 'NTFS mit zerstörten MFT-Einträgen: Suche läuft durch', bad > 0 ? '' : 'MFT-Lage unbekannt');
  ok(cs.state.files.length > 0, 'trotzdem Dateien gefunden', String(cs.state.files.length));

  const half = await session(nt.subarray(0, nt.length >> 1));
  threw = false;
  try { await half.quick(0); } catch { threw = true; }
  ok(!threw, 'abgeschnittenes Abbild: Schnellsuche stürzt nicht ab');
  const plan = find(half, 'plan.pdf');
  if (plan) { await half.assess(plan); ok(plan.status !== 'intact' || sha(await bytesOf(half, plan)) === sha(fx('plan.pdf')), 'Datei hinter dem Ende nicht als intakt ausgegeben', plan.status); }

  const junk = new Uint8Array(8 << 20);
  for (let i = 0; i < junk.length; i++) junk[i] = (i * 2654435761) >>> 24;
  const g = await session(junk);
  ok(g.state.parts.length === 0 || g.state.parts.every((p) => p.fs === null || p.fs === 'unknown'), 'Zufallsdaten: kein Dateisystem erfunden', JSON.stringify(g.state.parts));
  await g.deep({ part: null, types: ALL, freeOnly: false });
  ok(!g.state.files.some((f) => f.status === 'intact'), 'Zufallsdaten: keine intakten Funde erfunden', String(g.state.files.filter((f) => f.status === 'intact').length));

  const failing: Source = { size: 32 << 20, async read(o, l) { if (o >= 8 << 20 && o < 12 << 20) throw new Error('E/A-Fehler'); return new Uint8Array(Math.min(l, (32 << 20) - o)); } };
  const fs = await session(failing);
  await fs.deep({ part: null, types: ALL, freeOnly: false });
  ok(fs.state.deep!.done && fs.state.deep!.errors > 0, 'Lesefehler werden gezählt und übersprungen', String(fs.state.deep!.errors));

  const enc = new Uint8Array(1 << 20); enc.set([0xeb, 0x58, 0x90, ...'-FVE-FS-'].map((x) => typeof x === 'string' ? x.charCodeAt(0) : x), 0); enc[510] = 0x55; enc[511] = 0xaa;
  const p = await readPartitions(new BufSource(enc));
  ok(p.parts[0]?.fs === 'bitlocker', 'BitLocker wird erkannt und nicht als lesbar ausgegeben', JSON.stringify(p.parts));
}

section('Nur Lesezugriffe');
{
  const b = image('fat32');
  const before = sha(b);
  let writes = 0;
  const src: Source & { write?: unknown } = { size: b.length, read: async (o, l) => b.slice(o, o + l), write: () => { writes++; } };
  const s = await session(src);
  await s.quick(0);
  await s.deep({ part: 0, types: ALL, freeOnly: true });
  ok(writes === 0 && sha(b) === before, 'Quelle bleibt unverändert');
}

console.log(`\n${oks} bestanden, ${fails} fehlgeschlagen`);
process.exit(fails ? 1 : 0);
