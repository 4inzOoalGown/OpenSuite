import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { niceMax, sortBy, timeScale, yearTicks, type Pt, type SortDir } from './model';

export interface MenuItem { label?: string; onClick?: () => void; disabled?: boolean; kbd?: string; checked?: boolean; sep?: boolean; id?: string }
export interface Menu { label: string; items: MenuItem[] }

export function MenuList({ items, x, y, onClose, label }: { items: MenuItem[]; x: number; y: number; onClose: () => void; label: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ x, y });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    setPos({ x: Math.max(4, Math.min(x, window.innerWidth - r.width - 4)), y: Math.max(4, Math.min(y, window.innerHeight - r.height - 4)) });
    (el.querySelector('[role="menuitem"]:not([aria-disabled="true"])') as HTMLElement | null)?.focus();
  }, [x, y]);
  useEffect(() => {
    const down = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) onClose(); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.stopPropagation(); onClose(); } };
    document.addEventListener('mousedown', down, true);
    document.addEventListener('keydown', key, true);
    return () => { document.removeEventListener('mousedown', down, true); document.removeEventListener('keydown', key, true); };
  }, [onClose]);
  const onKey = (e: React.KeyboardEvent) => {
    const all = [...(ref.current?.querySelectorAll<HTMLElement>('[role="menuitem"]:not([aria-disabled="true"])') ?? [])];
    const i = all.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') { e.preventDefault(); all[(i + 1) % all.length]?.focus(); }
    if (e.key === 'ArrowUp') { e.preventDefault(); all[(i - 1 + all.length) % all.length]?.focus(); }
  };
  return (
    <div className="ou-menu" role="menu" aria-label={label} ref={ref} style={{ left: pos.x, top: pos.y }} onKeyDown={onKey}>
      {items.map((it, i) => it.sep ? <hr key={i} /> : (
        <button key={i} role="menuitem" data-id={it.id} aria-disabled={it.disabled || undefined} tabIndex={-1}
          onClick={() => { if (it.disabled) return; onClose(); it.onClick?.(); }}>
          <span className="og-check">{it.checked ? '✓' : ''}</span>
          <span>{it.label}</span>
          {it.kbd && <kbd>{it.kbd}</kbd>}
        </button>
      ))}
    </div>
  );
}

export function Menubar({ menus }: { menus: Menu[] }) {
  const [open, setOpen] = useState<number | null>(null);
  const [at, setAt] = useState({ x: 0, y: 0 });
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const show = (i: number) => {
    const r = refs.current[i]?.getBoundingClientRect();
    if (r) setAt({ x: r.left, y: r.bottom + 2 });
    setOpen(i);
  };
  return (
    <div className="ou-menubar" role="menubar">
      {menus.map((m, i) => (
        <button key={m.label} ref={(el) => { refs.current[i] = el; }} aria-haspopup="menu" aria-expanded={open === i}
          onMouseDown={(e) => { e.preventDefault(); if (open === i) setOpen(null); else show(i); }}
          onMouseEnter={() => { if (open !== null && open !== i) show(i); }}
          onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ' || e.key === 'ArrowDown') { e.preventDefault(); show(i); } }}>
          {m.label}
        </button>
      ))}
      {open !== null && <MenuList items={menus[open].items} x={at.x} y={at.y} label={menus[open].label} onClose={() => setOpen(null)} />}
    </div>
  );
}

export interface Col<T> { key: string; label: string; num?: boolean; width?: number; render: (r: T) => ReactNode; sort?: (r: T) => string | number | null | undefined; title?: (r: T) => string }

