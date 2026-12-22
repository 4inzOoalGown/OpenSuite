import { mkdirSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const w = (p, s) => { mkdirSync(dirname(p), { recursive: true }); writeFileSync(p, s); };

export function syntheticSysfs(root) {
  const sys = join(root, 'sys');
  const dev = (bus, name, real, files, driver, module) => {
    const d = join(sys, 'devices', real);
    mkdirSync(d, { recursive: true });
    for (const [k, v] of Object.entries(files)) w(join(d, k), `${v}\n`);
    const link = join(sys, 'bus', bus, 'devices', name);
    mkdirSync(dirname(link), { recursive: true });
    symlinkSync(d, link);
    if (driver) {
      const dd = join(sys, 'bus', bus, 'drivers', driver);
      mkdirSync(dd, { recursive: true });
      symlinkSync(dd, join(d, 'driver'));
      if (module) {
        mkdirSync(join(sys, 'module', module), { recursive: true });
        try { symlinkSync(join(sys, 'module', module), join(dd, 'module')); } catch { }
      }
    }
  };
  const pci = (slot, vendor, device, cls, driver, module) => dev('pci', slot, `pci0000:00/${slot}`, {
    vendor: `0x${vendor}`, device: `0x${device}`, class: `0x${cls}`,
    modalias: `pci:v0000${vendor.toUpperCase()}d0000${device.toUpperCase()}sv00001028sd00000B45bc${cls.slice(0, 2).toUpperCase()}sc${cls.slice(2, 4).toUpperCase()}i${cls.slice(4, 6)}`,
  }, driver, module);
  pci('0000:00:00.0', '8086', '4621', '060000', null, null);
  pci('0000:00:02.0', '8086', '46a6', '030000', 'i915', 'i915');
  pci('0000:00:04.0', '8086', '461d', '118000', 'proc_thermal_pci', 'processor_thermal_device_pci');
  pci('0000:00:14.0', '8086', '51ed', '0c0330', 'xhci_hcd', null);
  pci('0000:00:14.3', '8086', '51f0', '028000', 'iwlwifi', 'iwlwifi');
  pci('0000:00:1f.3', '8086', '51c8', '040380', 'snd_hda_intel', 'snd_hda_intel');
  pci('0000:00:1f.4', '8086', '51a3', '0c0500', null, null);
  pci('0000:01:00.0', '10de', '25a2', '030200', 'nvidia', 'nvidia');
  pci('0000:02:00.0', '144d', 'a80a', '010802', 'nvme', 'nvme');
  pci('0000:03:00.0', '10ec', '5261', 'ff0000', null, null);
  dev('usb', '1-3', 'pci0000:00/0000:00:14.0/usb1/1-3', { idVendor: '1a86', idProduct: '7523', bDeviceClass: 'ff', product: 'USB Serial', manufacturer: 'Fixture' }, 'usb', null);
  dev('usb', '1-3:1.0', 'pci0000:00/0000:00:14.0/usb1/1-3/1-3:1.0', { bInterfaceClass: 'ff', modalias: 'usb:v1A86p7523d0264dcFFdsc00dp00icFFisc01ip02in00' }, 'ch341', 'ch341');
  dev('usb', '1-4', 'pci0000:00/0000:00:14.0/usb1/1-4', { idVendor: '046d', idProduct: 'c52b', bDeviceClass: '00', product: 'USB Receiver', manufacturer: 'Fixture Logi' }, 'usb', null);
  dev('usb', '1-4:1.0', 'pci0000:00/0000:00:14.0/usb1/1-4/1-4:1.0', { bInterfaceClass: '03', modalias: 'usb:v046DpC52Bd1211dc00dsc00dp00ic03isc01ip01in00' }, 'usbhid', 'usbhid');
  dev('usb', '1-7', 'pci0000:00/0000:00:14.0/usb1/1-7', { idVendor: '0bda', idProduct: '5634', bDeviceClass: 'ef', product: 'Integrated Webcam', manufacturer: 'Fixture CNF', serial: 'FX20260117A' }, 'usb', null);
  dev('usb', '1-7:1.0', 'pci0000:00/0000:00:14.0/usb1/1-7/1-7:1.0', { bInterfaceClass: '0e', modalias: 'usb:v0BDAp5634d0001dcEFdsc02dp01ic0Eisc01ip01in00' }, 'uvcvideo', 'uvcvideo');
  dev('acpi', 'PNP0C0A:00', 'LNXSYSTM:00/PNP0C0A:00', { path: '\\_SB_.BAT0', modalias: 'acpi:PNP0C0A:' }, null, null);
  dev('hid', '0003:046D:C52B.0001', 'pci0000:00/0000:00:14.0/usb1/1-4/1-4:1.0/0003:046D:C52B.0001', { uevent: 'DRIVER=hid-generic\nHID_NAME=Fixture Logi USB Receiver\nMODALIAS=hid:b0003g0001v0000046Dp0000C52B' }, 'hid-generic', null);
  dev('cpu', 'cpu0', 'system/cpu/cpu0', {}, null, null);
  w(join(sys, 'module', 'nvidia', 'version'), '550.54.14\n');
  w(join(sys, 'module', 'nvidia', 'taint'), 'POE\n');
  w(join(sys, 'module', 'iwlwifi', 'srcversion'), '5C3A0E1B2D4F6A7B8C9D0E1\n');
  const proc = join(root, 'modules');
  w(proc, [
    'nvidia_modeset 1310720 0 - Live 0x0000000000000000 (POE)',
    'nvidia 56823808 1 nvidia_modeset, Live 0x0000000000000000 (POE)',
    'i915 4136960 3 - Live 0x0000000000000000',
    'iwlwifi 520192 1 iwlmvm, Live 0x0000000000000000',
    'iwlmvm 655360 0 - Live 0x0000000000000000',
    'snd_hda_intel 61440 2 - Live 0x0000000000000000',
    'processor_thermal_device_pci 16384 0 - Live 0x0000000000000000',
    'nvme 57344 3 - Live 0x0000000000000000',
    'ch341 24576 0 - Live 0x0000000000000000',
    'usbhid 77824 0 - Live 0x0000000000000000',
    'uvcvideo 139264 0 - Live 0x0000000000000000',
    'fixture_vendor_mod 12288 0 - Live 0x0000000000000000 (O)',
  ].join('\n') + '\n');
  const ids = join(root, 'ids');
  w(join(ids, 'pci.ids'), [
    '# synthetic fixture subset',
    '8086  Intel Corporation',
    '\t4621  12th Gen Core Processor Host Bridge/DRAM Registers',
    '\t461d  Alder Lake Innovation Platform Framework Processor Participant',
    '\t46a6  Alder Lake-P GT2 [Iris Xe Graphics]',
    '\t51c8  Alder Lake PCH-P High Definition Audio Controller',
    '\t51ed  Alder Lake PCH USB 3.2 xHCI Host Controller',
    '\t51f0  Alder Lake-P PCH CNVi WiFi',
    '10de  NVIDIA Corporation',
    '\t25a2  GA107M [GeForce RTX 3050 Mobile]',
    '10ec  Realtek Semiconductor Co., Ltd.',
    '\t5261  RTS5261 PCI Express Card Reader',
    '144d  Samsung Electronics Co Ltd',
    '\ta80a  NVMe SSD Controller PM9A1/PM9A3/980PRO',
    '',
  ].join('\n'));
  const dmi = { sys_vendor: 'Example Computers Inc.', product_name: 'ExampleBook 14', board_vendor: 'Example Computers Inc.', board_name: 'EB14', bios_vendor: 'Example BIOS Ltd.', bios_version: '1.77', bios_date: '03/21/2024', product_serial: 'SECRET-SERIAL' };
  for (const [k, v] of Object.entries(dmi)) w(join(sys, 'class/dmi/id', k), `${v}\n`);
  w(join(sys, 'firmware/dmi/tables/DMI'), 'SECRET-DMI');
  mkdirSync(join(sys, 'firmware/efi'), { recursive: true });
  w(join(sys, 'block/nvme0n1/device/model'), 'Example NVMe SSD 512GB\n');
  w(join(sys, 'block/nvme0n1/size'), '1000215216\n');
  w(join(sys, 'block/nvme0n1/queue/rotational'), '0\n');
  w(join(sys, 'class/net/wlx02005esecret/address'), 'SECRET-MAC\n');
  mkdirSync(join(sys, 'class/net/wlx02005esecret/wireless'), { recursive: true });
  symlinkSync(join(sys, 'devices/pci0000:00/0000:00:14.3'), join(sys, 'class/net/wlx02005esecret/device'));
  w(join(root, 'etc/os-release'), 'PRETTY_NAME="Example Linux 24.04 LTS"\n');
  w(join(root, 'etc/hostname'), 'SECRET-HOST\n');
  w(join(root, 'proc/sys/kernel/osrelease'), '6.8.0-45-generic\n');
  w(join(root, 'proc/sys/kernel/arch'), 'x86_64\n');
  w(join(root, 'proc/meminfo'), 'MemTotal:       16303428 kB\n');
  w(join(root, 'proc/cpuinfo'), [0, 1, 2, 3].map((i) => `processor\t: ${i}\nmodel name\t: Example Core CPU\nphysical id\t: 0\ncore id\t\t: ${i >> 1}\n`).join('\n'));
  const unplug = (bus, name, real) => {
    unlinkSync(join(sys, 'bus', bus, 'devices', name));
    rmSync(join(sys, 'devices', real), { recursive: true, force: true });
  };
  const usb = 'pci0000:00/0000:00:14.0/usb1';
  const change = () => {
    w(join(sys, 'module', 'nvidia', 'version'), '560.35.03\n');
    unlinkSync(join(sys, 'devices/pci0000:00/0000:00:14.3/driver'));
    unplug('hid', '0003:046D:C52B.0001', `${usb}/1-4/1-4:1.0/0003:046D:C52B.0001`);
    unplug('usb', '1-4:1.0', `${usb}/1-4/1-4:1.0`);
    unplug('usb', '1-4', `${usb}/1-4`);
    unplug('usb', '1-7:1.0', `${usb}/1-7/1-7:1.0`);
    unplug('usb', '1-7', `${usb}/1-7`);
    dev('usb', '1-9', `${usb}/1-9`, { idVendor: '0bda', idProduct: '5634', bDeviceClass: 'ef', product: 'Integrated Webcam', manufacturer: 'Fixture CNF', serial: 'FX20260117A' }, 'usb', null);
    dev('usb', '1-9:1.0', `${usb}/1-9/1-9:1.0`, { bInterfaceClass: '0e', modalias: 'usb:v0BDAp5634d0001dcEFdsc02dp01ic0Eisc01ip01in00' }, 'uvcvideo', 'uvcvideo');
    dev('usb', '1-2', `${usb}/1-2`, { idVendor: '0781', idProduct: '5581', bDeviceClass: '00', product: 'Example Stick', manufacturer: 'Fixture', serial: 'EX00112233' }, 'usb', null);
  };
  return { sys, proc, ids, change };
}
