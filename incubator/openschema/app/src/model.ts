import type { Block, Cable, Device, End, Graphic, Page, PageType, Project, Revision, Selection, Sym, SymbolDef, Tag, Wire } from './api';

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

export function endPos(page: Pick<Page, 'symbols'>, e: End, defs: Map<string, SymbolDef>): Pt | null {
  if (isFree(e)) return [e.x, e.y];
  const s = page.symbols.find((q) => q.id === e.sym);
  const d = s && defs.get(s.symbol);
  return s && d ? pinPos(s, d, e.pin) : null;
}

export function route(a: Pt, b: Pt, bendH = false): Pt[] {
  if (Math.abs(a[0] - b[0]) < 1e-6 || Math.abs(a[1] - b[1]) < 1e-6) return [a, b];
  return bendH ? [a, [b[0], a[1]], b] : [a, [a[0], b[1]], b];
}

export function wirePoints(page: Pick<Page, 'symbols'>, w: Wire, defs: Map<string, SymbolDef>): Pt[] | null {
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

export type One = { k: 'sym' | 'wire' | 'gfx'; id: string };
export type Sel = One | ({ k: 'multi' } & Selection) | null;
export type Box = [number, number, number, number];

export function selection(s: Sel): Selection {
  if (s?.k === 'multi') return { symbols: s.symbols, wires: s.wires, graphics: s.graphics };
  const ids = (k: One['k']) => (s?.k === k ? [s.id] : []);
  return { symbols: ids('sym'), wires: ids('wire'), graphics: ids('gfx') };
}

export function toSel(s: Selection): Sel {
  const n = s.symbols.length + s.wires.length + s.graphics.length;
  if (!n) return null;
  if (n > 1) return { k: 'multi', symbols: s.symbols, wires: s.wires, graphics: s.graphics };
  if (s.symbols.length) return { k: 'sym', id: s.symbols[0] };
  return s.wires.length ? { k: 'wire', id: s.wires[0] } : { k: 'gfx', id: s.graphics[0] };
}

export function hasSel(s: Sel, o: One) {
  if (s?.k !== 'multi') return s?.k === o.k && s.id === o.id;
  return (o.k === 'sym' ? s.symbols : o.k === 'wire' ? s.wires : s.graphics).includes(o.id);
}

export function toggleSel(s: Sel, o: One): Sel {
  const a = selection(s);
  const flip = (l: string[]) => (l.includes(o.id) ? l.filter((x) => x !== o.id) : [...l, o.id]);
  return toSel({
    symbols: o.k === 'sym' ? flip(a.symbols) : a.symbols,
    wires: o.k === 'wire' ? flip(a.wires) : a.wires,
    graphics: o.k === 'gfx' ? flip(a.graphics) : a.graphics,
  });
}

export function joinSel(a: Sel, b: Selection): Sel {
  const s = selection(a);
  const u = (x: string[], y: string[]) => [...new Set([...x, ...y])];
  return toSel({ symbols: u(s.symbols, b.symbols), wires: u(s.wires, b.wires), graphics: u(s.graphics, b.graphics) });
}

export function existing(page: Page, s: Selection): Selection {
  const f = (ids: string[], l: { id: string }[]) => { const has = new Set(l.map((x) => x.id)); return ids.filter((id) => has.has(id)); };
  return { symbols: f(s.symbols, page.symbols), wires: f(s.wires, page.wires), graphics: f(s.graphics, page.graphics ?? []) };
}

export const TEXT_STEP = 1.7;
export const textSize = (v: number) => (Number.isFinite(v) ? Math.max(1, Math.min(50, v)) : 3.5);

export function graphicBox(g: Graphic): Box {
  if (g.t === 'line') return [Math.min(g.x, g.x2), Math.min(g.y, g.y2), Math.max(g.x, g.x2), Math.max(g.y, g.y2)];
  if (g.t === 'frame') return [Math.min(g.x, g.x + g.w), Math.min(g.y, g.y + g.h), Math.max(g.x, g.x + g.w), Math.max(g.y, g.y + g.h)];
  const h = textSize(g.size);
  const lines = g.text.split('\n');
  const w = Math.max(2 * h, ...lines.map((l) => l.length * h * 0.75));
  const p = [rotate(-0.5, -h - 0.5, g.rot), rotate(w + 0.5, (lines.length - 1) * h * TEXT_STEP + h * 0.4, g.rot)];
  const xs = p.map((q) => g.x + q[0]);
  const ys = p.map((q) => g.y + q[1]);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

export function inBox(page: Page, box: Box, defs: Map<string, SymbolDef>): Selection {
  const [x0, y0, x1, y1] = [Math.min(box[0], box[2]), Math.min(box[1], box[3]), Math.max(box[0], box[2]), Math.max(box[1], box[3])];
  const inside = (b: Box) => b[0] >= x0 && b[1] >= y0 && b[2] <= x1 && b[3] <= y1;
  const symbols = page.symbols.filter((s) => { const d = defs.get(s.symbol); const b = d ? symbolBox(s, d) : [s.x, s.y, s.x, s.y]; return inside([b[0] + 1, b[1] + 1, b[2] - 1, b[3] - 1]); });
  const wires = page.wires.filter((w) => { const p = wirePoints(page, w, defs); return p?.every(([x, y]) => inside([x, y, x, y])); });
  const graphics = (page.graphics ?? []).filter((g) => inside(graphicBox(g)));
  const ids = (l: { id: string }[]) => l.map((x) => x.id);
  return { symbols: ids(symbols), wires: ids(wires), graphics: ids(graphics) };
}

export function allOf(page: Page): Selection {
  const ids = (l: { id: string }[]) => l.map((x) => x.id);
  return { symbols: ids(page.symbols), wires: ids(page.wires), graphics: ids(page.graphics ?? []) };
}

export function shiftGraphic(g: Graphic, dx: number, dy: number): Graphic {
  const m = { ...g, x: r3(g.x + dx), y: r3(g.y + dy) };
  return m.t === 'line' ? { ...m, x2: r3(m.x2 + dx), y2: r3(m.y2 + dy) } : m;
}

export function shiftPage(pg: Page, s: Selection, dx: number, dy: number): Page {
  if (!dx && !dy) return pg;
  const end = (e: End): End => (isFree(e) ? { x: r3(e.x + dx), y: r3(e.y + dy) } : e);
  const n = {
    ...pg,
    symbols: pg.symbols.map((q) => (s.symbols.includes(q.id) ? { ...q, x: r3(q.x + dx), y: r3(q.y + dy) } : q)),
    wires: pg.wires.map((w) => (s.wires.includes(w.id) && (isFree(w.a) || isFree(w.b)) ? { ...w, a: end(w.a), b: end(w.b) } : w)),
  };
  if (pg.graphics) n.graphics = pg.graphics.map((g) => (s.graphics.includes(g.id) ? shiftGraphic(g, dx, dy) : g));
  return n;
}

export function moveItems(p: Project, pageId: string, s: Selection, dx: number, dy: number): Project {
  return dx || dy ? mapPage(p, pageId, (pg) => shiftPage(pg, s, dx, dy)) : p;
}

export function deleteItems(p: Project, pageId: string, s: Selection, defs: Map<string, SymbolDef>): Project {
  let q = p;
  for (const id of s.wires) q = deleteWire(q, pageId, id);
  for (const id of s.symbols) q = deleteSymbol(q, pageId, id, defs);
  return s.graphics.length ? mapPage(q, pageId, (pg) => ({ ...pg, graphics: (pg.graphics ?? []).filter((g) => !s.graphics.includes(g.id)) })) : q;
}

type NewGraphic = Graphic extends infer G ? (G extends Graphic ? Omit<G, 'id'> : never) : never;
export function addGraphic(p: Project, pageId: string, g: NewGraphic): [Project, string] {
  const [q, id] = nextId(p, 'g');
  return [mapPage(q, pageId, (pg) => ({ ...pg, graphics: [...(pg.graphics ?? []), { ...g, id } as Graphic] })), id];
}

export function updateGraphic(p: Project, pageId: string, id: string, patch: Partial<Record<string, unknown>>): Project {
  return mapPage(p, pageId, (pg) => ({ ...pg, graphics: (pg.graphics ?? []).map((g) => (g.id === id ? { ...g, ...patch } as Graphic : g)) }));
}

export function restore(old: Project, cur: Project): Project {
  const p = { ...old, seq: Math.max(old.seq, cur.seq) };
  if (cur.revisions?.length) p.revisions = cur.revisions; else delete p.revisions;
  return p;
}

export function addRevision(p: Project, r: Revision): Project {
  return { ...p, fields: p.fields.map((f) => (f.key === 'revision' ? { ...f, value: r.index } : f)), revisions: [...(p.revisions ?? []), r] };
}

export function stateOf(p: Project, r: Revision): Project | null {
  if (!r.state) return null;
  const all = p.revisions ?? [];
  return { ...r.state, revisions: all.slice(0, all.findIndex((x) => x.id === r.id) + 1) };
}

export function nextIndex(p: Project): string {
  const all = p.revisions ?? [];
  const last = all.length ? all[all.length - 1].index : p.fields.find((f) => f.key === 'revision')?.value.trim() || 'A';
  if (!all.length) return last.slice(0, 10);
  const used = new Set(all.map((r) => r.index.toLowerCase()));
  let cur = last;
  do {
    const num = cur.match(/^(.*?)(\d+)$/);
    if (num) cur = `${num[1]}${String(Number(num[2]) + 1).padStart(num[2].length, '0')}`;
    else if (/^[A-Z]+$/i.test(cur)) {
      const up = cur === cur.toUpperCase();
      const c = [...cur.toUpperCase()];
      let i = c.length - 1;
      while (i >= 0 && c[i] === 'Z') c[i--] = 'A';
      if (i >= 0) c[i] = String.fromCharCode(c[i].charCodeAt(0) + 1); else c.unshift('A');
      cur = up ? c.join('') : c.join('').toLowerCase();
    } else cur = `${cur}1`;
  } while (used.has(cur.toLowerCase()));
  return cur.length <= 10 ? cur : '';
}

export const isoDate = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

export function blockLabels(b: Block, defs: Map<string, SymbolDef>, names: Map<string, string>): { x: number; y: number; s: string; mid: boolean }[] {
  return b.symbols.flatMap((s) => {
    const d = defs.get(s.symbol);
    if (!d) return [];
    const dev = b.devices.find((x) => x.id === s.device);
    const tag = dev ? names.get(`-${dev.tag.product}`) ?? `-${dev.tag.product}` : '';
    const text = d.role === 'terminal' && s.name ? `${tag}:${s.name}` : tag || s.name || '';
    const fixed = d.role === 'potential';
    const [x, y] = place(fixed ? { ...s, rot: 0 } : s, d.label?.[0] ?? 4, d.label?.[1] ?? 0);
    return text ? [{ x, y, s: text, mid: fixed && d.label?.[0] === 0 }] : [];
  });
}

export interface Hit { kind: 'page' | 'device' | 'cable' | 'wire' | 'symbol' | 'text' | 'frame'; label: string; detail: string; page: string | null; target: 'sym' | 'wire' | 'gfx' | 'page'; id: string; x?: number; y?: number }
export const MAX_HITS = 500;

export function searchProject(p: Project, query: string): Hit[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const has = (...v: (string | undefined)[]) => v.some((x) => x?.toLowerCase().includes(q));
  const out: Hit[] = [];
  const placed = new Map<string, { page: string; id: string }[]>();
  const cored = new Map<string, { page: string; id: string }>();
  for (const pg of p.pages) {
    for (const s of pg.symbols) if (s.device) placed.set(s.device, [...(placed.get(s.device) ?? []), { page: pg.id, id: s.id }]);
    for (const w of pg.wires) if (w.core && !cored.has(w.core.cable)) cored.set(w.core.cable, { page: pg.id, id: w.id });
    if (has(pg.title, pg.number)) out.push({ kind: 'page', label: `${pg.number} ${pg.title}`.trim(), detail: '', page: pg.id, target: 'page', id: pg.id });
  }
  for (const d of p.devices) if (has(tagFull(d.tag), d.description)) {
    const at = placed.get(d.id) ?? [];
    if (!at.length) out.push({ kind: 'device', label: tagFull(d.tag), detail: d.description, page: null, target: 'sym', id: '' });
    for (const a of at) out.push({ kind: 'device', label: tagFull(d.tag), detail: d.description, page: a.page, target: 'sym', id: a.id });
  }
  for (const c of p.cables) if (has(tagFull(c.tag))) { const a = cored.get(c.id); out.push({ kind: 'cable', label: tagFull(c.tag), detail: c.cores.join(', '), page: a?.page ?? null, target: 'wire', id: a?.id ?? '' }); }
  for (const pg of p.pages) {
    for (const s of pg.symbols) if (has(s.name)) out.push({ kind: 'symbol', label: s.name ?? '', detail: '', page: pg.id, target: 'sym', id: s.id });
    for (const w of pg.wires) if (has(w.number)) out.push({ kind: 'wire', label: w.number ?? '', detail: [w.cross_section && `${w.cross_section} mm²`, w.colour].filter(Boolean).join(', '), page: pg.id, target: 'wire', id: w.id });
    for (const g of pg.graphics ?? []) {
      if (g.t === 'text' && has(g.text)) out.push({ kind: 'text', label: g.text.replace(/\s*\n\s*/g, ' / '), detail: '', page: pg.id, target: 'gfx', id: g.id });
      if (g.t === 'frame' && has(g.title)) out.push({ kind: 'frame', label: g.title, detail: '', page: pg.id, target: 'gfx', id: g.id });
    }
  }
  return out.slice(0, MAX_HITS);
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
