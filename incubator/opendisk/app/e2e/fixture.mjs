import { mkdirSync, writeFileSync, symlinkSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const recorded = (name) => readFileSync(fileURLToPath(new URL(`../../crates/opendisk-core/tests/fixtures/${name}`, import.meta.url)));

export function makeFixture(dir) {
  const sys = join(dir, 'sysfs');
  const put = (rel, data) => {
    const p = join(sys, rel);
    mkdirSync(join(p, '..'), { recursive: true });
    writeFileSync(p, typeof data === 'string' ? `${data}\n` : data);
  };

  const u128 = (b, o, v) => { let x = BigInt(v); for (let i = 0; i < 16; i++) { b[o + i] = Number(x & 0xffn); x >>= 8n; } };
  const nvmeLog = () => {
    const b = Buffer.alloc(512);
    b[0] = 0; b.writeUInt16LE(314, 1); b[3] = 100; b[4] = 10; b[5] = 4;
    u128(b, 32, 41_234_567); u128(b, 48, 29_876_543); u128(b, 112, 1_482); u128(b, 128, 6_321);
    u128(b, 144, 37); u128(b, 160, 0); u128(b, 176, 12);
    return b;
  };
  const seal = (b) => { let s = 0; for (let i = 0; i < 511; i++) s = (s + b[i]) & 0xff; b[511] = (256 - s) & 0xff; return b; };
  const smartAttrs = [
    [1, 0x000f, 117, 99, 120_000_000], [3, 0x0003, 91, 91, 0], [4, 0x0032, 100, 100, 211], [5, 0x0033, 100, 100, 0], [7, 0x000f, 86, 60, 412_000_000],
    [9, 0x0032, 61, 61, 34_512], [10, 0x0013, 100, 100, 0], [12, 0x0032, 100, 100, 214], [187, 0x0032, 100, 100, 0], [188, 0x0032, 100, 99, 0],
    [190, 0x0022, 64, 52, 36], [193, 0x0032, 98, 98, 4_802], [194, 0x0022, 36, 48, 36], [197, 0x0012, 100, 100, 0], [198, 0x0010, 100, 100, 0], [199, 0x003e, 200, 200, 0],
  ];
  const smartData = () => {
    const b = Buffer.alloc(512); b[0] = 0x10;
    smartAttrs.forEach(([id, flags, cur, worst, raw], i) => {
      const o = 2 + i * 12; b[o] = id; b.writeUInt16LE(flags, o + 1); b[o + 3] = cur; b[o + 4] = worst; b.writeUIntLE(raw, o + 5, 6);
    });
    return seal(b);
  };
  const smartThresholds = () => {
    const t = { 1: 6, 3: 0, 4: 20, 5: 10, 7: 45, 9: 0, 10: 97, 12: 20, 187: 0, 188: 0, 190: 40, 193: 0, 194: 0, 197: 0, 198: 0, 199: 0 };
    const b = Buffer.alloc(512); b[0] = 0x10;
    Object.entries(t).forEach(([id, v], i) => { b[2 + i * 12] = Number(id); b[3 + i * 12] = v; });
    return seal(b);
  };

  const EFI = 'c12a7328-f81f-11d2-ba4b-00a0c93ec93b';
  const MSR = 'e3c9e316-0b5c-4db8-817d-f92df00215ae';
  const BASIC = 'ebd0a0a2-b9e5-4433-87c0-68b6b72699c7';
  const LINUX = '0fc63daf-8483-4772-8e79-3d69d8477de4';
  const disk = (name, devno, sectors, extra) => {
    put(`block/${name}/size`, String(sectors));
    put(`block/${name}/dev`, devno);
    for (const [k, v] of Object.entries(extra)) put(`block/${name}/${k}`, v);
  };
  const partition = (disk, name, n, devno, start, size, udev) => {
    put(`block/${disk}/${name}/partition`, String(n));
    put(`block/${disk}/${name}/start`, String(start));
    put(`block/${disk}/${name}/size`, String(size));
    put(`block/${disk}/${name}/dev`, devno);
    put(`udev/b${devno}`, Object.entries(udev).map(([k, v]) => `E:${k}=${v}`).join('\n'));
  };

  disk('nvme0n1', '259:0', 1953525168, { 'queue/rotational': '0', 'queue/logical_block_size': '512', removable: '0', ro: '0', 'device/model': 'Fixture NVMe SSD 1TB', 'device/serial': 'FX-NVME-0001', 'device/firmware_rev': '4B2QJXD7', 'device/nvme0/hwmon/hwmon2/temp1_input': '41850',
    'device/nvme0/hwmon/hwmon2/name': 'nvme', 'device/nvme0/hwmon/hwmon2/temp1_label': 'Composite', 'device/nvme0/hwmon/hwmon2/temp1_max': '82000', 'device/nvme0/hwmon/hwmon2/temp1_crit': '85000',
    'device/nvme0/hwmon/hwmon2/temp2_input': '49000', 'device/nvme0/hwmon/hwmon2/temp2_label': 'Sensor 1' });
  put('udev/b259:0', 'E:ID_PART_TABLE_TYPE=gpt');
  partition('nvme0n1', 'nvme0n1p1', 1, '259:1', 2048, 532480, { ID_PART_ENTRY_TYPE: EFI, ID_PART_ENTRY_NAME: 'EFI\\x20system\\x20partition', ID_FS_TYPE: 'vfat' });
  partition('nvme0n1', 'nvme0n1p2', 2, '259:2', 534528, 32768, { ID_PART_ENTRY_TYPE: MSR, ID_PART_ENTRY_NAME: 'Microsoft\\x20reserved\\x20partition' });
  partition('nvme0n1', 'nvme0n1p3', 3, '259:3', 567296, 1000000000, { ID_PART_ENTRY_TYPE: BASIC, ID_PART_ENTRY_NAME: 'Basic\\x20data\\x20partition', ID_FS_TYPE: 'ntfs' });
  partition('nvme0n1', 'nvme0n1p4', 4, '259:4', 1100000000, 850000000, { ID_PART_ENTRY_TYPE: LINUX, ID_PART_ENTRY_NAME: 'root', ID_FS_TYPE: 'ext4' });
  put('raw/nvme0n1/nvme-smart-log.bin', nvmeLog());

  disk('nvme1n1', '259:5', 3907029168, { 'queue/rotational': '0', 'queue/logical_block_size': '512', removable: '0', ro: '0', 'device/model': 'Fixture NVMe 2TB', 'device/serial': 'FX-SC-NVME-0002' });
  put('raw/nvme1n1/smartctl.json', recorded('fixture-smartctl-nvme-synthetic.json'));
  disk('sdc', '8:32', 976773168, { 'queue/rotational': '0', 'queue/logical_block_size': '512', removable: '0', ro: '0', 'device/model': 'Fixture SATA SSD 500GB', 'device/state': 'running', 'device/ioerr_cnt': '0x0' });
  put('raw/sdc/smartctl.json', recorded('fixture-smartctl-permission-denied-synthetic.json'));

  disk('sda', '8:0', 7814037168, { 'queue/rotational': '1', 'queue/logical_block_size': '512', removable: '0', ro: '0' });
  put('udev/b8:0', 'E:ID_PART_TABLE_TYPE=gpt');
  partition('sda', 'sda1', 1, '8:1', 2048, 7814033408, { ID_PART_ENTRY_TYPE: LINUX, ID_PART_ENTRY_NAME: 'data', ID_FS_TYPE: 'ext4' });
  put('raw/sda/ata-smart-data.bin', smartData());
  put('raw/sda/ata-smart-thresholds.bin', smartThresholds());

  disk('sdb', '8:16', 60062500, { 'queue/rotational': '0', 'queue/logical_block_size': '512', removable: '1', ro: '0' });
  put('udev/b8:16', 'E:ID_PART_TABLE_TYPE=dos');
  partition('sdb', 'sdb1', 1, '8:17', 2048, 60060452, { ID_PART_ENTRY_TYPE: '0xc', ID_FS_TYPE: 'vfat' });
  disk('loop0', '7:0', 2048, {});

  const ATA = 'devices/pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0';
  const USB = 'devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0';
  for (const [target, k, v] of [[ATA, 'model', 'Fixture HDD 4TB'], [ATA, 'vendor', 'ATA'], [ATA, 'rev', 'SC60'], [ATA, 'serial', 'FX-HDD-0002'], [ATA, 'state', 'running'], [ATA, 'ioerr_cnt', '0x3'], [USB, 'model', 'Fixture USB Flash'], [USB, 'vendor', 'Generic']]) put(`${target}/${k}`, v);
  symlinkSync(join(sys, ATA), join(sys, 'block/sda/device'));
  symlinkSync(join(sys, USB), join(sys, 'block/sdb/device'));

  const vol = (mount, name, fs, total, used, removable = false) => ({ mount, name, file_system: fs, total, available: total - used, used, kind: removable ? 'hdd' : 'ssd', removable, read_only: false });
  writeFileSync(join(sys, 'volumes.json'), JSON.stringify([
    vol('/', '/dev/nvme0n1p4', 'ext4', 428_000_000_000, 161_000_000_000),
    vol('/boot/efi', '/dev/nvme0n1p1', 'vfat', 272_000_000, 61_000_000),
    vol('/data', '/dev/sda1', 'ext4', 3_940_000_000_000, 3_610_000_000_000),
    vol('/media/usb', '/dev/sdb1', 'vfat', 30_740_000_000, 4_200_000_000, true),
    vol('/mnt/windows', '/dev/nvme0n1p3', 'ntfs', 511_990_000_000, 287_400_000_000),
  ]));
  return sys;
}
