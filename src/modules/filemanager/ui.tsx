// OpenFile: Dialoge, virtuelle Liste, kleine Bausteine
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { I as Icon } from './icons';

export function Modal({ title, onClose, children, wide, foot, className }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean | 'xl'; foot?: ReactNode; className?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    const first = ref.current?.querySelector<HTMLElement>('[autofocus],input,select,textarea,button.pri,button');
    first?.focus();
    return () => prev?.focus?.();
  }, []);
  return (
    <div className="of-modal-bg" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={ref} role="dialog" aria-modal="true" aria-label={title} className={'of-modal card' + (wide === 'xl' ? ' xl' : wide ? ' wide' : '') + (className ? ' ' + className : '')}
        onKeyDown={(e) => {
          if (e.key === 'Escape') { e.stopPropagation(); onClose(); }
          if (e.key === 'Tab') {
            const f = Array.from(ref.current!.querySelectorAll<HTMLElement>('button:not(:disabled),input:not(:disabled),select,textarea,[tabindex="0"]'));
            if (!f.length) return;
            if (e.shiftKey && document.activeElement === f[0]) { e.preventDefault(); f[f.length - 1].focus(); }
            else if (!e.shiftKey && document.activeElement === f[f.length - 1]) { e.preventDefault(); f[0].focus(); }
          }
          e.stopPropagation();
        }}>
        <header><h2>{title}</h2><button className="btn ghost sm" onClick={onClose} aria-label="Schliessen" title="Schliessen (Esc)"><Icon name="x" /></button></header>
        <div className="of-modal-body">{children}</div>
        {foot && <footer>{foot}</footer>}
      </div>
    </div>
  );
}

type Ask = { kind: 'confirm' | 'prompt' | 'alert'; title: string; text?: ReactNode; value?: string; ok?: string; danger?: boolean; select?: [number, number]; validate?: (v: string) => string; resolve: (v: any) => void; id?: number };
let pushAsk: ((a: Ask) => void) | null = null, askSeq = 0;
export const confirmDlg = (title: string, text?: ReactNode, o: { ok?: string; danger?: boolean } = {}) => new Promise<boolean>((resolve) => pushAsk?.({ kind: 'confirm', title, text, resolve, ...o }));
export const promptDlg = (title: string, value = '', o: { text?: ReactNode; ok?: string; select?: [number, number]; validate?: (v: string) => string } = {}) => new Promise<string | null>((resolve) => pushAsk?.({ kind: 'prompt', title, value, resolve, ...o }));
export const alertDlg = (title: string, text?: ReactNode) => new Promise<void>((resolve) => pushAsk?.({ kind: 'alert', title, text, resolve }));

export function DialogHost() {
  const [q, setQ] = useState<Ask[]>([]);
  useEffect(() => { pushAsk = (a) => setQ((x) => [...x, { ...a, id: ++askSeq }]); return () => { pushAsk = null; }; }, []);
  const a = q[0];
  if (!a) return null;
  const done = (v: any) => { a.resolve(v); setQ((x) => x.slice(1)); };
  return <AskView key={a.id} a={a} done={done} />;
}

