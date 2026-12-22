import { describe, expect, it } from 'vitest';
import { amountInput, fmtBytes, fmtDate, fmtKm, fmtMoney, fmtMonth, fmtNum, fmtQty, milliInput, parseAmount, parseDate, parseIntStrict, parseMilli, todayIso } from './format';

describe('format', () => {
  it('groups numbers the Swiss and British way', () => {
    expect(fmtNum(1234.5, 2, 'de')).toBe('1’234.50');
    expect(fmtNum(1234.5, 2, 'en')).toBe('1,234.50');
    expect(fmtNum(-1234567, 0, 'de')).toBe('-1’234’567');
    expect(fmtNum(-0.001, 2, 'en')).toBe('0.00');
    expect(fmtNum(null, 2, 'en')).toBe('–');
    expect(fmtNum(Number.NaN, 2, 'en')).toBe('–');
  });

  it('formats money, distance, quantities, dates and sizes', () => {
    expect(fmtMoney(123450, 'CHF', 'de')).toBe('CHF 1’234.50');
    expect(fmtMoney(5, 'EUR', 'en')).toBe('EUR 0.05');
    expect(fmtMoney(-250, 'EUR', 'en')).toBe('EUR -2.50');
    expect(fmtMoney(null, 'CHF', 'en')).toBe('–');
    expect(fmtKm(81923, 'de')).toBe('81’923 km');
    expect(fmtQty(42150, 'l', 'en')).toBe('42.15 l');
    expect(fmtQty(28190, 'kwh', 'de')).toBe('28.19 kWh');
    expect(fmtDate('2026-12-03', 'de')).toBe('03.12.2026');
    expect(fmtDate('2026-12-03', 'en')).toBe('03/12/2026');
    expect(fmtDate(null, 'en')).toBe('–');
    expect(fmtMonth('2026-02', 'de')).toBe('02.2026');
    expect(fmtBytes(512, 'en')).toBe('512 B');
    expect(fmtBytes(1536, 'en')).toBe('1.5 KiB');
    expect(fmtBytes(300 * 1024 * 1024, 'de')).toBe('300 MiB');
  });

  it('parses dates in both input styles and rejects impossible ones', () => {
    expect(parseDate('03.12.2026')).toBe('2026-12-03');
    expect(parseDate('3/1/2026')).toBe('2026-01-03');
    expect(parseDate('2026-1-5')).toBe('2026-01-05');
    expect(parseDate('29.02.2024')).toBe('2024-02-29');
    expect(parseDate('29.02.2026')).toBeNull();
    expect(parseDate('31.04.2026')).toBeNull();
    expect(parseDate('00.01.2026')).toBeNull();
    expect(parseDate('12/2026')).toBeNull();
    expect(parseDate('')).toBeNull();
  });

  it('parses amounts and quantities into exact integers', () => {
    expect(parseAmount('1’234.50')).toBe(123450);
    expect(parseAmount("1'234,5")).toBe(123450);
    expect(parseAmount('0.1')).toBe(10);
    expect(parseAmount('.05')).toBe(5);
    expect(parseAmount('19.999')).toBeNull();
    expect(parseAmount('12a')).toBeNull();
    expect(parseAmount('')).toBeNull();
    expect(parseAmount('-3')).toBe(-300);
    expect(parseMilli('42.155')).toBe(42155);
    expect(parseMilli('42,1')).toBe(42100);
    expect(parseMilli('1.0001')).toBeNull();
    expect(parseIntStrict('81 923')).toBe(81923);
    expect(parseIntStrict('81’923')).toBe(81923);
    expect(parseIntStrict('8.5')).toBeNull();
  });

  it('round-trips stored values through the edit fields', () => {
    for (const v of [0, 5, 99, 100, 123450, -250]) expect(parseAmount(amountInput(v))).toBe(v);
    for (const v of [1, 42150, 42155, 1000]) expect(parseMilli(milliInput(v))).toBe(v);
    expect(amountInput(null)).toBe('');
    expect(milliInput(42100)).toBe('42.1');
    expect(todayIso(new Date(2024, 1, 29, 23, 59))).toBe('2024-02-29');
  });
});
