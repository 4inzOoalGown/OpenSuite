import type { Cable, Device, End, Page, PageType, Project, Sym, SymbolDef, Tag, Wire } from './api';

export const PAGE_W = 420;
export const PAGE_H = 297;
export const GRID = 5;
export const FRAME = { x0: 10, x1: 410, y0: 10, y1: 287 };

export type Pt = [number, number];

export const snap = (v: number, g = GRID) => Math.round(v / g) * g;
const r3 = (v: number) => Math.round(v * 1000) / 1000;

export function normRot(r: number) {
  return Math.floor((((r % 360) + 360) % 360) / 90) * 90;
}

export function rotate(x: number, y: number, rot: number): Pt {
  switch (normRot(rot)) {
    case 90: return [-y, x];
    case 180: return [-x, -y];
    case 270: return [y, -x];
    default: return [x, y];
  }
}

export function place(s: Pick<Sym, 'x' | 'y' | 'rot'>, x: number, y: number): Pt {
  const [a, b] = rotate(x, y, s.rot);
  return [r3(s.x + a), r3(s.y + b)];
}

export function columnOf(x: number) {
  const w = (FRAME.x1 - FRAME.x0) / 10;
  return Math.min(10, Math.max(1, Math.floor((x - FRAME.x0) / w) + 1));
}

export function pinPos(s: Sym, def: SymbolDef, pin: string): Pt | null {
  const p = def.pins.find((q) => q.n === pin);
  return p ? place(s, p.x, p.y) : null;
}

export const isFree = (e: End): e is { x: number; y: number } => 'x' in e;

export function endPos(page: Page, e: End, defs: Map<string, SymbolDef>): Pt | null {
  if (isFree(e)) return [e.x, e.y];
  const s = page.symbols.find((q) => q.id === e.sym);
  const d = s && defs.get(s.symbol);
  return s && d ? pinPos(s, d, e.pin) : null;
}

export function route(a: Pt, b: Pt, bendH = false): Pt[] {
  if (Math.abs(a[0] - b[0]) < 1e-6 || Math.abs(a[1] - b[1]) < 1e-6) return [a, b];
  return bendH ? [a, [b[0], a[1]], b] : [a, [a[0], b[1]], b];
}

export function wirePoints(page: Page, w: Wire, defs: Map<string, SymbolDef>): Pt[] | null {
  const a = endPos(page, w.a, defs);
  const b = endPos(page, w.b, defs);
  return a && b ? route(a, b, !!w.bend_h) : null;
}

export function distToSeg(p: Pt, a: Pt, b: Pt) {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const l = dx * dx + dy * dy;
  const t = l === 0 ? 0 : Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l));
  return Math.hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy));
}

export function symbolBox(s: Sym, def: SymbolDef): [number, number, number, number] {
  const xs: number[] = [];
  const ys: number[] = [];
  const add = (x: number, y: number) => { const [a, b] = place(s, x, y); xs.push(a); ys.push(b); };
  for (const p of def.pins) add(p.x, p.y);
  for (const g of def.g) {
    if (g.t === 'c' || g.t === 'a') { add(g.p[0] - g.p[2], g.p[1] - g.p[2]); add(g.p[0] + g.p[2], g.p[1] + g.p[2]); }
    else if (g.t === 'r') { add(g.p[0], g.p[1]); add(g.p[0] + g.p[2], g.p[1] + g.p[3]); }
    else if (g.t !== 't') for (let i = 0; i + 1 < g.p.length; i += 2) add(g.p[i], g.p[i + 1]);
  }
  if (!xs.length) add(0, 0);
  return [Math.min(...xs) - 1, Math.min(...ys) - 1, Math.max(...xs) + 1, Math.max(...ys) + 1];
}

export function tagFull(t: Tag) {
  return `${t.function ? `=${t.function}` : ''}${t.location ? `+${t.location}` : ''}${t.product ? `-${t.product}` : ''}`;
}

export function parseTag(s: string): Tag {
  const t: Tag = { function: '', location: '', product: '' };
  let cur = '-';
  let buf = '';
  const put = () => {
    const v = buf.trim();
    buf = '';
    if (!v) return;
    if (cur === '=') t.function = v; else if (cur === '+') t.location = v; else t.product = v;
  };
  for (const ch of s) {
    if (ch === '=' || ch === '+' || ch === '-') { put(); cur = ch; } else buf += ch;
  }
  put();
  return t;
}

export function nextId(p: Project, prefix: string): [Project, string] {
  const seq = p.seq + 1;
  return [{ ...p, seq }, `${prefix}${seq}`];
}

