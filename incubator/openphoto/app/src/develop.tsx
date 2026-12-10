import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, type Detail, type Edit, type Histogram, type Preset, type Rendered } from './api';
import type { Key, Tr } from './i18n';
import {
  BAND_COLOURS, BANDS, SLIDERS, clamp, cropAspect, defaultEdit, fitCrop, fmtDate, fmtNumber, fmtSigned, getPath, histMax, histPath,
  markClipping, monotone, setPath, snap, type SliderSpec,
} from './model';
import type { UI } from './shared';
import { Icon } from './ui';

type Mode = 'after' | 'before' | 'split';
type Tool = 'none' | 'crop' | 'wb';

export function Slider({ t, locale, spec, edit, onLive, onCommit, label }: {
  t: Tr; locale: UI['locale']; spec: SliderSpec; edit: Edit; onLive: (e: Edit) => void; onCommit: (e: Edit, label: string) => void; label?: string;
}) {
  const v = getPath(edit, spec.path);
  const def = getPath(defaultEdit(), spec.path);
  const [text, setText] = useState<string | null>(null);
  const name = label ?? t(`ctl.${spec.path}` as Key);
  const id = `sl-${spec.path.replace('.', '-')}`;
  const live = useRef(edit);
  live.current = edit;
  const commitText = () => {
    if (text === null) return;
    const n = Number(text.replace(',', '.').replace(/[’']/g, '').replace('−', '-'));
    setText(null);
    if (Number.isFinite(n)) {
      const next = setPath(live.current, spec.path, snap(n, spec));
      onLive(next);
      onCommit(next, spec.path);
    }
  };
  const shown = spec.path === 'temperature' ? fmtNumber(v, locale) : spec.min < 0 ? fmtSigned(v, locale, spec.digits) : fmtNumber(v, locale, spec.digits, spec.digits);
  return (
    <div className={`op-slider${v !== def ? ' op-changed' : ''}`} data-ctl={spec.path}>
      <label htmlFor={id} title={t('resetHint')} onDoubleClick={() => { const next = setPath(edit, spec.path, def); onLive(next); onCommit(next, spec.path); }}>{name}</label>
      <input className="op-num" aria-label={`${name} ${t('value')}`} value={text ?? shown} onChange={(e) => setText(e.target.value)} onFocus={(e) => { setText(String(v)); e.target.select(); }}
        onBlur={commitText} onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); commitText(); } if (e.key === 'Escape') setText(null); }} />
      <input id={id} type="range" min={spec.min} max={spec.max} step={spec.step} value={v} aria-label={name}
        style={{ '--op-zero': `${((clamp(def, spec.min, spec.max) - spec.min) / (spec.max - spec.min)) * 100}%` } as React.CSSProperties}
        onChange={(e) => onLive(setPath(edit, spec.path, Number(e.target.value)))}
        onPointerUp={() => onCommit(live.current, spec.path)} onKeyUp={(e) => { if (e.key.startsWith('Arrow') || e.key === 'Home' || e.key === 'End' || e.key.startsWith('Page')) onCommit(live.current, spec.path); }} />
    </div>
  );
}

export function HistogramView({ h, t, locale, clipping, setClipping }: { h: Histogram | null; t: Tr; locale: UI['locale']; clipping: boolean; setClipping: (v: boolean) => void }) {
  const W = 256;
  const H = 96;
  const max = h ? histMax([h.r, h.g, h.b]) : 1;
  const pct = (v: number) => `${fmtNumber(v * 100, locale, 1, 1)} %`;
  return (
    <div className="op-hist" data-testid="histogram">
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={t('histogram')}>
        {h && (<>
          <path d={histPath(h.r, W, H, max)} className="op-h-r" />
          <path d={histPath(h.g, W, H, max)} className="op-h-g" />
          <path d={histPath(h.b, W, H, max)} className="op-h-b" />
          <path d={histPath(h.l, W, H, histMax([h.l]))} className="op-h-l" />
        </>)}
      </svg>
      <div className="op-hist-foot">
        <button type="button" className={`op-clip op-clip-lo${h && h.clip_low > 0 ? ' op-hot' : ''}`} aria-pressed={clipping} onClick={() => setClipping(!clipping)} title={t('clipToggle')}>
          ◣ <span data-testid="clip-low">{h ? pct(h.clip_low) : '–'}</span>
        </button>
        <span className="op-muted">{t('histFrom')}</span>
        <button type="button" className={`op-clip op-clip-hi${h && h.clip_high > 0 ? ' op-hot' : ''}`} aria-pressed={clipping} onClick={() => setClipping(!clipping)} title={t('clipToggle')}>
          <span data-testid="clip-high">{h ? pct(h.clip_high) : '–'}</span> ◢
        </button>
      </div>
    </div>
  );
}

