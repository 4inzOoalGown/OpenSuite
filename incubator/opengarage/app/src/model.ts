import type { CostData, Currency, Period, Reminder, Vehicle } from './api';
import { amountInput, milliInput, parseAmount, parseDate, parseIntStrict, parseMilli } from './format';

export type FormKind = 'odometer' | 'fuel' | 'service' | 'cost' | 'part' | 'item';
export type FieldType = 'date' | 'int' | 'qty' | 'money' | 'text' | 'note' | 'select' | 'bool' | 'items' | 'service';
export interface Field { key: string; type: FieldType; required?: boolean; options?: readonly string[]; optPrefix?: string; when?: (f: FormState) => boolean }
export type FormState = Record<string, string | boolean | number[]>;
export type FormErrors = Record<string, string>;

export const COST_CATEGORIES = ['insurance', 'tax', 'registration', 'vignette', 'parking', 'toll', 'cleaning', 'equipment', 'other'] as const;
export const SERVICE_KINDS = ['service', 'repair', 'inspection'] as const;
export const FUELS = ['petrol', 'diesel', 'electric', 'hybrid', 'plugin_hybrid', 'lpg', 'cng', 'other'] as const;
export const DOC_CATEGORIES = ['invoice', 'registration', 'insurance', 'inspection', 'manual', 'photo', 'other'] as const;
export const EXPORTS = ['fuel', 'services', 'costs', 'odometer', 'parts', 'reminders'] as const;
export const CURRENCIES: Currency[] = ['CHF', 'EUR'];

export const FORMS: Record<FormKind, Field[]> = {
  odometer: [
    { key: 'date', type: 'date', required: true },
    { key: 'km', type: 'int', required: true },
    { key: 'replaced', type: 'bool' },
    { key: 'old_final_km', type: 'int', when: (f) => f.replaced === true },
    { key: 'note', type: 'text' },
  ],
  fuel: [
    { key: 'date', type: 'date', required: true },
    { key: 'km', type: 'int', required: true },
    { key: 'quantity', type: 'qty', required: true },
    { key: 'unit', type: 'select', options: ['l', 'kwh'], optPrefix: 'unit.' },
    { key: 'amount', type: 'money' },
    { key: 'full', type: 'bool' },
    { key: 'missed', type: 'bool' },
    { key: 'station', type: 'text' },
    { key: 'note', type: 'note' },
  ],
  service: [
    { key: 'kind', type: 'select', options: SERVICE_KINDS, optPrefix: 'svc.' },
    { key: 'date', type: 'date', required: true },
    { key: 'km', type: 'int' },
    { key: 'title', type: 'text', required: true },
    { key: 'workshop', type: 'text' },
    { key: 'amount', type: 'money' },
    { key: 'items', type: 'items' },
    { key: 'note', type: 'note' },
  ],
  cost: [
    { key: 'date', type: 'date', required: true },
    { key: 'category', type: 'select', options: COST_CATEGORIES, optPrefix: 'cat.' },
    { key: 'amount', type: 'money', required: true },
    { key: 'period_from', type: 'date' },
    { key: 'period_to', type: 'date' },
    { key: 'note', type: 'note' },
  ],
  part: [
    { key: 'date', type: 'date', required: true },
    { key: 'name', type: 'text', required: true },
    { key: 'part_number', type: 'text' },
    { key: 'brand', type: 'text' },
    { key: 'quantity', type: 'int', required: true },
    { key: 'amount', type: 'money' },
    { key: 'km', type: 'int' },
    { key: 'service_id', type: 'service' },
    { key: 'warranty_until', type: 'date' },
    { key: 'note', type: 'note' },
  ],
  item: [
    { key: 'name', type: 'text', required: true },
    { key: 'interval_km', type: 'int' },
    { key: 'interval_months', type: 'int' },
    { key: 'base_date', type: 'date' },
    { key: 'base_km', type: 'int' },
    { key: 'note', type: 'note' },
  ],
};

export function emptyForm(kind: FormKind, v: Pick<Vehicle, 'currency' | 'fuel'>, today: string): FormState {
  const f: FormState = {};
  for (const fd of FORMS[kind]) {
    f[fd.key] = fd.type === 'bool' ? false : fd.type === 'items' ? [] : '';
    if (fd.type === 'date' && fd.required) f[fd.key] = today;
    if (fd.type === 'money') f.currency = v.currency;
    if (fd.type === 'select') f[fd.key] = fd.options![0];
  }
  if (kind === 'fuel') { f.full = true; f.unit = v.fuel === 'electric' ? 'kwh' : 'l'; }
  if (kind === 'part') f.quantity = '1';
  return f;
}

export function fromRecord(kind: FormKind, rec: Record<string, unknown>, lang: 'en' | 'de'): FormState {
  const f: FormState = { id: String(rec.id ?? '') };
  for (const fd of FORMS[kind]) {
    const v = rec[fd.key];
    switch (fd.type) {
      case 'bool': f[fd.key] = v === true; break;
      case 'items': f[fd.key] = Array.isArray(v) ? (v as number[]) : []; break;
      case 'money': f[fd.key] = amountInput(v as number | null); f.currency = String(rec.currency ?? 'CHF'); break;
      case 'qty': f[fd.key] = milliInput(v as number | null); break;
      case 'date': f[fd.key] = v ? displayDate(String(v), lang) : ''; break;
      default: f[fd.key] = v == null ? '' : String(v);
    }
  }
  return f;
}

export function displayDate(iso: string, lang: 'en' | 'de'): string {
  const [y, m, d] = iso.split('-');
  return lang === 'de' ? `${d}.${m}.${y}` : `${d}/${m}/${y}`;
}

