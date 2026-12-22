import { useEffect, useMemo, useState } from 'react';
import {
  api, parseError, type ApiError, type Article, type Currency, type Location, type OrderDetail, type OrderLine, type ReceiveLine, type Supplier, type SupplierArticle,
} from './api';
import { Field, fieldError, Modal, type TErr } from './dialogs';
import type { Key, Tr } from './i18n';
import { fmtMoney, fmtQty, isMoney, isQty, overReceipt, parseQty, type Locale } from './model';

export function StatusBadge({ s, t }: { s: string; t: Tr }) {
  const cls = s === 'received' ? ' ou-ok' : s === 'partial' ? ' ou-warn' : s === 'ordered' ? ' ou-info' : '';
  return <span className={`ou-badge op-st-${s}${cls}`} data-status={s}>{t(`status.${s}` as Key)}</span>;
}

export function OrderDialog({ t, tErr, suppliers, onClose, onSaved }: { t: Tr; tErr: TErr; suppliers: Supplier[]; onClose: () => void; onSaved: (id: number) => void }) {
  const [f, setF] = useState({ supplier_id: suppliers.length === 1 ? String(suppliers[0].id) : '', currency: 'CHF', reference: '', notes: '' });
  const [err, setErr] = useState<ApiError | null>(null);
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((x) => ({ ...x, [k]: e.target.value }));
  const save = async () => {
    if (!f.supplier_id) return;
    try { onSaved((await api.saveOrder({ ...f, supplier_id: Number(f.supplier_id) })).id); } catch (e) { setErr(parseError(e)); }
  };
  return (
    <Modal id="order" title={t('newOrder')} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!f.supplier_id}>{t('createOrder')}</button></>}>
      {!suppliers.length && <div className="ou-inline-msg ou-warn" role="alert">{t('needSupplier')}</div>}
      {err && !['supplier_id', 'currency', 'reference'].includes(String(err.params.field)) && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="op-form">
        <Field label={`${t('field.supplier')} *`} error={fieldError(err, 'supplier_id', tErr)}>
          <select className="ou-select" aria-label={t('field.supplier')} value={f.supplier_id} onChange={set('supplier_id')} autoFocus>
            <option value="" disabled>{t('choose')}</option>
            {suppliers.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
          </select>
        </Field>
        <Field label={t('field.currency')} error={fieldError(err, 'currency', tErr)}>
          <select className="ou-select" aria-label={t('field.currency')} value={f.currency} onChange={set('currency')}><option value="CHF">CHF</option><option value="EUR">EUR</option></select>
        </Field>
        <Field label={t('field.reference')} error={fieldError(err, 'reference', tErr)} wide hint={t('orderReferenceHint')}><input className="ou-input" aria-label={t('field.reference')} value={f.reference} onChange={set('reference')} /></Field>
        <Field label={t('field.notes')} wide><textarea className="ou-textarea" aria-label={t('field.notes')} rows={3} value={f.notes} onChange={set('notes')} /></Field>
      </div>
    </Modal>
  );
}

