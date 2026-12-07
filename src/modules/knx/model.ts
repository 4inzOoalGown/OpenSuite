// KNX-Studio: Gruppenadressen, Datenpunkttypen (DPT), ETS-Projekt lesen, Visualisierung, Simulation.

export interface GA { addr: string; name: string; dpt: string; desc: string; main: string; middle: string }
export interface Device { pa: string; name: string; desc: string; room: string }
export type WKind = 'switch' | 'dimmer' | 'blind' | 'temp' | 'scene' | 'value';
export interface Widget {
  id: string; kind: WKind; name: string;
  ga: Partial<Record<'sw' | 'swS' | 'dim' | 'dimS' | 'move' | 'stop' | 'pos' | 'posS' | 'val' | 'scene', string>>;
  scene?: number;
}
export interface Room { id: string; name: string; widgets: Widget[] }
export interface KnxProject { name: string; gas: GA[]; devices: Device[]; rooms: Room[]; source: string }
export interface Telegram { time: number; src: string; dst: string; type: 'Schreiben' | 'Lesen' | 'Antwort'; data: number[]; small: boolean; own?: boolean; sim?: boolean }

let n = 0;
export const uid = () => 'w' + Date.now().toString(36) + (n++).toString(36);

// ---------- Adressen ----------
export const gaToInt = (s: string) => { const m = s.match(/^(\d+)\/(\d+)\/(\d+)$/); return m ? ((+m[1] & 31) << 11) | ((+m[2] & 7) << 8) | (+m[3] & 255) : -1; };
export const intToGa = (a: number) => `${(a >> 11) & 31}/${(a >> 8) & 7}/${a & 255}`;
export const validGa = (s: string) => { const m = s.match(/^(\d+)\/(\d+)\/(\d+)$/); return !!m && +m[1] <= 31 && +m[2] <= 7 && +m[3] <= 255; };
export const sortGa = (a: string, b: string) => gaToInt(a) - gaToInt(b);

// ---------- Datenpunkttypen ----------
/** "DPST-9-1" / "DPT-9" / "9.001" → "9.001" bzw. "9" */
export function normDpt(s: string): string {
  if (!s) return '';
  const first = s.split(/\s+/)[0];
  let m = first.match(/^DPST-(\d+)-(\d+)$/i); if (m) return `${m[1]}.${m[2].padStart(3, '0')}`;
  m = first.match(/^DPT-(\d+)$/i); if (m) return m[1];
  m = first.match(/^(\d+)(?:\.(\d+))?$/); if (m) return m[2] ? `${m[1]}.${m[2].padStart(3, '0')}` : m[1];
  return first;
}
export const DPTS: [string, string][] = [
  ['1.001', 'Schalten (Ein/Aus)'], ['1.008', 'Auf/Ab'], ['1.007', 'Schritt (Stop/Lamelle)'], ['1.009', 'Offen/Zu'], ['1.010', 'Start/Stop'],
  ['3.007', 'Dimmen relativ'], ['5.001', 'Prozent (0–100 %)'], ['5.010', 'Zähler 0–255'], ['9.001', 'Temperatur °C'], ['9.004', 'Helligkeit Lux'],
  ['9.007', 'Luftfeuchte %'], ['9.005', 'Wind m/s'], ['12.001', 'Zähler 32 Bit'], ['13.010', 'Energie Wh'], ['14.056', 'Leistung W'],
  ['16.000', 'Text (14 Zeichen)'], ['17.001', 'Szene'], ['20.102', 'HVAC-Betriebsart'], ['232.600', 'RGB'],
];
const UNIT: Record<string, string> = { '5.001': '%', '9.001': '°C', '9.004': 'lx', '9.007': '%', '9.005': 'm/s', '13.010': 'Wh', '14.056': 'W', '9.006': 'Pa', '9.020': 'mV', '9.021': 'mA', '9.024': 'kW', '14.019': 'A', '14.027': 'V', '14.033': 'Hz' };
const HVAC = ['Auto', 'Komfort', 'Standby', 'Nacht', 'Frost'];
const main = (d: string) => d.split('.')[0];

