// Prüft den Desktop-Teil von OpenRecover ohne echte Datenträger: node tests/recover/backend.ts
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { gunzipSync } from 'node:zlib';
import { createHash, randomBytes } from 'node:crypto';
import { spawn } from 'node:child_process';
import * as fs from 'node:fs';
import * as net from 'node:net';
import * as os from 'node:os';
import * as path from 'node:path';
import { BufSource } from '../../src/modules/recover/engine/source.ts';
import { Session } from '../../src/modules/recover/engine/scan.ts';

const require = createRequire(import.meta.url);
const here = fileURLToPath(new URL('.', import.meta.url));
const io = require('../../electron/recover-io.cjs');
const rc = require('../../electron/recover.cjs');
const sha = (b: Uint8Array) => createHash('sha256').update(b).digest('hex');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'openrecover-'));

let fails = 0, oks = 0;
const ok = (c: unknown, what: string, info = '') => { if (c) { oks++; console.log(`  ok    ${what}`); } else { fails++; console.log(`  FEHLER ${what}${info ? '  ' + info : ''}`); } };
const section = (t: string) => console.log(`\n${t}`);
const memSrc = (b: Buffer) => ({ size: b.length, read: async (o: number, l: number) => b.subarray(o, Math.min(b.length, o + l)) });

section('Lesen');
{
  const img = path.join(tmp, 'quelle.img');
  const data = randomBytes(3 << 20);
  fs.writeFileSync(img, data);
  const before = fs.statSync(img).mtimeMs, h0 = sha(data);
  const r = io.openReadOnly(img);
  ok(sha(r.read(12345, 70000)) === sha(data.subarray(12345, 12345 + 70000)), 'ungerade Bereiche werden sektorgenau gelesen');
  ok(r.read(data.length - 10, 100).length === 10, 'Lesen über das Ende liefert nur den Rest');
  let threw = false;
  try { r.read(0, 64 << 20); } catch { threw = true; }
  ok(threw, 'übergrosse Leseanfrage wird abgelehnt');
  r.close();
  ok(fs.statSync(img).mtimeMs === before && sha(fs.readFileSync(img)) === h0, 'Quelle bleibt unverändert');

  const failing = new io.Reader(0, 1 << 20, 512, (_fd: number, buf: Buffer, off: number, len: number, pos: number) => {
    if (pos < 4096 + 1024 && pos + len > 4096) throw Object.assign(new Error('E/A'), { code: 'EIO' });
    buf.fill(0xab, off, off + len); return len;
  });
  const b = failing.read(0, 8192);
  ok(b[0] === 0xab && b[4096] === 0 && b[5119] === 0 && b[5120] === 0xab, 'defekte Sektoren werden übersprungen und mit Nullen gefüllt');
  ok(failing.badCount === 2 && failing.bad[0][0] === 4096 && failing.bad[0][1] === 1024, 'defekte Sektoren werden gezählt', JSON.stringify(failing.bad));

  ok(io.isDevice('\\\\.\\PhysicalDrive2', 'win32') && io.isDevice('/dev/sdb1', 'linux') && io.isDevice('/dev/nvme0n1p3', 'linux'), 'Gerätepfade erkannt');
  ok(!io.isDevice('C:\\Windows\\x.img', 'win32') && !io.isDevice('/dev/../etc/passwd', 'linux') && !io.isDevice('/etc/passwd', 'linux'), 'andere Pfade sind keine Geräte');
  let msg = '';
  try { io.openReadOnly('/dev/sdzz9', { size: 1 << 20 }); } catch (e) { msg = io.errText(e); }
  ok(/nicht gefunden|Kein Zugriff/.test(msg), 'nicht vorhandener Datenträger: verständliche Meldung', msg);
}

