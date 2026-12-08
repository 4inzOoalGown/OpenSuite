const fs = require('node:fs/promises');
const path = require('node:path');

const field = async (dir, name) => (await fs.readFile(path.join(dir, name), 'utf8')).trim();

function deviceNumber(number) {
  // Linux dev_t encoding (glibc major()/minor()).
  const major = ((number >> 8n) & 0xfffn) | ((number >> 32n) & 0xfffff000n);
  const minor = (number & 0xffn) | ((number >> 12n) & 0xffffff00n);
  return `${major}:${minor}`;
}

async function physicalDisk(number) {
  if (process.platform !== 'linux') throw new Error('Die physische Datenträgerprüfung ist auf diesem System nicht verfügbar.');
  let dir = await fs.realpath(`/sys/dev/block/${deviceNumber(number)}`);
  if (await field(dir, 'partition').catch(() => null)) dir = path.dirname(dir);
  // Reject aggregate, loop, encrypted virtual and network devices.
  if (!dir.startsWith('/sys/devices/') || dir.startsWith('/sys/devices/virtual/') ||
      !/^(sd[a-z]+|nvme\d+n\d+|mmcblk\d+|vd[a-z]+)$/.test(path.basename(dir)) ||
      (await fs.readdir(path.join(dir, 'slaves'))).length) {
    throw new Error('Physischer Datenträger konnte nicht eindeutig ermittelt werden.');
  }
  const sequence = await field(dir, 'diskseq');
  const parent = path.basename(dir).startsWith('nvme') ? path.dirname(dir) : dir;
  const wwid = await field(dir, 'wwid').catch(() => field(dir, 'device/wwid').catch(() => ''));
  return { dir, parent, sequence, wwid, dev: await field(dir, 'dev'), name: path.basename(dir) };
}

async function disks() {
  if (process.platform !== 'linux') return [];
  const entries = await fs.readdir('/sys/class/block');
  const results = await Promise.all(entries.map(async (name) => {
    try {
      const stats = await fs.stat(`/dev/${name}`, { bigint: true });
      if (!stats.isBlockDevice()) return null;
      const disk = await physicalDisk(stats.rdev);
      if (name !== disk.name) return null;
      return {
        id: `${name}:${disk.sequence}`,
        name,
        size: Number(await field(disk.dir, 'size')) * 512,
        model: await field(disk.dir, 'device/model').catch(() => ''),
        bus: disk.dir.includes('/usb') ? 'USB' : name.startsWith('nvme') ? 'NVMe' : '',
      };
    } catch { return null; }
  }));
  return results.filter(Boolean);
}

async function separateDestination(source, target) {
  const sourceStat = await source.handle.stat({ bigint: true });
  const destinationStat = await target.stat({ bigint: true });
  const from = await physicalDisk(sourceStat.isBlockDevice() ? sourceStat.rdev : sourceStat.dev);
  const to = await physicalDisk(destinationStat.dev);
  if (from.parent === to.parent || from.dev === to.dev || (from.wwid && from.wwid === to.wwid)) {
    throw new Error('Quelle und Ziel liegen auf demselben physischen Datenträger.');
  }
  if (source.disk && (from.dir !== source.disk.dir || from.sequence !== source.disk.sequence)) {
    throw new Error('Der Quelldatenträger wurde gewechselt.');
  }
  return { from, to };
}

module.exports = { physicalDisk, disks, separateDestination, field };