/** KNX-Gleitkomma (2 Byte) */
export function f16enc(v: number): number[] {
  let m = Math.round(v * 100), e = 0;
  while (m < -2048 || m > 2047) { m = Math.round(m / 2); e++; }
  const raw = (m < 0 ? 0x8000 : 0) | (e << 11) | (m & 0x7ff);
  return [raw >> 8, raw & 0xff];
}
export function f16dec(b: number[]): number {
  const raw = (b[0] << 8) | b[1];
  let m = raw & 0x7ff; if (raw & 0x8000) m -= 2048;
  return 0.01 * m * 2 ** ((raw >> 11) & 0xf);
}

/** Wert → Telegramm-Daten (Zahl = 6-Bit-Kurzform, Array = Bytes) */
export function encode(dpt: string, v: number | boolean | string): number | number[] {
  const d = normDpt(dpt), M = main(d), x = typeof v === 'string' ? Number(v.replace(',', '.')) : Number(v);
  switch (M) {
    case '1': return x ? 1 : 0;
    case '2': return x & 3;
    case '3': return x & 15;
    case '5': return [d === '5.001' ? Math.round(Math.max(0, Math.min(100, x)) * 2.55) : d === '5.003' ? Math.round((x % 360) * 255 / 360) : Math.max(0, Math.min(255, Math.round(x)))];
    case '6': return [Math.round(x) & 0xff];
    case '7': return [(x >> 8) & 0xff, x & 0xff];
    case '8': { const y = Math.round(x) & 0xffff; return [y >> 8, y & 0xff]; }
    case '9': return f16enc(x);
    case '12': case '13': { const b = new DataView(new ArrayBuffer(4)); M === '12' ? b.setUint32(0, x >>> 0) : b.setInt32(0, x | 0); return [...new Uint8Array(b.buffer)]; }
    case '14': { const b = new DataView(new ArrayBuffer(4)); b.setFloat32(0, x); return [...new Uint8Array(b.buffer)]; }
    case '16': { const s = String(v).slice(0, 14); return Array.from({ length: 14 }, (_, i) => (i < s.length ? s.charCodeAt(i) & 0xff : 0)); }
    case '17': return [Math.max(0, Math.min(63, Math.round(x) - 1))];
    case '18': return [Math.max(0, Math.min(63, Math.round(x) - 1))];
    case '20': return [Math.round(x) & 0xff];
    case '232': { const h = String(v).replace('#', ''); return [parseInt(h.slice(0, 2), 16) || 0, parseInt(h.slice(2, 4), 16) || 0, parseInt(h.slice(4, 6), 16) || 0]; }
    default: return Number.isFinite(x) && x >= 0 && x < 64 ? x : [x & 0xff];
  }
}

/** Telegramm-Daten → Zahl (für Anzeige und Zustand) */
export function decodeNum(dpt: string, data: number[]): number | null {
  const d = normDpt(dpt), M = main(d), b = data;
  if (!b.length) return null;
  switch (M) {
    case '1': case '2': case '3': return b[0];
    case '5': return d === '5.001' ? Math.round((b[0] * 100) / 255) : d === '5.003' ? Math.round((b[0] * 360) / 255) : b[0];
    case '6': return (b[0] << 24) >> 24;
    case '7': return b.length > 1 ? (b[0] << 8) | b[1] : null;
    case '8': return b.length > 1 ? (((b[0] << 8) | b[1]) << 16) >> 16 : null;
    case '9': return b.length > 1 ? f16dec(b) : null;
    case '12': case '13': case '14': { if (b.length < 4) return null; const v = new DataView(new Uint8Array(b.slice(0, 4)).buffer); return M === '12' ? v.getUint32(0) : M === '13' ? v.getInt32(0) : v.getFloat32(0); }
    case '17': case '18': return (b[0] & 63) + 1;
    case '20': return b[0];
    default: return b.length === 1 ? b[0] : null;
  }
}