function mapPage(p: Project, pageId: string, f: (pg: Page) => Page): Project {
  return { ...p, pages: p.pages.map((pg) => (pg.id === pageId ? f(pg) : pg)) };
}

export function addSymbol(p: Project, pageId: string, def: SymbolDef, x: number, y: number, rot = 0): [Project, string] {
  const [q, id] = nextId(p, 's');
  const s: Sym = { id, symbol: def.id, x, y, rot };
  if (def.default_name) s.name = def.default_name;
  return [mapPage(q, pageId, (pg) => ({ ...pg, symbols: [...pg.symbols, s] })), id];
}

export function updateSymbol(p: Project, pageId: string, id: string, patch: Partial<Sym>): Project {
  return mapPage(p, pageId, (pg) => ({ ...pg, symbols: pg.symbols.map((s) => (s.id === id ? { ...s, ...patch } : s)) }));
}

export function moveSymbol(p: Project, pageId: string, id: string, x: number, y: number) {
  return updateSymbol(p, pageId, id, { x, y });
}

export function rotateSymbol(p: Project, pageId: string, id: string, by = 90) {
  const s = p.pages.find((pg) => pg.id === pageId)?.symbols.find((q) => q.id === id);
  return s ? updateSymbol(p, pageId, id, { rot: normRot(s.rot + by) }) : p;
}

export function deleteSymbol(p: Project, pageId: string, id: string, defs: Map<string, SymbolDef>): Project {
  return mapPage(p, pageId, (pg) => {
    const free = (e: End): End => {
      if (isFree(e) || e.sym !== id) return e;
      const pt = endPos(pg, e, defs);
      return pt ? { x: pt[0], y: pt[1] } : e;
    };
    return { ...pg, symbols: pg.symbols.filter((s) => s.id !== id), wires: pg.wires.map((w) => ({ ...w, a: free(w.a), b: free(w.b) })) };
  });
}

export function sameEnd(a: End, b: End) {
  if (isFree(a) || isFree(b)) return isFree(a) && isFree(b) && a.x === b.x && a.y === b.y;
  return a.sym === b.sym && a.pin === b.pin;
}

export function addWire(p: Project, pageId: string, a: End, b: End): [Project, string | null] {
  if (sameEnd(a, b)) return [p, null];
  const page = p.pages.find((pg) => pg.id === pageId);
  if (page?.wires.some((w) => (sameEnd(w.a, a) && sameEnd(w.b, b)) || (sameEnd(w.a, b) && sameEnd(w.b, a)))) return [p, null];
  const [q, id] = nextId(p, 'w');
  const w: Wire = { id, a, b };
  return [mapPage(q, pageId, (pg) => ({ ...pg, wires: [...pg.wires, w] })), id];
}

export function updateWire(p: Project, pageId: string, id: string, patch: Partial<Wire>): Project {
  return mapPage(p, pageId, (pg) => ({
    ...pg,
    wires: pg.wires.map((w) => {
      if (w.id !== id) return w;
      const n = { ...w, ...patch };
      for (const k of Object.keys(patch) as (keyof Wire)[]) if (patch[k] === undefined || patch[k] === '') delete n[k];
      return n;
    }),
  }));
}

export function deleteWire(p: Project, pageId: string, id: string): Project {
  return mapPage(p, pageId, (pg) => ({ ...pg, wires: pg.wires.filter((w) => w.id !== id) }));
}

export function addPage(p: Project, kind: PageType, after?: string): [Project, string] {
  const [q, id] = nextId(p, 'p');
  const nums = p.pages.map((pg) => Number(pg.number)).filter((n) => Number.isFinite(n));
  const last = p.pages[p.pages.length - 1];
  const page: Page = {
    id, number: String((nums.length ? Math.max(...nums) : 0) + 1), type: kind, title: '',
    function: last?.function ?? '', location: last?.location ?? '', strip: '', fields: {}, symbols: [], wires: [],
  };
  const i = after ? p.pages.findIndex((pg) => pg.id === after) : -1;
  const pages = [...q.pages];
  pages.splice(i >= 0 ? i + 1 : pages.length, 0, page);
  return [{ ...q, pages }, id];
}

export function updatePage(p: Project, pageId: string, patch: Partial<Page>) {
  return mapPage(p, pageId, (pg) => ({ ...pg, ...patch }));
}

export function deletePage(p: Project, pageId: string) {
  return { ...p, pages: p.pages.filter((pg) => pg.id !== pageId) };
}

