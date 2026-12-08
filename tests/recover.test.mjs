import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import * as fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { CHUNK, partitions, scan } from '../electron/recover/image.mjs';
import ipc from '../electron/recover/ipc.cjs';
import tsk from '../electron/recover/tsk.cjs';

const temp = await fs.mkdtemp(path.join(os.tmpdir(), 'opensuite-recover-'));
after(() => fs.rm(temp, { recursive: true, force: true }));
const sha = (data) => createHash('sha256').update(data).digest('hex');
const memory = (bytes) => ({
  size: bytes.length,
  async read(offset, length) { return new Uint8Array(bytes.subarray(offset, offset + length)); },
});
const fixture = (name) => fs.readFile(new URL(`./fixtures/${name}`, import.meta.url));

function fat32() {
  // A BPB, empty FAT chains and a root directory with a deleted short entry.
  // 70,000 sectors places the data region above the FAT32 cluster threshold.
  const disk = Buffer.alloc(70_000 * 512);
  disk.set([0xeb, 0x58, 0x90]);
  disk.write('MSWIN4.1', 3);
  disk.writeUInt16LE(512, 11);
  disk[13] = 1;
  disk.writeUInt16LE(32, 14);
  disk[16] = 2;
  disk[21] = 0xf8;
  disk.writeUInt32LE(70_000, 32);
  disk.writeUInt32LE(550, 36);
  disk.writeUInt32LE(2, 44);
  disk.writeUInt16LE(0xffff, 48);
  disk.writeUInt16LE(0xffff, 50);
  disk[66] = 0x29;
  disk.write('OPENRECOVER', 71);
  disk.write('FAT32   ', 82);
  disk.writeUInt16BE(0x55aa, 510);
  for (const fat of [32, 582]) {
    disk.writeUInt32LE(0x0ffffff8, fat * 512);
    disk.writeUInt32LE(0x0fffffff, fat * 512 + 4);
    disk.writeUInt32LE(0x0fffffff, fat * 512 + 8);
  }
  const root = (32 + 1100) * 512;
  return { disk, root, data: root + 512 };
}

test('deleted entry in generated FAT32 image and SHA-256 recovery of fixture data', async () => {
  const { disk, root, data } = fat32();
  const originals = await Promise.all(['foto.jpg', 'skizze.png', 'plan.pdf', 'offerte.docx', 'liste.xlsx', 'clip.mp4', 'ton.wav'].map(fixture));
  disk.write(' ELETED JPG', root);
  disk[root] = 0xe5;
  disk[root + 11] = 0x20;
  disk.writeUInt16LE(3, root + 26);
  disk.writeUInt32LE(originals[0].length, root + 28);
  let offset = data;
  for (const original of originals) {
    original.copy(disk, offset);
    offset += original.length + 513;
  }
  const image = path.join(temp, 'deleted-fat32.img');
  await fs.writeFile(image, disk);
  const source = await ipc.openSource(image, false);
  try {
    const [volume] = await partitions(source);
    assert.equal(volume.filesystem, 'FAT32');
    const hits = [];
    const result = await scan(source, {
      scope: { ...volume, size: offset }, cancelled: () => false,
      update: ({ hit }) => { if (hit?.size) hits.push(hit); },
    });
    assert.equal(result.complete, true);
    const expected = ['jpg', 'png', 'pdf', 'docx', 'xlsx', 'mp4', 'wav'];
    for (const [index, original] of originals.entries()) {
      const match = hits.find((hit) => hit.extension === expected[index] && hit.size === original.length);
      assert.ok(match, `missing ${expected[index]} with full fixture length; found ${JSON.stringify(hits)}`);
      const output = await ipc.writeFile(temp, match.name, match.size, new AbortController().signal,
        async (write) => write(await source.read(match.offset, match.size)));
      assert.equal(output.sha256, sha(original));
      assert.equal(sha(await fs.readFile(path.join(temp, match.name))), sha(original));
    }
    await source.verify();
    assert.equal(sha(await fs.readFile(image)), sha(disk));
  } finally {
    await source.handle.close();
  }
});

