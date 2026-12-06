// Daten und Tabellen: JSON, CSV, TSV, Excel, Calc, YAML, XML, TOML → alles untereinander.
import { type Opts, type Out, UserError, base, blob, extOf } from './types';

type Row = Record<string, unknown>;
interface Table { name: string; rows: Row[] }

// ---------- CSV ----------
export function detectSep(text: string): string {
  const head = text.split(/\r?\n/).slice(0, 5).join('\n');
  const count = (c: string) => head.split(c).length - 1;
  return [';', '\t', ',', '|'].reduce((best, c) => (count(c) > count(best) ? c : best), ',');
}

export function parseCsv(text: string, sep = detectSep(text)): string[][] {
  const rows: string[][] = [];
  let row: string[] = [], cell = '', q = false;
  text = text.replace(/^﻿/, '');
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (q) {
      if (ch === '"') { if (text[i + 1] === '"') { cell += '"'; i++; } else q = false; }
      else cell += ch;
    } else if (ch === '"' && cell === '') q = true;
    else if (ch === sep) { row.push(cell); cell = ''; }
    else if (ch === '\n' || ch === '\r') {
      if (ch === '\r' && text[i + 1] === '\n') i++;
      row.push(cell); rows.push(row); row = []; cell = '';
    } else cell += ch;
  }
  if (cell !== '' || row.length) { row.push(cell); rows.push(row); }
  return rows.filter((r) => r.some((c) => c !== ''));
}

const num = (s: string, decComma: boolean): unknown => {
  const t = s.trim();
  if (/^-?\d+(\.\d+)?$/.test(t) && !/^0\d/.test(t)) return Number(t);
  if (decComma && /^-?\d+,\d+$/.test(t)) return Number(t.replace(',', '.'));
  if (t === 'true' || t === 'false') return t === 'true';
  return s;
};

function rowsFromGrid(grid: string[][], decComma: boolean): Row[] {
  if (!grid.length) return [];
  const head = grid[0].map((h, i) => h.trim() || `Spalte${i + 1}`);
  const seen = new Map<string, number>();
  const keys = head.map((h) => { const n = seen.get(h) || 0; seen.set(h, n + 1); return n ? `${h}_${n + 1}` : h; });
  return grid.slice(1).map((r) => Object.fromEntries(keys.map((k, i) => [k, num(r[i] ?? '', decComma)])));
}

