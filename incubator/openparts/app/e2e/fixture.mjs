import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const PARTS = [
  ['B-1001', 'Spark plug NGK BR8ES', 'Ignition', 'NGK', 'Moto Parts AG', 'pcs', 'SHELF-A', 'A-01', '4', '8.90', 'CHF', '0087295110397', '12'],
  ['B-1002', 'Spark plug NGK CR9EK', 'Ignition', 'NGK', 'Moto Parts AG', 'pcs', 'SHELF-A', 'A-01', '4', '11.50', 'CHF', '', '2'],
  ['B-1003', 'Ignition coil 12 V', 'Ignition', 'Bosch', 'Auto Teile GmbH', 'pcs', 'SHELF-A', 'A-02', '1', '64.00', 'EUR', '', '1'],
  ['C-2001', 'Brake cable 1.5 mm', 'Cables', 'Venhill', 'Moto Parts AG', 'm', 'CABINET-1', 'C-1', '5', '4.50', 'CHF', '', '18.5'],
  ['C-2002', 'Throttle cable universal', 'Cables', 'Venhill', 'Moto Parts AG', 'pcs', 'CABINET-1', 'C-1', '2', '19.80', 'CHF', '', '1'],
  ['C-2003', 'Cable tie 200 x 4.8 black', 'Cables', 'Hellermann', 'Elektro Huber', 'pcs', 'CABINET-1', 'C-2', '100', '0.08', 'CHF', '', '640'],
  ['E-3001', 'Blade fuse 10 A', 'Electrics', 'Littelfuse', 'Elektro Huber', 'pcs', 'CABINET-1', 'E-1', '20', '0.35', 'CHF', '', '48'],
  ['E-3002', 'Blade fuse 15 A', 'Electrics', 'Littelfuse', 'Elektro Huber', 'pcs', 'CABINET-1', 'E-1', '20', '0.35', 'CHF', '', '9'],
  ['E-3003', 'Relay 12 V 40 A', 'Electrics', 'Hella', 'Auto Teile GmbH', 'pcs', 'CABINET-1', 'E-2', '2', '7.40', 'EUR', '', '3'],
  ['E-3004', 'Heat shrink tube 4.8 mm', 'Electrics', 'TE', 'Elektro Huber', 'm', 'CABINET-1', 'E-3', '2', '1.20', 'CHF', '', '7.5'],
  ['F-4001', 'Hex bolt M8 x 40 zinc', 'Fasteners', 'Bossard', 'Bossard', 'pcs', 'SHELF-B', 'B-01', '50', '0.32', 'CHF', '', '180'],
  ['F-4002', 'Hex nut M8 zinc', 'Fasteners', 'Bossard', 'Bossard', 'pcs', 'SHELF-B', 'B-01', '50', '0.06', 'CHF', '', '35'],
  ['F-4003', 'Washer M8 DIN 125', 'Fasteners', 'Bossard', 'Bossard', 'pcs', 'SHELF-B', 'B-02', '100', '0.03', 'CHF', '', '420'],
  ['F-4004', 'Socket screw M6 x 20 A2', 'Fasteners', 'Bossard', 'Bossard', 'pcs', 'SHELF-B', 'B-03', '30', '0.21', 'CHF', '', '75'],
  ['L-5001', 'Engine oil 10W-40 1 l', 'Lubricants', 'Motul', 'Moto Parts AG', 'l', 'SHELF-B', 'B-10', '4', '16.90', 'CHF', '3374650247434', '6'],
  ['L-5002', 'Chain spray 400 ml', 'Lubricants', 'Motul', 'Moto Parts AG', 'pcs', 'SHELF-B', 'B-10', '2', '14.50', 'CHF', '', '1'],
  ['L-5003', 'Brake fluid DOT 4 0.5 l', 'Lubricants', 'ATE', 'Auto Teile GmbH', 'pcs', 'SHELF-B', 'B-11', '2', '8.60', 'EUR', '', '4'],
  ['M-6001', 'Oil filter HF204', 'Filters', 'Hiflofiltro', 'Moto Parts AG', 'pcs', 'SHELF-A', 'A-05', '3', '12.90', 'CHF', '', '5'],
  ['M-6002', 'Air filter element', 'Filters', 'K&N', 'Moto Parts AG', 'pcs', 'SHELF-A', 'A-05', '1', '89.00', 'CHF', '', '0'],
  ['M-6003', 'Fuel filter inline 6 mm', 'Filters', 'Mahle', 'Auto Teile GmbH', 'pcs', 'SHELF-A', 'A-06', '2', '6.30', 'EUR', '', '4'],
  ['T-7001', 'Inner tube 18"', 'Tyres', 'Heidenau', 'Moto Parts AG', 'pcs', 'VAN', 'Box 1', '1', '17.00', 'CHF', '', '2'],
  ['T-7002', 'Tyre valve TR4', 'Tyres', 'Schrader', 'Moto Parts AG', 'pcs', 'VAN', 'Box 1', '10', '0.90', 'CHF', '', '25'],
  ['W-8001', 'Chain kit 520 (15/45)', 'Drive', 'DID', 'Moto Parts AG', 'set', 'SHELF-A', 'A-10', '0', '149.00', 'CHF', '', '1'],
  ['W-8002', 'Brake pads front sintered', 'Brakes', 'EBC', 'Moto Parts AG', 'pair', 'SHELF-A', 'A-11', '2', '42.50', 'CHF', '', '1'],
];

const HEAD = ['number', 'name', 'category', 'manufacturer', 'supplier', 'unit', 'location', 'bin', 'min_stock', 'price', 'currency', 'barcode', 'stock'];

const cell = (s) => (/[;"\n]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s);

export function partsCsv(dir, { broken = false } = {}) {
  const rows = PARTS.map((r) => [...r]);
  if (broken) {
    rows[3][9] = '4.505';
    rows[7][0] = 'E-3001';
    rows[12][10] = 'USD';
    rows[20][1] = '';
  }
  const lines = [HEAD.join(';'), ...rows.map((r) => r.map(cell).join(';'))];
  const path = join(dir, broken ? 'parts-broken.csv' : 'parts.csv');
  writeFileSync(path, `﻿${lines.join('\r\n')}\r\n`);
  return path;
}
