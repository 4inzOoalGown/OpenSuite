import { useCallback, useEffect, useRef, useState, type MutableRefObject, type ReactNode } from 'react';
import { api, parseError, type ApiError, type Article, type Location, type OutputParams, type PickDetail, type PickLine, type PickList } from './api';
import { Field, fieldError, Modal, PathInput, type Notify, type TErr } from './dialogs';
import type { Key, Lang, Tr } from './i18n';
import { fmtCount, fmtDate, fmtDay, fmtQty, isQty, parseQty, ScanBuffer, type Locale } from './model';
import { Icon, type ConfirmSpec } from './ui';

export interface WorkCtx {
  t: Tr; tErr: TErr; locale: Locale; lang: Lang; active: boolean; version: number; delimiter: string; dir: string; setDir: (d: string) => void;
  toast: Notify; fail: (e: unknown) => void; confirm: (c: ConfirmSpec) => void; changed: () => void; articles: Article[]; locations: Location[];
  scanTo: MutableRefObject<((code: string) => void) | null>;
}

export function QtyInput({ value, label, onCommit, onScan, disabled }: { value: number | null; label: string; onCommit: (qty: string) => Promise<unknown>; onScan?: (code: string) => void; disabled?: boolean }) {
  const shown = value == null ? '' : String(value);
  const [text, setText] = useState(shown);
  const scan = useRef(new ScanBuffer());
  useEffect(() => setText(shown), [shown]);
  const commit = () => { if (text.trim() !== shown && isQty(text)) void onCommit(text.trim()).then((r) => { if (r === false) setText(shown); }); };
  return (
    <input className="ou-input op-numin op-qty" aria-label={label} aria-invalid={text.trim() !== '' && !isQty(text)} inputMode="decimal" value={text} disabled={disabled}
      onChange={(e) => setText(e.target.value)} onFocus={(e) => { scan.current.reset(); e.target.select(); }} onBlur={commit}
      onKeyDown={(e) => {
        const code = scan.current.key(e.key, e.timeStamp);
        if (e.key === 'Escape') setText(shown);
        if (e.key !== 'Enter') return;
        e.preventDefault();
        if (code && onScan) { setText(shown); onScan(code); } else commit();
      }} />
  );
}

export function ArticleCell({ l, children }: { l: { number: string; name: string; location: string; bin: string }; children?: ReactNode }) {
  return <td className="op-art" title={l.name}>{children}<span className="ou-mono">{l.number}</span> <span className="op-dim">{l.name}</span><span className="op-art-place">{[l.location, l.bin].filter(Boolean).join(' / ')}</span></td>;
}

export function ExportBox({ ctx, run, note }: { ctx: WorkCtx; run: (p: OutputParams) => Promise<{ path: string }>; note?: string }) {
  const { t, toast, fail, dir } = ctx;
  const save = (format: 'csv' | 'pdf') => void run({ format, dir: dir.trim(), delimiter: ctx.delimiter, lang: ctx.lang, offset_min: -new Date().getTimezoneOffset() })
    .then((r) => toast('ok', t('exportWritten'), r.path), fail);
  return (
    <div className="op-section">
      <h4>{t('exportReport')}</h4>
      <PathInput t={t} value={dir} onChange={ctx.setDir} placeholder={t('exportFolder')} label={t('exportFolder')} browse={api.pickFolder} testid="work-dir" />
      <div className="op-row op-row-wrap">
        <button className="ou-btn" disabled={!dir.trim()} onClick={() => save('pdf')}>{t('savePdf')}</button>
        <button className="ou-btn" disabled={!dir.trim()} onClick={() => save('csv')}>{t('saveCsv')}</button>
      </div>
      {note && <p className="op-side-note">{note}</p>}
    </div>
  );
}

function PickBadge({ s, t }: { s: PickList['status']; t: Tr }) {
  return <span className={`ou-badge${s === 'done' ? ' ou-ok' : s === 'partial' ? ' ou-warn' : s === 'open' ? ' ou-info' : ''}`} data-status={s}>{t(`pstatus.${s}` as Key)}</span>;
}

