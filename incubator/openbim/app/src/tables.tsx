import { useEffect, useMemo, useRef, useState } from 'react';
import { api, type ChangeKind, type Diff, type ModelEntry, type ModelSummary, type PropName, type Quantities, type QtyKey, type QtyRow, type QtySum, type Amount, type Room, type Rooms, type Tolerance } from './api';
import type { C } from './dialogs';
import type { Key } from './i18n';
import { catLabel, changeRows, filterChanges, filterRooms, roomSums, fmtCount, fmtLen, fmtMs, fmtNumber, parseNum, rowWindow, sharedGuids, type ChangeRow } from './model';
import { Props, Unavailable, type Sel } from './panels';
import { Icon } from './ui';

export const MEASURES = [{ k: 'length', unit: 'm' }, { k: 'area', unit: 'm²' }, { k: 'volume', unit: 'm³' }] as const;
const BASE: QtyKey[] = [{ k: 'storey' }, { k: 'category' }, { k: 'type' }, { k: 'material' }, { k: 'discipline' }, { k: 'model' }];

export interface QtyState { scope: string; by: string[] }
export interface QtyResult { q: Quantities; by: QtyKey[]; models: string[] }
export const qtyDefault: QtyState = { scope: '', by: [JSON.stringify(BASE[0]), JSON.stringify(BASE[1])] };

export const keyTitle = (t: C['t'], k: QtyKey) => (k.k === 'property' ? (k.set ? `${k.set}.${k.name}` : k.name) : t(`by.${k.k}` as Key));
export function keyValue(t: C['t'], k: QtyKey, v: string | null) {
  if (v === null) return t('notAssigned');
  return k.k === 'category' ? catLabel(v) : k.k === 'discipline' ? t(`disc.${v}` as Key) : v;
}

function useRows(n: number) {
  const ref = useRef<HTMLDivElement>(null);
  const [v, setV] = useState({ top: 0, h: 600, row: 28 });
  const read = () => {
    const e = ref.current;
    if (!e) return;
    const row = e.querySelector<HTMLElement>('tbody tr[data-i]')?.offsetHeight || v.row;
    setV((o) => (o.top === e.scrollTop && o.h === e.clientHeight && o.row === row ? o : { top: e.scrollTop, h: e.clientHeight, row }));
  };
  useEffect(() => {
    read();
    if (!ref.current || typeof ResizeObserver === 'undefined') return;
    const o = new ResizeObserver(read);
    o.observe(ref.current);
    return () => o.disconnect();
  }, [n > 0]);
  const reveal = (i: number) => {
    const e = ref.current;
    if (!e) return;
    const head = e.querySelector('thead')?.offsetHeight ?? 0, foot = e.querySelector('tfoot')?.offsetHeight ?? 0;
    const y = i * v.row;
    if (y < e.scrollTop) e.scrollTop = y;
    else if (y + v.row > e.scrollTop + e.clientHeight - head - foot) e.scrollTop = y + v.row - e.clientHeight + head + foot;
  };
  return { ref, onScroll: read, reveal, ...rowWindow(n, v.top, v.h, v.row) };
}
const Gap = ({ h, cols }: { h: number; cols: number }) => (h > 0 ? <tr aria-hidden="true" className="ob-gap"><td colSpan={cols} style={{ height: h }} /></tr> : null);

function QtyCell({ c, s }: { c: C; s: QtySum }) {
  if (!s.n) return <td className="ou-num ob-muted">–</td>;
  return (
    <td className="ou-num" title={c.t('qtyCell', { n: fmtCount(s.n, c.locale) })}>
      {fmtNumber(s.sum, c.locale, 2)}{s.openings > 0 && '*'}{' '}<span className="ob-qn">{fmtCount(s.n, c.locale)}</span>
    </td>
  );
}