export function LineDialog({ t, tErr, locale, order, articles, onClose, onSaved }: {
  t: Tr; tErr: TErr; locale: Locale; order: OrderDetail['order']; articles: Article[]; onClose: () => void; onSaved: () => void;
}) {
  const [number, setNumber] = useState('');
  const [qty, setQty] = useState('');
  const [price, setPrice] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  const [offer, setOffer] = useState<SupplierArticle | null>(null);
  const article = useMemo(() => articles.find((a) => a.number.toLowerCase() === number.trim().toLowerCase()) ?? null, [articles, number]);
  useEffect(() => {
    setOffer(null);
    if (!article) return;
    let live = true;
    api.supplierArticles({ article_id: article.id, supplier_id: order.supplier_id }).then((l) => live && setOffer(l[0] ?? null), () => undefined);
    return () => { live = false; };
  }, [article?.id, order.supplier_id]);
  const qtyOk = isQty(qty) && parseQty(qty) > 0;
  const priceOk = isMoney(price);
  const valid = !!article && qtyOk && priceOk;
  const save = async () => {
    if (!valid || !article) return;
    try {
      await api.saveOrderLine({ order_id: order.id, article_id: article.id, qty, unit_price: price.trim() || null });
      onSaved();
    } catch (e) { setErr(parseError(e)); }
  };
  const offerText = offer && offer.price != null && offer.currency === order.currency
    ? t('supplierPriceDefault', { p: fmtMoney(offer.price, offer.currency, locale), d: offer.price_date ?? '' })
    : offer && offer.price != null ? t('supplierPriceOtherCurrency', { c: offer.currency }) : t('noSupplierPrice');
  return (
    <Modal id="line" title={t('addLineTitle', { o: order.number })} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!valid}>{t('addLine')}</button></>}>
      {err && !['qty', 'unit_price', 'article_id'].includes(String(err.params.field)) && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="op-form">
        <Field label={`${t('field.number')} *`} error={fieldError(err, 'article_id', tErr) ?? (number.trim() && !article ? t('unknownArticle') : undefined)} wide
          hint={article ? `${article.name} · ${t('inStock', { q: fmtQty(article.stock, locale), u: article.unit })}` : undefined}>
          <input className="ou-input ou-mono" aria-label={t('field.number')} list="op-order-articles" value={number} onChange={(e) => setNumber(e.target.value)} autoFocus spellCheck={false} />
          <datalist id="op-order-articles">{articles.filter((a) => !a.archived).slice(0, 500).map((a) => <option key={a.id} value={a.number}>{a.name}</option>)}</datalist>
        </Field>
        <Field label={`${t('field.qty')} *`} error={fieldError(err, 'qty', tErr) ?? (qty && !qtyOk ? t('invalidQty') : undefined)}>
          <input className="ou-input op-numin" aria-label={t('field.qty')} inputMode="decimal" value={qty} onChange={(e) => setQty(e.target.value)} />
        </Field>
        <Field label={t('unitPrice', { c: order.currency })} error={fieldError(err, 'unit_price', tErr) ?? (priceOk ? undefined : t('invalidPrice'))} hint={article ? offerText : undefined}>
          <input className="ou-input op-numin" aria-label={t('field.unit_price')} inputMode="decimal" value={price} onChange={(e) => setPrice(e.target.value)} />
        </Field>
      </div>
    </Modal>
  );
}