function CurveEditor({ edit, onLive, onCommit, t, locale, hist }: { edit: Edit; onLive: (e: Edit) => void; onCommit: (e: Edit, l: string) => void; t: Tr; locale: UI['locale']; hist: Histogram | null }) {
  const S = 200;
  const svg = useRef<SVGSVGElement>(null);
  const [sel, setSel] = useState(1);
  const drag = useRef<number | null>(null);
  const live = useRef(edit);
  live.current = edit;
  const pts = edit.curve;
  const f = useMemo(() => monotone(pts), [pts]);
  const path = useMemo(() => {
    let d = '';
    for (let i = 0; i <= 64; i++) { const x = i / 64; d += `${i ? 'L' : 'M'}${(x * S).toFixed(1)} ${((1 - clamp(f(x), 0, 1)) * S).toFixed(1)} `; }
    return d;
  }, [f]);
  const at = (e: React.PointerEvent) => {
    const r = svg.current!.getBoundingClientRect();
    return [clamp((e.clientX - r.left) / r.width, 0, 1), clamp(1 - (e.clientY - r.top) / r.height, 0, 1)] as [number, number];
  };
  const move = (i: number, p: [number, number]) => {
    const c = live.current.curve.map((q) => [...q] as [number, number]);
    const lo = i === 0 ? 0 : c[i - 1][0] + 0.01;
    const hi = i === c.length - 1 ? 1 : c[i + 1][0] - 0.01;
    c[i] = [i === 0 || i === c.length - 1 ? clamp(p[0], lo, hi) : clamp(p[0], lo, hi), p[1]];
    return { ...live.current, curve: c.map((q) => [Number(q[0].toFixed(4)), Number(q[1].toFixed(4))] as [number, number]) };
  };
  const onDown = (e: React.PointerEvent) => {
    const p = at(e);
    let i = pts.findIndex((q) => Math.abs(q[0] - p[0]) * S < 8 && Math.abs(q[1] - p[1]) * S < 8);
    if (i < 0) {
      if (pts.length >= 16) return;
      const c = [...pts, p].sort((a, b) => a[0] - b[0]);
      if (c.some((q, k) => k > 0 && q[0] - c[k - 1][0] < 0.01)) return;
      i = c.indexOf(p);
      onLive({ ...edit, curve: c });
    }
    setSel(i);
    drag.current = i;
    (e.target as Element).setPointerCapture?.(e.pointerId);
  };
  const lumMax = hist ? histMax([hist.l]) : 1;
  const set = (k: 0 | 1, raw: string) => {
    const n = Number(raw.replace(',', '.'));
    if (!Number.isFinite(n) || !pts[sel]) return;
    const p: [number, number] = [...pts[sel]] as [number, number];
    p[k] = clamp(n / 255, 0, 1);
    const next = move(sel, p);
    onLive(next);
    onCommit(next, 'curve');
  };
  return (
    <div className="op-curve">
      <svg ref={svg} viewBox={`0 0 ${S} ${S}`} role="img" aria-label={t('toneCurve')} data-testid="curve"
        onPointerDown={onDown}
        onPointerMove={(e) => { if (drag.current !== null) onLive(move(drag.current, at(e))); }}
        onPointerUp={() => { if (drag.current !== null) { drag.current = null; onCommit(live.current, 'curve'); } }}
        onDoubleClick={(e) => {
          const p = at(e as unknown as React.PointerEvent);
          const i = pts.findIndex((q) => Math.abs(q[0] - p[0]) * S < 8 && Math.abs(q[1] - p[1]) * S < 8);
          if (i > 0 && i < pts.length - 1) { const next = { ...edit, curve: pts.filter((_, k) => k !== i) }; onLive(next); onCommit(next, 'curve'); setSel(0); }
        }}>
        {hist && <path d={histPath(hist.l, S, S, lumMax)} className="op-curve-hist" />}
        {[0.25, 0.5, 0.75].map((g) => <g key={g} className="op-grid"><line x1={g * S} y1={0} x2={g * S} y2={S} /><line x1={0} y1={g * S} x2={S} y2={g * S} /></g>)}
        <line x1={0} y1={S} x2={S} y2={0} className="op-diag" />
        <path d={path} className="op-curve-line" />
        {pts.map((p, i) => <circle key={i} cx={p[0] * S} cy={(1 - p[1]) * S} r={i === sel ? 4.5 : 3.5} className={i === sel ? 'op-pt op-pt-sel' : 'op-pt'} />)}
      </svg>
      <div className="op-curve-io">
        <span>{t('curveIn')}</span><input className="ou-input op-mini" aria-label={t('curveIn')} value={pts[sel] ? fmtNumber(pts[sel][0] * 255, locale) : ''} onChange={(e) => set(0, e.target.value)} />
        <span>{t('curveOut')}</span><input className="ou-input op-mini" aria-label={t('curveOut')} value={pts[sel] ? fmtNumber(pts[sel][1] * 255, locale) : ''} onChange={(e) => set(1, e.target.value)} />
        <button type="button" className="ou-btn op-small" onClick={() => { const next = { ...edit, curve: [[0, 0], [1, 1]] as [number, number][] }; onLive(next); onCommit(next, 'curve'); setSel(1); }}>{t('reset')}</button>
      </div>
      <p className="op-hint">{t('curveHint')}</p>
    </div>
  );
}

