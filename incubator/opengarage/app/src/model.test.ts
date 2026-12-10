import { describe, expect, it } from 'vitest';
import type { CostData, Doc, Fill, Period, TrendPoint } from './api';
import {
  categoryRows, consumptionPoints, emptyForm, expiryState, filterDocs, fromRecord, groupOf, isoAddDays, matches, monthBars, niceMax, periodPreset, slug, sortBy, statusClass, timeScale, toRecord, trendPoints, yearTicks,
  type DocFilter,
} from './model';

const period = (key: string, by: Record<string, Record<string, number>>): Period => ({
  key, from: null, to: null, totals: {}, by_category: by, distance: null, distance_complete: false, per_km: {},
});

describe('forms', () => {
  it('starts a fuel entry with the vehicle unit, today and a full tank', () => {
    const f = emptyForm('fuel', { currency: 'EUR', fuel: 'electric' }, '09.12.2026');
    expect(f).toMatchObject({ date: '09.12.2026', unit: 'kwh', full: true, missed: false, currency: 'EUR', amount: '' });
    expect(emptyForm('fuel', { currency: 'CHF', fuel: 'diesel' }, 'x').unit).toBe('l');
  });

  it('converts a valid form into a record with integer units', () => {
    const f = { ...emptyForm('fuel', { currency: 'CHF', fuel: 'petrol' }, '03.12.2026'), km: '81’923', quantity: '42,15', amount: '1’234.50', station: ' Migrol ' };
    const { record, errors } = toRecord('fuel', f, 7);
    expect(errors).toEqual({});
    expect(record).toMatchObject({ vehicle_id: 7, date: '2026-12-03', km: 81923, quantity: 42150, unit: 'l', amount: 123450, currency: 'CHF', full: true, station: 'Migrol', note: '' });
  });

  it('reports field errors instead of guessing', () => {
    const f = { ...emptyForm('fuel', { currency: 'CHF', fuel: 'petrol' }, '31.02.2026'), km: '-5', quantity: '0', amount: '1.234' };
    expect(toRecord('fuel', f, 1).errors).toEqual({ date: 'err.date', km: 'err.number', quantity: 'err.qty', amount: 'err.amount' });
    expect(toRecord('service', emptyForm('service', { currency: 'CHF', fuel: 'petrol' }, '01.01.2026'), 1).errors).toEqual({ title: 'err.required' });
  });

  it('needs an interval for maintenance items and an ordered period for costs', () => {
    const item = { ...emptyForm('item', { currency: 'CHF', fuel: 'petrol' }, ''), name: 'Oil' };
    expect(toRecord('item', item, 1).errors).toEqual({ interval_km: 'err.interval' });
    expect(toRecord('item', { ...item, interval_months: '12' }, 1).errors).toEqual({});
    const cost = { ...emptyForm('cost', { currency: 'CHF', fuel: 'petrol' }, '01.01.2026'), amount: '100', period_from: '01.01.2026', period_to: '31.12.2025' };
    expect(toRecord('cost', cost, 1).errors).toEqual({ period_to: 'err.period' });
  });

  it('ignores the old odometer value unless the odometer was replaced', () => {
    const f = { ...emptyForm('odometer', { currency: 'CHF', fuel: 'petrol' }, '01.06.2026'), km: '12', old_final_km: '99999' };
    expect(toRecord('odometer', f, 1).record.old_final_km).toBeNull();
    expect(toRecord('odometer', { ...f, replaced: true }, 1).record.old_final_km).toBe(99999);
  });

  it('round-trips a stored record through the form', () => {
    const rec = { id: 4, vehicle_id: 1, date: '2026-03-18', km: 78950, kind: 'repair', title: 'Brakes', workshop: '', amount: 61240, currency: 'EUR', items: [2, 3], note: '' };
    const f = fromRecord('service', rec, 'de');
    expect(f).toMatchObject({ id: '4', date: '18.03.2026', km: '78950', amount: '612.40', currency: 'EUR', items: [2, 3] });
    expect(toRecord('service', f, 1).record).toMatchObject({ ...rec });
  });
});