section('Ziel prüfen');
{
  const disk = (d: string) => async (p: string) => (p.startsWith('/dev/sdb') || p === '/quelle' ? { disks: ['sdb'], serials: ['S1'] } : p === '/unbekannt' ? null : { disks: [d], serials: [d === 'sdb' ? 'S1' : 'S2'] });
  const statfs = (free: number) => () => ({ bavail: free / 4096, bsize: 4096 });
  const src = { kind: 'device', path: '/dev/sdb1' };
  let r = await rc.checkDestination({ source: src, dest: tmp, need: 1000 }, { diskOf: disk('sdb'), statfs: statfs(1e9) });
  ok(!r.ok && /demselben physischen Datenträger/.test(r.errors.join()), 'Ziel auf dem Quell-Datenträger wird abgelehnt');
  r = await rc.checkDestination({ source: src, dest: tmp, need: 1000 }, { diskOf: disk('sdc'), statfs: statfs(1e9) });
  ok(r.ok, 'Ziel auf anderem Datenträger ist erlaubt', r.errors.join());
  r = await rc.checkDestination({ source: src, dest: tmp, need: 5e9 }, { diskOf: disk('sdc'), statfs: statfs(1e9) });
  ok(!r.ok && /Zu wenig Platz/.test(r.errors.join()), 'zu wenig Platz wird erkannt', r.errors.join());
  r = await rc.checkDestination({ source: src, dest: tmp, need: 1 }, { diskOf: async (p: string) => (p === tmp ? null : { disks: ['sdb'] }), statfs: statfs(1e9) });
  ok(!r.ok && /nicht bestimmen/.test(r.errors.join()), 'unbekanntes Ziel wird bei Datenträgern abgelehnt');
  r = await rc.checkDestination({ source: src, dest: path.join(tmp, 'fehlt'), need: 1 }, { diskOf: disk('sdc'), statfs: statfs(1e9) });
  ok(!r.ok && /nicht vorhanden/.test(r.errors.join()), 'fehlender Zielordner wird erkannt');
  r = await rc.checkDestination({ source: { kind: 'image', path: '/quelle' }, dest: tmp, need: 1 }, { diskOf: disk('sdb'), statfs: statfs(1e9) });
  ok(r.ok && r.warnings.length === 1, 'Abbild: gleiches Laufwerk nur mit Warnung');
  ok(rc.sameDisk({ disks: ['PhysicalDrive1'] }, { disks: ['PhysicalDrive1', 'PhysicalDrive3'] }) && !rc.sameDisk({ disks: ['a'], serials: [] }, { disks: ['b'], serials: [] }), 'Vergleich der Datenträger');
  const list = rc.parseLsblk({ blockdevices: [{ name: 'sda', path: '/dev/sda', size: 512e9, type: 'disk', model: 'SSD X', rota: false, rm: false, ro: false, tran: 'sata', 'log-sec': 512, 'disc-gran': 4096, mountpoints: [null], children: [{ name: 'sda1', path: '/dev/sda1', type: 'part', size: 1e9, start: 2048, fstype: 'vfat', mountpoints: ['/boot/efi'] }] }, { name: 'sdb', path: '/dev/sdb', size: 32e9, type: 'disk', model: 'Stick', rota: true, rm: true, tran: 'usb', 'disc-gran': 0, mountpoints: [null] }] });
  ok(list.length === 2 && list[0].ssd && list[0].trim && list[0].system && list[0].parts[0].start === 2048 * 512 && list[1].removable && !list[1].ssd, 'Laufwerksliste (Linux) ausgewertet');
  const w = rc.normWin([{ number: 1, name: 'USB', serial: ' X ', size: 1e9, bus: 'USB', media: 'Unspecified', sector: 512, parts: { number: 1, offset: 1048576, size: 1e8, letter: 'E', fs: 'FAT32', label: 'STICK' } }]);
  ok(w[0].path === '\\\\.\\PhysicalDrive1' && w[0].removable && w[0].parts[0].path === '\\\\.\\E:' && w[0].ssd === null, 'Laufwerksliste (Windows) ausgewertet');
}