export function QuantitiesPanel({ c, models, summaries, state, setState, result, setResult, sel, onRow, onExport }: {
  c: C; models: ModelEntry[]; summaries: Record<string, ModelSummary>; state: QtyState; setState: (s: QtyState) => void; result: QtyResult | null; setResult: (r: QtyResult | null) => void;
  sel: QtyRow | null; onRow: (r: QtyRow, by: QtyKey[]) => void; onExport: () => void;
}) {
  const { t, locale } = c;
  const [props, setProps] = useState<PropName[]>([]);
  const [busy, setBusy] = useState(false);
  const scope = models.some((m) => m.id === state.scope) ? state.scope : '';
  const ids = (scope ? [scope] : models.filter((m) => m.visible).map((m) => m.id)).filter((id) => summaries[id]);
  const stamp = models.filter((m) => ids.includes(m.id)).map((m) => `${m.id}:${m.name}:${m.discipline}`).join('|');
  const by = state.by.filter(Boolean).map((x) => JSON.parse(x) as QtyKey);
  useEffect(() => {
    if (!ids.length) { setResult(null); return; }
    let live = true;
    setBusy(true);
    api.quantities(ids, by).then((q) => { if (live) setResult({ q, by, models: ids }); }, (e) => { if (live) { setResult(null); c.fail(e); } }).finally(() => { if (live) setBusy(false); });
    return () => { live = false; };
  }, [stamp, state.by.join('|')]);
  useEffect(() => {
    if (!ids.length) { setProps([]); return; }
    let live = true;
    api.quantityProps(ids).then((p) => live && setProps(p), () => live && setProps([]));
    return () => { live = false; };
  }, [ids.join('|')]);
  const sets = useMemo(() => {
    const m = new Map<string, PropName[]>();
    for (const p of props) { const l = m.get(p.set); if (l) l.push(p); else m.set(p.set, [p]); }
    return [...m.entries()];
  }, [props]);
  const twice = useMemo(() => sharedGuids(ids.map((id) => summaries[id])), [stamp, summaries]);
  const rows = result?.q.rows ?? [];
  const w = useRows(rows.length);
  const setBy = (i: number, v: string) => { const l = [...state.by]; l[i] = v; setState({ ...state, by: l.filter((x, j) => x && l.indexOf(x) === j) }); };
  const onKey = (e: React.KeyboardEvent) => {
    if ((e.key !== 'ArrowDown' && e.key !== 'ArrowUp') || !rows.length || !result) return;
    e.preventDefault();
    const i = Math.max(0, Math.min(rows.length - 1, (sel ? rows.indexOf(sel) : -1) + (e.key === 'ArrowDown' ? 1 : -1)));
    w.reveal(i);
    onRow(rows[i], result.by);
  };
  const cols = (result?.by.length ?? 0) + 7;
  const total = result?.q.total;
  return (
    <div className="ob-tab" data-testid="quantities-panel">
      <div className="ob-tabbar">
        <select className="ou-select" aria-label={t('field.model')} value={scope} onChange={(e) => setState({ ...state, scope: e.target.value })} data-testid="qty-scope">
          <option value="">{t('visibleModels')}</option>{models.map((m) => <option key={m.id} value={m.id}>{m.name}</option>)}
        </select>
        {[0, 1, 2].filter((i) => i <= by.length).map((i) => {
          const cur = state.by[i] ?? '';
          const known = !cur || BASE.some((b) => JSON.stringify(b) === cur) || props.some((p) => JSON.stringify({ k: 'property', set: p.set, name: p.name }) === cur);
          return (
            <select key={i} className="ou-select" aria-label={t('groupByN', { n: i + 1 })} title={t('groupByN', { n: i + 1 })} value={cur} onChange={(e) => setBy(i, e.target.value)} data-testid={`qty-by-${i}`}>
              {(i > 0 || !cur) && <option value="">{t('noGroup')}</option>}
              {BASE.map((b) => <option key={b.k} value={JSON.stringify(b)}>{keyTitle(t, b)}</option>)}
              {!known && <option value={cur}>{keyTitle(t, by[i])}</option>}
              {sets.map(([set, l]) => <optgroup key={set} label={set || t('noSet')}>{l.map((p) => <option key={p.name} value={JSON.stringify({ k: 'property', set: p.set, name: p.name })}>{p.name}</option>)}</optgroup>)}
            </select>
          );
        })}
        <button className="ou-btn" disabled={!result || busy} onClick={onExport} data-testid="qty-export"><Icon name="download" />{t('export')}</button>
        {busy && <span className="ou-spinner" data-testid="qty-busy" />}
      </div>
      {twice > 0 && <div className="ob-summary"><span className="ob-warn" title={t('countedTwiceHelp')} data-testid="qty-twice">{t('countedTwice', { n: fmtCount(twice, locale) })}</span></div>}
      <div className="ob-tablewrap" tabIndex={0} ref={w.ref} onScroll={w.onScroll} onKeyDown={onKey} aria-label={t('quantities')}>
        {!result || !total ? <div className="ou-empty">{busy ? <span className="ou-spinner" /> : <><Icon name="box" /><b>{t('qtyNoModel')}</b></>}</div> : (
          <table className="ou-table ob-qty" aria-rowcount={rows.length}>
            <colgroup>{result.by.map((_, i) => <col key={i} />)}<col className="ob-c-cnt" />{MEASURES.map((m) => [<col key={`${m.k}f`} className="ob-c-q" />, <col key={`${m.k}c`} className="ob-c-q" />])}</colgroup>
            <thead>
              <tr>{result.by.map((k, i) => <th key={i} rowSpan={2} title={keyTitle(t, k)}>{keyTitle(t, k)}</th>)}<th rowSpan={2} className="ou-num">{t('col.number')}</th>{MEASURES.map((m) => <th key={m.k} colSpan={2} className="ob-qh">{t(`m.${m.k}` as Key)} [{m.unit}]</th>)}</tr>
              <tr>{MEASURES.map((m) => [<th key={`${m.k}f`} className="ou-num ob-th2">{t('fromFile')}</th>, <th key={`${m.k}c`} className="ou-num ob-th2">{t('calculated')}</th>])}</tr>
            </thead>
            <tbody>
              <Gap h={w.before} cols={cols} />
              {rows.slice(w.from, w.to).map((r, j) => (
                <tr key={w.from + j} data-i={w.from + j} data-qty={r.key.join('|')} aria-selected={r === sel} onClick={() => onRow(r, result.by)}>
                  {r.key.map((v, i) => <td key={i} className={v === null ? 'ob-na' : ''} title={keyValue(t, result.by[i], v)}>{keyValue(t, result.by[i], v)}</td>)}
                  <td className="ou-num">{fmtCount(r.count, locale)}</td>
                  {r.measures.map((m, i) => [<QtyCell key={`${i}f`} c={c} s={m.file} />, <QtyCell key={`${i}c`} c={c} s={m.calculated} />])}
                </tr>
              ))}
              <Gap h={w.after} cols={cols} />
            </tbody>
            <tfoot>
              <tr data-testid="qty-total" onClick={() => onRow(total, result.by)} aria-selected={total === sel}>
                <td colSpan={result.by.length}>{t('total')}</td><td className="ou-num">{fmtCount(total.count, locale)}</td>
                {total.measures.map((m, i) => [<QtyCell key={`${i}f`} c={c} s={m.file} />, <QtyCell key={`${i}c`} c={c} s={m.calculated} />])}
              </tr>
            </tfoot>
          </table>
        )}
      </div>
      {result && <p className="ob-note" data-testid="qty-note">{t('qtyNote')}{result.q.assemblies > 0 && ` ${t('qtyAssemblies', { n: fmtCount(result.q.assemblies, locale) })}`}</p>}
    </div>
  );
}