function PickDialog({ ctx, list, copy, onClose, onSaved }: { ctx: WorkCtx; list: PickList | null; copy: boolean; onClose: () => void; onSaved: (id: number) => void }) {
  const { t, tErr } = ctx;
  const [f, setF] = useState({ name: list?.name ?? '', reference: list?.reference ?? '', notes: list?.notes ?? '' });
  const [err, setErr] = useState<ApiError | null>(null);
  const save = async () => {
    if (!f.name.trim()) return;
    try { onSaved((list && copy ? await api.copyPick(list.id, f.name) : await api.savePick({ ...f, id: list?.id ?? null })).id); } catch (e) { setErr(parseError(e)); }
  };
  const field = (k: 'name' | 'reference') => <input className="ou-input" aria-label={t(`field.${k}` as Key)} value={f[k]} autoFocus={k === 'name'} onChange={(e) => setF((x) => ({ ...x, [k]: e.target.value }))} />;
  return (
    <Modal id="pick" title={list ? copy ? t('copyPickTitle', { n: list.number }) : t('editPick') : t('newPick')} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!f.name.trim()}>{t(copy ? 'copyPick' : 'save')}</button></>}>
      {err && !['name', 'reference'].includes(String(err.params.field)) && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="op-form">
        <Field label={`${t('field.name')} *`} error={fieldError(err, 'name', tErr)} hint={copy ? t('copyPickHint') : t('pickNameHint')} wide>{field('name')}</Field>
        {!copy && <Field label={t('field.reference')} error={fieldError(err, 'reference', tErr)} wide>{field('reference')}</Field>}
        {!copy && <Field label={t('field.notes')} wide><textarea className="ou-textarea" rows={3} aria-label={t('field.notes')} value={f.notes} onChange={(e) => setF((x) => ({ ...x, notes: e.target.value }))} /></Field>}
      </div>
    </Modal>
  );
}

function BookDialog({ ctx, detail, back, onClose, onDone }: { ctx: WorkCtx; detail: PickDetail; back: boolean; onClose: () => void; onDone: (d: PickDetail) => void }) {
  const { t, tErr, locale } = ctx;
  const places = back ? detail.returns : detail.places;
  const [rows, setRows] = useState(() => places.map((p) => ({ qty: String(p.qty), loc: String(p.location_id) })));
  const [note, setNote] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const ok = rows.every((r) => !r.qty.trim() || isQty(r.qty)) && rows.some((r) => isQty(r.qty) && parseQty(r.qty) > 0);
  const short = back ? [] : detail.lines.filter((l) => l.open > l.stock);
  const submit = async () => {
    if (!ok || busy) return;
    setBusy(true);
    const lines = places.map((p, i) => ({ line_id: p.line_id, qty: rows[i].qty, location_id: Number(rows[i].loc) })).filter((l) => l.qty.trim());
    try { onDone(await api.bookPick(detail.list.id, back, lines, note, ctx.lang)); } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="pick-book" title={t(back ? 'returnTitle' : 'takeTitle', { n: detail.list.name })} onClose={onClose} className="op-wide-dlg" onSubmit={() => void submit()}
      footer={<><span className="op-foot-note">{t('takeNote')}</span><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!ok || busy}>{t(back ? 'bookReturn' : 'bookTake')}</button></>}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      {short.length > 0 && places.length > 0 && <div className="ou-inline-msg ou-warn">{t('notAllThere', { l: short.map((l) => l.number).join(', ') })}</div>}
      {!places.length ? <p className="op-dlg-text">{t('nothingInStock')}</p> : (
        <ul className="op-bookrows">{places.map((p, i) => (
          <li key={`${p.line_id}-${p.location_id}`} data-row={p.number}>
            <div><b className="ou-mono">{p.number}</b> <span>{p.name}</span></div>
            {back ? (
              <select className="ou-select" aria-label={t('locationFor', { n: p.number })} value={rows[i].loc} onChange={(e) => setRows((l) => l.map((r, j) => (j === i ? { ...r, loc: e.target.value } : r)))}>
                {ctx.locations.map((l) => <option key={l.id} value={l.id}>{l.code}</option>)}
              </select>
            ) : <span className="op-bookplace"><b>{[p.location, p.bin].filter(Boolean).join(' / ')}</b> <span className="op-dim">{t('inStock', { q: fmtQty(p.stock, locale), u: p.unit })}</span></span>}
            <span className="op-bookqty">
              <input className="ou-input op-numin" inputMode="decimal" aria-label={t('qtyFrom', { n: p.number, l: p.location })} aria-invalid={!!rows[i].qty.trim() && !isQty(rows[i].qty)} value={rows[i].qty}
                onChange={(e) => setRows((l) => l.map((r, j) => (j === i ? { ...r, qty: e.target.value } : r)))} />
              <span>{p.unit}</span>
            </span>
          </li>
        ))}</ul>
      )}
      <Field label={t('field.note')}><input className="ou-input" aria-label={t('field.note')} value={note} onChange={(e) => setNote(e.target.value)} /></Field>
    </Modal>
  );
}