section('macOS');
{
  const pl = (body: string) => `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0">\n${body}\n</plist>\n`;
  const v = (x: unknown): string => typeof x === 'boolean' ? `<${x}/>` : typeof x === 'number' ? `<integer>${x}</integer>` : Array.isArray(x) ? `<array>${x.map(v).join('')}</array>` : x && typeof x === 'object' ? `<dict>${Object.entries(x).map(([k, y]) => `<key>${k}</key>${v(y)}`).join('')}</dict>` : `<string>${String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;')}</string>`;
  const parsed = rc.parsePlist(pl(v({ a: 'x &amp; <y>', n: 4096, t: true, f: false, e: [], d: { s: '' }, l: ['1', 2] })).replace('x &amp;amp; &lt;y>', 'x &amp; &lt;y&gt;'));
  ok(parsed && parsed.a === 'x & <y>' && parsed.n === 4096 && parsed.t === true && parsed.f === false && Array.isArray(parsed.e) && parsed.d.s === '' && parsed.l[1] === 2, 'plist gelesen');
  ok(rc.parsePlist('kein plist') === null && rc.parsePlist(null) === null, 'kaputtes plist ergibt null');
  const list = { AllDisksAndPartitions: [
    { DeviceIdentifier: 'disk0', Size: 500107862016, Content: 'GUID_partition_scheme', Partitions: [{ DeviceIdentifier: 'disk0s1', Size: 314572800, Content: 'EFI', VolumeName: 'EFI' }, { DeviceIdentifier: 'disk0s2', Size: 499763888128, Content: 'Apple_APFS' }] },
    { DeviceIdentifier: 'disk4', Size: 32017047552, Content: 'FDisk_partition_scheme', Partitions: [{ DeviceIdentifier: 'disk4s1', Size: 32015974400, Content: 'Windows_FAT_32', VolumeName: 'STICK', MountPoint: '/Volumes/STICK' }] },
    { DeviceIdentifier: 'disk5', Size: 1e9, Content: 'GUID_partition_scheme', Partitions: [] },
  ] };
  const info: Record<string, object> = {
    disk0: { DeviceIdentifier: 'disk0', MediaName: 'APPLE SSD AP0512Q', TotalSize: 500107862016, DeviceBlockSize: 4096, SolidState: true, Internal: true, Removable: false, Ejectable: false, BusProtocol: 'Apple Fabric', SMARTStatus: 'Verified', WritableMedia: true, VirtualOrPhysical: 'Physical', Whole: true },
    disk0s1: { DeviceIdentifier: 'disk0s1', ParentWholeDisk: 'disk0', PartitionMapPartitionOffset: 24576, FilesystemType: 'msdos', Size: 314572800 },
    disk0s2: { DeviceIdentifier: 'disk0s2', ParentWholeDisk: 'disk0', PartitionMapPartitionOffset: 314597376, Size: 499763888128 },
    disk3: { DeviceIdentifier: 'disk3', Whole: true, VirtualOrPhysical: 'Virtual', APFSPhysicalStores: [{ APFSPhysicalStore: 'disk0s2' }] },
    disk3s1s1: { DeviceIdentifier: 'disk3s1s1', ParentWholeDisk: 'disk3', MountPoint: '/' },
    disk3s5: { DeviceIdentifier: 'disk3s5', ParentWholeDisk: 'disk3', MountPoint: '/System/Volumes/Data', APFSPhysicalStores: [{ APFSPhysicalStore: 'disk0s2' }] },
    disk4: { DeviceIdentifier: 'disk4', MediaName: 'SanDisk Ultra', TotalSize: 32017047552, DeviceBlockSize: 512, SolidState: false, Internal: false, Removable: true, Ejectable: true, BusProtocol: 'USB', SMARTStatus: 'Not Supported', VirtualOrPhysical: 'Physical' },
    disk4s1: { DeviceIdentifier: 'disk4s1', ParentWholeDisk: 'disk4', PartitionMapPartitionOffset: 1048576, FilesystemType: 'msdos', VolumeName: 'STICK', MountPoint: '/Volumes/STICK' },
    disk5: { DeviceIdentifier: 'disk5', MediaName: 'Disk Image', TotalSize: 1e9, VirtualOrPhysical: 'Virtual' },
  };
  const calls: string[][] = [];
  const fake = async (cmd: string, args: string[]) => {
    calls.push([cmd, ...args]);
    if (cmd === 'diskutil' && args[0] === 'list') return pl(v(list));
    if (cmd === 'diskutil' && args[0] === 'info') return info[args[2]] ? pl(v(info[args[2]])) : null;
    if (cmd === 'df') {
      const p = args[args.length - 1];
      const dev = p === '/' ? '/dev/disk3s1s1' : p.startsWith('/Users') ? '/dev/disk3s5' : p.startsWith('/Volumes/STICK') ? '/dev/disk4s1' : p.startsWith('/Volumes/NAS') ? '//nutzer@nas._smb._tcp.local/Daten' : '';
      return dev ? `Filesystem 512-blocks Used Available Capacity Mounted on\n${dev} 100 50 50 50% /x\n` : null;
    }
    return null;
  };
  const disks = await rc.listDisks('darwin', { run: fake });
  const [d0, d4] = disks;
  ok(disks.length === 2 && d0.path === '/dev/rdisk0' && d0.ssd === true && d0.trim && d0.system && !d0.removable && d0.sector === 4096 && d0.health === 'Verified', 'Laufwerksliste (macOS): interne SSD, Systemlaufwerk über APFS erkannt');
  ok(d4.path === '/dev/rdisk4' && d4.removable && !d4.system && d4.ssd === false && d4.health === '' && d4.parts[0].path === '/dev/rdisk4s1' && d4.parts[0].start === 1048576 && d4.parts[0].label === 'STICK' && d4.parts[0].mount === '/Volumes/STICK', 'Laufwerksliste (macOS): USB-Stick mit Partition');
  ok(d0.parts[1].path === '/dev/rdisk0s2' && d0.parts[1].start === 314597376, 'Partitionen (macOS) mit Startposition');
  ok(disks.every((d: any) => io.isDevice(d.path, 'darwin') && d.parts.every((q: any) => io.isDevice(q.path, 'darwin'))), 'alle Pfade sind gültige Gerätepfade');
  ok(calls.some((c) => c.join(' ') === 'diskutil list -plist physical') && calls.every((c) => ['diskutil', 'df'].includes(c[0]) && !c.some((x) => /erase|partition|mount|repair|format/i.test(x))), 'nur lesende diskutil-Aufrufe');
  const of = (p: string) => rc.diskOf(p, 'darwin', { run: fake });
  ok(JSON.stringify(await of('/Users/ich/Rettung')) === JSON.stringify({ disks: ['disk0'] }), 'Ziel im Benutzerordner liegt auf disk0 (APFS aufgelöst)');
  ok(JSON.stringify(await of('/Volumes/STICK/Rettung')) === JSON.stringify({ disks: ['disk4'] }), 'Ziel auf dem Stick liegt auf disk4');
  ok(JSON.stringify(await of('/dev/rdisk4s1')) === JSON.stringify({ disks: ['disk4'] }), 'Gerätepfad wird dem Datenträger zugeordnet');
  ok((await of('/Volumes/NAS/x'))?.network === true, 'Netzlaufwerk erkannt');
  ok(rc.sameDisk(await of('/dev/rdisk0'), await of('/Users/ich')) && !rc.sameDisk(await of('/dev/rdisk4'), await of('/Users/ich')), 'gleiches und anderes Laufwerk unterschieden');
  const r = await rc.checkDestination({ source: { kind: 'device', path: '/dev/rdisk0s2' }, dest: tmp, need: 1 }, { diskOf: (p: string) => rc.diskOf(p === tmp ? '/Users/ich' : p, 'darwin', { run: fake }), statfs: () => ({ bavail: 1e6, bsize: 4096 }) });
  ok(!r.ok && r.errors.length > 0, 'Ziel auf dem Quell-Datenträger wird abgelehnt (macOS)');
  ok((await rc.listDisks('darwin', { run: async () => null })).length === 0, 'ohne diskutil leere Liste');
}
if (process.platform !== 'win32') {
  const odd = fs.mkdtempSync(path.join(tmp, `O'Neil "x" $HOME \\ `));
  const exe = path.join(odd, 'Open Suite');
  fs.writeFileSync(exe, '#!/bin/sh\nprintf "%s|" "$ELECTRON_RUN_AS_NODE" "$@" > "$0.out"\n', { mode: 0o755 });
  const tok = 'ab'.repeat(32);
  const m = rc.macScript(exe, path.join(odd, "helfer's.cjs"), 4711, tok);
  const lit = /^do shell script "((?:[^"\\]|\\.)*)" with administrator privileges/.exec(m.as);
  ok(lit && lit[1].replace(/\\(.)/g, '$1') === m.cmd, 'AppleScript-Text ergibt genau den Befehl');
  await new Promise((res) => spawn('/bin/sh', ['-c', m.cmd.replace(/ >\/dev\/null 2>&1 &$/, '')], { stdio: 'ignore' }).on('exit', res));
  ok(fs.readFileSync(exe + '.out', 'utf8') === `1|${path.join(odd, "helfer's.cjs")}|4711|${tok}|`, 'Pfade mit Leer- und Sonderzeichen kommen unverändert an');
  ok(!rc.macScript(exe, 'x', '1; rm -rf /', 'zz; reboot').cmd.includes('rm -rf') && !rc.macScript(exe, 'x', 1, 'zz; reboot').cmd.includes('reboot'), 'Port und Token können keine Befehle einschleusen');
}

