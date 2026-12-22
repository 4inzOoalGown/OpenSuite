import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, parseError, type ApiError, type CountLine, type Stocktake, type StocktakeDetail } from './api';
import { Field, Modal } from './dialogs';
import type { Key, Tr } from './i18n';
import { countPlace, countSummary, fmtCount, fmtDate, fmtDay, fmtDelta, fmtMoney, fmtQty, type Locale } from './model';
import { ArticleCell, ExportBox, QtyInput, type WorkCtx } from './picking';
import { Icon } from './ui';

const MAX_ROWS = 500;
const same = (a: CountLine, b: CountLine) => a.article_id === b.article_id && a.location_id === b.location_id;
const placeOf = (l: CountLine) => [l.location, l.bin].filter(Boolean).join(' / ');
const moneyText = (m: Record<string, number>, locale: Locale) => Object.entries(m).map(([c, v]) => fmtMoney(v, c, locale)).join(' · ') || '–';

function scopeText(s: Stocktake, t: Tr) {
  return [s.location, s.category == null ? null : s.category || t('noCategory')].filter(Boolean).join(' · ');
}

function StateBadge({ l, blind, t }: { l: CountLine; blind: boolean; t: Tr }) {
  const cls = l.state === 'same' || l.state === 'booked' ? ' ou-ok' : l.state === 'recount' || l.state === 'conflict' ? ' ou-error' : l.state === 'difference' || l.state === 'moved' ? ' ou-warn' : '';
  if (blind && ['same', 'difference', 'moved'].includes(l.state)) return <span className="ou-badge ou-info" data-state="counted">{t('col.counted')}</span>;
  return <span className={`ou-badge${cls}`} data-state={l.state}>{t(`cstate.${l.state}` as Key)}</span>;
}

function NewDialog({ ctx, categories, onClose, onSaved }: { ctx: WorkCtx; categories: { name: string; count: number }[]; onClose: () => void; onSaved: (d: StocktakeDetail) => void }) {
  const { t, tErr } = ctx;
  const [f, setF] = useState({ name: '', loc: '', cat: '', blind: true });
  const [err, setErr] = useState<ApiError | null>(null);
  const ok = !!f.loc || !!f.cat;
  const save = async () => {
    if (!ok) return;
    try { onSaved(await api.newStocktake({ name: f.name, location_id: f.loc ? Number(f.loc) : null, category: f.cat ? f.cat.slice(1) : null, blind: f.blind })); } catch (e) { setErr(parseError(e)); }
  };
  return (
    <Modal id="stocktake" title={t('newStocktake')} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!ok}>{t('startCounting')}</button></>}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <p className="op-dlg-text">{t('scopeHint')}</p>
      <div className="op-form">
        <Field label={t('field.location')}>
          <select className="ou-select" aria-label={t('field.location')} value={f.loc} onChange={(e) => setF({ ...f, loc: e.target.value })} autoFocus>
            <option value="">{t('noLimit')}</option>
            {ctx.locations.map((l) => <option key={l.id} value={l.id}>{l.code}{l.name && ` – ${l.name}`}</option>)}
          </select>
        </Field>
        <Field label={t('field.category')}>
          <select className="ou-select" aria-label={t('field.category')} value={f.cat} onChange={(e) => setF({ ...f, cat: e.target.value })}>
            <option value="">{t('noLimit')}</option>
            {categories.map((c) => <option key={c.name} value={`=${c.name}`}>{c.name || t('noCategory')}</option>)}
          </select>
        </Field>
        <Field label={t('field.name')} wide><input className="ou-input" aria-label={t('field.name')} value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></Field>
      </div>
      <label className="ou-check"><input type="checkbox" checked={f.blind} onChange={(e) => setF({ ...f, blind: e.target.checked })} />{t('blindLabel')}</label>
    </Modal>
  );
}

