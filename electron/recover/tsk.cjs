// Optional distribution-provided Sleuth Kit executables. No shell or elevation.
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const { pipeline } = require('node:stream/promises');
const tools = ['/usr/bin', '/usr/local/bin'];
function executable(name) {
  if (process.platform !== 'linux') return null;
  return tools.map((dir) => `${dir}/${name}`).find((file) => {
    try { fs.accessSync(file, fs.constants.X_OK); return true; } catch { return false; }
  }) ?? null;
}
const available = () => ['fls', 'icat'].every(executable);

async function verifyImageMount(source) {
  if (source.disk) return;
  // TSK opens the inherited image descriptor again. A noatime or read-only
  // mount is required because its open flags are outside OpenSuite's control.
  const descriptor = await fs.promises.readFile(`/proc/self/fdinfo/${source.handle.fd}`, 'utf8');
  const mount = /^mnt_id:\s+(\d+)$/m.exec(descriptor)?.[1];
  const mountInfo = await fs.promises.readFile('/proc/self/mountinfo', 'utf8');
  const options = mountInfo.split('\n').find((line) => line.startsWith(`${mount} `))?.split(' ')[5]?.split(',');
  if (!options?.some((option) => option === 'ro' || option === 'noatime')) {
    throw new Error('Für den Dateisystemscan muss das Abbild schreibgeschützt oder mit noatime eingehängt sein.');
  }
}

function run(tool, source, volume, args, signal) {
  const file = executable(tool);
  if (!file) throw new Error('The Sleuth Kit fehlt.');
  const sector = source.sectorSize || 512;
  const volumeOffset = volume?.offset ?? 0;
  if (volumeOffset % sector) throw new Error('Der Volume-Offset ist nicht am Sektor ausgerichtet.');
  const options = tool === 'icat' ? args.slice(0, -1) : args;
  const operands = tool === 'icat' ? ['/proc/self/fd/3', args.at(-1)] : ['/proc/self/fd/3'];
  return spawn(file, ['-i', 'raw', '-b', String(sector), '-o', String(volumeOffset / sector), ...options, ...operands], {
    stdio: ['ignore', 'pipe', 'ignore', source.handle.fd], signal,
  });
}

function completion(child) {
  return new Promise((resolve, reject) => {
    child.once('error', reject);
    child.once('close', (code) => code === 0 ? resolve() : reject(new Error('The Sleuth Kit konnte das Volume oder die Datei nicht lesen.')));
  });
}

async function deleted(source, volume, signal, emit) {
  const { createInterface } = require('node:readline');
  // Body-file output contains sizes and POSIX timestamps, one record per line.
  const child = run('fls', source, volume, ['-rdp', '-m', '/'], signal);
  const done = completion(child);
  done.catch(() => {});
  const lines = createInterface({ input: child.stdout, crlfDelay: Infinity });
  let found = 0;
  let limited = false;
  try {
    for await (const line of lines) {
      const parts = line.split('|');
      if (parts.length !== 11) continue;
      const [, rawPath, inode, mode, , , bytes, , modified] = parts;
      if (!/^(?:r|-)\/r/.test(mode) || !/^\d+(?:-\d+-\d+)?$/.test(inode)) continue;
      const size = Number(bytes);
      if (!Number.isSafeInteger(size) || size <= 0) continue;
      const name = rawPath.replace(/ \(deleted(?:-realloc)?\)$/, '').split('/').pop() || `datei-${inode}`;
      if (++found > 10000) { limited = true; child.kill(); break; }
      emit({ name, path: rawPath, inode, size, offset: volume?.offset ?? 0,
        extension: name.includes('.') ? name.split('.').pop().toLowerCase() : '', integrity: 'unknown',
        modified: Number(modified) || undefined });
    }
    await done.catch((error) => { if (!limited) throw error; });
    return !limited;
  } finally {
    lines.close();
    if (child.exitCode === null && child.signalCode === null) child.kill();
  }
}

async function recover(source, volume, inode, signal, output) {
  const child = run('icat', source, volume, ['-r', inode], signal);
  const done = completion(child);
  try {
    await Promise.all([pipeline(child.stdout, output, { signal }), done]);
  } finally {
    if (child.exitCode === null && child.signalCode === null) child.kill();
  }
}

module.exports = { available, deleted, recover, verifyImageMount };