section('Dateien retten');
{
  const data = randomBytes(4 << 20);
  const src = memSrc(data);
  const dest = fs.mkdtempSync(path.join(tmp, 'ziel-'));
  const files = [
    { name: 'a.bin', dir: 'Ordner/Unter', size: 300000, runs: [[1000, 200000], [3000000, 100000]], status: 'unchecked', notes: [] },
    { name: 'lücke.bin', dir: '', size: 9000, runs: [[0, 4096], [-1, 4096], [8192, 808]], status: 'partial', notes: [] },
    { name: 'klein.txt', dir: '', size: 5, runs: [], inline: [104, 97, 108, 108, 111], status: 'intact', notes: [] },
    { name: '../../ausbruch.txt', dir: '../..', size: 10, runs: [[0, 10]], status: 'unchecked', notes: [] },
    { name: 'a.bin', dir: 'Ordner/Unter', size: 10, runs: [[0, 10]], status: 'unchecked', notes: [] },
  ];
  const r = await rc.copyFiles({ dest, files }, src);
  const at = (p: string) => fs.readFileSync(path.join(r.root, p));
  const want = Buffer.concat([data.subarray(1000, 201000), data.subarray(3000000, 3100000)]);
  ok(r.saved === 5 && !r.stopped, 'alle Dateien geschrieben', JSON.stringify(r.results.map((x: any) => x.error)));
  ok(sha(at(r.results[0].path)) === sha(want) && r.results[0].sha256 === sha(want) && r.results[0].verified, 'Inhalt und SHA-256 stimmen, Kontrolllesen bestanden');
  ok(sha(at(r.results[1].path)) === sha(Buffer.concat([data.subarray(0, 4096), Buffer.alloc(4096), data.subarray(8192, 9000)])), 'Lücken werden mit Nullen gefüllt');
  ok(at(r.results[2].path).toString() === 'hallo', 'kleine Datei aus dem Verzeichniseintrag');
  ok(path.resolve(r.root, r.results[3].path).startsWith(r.root + path.sep), 'Pfade können den Zielordner nicht verlassen', r.results[3].path);
  ok(r.results[4].path.endsWith('a (2).bin'), 'gleichnamige Datei wird nicht überschrieben', r.results[4].path);
  ok(['Bericht.json', 'Bericht.csv', 'Bericht.html'].every((f) => fs.existsSync(path.join(r.root, f))), 'Bericht als JSON, CSV und HTML');
  const r2 = await rc.copyFiles({ dest, files: files.slice(0, 1) }, src, { now: new Date(0) });
  const r3 = await rc.copyFiles({ dest, files: files.slice(0, 1) }, src, { now: new Date(0) });
  ok(r2.root !== r3.root, 'jede Rettung bekommt einen eigenen Ordner');

  let written = 0;
  const full = { ...fs, writeSync: (fd: number, b: Buffer, o: number, l: number) => { if (written + l > 250000) throw Object.assign(new Error('voll'), { code: 'ENOSPC' }); written += l; return fs.writeSync(fd, b, o, l); } };
  const r4 = await rc.copyFiles({ dest, files: [files[2], files[0], files[1]] }, src, { fs: full });
  ok(r4.stopped && /voll/.test(r4.stopped) && r4.saved === 1, 'volles Ziel: Rettung hält an', r4.stopped);
  ok(!fs.readdirSync(r4.root).includes('Ordner') || fs.readdirSync(path.join(r4.root, 'Ordner/Unter')).length === 0, 'halbe Datei wird entfernt');
  ok(fs.existsSync(path.join(r4.root, 'klein.txt')), 'bereits gerettete Dateien bleiben');

  const signal = { aborted: false };
  const r5 = await rc.copyFiles({ dest, files: [files[0], files[1]] }, src, { signal, progress: () => { signal.aborted = true; } });
  ok(r5.stopped === 'Abgebrochen.' && r5.saved === 0, 'Rettung lässt sich abbrechen');

  const bad = await rc.copyFiles({ dest, files: [{ name: 'x', dir: '', size: 10, runs: [[data.length - 2, 10]], status: 'unchecked', notes: [] }] }, src);
  ok(bad.failed === 1 && /Ungültige Lage/.test(bad.results[0].error), 'Lage ausserhalb der Quelle wird abgelehnt');
}

