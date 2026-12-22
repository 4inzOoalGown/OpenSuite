import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { fmtDay, naturalCmp, nextSort, parseDay, parseNumber, windowRows, type Locale, type Sort } from './model';

export interface EditSpec<R> {
  kind: 'text' | 'number' | 'select';
  options?: { value: string; label: string }[];
  optionsFor?: (r: R) => { value: string; label: string }[];
  value: (r: R) => string;
  commit: (r: R, v: string) => void;
}

export interface Col<R> {
  key: string;
  label: string;
  width?: number;
  num?: boolean;
  get: (r: R) => string | number | null;
  render?: (r: R) => ReactNode;
  title?: (r: R) => string | undefined;
  edit?: EditSpec<R>;
  sortable?: boolean;
}

interface Props<R> {
  rows: R[];
  cols: Col<R>[];
  rowKey: (r: R) => string;
  label: string;
  className?: string;
  selected?: string | null;
  onSelect?: (r: R) => void;
  onActivate?: (r: R) => void;
  onContextMenu?: (r: R, e: React.MouseEvent) => void;
  onKeyDown?: (e: React.KeyboardEvent) => boolean;
  rowClass?: (r: R) => string | undefined;
  sort?: Sort;
  firstSort?: null;
  onSort?: (s: Sort) => void;
  empty?: ReactNode;
  invalidNumber?: string;
}

const ROW = 28;

export function Editor<R>({ spec, row, onDone, invalidNumber }: { spec: EditSpec<R>; row: R; onDone: (move?: number) => void; invalidNumber?: string }) {
  const [v, setV] = useState(() => spec.value(row));
  const [bad, setBad] = useState(false);
  const done = useRef(false);
  const commit = (move?: number) => {
    if (done.current) return;
    if (spec.kind === 'number' && v.trim() && parseNumber(v) == null) { setBad(true); return; }
    done.current = true;
    if (v !== spec.value(row)) spec.commit(row, spec.kind === 'number' && v.trim() ? String(parseNumber(v)) : v);
    onDone(move);
  };
  const cancel = () => { done.current = true; onDone(); };
  const keys = (e: React.KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === 'Enter') { e.preventDefault(); commit(); }
    else if (e.key === 'Escape') { e.preventDefault(); cancel(); }
    else if (e.key === 'Tab') { e.preventDefault(); commit(e.shiftKey ? -1 : 1); }
  };
  if (spec.kind === 'select') {
    return (
      <select className="ou-select oc-cell-edit" autoFocus value={v} onChange={(e) => setV(e.target.value)} onBlur={() => commit()} onKeyDown={keys}>
        {(spec.optionsFor?.(row) ?? spec.options)?.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
      </select>
    );
  }
  return (
    <input className={`ou-input oc-cell-edit${bad ? ' oc-bad' : ''}`} autoFocus value={v} spellCheck={false} aria-invalid={bad} title={bad ? invalidNumber : undefined}
      onFocus={(e) => e.target.select()} onChange={(e) => { setV(e.target.value); setBad(false); }} onBlur={() => commit()} onKeyDown={keys} />
  );
}

