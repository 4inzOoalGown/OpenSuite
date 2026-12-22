import { describe, expect, it } from 'vitest';
import type { AcceptItem, AcceptView, Change, Comparison, Finding, Rule } from './api';
import { fmtIsoDay, isAccepted, sinceCounts, TODO_MAX, todoList, untilLimits } from './model';
import { PLAIN, plainFor } from './plain';
import baseline from '../../crates/openaudit-core/baselines/default.json';
import pagesRs from '../../crates/openaudit-core/src/pages.rs?raw';

const rules = (baseline as unknown as { rules: Rule[] }).rules;
const f = (rule: string, status: Finding['status'], o: Partial<Finding> = {}) => ({ rule, check: `c.${rule}`, status, op: 'eq', expected: true, value: 1, ...o }) as Finding;
const acc = (rule: string, state: AcceptItem['state']): AcceptView => ({ score: 1, score_without: 1, active: 1, items: [{ rule, check: `c.${rule}`, state } as AcceptItem] });

describe('plain-language texts', () => {
  it('exist in both languages for every built-in rule that can fail', () => {
    for (const r of rules.filter((x) => x.op !== 'info')) {
      const p = PLAIN[r.id];
      expect(p, r.id).toBeTruthy();
      for (const x of [p.en, p.de]) {
        expect(x.what && x.why, r.id).toBeTruthy();
        expect(x.steps.length, r.id).toBeGreaterThan(0);
        expect(JSON.stringify(x).includes('ß'), r.id).toBe(false);
        if (JSON.stringify(x).match(/command shown|Befehl (aus den Details|dort)/)) expect(r.remediation.command, r.id).toBeTruthy();
      }
      expect(p.de.steps.length, r.id).toBe(p.en.steps.length);
    }
    expect(Object.keys(PLAIN).every((id) => rules.some((r) => r.id === id))).toBe(true);
  });

  it('name only settings pages of the fixed list, and only for Windows rules', () => {
    const known = new Set([...pagesRs.matchAll(/\("([a-z_]+)", "(?:ms-settings:|windowsdefender:\/\/)[a-z]+"\)/g)].map((m) => m[1]));
    const used = Object.entries(PLAIN).filter(([, p]) => p.page);
    expect(new Set(used.map(([, p]) => p.page))).toEqual(known);
    for (const [id] of used) expect(id.startsWith('OA-W-'), id).toBe(true);
  });

  it('are not used for a rule that means something else', () => {
    const r = rules.find((x) => x.id === 'OA-W-005')!;
    const own = { rule: r.id, check: r.check, op: r.op, expected: r.expected } as Finding;
    expect(plainFor(own, rules)).toBe(PLAIN['OA-W-005']);
    expect(plainFor({ ...own, expected: false }, rules)).toBeNull();
    expect(plainFor({ ...own, op: 'ne' }, rules)).toBeNull();
    expect(plainFor({ ...own, check: 'windows.smb1.server' }, rules)).toBeNull();
    expect(plainFor({ ...own, rule: 'OWN-001' }, rules)).toBeNull();
    expect(plainFor({ ...own, rule: 'constructor' }, rules)).toBeNull();
  });
});

describe('to do', () => {
  it('takes five findings in risk order, then what could not be checked', () => {
    const many = Array.from({ length: 7 }, (_, i) => f(`F${i}`, 'fail'));
    const x = todoList([...many, f('N', 'needs_admin'), f('P', 'pass')], null);
    expect(x.items.map((y) => y.rule)).toEqual(['F0', 'F1', 'F2', 'F3', 'F4']);
    expect(x.items.length).toBe(TODO_MAX);
    expect([x.moreFails, x.notChecked]).toEqual([2, 1]);
    const few = todoList([f('A', 'fail'), f('N', 'needs_admin'), f('U', 'unknown'), f('I', 'unknown', { op: 'info' }), f('P', 'pass')], null);
    expect(few.items.map((y) => y.rule)).toEqual(['A', 'N', 'U']);
    expect(few.notChecked).toBe(3);
  });

  it('leaves out accepted findings only while the acceptance is active', () => {
    const list = [f('A', 'fail'), f('B', 'fail')];
    expect(todoList(list, acc('A', 'active')).items.map((y) => y.rule)).toEqual(['B']);
    for (const s of ['expired', 'changed', 'fixed', 'not_checked', 'not_in_run'] as const) expect(todoList(list, acc('A', s)).items.length, s).toBe(2);
    expect(isAccepted(f('A', 'needs_admin'), acc('A', 'active'))).toBe(false);
    expect(isAccepted(f('A', 'fail', { check: 'other' }), acc('A', 'active'))).toBe(false);
  });

  it('counts fixed, new and no longer readable checks', () => {
    const ch = (kind: Change['kind'], before: string, after: string, key = 'R') => ({ key, kind, before, after }) as Change;
    const cmp = { changes: [ch('fixed', 'fail', 'pass'), ch('new', 'pass', 'fail'), ch('changed', 'fail', 'needs_admin'), ch('fixed', '', '', 'dep:x'), ch('changed', 'pass', 'unknown')] } as Comparison;
    expect(sinceCounts(cmp)).toEqual({ fixed: 1, new: 1, lost: 1 });
  });

  it('limits the end date to one year', () => {
    expect(untilLimits(new Date(2026, 11, 22, 23, 30))).toEqual({ min: '2026-12-22', max: '2027-12-22', initial: '2027-03-22' });
    expect(untilLimits(new Date(2028, 1, 29)).max).toBe('2029-02-28');
    expect(fmtIsoDay('2027-03-22', 'de-CH')).toBe('22.03.2027');
    expect(fmtIsoDay('2027-03-22', 'en-GB')).toBe('22/03/2027');
  });
});