export function QuantityInspector({ c, row, by, total }: { c: C; row: QtyRow; by: QtyKey[]; total: boolean }) {
  const { t, locale } = c;
  const part = (s: QtySum, unit: string, calc: boolean) => (!s.n ? <Unavailable text={t('noValues')} /> : (
    <span>
      <b>{fmtNumber(s.sum, locale, 3)} {unit}</b> · {t('elementsN', { n: fmtCount(s.n, locale) })}
      {Object.entries(s.basis).map(([b, p]) => <span key={b} className="ob-basis">{calc ? t(`basis.${b}` as Key) : b}: {fmtNumber(p.sum, locale, 3)} {unit} ({fmtCount(p.n, locale)})</span>)}
      {s.openings > 0 && <span className="ob-basis ob-warn">{t('openingsN', { n: fmtCount(s.openings, locale) })}</span>}
    </span>
  ));
  return (
    <div className="ob-insp" data-testid="qty-inspector">
      <div className="ob-ihead"><b>{total ? t('total') : row.key.map((v, i) => keyValue(t, by[i], v)).join(' · ')}</b></div>
      <Props rows={[...(total ? [] : by.map((k, i) => [keyTitle(t, k), keyValue(t, k, row.key[i])] as [string, React.ReactNode])), [t('col.number'), fmtCount(row.count, locale)]]} />
      {MEASURES.map((m, i) => {
        const x = row.measures[i];
        return (
          <div key={m.k}>
            <h4>{t(`m.${m.k}` as Key)}</h4>
            <Props rows={[
              [t('fromFile'), part(x.file, m.unit, false)], [t('calculated'), part(x.calculated, m.unit, true)],
              ...(Object.keys(x.missing).length ? [[t('withoutValue'), <span>{Object.entries(x.missing).map(([r, n]) => <span key={r} className="ob-basis">{t(`why.${r}` as Key)}: {fmtCount(n, locale)}</span>)}</span>] as [string, React.ReactNode]] : []),
            ]} />
          </div>
        );
      })}
      {row.conflicts > 0 && <p className="ob-side-note ob-warn">{t('qtyConflicts', { n: fmtCount(row.conflicts, locale) })}</p>}
      <p className="ob-side-note">{t('qtyHelp')}</p>
    </div>
  );
}

