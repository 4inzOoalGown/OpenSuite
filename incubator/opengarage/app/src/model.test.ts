import { describe, expect, it } from 'vitest';
import type { CostData, Period } from './api';
import { categoryRows, emptyForm, fromRecord, groupOf, matches, monthBars, niceMax, slug, sortBy, toRecord } from './model';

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
  const data = { report: { currencies: ['CHF', 'EUR'], years: [], months, all: period('all', {}) }, entries: [], purchase: { amount: null, currency: 'CHF' } } as CostData;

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