export function toRecord(kind: FormKind, f: FormState, vehicleId: number): { record: Record<string, unknown>; errors: FormErrors } {
  const record: Record<string, unknown> = { vehicle_id: vehicleId };
  const errors: FormErrors = {};
  if (f.id) record.id = Number(f.id);
  for (const fd of FORMS[kind]) {
    if (fd.when && !fd.when(f)) { record[fd.key] = null; continue; }
    const raw = f[fd.key];
    const s = typeof raw === 'string' ? raw.trim() : '';
    if (fd.type === 'bool') { record[fd.key] = raw === true; continue; }
    if (fd.type === 'items') { record[fd.key] = Array.isArray(raw) ? raw : []; continue; }
    if (fd.type === 'select') { record[fd.key] = s; continue; }
    if (!s) {
      if (fd.required) errors[fd.key] = 'err.required';
      record[fd.key] = fd.type === 'text' || fd.type === 'note' ? '' : null;
      if (fd.type === 'money') record.currency = f.currency;
      continue;
    }
    switch (fd.type) {
      case 'date': { const d = parseDate(s); if (!d) errors[fd.key] = 'err.date'; record[fd.key] = d; break; }
      case 'int': { const n = parseIntStrict(s); if (n == null || n < 0) errors[fd.key] = 'err.number'; record[fd.key] = n; break; }
      case 'qty': { const n = parseMilli(s); if (n == null || n <= 0) errors[fd.key] = 'err.qty'; record[fd.key] = n; break; }
      case 'money': { const n = parseAmount(s); if (n == null || n < 0) errors[fd.key] = 'err.amount'; record[fd.key] = n; record.currency = f.currency; break; }
      case 'service': record[fd.key] = Number(s); break;
      default: record[fd.key] = s;
    }
  }
  if (kind === 'item' && !errors.interval_km && !errors.interval_months && record.interval_km == null && record.interval_months == null) errors.interval_km = 'err.interval';
  if (kind === 'cost' && record.period_from && record.period_to && String(record.period_to) < String(record.period_from)) errors.period_to = 'err.period';
  return { record, errors };
}

export function emptyVehicle(): Vehicle {
  return { kind: 'car', name: '', make: '', model: '', year: null, id_kind: 'vin', vin: '', plate: '', fuel: 'petrol', currency: 'CHF', purchase_date: null, purchase_price: null, purchase_km: null, notes: '', archived: false };
}

export const CHART_GROUPS = ['fuel', 'service', 'repair', 'parts', 'insurance', 'fees', 'other'] as const;
export type ChartGroup = (typeof CHART_GROUPS)[number];

export function groupOf(category: string): ChartGroup {
  switch (category) {
    case 'fuel': return 'fuel';
    case 'maintenance': case 'inspection': return 'service';
    case 'repair': return 'repair';
    case 'parts': return 'parts';
    case 'insurance': return 'insurance';
    case 'tax': case 'registration': case 'vignette': return 'fees';
    default: return 'other';
  }
}

export interface MonthBar { month: string; values: Record<ChartGroup, number>; total: number }

export function groupValues(p: Period | undefined, cur: Currency): Record<ChartGroup, number> {
  const values = Object.fromEntries(CHART_GROUPS.map((g) => [g, 0])) as Record<ChartGroup, number>;
  if (p) for (const [cat, tot] of Object.entries(p.by_category)) values[groupOf(cat)] += tot[cur] ?? 0;
  return values;
}

export function monthBars(data: CostData, year: string, cur: Currency): MonthBar[] {
  const out: MonthBar[] = [];
  for (let m = 1; m <= 12; m++) {
    const key = `${year}-${String(m).padStart(2, '0')}`;
    const values = groupValues(data.report.months.find((x) => x.key === key), cur);
    out.push({ month: key, values, total: CHART_GROUPS.reduce((s, g) => s + values[g], 0) });
  }
  return out;
}

export function categoryRows(p: Period | undefined, cur: Currency): { category: string; amount: number; share: number }[] {
  if (!p) return [];
  const rows = Object.entries(p.by_category).map(([category, t]) => ({ category, amount: t[cur] ?? 0 })).filter((r) => r.amount !== 0);
  const total = rows.reduce((s, r) => s + r.amount, 0);
  return rows.sort((a, b) => b.amount - a.amount || a.category.localeCompare(b.category)).map((r) => ({ ...r, share: total ? r.amount / total : 0 }));
}

export function niceMax(v: number): number {
  if (v <= 0) return 1;
  const p = 10 ** Math.floor(Math.log10(v));
  for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= v) return m * p;
  return 10 * p;
}

export type SortDir = 'asc' | 'desc';
export function sortBy<T>(rows: T[], get: (r: T) => string | number | null | undefined, dir: SortDir): T[] {
  const s = [...rows].sort((a, b) => {
    const x = get(a), y = get(b);
    if (x == null && y == null) return 0;
    if (x == null) return 1;
    if (y == null) return -1;
    return x < y ? -1 : x > y ? 1 : 0;
  });
  return dir === 'desc' ? s.reverse() : s;
}

export function matches(q: string, ...fields: (string | number | null | undefined)[]): boolean {
  const t = q.trim().toLowerCase();
  if (!t) return true;
  return fields.some((f) => f != null && String(f).toLowerCase().includes(t));
}

export function statusClass(s: Reminder['status']): string {
  return s === 'due' ? 'ou-error' : s === 'soon' ? 'ou-warn' : s === 'ok' ? 'ou-ok' : '';
}

export function slug(s: string): string {
  return s.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'vehicle';
}
