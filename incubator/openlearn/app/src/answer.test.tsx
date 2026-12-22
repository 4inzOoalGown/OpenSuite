// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { act, createElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { AnswerInput } from './answer';
import type { PublicQuestion } from './api';

const question = (type: 'single' | 'multiple', order: number[] | null): PublicQuestion => ({
  id: 1, topic_id: 1, subject: 'S', topic: 'T', prompt: 'P', answer: { type, choices: ['red', 'green', 'blue'] }, points: 1, origin: { kind: 'user' }, order,
});

let root: Root;
let host: HTMLDivElement;
let given: unknown[];

const show = (q: PublicQuestion, value: unknown, correct?: number[]) => act(() => root.render(createElement(AnswerInput, {
  q, value, t: (k: string) => k, onChange: (v: unknown) => { given.push(v); }, mark: correct ? { correct } : undefined,
} as Parameters<typeof AnswerInput>[0])));
const rows = () => [...host.querySelectorAll<HTMLElement>('.ol-choice')];
const click = (text: string) => act(() => rows().find((r) => r.textContent!.includes(text))!.querySelector('input')!.click());

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  given = [];
  host = document.createElement('div');
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(() => { act(() => root.unmount()); host.remove(); });

describe('shuffled choices', () => {
  it('shows the given order with letters by position and answers with the original choice', () => {
    show(question('single', [2, 0, 1]), null);
    expect(rows().map((r) => r.textContent)).toEqual(['Ablue', 'Bred', 'Cgreen']);
    expect(document.activeElement).toBe(rows()[0].querySelector('input'));
    click('blue');
    click('green');
    expect(given).toEqual([2, 1]);
  });

  it('adds and removes ticks by the original choice', () => {
    show(question('multiple', [2, 0, 1]), [2]);
    expect(rows().map((r) => r.classList.contains('ol-checked'))).toEqual([true, false, false]);
    click('red');
    click('blue');
    expect(given).toEqual([[0, 2], []]);
  });

  it('marks the right and wrong choices in the shown order', () => {
    show(question('multiple', [2, 0, 1]), [0, 1], [2, 0]);
    expect(rows().map((r) => ['ol-choice-right', 'ol-choice-wrong'].map((c) => r.classList.contains(c)))).toEqual([[true, false], [true, false], [false, true]]);
  });

  it('uses the stored order without an order', () => {
    show(question('single', null), 0);
    expect(rows().map((r) => r.textContent)).toEqual(['Ared', 'Bgreen', 'Cblue']);
  });
});