function Section({ id, title, children, open, toggle, changed }: { id: string; title: string; children: React.ReactNode; open: boolean; toggle: (id: string) => void; changed?: boolean }) {
  return (
    <section className={`op-sec${open ? ' op-open' : ''}`} data-sec={id}>
      <button type="button" className="op-sec-head" aria-expanded={open} onClick={() => toggle(id)}>
        <Icon name="chev" className="ou-icon op-twisty" /><span>{title}</span>{changed && <span className="op-dot-changed" aria-hidden="true" />}
      </button>
      {open && <div className="op-sec-body">{children}</div>}
    </section>
  );
}

export interface DevelopProps {
  ui: UI;
  detail: Detail;
  presets: Preset[];
  onDetail: (d: Detail) => void;
  onPresets: () => void;
  onSavePreset: (edit: Edit) => void;
  onCopy: (edit: Edit) => void;
  onPaste: () => void;
  canPaste: boolean;
  onVirtualCopy: () => void;
  onExportPreset: (p: Preset) => void;
  onImportPreset: () => void;
  onDeletePreset: (p: Preset) => void;
  onStatus: (s: string) => void;
}

export function Develop({ ui, detail, presets, onDetail, onSavePreset, onCopy, onPaste, canPaste, onVirtualCopy, onExportPreset, onImportPreset, onDeletePreset, onStatus }: DevelopProps) {
  const { t, locale, fail, toast } = ui;
  const id = detail.photo.id;
  const [edit, setEdit] = useState<Edit>(detail.edit);
  const [after, setAfter] = useState<Rendered | null>(null);
  const [before, setBefore] = useState<Rendered | null>(null);
  const [mode, setMode] = useState<Mode>('after');
  const [tool, setTool] = useState<Tool>('none');
  const [clipping, setClipping] = useState(false);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState<Record<string, boolean>>(() => JSON.parse(localStorage.getItem('openphoto.sections') ?? '{"basic":true,"curve":false}'));
  const [hslTab, setHslTab] = useState<'h' | 's' | 'l'>('h');
  const [aspect, setAspect] = useState('free');
  const [suggest, setSuggest] = useState<{ temperature: number; tint: number; exposure: number } | null>(null);
  const [box, setBox] = useState({ w: 800, h: 600 });
  const stage = useRef<HTMLDivElement>(null);
  const seq = useRef(0);
  const live = useRef(edit);
  live.current = edit;

  useEffect(() => { setEdit(detail.edit); }, [detail.photo.id, detail.pos, detail.history.length]);
  useEffect(() => { localStorage.setItem('openphoto.sections', JSON.stringify(open)); }, [open]);
  useEffect(() => { setTool('none'); setSuggest(null); setBefore(null); setAfter(null); }, [id]);

  useEffect(() => {
    const el = stage.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setBox({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const max = Math.min(1600, Math.max(256, Math.ceil((Math.max(box.w / (mode === 'split' ? 2 : 1), box.h) * (window.devicePixelRatio || 1)) / 128) * 128));

  const viewEdit = useMemo(() => (tool === 'crop' ? { ...edit, crop: { x: 0, y: 0, w: 1, h: 1 } } : edit), [edit, tool]);
  useEffect(() => {
    const n = ++seq.current;
    setBusy(true);
    const h = setTimeout(() => {
      api.render(id, viewEdit, max).then((r) => {
        if (n !== seq.current) return;
        setAfter(r);
        onStatus(t('sbRender', { ms: fmtNumber(r.render_ms, locale), w: r.w, h: r.h }));
      }, (e) => { if (n === seq.current) fail(e); }).finally(() => { if (n === seq.current) setBusy(false); });
    }, 40);
    return () => clearTimeout(h);
  }, [id, viewEdit, max]);
  const geomKey = JSON.stringify([edit.crop, edit.angle, edit.rotate, edit.flip, tool === 'crop']);
  useEffect(() => {
    if (mode === 'after') return;
    let alive = true;
    api.render(id, viewEdit, max, true).then((r) => { if (alive) setBefore(r); }, fail);
    return () => { alive = false; };
  }, [id, mode, geomKey, max]);

  const commit = useCallback(async (e: Edit, label: string) => {
    if (JSON.stringify(e) === JSON.stringify(detail.edit)) return;
    try { onDetail(await api.saveEdit(id, e, label)); } catch (err) { fail(err); setEdit(detail.edit); }
  }, [id, detail.edit, onDetail, fail]);

  const undo = useCallback(async () => { try { onDetail(await api.undo(id)); } catch (e) { fail(e); } }, [id, onDetail, fail]);
  const redo = useCallback(async () => { try { onDetail(await api.redo(id)); } catch (e) { fail(e); } }, [id, onDetail, fail]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const tag = (document.activeElement as HTMLElement | null)?.tagName;
      if (tag === 'INPUT' && (document.activeElement as HTMLInputElement).type !== 'range') return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === 'z' && !e.shiftKey) { e.preventDefault(); void undo(); }
      else if (mod && (e.key.toLowerCase() === 'y' || (e.key.toLowerCase() === 'z' && e.shiftKey))) { e.preventDefault(); void redo(); }
      else if (e.key === '\\' && !mod) { e.preventDefault(); setMode((m) => (m === 'after' ? 'before' : 'after')); }
      else if (e.key.toLowerCase() === 'y' && !mod) { setMode((m) => (m === 'split' ? 'after' : 'split')); }
      else if (e.key.toLowerCase() === 'r' && !mod) { setTool((x) => (x === 'crop' ? 'none' : 'crop')); setOpen((o) => ({ ...o, geometry: true })); }
      else if (e.key.toLowerCase() === 'w' && !mod) { setTool((x) => (x === 'wb' ? 'none' : 'wb')); }
      else if (e.key.toLowerCase() === 'j' && !mod) { setClipping((c) => !c); }
      else if (e.key === 'Escape' && tool !== 'none') { setTool('none'); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [undo, redo, tool]);

  const toggle = (s: string) => setOpen((o) => ({ ...o, [s]: !o[s] }));
  const groups = new Set(detail.groups);
  const sl = (path: string, label?: string) => <Slider key={path} t={t} locale={locale} spec={SLIDERS[path]} edit={edit} onLive={setEdit} onCommit={commit} label={label} />;

  const pick = async (ev: React.MouseEvent<HTMLImageElement>) => {
    if (tool !== 'wb') return;
    const r = ev.currentTarget.getBoundingClientRect();
    const x = (ev.clientX - r.left) / r.width;
    const y = (ev.clientY - r.top) / r.height;
    try {
      const w = await api.pickWb(id, edit, x, y);
      const next = { ...edit, temperature: w.temperature, tint: w.tint };
      setEdit(next);
      setTool('none');
      await commit(next, 'wb_picker');
    } catch (e) { fail(e); }
  };

  const runAuto = async () => {
    try { setSuggest(await api.auto(id, edit)); } catch (e) { fail(e); }
  };
  const applyAuto = async () => {
    if (!suggest) return;
    const next = { ...edit, ...suggest };
    setEdit(next);
    setSuggest(null);
    await commit(next, 'auto');
  };

  const rotate = (d: number) => { const next = { ...edit, rotate: (edit.rotate + d + 360) % 360 }; setEdit(next); void commit(next, 'rotate'); };
  const frame = after ? { w: after.full_w, h: after.full_h } : { w: detail.photo.width, h: detail.photo.height };
  const fw = edit.rotate % 180 ? frame.h : frame.w;
  const fh = edit.rotate % 180 ? frame.w : frame.h;
  const setCrop = (c: Edit['crop'], done = false) => {
    const next = { ...live.current, crop: { x: Number(c.x.toFixed(4)), y: Number(c.y.toFixed(4)), w: Number(c.w.toFixed(4)), h: Number(c.h.toFixed(4)) } };
    setEdit(next);
    if (done) void commit(next, 'crop');
  };
  const setAspectAndFit = (a: string) => { setAspect(a); setCrop(fitCrop(edit.crop, cropAspect(a, fw, fh), fw, fh), true); };

  const shown = mode === 'before' ? before : after;
  const hist = after?.histogram ?? null;

  const fitBox = (r: Rendered) => {
    const k = Math.min((Math.max(64, (mode === 'split' ? box.w / 2 - 4 : box.w)) - 24) / r.w, (Math.max(64, box.h) - 24) / r.h);
    return { width: Math.max(1, Math.floor(r.w * k)), height: Math.max(1, Math.floor(r.h * k)) };
  };
  const img = (r: Rendered | null, which: 'after' | 'before') => r && (
    <div className="op-imgwrap" data-which={which}>
      <img src={r.url} style={fitBox(r)} alt={which === 'after' ? t('after') : t('before')} draggable={false} onClick={which === 'after' ? pick : undefined} className={tool === 'wb' && which === 'after' ? 'op-picking' : ''} data-testid={`img-${which}`} data-w={r.w} data-h={r.h} />
      {clipping && which === 'after' && <ClipOverlay url={r.url} />}
      {tool === 'crop' && which === 'after' && <CropOverlay crop={edit.crop} ratio={cropAspect(aspect, fw, fh)} fw={fw} fh={fh} onChange={setCrop} t={t} />}
      {mode === 'split' && <span className="op-tag">{which === 'after' ? t('after') : t('before')}</span>}
    </div>
  );

  return (
    <div className="op-develop">
      <aside className="ou-panel op-dev-left" aria-label={t('presetsAndHistory')}>
        <div className="ou-panel-head op-head-row"><span>{t('presets')}</span><span className="ou-grow" />
          <button type="button" className="ou-icon-btn" title={t('importPreset')} aria-label={t('importPreset')} onClick={onImportPreset}><Icon name="download" /></button>
          <button type="button" className="ou-icon-btn" title={t('savePreset')} aria-label={t('savePreset')} onClick={() => onSavePreset(edit)}><Icon name="plus" /></button>
        </div>
        <div className="op-list op-presets" role="list">
          {presets.length === 0 && <p className="op-empty-note">{t('noPresets')}</p>}
          {presets.map((p) => (
            <div key={p.id} className="op-list-row" role="listitem">
              <button type="button" className="op-list-main" title={p.groups.map((g) => t(`group.${g}` as Key)).join(', ')}
                onClick={() => void api.applyPreset(p.id, [id]).then(() => api.photo(id)).then((d) => { onDetail(d); toast('ok', t('presetApplied', { n: p.name })); }, fail)}>{p.name}</button>
              <button type="button" className="ou-icon-btn op-row-btn" aria-label={t('exportPresetN', { n: p.name })} title={t('exportPreset')} onClick={() => onExportPreset(p)}><Icon name="open" /></button>
              <button type="button" className="ou-icon-btn op-row-btn" aria-label={t('deletePresetN', { n: p.name })} title={t('delete')} onClick={() => onDeletePreset(p)}><Icon name="trash" /></button>
            </div>
          ))}
        </div>
        <div className="ou-panel-head op-head-row"><span>{t('history')}</span><span className="ou-grow" />
          <button type="button" className="ou-icon-btn" aria-label={t('undo')} title={`${t('undo')} (Ctrl+Z)`} disabled={detail.pos === 0} onClick={() => void undo()}><Icon name="undo" /></button>
          <button type="button" className="ou-icon-btn op-flip-x" aria-label={t('redo')} title={`${t('redo')} (Ctrl+Y)`} disabled={detail.pos >= (detail.history.at(-1)?.seq ?? 0)} onClick={() => void redo()}><Icon name="undo" /></button>
        </div>
        <ol className="op-list op-history" data-testid="history">
          {[...detail.history].reverse().map((s) => (
            <li key={s.seq}><button type="button" aria-current={s.seq === detail.pos ? 'step' : undefined} className={s.seq > detail.pos ? 'op-future' : ''} onClick={() => void api.goto(id, s.seq).then(onDetail, fail)}>
              <span className="ou-trunc">{histLabel(s.label, t)}</span><span className="op-muted">{fmtDate(s.at, locale).slice(-5)}</span></button></li>
          ))}
          <li><button type="button" aria-current={detail.pos === 0 ? 'step' : undefined} onClick={() => void api.goto(id, 0).then(onDetail, fail)}><span>{t('hist.import')}</span></button></li>
        </ol>
        <div className="op-left-actions">
          <button type="button" className="ou-btn" onClick={() => onCopy(edit)} title="Ctrl+Shift+C"><Icon name="copy" />{t('copySettings')}</button>
          <button type="button" className="ou-btn" disabled={!canPaste} onClick={onPaste} title="Ctrl+Shift+V">{t('pasteSettings')}</button>
          <button type="button" className="ou-btn" onClick={onVirtualCopy}>{t('virtualCopy')}</button>
          <button type="button" className="ou-btn" disabled={!detail.photo.edited} onClick={() => { const d = defaultEdit(); setEdit(d); void commit(d, 'reset'); }}>{t('resetAll')}</button>
        </div>
      </aside>
      <main className="op-canvas-col">
        <div className="op-canvas-bar" role="toolbar" aria-label={t('view')}>
          <div className="op-seg" role="group" aria-label={t('beforeAfter')}>
            {(['after', 'before', 'split'] as Mode[]).map((m) => <button key={m} type="button" aria-pressed={mode === m} onClick={() => setMode(m)} title={m === 'split' ? 'Y' : '\\'}>{t(`mode.${m}` as Key)}</button>)}
          </div>
          <span className="ou-sep" />
          <button type="button" className="ou-btn" aria-pressed={tool === 'crop'} onClick={() => { setTool(tool === 'crop' ? 'none' : 'crop'); setOpen((o) => ({ ...o, geometry: true })); }} title="R">{t('cropTool')}</button>
          <button type="button" className="ou-btn" aria-pressed={tool === 'wb'} onClick={() => setTool(tool === 'wb' ? 'none' : 'wb')} title="W">{t('wbPicker')}</button>
          <button type="button" className="ou-btn" aria-pressed={clipping} onClick={() => setClipping(!clipping)} title="J">{t('clipping')}</button>
          <span className="ou-grow" />
          {busy && <span className="ou-spinner" aria-label={t('rendering')} />}
          <span className="op-muted op-canvas-info" data-testid="canvas-info">{after ? `${detail.photo.name}${detail.photo.copy_name ? ` · ${detail.photo.copy_name}` : ''} · ${after.out_w} × ${after.out_h} px` : ''}</span>
        </div>
        {tool === 'wb' && <div className="op-tool-hint" role="status">{t('wbHint')}</div>}
        {tool === 'crop' && <div className="op-tool-hint" role="status">{t('cropHint')}<button type="button" className="ou-btn op-small" onClick={() => setTool('none')}>{t('done')}</button></div>}
        <div className={`op-stage${mode === 'split' ? ' op-split' : ''}`} ref={stage} data-testid="stage">
          {!detail.exists && <div className="op-missing" role="alert">{t('originalMissing', { p: detail.photo.path })}</div>}
          {mode === 'split' ? (<>{img(before, 'before')}{img(after, 'after')}</>) : img(shown, mode === 'before' ? 'before' : 'after')}
        </div>
      </main>
      <aside className="ou-panel op-dev-right" aria-label={t('adjustments')}>
        <HistogramView h={hist} t={t} locale={locale} clipping={clipping} setClipping={setClipping} />
        <div className="op-exif-line">
          <span>{detail.photo.iso ? `ISO ${detail.photo.iso}` : '–'}</span>
          <span>{detail.photo.focal ? `${fmtNumber(detail.photo.focal, locale, 0, 1)} mm` : '–'}</span>
          <span>{detail.photo.fnumber ? `f/${fmtNumber(detail.photo.fnumber, locale, 1, 1)}` : '–'}</span>
          <span>{detail.photo.exposure ? `${detail.photo.exposure} s` : '–'}</span>
        </div>
        <div className="op-adjust">
          <Section id="basic" title={t('sec.basic')} open={!!open.basic} toggle={toggle} changed={['white_balance', 'exposure', 'tone', 'presence'].some((g) => groups.has(g))}>
            <div className="op-sub-head"><span>{t('whiteBalance')}</span>
              <button type="button" className="ou-btn op-small" aria-pressed={tool === 'wb'} onClick={() => setTool(tool === 'wb' ? 'none' : 'wb')}>{t('pick')}</button></div>
            {sl('temperature')}{sl('tint')}
            <div className="op-sub-head"><span>{t('tone')}</span>
              <button type="button" className="ou-btn op-small" onClick={() => void runAuto()} title={t('autoHint')}>{t('auto')}</button></div>
            {suggest && (
              <div className="op-suggest" role="status" data-testid="suggestion">
                <p>{t('autoResult', { ev: fmtSigned(suggest.exposure, locale, 2), k: fmtNumber(suggest.temperature, locale), tint: fmtSigned(suggest.tint, locale, 0) })}</p>
                <p className="op-hint">{t('autoNote')}</p>
                <div><button type="button" className="ou-btn ou-primary op-small" onClick={() => void applyAuto()}>{t('apply')}</button>
                  <button type="button" className="ou-btn op-small" onClick={() => setSuggest(null)}>{t('cancel')}</button></div>
              </div>
            )}
            {sl('exposure')}{sl('contrast')}{sl('highlights')}{sl('shadows')}{sl('whites')}{sl('blacks')}
            <div className="op-sub-head"><span>{t('presence')}</span></div>
            {sl('vibrance')}{sl('saturation')}
          </Section>
          <Section id="curve" title={t('toneCurve')} open={!!open.curve} toggle={toggle} changed={groups.has('curve')}>
            <CurveEditor edit={edit} onLive={setEdit} onCommit={commit} t={t} locale={locale} hist={hist} />
          </Section>
          <Section id="hsl" title={t('sec.hsl')} open={!!open.hsl} toggle={toggle} changed={groups.has('hsl')}>
            <div className="ou-tabs op-tabs" role="tablist">
              {(['h', 's', 'l'] as const).map((k) => <button key={k} type="button" role="tab" aria-selected={hslTab === k} onClick={() => setHslTab(k)}>{t(`hsl.${k}` as Key)}</button>)}
            </div>
            {BANDS.map((b, i) => (
              <div key={b} className="op-band"><span className="op-swatch" style={{ background: BAND_COLOURS[i] }} />
                <Slider t={t} locale={locale} spec={{ path: `hsl.${i}.${hslTab}`, min: -100, max: 100, step: 1, digits: 0, group: 'hsl' }} edit={edit} onLive={setEdit} onCommit={(e) => commit(e, 'hsl')} label={t(`band.${b}` as Key)} />
              </div>
            ))}
          </Section>
          <Section id="detail" title={t('sec.detail')} open={!!open.detail} toggle={toggle} changed={groups.has('detail')}>
            <div className="op-sub-head"><span>{t('sharpening')}</span></div>
            {sl('sharpen.amount')}{sl('sharpen.radius')}{sl('sharpen.threshold')}
            <div className="op-sub-head"><span>{t('noiseReduction')}</span></div>
            {sl('denoise.luma')}{sl('denoise.chroma')}
            <p className="op-hint">{t('detailHint')}</p>
          </Section>
          <Section id="geometry" title={t('sec.geometry')} open={!!open.geometry} toggle={toggle} changed={groups.has('geometry')}>
            <div className="op-row-btns">
              <button type="button" className="ou-btn op-small" onClick={() => rotate(-90)}>{t('rotateLeft')}</button>
              <button type="button" className="ou-btn op-small" onClick={() => rotate(90)}>{t('rotateRight')}</button>
              <button type="button" className="ou-btn op-small" aria-pressed={edit.flip} onClick={() => { const next = { ...edit, flip: !edit.flip }; setEdit(next); void commit(next, 'flip'); }}>{t('flip')}</button>
            </div>
            {sl('angle')}
            <div className="op-crop-grid">
              <label>{t('aspect')}<select className="ou-select" value={aspect} onChange={(e) => setAspectAndFit(e.target.value)} aria-label={t('aspect')}>
                {['free', 'original', '1:1', '3:2', '4:3', '16:9', '5:4'].map((a) => <option key={a} value={a}>{a === 'free' ? t('aspectFree') : a === 'original' ? t('aspectOriginal') : a}</option>)}
              </select></label>
              {(['x', 'y', 'w', 'h'] as const).map((k) => (
                <label key={k}>{t(`crop.${k}` as Key)}<input className="ou-input op-mini" aria-label={t(`crop.${k}` as Key)} defaultValue={fmtNumber(edit.crop[k] * 100, locale, 0, 1)} key={`${k}-${edit.crop[k]}`}
                  onBlur={(e) => {
                    const n = Number(e.target.value.replace(',', '.')) / 100;
                    if (!Number.isFinite(n)) return;
                    const c = { ...edit.crop, [k]: clamp(n, k === 'w' || k === 'h' ? 0.01 : 0, 1) };
                    c.w = Math.min(c.w, 1 - c.x); c.h = Math.min(c.h, 1 - c.y);
                    setCrop(c, true);
                  }} onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); }} /><span className="op-muted">%</span></label>
              ))}
            </div>
            <button type="button" className="ou-btn op-small" onClick={() => setCrop({ x: 0, y: 0, w: 1, h: 1 }, true)}>{t('resetCrop')}</button>
          </Section>
          <Section id="lens" title={t('sec.lens')} open={!!open.lens} toggle={toggle} changed={groups.has('lens')}>
            {sl('lens.distortion')}{sl('lens.vignetting')}{sl('lens.ca_red')}{sl('lens.ca_blue')}
            <p className="op-hint">{t('lensHint')}</p>
          </Section>
          <Section id="effects" title={t('sec.effects')} open={!!open.effects} toggle={toggle} changed={groups.has('vignette')}>
            {sl('vignette.amount')}{sl('vignette.midpoint')}{sl('vignette.feather')}
          </Section>
        </div>
      </aside>
    </div>
  );
}

export function histLabel(l: string, t: Tr) {
  if (l.startsWith('preset:')) return t('hist.preset', { n: l.slice(7) });
  const k = `hist.${l}` as Key;
  const c = `ctl.${l}` as Key;
  const s = t(k);
  if (s !== k) return s;
  const s2 = t(c);
  return s2 !== c ? s2 : l;
}

function ClipOverlay({ url }: { url: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const im = new Image();
    im.onload = () => {
      const c = ref.current;
      if (!c) return;
      c.width = im.naturalWidth;
      c.height = im.naturalHeight;
      const ctx = c.getContext('2d');
      if (!ctx) return;
      ctx.drawImage(im, 0, 0);
      const d = ctx.getImageData(0, 0, c.width, c.height);
      markClipping(d);
      ctx.putImageData(d, 0, 0);
    };
    im.src = url;
  }, [url]);
  return <canvas ref={ref} className="op-clipcanvas" data-testid="clip-overlay" />;
}

