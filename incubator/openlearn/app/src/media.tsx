import { useEffect, useState } from 'react';
import { api, type SourceRef } from './api';
import type { Tr } from './components';

const cache = new Map<string, Promise<string>>();

export function imageUrl(sha: string): Promise<string> {
  let p = cache.get(sha);
  if (!p) {
    p = api.attachmentGet(sha).then((a) => a.data_url ?? '');
    p.catch(() => cache.delete(sha));
    cache.set(sha, p);
  }
  return p;
}

export function QImage({ sha, t, small }: { sha: string; t: Tr; small?: boolean }) {
  const [src, setSrc] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setSrc(null);
    setError(null);
    imageUrl(sha).then((u) => live && setSrc(u), (e) => live && setError(String((e as Error)?.message ?? e)));
    return () => { live = false; };
  }, [sha]);
  if (error) return <span className="ol-img-missing" title={error}>{t('imageUnavailable')}</span>;
  if (!src) return <span className={`ol-img-wait ${small ? 'ol-img-small' : ''}`} aria-busy="true" />;
  return <img className={small ? 'ol-img ol-img-small' : 'ol-img'} src={src} alt={t('questionImage')} data-sha={sha} draggable={false} />;
}

export function QImages({ images, t, small }: { images?: string[] | null; t: Tr; small?: boolean }) {
  if (!images?.length) return null;
  return <div className="ol-images">{images.map((h) => <QImage key={h} sha={h} t={t} small={small} />)}</div>;
}

export function RefLine({ r, t }: { r: SourceRef | null | undefined; t: Tr }) {
  if (!r) return null;
  return (
    <span className="ol-ref" data-ref-page={r.page} title={`SHA-256 ${r.sha256}`}>
      {t('refLine', { title: r.title, page: r.page })} <code className="ol-hash">{r.sha256.slice(0, 12)}…</code>
    </span>
  );
}

export function readAsDataUrl(f: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result));
    r.onerror = () => reject(r.error ?? new Error('read failed'));
    r.readAsDataURL(f);
  });
}
