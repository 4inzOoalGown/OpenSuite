import { spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export function ipcClient(bin, data) {
  return (cmd, args = {}) => {
    const r = spawnSync(bin, ['--data', data, 'ipc', cmd, JSON.stringify(args)], { encoding: 'utf8' });
    const out = JSON.parse(r.stdout);
    if (out.err) throw new Error(`${cmd}: ${out.err}`);
    return out.ok;
  };
}

export function pdfText(buf) {
  const win = new TextDecoder('windows-1252');
  const raw = buf.toString('latin1');
  const out = [];
  const esc = { n: '\n', r: '\r', t: '\t', b: '\b', f: '\f' };
  for (let i = 0; i < raw.length; i++) {
    let str = null;
    let end = i;
    if (raw[i] === '(') {
      let depth = 1, k = i + 1, body = '';
      while (k < raw.length && depth > 0) {
        const ch = raw[k];
        if (ch === '\\') {
          const oct = /^[0-7]{1,3}/.exec(raw.slice(k + 1, k + 4));
          if (oct) { body += String.fromCharCode(parseInt(oct[0], 8)); k += 1 + oct[0].length; continue; }
          body += esc[raw[k + 1]] ?? raw[k + 1];
          k += 2;
          continue;
        }
        if (ch === '(') depth++;
        if (ch === ')' && --depth === 0) break;
        body += ch;
        k++;
      }
      str = body;
      end = k;
    } else if (raw[i] === '<' && raw[i + 1] !== '<') {
      const m = /^<([0-9A-Fa-f\s]*)>/.exec(raw.slice(i, i + 4096));
      if (m) { str = Buffer.from(m[1].replace(/\s/g, ''), 'hex').toString('latin1'); end = i + m[0].length - 1; }
    }
    if (str == null) continue;
    if (/^\s*Tj/.test(raw.slice(end + 1, end + 8))) out.push(win.decode(Buffer.from(str, 'latin1')));
    i = end;
  }
  return out.join('\n');
}

function rng(seed) {
  let s = seed >>> 0;
  return () => { s = (s * 1664525 + 1013904223) >>> 0; return s / 2 ** 32; };
}

const iso = (d) => d.toISOString().slice(0, 10);
const addDays = (s, n) => { const d = new Date(`${s}T00:00:00Z`); d.setUTCDate(d.getUTCDate() + n); return iso(d); };

export function seed(bin, data, dir, until = '2026-12-05') {
  const ipc = ipcClient(bin, data);
  const files = join(dir, 'documents');
  mkdirSync(files, { recursive: true });
  const golf = ipc('save_vehicle', { vehicle: { kind: 'car', name: 'VW Golf Variant', make: 'Volkswagen', model: 'Golf Variant 1.5 TSI', year: 2019, vin: 'WVWZZZAUZKP512345', plate: 'ZH 482 913', fuel: 'petrol', currency: 'CHF', purchase_date: '2021-05-20', purchase_price: 1_890_000, purchase_km: 38_500 } }).vehicle.id;
  const r = rng(7);
  let km = 61_200;
  let date = '2025-01-04';
  ipc('save', { kind: 'odometer', record: { vehicle_id: golf, date: '2024-12-31', km: 61_050, note: 'Year end' } });
  let i = 0;
  const pts = [['2024-12-31', 61_050]];
  while (date <= until) {
    pts.push([date, km]);
    const litres = Math.round((38 + r() * 9) * 100) * 10;
    const price = 1.82 + r() * 0.16;
    const full = i % 7 !== 3;
    ipc('save', { kind: 'fuel', record: { vehicle_id: golf, date, km, quantity: full ? litres : Math.round(litres * 0.5), amount: Math.round((full ? litres : litres * 0.5) / 1000 * price * 100), full, station: ['Migrol Zürich', 'Shell Winterthur', 'Avia Baden', 'Coop Pronto Uster'][i % 4] } });
    km += Math.round(560 + r() * 220);
    date = addDays(date, 18 + Math.floor(r() * 9));
    i++;
  }
  const kmAt = (d) => {
    const t = (x) => Date.parse(`${x}T00:00:00Z`);
    for (let k = 1; k < pts.length; k++) {
      if (pts[k][0] >= d) {
        const [d0, k0] = pts[k - 1];
        const [d1, k1] = pts[k];
        return Math.round(k0 + (k1 - k0) * (t(d) - t(d0)) / Math.max(1, t(d1) - t(d0)));
      }
    }
    return pts[pts.length - 1][1];
  };
  const item = (name, interval_km, interval_months, extra = {}) => ipc('save', { kind: 'item', record: { vehicle_id: golf, name, interval_km, interval_months, ...extra } }).id;
  const oil = item('Oil and filter', 15_000, 12);
  const brakeFluid = item('Brake fluid', null, 24, { base_date: '2023-03-01' });
  const mfk = item('MFK inspection', null, 36, { base_date: '2023-12-14' });
  const tyres = item('Tyre change', null, 6);
  const belt = item('Timing belt', 120_000, 72, { base_date: '2019-06-01', base_km: 0 });
  const svc = (rec) => ipc('save', { kind: 'service', record: { vehicle_id: golf, ...rec, km: kmAt(rec.date) } }).id;
  const s1 = svc({ date: '2025-03-12', km: 64_480, title: 'Annual service', workshop: 'Garage Meier AG', amount: 48_550, items: [oil, brakeFluid] });
  svc({ date: '2025-04-08', km: 65_300, title: 'Summer tyres fitted', workshop: 'Garage Meier AG', amount: 6_000, items: [tyres] });
  const s3 = svc({ kind: 'repair', date: '2025-08-14', km: 71_260, title: 'Front brake pads and discs', workshop: 'Garage Meier AG', amount: 61_240 });
  svc({ date: '2025-10-27', km: 74_420, title: 'Winter tyres fitted', workshop: 'Garage Meier AG', amount: 6_000, items: [tyres] });
  svc({ date: '2026-03-18', km: 78_950, title: 'Annual service', workshop: 'Garage Meier AG', amount: 52_310, items: [oil] });
  svc({ date: '2026-04-14', km: 79_760, title: 'Summer tyres fitted', workshop: 'Garage Meier AG', amount: 6_000, items: [tyres] });
  svc({ kind: 'repair', date: '2026-07-02', km: 84_030, title: 'Battery replaced', workshop: 'TCS Patrouille', amount: 24_900 });
  const cost = (date, category, amount, note = '', extra = {}) => ipc('save', { kind: 'cost', record: { vehicle_id: golf, date, category, amount, note, ...extra } });
  cost('2025-01-10', 'insurance', 112_040, 'Full coverage 2025', { period_from: '2025-01-01', period_to: '2025-12-31' });
  cost('2025-01-15', 'vignette', 4_000, 'Motorway vignette 2025');
  cost('2025-02-03', 'tax', 41_200, 'Canton Zurich');
  cost('2025-05-21', 'parking', 2_400);
  cost('2025-09-06', 'cleaning', 3_500, 'Interior cleaning');
  const ins26 = cost('2026-01-09', 'insurance', 108_560, 'Full coverage 2026', { period_from: '2026-01-01', period_to: '2026-12-31' });
  const vig26 = cost('2026-01-14', 'vignette', 4_000, 'Motorway vignette 2026');
  cost('2026-02-02', 'tax', 41_200, 'Canton Zurich');
  cost('2026-06-12', 'toll', 4_850, 'Grand St Bernard tunnel', { currency: 'EUR' });
  cost('2026-08-22', 'parking', 3_600);
  const part = (rec) => ipc('save', { kind: 'part', record: { vehicle_id: golf, ...rec, ...(rec.km ? { km: kmAt(rec.date) } : {}) } });
  part({ date: '2025-03-12', name: 'Oil filter', part_number: '04E 115 561 H', brand: 'VW', amount: 2_890, km: 64_480, service_id: s1 });
  const pads = part({ date: '2025-08-14', name: 'Brake pads front', part_number: '5Q0 698 151 D', brand: 'ATE', quantity: 1, amount: 13_900, km: 71_260, service_id: s3, warranty_until: '2027-08-14' });
  part({ date: '2025-08-14', name: 'Brake discs front', part_number: '5Q0 615 301 G', brand: 'Brembo', quantity: 2, amount: 21_800, km: 71_260, service_id: s3, warranty_until: '2027-08-14' });
  part({ date: '2025-11-02', name: 'Wiper blades', part_number: '3 397 007 187', brand: 'Bosch', quantity: 2, amount: 3_990 });
  const pdf = (name, text) => { const p = join(files, name); writeFileSync(p, `%PDF-1.4\n% synthetic test document\n${text}\n%%EOF\n`); return p; };
  ipc('add_document', { vehicle_id: golf, path: pdf('service-2025-03.pdf', 'Annual service invoice CHF 485.50'), name: 'Service invoice March 2025', category: 'invoice', service_id: s1, today: '2025-03-13' });
  ipc('add_document', { vehicle_id: golf, path: pdf('brakes-2025-08.pdf', 'Brake repair invoice CHF 612.40'), name: 'Brake repair invoice', category: 'invoice', service_id: s3, today: '2025-08-15' });
  ipc('add_document', { vehicle_id: golf, path: pdf('fahrzeugausweis.pdf', 'Registration document'), name: 'Registration document', category: 'registration', today: '2025-01-02' });
  ipc('add_document', { vehicle_id: golf, path: pdf('policy-2026.pdf', 'Insurance policy 2026'), name: 'Insurance policy 2026', category: 'insurance', cost_id: ins26.id, expires: '2026-12-31', today: '2026-01-09' });
  ipc('add_document', { vehicle_id: golf, path: pdf('vignette-2026.pdf', 'Vignette receipt 2026'), name: 'Motorway vignette 2026', category: 'vignette', cost_id: vig26.id, expires: '2027-01-31', today: '2026-01-14' });
  ipc('add_document', { vehicle_id: golf, path: pdf('warranty-brakes.pdf', 'Warranty card brake parts'), name: 'Brake parts warranty', category: 'warranty', part_id: pads.id, expires: '2027-08-14', today: '2025-08-15' });
  ipc('complete_item', { item_id: mfk, date: '2026-11-28', km: kmAt('2026-11-28'), kind: 'inspection', title: 'MFK inspection passed', workshop: 'Strassenverkehrsamt Zürich', amount: 6_000 });
  ipc('postpone_item', { item_id: tyres, date: '2026-11-02', until_date: '2026-12-20', reason: 'Winter tyres fitted at the first snow' });

  const bike = ipc('save_vehicle', { vehicle: { kind: 'motorcycle', name: 'Honda Africa Twin', make: 'Honda', model: 'CRF1100L', year: 2021, id_kind: 'frame', vin: 'JH2SD1100MK0012', plate: 'ZH 23 187', fuel: 'petrol', currency: 'EUR', purchase_date: '2023-04-02', purchase_price: 1_450_000, purchase_km: 4_200 } }).vehicle.id;
  let bk = 15_300;
  for (const d of ['2026-04-12', '2026-05-03', '2026-05-24', '2026-06-14', '2026-07-05', '2026-08-02', '2026-08-30', '2026-09-20']) {
    ipc('save', { kind: 'fuel', record: { vehicle_id: bike, date: d, km: bk, quantity: Math.round((14 + r() * 4) * 1000), amount: Math.round((14 + r() * 4) * 185), full: true } });
    bk += Math.round(280 + r() * 90);
  }
  const chain = ipc('save', { kind: 'item', record: { vehicle_id: bike, name: 'Chain kit', interval_km: 20_000, base_km: 4_200 } }).id;
  const bikeOil = ipc('save', { kind: 'item', record: { vehicle_id: bike, name: 'Oil and filter', interval_km: 6_000, interval_months: 12 } }).id;
  ipc('save', { kind: 'service', record: { vehicle_id: bike, date: '2026-03-28', km: 15_100, title: 'Spring service', workshop: 'Moto Center', amount: 34_000, items: [bikeOil] } });
  void chain;
  ipc('apply_templates', { vehicle_id: bike, items: [{ template: 'chain_lube', name: 'Chain cleaning and lubrication', interval_km: 1_000 }, { template: 'valves', name: 'Valve clearance', interval_km: 24_000, base_km: 4_200 }] });
  ipc('save', { kind: 'cost', record: { vehicle_id: bike, date: '2026-03-01', category: 'insurance', amount: 39_000, period_from: '2026-03-01', period_to: '2026-10-31' } });

  const zoe = ipc('save_vehicle', { vehicle: { kind: 'car', name: 'Renault Zoe', make: 'Renault', model: 'Zoe R135', year: 2022, vin: 'VF1AG000966123456', plate: 'ZH 771 204', fuel: 'electric', currency: 'CHF', purchase_date: '2024-02-10', purchase_km: 12_000 } }).vehicle.id;
  let zk = 21_400;
  let zd = '2026-06-01';
  let j = 0;
  while (zd <= until) {
    const kwh = Math.round((22 + r() * 14) * 1000);
    ipc('save', { kind: 'fuel', record: { vehicle_id: zoe, date: zd, km: zk, quantity: kwh, amount: Math.round(kwh / 1000 * (j % 3 === 0 ? 52 : 27)), full: j % 4 !== 2, station: j % 3 === 0 ? 'Fastned' : 'Home wallbox' } });
    zk += Math.round(170 + r() * 70);
    zd = addDays(zd, 7 + Math.floor(r() * 5));
    j++;
  }
  ipc('save', { kind: 'item', record: { vehicle_id: zoe, name: 'Cabin filter', interval_km: 30_000, interval_months: 24, base_date: '2024-02-10', base_km: 12_000 } });
  return { golf, bike, zoe };
}