/** Lesbarer Text eines Telegramms */
export function fmtValue(dpt: string, data: number[]): string {
  const d = normDpt(dpt), M = main(d);
  if (!data.length) return '';
  if (!d) return data.map((x) => x.toString(16).padStart(2, '0').toUpperCase()).join(' ') + ' (hex)';
  if (M === '16') return '«' + String.fromCharCode(...data.filter(Boolean)) + '»';
  if (M === '232') return '#' + data.slice(0, 3).map((x) => x.toString(16).padStart(2, '0')).join('');
  const v = decodeNum(d, data);
  if (v == null) return data.join(' ');
  if (M === '1') return d === '1.008' ? (v ? 'Ab' : 'Auf') : d === '1.009' ? (v ? 'Zu' : 'Offen') : d === '1.007' ? (v ? 'Schritt ab' : 'Schritt auf') : d === '1.010' ? (v ? 'Start' : 'Stop') : v ? 'Ein' : 'Aus';
  if (M === '3') return v & 7 ? `${v & 8 ? 'heller' : 'dunkler'} ${v & 7}` : 'Stopp';
  if (M === '20') return HVAC[v] ?? String(v);
  if (M === '17') return `Szene ${v}`;
  if (M === '18') return `Szene ${(data[0] & 63) + 1}${data[0] & 0x80 ? ' speichern' : ''}`;
  const unit = UNIT[d] ? ' ' + UNIT[d] : '';
  return (Number.isInteger(v) ? String(v) : v.toFixed(M === '14' ? 2 : 1)).replace('.', ',') + unit;
}
export const dptLabel = (d: string) => DPTS.find((x) => x[0] === normDpt(d))?.[1] || (d ? 'DPT ' + normDpt(d) : '');