export function ReceiveDialog({ t, tErr, locale, detail, locations, onClose, onDone }: {
  t: Tr; tErr: TErr; locale: Locale; detail: OrderDetail; locations: Location[]; onClose: () => void; onDone: (msg: string) => void;
}) {
  const fallback = locations[0]?.id ?? 0;
  const [rows, setRows] = useState(() => detail.lines.map((l) => ({ line: l, qty: l.open > 0 ? String(l.open) : '', loc: String(l.location_id ?? fallback) })));
  const [confirmOver, setConfirmOver] = useState(false);
  const [reference, setReference] = useState('');
  const [note, setNote] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const parsed = rows.map((r) => ({ ...r, ok: r.qty.trim() === '' || isQty(r.qty), n: r.qty.trim() === '' || !isQty(r.qty) ? 0 : parseQty(r.qty) }));
  const over = parsed.filter((r) => r.n > 0 && overReceipt(r.line, r.n) > 0);
  const any = parsed.some((r) => r.n > 0);
  const valid = any && parsed.every((r) => r.ok && (r.n === 0 || !!r.loc)) && (!over.length || confirmOver);
  const set = (i: number, k: 'qty' | 'loc', v: string) => setRows((l) => l.map((r, j) => (j === i ? { ...r, [k]: v } : r)));
  const submit = async () => {
    if (!valid || busy) return;
    setBusy(true);
    const lines: ReceiveLine[] = parsed.filter((r) => r.n > 0).map((r) => ({ line_id: r.line.id, qty: r.qty, location_id: Number(r.loc) }));
    try {
      const r = await api.receiveOrder(detail.order.id, lines, confirmOver, reference, note);
      onDone(t('receivedMsg', { n: lines.length, o: r.order.number, s: t(`status.${r.order.status}` as Key) }));
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="receive" title={t('receiveTitle', { o: detail.order.number })} onClose={onClose} className="op-wide-dlg" onSubmit={() => void submit()}
      footer={<><span className="op-foot-note">{t('receiveNote')}</span><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!valid || busy}>{t('bookReceipt')}</button></>}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      {!locations.length && <div className="ou-inline-msg ou-warn" role="alert">{t('needLocation')}</div>}
      <div className="op-preview-wrap">
        <table className="ou-table ou-dense op-receive">
          <thead><tr><th>{t('col.number')}</th><th>{t('col.name')}</th><th className="ou-num">{t('col.ordered')}</th><th className="ou-num">{t('col.received')}</th><th className="ou-num">{t('col.receiveNow')}</th><th>{t('toLocation')}</th></tr></thead>
          <tbody>{parsed.map((r, i) => (
            <tr key={r.line.id} className={r.n > 0 && overReceipt(r.line, r.n) > 0 ? 'op-over-row' : undefined}>
              <td className="ou-mono">{r.line.number}</td>
              <td title={r.line.name}>{r.line.name}</td>
              <td className="ou-num">{fmtQty(r.line.qty, locale)} {r.line.unit}</td>
              <td className="ou-num">{fmtQty(r.line.received, locale)}</td>
              <td><input className="ou-input op-numin" aria-label={t('receiveQtyFor', { n: r.line.number })} aria-invalid={!r.ok} inputMode="decimal" value={rows[i].qty} onChange={(e) => set(i, 'qty', e.target.value)} /></td>
              <td>
                <select className="ou-select" aria-label={t('locationFor', { n: r.line.number })} value={rows[i].loc} onChange={(e) => set(i, 'loc', e.target.value)}>
                  {locations.map((l) => <option key={l.id} value={l.id}>{l.code}</option>)}
                </select>
              </td>
            </tr>
          ))}</tbody>
        </table>
      </div>
      {over.length > 0 && (
        <div className="ou-inline-msg ou-warn op-over" role="alert">
          <div className="op-section">
            <span>{t('overWarn', { l: over.map((r) => `${r.line.number} (+${fmtQty(overReceipt(r.line, r.n), locale)} ${r.line.unit})`).join(', ') })}</span>
            <label className="ou-check"><input type="checkbox" checked={confirmOver} onChange={(e) => setConfirmOver(e.target.checked)} data-testid="confirm-over" />{t('confirmOver')}</label>
          </div>
        </div>
      )}
      <div className="op-form">
        <Field label={t('deliveryNote')}><input className="ou-input" aria-label={t('deliveryNote')} value={reference} onChange={(e) => setReference(e.target.value)} /></Field>
        <Field label={t('field.note')}><input className="ou-input" aria-label={t('field.note')} value={note} onChange={(e) => setNote(e.target.value)} /></Field>
      </div>
    </Modal>
  );
}

