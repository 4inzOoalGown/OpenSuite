// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createRoot, type Root } from 'react-dom/client';
import { createElement } from 'react';
import type { OpenExam, PublicQuestion, SavedAnswer } from './api';

interface Call { id: number; pos: number; response: unknown; view: number; resolve: (r: SavedAnswer) => void; reject: (e: Error) => void }
const calls: Call[] = [];

vi.mock('./api', () => ({
  api: {
    examAnswer: (id: number, pos: number, response: unknown, view: number) => new Promise<SavedAnswer>((resolve, reject) => { calls.push({ id, pos, response, view, resolve, reject }); }),
    examTick: (id: number) => Promise.resolve({ id, state: 'in_progress', active_ms: 0, remaining_ms: null }),
    examPlan: () => new Promise(() => undefined),
    examSubmit: () => new Promise(() => undefined),
    examAbandon: () => Promise.resolve(null),
  },
}));

const { ExamView } = await import('./exam');

const question = (pos: number): PublicQuestion => ({ id: pos + 1, topic_id: 1, subject: 'S', topic: 'T', prompt: `Question ${pos + 1}`, answer: { type: 'text' }, points: 1, origin: { kind: 'user' }, pos, factor: 1 });
const exam = (): OpenExam => ({
  id: 7, status: 'open', state: 'in_progress', started: 0, abandoned: null, time_limit_s: null, step: 0.5, partial: false, requested: 3, count: 3, active_ms: 0, remaining_ms: null,
  current_pos: 0, revision: 0, answered: 0, responses: {}, saved_at: {}, server_now: 0, questions: [0, 1, 2].map(question),
});
const reply = (c: Call): SavedAnswer => ({ id: c.id, pos: c.pos, saved: true, saved_at: Date.now(), response: c.response, revision: 1, answered: 1, active_ms: 0, remaining_ms: null });

const tick = (ms = 30) => new Promise((r) => setTimeout(r, ms));
const micro = async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); };

let root: Root;
let host: HTMLDivElement;

function type(v: string) {
  const inp = host.querySelector<HTMLInputElement>('.ol-card .ol-free input')!;
  Object.getOwnPropertyDescriptor(Object.getPrototypeOf(inp), 'value')!.set!.call(inp, v);
  inp.dispatchEvent(new Event('input', { bubbles: true }));
}
const next = () => [...host.querySelectorAll<HTMLButtonElement>('.ol-actions button')].find((b) => b.textContent?.startsWith('next'))!.click();
const nav = () => [...host.querySelectorAll('.ol-qnav button')];
const current = () => nav().findIndex((b) => b.getAttribute('aria-current') === 'step');

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = false;
  calls.length = 0;
  host = document.createElement('div');
  document.body.appendChild(host);
  root = createRoot(host);
  const t = (k: string) => k;
  root.render(createElement(ExamView, {
    t, lang: 'en', locale: 'en-GB', toast: () => undefined, fail: (e: unknown) => { throw e; }, errText: (e: unknown) => String(e), rev: 0, refresh: async () => undefined,
    tree: [], scope: { subject_id: null, topic_id: null }, settings: { newPerSession: 10, examCount: 25, step: 0.5, timeLimit: null, practiceOrigin: 'all' }, active: true,
    confirm: () => undefined, onSubmitted: () => undefined, resume: exam(), onAbandon: () => undefined,
  } as Parameters<typeof ExamView>[0]));
  for (let i = 0; i < 100 && !host.querySelector('.ol-card .ol-free input'); i++) await tick(10);
});

afterEach(() => { root.unmount(); host.remove(); });

describe('exam autosave', () => {
  it('keeps a confirmed answer marked as saved when the reply arrives just before moving to the next question', async () => {
    type('alpha');
    await tick();
    expect(calls).toHaveLength(1);
    calls[0].resolve(reply(calls[0]));
    await micro();
    next();
    await tick();
    expect(current()).toBe(1);
    expect(nav()[0].classList.contains('ol-done')).toBe(true);
    expect(nav()[0].classList.contains('ol-unsaved')).toBe(false);
    expect(host.querySelector('[data-save]')?.getAttribute('data-save')).toBe('saved');
  });

  it('saves every answer of a fast answer-and-move sequence, in order, and only then reports all saved', async () => {
    for (const [i, v] of ['a', 'b', 'c'].entries()) {
      type(v);
      await micro();
      next();
      await micro();
      if (i === 0) {
        await tick();
        expect(host.querySelector('[data-save]')?.getAttribute('data-save')).toBe('saving');
      }
    }
    await tick();
    for (let i = 0; i < 3; i++) {
      await tick();
      expect(calls).toHaveLength(i + 1);
      expect(host.querySelector('[data-save]')?.getAttribute('data-save')).toBe('saving');
      calls[i].resolve(reply(calls[i]));
      await micro();
    }
    await tick();
    expect(calls.map((c) => [c.pos, c.response])).toEqual([[0, 'a'], [1, 'b'], [2, 'c']]);
    expect(nav().map((b) => b.classList.contains('ol-done'))).toEqual([true, true, true]);
    expect(host.querySelector('[data-save]')?.getAttribute('data-save')).toBe('saved');
  });

  it('keeps a typed value that the input event reports after an unrelated re-render of the exam view', async () => {
    type('one');
    await tick();
    next();
    await tick();
    expect(current()).toBe(1);
    const inp = host.querySelector<HTMLInputElement>('.ol-card .ol-free input')!;
    Object.getOwnPropertyDescriptor(Object.getPrototypeOf(inp), 'value')!.set!.call(inp, 'two');
    calls[0].resolve(reply(calls[0]));
    await tick(300);
    inp.dispatchEvent(new Event('input', { bubbles: true }));
    await tick();
    expect(inp.value).toBe('two');
    expect(calls.map((c) => [c.pos, c.response])).toEqual([[0, 'one'], [1, 'two']]);
    calls[1].resolve(reply(calls[1]));
    await tick();
    expect(nav().map((b) => b.classList.contains('ol-done'))).toEqual([true, true, false]);
    expect(host.querySelector('[data-save]')?.getAttribute('data-save')).toBe('saved');
  });

  it('does not report saved after a failed save and sends the answer again on retry', async () => {
    type('x');
    await tick();
    calls[0].reject(new Error('disk full'));
    await tick();
    expect(host.querySelector('[data-save]')?.getAttribute('data-save')).toBe('error');
    expect(nav()[0].classList.contains('ol-done')).toBe(false);
    host.querySelector<HTMLButtonElement>('[data-save] button')!.click();
    await tick();
    expect(calls).toHaveLength(2);
    expect(calls[1].response).toBe('x');
    calls[1].resolve(reply(calls[1]));
    await tick();
    expect(nav()[0].classList.contains('ol-done')).toBe(true);
    expect(host.querySelector('[data-save]')?.getAttribute('data-save')).toBe('saved');
  });
});
