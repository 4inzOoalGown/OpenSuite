import { partitions, scan, type ImageHit, type Volume } from '../../../electron/recover/image.mjs';
import type { WorkerRequest, WorkerUpdate } from './types';

const send = (update: WorkerUpdate) => self.postMessage(update);

let cancelled = false;
self.onmessage = async ({ data }: MessageEvent<WorkerRequest>) => {
  if ('cancel' in data) { cancelled = true; return; }
  const { file, mode, scope, offset, remaining = 10000 } = data;
  const source = {
    size: file.size,
    async read(offset: number, count: number) {
      const bytes = new Uint8Array(await file.slice(offset, offset + count).arrayBuffer());
      if (bytes.length !== count) throw new Error('Das Abbild konnte nicht vollständig gelesen werden.');
      return bytes;
    },
  };
  const hits: ImageHit[] = [];
  const volumes: Volume[] = [];
  const start = scope?.offset ?? 0;
  let progress = ((offset ?? start) - start) / (scope?.size ?? file.size);
  let last = 0;
  let count = 0;
  const flush = () => {
    send({ hits: hits.splice(0), volumes: volumes.splice(0), progress });
    last = performance.now();
  };
  try {
    const initial = await partitions(source);
    if (!mode) {
      send({ volumes: initial, done: true, complete: true });
      return;
    }
    const result = await scan(source, {
      scope, start: offset ?? start, deep: mode === 'deep', cancelled: () => cancelled || count >= remaining,
      update(event) {
        if (event.hit) { hits.push(event.hit); count++; }
        if (event.volume) volumes.push(event.volume);
        if (event.offset !== undefined) progress = (event.offset - start) / (scope?.size ?? file.size);
        if (hits.length >= 200 || performance.now() - last > 120) flush();
      },
    });
    flush();
    send({ done: true, complete: result.complete, offset: !result.complete && count < remaining ? result.offset : undefined });
  } catch (error) {
    flush();
    send({ done: true, complete: false, error: String(error) });
  }
};
