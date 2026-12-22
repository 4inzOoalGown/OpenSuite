import { describe, expect, it } from 'vitest';
import { blankAnswer, convertAnswer, expectedText, fmtClock, fmtDate, fmtGrade, fmtNum, fmtPct, formatOf, formulaText, isAnswered, parseLocalNumber, responseText, shownOrder, sortBy, translateCore, answerText } from './model';

const ap = (s: string) => s.replace(/’/g, "'");

describe('formats', () => {
  it('uses de-CH and en-GB number formats', () => {
    expect(ap(fmtNum(1234.5, 'de-CH'))).toBe("1'234.5");
    expect(fmtNum(1234.5, 'en-GB')).toBe('1,234.5');
    expect(fmtPct(0.7, 'de-CH')).toMatch(/^70\s?%$/);
    expect(fmtPct(null, 'en-GB')).toBeNull();
  });

  it('formats dates as day.month.year in German and day/month/year in English', () => {
    expect(fmtDate('2026-12-09', 'de-CH')).toBe('09.12.2026');
    expect(fmtDate('2026-12-09', 'en-GB')).toBe('09/12/2026');
  });

  it('formats grades with the digits of the step', () => {
    expect(fmtGrade(4.5, 0.5, 'de-CH')).toBe('4.5');
    expect(fmtGrade(4.25, 0.25, 'en-GB')).toBe('4.25');
    expect(fmtGrade(4.3, 0.1, 'en-GB')).toBe('4.30');
  });

  it('shows the grade formula', () => {
    expect(formulaText(17, 25, 4.4, 4.5, 0.5, 'en-GB')).toBe('1 + 5 × 17 / 25 = 4.40 → 4.5');
    expect(ap(formulaText(1234.5, 2000, 4.086, 4, 0.5, 'de-CH'))).toBe("1 + 5 × 1'234.5 / 2'000 = 4.09 → 4.0");
  });

  it('formats the exam clock', () => {
    expect(fmtClock(0)).toBe('00:00');
    expect(fmtClock(61_001)).toBe('01:02');
    expect(fmtClock(3_600_000)).toBe('1:00:00');
    expect(fmtClock(-5)).toBe('00:00');
  });
});

describe('answers', () => {
  it('parses local numbers', () => {
    expect(parseLocalNumber('1’234.5')).toBe(1234.5);
    expect(parseLocalNumber("1'234,5")).toBe(1234.5);
    expect(parseLocalNumber(' 0,25 ')).toBe(0.25);
    expect(parseLocalNumber('-3e2')).toBe(-300);
    expect(parseLocalNumber('1,234.5')).toBeNull();
    expect(parseLocalNumber('abc')).toBeNull();
    expect(parseLocalNumber('')).toBeNull();
  });

  it('knows when a question is answered', () => {
    expect(isAnswered('single', null)).toBe(false);
    expect(isAnswered('single', 0)).toBe(true);
    expect(isAnswered('true_false', false)).toBe(true);
    expect(isAnswered('multiple', [])).toBe(false);
    expect(isAnswered('multiple', [1])).toBe(true);
    expect(isAnswered('numeric', '  ')).toBe(false);
    expect(isAnswered('text', 'Bern')).toBe(true);
  });

  it('describes solutions and responses', () => {
    expect(answerText({ type: 'numeric', value: 2, tolerance: 0.01, unit: 'A' }, 'true', 'false', 'en-GB')).toBe('2 A ± 0.01 A');
    expect(answerText({ type: 'multiple', choices: ['a', 'b', 'c'], correct: [0, 2] }, 'true', 'false', 'en-GB')).toBe('A: a; C: c');
    expect(answerText({ type: 'text', accepted: ['Bern', 'Berne'], match: 'normalised' }, 'true', 'false', 'en-GB')).toBe('Bern / Berne');
    expect(responseText({ type: 'multiple', choices: ['a', 'b', 'c'] }, [2, 0], 'yes', 'no')).toBe('A: a; C: c');
    expect(responseText({ type: 'true_false' }, false, 'yes', 'no')).toBe('no');
    expect(responseText({ type: 'numeric', unit: 'V' }, '', 'yes', 'no')).toBe('');
  });

  it('lists choices and the solution in the shown order', () => {
    expect(shownOrder(3)).toEqual([0, 1, 2]);
    expect(shownOrder(3, null)).toEqual([0, 1, 2]);
    expect(shownOrder(3, [2, 0, 1])).toEqual([2, 0, 1]);
    expect(shownOrder(4, [2, 0, 1])).toEqual([0, 1, 2, 3]);
    const multiple = { answer: { type: 'multiple' as const, choices: ['a', 'b', 'c'], correct: [0, 2] }, expected: 'a; c' };
    expect(expectedText(multiple)).toBe('a; c');
    expect(expectedText(multiple, [2, 1, 0])).toBe('c; a');
    expect(expectedText({ answer: { type: 'single', choices: ['a', 'b'], correct: 1 }, expected: 'b' }, [1, 0])).toBe('b');
  });

  it('keeps choices when switching between choice types', () => {
    const s = { type: 'single' as const, choices: ['x', 'y'], correct: 1 };
    expect(convertAnswer(s, 'multiple')).toEqual({ type: 'multiple', choices: ['x', 'y'], correct: [1] });
    expect(convertAnswer(s, 'numeric')).toEqual(blankAnswer('numeric'));
  });
});

describe('helpers', () => {
  it('sorts with nulls last and numbers naturally', () => {
    const rows = [{ v: 'b10' }, { v: null }, { v: 'b2' }, { v: 'a' }];
    expect(sortBy(rows, (r) => r.v, 'asc').map((r) => r.v)).toEqual(['a', 'b2', 'b10', null]);
    expect(sortBy(rows, (r) => r.v, 'desc').map((r) => r.v)).toEqual(['b10', 'b2', 'a', null]);
  });

  it('detects the import format from the file name', () => {
    expect(formatOf('Q.JSON')).toBe('json');
    expect(formatOf('bank.csv')).toBe('csv');
    expect(formatOf('notes.pdf')).toBeNull();
  });

  it('translates core messages into German and leaves English alone', () => {
    const msg = 'correct must be a choice number from 1 to 3, got 5; AI-generated questions need the model (ai_model)';
    expect(translateCore(msg, 'en')).toBe(msg);
    expect(translateCore(msg, 'de')).toBe('correct muss eine Antwortnummer von 1 bis 3 sein, erhalten: 5; KI-erzeugte Fragen brauchen das Modell (ai_model)');
    expect(translateCore('the example set is already loaded', 'de')).toBe('Der Beispielsatz ist schon geladen');
    expect(translateCore('something new', 'de')).toBe('something new');
  });
});