export function DataTable<T extends { id: number }>(p: {
  cols: Col<T>[]; rows: T[]; sel: number | null; onSelect: (id: number) => void; onOpen?: (r: T) => void; onDelete?: (r: T) => void;
  onContext?: (r: T, x: number, y: number) => void; label: string; empty: string; className?: string; rowClass?: (r: T) => string; initialSort?: [string, SortDir];
}) {
  const [sort, setSort] = useState<[string, SortDir]>(p.initialSort ?? ['', 'asc']);
  const col = p.cols.find((c) => c.key === sort[0]);
  const rows = col?.sort ? sortBy(p.rows, col.sort, sort[1]) : p.rows;
  const wrap = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (p.sel == null) return;
    wrap.current?.querySelector(`tr[data-id="${p.sel}"]`)?.scrollIntoView({ block: 'nearest' });
  }, [p.sel]);
  const onKey = (e: React.KeyboardEvent) => {
    if (!rows.length) return;
    const i = rows.findIndex((r) => r.id === p.sel);
    if (e.key === 'ArrowDown') { e.preventDefault(); p.onSelect(rows[Math.min(rows.length - 1, i + 1)].id); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); p.onSelect(rows[Math.max(0, i < 0 ? 0 : i - 1)].id); }
    else if (e.key === 'Home') { e.preventDefault(); p.onSelect(rows[0].id); }
    else if (e.key === 'End') { e.preventDefault(); p.onSelect(rows[rows.length - 1].id); }
    else if (e.key === 'Enter' && i >= 0 && p.onOpen) { e.preventDefault(); p.onOpen(rows[i]); }
    else if (e.key === 'Delete' && i >= 0 && p.onDelete) { e.preventDefault(); p.onDelete(rows[i]); }
  };
  return (
    <div className={`ou-panel-body og-tablewrap ${p.className ?? ''}`} ref={wrap} tabIndex={0} onKeyDown={onKey} aria-label={p.label}>
      {!p.rows.length ? <div className="ou-empty og-empty-small"><span>{p.empty}</span></div> : (
        <table className="ou-table og-table" style={{ minWidth: p.cols.reduce((s, c) => s + (c.width ?? 160), 0) }}>
          <colgroup>{p.cols.map((c) => <col key={c.key} style={c.width ? { width: c.width } : undefined} />)}</colgroup>
          <thead>
            <tr>{p.cols.map((c) => (
              <th key={c.key} className={c.num ? 'ou-num' : undefined} aria-sort={c.sort ? (sort[0] === c.key ? (sort[1] === 'asc' ? 'ascending' : 'descending') : 'none') : undefined}
                onClick={() => c.sort && setSort(([k, d]) => [c.key, k === c.key && d === 'asc' ? 'desc' : 'asc'])}>{c.label}</th>
            ))}</tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.id} data-id={r.id} aria-selected={r.id === p.sel} className={p.rowClass?.(r)}
                onClick={() => p.onSelect(r.id)} onDoubleClick={() => p.onOpen?.(r)}
                onContextMenu={(e) => { if (!p.onContext) return; e.preventDefault(); p.onSelect(r.id); p.onContext(r, e.clientX, e.clientY); }}>
                {p.cols.map((c) => <td key={c.key} className={c.num ? 'ou-num' : undefined} title={c.title?.(r)}>{c.render(r)}</td>)}
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

export function Modal({ title, onClose, children, footer, className, id }: { title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; id: string }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
  }, []);
  return (
    <dialog className={`ou-dialog ${className ?? ''}`} ref={ref} onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }} aria-labelledby={`${id}-title`} data-dialog={id}>
      <header id={`${id}-title`}>{title}</header>
      <div className="ou-dialog-body">{children}</div>
      <footer>{footer}</footer>
    </dialog>
  );
}

function useWidth<T extends HTMLElement>(): [React.RefObject<T | null>, number] {
  const ref = useRef<T>(null);
  const [w, setW] = useState(600);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setW(Math.max(200, Math.floor(el.clientWidth))));
    ro.observe(el);
    setW(Math.max(200, Math.floor(el.clientWidth)));
    return () => ro.disconnect();
  }, []);
  return [ref, w];
}

export interface Series { key: string; label: string; color: string }