const csvCell = (v: unknown, sep: string) => {
  const s = v == null ? '' : typeof v === 'number' && sep === ';' ? String(v).replace('.', ',') : String(v);
  return /["\n\r]/.test(s) || s.includes(sep) ? `"${s.replace(/"/g, '""')}"` : s;
};
function toCsv(t: Table, sep: string): string {
  const keys = columns(t.rows);
  return '﻿' + [keys, ...t.rows.map((r) => keys.map((k) => r[k]))].map((r) => r.map((c) => csvCell(c, sep)).join(sep)).join('\r\n') + '\r\n';
}

// ---------- Struktur ↔ Tabelle ----------
function columns(rows: Row[]): string[] {
  const s = new Set<string>();
  rows.forEach((r) => Object.keys(r).forEach((k) => s.add(k)));
  return [...s];
}
const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v) && !(v instanceof Date);

function flatten(v: unknown, prefix = '', out: Row = {}): Row {
  if (isObj(v)) {
    const ks = Object.keys(v);
    if (!ks.length && prefix) out[prefix] = '';
    ks.forEach((k) => flatten(v[k], prefix ? `${prefix}.${k}` : k, out));
  } else if (Array.isArray(v)) {
    out[prefix || 'wert'] = v.every((x) => !isObj(x) && !Array.isArray(x)) ? v.join(', ') : JSON.stringify(v);
  } else out[prefix || 'wert'] = v instanceof Date ? v.toISOString() : v;
  return out;
}

/** Beliebige Struktur → eine oder mehrere Tabellen */
function toTables(v: unknown, name = 'Daten'): Table[] {
  // einzelne Hülle auspacken: {root:{item:[…]}}
  while (isObj(v) && Object.keys(v).length === 1 && (isObj(Object.values(v)[0]) || Array.isArray(Object.values(v)[0]))) {
    name = Object.keys(v)[0]; v = Object.values(v)[0];
  }
  if (Array.isArray(v)) {
    if (v.every(Array.isArray)) return [{ name, rows: rowsFromGrid((v as unknown[][]).map((r) => r.map((c) => String(c ?? ''))), false) }];
    return [{ name, rows: v.map((x) => (isObj(x) ? flatten(x) : { wert: x })) }];
  }
  if (isObj(v)) {
    const vals = Object.entries(v);
    if (vals.length > 1 && vals.every(([, x]) => Array.isArray(x))) return vals.flatMap(([k, x]) => toTables(x, k));
    // Listen von Objekten werden zu Zeilen, die übrigen Werte kommen als Spalten dazu
    const lists = vals.filter(([, x]) => Array.isArray(x) && x.length > 0 && x.every(isObj));
    if (lists.length) {
      const rest = flatten(Object.fromEntries(vals.filter(([, x]) => !lists.some(([, l]) => l === x))));
      return lists.map(([k, x]) => ({ name: k, rows: (x as Record<string, unknown>[]).map((r) => ({ ...rest, ...flatten(r) })) }));
    }
    return [{ name, rows: [flatten(v)] }];
  }
  return [{ name, rows: [{ wert: v }] }];
}

/** Tabellen wieder als Struktur (für JSON/YAML/XML/TOML) */
function fromTables(ts: Table[]): unknown {
  const unflat = (r: Row) => {
    const o: Record<string, any> = {};
    for (const [k, val] of Object.entries(r)) {
      const parts = k.split('.');
      let cur = o;
      parts.slice(0, -1).forEach((p) => { if (!isObj(cur[p])) cur[p] = {}; cur = cur[p]; });
      cur[parts[parts.length - 1]] = val;
    }
    return o;
  };
  if (ts.length === 1) return ts[0].rows.map(unflat);
  return Object.fromEntries(ts.map((t) => [t.name, t.rows.map(unflat)]));
}

// ---------- Lesen ----------
type Parsed = { kind: 'tree'; value: unknown } | { kind: 'tables'; tables: Table[] };

async function read(file: File): Promise<Parsed> {
  const ext = extOf(file.name);
  try {
    switch (ext) {
      case 'json': return { kind: 'tree', value: JSON.parse((await file.text()).replace(/^﻿/, '')) };
      case 'yaml': case 'yml': { const Y = await import('yaml'); return { kind: 'tree', value: Y.parse(await file.text()) }; }
      case 'toml': { const T = await import('smol-toml'); return { kind: 'tree', value: T.parse(await file.text()) }; }
      case 'xml': {
        const { XMLParser } = await import('fast-xml-parser');
        const p = new XMLParser({ ignoreAttributes: false, attributeNamePrefix: '@', parseTagValue: true, trimValues: true });
        const v = p.parse(await file.text());
        delete v['?xml'];
        return { kind: 'tree', value: v };
      }
      case 'csv': case 'tsv': {
        const text = await file.text();
        const sep = ext === 'tsv' ? '\t' : detectSep(text);
        return { kind: 'tables', tables: [{ name: base(file.name), rows: rowsFromGrid(parseCsv(text, sep), sep === ';') }] };
      }
      case 'xlsx': case 'xls': case 'ods': {
        const X = await import('xlsx');
        const wb = X.read(await file.arrayBuffer(), { cellDates: true, dense: true });
        const tables = wb.SheetNames.map((n) => ({ name: n, rows: X.utils.sheet_to_json<Row>(wb.Sheets[n], { defval: '', raw: true }) }))
          .filter((t) => t.rows.length || wb.SheetNames.length === 1);
        return { kind: 'tables', tables };
      }
    }
  } catch (e: any) {
    throw new UserError(`${ext.toUpperCase()} konnte nicht gelesen werden: ${String(e?.message || e).slice(0, 160)}`);
  }
  throw new UserError(`${ext.toUpperCase()} wird nicht unterstützt.`);
}

const esc = (s: unknown) => String(s ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;');
const mdc = (s: unknown) => String(s ?? '').replace(/\|/g, '\\|').replace(/\n/g, '<br>');

// ---------- Schreiben ----------
export async function convertData(file: File, to: string, o: Opts): Promise<Out[]> {
  const p = await read(file);
  const tables = () => (p.kind === 'tables' ? p.tables : toTables(p.value, base(file.name)));
  const tree = () => (p.kind === 'tree' ? p.value : fromTables(p.tables));
  const b = base(file.name);
  const txt = (s: string, ext: string, mime: string) => [{ name: `${b}.${ext}`, blob: blob(s, `${mime};charset=utf-8`) }];
  switch (to) {
    case 'json': return txt(JSON.stringify(tree(), null, 2) + '\n', 'json', 'application/json');
    case 'yaml': { const Y = await import('yaml'); return txt(Y.stringify(tree()), 'yaml', 'application/yaml'); }
    case 'toml': {
      const T = await import('smol-toml');
      let v = tree();
      if (!isObj(v)) v = { eintrag: v };
      const clean = (x: any): any => (x === null || x === undefined ? '' : Array.isArray(x) ? x.map(clean) : isObj(x) ? Object.fromEntries(Object.entries(x).map(([k, y]) => [k, clean(y)])) : x);
      return txt(T.stringify(clean(v)), 'toml', 'application/toml');
    }
    case 'xml': {
      const { XMLBuilder } = await import('fast-xml-parser');
      let v = tree();
      const safe = (x: any): any => Array.isArray(x) ? x.map(safe) : isObj(x)
        ? Object.fromEntries(Object.entries(x).map(([k, y]) => [k.startsWith('@') ? k : k.replace(/[^\w.-]/g, '_').replace(/^(\d)/, '_$1') || '_', safe(y)])) : x;
      v = safe(v);
      if (Array.isArray(v)) v = { daten: { eintrag: v } };
      else if (!isObj(v) || Object.keys(v).length !== 1) v = { daten: v };
      const x = new XMLBuilder({ ignoreAttributes: false, attributeNamePrefix: '@', format: true, indentBy: '  ', suppressEmptyNode: true }).build(v);
      return txt(`<?xml version="1.0" encoding="UTF-8"?>\n${x}`, 'xml', 'application/xml');
    }
    case 'csv': case 'tsv': {
      const sep = to === 'tsv' ? '\t' : o.csvSep;
      const ts = tables();
      return ts.map((t) => ({ name: ts.length > 1 ? `${b}-${t.name}.${to}` : `${b}.${to}`, blob: blob(toCsv(t, sep), `text/${to === 'csv' ? 'csv' : 'tab-separated-values'};charset=utf-8`) }));
    }
    case 'xlsx': case 'ods': {
      const X = await import('xlsx');
      const wb = X.utils.book_new();
      const used = new Set<string>();
      tables().forEach((t, i) => {
        let n = (t.name || `Tabelle${i + 1}`).replace(/[\\/?*[\]:]/g, '_').slice(0, 31) || `Tabelle${i + 1}`;
        while (used.has(n)) n = `${n.slice(0, 28)}_${i}`;
        used.add(n);
        const ws = X.utils.json_to_sheet(t.rows, { header: columns(t.rows) });
        ws['!cols'] = columns(t.rows).map((k) => ({ wch: Math.min(50, Math.max(k.length, ...t.rows.slice(0, 200).map((r) => String(r[k] ?? '').length)) + 2) }));
        X.utils.book_append_sheet(wb, ws, n);
      });
      const out = X.write(wb, { type: 'array', bookType: to });
      return [{ name: `${b}.${to}`, blob: blob(out, to === 'xlsx' ? 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet' : 'application/vnd.oasis.opendocument.spreadsheet') }];
    }
    case 'html': {
      const body = tables().map((t) => {
        const ks = columns(t.rows);
        return `<h2>${esc(t.name)}</h2>\n<table>\n<thead><tr>${ks.map((k) => `<th>${esc(k)}</th>`).join('')}</tr></thead>\n<tbody>\n${t.rows.map((r) => `<tr>${ks.map((k) => `<td>${esc(r[k])}</td>`).join('')}</tr>`).join('\n')}\n</tbody></table>`;
      }).join('\n');
      return txt(`<!doctype html>\n<html lang="de"><head><meta charset="utf-8"><title>${esc(b)}</title><style>body{font:14px "Segoe UI",sans-serif;margin:2em}table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:4px 8px;text-align:left}th{background:#f3f3f0}</style></head><body>\n${body}\n</body></html>\n`, 'html', 'text/html');
    }
    case 'md': {
      const md = tables().map((t) => {
        const ks = columns(t.rows);
        return `## ${t.name}\n\n| ${ks.map(mdc).join(' | ')} |\n| ${ks.map(() => '---').join(' | ')} |\n${t.rows.map((r) => `| ${ks.map((k) => mdc(r[k])).join(' | ')} |`).join('\n')}\n`;
      }).join('\n');
      return txt(md, 'md', 'text/markdown');
    }
  }
  throw new UserError(`Nach ${to.toUpperCase()} wird nicht unterstützt.`);
}