function AskView({ a, done }: { a: Ask; done: (v: any) => void }) {
  const [v, setV] = useState(a.value || '');
  const inp = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => { if (inp.current) { inp.current.focus(); const s = a.select || [0, v.length]; inp.current.setSelectionRange(s[0], s[1]); } }, []);
  const err = a.kind === 'prompt' && a.validate ? a.validate(v) : '';
  const ok = () => { if (a.kind === 'prompt') { if (!err && v.trim()) done(v); } else done(true); };
  const cancel = () => done(a.kind === 'prompt' ? null : a.kind === 'alert' ? undefined : false);
  return (
    <Modal title={a.title} onClose={cancel} foot={<>
      {a.kind !== 'alert' && <button className="btn" onClick={cancel}>Abbrechen</button>}
      <button className={'btn ' + (a.danger ? 'danger' : 'pri')} onClick={ok} disabled={a.kind === 'prompt' && (!!err || !v.trim())} autoFocus={a.kind !== 'prompt'}>{a.ok || 'OK'}</button>
    </>}>
      {a.text && <div className="of-text">{a.text}</div>}
      {a.kind === 'prompt' && <>
        <input ref={inp} className="of-input" value={v} onChange={(e) => setV(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') ok(); }} aria-label={a.title} aria-invalid={!!err} />
        {err && <p className="bad of-small">{err}</p>}
      </>}
    </Modal>
  );
}

export function VirtualList<T>({ items, rowHeight, render, keyOf, onKeyDown, className, empty, focusIndex, label, onContextMenu, onBackground }: {
  items: T[]; rowHeight: number; render: (item: T, i: number) => ReactNode; keyOf: (item: T) => string; onKeyDown?: (e: React.KeyboardEvent) => void;
  className?: string; empty?: ReactNode; focusIndex?: number; label?: string; onContextMenu?: (e: React.MouseEvent) => void; onBackground?: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0);
  const [h, setH] = useState(600);
  useLayoutEffect(() => {
    const el = ref.current!;
    const ro = new ResizeObserver(() => setH(el.clientHeight));
    ro.observe(el); setH(el.clientHeight);
    return () => ro.disconnect();
  }, []);
  useEffect(() => {
    if (focusIndex == null || focusIndex < 0 || !ref.current) return;
    const el = ref.current, y = focusIndex * rowHeight;
    if (y < el.scrollTop) el.scrollTop = y;
    else if (y + rowHeight > el.scrollTop + el.clientHeight) el.scrollTop = y + rowHeight - el.clientHeight;
  }, [focusIndex, rowHeight]);
  const first = Math.max(0, Math.floor(top / rowHeight) - 8);
  const last = Math.min(items.length, Math.ceil((top + h) / rowHeight) + 8);
  const rows = [];
  for (let i = first; i < last; i++) rows.push(<div key={keyOf(items[i])} className="of-vrow" style={{ top: i * rowHeight, height: rowHeight }}>{render(items[i], i)}</div>);
  return (
    <div ref={ref} className={'of-vlist ' + (className || '')} tabIndex={0} role="listbox" aria-label={label} aria-multiselectable="true" onScroll={(e) => setTop((e.target as HTMLDivElement).scrollTop)} onKeyDown={onKeyDown}
      onContextMenu={onContextMenu} onMouseDown={(e) => { if (e.target === e.currentTarget || (e.target as HTMLElement).classList.contains('of-vspace')) onBackground?.(); }}>
      <div className="of-vspace" style={{ height: Math.max(items.length * rowHeight, 1) }}>{rows}</div>
      {!items.length && empty}
    </div>
  );
}

export function useWindow(count: number, rowH: number, over = 12) {
  const [el, setEl] = useState<HTMLDivElement | null>(null);
  const [top, setTop] = useState(0);
  const [h, setH] = useState(600);
  useLayoutEffect(() => {
    if (!el) return;
    const ro = new ResizeObserver(() => setH(el.clientHeight));
    ro.observe(el); setH(el.clientHeight);
    return () => ro.disconnect();
  }, [el]);
  const first = Math.max(0, Math.floor(top / rowH) - over), last = Math.min(count, Math.ceil((top + h) / rowH) + over);
  return { ref: setEl, onScroll: (e: React.UIEvent<HTMLElement>) => setTop(e.currentTarget.scrollTop), first, last, before: first * rowH, after: Math.max(0, count - last) * rowH };
}
export const PadRow = ({ h, cols }: { h: number; cols: number }) => (h > 0 ? <tr className="of-pad" aria-hidden="true"><td colSpan={cols} style={{ height: h, padding: 0, border: 0 }} /></tr> : null);

export interface MenuItem { label?: string; icon?: string; key?: string; run?: () => void; disabled?: boolean; danger?: boolean; sep?: boolean; sub?: MenuItem[] }
export function ContextMenu({ x, y, items, onClose }: { x: number; y: number; items: MenuItem[]; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ x, y });
  const [open, setOpen] = useState<number | null>(null);
  useLayoutEffect(() => {
    const r = ref.current!.getBoundingClientRect();
    setPos({ x: Math.min(x, innerWidth - r.width - 6), y: Math.min(y, innerHeight - r.height - 6) });
    ref.current!.querySelector<HTMLElement>('button:not(:disabled)')?.focus();
  }, []);
  useEffect(() => {
    const f = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) onClose(); };
    addEventListener('mousedown', f, true); addEventListener('blur', onClose);
    return () => { removeEventListener('mousedown', f, true); removeEventListener('blur', onClose); };
  }, []);
  const move = (e: React.KeyboardEvent) => {
    const bs = Array.from(ref.current!.querySelectorAll<HTMLButtonElement>(':scope > button:not(:disabled)'));
    const i = bs.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'ArrowDown') { e.preventDefault(); bs[(i + 1) % bs.length]?.focus(); }
    if (e.key === 'ArrowUp') { e.preventDefault(); bs[(i - 1 + bs.length) % bs.length]?.focus(); }
    if (e.key === 'Escape') { e.preventDefault(); onClose(); }
    if (e.key === 'ArrowRight' && i >= 0) { const k = Number((bs[i] as HTMLElement).dataset.i); if (items[k]?.sub) setOpen(k); }
    e.stopPropagation();
  };
  return (
    <div ref={ref} className="of-menu" role="menu" style={{ left: pos.x, top: pos.y }} onKeyDown={move} onContextMenu={(e) => e.preventDefault()}>
      {items.map((it, i) => it.sep ? <hr key={i} /> : (
        <button key={i} data-i={i} role="menuitem" className={(it.danger ? 'danger ' : '') + (it.sub ? 'has-sub' : '')} disabled={it.disabled} onMouseEnter={() => setOpen(it.sub ? i : null)}
          onClick={() => { if (it.sub) { setOpen(i); return; } onClose(); it.run?.(); }}>
          <span className="ic">{it.icon && <Icon name={it.icon} />}</span><span>{it.label}</span>{it.key && <kbd>{it.key}</kbd>}{it.sub && <span className="arr">›</span>}
          {it.sub && open === i && <div className="of-menu sub" role="menu">{it.sub.map((s, j) => <button key={j} role="menuitem" disabled={s.disabled} onClick={(e) => { e.stopPropagation(); onClose(); s.run?.(); }}><span className="ic">{s.icon && <Icon name={s.icon} />}</span><span>{s.label}</span></button>)}</div>}
        </button>
      ))}
    </div>
  );
}

