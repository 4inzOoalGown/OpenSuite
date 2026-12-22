import type { CalcDef, Comparison, Catalog, FieldVal, InputDef, InputVal, Lang, Outcome } from './api';

export type Values = Record<string, InputVal>;

export interface Form {
  calc: string;
  mode: string;
  values: Values;
  name: string;
  notes: string;
  entryId: string | null;
}

export function isActive(i: InputDef, mode: string, values: Values): boolean {
  if (i.modes.length && !i.modes.includes(mode)) return false;
  if (i.when) {
    const v = values[i.when.key];
    return typeof v === 'string' && i.when.values.includes(v);
  }
  return true;
}

export function activeInputs(def: CalcDef, mode: string, values: Values): InputDef[] {
  return def.inputs.filter((i) => isActive(i, mode, values));
}

const LIST_EXAMPLE = ['100', '220', '330'];

export function emptyValues(def: CalcDef): Values {
  const v: Values = {};
  for (const i of def.inputs) {
    if (i.kind === 'choice') v[i.key] = i.options[0]?.id ?? '';
    else if (i.kind === 'list') v[i.key] = [{ value: '', unit: i.default_unit }, { value: '', unit: i.default_unit }];
    else v[i.key] = { value: '', unit: i.default_unit };
  }
  return v;
}

export function exampleValues(def: CalcDef, current?: Values): Values {
  const v: Values = {};
  for (const i of def.inputs) {
    if (i.kind === 'choice') v[i.key] = (current?.[i.key] as string) ?? i.options[0]?.id ?? '';
    else if (i.kind === 'list') v[i.key] = LIST_EXAMPLE.map((x) => ({ value: x, unit: i.default_unit }));
    else v[i.key] = { value: i.example, unit: i.default_unit };
  }
  return v;
}

export function mergeValues(def: CalcDef, stored: Values): Values {
  const base = emptyValues(def);
  for (const i of def.inputs) {
    const s = stored[i.key];
    if (s === undefined) continue;
    if (i.kind === 'choice' && typeof s === 'string' && i.options.some((o) => o.id === s)) base[i.key] = s;
    else if (i.kind === 'list' && Array.isArray(s)) base[i.key] = s.map((x) => ({ value: String(x.value ?? ''), unit: x.unit || i.default_unit }));
    else if (i.kind === 'number' && s && typeof s === 'object' && !Array.isArray(s)) base[i.key] = { value: String(s.value ?? ''), unit: s.unit || i.default_unit };
  }
  return base;
}

export function isEmpty(def: CalcDef, mode: string, values: Values): boolean {
  const active = activeInputs(def, mode, values);
  if (active.length && active.every((i) => i.kind === 'choice')) return active.every((i) => (values[i.key] ?? i.options[0]?.id) === i.options[0]?.id);
  return active.every((i) => {
    const v = values[i.key];
    if (i.kind === 'choice') return true;
    if (Array.isArray(v)) return v.every((x) => !x.value.trim());
    return !(v as FieldVal | undefined)?.value?.trim();
  });
}

export function normalize(s: string): string {
  return s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
}

export function filterCatalog(cat: Catalog, query: string): Catalog['groups'] {
  const terms = normalize(query).split(/\s+/).filter(Boolean);
  if (!terms.length) return cat.groups;
  return cat.groups
    .map((g) => ({
      ...g,
      calcs: g.calcs.filter((c) => {
        const hay = normalize([c.id, c.title, c.desc, g.label, ...c.inputs.map((i) => `${i.label} ${i.sym}`), ...c.outputs.map((o) => o.label)].join(' '));
        return terms.every((t) => hay.includes(t));
      }),
    }))
    .filter((g) => g.calcs.length);
}

export function flatCalcs(groups: Catalog['groups']): CalcDef[] {
  return groups.flatMap((g) => g.calcs);
}

export interface Seg { text: string; sub: boolean }