export function StackedBars({ labels, series, values, fmt, height = 220, label, desc }: { labels: string[]; series: Series[]; values: Record<string, number>[]; fmt: (v: number) => string; height?: number; label: string; desc?: string }) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const left = 64, bottom = 22, top = 8, right = 8;
  const totals = values.map((v) => series.reduce((s, x) => s + Math.max(0, v[x.key] ?? 0), 0));
  const max = niceMax(Math.max(0, ...totals));
  const ih = height - top - bottom, iw = w - left - right;
  const bw = iw / Math.max(1, labels.length);
  const ticks = [0, 0.25, 0.5, 0.75, 1];
  return (
    <div ref={ref} className="og-chart">
      <svg className="ou-chart" width={w} height={height} role="img" aria-label={label}>
        <title>{label}</title>{desc && <desc>{desc}</desc>}
        <g className="ou-grid">{ticks.map((t) => <line key={t} x1={left} x2={w - right} y1={top + ih * (1 - t)} y2={top + ih * (1 - t)} />)}</g>
        <g className="ou-axis">
          {ticks.map((t) => <text key={t} x={left - 6} y={top + ih * (1 - t) + 4} textAnchor="end">{fmt(max * t)}</text>)}
          {labels.map((l, i) => <text key={l} x={left + bw * i + bw / 2} y={height - 6} textAnchor="middle">{l}</text>)}
        </g>
        {values.map((v, i) => {
          let y = top + ih;
          return (
            <g key={i} data-total={totals[i]}>
              <title>{`${labels[i]}: ${fmt(totals[i])}`}</title>
              {series.map((s) => {
                const val = Math.max(0, v[s.key] ?? 0);
                if (!val) return null;
                const h = (val / max) * ih;
                y -= h;
                return <rect key={s.key} x={left + bw * i + bw * 0.18} y={y} width={bw * 0.64} height={h} fill={s.color} />;
              })}
            </g>
          );
        })}
      </svg>
      <div className="og-legend">{series.map((s) => <span key={s.key}><i style={{ background: s.color }} />{s.label}</span>)}</div>
    </div>
  );
}

export function Bars({ labels, values, fmt, height = 160, label, notes, desc }: { labels: string[]; values: (number | null)[]; fmt: (v: number) => string; height?: number; label: string; notes?: (string | null)[]; desc?: string }) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const left = 64, bottom = 22, top = 16, right = 8;
  const max = niceMax(Math.max(0, ...values.map((v) => v ?? 0)));
  const ih = height - top - bottom, iw = w - left - right;
  const bw = iw / Math.max(1, labels.length);
  return (
    <div ref={ref} className="og-chart">
      <svg className="ou-chart" width={w} height={height} role="img" aria-label={label}>
        <title>{label}</title>{desc && <desc>{desc}</desc>}
        <g className="ou-grid">{[0, 0.5, 1].map((t) => <line key={t} x1={left} x2={w - right} y1={top + ih * (1 - t)} y2={top + ih * (1 - t)} />)}</g>
        <g className="ou-axis">
          {[0, 0.5, 1].map((t) => <text key={t} x={left - 6} y={top + ih * (1 - t) + 4} textAnchor="end">{fmt(max * t)}</text>)}
          {labels.map((l, i) => <text key={l} x={left + bw * i + bw / 2} y={height - 6} textAnchor="middle">{l}</text>)}
        </g>
        {values.map((v, i) => v == null ? (
          <text key={i} className="og-na" x={left + bw * i + bw / 2} y={top + ih - 4} textAnchor="middle">–</text>
        ) : (
          <g key={i}>
            <title>{`${labels[i]}: ${fmt(v)}${notes?.[i] ? ` (${notes[i]})` : ''}`}</title>
            <rect className="ou-bar" x={left + bw * i + bw * 0.25} y={top + ih - (v / max) * ih} width={bw * 0.5} height={(v / max) * ih} opacity={notes?.[i] ? 0.55 : 1} />
            <text className="og-barval" x={left + bw * i + bw / 2} y={top + ih - (v / max) * ih - 3} textAnchor="middle">{fmt(v)}</text>
          </g>
        ))}
      </svg>
    </div>
  );
}