function CropOverlay({ crop, ratio, fw, fh, onChange, t }: { crop: Edit['crop']; ratio: number | null; fw: number; fh: number; onChange: (c: Edit['crop'], done?: boolean) => void; t: Tr }) {
  const ref = useRef<HTMLDivElement>(null);
  const drag = useRef<{ kind: string; sx: number; sy: number; c: Edit['crop'] } | null>(null);
  const last = useRef(crop);
  last.current = crop;
  const down = (kind: string) => (e: React.PointerEvent) => {
    e.preventDefault();
    e.stopPropagation();
    drag.current = { kind, sx: e.clientX, sy: e.clientY, c: { ...crop } };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  };
  const move = (e: React.PointerEvent) => {
    const d = drag.current;
    const r = ref.current?.getBoundingClientRect();
    if (!d || !r) return;
    const dx = (e.clientX - d.sx) / r.width;
    const dy = (e.clientY - d.sy) / r.height;
    let { x, y, w, h } = d.c;
    if (d.kind === 'move') {
      x = clamp(x + dx, 0, 1 - w);
      y = clamp(y + dy, 0, 1 - h);
    } else {
      if (d.kind.includes('w')) { const nx = clamp(x + dx, 0, x + w - 0.02); w += x - nx; x = nx; }
      if (d.kind.includes('e')) w = clamp(w + dx, 0.02, 1 - x);
      if (d.kind.includes('n')) { const ny = clamp(y + dy, 0, y + h - 0.02); h += y - ny; y = ny; }
      if (d.kind.includes('s')) h = clamp(h + dy, 0.02, 1 - y);
      if (ratio) {
        const want = (w * fw) / ratio / fh;
        if (d.kind.includes('n')) y = y + h - want;
        h = want;
        if (y < 0 || y + h > 1) { h = clamp(h, 0.02, d.kind.includes('n') ? d.c.y + d.c.h : 1 - y); y = d.kind.includes('n') ? d.c.y + d.c.h - h : y; w = (h * fh * ratio) / fw; }
      }
    }
    onChange({ x, y, w, h });
  };
  const up = () => { if (drag.current) { drag.current = null; onChange(last.current, true); } };
  const s = { left: `${crop.x * 100}%`, top: `${crop.y * 100}%`, width: `${crop.w * 100}%`, height: `${crop.h * 100}%` };
  return (
    <div className="op-crop" ref={ref} onPointerMove={move} onPointerUp={up} data-testid="crop-overlay">
      <div className="op-crop-box" style={s} onPointerDown={down('move')} aria-label={t('cropTool')}>
        <i className="op-third op-v1" /><i className="op-third op-v2" /><i className="op-third op-h1" /><i className="op-third op-h2" />
        {['nw', 'ne', 'sw', 'se', 'n', 's', 'e', 'w'].map((k) => <span key={k} className={`op-handle op-${k}`} onPointerDown={down(k)} data-handle={k} />)}
      </div>
    </div>
  );
}
