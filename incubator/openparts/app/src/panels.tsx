import { useCallback, useEffect, useState } from 'react';
import { api, type Article, type Attachment, type AttachmentKind, type AttachmentReport, type Order, type SupplierArticle } from './api';
import { PathInput, type Notify, type TErr } from './dialogs';
import type { Key, Tr } from './i18n';
import { fmtBytes, fmtDay, fmtMoney, fmtQty, type Locale } from './model';
import { StatusBadge } from './purchasing';
import { Icon, type ConfirmSpec } from './ui';

export function SuppliersTab({ t, tErr, locale, article, version, onEdit, onOpenOrder, confirm, toast }: {
  t: Tr; tErr: TErr; locale: Locale; article: Article; version: number; onEdit: (item: SupplierArticle | null) => void; onOpenOrder: (id: number) => void;
  confirm: (c: ConfirmSpec) => void; toast: Notify;
}) {
  const [items, setItems] = useState<SupplierArticle[] | null>(null);
  const [orders, setOrders] = useState<Order[]>([]);
  const load = useCallback(async () => {
    try {
      const [a, o] = await Promise.all([api.supplierArticles({ article_id: article.id }), api.orders({ article_id: article.id })]);
      setItems(a); setOrders(o);
    } catch (e) { toast('error', t('failed'), tErr(e)); }
  }, [article.id, t, tErr, toast]);
  useEffect(() => { void load(); }, [load, version, article.updated_at]);
  const del = (x: SupplierArticle) => confirm({
    title: t('removeSupplierPriceTitle', { s: x.supplier }), body: t('removeSupplierPriceBody'), action: t('delete'), danger: true,
    run: () => void api.deleteSupplierArticle(x.id).then(load, (e) => toast('error', t('failed'), tErr(e))),
  });
  if (!items) return <span className="ou-spinner" />;
  return (
    <div className="op-tabpad">
      <div className="op-row">
        <b className="op-grow">{t('supplierPrices')}</b>
        <button className="ou-btn" onClick={() => onEdit(null)}><Icon name="plus" />{t('addSupplierPrice')}</button>
      </div>
      {items.length ? (
        <table className="ou-table ou-dense op-supprices">
          <thead><tr><th>{t('field.supplier')}</th><th>{t('col.supplierNo')}</th><th className="ou-num">{t('col.price')}</th><th>{t('col.priceDate')}</th></tr></thead>
          <tbody>{items.map((x) => (
            <tr key={x.id} data-supplier={x.supplier} onDoubleClick={() => onEdit(x)} onContextMenu={(e) => { e.preventDefault(); del(x); }} title={x.notes || undefined}>
              <td>{x.supplier}{x.main && <span className="ou-badge op-main-badge">{t('mainSupplier')}</span>}</td>
              <td className="ou-mono">{x.supplier_number || '–'}</td>
              <td className="ou-num">{x.price == null ? <span className="op-dim">{t('noPriceShort')}</span> : fmtMoney(x.price, x.currency, locale)}</td>
              <td>{x.price_date ? fmtDay(Date.parse(`${x.price_date}T12:00:00`), locale) : '–'}
                <span className="op-rowacts">
                  <button className="ou-icon-btn op-rowbtn" aria-label={t('edit')} title={t('edit')} onClick={() => onEdit(x)}><Icon name="pencil" /></button>
                  {!x.main && <button className="ou-icon-btn op-rowbtn" aria-label={t('delete')} title={t('delete')} onClick={() => del(x)}><Icon name="trash" /></button>}
                </span>
              </td>
            </tr>
          ))}</tbody>
        </table>
      ) : <p className="op-side-note op-flat">{t('noSupplierPrices')}</p>}
      <p className="op-side-note op-flat">{t('supplierPricesHint')}</p>
      <b>{t('ordersForArticle')}</b>
      {orders.length ? (
        <table className="ou-table ou-dense op-art-orders">
          <thead><tr><th>{t('col.order')}</th><th>{t('col.status')}</th><th>{t('field.supplier')}</th></tr></thead>
          <tbody>{orders.map((o) => (
            <tr key={o.id} onClick={() => onOpenOrder(o.id)}><td className="ou-mono">{o.number}</td><td><StatusBadge s={o.status} t={t} /></td><td>{o.supplier}</td></tr>
          ))}</tbody>
        </table>
      ) : <p className="op-side-note op-flat">{t('noOrdersForArticle')}</p>}
    </div>
  );
}

const KINDS: AttachmentKind[] = ['datasheet', 'image', 'other'];