// ---------- ETS-Projekt (.knxproj) ----------
export async function readKnxproj(file: Blob, name: string): Promise<KnxProject> {
  const { default: JSZip } = await import('jszip');
  let zip = await JSZip.loadAsync(file);
  let xmlName = Object.keys(zip.files).find((f) => /^P-[^/]+\/0\.xml$/i.test(f));
  let projectXml = Object.keys(zip.files).find((f) => /^P-[^/]+\/project\.xml$/i.test(f));
  if (!xmlName) {
    const inner = Object.keys(zip.files).find((f) => /^P-[^/]+\.zip$/i.test(f));
    if (!inner) throw new Error('Das ist keine ETS-Projektdatei (kein P-…/0.xml gefunden).');
    try { zip = await JSZip.loadAsync(await zip.file(inner)!.async('uint8array')); }
    catch { throw new Error('Das ETS-Projekt ist mit einem Passwort geschützt. In der ETS das Projekt ohne Passwort exportieren, dann nochmals laden.'); }
    xmlName = Object.keys(zip.files).find((f) => /(^|\/)0\.xml$/i.test(f));
    projectXml = Object.keys(zip.files).find((f) => /(^|\/)project\.xml$/i.test(f));
    if (!xmlName) throw new Error('Im ETS-Projekt fehlt 0.xml.');
  }
  const xml = new DOMParser().parseFromString(await zip.file(xmlName)!.async('string'), 'application/xml');
  if (xml.querySelector('parsererror')) throw new Error('Die Projektdaten (0.xml) sind beschädigt.');
  let projName = name.replace(/\.knxproj$/i, '');
  if (projectXml) { const px = new DOMParser().parseFromString(await zip.file(projectXml)!.async('string'), 'application/xml'); projName = px.querySelector('ProjectInformation')?.getAttribute('Name') || projName; }
  const byTag = (t: string) => Array.from(xml.getElementsByTagName(t));
  // Gruppenadressen
  const gaById = new Map<string, GA>();
  const gas: GA[] = byTag('GroupAddress').map((el) => {
    const a = +(el.getAttribute('Address') || 0);
    const ranges: string[] = []; let p = el.parentElement;
    while (p) { if (p.tagName === 'GroupRange') ranges.unshift(p.getAttribute('Name') || ''); p = p.parentElement; }
    const g: GA = { addr: intToGa(a), name: el.getAttribute('Name') || '', dpt: normDpt(el.getAttribute('DatapointType') || ''), desc: el.getAttribute('Description') || '', main: ranges[0] || '', middle: ranges[1] || '' };
    gaById.set(el.getAttribute('Id') || '', g);
    return g;
  }).sort((a, b) => sortGa(a.addr, b.addr));
  // Geräte (Bereich.Linie.Gerät)
  const devById = new Map<string, Device>();
  const devices: Device[] = byTag('DeviceInstance').map((el) => {
    let line = '', area = ''; let p = el.parentElement;
    while (p) { if (p.tagName === 'Line' && !line) line = p.getAttribute('Address') || ''; if (p.tagName === 'Area') area = p.getAttribute('Address') || ''; p = p.parentElement; }
    const d: Device = { pa: `${area}.${line}.${el.getAttribute('Address') ?? ''}`, name: el.getAttribute('Name') || el.getAttribute('Description') || '', desc: el.getAttribute('Description') || '', room: '' };
    devById.set(el.getAttribute('Id') || '', d);
    return d;
  });
  // Räume und (ETS6) Funktionen
  const rooms: Room[] = [];
  for (const el of [...byTag('BuildingPart'), ...byTag('Space')]) {
    const type = el.getAttribute('Type') || '';
    if (!/Room|Corridor|Stairway|DistributionBoard/i.test(type)) continue;
    const rn = el.getAttribute('Name') || 'Raum';
    for (const ref of Array.from(el.children).filter((c) => c.tagName === 'DeviceInstanceRef')) { const d = devById.get(ref.getAttribute('RefId') || ''); if (d) d.room = rn; }
    const widgets: Widget[] = [];
    for (const fn of Array.from(el.children).filter((c) => c.tagName === 'Function')) {
      const refs = Array.from(fn.getElementsByTagName('GroupAddressRef')).map((r) => gaById.get(r.getAttribute('RefId') || '')).filter(Boolean) as GA[];
      widgets.push(...guessWidgets(refs, fn.getAttribute('Name') || ''));
    }
    rooms.push({ id: uid(), name: rn, widgets });
  }
  const pr: KnxProject = { name: projName, gas, devices, rooms: rooms.filter((r) => r.widgets.length), source: name };
  if (!pr.rooms.length) pr.rooms = autoRooms(gas);
  return pr;
}

const isStatus = (s: string) => /status|rückmeld|rm\b|\brm|zustand|feedback|istwert|ist\b/i.test(s);
const stem = (s: string) => s.toLowerCase().replace(/\b(status|rückmeldung|rückmeld\.?|rm|schalten|ein\/aus|dimmen|helligkeit(s?wert)?|wert|position|auf\/ab|stopp?|lamelle|fahren|zustand)\b/g, '').replace(/[^a-zäöü0-9]+/g, ' ').trim();