export interface RoomState { scope: string; storey: string; q: string }
export const roomDefault: RoomState = { scope: '', storey: '', q: '' };
export const roomKey = (r: Room) => `${r.model}#${r.index}`;
export const roomTitle = (r: Room) => [r.number, r.name].filter(Boolean).join(' ') || r.guid;

export function RoomsPanel({ c, models, summaries, state, setState, sel, onRow, onExport }: {
  c: C; models: ModelEntry[]; summaries: Record<string, ModelSummary>; state: RoomState; setState: (s: RoomState) => void; sel: string; onRow: (r: Room) => void;
  onExport: (models: string[], only: [string, number][] | null) => void;
}) {
  const { t, locale } = c;
  const [res, setRes] = useState<Rooms | null>(null);
  const [busy, setBusy] = useState(false);
  const scope = models.some((m) => m.id === state.scope) ? state.scope : '';
  const ids = (scope ? [scope] : models.filter((m) => m.visible).map((m) => m.id)).filter((id) => summaries[id]);
  useEffect(() => {
    if (!ids.length) { setRes(null); return; }
    let live = true;
    setBusy(true);
    api.rooms(ids).then((r) => { if (live) setRes(r); }, (e) => { if (live) { setRes(null); c.fail(e); } }).finally(() => { if (live) setBusy(false); });
    return () => { live = false; };
  }, [ids.join('|')]);
  const all = res?.rooms ?? [];
  const storeys = useMemo(() => [...new Set(all.map((r) => r.storey))], [all]);
  const storey = state.storey && storeys.includes(state.storey.slice(1)) ? state.storey : '';
  const rows = useMemo(() => filterRooms(all, storey ? storey.slice(1) : null, state.q), [all, storey, state.q]);
  const w = useRows(rows.length);
  const wholes = rows.filter((r) => r.whole).length;
  const onKey = (e: React.KeyboardEvent) => {
    if ((e.key !== 'ArrowDown' && e.key !== 'ArrowUp') || !rows.length) return;
    e.preventDefault();
    const i = Math.max(0, Math.min(rows.length - 1, rows.findIndex((r) => roomKey(r) === sel) + (e.key === 'ArrowDown' ? 1 : -1)));
    w.reveal(i);
    onRow(rows[i]);
  };
  const cell = (a: Amount) => (a.value === null
    ? <td className="ou-num ob-muted" title={t(`why.${a.missing}` as Key)}>–</td>
    : <td className="ou-num" title={a.calculated ? t('calculated') : `${t('fromFile')}: ${a.basis}`}>{fmtNumber(a.value, locale, 2)}{a.calculated && '*'}</td>);
  const sum = (k: 'area' | 'volume', unit: string) => {
    const s = roomSums(rows, k), label = t(`m.${k}` as Key);
    return (
      <>
        {s.fileN > 0 && <span>{label}, {t('fromFileShort')}: <b>{fmtNumber(s.file, locale, 2)} {unit}</b> ({fmtCount(s.fileN, locale)})</span>}
        {s.calcN > 0 && <span>{label}, {t('calculatedShort')}: <b>{fmtNumber(s.calc, locale, 2)} {unit}</b> ({fmtCount(s.calcN, locale)})</span>}
        {s.none > 0 && <span className="ob-warn">{t('roomsWithout', { k: label, n: fmtCount(s.none, locale) })}</span>}
      </>
    );
  };
  return (
    <div className="ob-tab" data-testid="rooms-panel">
      <div className="ob-tabbar">
        <select className="ou-select" aria-label={t('field.model')} value={scope} onChange={(e) => setState({ ...state, scope: e.target.value })} data-testid="room-scope">
          <option value="">{t('visibleModels')}</option>{models.map((m) => <option key={m.id} value={m.id}>{m.name}</option>)}
        </select>
        <select className="ou-select" aria-label={t('col.storey')} value={storey} onChange={(e) => setState({ ...state, storey: e.target.value })} data-testid="room-storey">
          <option value="">{t('allStoreys')}</option>{storeys.map((s) => <option key={s} value={`=${s}`}>{s || t('notAssigned')}</option>)}
        </select>
        <div className="ou-search ob-fsearch"><Icon name="search" /><input className="ou-input" type="search" aria-label={t('searchRooms')} placeholder={t('searchRooms')} value={state.q} onChange={(e) => setState({ ...state, q: e.target.value })} data-testid="room-search" /></div>
        <button className="ou-btn" disabled={!rows.length || busy} onClick={() => onExport(ids, rows.length === all.length ? null : rows.map((r) => [r.model, r.index]))} data-testid="room-export"><Icon name="download" />{t('export')}</button>
        {busy && <span className="ou-spinner" />}
      </div>
      {rows.length > 0 && (
        <div className="ob-summary" data-testid="room-summary">
          <span>{t('roomsN', { n: fmtCount(rows.length, locale) })}</span>{sum('area', 'm²')}{sum('volume', 'm³')}
          {!!res?.twice && <span className="ob-warn" title={t('countedTwiceHelp')}>{t('roomsTwice', { n: fmtCount(res.twice, locale) })}</span>}
          {wholes > 0 && <span className="ob-warn">{t('roomsWhole', { n: fmtCount(wholes, locale) })}</span>}
        </div>
      )}
      <div className="ob-tablewrap" tabIndex={0} ref={w.ref} onScroll={w.onScroll} onKeyDown={onKey} aria-label={t('rooms')}>
        {!res ? <div className="ou-empty">{busy ? <span className="ou-spinner" /> : <><Icon name="box" /><b>{t('qtyNoModel')}</b></>}</div>
          : !all.length ? <div className="ou-empty"><Icon name="box" /><b>{t('noRooms')}</b><span>{t('noRoomsHelp')}</span></div>
          : !rows.length ? <div className="ou-empty"><b>{t('noMatch')}</b></div> : (
          <table className="ou-table ob-rooms" aria-rowcount={rows.length}>
            <colgroup><col className="ob-c-rst" /><col className="ob-c-rno" /><col /><col className="ob-c-ra" /><col className="ob-c-rq" /><col className="ob-c-rv" /><col className="ob-c-ruse" /><col className="ob-c-rq" /></colgroup>
            <thead><tr><th>{t('col.storey')}</th><th>{t('col.roomNo')}</th><th>{t('field.name')}</th><th className="ou-num">{t('m.area')} [m²]</th><th className="ou-num">{t('col.height')} [m]</th><th className="ou-num">{t('m.volume')} [m³]</th><th>{t('col.usage')}</th><th className="ou-num">{t('field.elements')}</th></tr></thead>
            <tbody>
              <Gap h={w.before} cols={8} />
              {rows.slice(w.from, w.to).map((r, j) => (
                <tr key={roomKey(r)} data-i={w.from + j} data-room={r.number} aria-selected={roomKey(r) === sel} onClick={() => onRow(r)}>
                  <td title={r.storey}>{r.storey || '–'}</td><td title={r.number}>{r.number || '–'}</td><td title={r.name}>{r.name || '–'}</td>
                  {cell(r.area)}{cell(r.height)}{cell(r.volume)}<td title={r.usage}>{r.usage || '–'}</td><td className="ou-num">{fmtCount(r.elements.length, locale)}</td>
                </tr>
              ))}
              <Gap h={w.after} cols={8} />
            </tbody>
          </table>
        )}
      </div>
      {rows.length > 0 && <p className="ob-note">{t('roomsNote')}</p>}
    </div>
  );
}