section('Abbild erstellen');
{
  const failing = new io.Reader(0, 2 << 20, 512, (_fd: number, buf: Buffer, off: number, len: number, pos: number) => {
    if (pos < 1048576 + 512 && pos + len > 1048576) throw Object.assign(new Error('E/A'), { code: 'EIO' });
    buf.fill(7, off, off + len); return len;
  });
  const src = { size: failing.size, read: async (o: number, l: number) => failing.read(o, l), bad: async () => ({ count: failing.badCount, ranges: failing.bad }), badCount: () => failing.badCount };
  const file = path.join(tmp, 'abbild.img');
  const info = await rc.makeImage(src, file);
  const img = fs.readFileSync(file);
  ok(img.length === 2 << 20 && img[1048576] === 0 && img[1048575] === 7 && img[1048576 + 512] === 7, 'Abbild mit genullten defekten Sektoren');
  ok(info.unlesbareSektoren === 1 && info.sha256 === sha(img) && fs.existsSync(file + '.json'), 'Fehlerkarte und SHA-256 gespeichert');
  let threw = false;
  try { await rc.makeImage(src, file); } catch { threw = true; }
  ok(threw && sha(fs.readFileSync(file)) === info.sha256, 'vorhandenes Abbild wird nicht überschrieben');
}