/** Aus einer Liste von Gruppenadressen Bedienelemente bilden (Schalten+Status, Dimmen, Storen, Temperatur, Szene) */
export function guessWidgets(list: GA[], title = ''): Widget[] {
  const out: Widget[] = [];
  const groups = new Map<string, GA[]>();
  for (const g of list) { const k = title || stem(g.name) || g.addr; let a = groups.get(k); if (!a) groups.set(k, (a = [])); a.push(g); }
  for (const [k, gs] of groups) {
    const by = (dpt: RegExp, status?: boolean) => gs.find((g) => dpt.test(g.dpt) && (status === undefined || isStatus(g.name) === status));
    const name = title || gs[0].name.replace(/\b(schalten|status|rückmeldung)\b/gi, '').trim() || k;
    const move = by(/^1\.008$/), stop = by(/^1\.(007|010|017)$/), pos = by(/^5\.001$/, false), posS = by(/^5\.001$/, true);
    if (move) { out.push({ id: uid(), kind: 'blind', name, ga: { move: move.addr, stop: stop?.addr, pos: pos?.addr, posS: posS?.addr } }); continue; }
    const sw = by(/^1(\.001)?$/, false), swS = by(/^1(\.001)?$/, true), dim = by(/^5\.001$/, false), dimS = by(/^5\.001$/, true);
    if (sw && (dim || dimS)) { out.push({ id: uid(), kind: 'dimmer', name, ga: { sw: sw.addr, swS: swS?.addr, dim: dim?.addr, dimS: dimS?.addr } }); continue; }
    if (sw) { out.push({ id: uid(), kind: 'switch', name, ga: { sw: sw.addr, swS: swS?.addr } }); }
    for (const g of gs) {
      if (/^9\./.test(g.dpt) || /^1[34]\./.test(g.dpt)) out.push({ id: uid(), kind: g.dpt === '9.001' ? 'temp' : 'value', name: g.name, ga: { val: g.addr } });
      if (/^17\./.test(g.dpt)) out.push({ id: uid(), kind: 'scene', name: g.name, ga: { scene: g.addr }, scene: 1 });
    }
  }
  return out;
}
/** Räume aus der Gruppenadress-Struktur (Mittelgruppe = Raum oder Funktion) */
export function autoRooms(gas: GA[]): Room[] {
  const by = new Map<string, GA[]>();
  for (const g of gas) { const k = g.middle || g.main || 'Allgemein'; let a = by.get(k); if (!a) by.set(k, (a = [])); a.push(g); }
  return [...by].map(([name, list]) => ({ id: uid(), name, widgets: guessWidgets(list) })).filter((r) => r.widgets.length);
}

// ---------- Export (Gruppenadressen wie ETS-Export «1/1», CSV mit Semikolon) ----------
export function gaCsv(pr: KnxProject): string {
  const q = (s: string) => `"${s.replace(/"/g, '""')}"`;
  const rows = ['"Group name";"Address";"Central";"Unfiltered";"Description";"DatapointType";"Security"'];
  const seenM = new Set<string>(), seenMm = new Set<string>();
  for (const g of [...pr.gas].sort((a, b) => sortGa(a.addr, b.addr))) {
    const [a, b] = g.addr.split('/');
    if (!seenM.has(a)) { seenM.add(a); rows.push([q(g.main || `Hauptgruppe ${a}`), q(`${a}/-/-`), '""', '""', '""', '""', '"Auto"'].join(';')); }
    if (!seenMm.has(a + '/' + b)) { seenMm.add(a + '/' + b); rows.push([q(g.middle || `Mittelgruppe ${a}/${b}`), q(`${a}/${b}/-`), '""', '""', '""', '""', '"Auto"'].join(';')); }
    const d = normDpt(g.dpt), dp = d ? (d.includes('.') ? `DPST-${d.split('.')[0]}-${+d.split('.')[1]}` : `DPT-${d}`) : '';
    rows.push([q(g.name), q(g.addr), '""', '""', q(g.desc), q(dp), '"Auto"'].join(';'));
  }
  return rows.join('\r\n') + '\r\n';
}
export function readGaCsv(text: string): GA[] {
  const lines = text.replace(/^﻿/, '').split(/\r?\n/).filter(Boolean);
  const sep = (lines[0].match(/;/g) || []).length >= (lines[0].match(/,/g) || []).length ? ';' : ',';
  const cells = (l: string) => { const out: string[] = []; let cur = '', inQ = false; for (let i = 0; i < l.length; i++) { const c = l[i]; if (c === '"') { if (inQ && l[i + 1] === '"') { cur += '"'; i++; } else inQ = !inQ; } else if (c === sep && !inQ) { out.push(cur); cur = ''; } else cur += c; } out.push(cur); return out; };
  const head = cells(lines[0]).map((h) => h.toLowerCase());
  const iN = head.findIndex((h) => /name/.test(h)), iA = head.findIndex((h) => /address|adresse/.test(h)), iD = head.findIndex((h) => /datapoint|dpt/.test(h)), iX = head.findIndex((h) => /description|beschreibung/.test(h));
  if (iA < 0) throw new Error('In der CSV fehlt die Spalte «Address».');
  const mains = new Map<string, string>(), mids = new Map<string, string>(), out: GA[] = [];
  for (const l of lines.slice(1)) {
    const c = cells(l), addr = (c[iA] || '').trim(), name = (c[iN] || '').trim();
    let m = addr.match(/^(\d+)\/-\/-$/); if (m) { mains.set(m[1], name); continue; }
    m = addr.match(/^(\d+)\/(\d+)\/-$/); if (m) { mids.set(m[1] + '/' + m[2], name); continue; }
    if (!validGa(addr)) continue;
    const [a, b] = addr.split('/');
    out.push({ addr, name, dpt: normDpt(c[iD] || ''), desc: iX >= 0 ? c[iX] || '' : '', main: mains.get(a) || '', middle: mids.get(a + '/' + b) || '' });
  }
  return out;
}