export function RoomInspector({ c, room, modelName, onZoom, onElements }: { c: C; room: Room; modelName: string; onZoom: () => void; onElements: () => void }) {
  const { t, locale } = c;
  const unset = <Unavailable text={t('na.notSet')} />;
  const amount = (a: Amount, unit: string) => (a.value === null ? <Unavailable text={t(`why.${a.missing}` as Key)} /> : (
    <span><b>{fmtNumber(a.value, locale, 3)} {unit}</b><span className="ob-basis">{a.calculated ? t('roomCalculated') : `${t('fromFile')}: ${a.basis}`}</span></span>
  ));
  return (
    <div className="ob-insp" data-testid="room-inspector">
      <div className="ob-ihead"><b title={roomTitle(room)}>{roomTitle(room)}</b><span className="ou-badge">{t('sp.space')}</span></div>
      <div className="ob-actions">
        <button className="ou-btn" onClick={onZoom}><Icon name="search" />{t('fit')}</button>
        <button className="ou-btn" onClick={onElements} disabled={!room.elements.length} data-testid="room-elements">{t('selectElements')}</button>
      </div>
      <Props rows={[
        [t('col.roomNo'), room.number || unset], [t('field.name'), room.name || unset], [t('col.usage'), room.usage || unset],
        [t('field.storey'), room.storey || <Unavailable text={t('na.notContained')} />], [t('field.model'), modelName],
        [t('m.area'), amount(room.area, 'm²')], [t('col.height'), amount(room.height, 'm')], [t('m.volume'), amount(room.volume, 'm³')],
        [t('field.elements'), fmtCount(room.elements.length, locale)], [t('field.globalId'), <code className="ou-mono">{room.guid}</code>],
      ]} />
      {room.conflict && <p className="ob-side-note ob-warn">{t('roomConflict')}</p>}
      <p className="ob-side-note">{t('roomHelp')}</p>
    </div>
  );
}