section('Helfer');
{
  const token = randomBytes(32).toString('hex');
  const server = net.createServer();
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', () => r()));
  const port = (server.address() as net.AddressInfo).port;
  const sock = new Promise<net.Socket>((r) => server.once('connection', r));
  const child = spawn(process.execPath, [path.join(here, '../../electron/recover-helper.cjs'), String(port), token], { stdio: 'ignore' });
  const s = await sock;
  s.setEncoding('utf8');
  let buf = '';
  const lines: string[] = [];
  let wake: (() => void) | null = null;
  s.on('data', (d) => { buf += d; let i; while ((i = buf.indexOf('\n')) >= 0) { lines.push(buf.slice(0, i)); buf = buf.slice(i + 1); } wake?.(); });
  const next = async () => { while (!lines.length) await new Promise<void>((r) => (wake = r)); return lines.shift()!; };
  ok((await next()) === token, 'Helfer meldet sich mit dem Schlüssel');
  const ask = async (op: string, args: unknown) => { s.write(JSON.stringify({ id: 1, op, args }) + '\n'); return JSON.parse(await next()); };
  let a = await ask('open', { path: path.join(here, 'images/ntfs.img.gz'), size: 1 });
  ok(!a.ok && /Nur Datenträger/.test(a.error), 'Helfer öffnet keine gewöhnlichen Dateien');
  a = await ask('write', { h: 1 });
  ok(!a.ok && /Unbekannte/.test(a.error), 'Helfer kennt keine Schreibbefehle');
  a = await ask('open', { path: process.platform === 'win32' ? '\\\\.\\PhysicalDrive199' : '/dev/sdzz', size: 1 << 20 });
  ok(!a.ok, 'nicht vorhandener Datenträger: Fehler statt Absturz', a.error);
  a = await ask('ping', {});
  ok(a.ok && a.result.pid === child.pid, 'Helfer antwortet weiter');
  s.end();
  const code = await new Promise((r) => child.on('exit', r));
  ok(code === 0, 'Helfer beendet sich mit der Verbindung');
  server.close();
}

section('Ganzer Ablauf: NTFS-Abbild → Engine → Rettung');
{
  const img = path.join(tmp, 'ntfs.img');
  fs.writeFileSync(img, gunzipSync(fs.readFileSync(path.join(here, 'images/ntfs.img.gz'))));
  const h0 = sha(fs.readFileSync(img));
  const r = io.openReadOnly(img);
  const s = await Session.create({ size: r.size, read: async (o, l) => new Uint8Array(r.read(o, l)) }, { kind: 'image', id: img, name: 'ntfs.img', size: r.size });
  await s.analyze();
  await s.quick(0);
  const want = ['plan.pdf', 'skizze.png', 'offerte.docx', 'clip.mp4'];
  const files = s.state.files.filter((f) => f.deleted && want.includes(f.name));
  const dest = fs.mkdtempSync(path.join(tmp, 'rettung-'));
  const out = await rc.copyFiles({ dest, files }, { size: r.size, read: async (o: number, l: number) => r.read(o, l) });
  r.close();
  for (const n of want) {
    const res = out.results.find((x: any) => x.name === n);
    const orig = fs.readFileSync(path.join(here, '../fixtures', n));
    ok(res && sha(fs.readFileSync(path.join(out.root, res.path))) === sha(orig) && res.status === 'intact', `${n}: gerettet, SHA-256 wie Original`);
  }
  ok(sha(fs.readFileSync(img)) === h0, 'Abbild nach der Rettung unverändert');
}

fs.rmSync(tmp, { recursive: true, force: true });
console.log(`\n${oks} bestanden, ${fails} fehlgeschlagen`);
process.exit(fails ? 1 : 0);