// ---------- Beispiel ----------
export function example(): KnxProject {
  const g = (addr: string, name: string, dpt: string, main: string, middle: string): GA => ({ addr, name, dpt, desc: '', main, middle });
  const gas: GA[] = [
    g('1/0/0', 'Wohnen Licht Decke schalten', '1.001', 'Licht', 'Wohnen'), g('1/0/1', 'Wohnen Licht Decke Status', '1.001', 'Licht', 'Wohnen'),
    g('1/0/2', 'Wohnen Licht Decke Helligkeit', '5.001', 'Licht', 'Wohnen'), g('1/0/3', 'Wohnen Licht Decke Helligkeit Status', '5.001', 'Licht', 'Wohnen'),
    g('1/1/0', 'Küche Licht schalten', '1.001', 'Licht', 'Küche'), g('1/1/1', 'Küche Licht Status', '1.001', 'Licht', 'Küche'),
    g('2/0/0', 'Wohnen Storen Auf/Ab', '1.008', 'Storen', 'Wohnen'), g('2/0/1', 'Wohnen Storen Stopp', '1.007', 'Storen', 'Wohnen'),
    g('2/0/2', 'Wohnen Storen Position', '5.001', 'Storen', 'Wohnen'), g('2/0/3', 'Wohnen Storen Position Status', '5.001', 'Storen', 'Wohnen'),
    g('3/0/0', 'Bad Temperatur Istwert', '9.001', 'Heizung', 'Bad'), g('3/0/1', 'Wohnen Temperatur Istwert', '9.001', 'Heizung', 'Wohnen'),
    g('4/0/0', 'Szenen Haus', '17.001', 'Zentral', 'Szenen'),
  ];
  const rooms: Room[] = [
    { id: uid(), name: 'Wohnen', widgets: [
      { id: uid(), kind: 'dimmer', name: 'Licht Decke', ga: { sw: '1/0/0', swS: '1/0/1', dim: '1/0/2', dimS: '1/0/3' } },
      { id: uid(), kind: 'blind', name: 'Storen', ga: { move: '2/0/0', stop: '2/0/1', pos: '2/0/2', posS: '2/0/3' } },
      { id: uid(), kind: 'temp', name: 'Raumtemperatur', ga: { val: '3/0/1' } }] },
    { id: uid(), name: 'Küche', widgets: [{ id: uid(), kind: 'switch', name: 'Licht', ga: { sw: '1/1/0', swS: '1/1/1' } }] },
    { id: uid(), name: 'Bad', widgets: [{ id: uid(), kind: 'temp', name: 'Raumtemperatur', ga: { val: '3/0/0' } }] },
    { id: uid(), name: 'Szenen', widgets: [{ id: uid(), kind: 'scene', name: 'Abend', ga: { scene: '4/0/0' }, scene: 2 }, { id: uid(), kind: 'scene', name: 'Alles aus', ga: { scene: '4/0/0' }, scene: 1 }] },
  ];
  return { name: 'Beispiel EFH', gas, devices: [{ pa: '1.1.1', name: 'Schaltaktor 8-fach', desc: '', room: 'Verteiler' }, { pa: '1.1.2', name: 'Dimmaktor 4-fach', desc: '', room: 'Verteiler' }, { pa: '1.1.3', name: 'Jalousieaktor 4-fach', desc: '', room: 'Verteiler' }], rooms, source: 'Beispiel' };
}