export function FilesTab({ t, tErr, locale, article, onChanged, confirm, toast }: {
  t: Tr; tErr: TErr; locale: Locale; article: Article; onChanged: () => void; confirm: (c: ConfirmSpec) => void; toast: Notify;
}) {
  const [items, setItems] = useState<Attachment[] | null>(null);
  const [path, setPath] = useState('');
  const [kind, setKind] = useState<AttachmentKind | ''>('');
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<AttachmentReport | null>(null);
  const [preview, setPreview] = useState<{ id: number; data: string } | null>(null);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);
  const load = useCallback(async () => {
    try { setItems(await api.attachments(article.id)); } catch (e) { fail(e); }
  }, [article.id, fail]);
  useEffect(() => { setReport(null); setPreview(null); void load(); }, [load]);
  const add = async () => {
    if (!path.trim() || busy) return;
    setBusy(true);
    try {
      const a = await api.addAttachment(article.id, path.trim(), kind || null, note);
      toast('ok', t('attachmentAdded', { n: a.name }), t('attachmentHash', { h: a.sha256.slice(0, 16) }));
      setPath(''); setNote(''); setReport(null);
      await load(); onChanged();
    } catch (e) { fail(e); } finally { setBusy(false); }
  };
  const remove = (a: Attachment) => confirm({
    title: t('removeAttachmentTitle', { n: a.name }), body: t('removeAttachmentBody'), action: t('remove'), danger: true,
    run: () => void api.removeAttachment(a.id).then(async () => { toast('ok', t('attachmentRemoved', { n: a.name })); setPreview(null); setReport(null); await load(); onChanged(); }, fail),
  });
  const open = async (a: Attachment) => {
    try { const p = await api.openAttachment(a.id); toast('info', t('attachmentOpened', { n: a.name }), p); } catch (e) { fail(e); }
  };
  const show = async (a: Attachment) => {
    if (preview?.id === a.id) { setPreview(null); return; }
    try { const d = await api.attachmentData(a.id); setPreview({ id: a.id, data: d.data }); } catch (e) { fail(e); }
  };
  const verify = async () => {
    try {
      const r = await api.verifyAttachments(article.id);
      setReport(r);
      toast(r.ok ? 'ok' : 'error', r.ok ? t('filesOk') : t('filesBad'), t('filesDetail', { c: r.checked, m: r.missing, x: r.changed }));
    } catch (e) { fail(e); }
  };
  const statusOf = (id: number) => report?.items.find((i) => i.id === id)?.status;
  if (!items) return <span className="ou-spinner" />;
  return (
    <div className="op-tabpad">
      <div className="op-row">
        <b className="op-grow">{t('filesTitle', { n: items.length })}</b>
        <button className="ou-btn" disabled={!items.length} onClick={() => void verify()}><Icon name="shield" />{t('verifyFiles')}</button>
      </div>
      {items.length ? (
        <table className="ou-table ou-dense op-files">
          <thead><tr><th>{t('col.file')}</th><th>{t('col.kind')}</th><th className="ou-num">{t('col.size')}</th><th aria-label={t('actions')} /></tr></thead>
          <tbody>{items.map((a) => {
            const st = statusOf(a.id);
            return (
              <tr key={a.id} data-file={a.name} title={`SHA-256 ${a.sha256}${a.note ? `\n${a.note}` : ''}\n${t('addedOn', { d: fmtDay(a.added_at, locale) })}`}>
                <td>{st && st !== 'ok' && <span className="ou-badge ou-error op-filestate">{t(`file.${st}` as Key)}</span>}{st === 'ok' && <span className="ou-dot ou-ok op-lowdot" title={t('file.ok')} />}{a.name}</td>
                <td>{t(`akind.${a.kind}` as Key)}</td>
                <td className="ou-num">{fmtBytes(a.size, locale)}</td>
                <td className="op-rowacts">
                  {a.kind === 'image' && <button className="ou-icon-btn op-rowbtn" aria-label={t('preview')} title={t('preview')} aria-pressed={preview?.id === a.id} onClick={() => void show(a)}><Icon name="search" /></button>}
                  <button className="ou-icon-btn op-rowbtn" aria-label={t('openFile', { n: a.name })} title={t('openFile', { n: a.name })} onClick={() => void open(a)}><Icon name="open" /></button>
                  <button className="ou-icon-btn op-rowbtn" aria-label={t('removeFile', { n: a.name })} title={t('removeFile', { n: a.name })} onClick={() => remove(a)}><Icon name="trash" /></button>
                </td>
              </tr>
            );
          })}</tbody>
        </table>
      ) : <p className="op-side-note op-flat">{t('noFiles')}</p>}
      {preview && <img className="op-file-preview" src={preview.data} alt={t('previewAlt')} />}
      <div className="op-section op-addfile">
        <b>{t('addFile')}</b>
        <PathInput t={t} value={path} onChange={setPath} placeholder={t('filePathPlaceholder')} label={t('field.path')} browse={() => api.pickFile('attachment')} testid="attach-path" />
        <div className="op-row">
          <select className="ou-select" aria-label={t('col.kind')} value={kind} onChange={(e) => setKind(e.target.value as AttachmentKind | '')}>
            <option value="">{t('akind.auto')}</option>
            {KINDS.map((k) => <option key={k} value={k}>{t(`akind.${k}` as Key)}</option>)}
          </select>
          <input className="ou-input op-grow" aria-label={t('field.note')} placeholder={t('field.note')} value={note} onChange={(e) => setNote(e.target.value)} />
          <button className="ou-btn ou-primary" disabled={!path.trim() || busy} onClick={() => void add()}>{t('copyIn')}</button>
        </div>
        <p className="op-side-note op-flat">{t('filesHint')}</p>
      </div>
    </div>
  );
}

export function OnOrder({ t, locale, a }: { t: Tr; locale: Locale; a: Article }) {
  return a.on_order > 0 ? <>{fmtQty(a.on_order, locale)} {a.unit}</> : <span className="op-dim">{t('nothingOnOrder')}</span>;
}