export function DataTable<R>(p: Props<R>) {
  const wrap = useRef<HTMLDivElement>(null);
  const [scroll, setScroll] = useState(0);
  const [height, setHeight] = useState(600);
  const [own, setOwn] = useState<Sort>({ key: p.firstSort === null ? '' : p.cols[0]?.key ?? '', dir: 1 });
  const [edit, setEdit] = useState<{ row: string; col: string } | null>(null);
  const sort = p.sort ?? own;
  const setSort = p.onSort ?? setOwn;

  useLayoutEffect(() => {
    const el = wrap.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setHeight(el.clientHeight));
    ro.observe(el);
    setHeight(el.clientHeight);
    return () => ro.disconnect();
  }, []);

  let rows = p.rows;
  if (!p.sort) {
    const col = p.cols.find((c) => c.key === sort.key);
    if (col) {
      rows = [...rows].sort((a, b) => {
        const x = col.get(a);
        const y = col.get(b);
        const o = typeof x === 'number' && typeof y === 'number' ? x - y : naturalCmp(String(x ?? ''), String(y ?? ''));
        return o * sort.dir;
      });
    }
  }
  const w = windowRows(scroll, height - ROW, ROW, rows.length);
  const selIndex = p.selected ? rows.findIndex((r) => p.rowKey(r) === p.selected) : -1;

  useEffect(() => {
    const el = wrap.current;
    if (!el || selIndex < 0) return;
    const top = selIndex * ROW;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + ROW > el.scrollTop + el.clientHeight - ROW) el.scrollTop = top + 2 * ROW - el.clientHeight;
  }, [selIndex]);

  const editable = p.cols.filter((c) => c.edit);
  const startEdit = (r: R, col?: string) => {
    const c = col ?? editable[0]?.key;
    if (c) setEdit({ row: p.rowKey(r), col: c });
  };
  const onKey = (e: React.KeyboardEvent) => {
    if (p.onKeyDown?.(e)) return;
    if (!rows.length) return;
    if (e.key === 'F2' && selIndex >= 0) { e.preventDefault(); startEdit(rows[selIndex]); return; }
    if (e.key === 'Enter' && selIndex >= 0) { e.preventDefault(); if (p.onActivate) p.onActivate(rows[selIndex]); else startEdit(rows[selIndex]); return; }
    const page = Math.max(1, Math.floor(height / ROW) - 2);
    const d: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page };
    let n = -1;
    if (e.key in d) n = Math.max(0, Math.min(rows.length - 1, (selIndex < 0 ? -1 : selIndex) + d[e.key]));
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = rows.length - 1;
    if (n >= 0) { e.preventDefault(); p.onSelect?.(rows[n]); }
  };

  return (
    <div className={`ou-panel-body oc-tablewrap ${p.className ?? ''}`} ref={wrap} tabIndex={0} aria-label={p.label} onScroll={(e) => setScroll(e.currentTarget.scrollTop)} onKeyDown={onKey}>
      <table className="ou-table oc-table" aria-rowcount={rows.length + 1} style={{ minWidth: p.cols.reduce((n, c) => n + (c.width ?? 160), 0) }}>
        <colgroup>{p.cols.map((c) => <col key={c.key} style={c.width ? { width: c.width } : undefined} />)}</colgroup>
        <thead>
          <tr>
            {p.cols.map((c) => (
              <th key={c.key} className={c.num ? 'ou-num' : undefined} aria-sort={c.sortable === false ? undefined : sort.key === c.key ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'}
                onClick={() => c.sortable !== false && setSort(nextSort(sort, c.key))}>{c.label}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {w.top > 0 && <tr className="oc-spacer" aria-hidden="true"><td colSpan={p.cols.length} style={{ height: w.top }} /></tr>}
          {rows.slice(w.start, w.end).map((r) => {
            const k = p.rowKey(r);
            return (
              <tr key={k} data-key={k} aria-selected={k === p.selected} className={p.rowClass?.(r)} onClick={() => p.onSelect?.(r)}
                onDoubleClick={(e) => { const col = (e.target as HTMLElement).closest('td')?.dataset.col; const c = p.cols.find((x) => x.key === col); if (c?.edit) startEdit(r, c.key); else p.onActivate?.(r); }}
                onContextMenu={(e) => { if (p.onContextMenu) { e.preventDefault(); p.onSelect?.(r); p.onContextMenu(r, e); } }}>
                {p.cols.map((c) => {
                  const editing = edit && edit.row === k && edit.col === c.key && c.edit;
                  const v = c.get(r);
                  return (
                    <td key={c.key} data-col={c.key} className={[c.num ? 'ou-num' : '', editing ? 'oc-editing' : ''].join(' ').trim() || undefined} title={c.title?.(r) ?? (typeof v === 'string' ? v : undefined)}>
                      {editing ? (
                        <Editor spec={c.edit!} row={r} invalidNumber={p.invalidNumber} onDone={(move) => {
                          if (move) {
                            const i = editable.findIndex((x) => x.key === c.key) + move;
                            if (i >= 0 && i < editable.length) { setEdit({ row: k, col: editable[i].key }); return; }
                          }
                          setEdit(null);
                          wrap.current?.focus();
                        }} />
                      ) : c.render ? c.render(r) : v ?? ''}
                    </td>
                  );
                })}
              </tr>
            );
          })}
          {w.bottom > 0 && <tr className="oc-spacer" aria-hidden="true"><td colSpan={p.cols.length} style={{ height: w.bottom }} /></tr>}
        </tbody>
      </table>
      {!rows.length && p.empty}
    </div>
  );
}

export function TextField({ value, onCommit, label, mono, placeholder, disabled }: { value: string; onCommit: (v: string) => void; label: string; mono?: boolean; placeholder?: string; disabled?: boolean }) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  const commit = () => { if (v !== value) onCommit(v); };
  return (
    <input className={`ou-input${mono ? ' ou-mono' : ''}`} aria-label={label} value={v} placeholder={placeholder} disabled={disabled} spellCheck={false}
      onChange={(e) => setV(e.target.value)} onBlur={commit}
      onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); commit(); } if (e.key === 'Escape') { setV(value); } }} />
  );
}

export function DateField({ value, onCommit, label, placeholder, invalid, locale, live }: { value: string; onCommit: (v: string) => void; label: string; placeholder: string; invalid: string; locale: Locale; live?: boolean }) {
  const show = fmtDay(value, locale);
  const [v, setV] = useState(show);
  const [bad, setBad] = useState(false);
  useEffect(() => { setV(show); setBad(false); }, [show]);
  const commit = () => {
    if (v === show) return;
    const d = parseDay(v);
    if (d == null) { setBad(true); return; }
    if (d === value) setV(show); else onCommit(d);
  };
  return (
    <input className={`ou-input oc-date${bad ? ' oc-bad' : ''}`} aria-label={label} aria-invalid={bad} title={bad ? invalid : undefined} value={v} placeholder={placeholder} spellCheck={false}
      onChange={(e) => { setV(e.target.value); setBad(false); if (live && parseDay(e.target.value)) onCommit(parseDay(e.target.value)!); }} onBlur={commit}
      onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); commit(); } if (e.key === 'Escape') { setV(show); setBad(false); } }} />
  );
}

export function NumField({ value, onCommit, label, unit, allowEmpty, invalid }: { value: number | null; onCommit: (v: number | null) => void; label: string; unit?: string; allowEmpty?: boolean; invalid: string }) {
  const show = value == null ? '' : String(value);
  const [v, setV] = useState(show);
  const [bad, setBad] = useState(false);
  useEffect(() => { setV(show); setBad(false); }, [show]);
  const commit = () => {
    if (v === show) return;
    if (!v.trim() && allowEmpty) { onCommit(null); return; }
    const n = parseNumber(v);
    if (n == null) { setBad(true); return; }
    onCommit(n);
  };
  return (
    <>
      <input className={`ou-input oc-numin${bad ? ' oc-bad' : ''}`} aria-label={label} aria-invalid={bad} title={bad ? invalid : undefined} value={v} inputMode="decimal" spellCheck={false}
        onChange={(e) => { setV(e.target.value); setBad(false); }} onBlur={commit}
        onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); commit(); } if (e.key === 'Escape') { setV(show); setBad(false); } }} />
      {unit && <span className="ou-unit">{unit}</span>}
    </>
  );
}