describe('cost charts', () => {
  const months = [period('2026-01', { insurance: { CHF: 108560 }, vignette: { CHF: 4000 } }), period('2026-03', { maintenance: { CHF: 52310 }, fuel: { CHF: 9000, EUR: 4850 } })];
  const data = { report: { currencies: ['CHF', 'EUR'], years: [], months, all: period('all', {}), trend_months: 12, trend: [] }, entries: [], purchase: { amount: null, currency: 'CHF' } } as CostData;

  it('builds twelve stacked months per currency without mixing currencies', () => {
    const bars = monthBars(data, '2026', 'CHF');
    expect(bars).toHaveLength(12);
    expect(bars[0]).toMatchObject({ month: '2026-01', total: 112560, values: { insurance: 108560, fees: 4000 } });
    expect(bars[1].total).toBe(0);
    expect(bars[2].values).toMatchObject({ service: 52310, fuel: 9000 });
    expect(monthBars(data, '2026', 'EUR')[2].total).toBe(4850);
  });

  it('lists categories by amount with their share', () => {
    const rows = categoryRows(period('2026', { insurance: { CHF: 750 }, tax: { CHF: 250 }, toll: { EUR: 10 } }), 'CHF');
    expect(rows).toEqual([{ category: 'insurance', amount: 750, share: 0.75 }, { category: 'tax', amount: 250, share: 0.25 }]);
    expect(categoryRows(undefined, 'CHF')).toEqual([]);
  });

  it('maps categories to chart groups and picks round axis maxima', () => {
    expect(['fuel', 'maintenance', 'inspection', 'repair', 'parts', 'insurance', 'tax', 'parking'].map(groupOf)).toEqual(['fuel', 'service', 'service', 'repair', 'parts', 'insurance', 'fees', 'other']);
    expect([0, 7, 112560, 230000, 1000].map(niceMax)).toEqual([1, 10, 200000, 250000, 1000]);
  });
});

describe('tables', () => {
  it('sorts with empty values last and filters case-insensitively', () => {
    const rows = [{ k: 3 }, { k: null }, { k: 1 }];
    expect(sortBy(rows, (r) => r.k, 'asc').map((r) => r.k)).toEqual([1, 3, null]);
    expect(matches('golf', 'VW Golf', null)).toBe(true);
    expect(matches('zh 48', 'ZH 482 913')).toBe(true);
    expect(matches('bmw', 'VW Golf')).toBe(false);
    expect(slug('VW Golf Variant (2019)')).toBe('vw-golf-variant-2019');
    expect(slug('Ölwechsel')).toBe('lwechsel');
    expect(slug('ÄÖÜ')).toBe('vehicle');
  });
});

const doc = (id: number, extra: Partial<Doc>): Doc => ({
  id, vehicle_id: 1, name: `D${id}`, original_name: 'x.pdf', stored: 'x', size: 1, sha256: 'a', added: '2026-01-01', category: 'invoice', service_id: null, cost_id: null, part_id: null, expires: null, note: '', ...extra,
});

describe('documents', () => {
  const docs = [
    doc(1, { category: 'insurance', expires: '2026-12-01' }),
    doc(2, { category: 'inspection', expires: '2026-12-20', service_id: 4 }),
    doc(3, { category: 'vignette', expires: '2027-01-31', cost_id: 9 }),
    doc(4, { category: 'invoice', part_id: 2 }),
  ];
  const all: DocFilter = { category: '', expiry: 'all', linked: 'all', within: 30 };

  it('classifies expiry dates against today and the lead time', () => {
    expect(docs.map((d) => expiryState(d, '2026-12-10', 30))).toEqual(['expired', 'expiring', 'valid', null]);
    expect(expiryState(doc(5, { expires: '2026-12-10' }), '2026-12-10', 0)).toBe('expiring');
  });

  it('filters by category, validity and link', () => {
    const ids = (f: Partial<DocFilter>) => filterDocs(docs, { ...all, ...f }, '2026-12-10').map((d) => d.id);
    expect(ids({})).toEqual([1, 2, 3, 4]);
    expect(ids({ category: 'vignette' })).toEqual([3]);
    expect(ids({ expiry: 'expiring' })).toEqual([1, 2]);
    expect(ids({ expiry: 'expired' })).toEqual([1]);
    expect(ids({ expiry: 'none' })).toEqual([4]);
    expect(ids({ linked: 'service' })).toEqual([2]);
    expect(ids({ linked: 'cost' })).toEqual([3]);
    expect(ids({ linked: 'part' })).toEqual([4]);
    expect(ids({ linked: 'none' })).toEqual([1]);
  });
});