test('optional Sleuth Kit lists the deleted FAT32 file and restores its bytes', { skip: !tsk.available() }, async () => {
  const original = await fixture('foto.jpg');
  const { disk, root, data } = fat32();
  disk.write(' ELETED JPG', root);
  disk[root] = 0xe5;
  disk[root + 11] = 0x20;
  disk.writeUInt16LE(3, root + 26);
  disk.writeUInt32LE(original.length, root + 28);
  original.copy(disk, data);
  const image = path.join(temp, 'tsk-fat32.img');
  await fs.writeFile(image, disk);
  const source = await ipc.openSource(image, false);
  try {
    const [volume] = await partitions(source);
    const hits = [];
    const signal = new AbortController().signal;
    assert.equal(await tsk.deleted(source, volume, signal, (hit) => hits.push(hit)), true);
    assert.equal(hits.length, 1);
    const { Writable } = await import('node:stream');
    const chunks = [];
    await tsk.recover(source, volume, hits[0].inode, signal, new Writable({
      write(chunk, _encoding, callback) { chunks.push(chunk); callback(); },
    }));
    assert.equal(sha(Buffer.concat(chunks)), sha(original));
  } finally {
    await source.handle.close();
  }
});

test('damaged CRC and separated fragments never report an intact PNG', async () => {
  const original = await fixture('skizze.png');
  const corrupt = Buffer.from(original);
  corrupt[29] ^= 1;
  const split = Math.floor(original.length / 2);
  const fragmented = Buffer.concat([original.subarray(0, split), Buffer.alloc(512, 0), original.subarray(split)]);
  for (const [bytes, expected] of [[corrupt, 'corrupt'], [fragmented, 'corrupt']]) {
    const hits = [];
    await scan(memory(bytes), { cancelled: () => false, update: ({ hit }) => { if (hit) hits.push(hit); } });
    assert.equal(hits[0]?.integrity, expected);
  }
  const hits = [];
  await scan(memory(original.subarray(0, 40)), { cancelled: () => false, update: ({ hit }) => { if (hit) hits.push(hit); } });
  assert.equal(hits[0]?.integrity, 'partial');
  assert.equal(hits[0]?.size, 0);
});

test('interrupted scan returns an incomplete checkpoint', async () => {
  let stop = false;
  const result = await scan(memory(Buffer.alloc(CHUNK * 3)), {
    cancelled: () => stop, update: ({ offset }) => { if (offset === CHUNK) stop = true; },
  });
  assert.deepEqual(result, { complete: false, offset: CHUNK });
});

test('malformed partition table is rejected and lost boot sectors are reported as candidates', async () => {
  const bytes = Buffer.alloc(4096);
  bytes.writeUInt16BE(0x55aa, 510);
  bytes[450] = 7;
  bytes.writeUInt32LE(3, 454);
  bytes.writeUInt32LE(99999, 458);
  bytes[1024] = 0xeb;
  bytes.write('NTFS    ', 1027);
  bytes.writeUInt16LE(512, 1035);
  bytes[1037] = 8;
  bytes.writeBigUInt64LE(4n, 1064);
  bytes.writeUInt16BE(0x55aa, 1534);
  const source = memory(bytes);
  assert.deepEqual(await partitions(source), []);
  const volumes = [];
  await scan(source, { deep: false, cancelled: () => false, update: ({ volume }) => { if (volume) volumes.push(volume); } });
  assert.deepEqual(volumes, [{ offset: 1024, filesystem: 'NTFS', type: 'Volume-Kandidat', size: 0 }]);
});

test('rejects inaccessible sources and resolves storage failure before writing', async () => {
  await assert.rejects(ipc.openSource(path.join(temp, 'missing.img'), false), { code: 'ENOENT' });
  await assert.rejects(ipc.openSource(temp, true), /unterstütztes/);
  await assert.rejects(ipc.openSource(temp, false), /unterstütztes/);
  await assert.rejects(ipc.checkSpace(temp, 2n ** 100n), /zu wenig/);
});

test('does not replace existing files and removes interrupted output', async () => {
  const signal = new AbortController();
  await fs.writeFile(path.join(temp, 'existing'), 'keep');
  await assert.rejects(ipc.writeFile(temp, 'existing', 2, signal.signal, () => {}), { code: 'EEXIST' });
  assert.equal(await fs.readFile(path.join(temp, 'existing'), 'utf8'), 'keep');
  await assert.rejects(ipc.writeFile(temp, 'cancelled', 2, signal.signal, async (write) => {
    await write(Buffer.from('a'));
    signal.abort();
  }), { name: 'AbortError' });
  await assert.rejects(fs.stat(path.join(temp, 'cancelled')), { code: 'ENOENT' });
});