const FILTERS = ['added', 'removed', 'changed', 'geometry', 'position', 'storey', 'properties'] as const;
export const fieldLabel = (t: C['t'], f: string) => (f === 'Openings' ? t('openings') : f === 'Storey' ? t('field.storey') : f);
const val = (s: string) => s || '∅';

export function detailText(c: C, r: ChangeRow) {
  const x = r.changed;
  if (!x) return '';
  const { t, locale } = c;
  const has = (k: ChangeKind) => x.kinds.includes(k);
  return [
    has('geometry') ? t('geometryChanged') : '',
    x.moved !== null && x.moved > 0.0005 ? t('movedBy', { d: fmtLen(x.moved, locale) }) : has('position') && !x.rotated ? t('placementChanged') : '',
    x.rotated ? t('rotated') : '',
    ...x.changes.map((ch) => `${fieldLabel(t, ch.field)}: ${val(ch.old)} → ${val(ch.new)}`),
  ].filter(Boolean).join('; ');
}

export function oldNew(c: C, r: ChangeRow): [string, string, string][] {
  const x = r.changed;
  if (!x) return [];
  const { t, locale } = c;
  const p = (v: number[] | null, sep: string) => (v ? `${v.map((n) => fmtNumber(n, locale, 3)).join(sep)} m` : '');
  const out: [string, string, string][] = [];
  if (x.kinds.includes('geometry') && (x.old_size || x.new_size)) out.push([t('size'), p(x.old_size, ' × '), p(x.new_size, ' × ')]);
  if (x.kinds.includes('position') && (x.old_center || x.new_center)) out.push([t('centre'), p(x.old_center, ' / '), p(x.new_center, ' / ')]);
  for (const ch of x.changes) out.push([fieldLabel(t, ch.field), ch.old, ch.new]);
  return out;
}

export interface CmpState { filter: string; q: string; length: string; number: string }
export const cmpDefault: CmpState = { filter: '', q: '', length: '1', number: '0.01' };
export function cmpTolerance(s: CmpState): Tolerance | null {
  const l = parseNum(s.length), n = parseNum(s.number);
  return l === null || n === null || l < 0 || l > 1000 || n < 0 || n > 100 ? null : { length: l / 1000, number: n / 100 };
}