export function Progress({ value }: { value: number }) {
  return <div className="prog" role="progressbar" aria-valuenow={value >= 0 ? Math.round(value * 100) : undefined}><div style={{ width: value >= 0 ? `${Math.max(2, value * 100)}%` : '100%', opacity: value >= 0 ? 1 : 0.35 }} /></div>;
}

export function Splitter({ onDrag, vertical }: { onDrag: (dx: number) => void; vertical?: boolean }) {
  return <div className={'of-split' + (vertical ? ' v' : '')} role="separator" aria-orientation={vertical ? 'horizontal' : 'vertical'} tabIndex={0}
    onKeyDown={(e) => { if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') onDrag(-20); if (e.key === 'ArrowRight' || e.key === 'ArrowDown') onDrag(20); }}
    onPointerDown={(e) => {
      const el = e.currentTarget; el.setPointerCapture(e.pointerId);
      let last = vertical ? e.clientY : e.clientX;
      const mv = (ev: PointerEvent) => { const c = vertical ? ev.clientY : ev.clientX; onDrag(c - last); last = c; };
      const up = () => { el.removeEventListener('pointermove', mv); el.removeEventListener('pointerup', up); };
      el.addEventListener('pointermove', mv); el.addEventListener('pointerup', up);
    }} />;
}
