import { useCallback, useEffect, useRef, useState } from 'react';
import { api, type Asset, type Thumb } from './api';

const key = (a: Pick<Asset, 'id' | 'hash' | 'status'>) => `${a.id}:${a.hash ?? ''}:${a.status}`;

export function useThumbs() {
  const cache = useRef(new Map<string, Thumb>());
  const pending = useRef(new Map<number, string>());
  const inflight = useRef(new Set<string>());
  const timer = useRef<number | null>(null);
  const [, setTick] = useState(0);

  const flush = useCallback(async () => {
    timer.current = null;
    const batch = [...pending.current.entries()].slice(0, 40);
    for (const [id] of batch) pending.current.delete(id);
    if (!batch.length) return;
    for (const [, k] of batch) inflight.current.add(k);
    try {
      const r = await api.thumbs(batch.map(([id]) => id));
      for (const [id, k] of batch) if (r[String(id)]) cache.current.set(k, r[String(id)]);
    } catch {
      for (const [, k] of batch) cache.current.set(k, { data: '', error: 'thumbnail request failed', cached: false });
    } finally {
      for (const [, k] of batch) inflight.current.delete(k);
      setTick((x) => x + 1);
      if (pending.current.size && timer.current == null) timer.current = window.setTimeout(() => void flush(), 10);
    }
  }, []);

  const want = useCallback((a: Asset) => {
    const k = key(a);
    if (cache.current.has(k) || inflight.current.has(k) || pending.current.get(a.id) === k) return;
    pending.current.set(a.id, k);
    if (timer.current == null) timer.current = window.setTimeout(() => void flush(), 30);
  }, [flush]);

  const get = useCallback((a: Asset) => cache.current.get(key(a)), []);

  useEffect(() => () => { if (timer.current != null) clearTimeout(timer.current); }, []);
  return { want, get };
}

export function useVisible<T extends Element>(onVisible: () => void) {
  const ref = useRef<T>(null);
  const cb = useRef(onVisible);
  cb.current = onVisible;
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const root = el.closest('.ou-panel-body');
    const io = new IntersectionObserver((es) => { if (es.some((e) => e.isIntersecting)) cb.current(); }, { root, rootMargin: '300px' });
    io.observe(el);
    return () => io.disconnect();
  }, []);
  return ref;
}