export function ComparePanel({ c, models, summaries, diff, pair, setPair, state, setState, onRun, running, sel, onRow, colored, setColored, onExport }: {
  c: C; models: ModelEntry[]; summaries: Record<string, ModelSummary>; diff: Diff | null; pair: { old: string; neu: string }; setPair: (p: { old: string; neu: string }) => void;
  state: CmpState; setState: (s: CmpState) => void; onRun: () => void; running: boolean; sel: string; onRow: (r: ChangeRow) => void; colored: boolean; setColored: (v: boolean) => void; onExport: (guids: string[] | null) => void;
}) {
  const { t, locale } = c;
  const all = useMemo(() => (diff ? changeRows(diff, pair.old, pair.neu) : []), [diff, pair]);
  const rows = useMemo(() => filterChanges(all, state.filter, state.q), [all, state.filter, state.q]);
  const w = useRows(rows.length);
  const tol = cmpTolerance(state);
  const [tolOpen, setTolOpen] = useState(false);
  const count = (k: string) => filterChanges(all, k, '').length;
  const counts = useMemo(() => Object.fromEntries(FILTERS.map((k) => [k, count(k)])), [all]);
  const common = diff ? diff.changed.length + diff.unchanged : 0;
  const smaller = Math.min(summaries[pair.old]?.elements.length ?? 0, summaries[pair.neu]?.elements.length ?? 0);
  const onKey = (e: React.KeyboardEvent) => {
    if ((e.key !== 'ArrowDown' && e.key !== 'ArrowUp') || !rows.length) return;
    e.preventDefault();
    const i = Math.max(0, Math.min(rows.length - 1, rows.findIndex((r) => r.key === sel) + (e.key === 'ArrowDown' ? 1 : -1)));
    w.reveal(i);
    onRow(rows[i]);
  };
  const pick = (k: 'old' | 'neu', short: string, label: string, id: string) => (
    <label className="ob-inl" title={label}>{short}
      <select className="ou-select" aria-label={label} value={pair[k]} onChange={(e) => setPair({ ...pair, [k]: e.target.value })} data-testid={id}>
        <option value="">–</option>{models.map((m) => <option key={m.id} value={m.id}>{m.name}</option>)}
      </select>
    </label>
  );
  return (
    <div className="ob-tab" data-testid="compare-panel">
      <div className="ob-tabbar">
        {pick('old', t('col.old'), t('compareOld'), 'cmp-old')}
        {pick('neu', t('col.new'), t('compareNew'), 'cmp-new')}
        <button className="ou-btn ou-primary" disabled={!pair.old || !pair.neu || pair.old === pair.neu || running || !tol} onClick={onRun} data-testid="cmp-run">{running ? <span className="ou-spinner" /> : <Icon name="refresh" />}{t('compareRun')}</button>
        <button className="ou-icon-btn" aria-expanded={tolOpen} aria-label={t('tolerances')} title={t('tolerances')} onClick={() => setTolOpen(!tolOpen)} data-testid="cmp-tol"><Icon name="gear" /></button>
        <label className="ou-check"><input type="checkbox" checked={colored} disabled={!diff} onChange={(e) => setColored(e.target.checked)} />{t('colourChanges')}</label>
        {(tolOpen || !tol) && (
          <span className="ob-inl ob-tols">
            <span className="ob-inl" title={t('tolLengthHelp')}>{t('tolLength')}<span className="ou-unit ob-tol"><input className={`ou-input${tol ? '' : ' ob-bad'}`} aria-label={t('tolLength')} inputMode="decimal" value={state.length} onChange={(e) => setState({ ...state, length: e.target.value })} data-testid="cmp-tol-length" /><span>mm</span></span></span>
            <span className="ob-inl" title={t('tolNumberHelp')}>{t('tolNumber')}<span className="ou-unit ob-tol"><input className={`ou-input${tol ? '' : ' ob-bad'}`} aria-label={t('tolNumber')} inputMode="decimal" value={state.number} onChange={(e) => setState({ ...state, number: e.target.value })} data-testid="cmp-tol-number" /><span>%</span></span></span>
          </span>
        )}
        {diff && (
          <>
            <select className="ou-select" aria-label={t('filterChange')} value={state.filter} onChange={(e) => setState({ ...state, filter: e.target.value })} data-testid="cmp-filter">
              <option value="">{t('allChanges')}</option>{FILTERS.map((k) => <option key={k} value={k}>{t(`chg.${k}` as Key)} ({fmtCount(counts[k], locale)})</option>)}
            </select>
            <div className="ou-search ob-fsearch"><Icon name="search" /><input className="ou-input" type="search" aria-label={t('searchChanges')} placeholder={t('searchChanges')} value={state.q} onChange={(e) => setState({ ...state, q: e.target.value })} data-testid="cmp-search" /></div>
            <button className="ou-btn" disabled={!rows.length} onClick={() => onExport(rows.length === all.length ? null : rows.map((r) => r.guid))} data-testid="cmp-export"><Icon name="download" />{t('export')}</button>
          </>
        )}
      </div>
      {diff && (
        <div className="ob-summary" data-testid="cmp-summary">
          <span>{t('chg.added')}: {fmtCount(diff.added.length, locale)}</span>
          <span>{t('chg.removed')}: {fmtCount(diff.removed.length, locale)}</span>
          <span>{t('chg.changed')}: {fmtCount(diff.changed.length, locale)}</span>
          <span>{t('unchanged')}: {fmtCount(diff.unchanged, locale)}</span>
          <span className="ob-muted">{fmtMs(diff.ms, locale)}</span>
          {smaller > 0 && common < smaller * 0.1 && <span className="ob-warn">{t('fewMatches', { n: fmtCount(common, locale) })}</span>}
          {(diff.duplicate_guids_old.length > 0 || diff.duplicate_guids_new.length > 0) && <span className="ob-warn">{t('dupGuids', { n: diff.duplicate_guids_old.length + diff.duplicate_guids_new.length })}</span>}
          {diff.storeys.length > 0 && <span className="ob-warn" data-testid="cmp-storeys" title={diff.storeys.map((x) => `${x.field === 'Name' ? '' : `${x.field}: `}${x.old} → ${x.new}`).join('\n')}>{t('storeysChanged', { n: diff.storeys.length })}</span>}
          {diff.not_comparable > 0 && <span className="ob-muted" title={t('notComparableHelp')}>{t('notComparable', { n: fmtCount(diff.not_comparable, locale) })}</span>}
        </div>
      )}
      <div className="ob-tablewrap" tabIndex={0} ref={w.ref} onScroll={w.onScroll} onKeyDown={onKey} aria-label={t('compare')}>
        {!diff ? <div className="ou-empty"><Icon name="refresh" /><b>{t('compareHint')}</b><span>{t('compareHelp')}</span></div>
          : !all.length ? <div className="ou-empty"><Icon name="check" /><b>{t('noChanges')}</b></div>
          : !rows.length ? <div className="ou-empty"><b>{t('noMatch')}</b></div> : (
          <table className="ou-table ob-cmp" aria-rowcount={rows.length}>
            <colgroup><col className="ob-c-chg" /><col /><col className="ob-c-storey" /><col className="ob-c-val" /><col className="ob-c-guid" /><col className="ob-c-det" /></colgroup>
            <thead><tr><th>{t('col.change')}</th><th>{t('field.name')}</th><th>{t('field.category')}</th><th>{t('col.storey')}</th><th>{t('field.globalId')}</th><th>{t('col.detail')}</th></tr></thead>
            <tbody>
              <Gap h={w.before} cols={6} />
              {rows.slice(w.from, w.to).map((r, j) => {
                const d = detailText(c, r), kinds = r.kinds.map((k) => t(`chg.${k}` as Key)).join(', ');
                return (
                  <tr key={r.key} data-i={w.from + j} data-change={r.k} data-kinds={r.kinds.join(' ')} aria-selected={r.key === sel} onClick={() => onRow(r)}>
                    <td title={kinds}><span className={`ob-chg ob-chg-${r.kinds[0]}`} />{kinds}</td><td title={r.name}>{r.name || '–'}</td><td>{catLabel(r.category)}</td><td>{r.storey || '–'}</td><td className="ou-mono">{r.guid}</td><td title={d}>{d}</td>
                  </tr>
                );
              })}
              <Gap h={w.after} cols={6} />
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

export function ChangeInspector({ c, row, busy, onZoom, onIssue, onSelect, oldName, newName }: {
  c: C; row: ChangeRow; busy: boolean; onZoom: () => void; onIssue: () => void; onSelect: (s: Sel) => void; oldName: string; newName: string;
}) {
  const { t } = c;
  const list = oldNew(c, row);
  return (
    <div className="ob-insp" data-testid="change-inspector">
      <div className="ob-ihead"><b title={row.name}>{row.name || catLabel(row.category)}</b><span className="ou-badge">{catLabel(row.category)}</span></div>
      <div className="ob-actions">
        <button className="ou-btn" onClick={onZoom}><Icon name="search" />{t('fit')}</button>
        <button className="ou-btn" onClick={onIssue} disabled={busy} data-testid="change-issue"><Icon name="plus" />{t('createIssue')}</button>
      </div>
      <Props rows={[
        [t('col.change'), <span>{row.kinds.map((k) => <span key={k} className="ob-basis"><span className={`ob-chg ob-chg-${k}`} />{t(`chg.${k}` as Key)}</span>)}</span>],
        [t('field.globalId'), <code className="ou-mono">{row.guid}</code>],
        [t('field.storey'), row.storey || <Unavailable text={t('na.notContained')} />],
        ...(row.old ? [[t('compareOld'), <button className="ob-link" onClick={() => onSelect(row.old!)}>{oldName}</button>] as [string, React.ReactNode]] : []),
        ...(row.neu ? [[t('compareNew'), <button className="ob-link" onClick={() => onSelect(row.neu!)}>{newName}</button>] as [string, React.ReactNode]] : []),
      ]} />
      {list.length > 0 && (
        <table className="ob-oldnew" data-testid="old-new">
          <thead><tr><th>{t('col.field')}</th><th>{t('col.old')}</th><th>{t('col.new')}</th></tr></thead>
          <tbody>{list.map(([f, a, b], i) => <tr key={i}><td>{f}</td><td>{val(a)}</td><td>{val(b)}</td></tr>)}</tbody>
        </table>
      )}
      {row.changed && row.kinds.includes('geometry') && <p className="ob-side-note">{t('geometryHelp')}</p>}
    </div>
  );
}

export function Legend({ c, items }: { c: C; items: { k: ChangeKind; n: number }[] }) {
  return (
    <div className="ob-legend" data-testid="legend">
      {items.map((x) => <span key={x.k}><span className={`ob-chg ob-chg-${x.k}`} />{c.t(`chg.${x.k}` as Key)}<span className="ob-tcount">{fmtCount(x.n, c.locale)}</span></span>)}
      <span className="ob-muted">{c.t('legendUnchanged')}</span>
    </div>
  );
}