export function SupplierArticleDialog({ t, tErr, article, item, suppliers, onClose, onSaved }: {
  t: Tr; tErr: TErr; article: Article; item: SupplierArticle | null; suppliers: Supplier[]; onClose: () => void; onSaved: () => void;
}) {
  const [f, setF] = useState(() => ({
    supplier_id: item ? String(item.supplier_id) : '', supplier_number: item?.supplier_number ?? '', price: item?.price == null ? '' : item.price.toFixed(2),
    currency: (item?.currency ?? article.currency) as Currency, price_date: item?.price_date ?? '', notes: item?.notes ?? '',
  }));
  const [err, setErr] = useState<ApiError | null>(null);
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((x) => ({ ...x, [k]: e.target.value }));
  const priceOk = isMoney(f.price);
  const dateNeeded = f.price.trim() !== '' && !f.price_date;
  const valid = !!f.supplier_id && priceOk && !dateNeeded;
  const save = async () => {
    if (!valid) return;
    try {
      await api.saveSupplierArticle({ ...f, id: item?.id ?? null, article_id: article.id, supplier_id: Number(f.supplier_id), price: f.price.trim() || null, price_date: f.price_date || null });
      onSaved();
    } catch (e) { setErr(parseError(e)); }
  };
  const fe = (k: string) => fieldError(err, k, tErr);
  return (
    <Modal id="supplier-article" title={t('supplierPriceTitle', { n: article.number })} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!valid}>{t('save')}</button></>}>
      {err && !['supplier_id', 'price', 'price_date', 'supplier_number', 'currency'].includes(String(err.params.field)) && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="op-form">
        <Field label={`${t('field.supplier')} *`} error={fe('supplier_id')}>
          <select className="ou-select" aria-label={t('field.supplier')} value={f.supplier_id} onChange={set('supplier_id')} disabled={!!item} autoFocus={!item}>
            <option value="" disabled>{t('choose')}</option>
            {suppliers.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
          </select>
        </Field>
        <Field label={t('field.supplier_number')} error={fe('supplier_number')}><input className="ou-input ou-mono" aria-label={t('field.supplier_number')} value={f.supplier_number} onChange={set('supplier_number')} spellCheck={false} /></Field>
        <Field label={t('field.price')} error={fe('price') ?? fe('currency') ?? (priceOk ? undefined : t('invalidPrice'))}>
          <div className="op-price">
            <input className="ou-input op-numin" aria-label={t('field.price')} inputMode="decimal" value={f.price} onChange={set('price')} />
            <select className="ou-select" aria-label={t('field.currency')} value={f.currency} onChange={set('currency')}><option value="CHF">CHF</option><option value="EUR">EUR</option></select>
          </div>
        </Field>
        <Field label={t('field.price_date')} error={fe('price_date') ?? (dateNeeded ? t('priceDateNeeded') : undefined)}>
          <input className="ou-input" type="date" aria-label={t('field.price_date')} value={f.price_date} onChange={set('price_date')} />
        </Field>
        <Field label={t('field.notes')} wide><input className="ou-input" aria-label={t('field.notes')} value={f.notes} onChange={set('notes')} /></Field>
      </div>
    </Modal>
  );
}

export function LinesTable({ t, locale, lines, currency, onDelete }: { t: Tr; locale: Locale; lines: OrderLine[]; currency: Currency; onDelete?: (l: OrderLine) => void }) {
  return (
    <table className="ou-table ou-dense op-lines">
      <thead><tr><th>{t('col.number')}</th><th className="ou-num">{t('col.ordered')}</th><th className="ou-num">{t('col.received')}</th><th className="ou-num">{t('col.price')}</th>{onDelete && <th aria-label={t('delete')} />}</tr></thead>
      <tbody>{lines.map((l) => (
        <tr key={l.id} title={`${l.number} ${l.name}${l.supplier_number ? ` · ${l.supplier_number}` : ''}`} data-line={l.number}>
          <td><span className="ou-mono">{l.number}</span> <span className="op-dim">{l.name}</span></td>
          <td className="ou-num">{fmtQty(l.qty, locale)} {l.unit}</td>
          <td className={`ou-num${l.received > l.qty ? ' op-warn' : ''}`}>{fmtQty(l.received, locale)}</td>
          <td className="ou-num">{l.unit_price == null ? <span className="op-dim">{t('noPriceShort')}</span> : fmtMoney(l.unit_price, currency, locale)}</td>
          {onDelete && <td><button className="ou-icon-btn op-rowbtn" aria-label={t('removeLine', { n: l.number })} title={t('removeLine', { n: l.number })} onClick={() => onDelete(l)}>×</button></td>}
        </tr>
      ))}</tbody>
    </table>
  );
}