describe('time charts', () => {
  const tp = (month: string, currency: 'CHF' | 'EUR', per_km: number | null, complete = true, distance: number | null = 1000): TrendPoint => ({
    month, currency, from: `${month}-01`, to: `${month}-28`, cost: 1, distance, per_km, complete,
  });

  it('keeps one currency per trend line and marks partial windows', () => {
    const pts = trendPoints([tp('2026-01', 'CHF', 18.5, false), tp('2026-01', 'EUR', 9), tp('2026-02', 'CHF', 20), tp('2026-03', 'CHF', null, true, null)], 'CHF');
    expect(pts).toEqual([{ x: '2026-01-28', y: 0.185, dim: true }, { x: '2026-02-28', y: 0.2, dim: false }]);
  });

  it('takes consumption points of one unit only', () => {
    const f = (date: string, unit: 'l' | 'kwh', consumption: number | null) => ({ date, unit, consumption } as Fill);
    expect(consumptionPoints([f('2026-01-01', 'l', 7.1), f('2026-01-02', 'kwh', 18), f('2026-02-01', 'l', null), f('2026-03-01', 'l', 6.9)], 'l'))
      .toEqual([{ x: '2026-01-01', y: 7.1 }, { x: '2026-03-01', y: 6.9 }]);
  });

  it('places points by date, not by index', () => {
    const s = timeScale(['2026-01-01', '2026-01-11', '2026-04-11']);
    expect(s('2026-01-01')).toBe(0);
    expect(s('2026-04-11')).toBe(1);
    expect(s('2026-01-11')).toBeCloseTo(10 / 100, 5);
    expect(timeScale(['2026-05-05'])('2026-05-05')).toBe(0.5);
  });

  it('picks year ticks for long ranges and month ticks for short ones', () => {
    expect(yearTicks(['2021-03-01', '2026-11-01'])).toEqual(['2022-01-01', '2023-01-01', '2024-01-01', '2025-01-01', '2026-01-01']);
    expect(yearTicks(['2026-01-15', '2026-04-20'])).toEqual(['2026-02-01', '2026-03-01', '2026-04-01']);
  });
});

describe('periods and status', () => {
  it('offers report periods relative to today', () => {
    expect(periodPreset('year', '2026-12-10')).toEqual({ from: '2026-01-01', to: '2026-12-10' });
    expect(periodPreset('last', '2026-12-10')).toEqual({ from: '2025-01-01', to: '2025-12-31' });
    expect(periodPreset('12m', '2026-12-10')).toEqual({ from: '2025-12-11', to: '2026-12-10' });
    expect(periodPreset('all', '2026-12-10')).toEqual({ from: null, to: null });
    expect(isoAddDays('2024-02-28', 1)).toBe('2024-02-29');
  });

  it('shows overdue and due as errors', () => {
    expect([statusClass('overdue'), statusClass('due'), statusClass('soon'), statusClass('ok'), statusClass('unknown')]).toEqual(['ou-error', 'ou-error', 'ou-warn', 'ou-ok', '']);
  });

  it('keeps the template of an edited maintenance item and checks the lead time', () => {
    const f = fromRecord('item', { id: 3, name: 'MFK', interval_months: 24, template: 'mfk', lead_days: 60 }, 'de');
    expect(f.lead_days).toBe('60');
    const { record, errors } = toRecord('item', f, 1);
    expect(errors).toEqual({});
    expect(record).toMatchObject({ id: 3, template: 'mfk', lead_days: 60, lead_km: null });
    expect(toRecord('item', { ...f, lead_days: '4000' }, 1).errors).toEqual({ lead_days: 'err.lead' });
  });
});
