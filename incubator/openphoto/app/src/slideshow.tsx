import { useEffect, useRef, useState } from 'react';
import { api, type Photo } from './api';
import { SHOW_MAX, SHOW_MIN, fmtCount, showSettings } from './model';
import type { UI } from './shared';
import { Icon } from './ui';

interface Slide { url?: string; error?: string; ready: boolean }

const STORE = 'openphoto.slideshow';
const IDLE_MS = 2500;

const previewSize = () => Math.min(2048, Math.max(256, Math.ceil((Math.max(window.innerWidth, window.innerHeight) * (window.devicePixelRatio || 1)) / 128) * 128));

export function Slideshow({ ui, photos, start, onClose }: { ui: UI; photos: Photo[]; start: number; onClose: () => void }) {
  const { t, tErr, locale } = ui;
  const count = photos.length;
  const [at, setAt] = useState(start);
  const [shown, setShown] = useState<number | null>(null);
  const [slides, setSlides] = useState<Record<number, Slide>>({});
  const [paused, setPaused] = useState(false);
  const [settings, setSettings] = useState(() => showSettings(localStorage.getItem(STORE)));
  const [idle, setIdle] = useState(false);
  const [max] = useState(previewSize);
  const dialog = useRef<HTMLDialogElement>(null);
  const busy = useRef(false);
  const alive = useRef(true);
  const idleTimer = useRef(0);
  const id = photos[at].id;
  const next = photos[(at + 1) % count].id;
  const keep = [...new Set([shown ?? id, id, next, photos[(at + count - 1) % count].id])];
  const wanted = useRef(keep);
  wanted.current = keep;
  const step = (d: number) => setAt((a) => (a + d + count) % count);

  const wake = () => {
    setIdle(false);
    window.clearTimeout(idleTimer.current);
    idleTimer.current = window.setTimeout(() => setIdle(true), IDLE_MS);
  };

  useEffect(() => {
    const d = dialog.current;
    if (d && !d.open) d.showModal();
    d?.focus();
    alive.current = true;
    wake();
    return () => { alive.current = false; window.clearTimeout(idleTimer.current); };
  }, []);
  useEffect(() => { localStorage.setItem(STORE, JSON.stringify(settings)); }, [settings]);

  useEffect(() => {
    const load = [id, next].find((x) => !slides[x]);
    if (busy.current || load === undefined) return;
    busy.current = true;
    void api.render(load, null, max).then((r): Slide => ({ url: r.url, ready: false }), (e): Slide => ({ error: tErr(e), ready: true })).then((s) => {
      busy.current = false;
      if (alive.current) setSlides((old) => Object.fromEntries(Object.entries({ ...old, [load]: s }).filter(([k]) => wanted.current.includes(Number(k)))));
    });
  }, [id, next, slides, max, tErr]);

  useEffect(() => { if (slides[id]?.ready) setShown(id); }, [id, slides]);

  useEffect(() => {
    if (paused || count < 2 || shown !== id) return;
    const h = window.setTimeout(() => step(1), settings.interval * 1000);
    return () => window.clearTimeout(h);
  }, [paused, count, shown, id, settings.interval]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      wake();
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const el = document.activeElement;
      if (e.key === ' ') {
        if (el?.closest('.op-show-bar')) return;
        e.preventDefault();
        setPaused((p) => !p);
        return;
      }
      if (el instanceof HTMLInputElement && el.type === 'range') return;
      const d = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
      if (d) { e.preventDefault(); step(d); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const ready = (x: number) => setSlides((s) => (s[x] ? { ...s, [x]: { ...s[x], ready: true } } : s));
  const photo = photos.find((p) => p.id === shown);
  const error = shown == null ? undefined : slides[shown]?.error;
  return (
    <dialog className={`op-show${idle && !paused ? ' op-idle' : ''}`} data-theme="dark" ref={dialog} tabIndex={-1} aria-label={t('slideshow')} data-testid="slideshow" data-shown={shown ?? ''}
      onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }} onPointerMove={wake}>
      {keep.map((x) => slides[x]?.url && (
        <img key={x} src={slides[x].url} alt={x === shown ? photo?.title || photo?.name || '' : ''} aria-hidden={x !== shown} className={x === shown ? 'op-on' : undefined} data-id={x} decoding="sync" draggable={false}
          onLoad={(e) => void e.currentTarget.decode().then(() => ready(x), () => ready(x))} onError={() => ready(x)} />
      ))}
      {error && <p className="op-show-error" role="alert">{photo?.name}<br />{error}</p>}
      {shown == null && <span className="ou-spinner op-show-wait" role="status" aria-label={t('loadingPhoto')} />}
      <div className="op-show-foot">
        {settings.caption && photo && (photo.title || photo.caption) && (
          <div className="op-show-text" data-testid="slide-text">{photo.title && <b>{photo.title}</b>}{photo.caption && <span>{photo.caption}</span>}</div>
        )}
        <div className="op-show-bar" role="toolbar" aria-label={t('slideshow')} onClick={(e) => { if (e.detail > 0) dialog.current?.focus(); }}>
          <button type="button" className="ou-icon-btn op-flip-x" onClick={() => step(-1)} disabled={count < 2} aria-label={t('show.prev')} title={`${t('show.prev')} (←)`}><Icon name="chev" /></button>
          <button type="button" className="ou-icon-btn" onClick={() => setPaused(!paused)} aria-label={t(paused ? 'show.play' : 'show.pause')} title={`${t(paused ? 'show.play' : 'show.pause')} (${t('show.space')})`}>
            {paused ? <Icon name="play" /> : <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M5.5 3.5v9M10.5 3.5v9" /></svg>}
          </button>
          <button type="button" className="ou-icon-btn" onClick={() => step(1)} disabled={count < 2} aria-label={t('show.next')} title={`${t('show.next')} (→)`}><Icon name="chev" /></button>
          <span className="op-show-pos" data-testid="slide-pos">{fmtCount(at + 1, locale)} / {fmtCount(count, locale)}</span>
          <span className="ou-trunc op-show-name">{photo?.name}</span>
          <span className="ou-grow" />
          <label className="op-inline">{t('show.interval')}
            <input type="range" min={SHOW_MIN} max={SHOW_MAX} step={1} value={settings.interval} onChange={(e) => setSettings((s) => ({ ...s, interval: Number(e.target.value) }))} aria-label={t('show.interval')} aria-valuetext={t('seconds', { n: settings.interval })} />
            <span className="op-show-sec">{t('seconds', { n: settings.interval })}</span></label>
          <button type="button" className="ou-btn" aria-pressed={settings.caption} onClick={() => setSettings((s) => ({ ...s, caption: !s.caption }))}>{t('show.caption')}</button>
          <button type="button" className="ou-icon-btn" onClick={onClose} aria-label={t('show.close')} title={`${t('show.close')} (Esc)`}><Icon name="x" /></button>
        </div>
      </div>
    </dialog>
  );
}