export function LineChart({ points, fmt, fmtX, fmtTick, height = 170, label, desc, avg, avgLabel, testId, zero }: {
  points: Pt[]; fmt: (v: number) => string; fmtX: (x: string) => string; fmtTick: (x: string) => string; height?: number; label: string; desc?: string;
  avg?: number | null; avgLabel?: string; testId?: string; zero?: boolean;
}) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const left = 56, bottom = 22, top = 12, right = 14;
  const ys = points.map((p) => p.y).concat(avg != null ? [avg] : []);
  const lo = zero ? 0 : Math.max(0, Math.floor(Math.min(...ys) * 0.85));
  const hi = niceMax(Math.max(...ys) * 1.08);
  const ih = height - top - bottom, iw = w - left - right;
  const sx = timeScale(points.map((p) => p.x));
  const x = (d: string) => left + sx(d) * iw;
  const y = (v: number) => top + ih - ((v - lo) / Math.max(1e-9, hi - lo)) * ih;
  const ticks = yearTicks(points.map((p) => p.x));
  const solid = points.filter((p) => !p.dim);
  return (
    <div ref={ref} className="og-chart" data-testid={testId}>
      <svg className="ou-chart" width={w} height={height} role="img" aria-label={label}>
        <title>{label}</title>{desc && <desc>{desc}</desc>}
        <g className="ou-grid">{[0, 0.5, 1].map((t) => <line key={t} x1={left} x2={w - right} y1={top + ih * (1 - t)} y2={top + ih * (1 - t)} />)}</g>
        <g className="ou-axis">
          {[0, 0.5, 1].map((t) => <text key={t} x={left - 6} y={top + ih * (1 - t) + 4} textAnchor="end">{fmt(lo + (hi - lo) * t)}</text>)}
          {ticks.map((d) => <text key={d} x={x(d)} y={height - 6} textAnchor="middle">{fmtTick(d)}</text>)}
        </g>
        {ticks.map((d) => <line key={d} className="og-vtick" x1={x(d)} x2={x(d)} y1={top} y2={top + ih} />)}
        {avg != null && <g className="og-avg"><line x1={left} x2={w - right} y1={y(avg)} y2={y(avg)} /><text x={w - right} y={y(avg) - 4} textAnchor="end">{avgLabel ?? fmt(avg)}</text></g>}
        {points.length > 1 && <polyline className="ou-series og-dim-line" points={points.map((p) => `${x(p.x)},${y(p.y)}`).join(' ')} />}
        {solid.length > 1 && <polyline className="ou-series" points={solid.map((p) => `${x(p.x)},${y(p.y)}`).join(' ')} />}
        {points.map((p, i) => <circle key={i} cx={x(p.x)} cy={y(p.y)} r={p.dim ? 2 : 2.8} className={p.dim ? 'og-pt-dim' : 'og-pt'}><title>{`${fmtX(p.x)}: ${fmt(p.y)}`}</title></circle>)}
      </svg>
    </div>
  );
}

export function DataDetails({ summary, head, rows, testId }: { summary: string; head: { label: string; num?: boolean }[]; rows: ReactNode[][]; testId?: string }) {
  return (
    <details className="og-data" data-testid={testId}>
      <summary>{summary}</summary>
      <div className="og-data-wrap">
        <table className="ou-table og-table og-data-table">
          <thead><tr>{head.map((h) => <th key={h.label} className={h.num ? 'ou-num' : undefined} scope="col">{h.label}</th>)}</tr></thead>
          <tbody>{rows.map((r, i) => <tr key={i}>{r.map((c, j) => <td key={j} className={head[j]?.num ? 'ou-num' : undefined}>{c}</td>)}</tr>)}</tbody>
        </table>
      </div>
    </details>
  );
}