export function segments(s: string): Seg[] {
  const out: Seg[] = [];
  let cur = '';
  const chars = [...s];
  const alnum = (c: string | undefined) => !!c && /[\p{L}\p{N}]/u.test(c);
  for (let i = 0; i < chars.length; i++) {
    const c = chars[i];
    if (c === '_' && alnum(chars[i + 1])) {
      if (cur) { out.push({ text: cur, sub: false }); cur = ''; }
      let sub = '';
      while (alnum(chars[i + 1])) sub += chars[++i];
      out.push({ text: sub, sub: true });
    } else cur += c;
  }
  if (cur) out.push({ text: cur, sub: false });
  return out;
}

export function plain(s: string): string {
  return segments(s).map((x) => x.text).join('');
}

export function locale(lang: Lang): string {
  return lang === 'de' ? 'de-CH' : 'en-GB';
}

const pad = (n: number) => String(n).padStart(2, '0');

export function formatDate(secs: number, lang: Lang): string {
  const d = new Date(secs * 1000);
  return lang === 'de' ? `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}` : `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${d.getFullYear()}`;
}

export function formatDateTime(secs: number, lang: Lang): string {
  const d = new Date(secs * 1000);
  return `${formatDate(secs, lang)} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function formatBytes(n: number, lang: Lang): string {
  const sep = lang === 'de' ? '’' : ',';
  if (n < 1024) return `${n} B`;
  const kib = (n / 1024).toFixed(1);
  const [i, f] = kib.split('.');
  return `${i.replace(/\B(?=(\d{3})+(?!\d))/g, sep)}.${f} KiB`;
}

export function snapshot(f: Form, def: CalcDef | undefined): string {
  const values: Values = {};
  if (def) for (const i of def.inputs) values[i.key] = f.values[i.key];
  return JSON.stringify([f.calc, f.mode, values, f.name.trim(), f.notes]);
}

export function safeFileName(name: string): string {
  const s = name.replace(/[<>:"/\\|?*\u0000-\u001f]/g, '-').replace(/\s+/g, ' ').trim().replace(/^\.+/, '').slice(0, 80).trim();
  return s || 'OpenCalc';
}

export function joinPath(dir: string, name: string): string {
  if (!dir) return name;
  const win = dir.includes('\\') && !dir.includes('/');
  const sep = win ? '\\' : '/';
  return dir.endsWith(sep) ? dir + name : dir + sep + name;
}

export interface FieldMsgs { field: Record<string, string>; items: Record<string, Record<number, string>>; invalid: string[]; missing: string[] }

export function fieldErrors(o: Outcome | null): FieldMsgs {
  const r: FieldMsgs = { field: {}, items: {}, invalid: [], missing: [] };
  for (const e of o?.errors ?? []) {
    if (e.code === 'required') { r.missing.push(e.message); continue; }
    r.invalid.push(e.message);
    if (e.index !== undefined && e.index !== null) (r.items[e.key] ??= {})[e.index] = e.message;
    else r.field[e.key] = e.message;
  }
  return r;
}

export type Action = 'search' | 'save' | 'saveAs' | 'export' | 'duplicate' | 'newProject' | 'prev' | 'next' | 'example' | 'help' | 'settings' | 'toggleProject';

export function shortcut(e: { key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }, typing: boolean): Action | null {
  const mod = e.ctrlKey || e.metaKey;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (e.key === 'F1') return 'help';
  if (mod && e.altKey && k === 'n') return 'newProject';
  if (mod && !e.altKey) {
    if (k === 's') return e.shiftKey ? 'saveAs' : 'save';
    if (k === 'k' || k === 'f') return 'search';
    if (k === 'e' && e.shiftKey) return 'example';
    if (k === 'e') return 'export';
    if (k === 'd') return 'duplicate';
    if (k === ',') return 'settings';
    if (k === 'b' && e.shiftKey) return 'toggleProject';
  }
  if (e.altKey && !mod) {
    if (e.key === 'ArrowUp') return 'prev';
    if (e.key === 'ArrowDown') return 'next';
  }
  if (!typing && !mod && !e.altKey && e.key === '/') return 'search';
  return null;
}

export interface CmpDraft {
  id: string | null;
  calc: string;
  mode: string;
  name: string;
  notes: string;
  variants: { name: string; values: Values }[];
  saved: string | null;
}

export function cmpSnapshot(c: CmpDraft): string {
  return JSON.stringify([c.calc, c.mode, c.name.trim(), c.notes, c.variants.map((v) => [v.name.trim(), v.values])]);
}

export function openedComparison(def: CalcDef, c: Comparison): CmpDraft {
  const d: CmpDraft = {
    id: c.id, calc: c.calc, mode: def.modes.some((m) => m.id === c.mode) ? c.mode : def.modes[0].id, name: c.name, notes: c.notes,
    variants: c.variants.map((v) => ({ name: v.name, values: mergeValues(def, v.inputs) })), saved: null,
  };
  return { ...d, saved: cmpSnapshot(d) };
}

export function variantName(used: string[], label: (n: number) => string): string {
  for (let n = 1; ; n++) if (!used.includes(label(n))) return label(n);
}

export interface VaryOption { key: string; sym: string; label: string; unit: string }

export function varyOptions(def: CalcDef, mode: string, values: Values): VaryOption[] {
  return activeInputs(def, mode, values).flatMap((i): VaryOption[] => {
    if (i.kind === 'choice') return [];
    const v = values[i.key];
    if (i.kind === 'list') return (Array.isArray(v) ? v : []).map((x, n) => ({ key: `${i.key}.${n}`, sym: `${i.sym}_${n + 1}`, label: i.label, unit: x.unit }));
    return [{ key: i.key, sym: i.sym, label: i.label, unit: (v as FieldVal | undefined)?.unit ?? i.default_unit }];
  });
}

export function ticks(min: number, max: number, count: number): number[] {
  if (!(Number.isFinite(min) && Number.isFinite(max))) return [];
  if (min === max) { const p = Math.abs(min) * 0.1 || 1; min -= p; max += p; }
  const raw = (max - min) / Math.max(1, count);
  const base = 10 ** Math.floor(Math.log10(raw));
  const step = base * ([1, 2, 5, 10].find((m) => m * base >= raw * (1 - 1e-9)) ?? 10);
  const out: number[] = [];
  for (let i = Math.floor(min / step + 1e-9), n = 0; n < 60; i++, n++) {
    out.push(Number((i * step).toPrecision(12)));
    if (i * step >= max - step * 1e-9) break;
  }
  return out;
}

export function tickText(v: number, step: number, lang: Lang): string {
  const a = Math.abs(v);
  if (a >= 1e7 || (step > 0 && step < 1e-5)) return v === 0 ? '0' : v.toExponential(2).replace(/\.?0+e/, 'e').replace('e+', 'e');
  const dec = Math.min(6, Math.max(0, -Math.floor(Math.log10(step || 1) + 1e-9)));
  const [i, f] = a.toFixed(dec).split('.');
  const s = i.length > 3 ? i.replace(/\B(?=(\d{3})+(?!\d))/g, lang === 'de' ? '’' : ',') : i;
  return `${v < 0 ? '−' : ''}${s}${f ? `.${f}` : ''}`;
}

export function runs<T>(rows: T[], ok: (r: T) => boolean): { ok: boolean; from: number; to: number }[] {
  const out: { ok: boolean; from: number; to: number }[] = [];
  rows.forEach((r, i) => {
    const last = out[out.length - 1];
    if (last && last.ok === ok(r)) last.to = i;
    else out.push({ ok: ok(r), from: i, to: i });
  });
  return out;
}

export function nextFileName(path: string): string {
  const m = /^(.*?)(?: \((\d{1,6})\))?(\.[^.\\/]*)$/.exec(path);
  return m ? `${m[1]} (${m[2] ? Number(m[2]) + 1 : 2})${m[3]}` : `${path} (2)`;
}