export function useStocktakes(ctx: WorkCtx & { categories: { name: string; count: number }[] }): { main: ReactNode; side: ReactNode } {
  const { t, locale, active, version, toast, fail, confirm, changed, scanTo } = ctx;
  const [list, setList] = useState<Stocktake[]>([]);
  const [id, setId] = useState<number | null>(null);
  const [d, setD] = useState<StocktakeDetail | null>(null);
  const [dlg, setDlg] = useState(false);
  const [step, setStep] = useState<'count' | 'check'>('count');
  const [filter, setFilter] = useState<'all' | 'open' | 'recount'>('all');
  const [each, setEach] = useState(true);
  const [loc, setLoc] = useState('');
  const [code, setCode] = useState('');
  const [last, setLast] = useState<CountLine | null>(null);
  const codeRef = useRef<HTMLInputElement>(null);
  const lastRef = useRef<HTMLDivElement>(null);
  const chain = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    if (!active) return;
    let live = true;
    api.stocktakes().then((l) => live && setList(l), fail);
    if (id == null) setD(null);
    else api.stocktake(id).then((x) => live && setD(x), (e) => { if (live) { setId(null); setD(null); fail(e); } });
    return () => { live = false; };
  }, [active, id, version]);

  const cur = d && d.stocktake.id === id ? d : null;
  const counting = cur?.stocktake.status === 'counting';
  const blind = !!cur && counting && cur.stocktake.blind;
  const lines = cur?.lines ?? [];
  const sum = useMemo(() => countSummary(lines), [lines]);
  const places = useMemo(() => [...new Map(lines.map((l) => [l.location_id, l.location])).entries()].sort((a, b) => a[1].localeCompare(b[1])), [lines]);
  const linesRef = useRef(lines);
  linesRef.current = lines;

  const put = (l: CountLine) => {
    setD((x) => x && { ...x, lines: x.lines.some((y) => same(y, l)) ? x.lines.map((y) => (same(y, l) ? l : y)) : [...x.lines, l] });
    setLast(l);
  };
  const setCount = useCallback((articleId: number, locationId: number, qty: string, add: boolean) => {
    const run = chain.current.then(() => api.count(id!, articleId, locationId, qty, add)).then(put);
    chain.current = run.catch((e) => { fail(e); return false; });
    return chain.current;
  }, [id, fail]);
  const onCode = useCallback(async (text: string) => {
    if (!text.trim() || !cur) return;
    try {
      const a = await api.scan(text.trim());
      if (!a) { toast('warn', t('scanNotFound', { c: text.trim() })); return; }
      const at = countPlace(linesRef.current, a, cur.stocktake.location_id ?? (loc ? Number(loc) : null));
      setCode('');
      if (at == null) { toast('warn', t('chooseCountPlace', { n: a.number })); return; }
      if (each) { await setCount(a.id, at, '1', true); return; }
      const l = linesRef.current.find((x) => x.article_id === a.id && x.location_id === at);
      if (l) setLast(l); else await setCount(a.id, at, '0', false);
      setTimeout(() => lastRef.current?.querySelector('input')?.focus(), 50);
    } catch (e) { fail(e); }
  }, [cur?.stocktake.id, cur?.stocktake.location_id, loc, each, setCount, t, toast, fail]);
  useEffect(() => {
    if (!active || !counting || step !== 'count') return;
    scanTo.current = (c) => void onCode(c);
    return () => { scanTo.current = null; };
  }, [active, counting, step, onCode]);

  const open = (n: number) => { setD(null); setLast(null); setStep('count'); setFilter('all'); setLoc(''); setId(n); };
  const act = (p: Promise<StocktakeDetail>) => void p.then(setD, fail);

  if (id == null) {
    return {
      main: (
        <>
          <div className="op-head">
            <div className="op-head-text"><b>{t('view.stocktakes')}</b><span>{t('countOf', { n: fmtCount(list.length, locale) })}</span></div>
            <button className="ou-btn" onClick={() => setDlg(true)}><Icon name="plus" />{t('newStocktake')}</button>
          </div>
          <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('view.stocktakes')}>
            {!list.length ? <div className="ou-empty"><Icon name="check" /><b>{t('empty.stocktakes')}</b><span>{t('emptyStocktakesHint')}</span></div> : (
              <table className="ou-table op-stocktakes">
                <colgroup><col className="op-c-po" /><col /><col className="op-c-status" /><col className="op-c-day" /><col className="op-c-hq" /></colgroup>
                <thead><tr><th>{t('col.number')}</th><th>{t('col.scope')}</th><th>{t('col.status')}</th><th>{t('col.created')}</th><th className="ou-num">{t('col.counted')}</th></tr></thead>
                <tbody>{list.map((s) => (
                  <tr key={s.id} data-stocktake={s.number} onClick={() => open(s.id)}>
                    <td className="ou-mono">{s.number}</td>
                    <td><button className="op-link" onClick={() => open(s.id)}>{scopeText(s, t)}</button>{s.name && <span className="op-dim"> · {s.name}</span>}</td>
                    <td><span className={`ou-badge ${s.status === 'booked' ? 'ou-ok' : 'ou-info'}`} data-status={s.status}>{t(`cstatus.${s.status}` as Key)}</span></td>
                    <td>{fmtDay(s.created_at, locale)}</td><td className="ou-num">{fmtCount(s.counted, locale)}</td>
                  </tr>
                ))}</tbody>
              </table>
            )}
          </div>
          {dlg && <NewDialog ctx={ctx} categories={ctx.categories} onClose={() => setDlg(false)} onSaved={(x) => { setDlg(false); open(x.stocktake.id); changed(); }} />}
        </>
      ),
      side: <p className="op-side-note">{t('openStocktake')}</p>,
    };
  }

  const input = (l: CountLine) => (
    <span className="op-bookqty"><QtyInput value={l.counted} label={t('countFor', { n: l.number, l: l.location })} onScan={(c) => void onCode(c)} onCommit={(q) => setCount(l.article_id, l.location_id, q, false)} /><span>{l.unit}</span></span>
  );
  const shown = lines.filter((l) => (filter === 'open' ? l.counted == null : filter === 'recount' ? l.state === 'recount' || l.state === 'conflict' : true));
  const now = last && (lines.find((l) => same(l, last)) ?? null);
  const checkRows = counting ? lines.filter((l) => l.counted != null && l.state !== 'same') : lines;
  const all = checkRows.filter((l) => l.state === 'difference' && !l.confirmed && l.line_id != null).map((l) => l.line_id!);
  const book = () => confirm({
    title: t('bookStocktakeTitle', { n: cur!.stocktake.number }), body: t('bookStocktakeBody', { c: sum.confirmed, o: sum.differences - sum.confirmed, u: sum.uncounted }),
    action: t(sum.differences ? 'bookDifferences' : 'finishStocktake'), danger: false,
    run: () => void api.bookStocktake(id, ctx.lang).then((x) => { setD(x); toast('ok', t('stocktakeBooked', { n: x.stocktake.number })); changed(); }, fail),
  });
  const more = (n: number) => n > MAX_ROWS && <p className="op-note">{t('truncated', { n: MAX_ROWS })}</p>;

  const countStep = (
    <>
      <form className="op-addbar" onSubmit={(e) => { e.preventDefault(); void onCode(code).then(() => { if (each) codeRef.current?.focus(); }); }}>
        <input ref={codeRef} className="ou-input ou-mono op-grow" aria-label={t('countCode')} placeholder={t('countCode')} value={code} spellCheck={false} onChange={(e) => setCode(e.target.value)} />
        {cur?.stocktake.location_id == null && places.length > 1 && (
          <select className="ou-select" aria-label={t('countAt')} value={loc} onChange={(e) => setLoc(e.target.value)}>
            <option value="">{t('allLocations')}</option>
            {places.map(([n, c]) => <option key={n} value={n}>{c}</option>)}
          </select>
        )}
        <label className="ou-check"><input type="checkbox" checked={each} onChange={(e) => setEach(e.target.checked)} />{t('eachScan')}</label>
        <select className="ou-select" aria-label={t('filterLines')} value={filter} onChange={(e) => setFilter(e.target.value as typeof filter)}>
          <option value="all">{t('showAll')}</option><option value="open">{t('showOpen')}</option><option value="recount">{t('showRecount')}</option>
        </select>
      </form>
      {now && (
        <div className="op-counted" ref={lastRef} data-counted={now.number} aria-live="polite">
          <span><b className="ou-mono">{now.number}</b> {now.name} <span className="op-dim">{placeOf(now)}</span></span>{input(now)}
        </div>
      )}
      <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('stepCount')}>
        {!shown.length ? <div className="ou-empty"><Icon name="check" /><b>{t('nothingToShow')}</b></div> : (
          <table className="ou-table op-count">
            <colgroup><col />{!blind && <col className="op-c-hq" />}<col className="op-c-in" /><col className="op-c-state" /><col className="op-c-x" /></colgroup>
            <thead><tr><th>{t('col.number')}</th>{!blind && <th className="ou-num">{t('col.expected')}</th>}<th className="ou-num">{t('col.counted')}</th><th>{t('col.status')}</th><th aria-label={t('delete')} /></tr></thead>
            <tbody>{shown.slice(0, MAX_ROWS).map((l) => (
              <tr key={`${l.article_id}-${l.location_id}`} data-count={l.number}>
                <ArticleCell l={l} />
                {!blind && <td className="ou-num">{fmtQty(l.expected, locale)}</td>}
                <td className="ou-num">{input(l)}</td>
                <td><StateBadge l={l} blind={blind} t={t} /></td>
                <td>{l.line_id != null && <button className="ou-icon-btn op-rowbtn" aria-label={t('clearCount', { n: l.number })} title={t('clearCount', { n: l.number })} onClick={() => act(api.clearCount(l.line_id!))}>×</button>}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
      {more(shown.length)}
    </>
  );

  const checkStep = (
    <>
      <div className="op-sumbar" data-testid="count-sum">
        <span>{sum.differences ? t('diffSummary', { n: sum.differences, c: sum.confirmed }) : t('noDifferences')}</span>
        {sum.differences > 0 && <span>{t('diffValue', { v: moneyText(sum.value, locale) })}</span>}
        {counting && sum.confirmed > 0 && <span>{t('confirmedValue', { v: moneyText(sum.confirmedValue, locale) })}</span>}
        <span className="ou-grow" />
        {counting && all.length > 0 && <button className="ou-btn" title={t('confirmAllHint')} onClick={() => act(api.confirmCounts(id, all, true))}>{t('confirmAll')}</button>}
        {counting && <button className="ou-btn ou-primary" disabled={lines.length === sum.uncounted || (sum.differences > 0 && !sum.confirmed)} onClick={book}>{t(sum.differences ? 'bookDifferences' : 'finishStocktake')}</button>}
      </div>
      <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t('stepCheck')}>
        {!checkRows.length ? <div className="ou-empty"><Icon name="check" /><b>{t('noDifferences')}</b></div> : (
          <table className="ou-table op-check">
            <colgroup><col /><col className="op-c-hq" /><col className="op-c-hq" /><col className="op-c-diff" /><col className="op-c-price" /><col className="op-c-state" />{counting && <col className="op-c-x" />}</colgroup>
            <thead><tr><th>{t('col.number')}</th><th className="ou-num">{t('col.expected')}</th><th className="ou-num">{t('col.counted')}</th><th className="ou-num">{t('col.difference')}</th><th className="ou-num">{t('col.value')}</th><th>{t('col.status')}</th>{counting && <th aria-label={t('recountShort')} />}</tr></thead>
            <tbody>{checkRows.slice(0, MAX_ROWS).map((l) => {
              const can = l.state === 'difference' || l.state === 'moved';
              const hint = l.state === 'moved' ? t('movedHint', { q: fmtDelta(l.moved, locale), u: l.unit }) : l.state === 'conflict' ? t('conflictHint') : undefined;
              return (
                <tr key={`${l.article_id}-${l.location_id}`} data-check={l.number}>
                  <ArticleCell l={l}>{counting && <input type="checkbox" className="op-confirm" aria-label={t('confirmLine', { n: l.number })} disabled={!can} checked={can && l.confirmed} onChange={(e) => act(api.confirmCounts(id, [l.line_id!], e.target.checked))} />}</ArticleCell>
                  <td className="ou-num">{fmtQty(l.expected, locale)}</td><td className="ou-num">{l.counted == null ? '' : fmtQty(l.counted, locale)}</td>
                  <td className="ou-num op-diff">{l.difference == null ? '' : `${fmtDelta(l.difference, locale)} ${l.unit}`}</td>
                  <td className="ou-num">{l.value == null ? '' : fmtMoney(l.value, l.currency, locale)}</td>
                  <td title={hint}><StateBadge l={l} blind={false} t={t} />{hint && <span className="op-hintline">{hint}</span>}</td>
                  {counting && <td>{l.state === 'recount'
                    ? <button className="ou-icon-btn op-rowbtn" aria-label={t('unmarkRecount', { n: l.number })} title={t('unmarkRecount', { n: l.number })} onClick={() => act(api.recount(l.line_id!, false))}><Icon name="undo" /></button>
                    : <button className="ou-icon-btn op-rowbtn" aria-label={t('markRecount', { n: l.number })} title={t('markRecount', { n: l.number })} onClick={() => act(api.recount(l.line_id!, true))}><Icon name="refresh" /></button>}</td>}
                </tr>
              );
            })}</tbody>
          </table>
        )}
      </div>
      {more(checkRows.length)}
    </>
  );

  const main = (
    <>
      <div className="op-head op-head-wrap">
        <button className="ou-btn" onClick={() => { setId(null); setD(null); }}>‹ {t('back')}</button>
        <div className="op-head-text"><b>{cur ? scopeText(cur.stocktake, t) : ''}</b><span>{cur && `${cur.stocktake.number} · ${t('countProgress', { c: fmtCount(lines.length - sum.uncounted, locale), n: fmtCount(lines.length, locale) })}`}</span></div>
        {counting && <button className={`ou-btn${step === 'count' ? ' op-on' : ''}`} aria-pressed={step === 'count'} onClick={() => setStep('count')}>{t('stepCount')}</button>}
        {counting && <button className={`ou-btn${step === 'check' ? ' op-on' : ''}`} aria-pressed={step === 'check'} onClick={() => { setStep('check'); act(chain.current.then(() => api.stocktake(id))); }}>{t('stepCheck')}</button>}
      </div>
      {cur && (counting && step === 'count' ? countStep : checkStep)}
    </>
  );
  const side = cur ? (
    <div className="op-details-body" data-stocktake-detail={cur.stocktake.number}>
      <div className="op-dhead"><b className="ou-mono">{cur.stocktake.number}</b><span>{cur.stocktake.name}</span></div>
      <div className="ou-props op-props">
        <span className="ou-key">{t('col.scope')}</span><span className="ou-val">{scopeText(cur.stocktake, t)}</span>
        <span className="ou-key">{t('col.status')}</span><span className="ou-val">{t(`cstatus.${cur.stocktake.status}` as Key)}</span>
        <span className="ou-key">{t('col.created')}</span><span className="ou-val">{fmtDate(cur.stocktake.created_at, locale)}</span>
        {cur.stocktake.booked_at && <><span className="ou-key">{t('cstatus.booked')}</span><span className="ou-val">{fmtDate(cur.stocktake.booked_at, locale)}</span></>}
      </div>
      {counting && <label className="ou-check"><input type="checkbox" checked={cur.stocktake.blind} onChange={(e) => void api.setBlind(id, e.target.checked).then((s) => setD((x) => x && { ...x, stocktake: s }), fail)} />{t('blindLabel')}</label>}
      <p className="op-side-note">{t('stocktakeHelp')}</p>
      <ExportBox ctx={ctx} run={(p) => api.exportStocktake(id, p)} />
      {counting && <div className="op-actions"><button className="ou-btn ou-danger" onClick={() => confirm({ title: t('deleteStocktakeTitle', { n: cur.stocktake.number }), body: t('deleteStocktakeBody'), action: t('deleteStocktake'), danger: true, run: () => void api.deleteStocktake(id).then(() => { setId(null); setD(null); changed(); }, fail) })}>{t('deleteStocktake')}</button></div>}
    </div>
  ) : null;
  return { main, side };
}
