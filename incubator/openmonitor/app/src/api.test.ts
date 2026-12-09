import { afterEach, expect, test, vi } from 'vitest';
import { api } from './api';

afterEach(() => vi.unstubAllGlobals());

test('process sampling on and off reach the service in the order they were asked', async () => {
  const sent: boolean[] = [];
  const later: Array<() => void> = [];
  vi.stubGlobal('fetch', (_: string, init: { body: string }) => {
    sent.push(JSON.parse(init.body).enabled);
    return new Promise((done) => later.push(() => done({ ok: true, json: async () => ({ ok: {} }) })));
  });
  const calls = [api.setProcesses(true, 2000), api.setProcesses(false), api.setProcesses(true, 2000)];
  for (let i = 0; i < 3; i++) {
    await vi.waitFor(() => expect(sent.length).toBe(i + 1));
    expect(later.length).toBe(i + 1);
    later[i]();
  }
  await Promise.all(calls);
  expect(sent).toEqual([true, false, true]);
});