export function usePicks(ctx: WorkCtx): { main: ReactNode; side: ReactNode } {
  const { t, locale, active, version, toast, fail, confirm, changed, scanTo } = ctx;
  const [lists, setLists] = useState<PickList[]>([]);
  const [id, setId] = useState<number | null>(null);
  const [d, setD] = useState<PickDetail | null>(null);
  const [dlg, setDlg] = useState<'new' | 'edit' | 'copy' | 'take' | 'return' | null>(null);
  const [code, setCode] = useState('');
  const [qty, setQty] = useState('');
  const codeRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!active) return;
    let live = true;
    api.picks().then((l) => live && setLists(l), fail);
    if (id == null) setD(null);
    else api.pick(id).then((x) => live && setD(x), (e) => { if (live) { setId(null); setD(null); fail(e); } });
    return () => { live = false; };
  }, [active, id, version]);

  const cur = d && d.list.id === id ? d : null;
  const editable = cur?.list.status === 'open' || cur?.list.status === 'partial';
  const add = useCallback(async (text: string, q: string) => {
    if (id == null || !text.trim()) return;
    try {
      const a = await api.scan(text.trim());
      if (!a) { toast('warn', t('scanNotFound', { c: text.trim() })); return; }
      setD(await api.addPickLine(id, a.id, q.trim() || '1'));
      setCode(''); setQty('');
    } catch (e) { fail(e); }
  }, [id, t, toast, fail]);
  useEffect(() => {
    if (!active || !editable) return;
    scanTo.current = (c) => void add(c, '1');
    return () => { scanTo.current = null; };
  }, [active, editable, add]);

  const done = (x: PickDetail, back: boolean) => { setDlg(null); setD(x); toast('ok', t(back ? 'returned' : 'taken', { n: x.list.name })); changed(); };
  const open = (n: number) => { setD(null); setId(n); };
  const order = () => void api.orderPick(id!).then((r) => {
    if (r.orders.length) toast('ok', t('orderedMissing', { n: r.orders.length, l: r.lines }), r.orders.map((o) => `${o.number} · ${o.supplier}`).join('\n'));
    if (r.without_supplier.length) toast('warn', t('noSupplierFor', { l: r.without_supplier.join(', ') }));
    changed();
  }, fail);

  const dialogs = (
    <>
      {(dlg === 'new' || (cur && (dlg === 'edit' || dlg === 'copy'))) && <PickDialog key={dlg} ctx={ctx} list={dlg === 'new' ? null : cur!.list} copy={dlg === 'copy'} onClose={() => setDlg(null)} onSaved={(n) => { setDlg(null); setId(n); changed(); }} />}
      {cur && (dlg === 'take' || dlg === 'return') && <BookDialog ctx={ctx} detail={cur} back={dlg === 'return'} onClose={() => setDlg(null)} onDone={(x) => done(x, dlg === 'return')} />}
    </>
  );

  if (id == null) {
    return {
      main: (
        <>
          <div className="op-head">
            <div className="op-head-text"><b>{t('view.picks')}</b><span>{t('countOf', { n: fmtCount(lists.length, locale) })}</span></div>
            <button className="ou-btn" onClick={() => setDlg('new')}><Icon name="plus" />{t('newPick')}</button>
          </div>
          <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('view.picks')}>
            {!lists.length ? <div className="ou-empty"><Icon name="check" /><b>{t('empty.picks')}</b><span>{t('emptyPicksHint')}</span></div> : (
              <table className="ou-table op-picks">
                <colgroup><col className="op-c-po" /><col /><col className="op-c-status" /><col className="op-c-day" /><col className="op-c-kind" /></colgroup>
                <thead><tr><th>{t('col.number')}</th><th>{t('col.name')}</th><th>{t('col.status')}</th><th>{t('col.created')}</th><th className="ou-num">{t('col.openLines')}</th></tr></thead>
                <tbody>{lists.map((l) => (
                  <tr key={l.id} data-pick={l.number} onClick={() => open(l.id)}>
                    <td className="ou-mono">{l.number}</td>
                    <td><button className="op-link" onClick={() => open(l.id)}>{l.name}</button>{l.reference && <span className="op-dim"> · {l.reference}</span>}</td>
                    <td><PickBadge s={l.status} t={t} /></td><td>{fmtDay(l.created_at, locale)}</td>
                    <td className="ou-num">{l.status === 'closed' ? '–' : `${fmtCount(l.open_lines, locale)} / ${fmtCount(l.lines, locale)}`}</td>
                  </tr>
                ))}</tbody>
              </table>
            )}
          </div>
          {dialogs}
        </>
      ),
      side: <p className="op-side-note">{t('selectPick')}</p>,
    };
  }

  const canOrder = editable && !!cur?.lines.some((l) => l.to_order > 0);
  const line = (l: PickLine) => (
    <tr key={l.id} data-line={l.number}>
      <ArticleCell l={l} />
      <td className="ou-num">{editable ? <span className="op-bookqty"><QtyInput value={l.qty} label={t('wantedFor', { n: l.number })} onScan={(c) => void add(c, '1')} onCommit={(q) => api.setPickLine(l.id, q).then(setD, (e) => { fail(e); return false; })} /><span>{l.unit}</span></span> : `${fmtQty(l.qty, locale)} ${l.unit}`}</td>
      <td className="ou-num">{l.taken ? fmtQty(l.taken, locale) : ''}{l.returned ? <span className="op-dim"> (−{fmtQty(l.returned, locale)})</span> : ''}</td>
      <td className="ou-num">{fmtQty(l.stock, locale)}</td>
      <td className="ou-num">{l.reserved ? fmtQty(l.reserved, locale) : ''}</td>
      <td className="ou-num op-short">{l.missing ? fmtQty(l.missing, locale) : ''}</td>
      <td>{editable && !l.taken && <button className="ou-icon-btn op-rowbtn" aria-label={t('removeLine', { n: l.number })} title={t('removeLine', { n: l.number })} onClick={() => void api.deletePickLine(l.id).then(setD, fail)}>×</button>}</td>
    </tr>
  );
  const main = (
    <>
      <div className="op-head op-head-wrap">
        <button className="ou-btn" onClick={() => setId(null)}>‹ {t('back')}</button>
        <div className="op-head-text"><b>{cur ? cur.list.name : ''}</b><span>{cur?.list.number}</span></div>
        {cur && editable && <button className="ou-btn ou-primary" disabled={!cur.lines.length} onClick={() => setDlg('take')}>{t('takeOut')}</button>}
        {cur && cur.returns.length > 0 && <button className="ou-btn" onClick={() => setDlg('return')}>{t('putBack')}</button>}
        {canOrder && <button className="ou-btn" onClick={order}>{t('orderMissing')}</button>}
        {cur && <button className="ou-btn" onClick={() => setDlg('copy')}>{t('copyPick')}</button>}
      </div>
      {cur && editable && (
        <form className="op-addbar" onSubmit={(e) => { e.preventDefault(); void add(code, qty).then(() => codeRef.current?.focus()); }}>
          <input ref={codeRef} className="ou-input ou-mono op-grow" aria-label={t('pickCode')} placeholder={t('pickCode')} list="op-pick-articles" value={code} spellCheck={false} onChange={(e) => setCode(e.target.value)} />
          <datalist id="op-pick-articles">{ctx.articles.slice(0, 500).map((a) => <option key={a.id} value={a.number}>{a.name}</option>)}</datalist>
          <input className="ou-input op-numin op-qty" aria-label={t('col.qty')} placeholder="1" inputMode="decimal" value={qty} aria-invalid={!!qty.trim() && !isQty(qty)} onChange={(e) => setQty(e.target.value)} />
          <button className="ou-btn" disabled={!code.trim() || (!!qty.trim() && !isQty(qty))}>{t('add')}</button>
        </form>
      )}
      <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('orderLines')}>
        {!cur ? null : !cur.lines.length ? <div className="ou-empty"><Icon name="box" /><b>{t('pickEmpty')}</b></div> : (
          <table className="ou-table op-picklines">
            <colgroup><col /><col className="op-c-in" /><col className="op-c-taken" /><col className="op-c-hq" /><col className="op-c-res" /><col className="op-c-hq" /><col className="op-c-x" /></colgroup>
            <thead><tr><th>{t('col.number')}</th><th className="ou-num">{t('col.wanted')}</th><th className="ou-num">{t('col.taken')}</th><th className="ou-num">{t('col.stock')}</th><th className="ou-num" title={t('reservedHint')}>{t('col.reserved')}</th><th className="ou-num" title={t('missingHint')}>{t('col.missing')}</th><th aria-label={t('delete')} /></tr></thead>
            <tbody>{cur.lines.map(line)}</tbody>
          </table>
        )}
      </div>
      {dialogs}
    </>
  );
  const side = cur ? (
    <div className="op-details-body" data-pick-detail={cur.list.number}>
      <div className="op-dhead"><b className="ou-mono">{cur.list.number}</b><span>{cur.list.name}</span><PickBadge s={cur.list.status} t={t} /></div>
      <div className="op-actions">
        <button className="ou-btn" onClick={() => setDlg('edit')}>{t('edit')}</button>
        {editable && cur.list.taken_lines > 0 && <button className="ou-btn" onClick={() => confirm({ title: t('closePickTitle', { n: cur.list.number }), body: t('closePickBody'), action: t('closePick'), danger: true, run: () => void api.closePick(cur.list.id).then(changed, fail) })}>{t('closePick')}</button>}
        {cur.list.taken_lines === 0 && <button className="ou-btn ou-danger" onClick={() => confirm({ title: t('deletePickTitle', { n: cur.list.number }), body: t('deletePickBody'), action: t('delete'), danger: true, run: () => void api.deletePick(cur.list.id).then(() => { setId(null); changed(); }, fail) })}>{t('delete')}</button>}
      </div>
      <div className="ou-props op-props">
        <span className="ou-key">{t('field.reference')}</span><span className="ou-val">{cur.list.reference || '–'}</span>
        <span className="ou-key">{t('col.created')}</span><span className="ou-val">{fmtDate(cur.list.created_at, locale)}</span>
        {cur.list.closed_at && <><span className="ou-key">{t('col.closedAt')}</span><span className="ou-val">{fmtDate(cur.list.closed_at, locale)}</span></>}
      </div>
      {cur.list.notes && <p className="op-notes">{cur.list.notes}</p>}
      <ExportBox ctx={ctx} note={t('pickExportHint')} run={(p) => api.exportPick(cur.list.id, p)} />
      {cur.movements.length > 0 && (
        <>
          <h4>{t('pickMovements')}</h4>
          <table className="ou-table ou-dense op-receipts">
            <tbody>{cur.movements.map((m) => <tr key={m.id} data-move={m.kind} title={[m.reason, m.note].filter(Boolean).join(' · ')}><td>{fmtDay(m.at, locale)}</td><td className="ou-mono">{m.number}</td><td className="ou-num">{m.delta > 0 ? '+' : '−'}{fmtQty(m.qty, locale)} {m.unit}</td><td>{m.from ?? m.to}</td></tr>)}</tbody>
          </table>
        </>
      )}
    </div>
  ) : null;
  return { main, side };
}