// ---------- Simulation: Aktoren antworten wie echte ----------
export class SimBus {
  values = new Map<string, number[]>();
  private timers = new Map<string, number>();
  constructor(private pr: () => KnxProject, private emit: (t: Telegram) => void) {}
  private say(dst: string, data: number[] | number, type: Telegram['type'] = 'Schreiben') {
    const arr = Array.isArray(data) ? data : [data];
    this.values.set(dst, arr);
    this.emit({ time: Date.now(), src: '1.1.255', dst, type, data: arr, small: !Array.isArray(data), sim: true });
  }
  write(dst: string, data: number[] | number) {
    const arr = Array.isArray(data) ? data : [data];
    this.values.set(dst, arr);
    this.emit({ time: Date.now(), src: '0.0.0', dst, type: 'Schreiben', data: arr, small: !Array.isArray(data), own: true, sim: true });
    for (const r of this.pr().rooms) for (const w of r.widgets) {
      const { ga } = w;
      if (w.kind === 'switch' && ga.sw === dst && ga.swS) setTimeout(() => this.say(ga.swS!, arr[0] ? 1 : 0), 80);
      if (w.kind === 'dimmer') {
        if (ga.sw === dst) setTimeout(() => { if (ga.swS) this.say(ga.swS, arr[0] ? 1 : 0); if (ga.dimS) this.say(ga.dimS, [arr[0] ? 255 : 0]); }, 80);
        if (ga.dim === dst) setTimeout(() => { if (ga.dimS) this.say(ga.dimS, [arr[0]]); if (ga.swS) this.say(ga.swS, arr[0] ? 1 : 0); }, 80);
      }
      if (w.kind === 'blind') {
        const key = w.id, cur = () => (this.values.get(ga.posS || ga.pos || '')?.[0] ?? 0);
        const run = (target: number) => {
          clearInterval(this.timers.get(key));
          const t = window.setInterval(() => {
            const c = cur(), next = c < target ? Math.min(target, c + 13) : Math.max(target, c - 13);
            if (ga.posS) this.say(ga.posS, [next]); else if (ga.pos) this.values.set(ga.pos, [next]);
            if (next === target) clearInterval(t);
          }, 300);
          this.timers.set(key, t);
        };
        if (ga.move === dst) run(arr[0] ? 255 : 0);
        if (ga.stop === dst) clearInterval(this.timers.get(key));
        if (ga.pos === dst) run(arr[0]);
      }
    }
  }
  read(dst: string) {
    this.emit({ time: Date.now(), src: '0.0.0', dst, type: 'Lesen', data: [], small: true, own: true, sim: true });
    const v = this.values.get(dst) ?? (/^9\./.test(this.pr().gas.find((g) => g.addr === dst)?.dpt || '') ? f16enc(21.5) : undefined);
    if (v) setTimeout(() => this.say(dst, v, 'Antwort'), 60);
  }
  /** Temperaturen leicht schwanken lassen, damit sich etwas tut */
  tick() {
    for (const g of this.pr().gas) if (g.dpt === '9.001') {
      const cur = this.values.get(g.addr); const v = cur ? f16dec(cur) : 21 + Math.random();
      this.say(g.addr, f16enc(Math.round((v + (Math.random() - 0.5) * 0.2) * 10) / 10));
    }
  }
  stop() { this.timers.forEach((t) => clearInterval(t)); }
}