test('Electron recovery handlers keep sources scoped to the authorized window and reject an unverifiable destination', async () => {
  const { EventEmitter } = await import('node:events');
  const image = path.join(temp, 'ipc.img');
  const dir = await fs.mkdtemp(path.join(temp, 'same-disk-'));
  const original = await fixture('skizze.png');
  await fs.writeFile(image, original);
  const sender = new EventEmitter();
  const handlers = new Map();
  ipc({ handle: (name, action) => handlers.set(name, action) }, {
    BrowserWindow: { fromWebContents: () => null },
    dialog: {
      async showOpenDialog(_window, options) {
        return { filePaths: [options.properties.includes('openFile') ? image : dir], canceled: false };
      },
    },
    allowed: (event) => event.sender === sender,
  });
  const call = (name, ...args) => handlers.get(`recover:${name}`)({ sender }, ...args);
  const finished = async () => {
    for (let i = 0; i < 200; i++) {
      const state = call('status', 0);
      if (!state.busy) return state;
      await new Promise((resolve) => setTimeout(resolve, 5));
    }
    assert.fail('OpenRecover operation did not finish');
  };
  try {
    assert.throws(() => handlers.get('recover:info')({}), /Modulfenster/);
    await assert.rejects(call('open', '/dev/sda'), /Unbekannter/);
    assert.equal((await call('open', null)).size, original.length);
    call('scan', 'deep', -1, false);
    const state = await finished();
    assert.equal(state.complete, true);
    assert.equal(state.hits[0].extension, 'png');
    assert.equal(sha(await call('preview', 0)), sha(original));
    if (process.platform === 'linux') {
      assert.equal(await call('export', 'files', [0]), true);
      assert.equal((await finished()).complete, false);
      assert.deepEqual(await fs.readdir(dir), []);
    }
  } finally {
    sender.emit('destroyed');
  }
});

test('falls back to an intact backup GPT when the primary header is damaged', async () => {
  const { crc32 } = await import('node:zlib');
  const sector = 512;
  const disk = Buffer.alloc(32 * sector);
  const table = disk.subarray(30 * sector, 31 * sector);
  table[0] = 1;
  table.writeBigUInt64LE(8n, 32);
  table.writeBigUInt64LE(15n, 40);
  const backup = disk.subarray(31 * sector);
  backup.write('EFI PART');
  backup.writeUInt32LE(0x10000, 8);
  backup.writeUInt32LE(92, 12);
  backup.writeBigUInt64LE(31n, 24);
  backup.writeBigUInt64LE(1n, 32);
  backup.writeBigUInt64LE(4n, 40);
  backup.writeBigUInt64LE(29n, 48);
  backup.writeBigUInt64LE(30n, 72);
  backup.writeUInt32LE(4, 80);
  backup.writeUInt32LE(128, 84);
  backup.writeUInt32LE(crc32(table), 88);
  backup.writeUInt32LE(crc32(backup.subarray(0, 92)), 16);
  disk.write('EFI PART', sector);
  assert.deepEqual(await partitions(memory(disk)), [
    { offset: 8 * sector, size: 8 * sector, filesystem: '', type: 'GPT (Sicherungskopie)' },
  ]);
  table[1] = 1;
  assert.deepEqual(await partitions(memory(disk)), []);
});

test('resuming at a cancelled scan checkpoint finds the rest of the source', async () => {
  const png = await fixture('skizze.png');
  const image = Buffer.alloc(3 * CHUNK);
  const offsets = [512, 2 * CHUNK + 97];
  for (const offset of offsets) png.copy(image, offset);
  const source = memory(image);
  const actual = [];
  const hitFound = ({ hit }) => { if (hit?.size) actual.push(hit.offset); };
  const checkpoint = await scan(source, {
    cancelled: () => actual.length > 0,
    update: hitFound,
  });
  assert.equal(checkpoint.complete, false);
  const result = await scan(source, { start: checkpoint.offset, cancelled: () => false, update: hitFound });
  assert.equal(result.complete, true);
  assert.deepEqual(actual, offsets);
});
