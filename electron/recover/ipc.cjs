const fs = require('node:fs/promises');
const { constants } = require('node:fs');
const { createHash, randomUUID } = require('node:crypto');
const { Writable } = require('node:stream');
const path = require('node:path');
const devices = require('./devices.cjs');
const tsk = require('./tsk.cjs');

async function openSource(file, raw) {
  const stat = await fs.lstat(file);
  if (raw ? !stat.isBlockDevice() : !stat.isFile()) throw new Error('Die gewählte Quelle ist kein unterstütztes Gerät oder Abbild.');
  let flags = constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0);
  if (process.platform === 'linux' && !raw) {
    // O_NOATIME keeps reads of an image from updating source metadata.
    flags |= constants.O_NOATIME;
  }
  const handle = await fs.open(file, flags);
  try {
    const identity = await handle.stat({ bigint: true });
    if (raw ? !identity.isBlockDevice() : !identity.isFile()) throw new Error('Die Quelle wurde gewechselt.');
    const disk = raw ? await devices.physicalDisk(identity.rdev) : null;
    if (disk && disk.name !== path.basename(file)) throw new Error('Die Gerätekennung stimmt nicht überein.');
    const size = disk ? Number(await devices.field(disk.dir, 'size')) * 512 : Number(identity.size);
    const sectorSize = disk ? Number(await devices.field(disk.dir, 'queue/logical_block_size')) : undefined;
    if (!Number.isSafeInteger(size) || size <= 0 || (disk && ![512, 4096].includes(sectorSize))) throw new Error('Ungültige Quellgrösse oder Sektorgrösse.');
    return {
      handle, disk, size, sectorSize, name: path.basename(file),
      async verify() {
        const now = await handle.stat({ bigint: true });
        if (disk) {
          const current = await devices.physicalDisk(now.rdev);
          if (current.dir !== disk.dir || current.sequence !== disk.sequence) throw new Error('Der Quelldatenträger wurde gewechselt.');
        } else if (now.size !== identity.size || now.mtimeNs !== identity.mtimeNs || now.ctimeNs !== identity.ctimeNs) {
          throw new Error('Das Abbild hat sich seit dem Öffnen geändert.');
        }
      },
      async read(offset, length) {
        if (!Number.isSafeInteger(offset) || !Number.isSafeInteger(length) || offset < 0 || length < 0 || offset + length > size) {
          throw new Error('Lesezugriff ausserhalb der Quelle.');
        }
        const data = Buffer.allocUnsafe(length);
        let read = 0;
        while (read < length) {
          const { bytesRead } = await handle.read(data, read, length - read, offset + read);
          if (!bytesRead) throw new Error('Die Quelle konnte nicht vollständig gelesen werden.');
          read += bytesRead;
        }
        return data;
      },
    };
  } catch (error) {
    await handle.close();
    throw error;
  }
}

async function checkSpace(dir, bytes) {
  const space = await fs.statfs(dir, { bigint: true });
  if (space.bavail * space.bsize < BigInt(bytes)) throw new Error('Auf dem Ziel ist zu wenig freier Speicherplatz.');
}

async function writeFile(dir, name, bytes, signal, produce) {
  const filename = path.join(dir, name);
  const handle = await fs.open(filename, 'wx', 0o600);
  const hash = createHash('sha256');
  let written = 0;
  const write = async (chunk) => {
    signal.throwIfAborted();
    if (written + chunk.length > bytes) throw new Error('Die gelesene Datei überschreitet die erwartete Grösse.');
    let offset = 0;
    while (offset < chunk.length) {
      const { bytesWritten } = await handle.write(chunk, offset, chunk.length - offset);
      if (!bytesWritten) throw new Error('Schreibvorgang ohne Fortschritt.');
      offset += bytesWritten;
    }
    hash.update(chunk);
    written += chunk.length;
  };
  try {
    await produce(write);
    signal.throwIfAborted();
    if (written !== bytes) throw new Error('Die Datei konnte nur teilweise gelesen werden.');
    await handle.sync();
    await handle.close();
    return { name, bytes: written, sha256: hash.digest('hex') };
  } catch (error) {
    await handle.close().catch(() => {});
    await fs.unlink(filename).catch(() => {});
    throw error;
  }
}