export function movePage(p: Project, pageId: string, by: number) {
  const i = p.pages.findIndex((pg) => pg.id === pageId);
  const j = i + by;
  if (i < 0 || j < 0 || j >= p.pages.length) return p;
  const pages = [...p.pages];
  [pages[i], pages[j]] = [pages[j], pages[i]];
  return { ...p, pages };
}

export function addDevice(p: Project, tag: Tag, component: string): [Project, string] {
  const [q, id] = nextId(p, 'd');
  const d: Device = { id, tag, component, description: '' };
  return [{ ...q, devices: [...q.devices, d] }, id];
}

export function updateDevice(p: Project, id: string, patch: Partial<Device>) {
  return { ...p, devices: p.devices.map((d) => (d.id === id ? { ...d, ...patch } : d)) };
}

export function deleteDevice(p: Project, id: string) {
  return {
    ...p,
    devices: p.devices.filter((d) => d.id !== id),
    pages: p.pages.map((pg) => ({ ...pg, strip: pg.strip === id ? '' : pg.strip, symbols: pg.symbols.map((s) => (s.device === id ? { ...s, device: undefined } : s)) })),
  };
}

export function addCable(p: Project, tag: Tag, component: string, cores: string[]): [Project, string] {
  const [q, id] = nextId(p, 'c');
  const c: Cable = { id, tag, component, cores, length_m: null };
  return [{ ...q, cables: [...q.cables, c] }, id];
}

export function updateCable(p: Project, id: string, patch: Partial<Cable>) {
  return { ...p, cables: p.cables.map((c) => (c.id === id ? { ...c, ...patch } : c)) };
}

export function deleteCable(p: Project, id: string) {
  return {
    ...p,
    cables: p.cables.filter((c) => c.id !== id),
    pages: p.pages.map((pg) => ({ ...pg, wires: pg.wires.map((w) => { if (w.core?.cable !== id) return w; const n = { ...w }; delete n.core; return n; }) })),
  };
}

export function nextProduct(p: Project, letter: string) {
  const used = new Set(p.devices.map((d) => d.tag.product));
  for (let i = 1; ; i++) if (!used.has(`${letter}${i}`)) return `${letter}${i}`;
}

export const LETTER: Record<string, string> = {
  coil: 'K', contact_no: 'K', contact_nc: 'K', contact_power_3: 'K', breaker_3: 'Q', breaker_1: 'F', fuse: 'F', motor_3: 'M',
  lamp: 'H', socket: 'X', pushbutton_no: 'S', pushbutton_nc: 'S', psu: 'T', terminal: 'X', ov_breaker: 'Q', ov_contactor: 'K', ov_motor: 'M', box: 'A',
};

export class History {
  private past: Project[] = [];
  private future: Project[] = [];
  constructor(private limit = 200) {}
  push(prev: Project) {
    this.past.push(prev);
    if (this.past.length > this.limit) this.past.shift();
    this.future = [];
  }
  undo(cur: Project): Project | null {
    const p = this.past.pop();
    if (!p) return null;
    this.future.push(cur);
    return p;
  }
  redo(cur: Project): Project | null {
    const p = this.future.pop();
    if (!p) return null;
    this.past.push(cur);
    return p;
  }
  clear() { this.past = []; this.future = []; }
  get canUndo() { return this.past.length > 0; }
  get canRedo() { return this.future.length > 0; }
}

export type Locale = 'de-CH' | 'en-GB';
export function fmtNumber(n: number, locale: Locale, digits = 0) {
  const s = new Intl.NumberFormat('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}
export function fmtBytes(b: number, locale: Locale) {
  if (b < 1024) return `${fmtNumber(b, locale)} B`;
  if (b < 1024 * 1024) return `${fmtNumber(b / 1024, locale, 1)} KiB`;
  return `${fmtNumber(b / 1024 / 1024, locale, 1)} MiB`;
}
export function fmtDate(d: Date, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(d);
}

export function arcPath(cx: number, cy: number, r: number, a0: number, a1: number) {
  const rad = (a: number) => (a * Math.PI) / 180;
  const x0 = cx + r * Math.cos(rad(a0));
  const y0 = cy + r * Math.sin(rad(a0));
  const x1 = cx + r * Math.cos(rad(a1));
  const y1 = cy + r * Math.sin(rad(a1));
  return `M${r3(x0)} ${r3(y0)}A${r} ${r} 0 ${a1 - a0 > 180 ? 1 : 0} 1 ${r3(x1)} ${r3(y1)}`;
}

export function baseName(path: string) {
  return path.split(/[\\/]/).pop() ?? path;
}