function safeName(hit) {
  const original = hit.name.replace(/[^a-zA-Z0-9._ -]/g, '_').slice(-120).replace(/[. ]+$/, '');
  return `${hit.id}-${original || 'Datei'}`;
}

module.exports = (ipc, { BrowserWindow, dialog, allowed }) => {
  const sessions = new WeakMap();
  function handle(channel, action) {
    ipc.handle(`recover:${channel}`, (event, ...args) => {
      if (!allowed(event)) throw new Error('OpenRecover IPC ist nur im Modulfenster verfügbar.');
      const sender = event.sender;
      let state = sessions.get(sender);
      if (!state) {
        state = { hits: [], volumes: [], results: [] };
        sessions.set(sender, state);
        const clean = () => {
          state.closed = true;
          state.controller?.abort();
          if (!state.controller) state.source?.handle.close().catch(() => {});
          sessions.delete(sender);
          sender.removeListener('did-start-navigation', navigate);
          sender.removeListener('destroyed', clean);
          sender.removeListener('render-process-gone', clean);
        };
        const navigate = (_event, _url, _inPlace, mainFrame) => { if (mainFrame) clean(); };
        sender.on('did-start-navigation', navigate);
        sender.once('destroyed', clean);
        sender.once('render-process-gone', clean);
      }
      return action(state, BrowserWindow.fromWebContents(sender), ...args);
    });
  }
  function idle(state, required = true) {
    if (state.controller || state.opening) throw new Error('OpenRecover ist beschäftigt.');
    if (required && !state.source) throw new Error('Zuerst eine Quelle öffnen.');
  }
  function begin(state, phase, task) {
    const controller = new AbortController();
    state.controller = controller;
    state.phase = phase;
    state.error = '';
    state.progress = 0;
    state.complete = false;
    Promise.resolve().then(() => task(controller.signal)).then((complete) => {
      state.complete = complete;
      if (['quick', 'deep', 'volumes'].includes(phase)) state.lastScan = { mode: phase, complete, progress: state.progress };
    }).catch((error) => {
      if (!controller.signal.aborted) state.error = error.message;
      if (['quick', 'deep', 'volumes'].includes(phase)) state.lastScan = { mode: phase, complete: false, progress: state.progress };
    }).finally(async () => {
      state.controller = null;
      if (state.closed) await state.source?.handle.close().catch(() => {});
    });
  }
  handle('info', async () => ({ disks: await devices.disks(), native: process.platform === 'linux', quick: tsk.available() }));
  handle('open', async (state, window, diskId) => {
    idle(state, false);
    state.opening = true;
    let source;
    try {
      let file;
      if (diskId === null) {
        const result = await dialog.showOpenDialog(window, { title: 'Rohabbild öffnen', properties: ['openFile'] });
        if (result.canceled || state.closed) return null;
        file = result.filePaths[0];
      } else {
        const disk = typeof diskId === 'string' && (await devices.disks()).find(({ id }) => id === diskId);
        if (!disk) throw new Error('Unbekannter Datenträger.');
        file = `/dev/${disk.name}`;
      }
      source = await openSource(file, diskId !== null);
      if (source.disk && `${source.disk.name}:${source.disk.sequence}` !== diskId) throw new Error('Der Quelldatenträger wurde gewechselt.');
      const { partitions } = await import('./image.mjs');
      const volumes = await partitions(source);
      if (state.closed) return null;
      await state.source?.handle.close();
      Object.assign(state, { source, volumes, hits: [], results: [], phase: '', complete: false, error: '', lastScan: undefined, checkpoint: undefined });
      source = null;
      return { name: state.source.name, size: state.source.size, raw: !!state.source.disk, volumes };
    } finally {
      state.opening = false;
      await source?.handle.close();
    }
  });
  handle('scan', (state, _window, mode, index, resume) => {
    idle(state);
    if (!['deep', 'quick', 'volumes'].includes(mode) || !Number.isInteger(index) || index < -1 || index >= state.volumes.length) {
      throw new Error('Ungültige Scan-Konfiguration.');
    }
    if (mode === 'quick' && !tsk.available()) throw new Error('The Sleuth Kit ist erforderlich.');
    const chosen = state.volumes[index];
    if (mode === 'deep' && chosen && !chosen.size) throw new Error('Dieser Volume-Kandidat hat keine bestätigte Grösse.');
    const checkpoint = state.checkpoint;
    if (typeof resume !== 'boolean' || (resume && (!checkpoint || checkpoint.mode !== mode || checkpoint.index !== index))) {
      throw new Error('Dieser Scan kann mit der aktuellen Konfiguration nicht fortgesetzt werden.');
    }
    if (!resume) state.hits = [];
    state.checkpoint = undefined;
    state.lastScan = { mode, complete: false, progress: 0 };
    const record = (hit) => {
      if (state.hits.length < 10000) state.hits.push({ ...hit, id: state.hits.length, volume: chosen });
    };
    begin(state, mode, async (signal) => {
      const source = state.source;
      await source.verify();
      if (mode === 'quick') {
        if (!chosen && state.volumes.some((volume) => volume.offset > 0 && volume.size > 0)) {
          throw new Error('Für den Dateisystemscan zuerst ein Volume auswählen.');
        }
        await tsk.verifyImageMount(source);
        const complete = await tsk.deleted(source, chosen, signal, record);
        await source.verify();
        return complete;
      }
      const { scan } = await import('./image.mjs');
      const scope = mode === 'deep' ? chosen : undefined;
      const start = scope?.offset ?? 0;
      const result = await scan(source, {
        scope, start: resume ? checkpoint.offset : start, deep: mode === 'deep',
        cancelled: () => signal.aborted || state.hits.length >= 10000,
        update({ offset, hit, volume }) {
          if (hit) record(hit);
          if (volume && !state.volumes.some((known) => known.offset === volume.offset) && state.volumes.length < 4096) state.volumes.push(volume);
          if (offset !== undefined) state.progress = (offset - start) / (scope?.size ?? source.size);
        },
      });
      await source.verify();
      if (!result.complete && state.hits.length < 10000) state.checkpoint = { mode, index, offset: result.offset };
      return result.complete;
    });
  });
  handle('status', (state, _window, cursor) => {
    if (!Number.isInteger(cursor) || cursor < 0) throw new Error('Ungültiger Ergebnisindex.');
    return {
      phase: state.phase, busy: !!state.controller, progress: state.progress ?? 0, total: state.hits.length,
      hits: state.hits.slice(cursor, cursor + 500), volumes: state.volumes, complete: state.complete, error: state.error,
      results: state.results.slice(-500), checkpoint: state.checkpoint,
    };
  });
  handle('cancel', (state) => state.controller?.abort());
  handle('smart', async (state) => {
    idle(state);
    state.opening = true;
    try { return await require('./smart.cjs')(state.source); }
    finally { state.opening = false; }
  });
  handle('preview', async (state, _window, id) => {
    idle(state);
    const hit = Number.isInteger(id) && state.hits[id];
    if (!hit || hit.inode || !['jpg', 'png'].includes(hit.extension) || !hit.size || hit.size > 8 * 1024 * 1024) return null;
    state.opening = true;
    try {
      const source = state.source;
      await source.verify();
      const content = await source.read(hit.offset, hit.size);
      await source.verify();
      return new Uint8Array(content);
    } finally {
      state.opening = false;
    }
  });
  handle('export', async (state, window, operation, ids) => {
    idle(state);
    if (process.platform !== 'linux') throw new Error('Der physische Datenträgervergleich ist nur unter Linux verfügbar.');
    if (!['files', 'image', 'report'].includes(operation) || (operation === 'image' && !state.source.disk)) throw new Error('Ungültiger Export.');
    if (!Array.isArray(ids) || ids.length > 10000 || ids.some((id) => !Number.isInteger(id) || !state.hits[id]?.size)) throw new Error('Ungültige Dateiauswahl.');
    const selected = [...new Set(ids)].map((id) => state.hits[id]);
    if (operation === 'files' && !selected.length) throw new Error('Keine Dateien ausgewählt.');
    state.opening = true;
    try {
      const result = await dialog.showOpenDialog(window, { title: 'Ziel auf einem anderen physischen Datenträger wählen', properties: ['openDirectory'] });
      if (result.canceled || state.closed) return false;
      const dest = result.filePaths[0];
      begin(state, operation, async (signal) => {
        const source = state.source;
        await source.verify();
        const target = await fs.open(dest, constants.O_RDONLY | constants.O_DIRECTORY | constants.O_NOFOLLOW);
        try {
          const dir = `/proc/self/fd/${target.fd}`;
          const identity = await devices.separateDestination(source, target);
          const verify = async () => {
            signal.throwIfAborted();
            await source.verify();
            const now = await devices.separateDestination(source, target);
            if (now.to.sequence !== identity.to.sequence || now.from.sequence !== identity.from.sequence) throw new Error('Ein Datenträger wurde gewechselt.');
          };
          const stamp = randomUUID();
          const copy = (offset, length, onProgress) => async (write) => {
            const { CHUNK } = await import('./image.mjs');
            for (let i = 0; i < length; i += CHUNK) {
              signal.throwIfAborted();
              await write(await source.read(offset + i, Math.min(CHUNK, length - i)));
              onProgress(Math.min(length, i + CHUNK));
            }
            await verify();
          };
          if (operation === 'image') {
            await checkSpace(dir, source.size);
            const file = await writeFile(dir, `OpenRecover-${stamp}.img`, source.size, signal,
              copy(0, source.size, (bytes) => { state.progress = bytes / source.size; }));
            state.results.push(file);
          } else if (operation === 'files') {
            const total = selected.reduce((sum, hit) => sum + BigInt(hit.size), 0n);
            await checkSpace(dir, total);
            let copied = 0n;
            const progress = (bytes) => { state.progress = Number(copied + BigInt(bytes)) / Number(total); };
            for (const hit of selected) {
              await verify();
              const produce = hit.inode ? async (write) => {
                let bytes = 0;
                const stream = new Writable({
                  write(chunk, _encoding, callback) {
                    write(chunk).then(() => { bytes += chunk.length; progress(bytes); callback(); }, callback);
                  },
                });
                await tsk.verifyImageMount(source);
                await tsk.recover(source, hit.volume, hit.inode, signal, stream);
                await verify();
              } : copy(hit.offset, hit.size, progress);
              const file = await writeFile(dir, `${stamp.slice(0, 8)}-${safeName(hit)}`, hit.size, signal, produce);
              state.results.push(file);
              copied += BigInt(hit.size);
            }
          } else {
            const report = Buffer.from(JSON.stringify({
              version: 1, created: new Date().toISOString(), source: { name: source.name, size: source.size },
              scan: state.lastScan, checkpoint: state.checkpoint, volumes: state.volumes, hits: state.hits, outputs: state.results,
            }, null, 2));
            await checkSpace(dir, report.length);
            await verify();
            await writeFile(dir, `OpenRecover-${stamp}.json`, report.length, signal, (write) => write(report));
          }
          state.progress = 1;
          return true;
        } finally {
          await target.close();
        }
      });
      return true;
    } finally {
      state.opening = false;
    }
  });
};

module.exports.openSource = openSource;
module.exports.checkSpace = checkSpace;
module.exports.writeFile = writeFile;
