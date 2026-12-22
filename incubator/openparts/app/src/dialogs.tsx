import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  api, isDesktop, parseError, type ApiError, type Article, type ExportKind, type ImportPreview, type Location, type MoveKind, type MoveRequest,
  type StockLine, type Supplier,
} from './api';
import type { Key, Tr } from './i18n';
import { basename, checkGtin, fmtQty, isMoney, isQty, parseQty, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog op-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
      <header id={`${id}-title`}>{title}</header>
      {onSubmit ? (
        <form onSubmit={(e) => { e.preventDefault(); onSubmit(); }} noValidate>
          {body}
          <footer>{footer}</footer>
        </form>
      ) : (<>{body}<footer>{footer}</footer></>)}
    </dialog>
  );
}

export function Field({ label, error, children, wide, hint }: { label: string; error?: string; children: ReactNode; wide?: boolean; hint?: string }) {
  return (
    <label className={`ou-field op-field${wide ? ' op-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

export function fieldError(err: ApiError | null, field: string, tErr: TErr) {
  return err && err.params.field === field ? tErr(err) : undefined;
}

export function PathInput({ value, onChange, placeholder, browse, label, t, testid }: {
  value: string; onChange: (v: string) => void; placeholder: string; browse: () => Promise<string | null>; label: string; t: Tr; testid: string;
}) {
  return (
    <div className="op-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && (
        <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p))}><Icon name="folder" />{t('browse')}</button>
      )}
    </div>
  );
}

const UNITS = ['pcs', 'm', 'cm', 'mm', 'l', 'ml', 'kg', 'g', 'set', 'pair', 'box', 'roll'];

export function ArticleDialog({ t, tErr, article, initialNumber, locations, suppliers, categories, onClose, onSaved }: {
  t: Tr; tErr: TErr; article: Article | null; initialNumber?: string; locations: Location[]; suppliers: Supplier[]; categories: string[];
  onClose: () => void; onSaved: (a: Article) => void;
}) {
  const s = (v: string | number | null | undefined) => (v == null ? '' : String(v));
  const [f, setF] = useState(() => ({
    number: article?.number ?? initialNumber ?? '', name: s(article?.name), category: s(article?.category), manufacturer: s(article?.manufacturer),
    manufacturer_number: s(article?.manufacturer_number), supplier_id: s(article?.supplier_id), supplier_number: s(article?.supplier_number),
    unit: article?.unit ?? 'pcs', location_id: s(article?.location_id), bin: s(article?.bin), min_stock: s(article?.min_stock || ''),
    price: article?.price == null ? '' : article.price.toFixed(2), currency: article?.currency ?? 'CHF', barcode: s(article?.barcode), gtin: s(article?.gtin), notes: s(article?.notes),
  }));
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((x) => ({ ...x, [k]: e.target.value }));
  const minOk = f.min_stock.trim() === '' || isQty(f.min_stock);
  const priceOk = isMoney(f.price);
  const gtin = checkGtin(f.gtin);
  const gtinOk = gtin.state === 'empty' || gtin.state === 'ok';
  const gtinMsg = gtin.state === 'format' ? t('gtinFormat', { n: gtin.length }) : gtin.state === 'check' ? t('gtinCheck', { g: gtin.got, e: gtin.expected }) : undefined;
  const valid = f.number.trim() !== '' && f.name.trim() !== '' && minOk && priceOk && gtinOk;
  const save = async () => {
    if (!valid || busy) return;
    setBusy(true);
    try {
      const a = await api.saveArticle({
        ...f, id: article?.id ?? null, supplier_id: f.supplier_id ? Number(f.supplier_id) : null, location_id: f.location_id ? Number(f.location_id) : null,
        min_stock: f.min_stock.trim() || null, price: f.price.trim() || null, gtin: f.gtin.trim() || null,
      });
      onSaved(a);
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const fe = (k: string) => fieldError(err, k, tErr);
  return (
    <Modal id="article" title={article ? t('editArticleTitle', { n: article.number }) : t('newArticle')} onClose={onClose} className="op-article-dlg" onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!valid || busy}>{t('save')}</button></>}>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="op-form">
        <Field label={`${t('field.number')} *`} error={fe('number')}><input className="ou-input" aria-label={t('field.number')} value={f.number} onChange={set('number')} autoFocus={!article} spellCheck={false} /></Field>
        <Field label={`${t('field.name')} *`} error={fe('name')}><input className="ou-input" aria-label={t('field.name')} value={f.name} onChange={set('name')} autoFocus={!!article} /></Field>
        <Field label={t('field.category')} error={fe('category')}>
          <input className="ou-input" aria-label={t('field.category')} value={f.category} onChange={set('category')} list="op-categories" />
          <datalist id="op-categories">{categories.map((c) => <option key={c} value={c} />)}</datalist>
        </Field>
        <Field label={t('field.unit')} error={fe('unit')}>
          <input className="ou-input" aria-label={t('field.unit')} value={f.unit} onChange={set('unit')} list="op-units" />
          <datalist id="op-units">{UNITS.map((u) => <option key={u} value={u} />)}</datalist>
        </Field>
        <Field label={t('field.manufacturer')} error={fe('manufacturer')}><input className="ou-input" aria-label={t('field.manufacturer')} value={f.manufacturer} onChange={set('manufacturer')} /></Field>
        <Field label={t('field.manufacturer_number')} error={fe('manufacturer_number')}><input className="ou-input" aria-label={t('field.manufacturer_number')} value={f.manufacturer_number} onChange={set('manufacturer_number')} spellCheck={false} /></Field>
        <Field label={t('field.supplier')} error={fe('supplier')}>
          <select className="ou-select" aria-label={t('field.supplier')} value={f.supplier_id} onChange={set('supplier_id')}>
            <option value="">{t('none')}</option>
            {suppliers.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
          </select>
        </Field>
        <Field label={t('field.supplier_number')} error={fe('supplier_number')}><input className="ou-input" aria-label={t('field.supplier_number')} value={f.supplier_number} onChange={set('supplier_number')} spellCheck={false} /></Field>
        <Field label={t('field.location')} error={fe('location')}>
          <select className="ou-select" aria-label={t('field.location')} value={f.location_id} onChange={set('location_id')}>
            <option value="">{t('none')}</option>
            {locations.map((l) => <option key={l.id} value={l.id}>{l.code}{l.name ? ` – ${l.name}` : ''}</option>)}
          </select>
        </Field>
        <Field label={t('field.bin')} error={fe('bin')}><input className="ou-input" aria-label={t('field.bin')} value={f.bin} onChange={set('bin')} spellCheck={false} /></Field>
        <Field label={t('field.min_stock')} error={fe('min_stock') ?? (minOk ? undefined : t('invalidQty'))}><input className="ou-input op-numin" aria-label={t('field.min_stock')} inputMode="decimal" value={f.min_stock} onChange={set('min_stock')} aria-invalid={!minOk} /></Field>
        <Field label={t('field.price')} error={fe('price') ?? fe('currency') ?? (priceOk ? undefined : t('invalidPrice'))}>
          <div className="op-price">
            <input className="ou-input op-numin" aria-label={t('field.price')} inputMode="decimal" value={f.price} onChange={set('price')} aria-invalid={!priceOk} />
            <select className="ou-select" aria-label={t('field.currency')} value={f.currency} onChange={set('currency')}><option value="CHF">CHF</option><option value="EUR">EUR</option></select>
          </div>
        </Field>
        <Field label={t('field.gtin')} error={fe('gtin') ?? gtinMsg} hint={gtin.state === 'ok' ? t('gtinOk', { k: gtin.code.length === 8 ? 'EAN-8' : 'EAN-13' }) : t('gtinHint')}>
          <input className="ou-input ou-mono" aria-label={t('field.gtin')} inputMode="numeric" value={f.gtin} onChange={set('gtin')} aria-invalid={!gtinOk} spellCheck={false} />
        </Field>
        <Field label={t('field.barcode')} error={fe('barcode')} hint={t('barcodeHint')}><input className="ou-input ou-mono" aria-label={t('field.barcode')} value={f.barcode} onChange={set('barcode')} spellCheck={false} /></Field>
        <Field label={t('field.notes')} error={fe('notes')} wide><textarea className="ou-textarea" aria-label={t('field.notes')} rows={3} value={f.notes} onChange={set('notes')} /></Field>
      </div>
    </Modal>
  );
}

const REASONS: Key[] = ['reason.stocktake', 'reason.damaged', 'reason.lost', 'reason.found', 'reason.correction'];

export function MoveDialog({ t, tErr, locale, kind: initialKind, article, stock, locations, onClose, onDone }: {
  t: Tr; tErr: TErr; locale: Locale; kind: MoveKind; article: Article; stock: StockLine[]; locations: Location[]; onClose: () => void; onDone: (msg: string) => void;
}) {
  const [kind, setKind] = useState<MoveKind>(initialKind);
  const withStock = stock.filter((s) => s.qty > 0);
  const defFrom = (withStock.find((s) => s.location_id === article.location_id) ?? [...withStock].sort((a, b) => b.qty - a.qty)[0])?.location_id;
  const [qty, setQty] = useState('');
  const [from, setFrom] = useState<string>(defFrom ? String(defFrom) : '');
  const [to, setTo] = useState<string>(article.location_id ? String(article.location_id) : locations[0] ? String(locations[0].id) : '');
  const [loc, setLoc] = useState<string>(String(article.location_id ?? defFrom ?? locations[0]?.id ?? ''));
  const [reason, setReason] = useState('');
  const [reference, setReference] = useState('');
  const [note, setNote] = useState('');
  const [price, setPrice] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { setErr(null); }, [kind]);
  useEffect(() => { if (kind === 'transfer' && to === from) setTo(String(locations.find((l) => String(l.id) !== from)?.id ?? '')); }, [kind]);
  const at = (id: string) => stock.find((s) => String(s.location_id) === id)?.qty ?? 0;
  const u = article.unit;
  const qtyOk = isQty(qty) && parseQty(qty) > 0;
  const fromOptions = kind === 'issue' || kind === 'transfer' ? withStock : [];
  const valid = qtyOk && (
    kind === 'receipt' ? !!to
      : kind === 'issue' ? !!from
        : kind === 'transfer' ? !!from && !!to && from !== to
          : !!loc && reason.trim() !== '');
  const qtyLabel = kind === 'adjustment' ? t('countedQty') : t('field.qty');
  const counted = kind === 'adjustment' && isQty(qty) ? Math.round((parseQty(qty) - at(loc)) * 1000) / 1000 : null;
  const submit = async () => {
    if (!valid || busy) return;
    setBusy(true);
    const m: MoveRequest = { kind, article_id: article.id, reference, note };
    if (kind === 'receipt') Object.assign(m, { qty, to_location_id: Number(to), unit_price: price || undefined });
    if (kind === 'issue') Object.assign(m, { qty, from_location_id: Number(from) });
    if (kind === 'transfer') Object.assign(m, { qty, from_location_id: Number(from), to_location_id: Number(to) });
    if (kind === 'adjustment') Object.assign(m, { counted: qty, location_id: Number(loc), reason });
    try {
      const r = await api.move(m);
      onDone(t(`done.${kind}` as Key, { q: fmtQty(r.movement.qty, locale), u, n: article.number, s: fmtQty(r.article.stock, locale) }));
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const locOpt = (l: Location) => <option key={l.id} value={l.id}>{l.code}{l.name ? ` – ${l.name}` : ''} ({fmtQty(at(String(l.id)), locale)} {u})</option>;
  const fe = (k: string) => fieldError(err, k, tErr);
  return (
    <Modal id="move" title={`${t(`kind.${kind}` as Key)}: ${article.number}`} onClose={onClose} className="op-move-dlg" onSubmit={() => void submit()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!valid || busy}>{t(`book.${kind}` as Key)}</button></>}>
      <div className="ou-tabs op-kindtabs" role="tablist" aria-label={t('movementKind')}>
        {(['receipt', 'issue', 'adjustment', 'transfer'] as MoveKind[]).map((k) => (
          <button key={k} type="button" role="tab" aria-selected={k === kind} onClick={() => setKind(k)}>{t(`kind.${k}` as Key)}</button>
        ))}
      </div>
      <p className="op-move-article"><b>{article.number}</b> {article.name} · {t('inStock', { q: fmtQty(article.stock, locale), u })}</p>
      {!locations.length && <div className="ou-inline-msg ou-warn" role="alert">{t('needLocation')}</div>}
      {(kind === 'issue' || kind === 'transfer') && !withStock.length && <div className="ou-inline-msg ou-warn" role="alert">{t('noStockAnywhere')}</div>}
      {err && !['qty', 'reason', 'to_location_id', 'from_location_id'].includes(String(err.params.field)) && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="op-form">
        {(kind === 'issue' || kind === 'transfer') && (
          <Field label={t('fromLocation')} error={fe('from_location_id')}>
            <select className="ou-select" aria-label={t('fromLocation')} value={from} onChange={(e) => setFrom(e.target.value)}>
              <option value="" disabled>{t('choose')}</option>
              {fromOptions.map((s) => <option key={s.location_id} value={s.location_id}>{s.code}{s.name ? ` – ${s.name}` : ''} ({fmtQty(s.qty, locale)} {u})</option>)}
            </select>
          </Field>
        )}
        {(kind === 'receipt' || kind === 'transfer') && (
          <Field label={t('toLocation')} error={fe('to_location_id')}>
            <select className="ou-select" aria-label={t('toLocation')} value={to} onChange={(e) => setTo(e.target.value)}>
              <option value="" disabled>{t('choose')}</option>
              {locations.filter((l) => kind !== 'transfer' || String(l.id) !== from).map(locOpt)}
            </select>
          </Field>
        )}
        {kind === 'adjustment' && (
          <Field label={t('field.location')} error={fe('location_id')}>
            <select className="ou-select" aria-label={t('field.location')} value={loc} onChange={(e) => setLoc(e.target.value)}>
              <option value="" disabled>{t('choose')}</option>
              {locations.map(locOpt)}
            </select>
          </Field>
        )}
        <Field label={`${qtyLabel} (${u})`} error={fe('qty') ?? (qty && !isQty(qty) ? t('invalidQty') : undefined)}
          hint={kind === 'adjustment' && loc ? t('adjustHint', { c: fmtQty(at(loc), locale), u, d: counted == null ? '–' : (counted > 0 ? '+' : '') + fmtQty(counted, locale) }) : (kind !== 'receipt' && from ? t('available', { q: fmtQty(at(from), locale), u }) : undefined)}>
          <input className="ou-input op-numin" aria-label={qtyLabel} inputMode="decimal" value={qty} onChange={(e) => setQty(e.target.value)} autoFocus aria-invalid={!!qty && !qtyOk} />
        </Field>
        {kind === 'adjustment' && (
          <Field label={`${t('field.reason')} *`} error={fe('reason')} hint={t('reasonHint')}>
            <input className="ou-input" aria-label={t('field.reason')} value={reason} onChange={(e) => setReason(e.target.value)} list="op-reasons" aria-invalid={!!err && err.params.field === 'reason'} />
            <datalist id="op-reasons">{REASONS.map((r) => <option key={r} value={t(r)} />)}</datalist>
          </Field>
        )}
        {kind === 'receipt' && (
          <Field label={t('unitPrice', { c: article.currency })} error={fe('unit_price') ?? (isMoney(price) ? undefined : t('invalidPrice'))}>
            <input className="ou-input op-numin" aria-label={t('unitPrice', { c: article.currency })} inputMode="decimal" value={price} placeholder={article.price == null ? '' : article.price.toFixed(2)} onChange={(e) => setPrice(e.target.value)} />
          </Field>
        )}
        <Field label={t(kind === 'issue' ? 'referenceIssue' : 'field.reference')} error={fe('reference')}>
          <input className="ou-input" aria-label={t('field.reference')} value={reference} onChange={(e) => setReference(e.target.value)} />
        </Field>
        <Field label={t('field.note')} error={fe('note')} wide><input className="ou-input" aria-label={t('field.note')} value={note} onChange={(e) => setNote(e.target.value)} /></Field>
      </div>
    </Modal>
  );
}

export function LocationDialog({ t, tErr, location, onClose, onSaved }: { t: Tr; tErr: TErr; location: Location | null; onClose: () => void; onSaved: (id: number) => void }) {
  const [code, setCode] = useState(location?.code ?? '');
  const [name, setName] = useState(location?.name ?? '');
  const [notes, setNotes] = useState(location?.notes ?? '');
  const [err, setErr] = useState<ApiError | null>(null);
  const save = async () => {
    if (!code.trim()) return;
    try { onSaved((await api.saveLocation({ id: location?.id ?? null, code, name, notes })).id); } catch (e) { setErr(parseError(e)); }
  };
  return (
    <Modal id="location" title={location ? t('editLocation') : t('newLocation')} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!code.trim()}>{t('save')}</button></>}>
      {err && err.params.field !== 'code' && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <Field label={`${t('field.code')} *`} error={fieldError(err, 'code', tErr)} hint={t('codeHint')}><input className="ou-input" aria-label={t('field.code')} value={code} onChange={(e) => setCode(e.target.value)} autoFocus spellCheck={false} /></Field>
      <Field label={t('field.description')}><input className="ou-input" aria-label={t('field.description')} value={name} onChange={(e) => setName(e.target.value)} /></Field>
      <Field label={t('field.notes')}><textarea className="ou-textarea" aria-label={t('field.notes')} rows={3} value={notes} onChange={(e) => setNotes(e.target.value)} /></Field>
    </Modal>
  );
}

export function SupplierDialog({ t, tErr, supplier, onClose, onSaved }: { t: Tr; tErr: TErr; supplier: Supplier | null; onClose: () => void; onSaved: (id: number) => void }) {
  const [f, setF] = useState({ name: supplier?.name ?? '', contact: supplier?.contact ?? '', customer_number: supplier?.customer_number ?? '', email: supplier?.email ?? '', phone: supplier?.phone ?? '', website: supplier?.website ?? '', notes: supplier?.notes ?? '' });
  const [err, setErr] = useState<ApiError | null>(null);
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF((x) => ({ ...x, [k]: e.target.value }));
  const save = async () => {
    if (!f.name.trim()) return;
    try { onSaved((await api.saveSupplier({ id: supplier?.id ?? null, ...f })).id); } catch (e) { setErr(parseError(e)); }
  };
  return (
    <Modal id="supplier" title={supplier ? t('editSupplier') : t('newSupplier')} onClose={onClose} onSubmit={() => void save()} className="op-supplier-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!f.name.trim()}>{t('save')}</button></>}>
      {err && err.params.field !== 'name' && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="op-form">
        <Field label={`${t('field.name')} *`} error={fieldError(err, 'name', tErr)} wide><input className="ou-input" aria-label={t('field.name')} value={f.name} onChange={set('name')} autoFocus /></Field>
        <Field label={t('field.contact')}><input className="ou-input" aria-label={t('field.contact')} value={f.contact} onChange={set('contact')} /></Field>
        <Field label={t('field.customer_number')} hint={t('customerNumberHint')}><input className="ou-input ou-mono" aria-label={t('field.customer_number')} value={f.customer_number} onChange={set('customer_number')} spellCheck={false} /></Field>
        <Field label={t('field.phone')}><input className="ou-input" aria-label={t('field.phone')} value={f.phone} onChange={set('phone')} /></Field>
        <Field label={t('field.email')}><input className="ou-input" aria-label={t('field.email')} type="email" value={f.email} onChange={set('email')} /></Field>
        <Field label={t('field.website')}><input className="ou-input" aria-label={t('field.website')} value={f.website} onChange={set('website')} /></Field>
        <Field label={t('field.notes')} wide><textarea className="ou-textarea" aria-label={t('field.notes')} rows={3} value={f.notes} onChange={set('notes')} /></Field>
      </div>
    </Modal>
  );
}

export function ImportDialog({ t, tErr, locale, onClose, onImported }: { t: Tr; tErr: TErr; locale: Locale; onClose: () => void; onImported: (msg: string) => void }) {
  const [path, setPath] = useState(() => localStorage.getItem('openparts.importPath') ?? '');
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [onlyErrors, setOnlyErrors] = useState(false);
  const checkedPath = useRef('');
  useEffect(() => { localStorage.setItem('openparts.importPath', path); if (path !== checkedPath.current) setPreview(null); }, [path]);
  const check = async () => {
    setBusy(true); setErr(null);
    try { const p = await api.importPreview(path.trim()); checkedPath.current = path; setPreview(p); setOnlyErrors(p.error_rows > 0); } catch (e) { setPreview(null); setErr(tErr(e)); } finally { setBusy(false); }
  };
  const commit = async () => {
    setBusy(true);
    try {
      const r = await api.importCommit(path.trim());
      onImported(t('importDone', { c: r.created, u: r.updated, s: r.opening_stock }));
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const ok = !!preview && preview.file_errors.length === 0 && preview.error_rows === 0 && preview.rows.length > 0;
  const rows = useMemo(() => (preview ? preview.rows.filter((r) => !onlyErrors || r.errors.length) : []), [preview, onlyErrors]);
  return (
    <Modal id="import" title={t('importTitle')} onClose={onClose} className="op-wide-dlg op-import-dlg"
      footer={<>
        <span className="op-foot-note">{t('importAtomic')}</span>
        <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button type="button" className="ou-btn ou-primary" disabled={!ok || busy} onClick={() => void commit()}>{preview ? t('importN', { n: preview.rows.length }) : t('import')}</button>
      </>}>
      <p className="op-dlg-text">{t('importHelp')}</p>
      <div className="op-row">
        <PathInput value={path} onChange={setPath} placeholder={t('csvPlaceholder')} browse={() => api.pickFile('csv')} label={t('csvFile')} t={t} testid="import-path" />
        <button type="button" className="ou-btn" disabled={!path.trim() || busy} onClick={() => void check()}><Icon name="check" />{t('checkFile')}</button>
      </div>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      {preview && (
        <>
          <div className={`ou-inline-msg ${ok ? 'ou-ok' : 'ou-error'} op-import-summary`} role="status">
            <div>
              <b>{ok ? t('importReady', { c: preview.create, u: preview.update, s: preview.opening_stock }) : t('importBlocked', { n: preview.error_rows + preview.file_errors.length })}</b>
              <span>{t('importFileInfo', { f: basename(preview.file), d: preview.delimiter === ';' ? ';' : preview.delimiter === '\t' ? 'Tab' : ',', n: preview.rows.length })}</span>
              {preview.new_locations.length > 0 && <span>{t('newLocations', { l: preview.new_locations.join(', ') })}</span>}
              {preview.new_suppliers.length > 0 && <span>{t('newSuppliers', { l: preview.new_suppliers.join(', ') })}</span>}
              {preview.ignored_columns.length > 0 && <span>{t('ignoredColumns', { l: preview.ignored_columns.join(', ') })}</span>}
            </div>
          </div>
          {preview.file_errors.map((e, i) => <div key={i} className="ou-inline-msg ou-error op-file-error" role="alert">{tErr(e)}</div>)}
          {preview.rows.length > 0 && (
            <>
              <label className="ou-check op-only-errors"><input type="checkbox" checked={onlyErrors} onChange={(e) => setOnlyErrors(e.target.checked)} />{t('onlyErrors')}</label>
              <div className="op-preview-wrap">
                <table className="ou-table ou-dense op-preview">
                  <thead><tr><th className="ou-num">{t('col.line')}</th><th>{t('col.number')}</th><th>{t('col.name')}</th><th>{t('col.action')}</th><th className="ou-num">{t('col.opening')}</th><th>{t('col.problems')}</th></tr></thead>
                  <tbody>
                    {rows.slice(0, 1000).map((r) => (
                      <tr key={r.line} className={r.errors.length ? 'op-bad-row' : ''} data-line={r.line}>
                        <td className="ou-num">{r.line}</td>
                        <td className="ou-mono">{r.number}</td>
                        <td>{r.name}</td>
                        <td>{r.errors.length ? <span className="ou-badge ou-error">{t('rowError')}</span> : <span className={`ou-badge ${r.action === 'create' ? 'ou-ok' : 'ou-info'}`}>{t(`action.${r.action}` as Key)}</span>}</td>
                        <td className="ou-num">{r.stock == null ? '' : fmtQty(r.stock, locale)}</td>
                        <td className="op-problems" title={r.errors.map((e) => tErr(e)).join('\n')}>{r.errors.map((e) => tErr(e)).join(' · ')}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
        </>
      )}
    </Modal>
  );
}

export function ExportDialog({ t, tErr, delimiter, onClose, onDone }: { t: Tr; tErr: TErr; delimiter: string; onClose: () => void; onDone: (title: string, text: string) => void }) {
  const [kind, setKind] = useState<ExportKind>('articles');
  const [dir, setDir] = useState(() => localStorage.getItem('openparts.exportDir') ?? '');
  const [delim, setDelim] = useState(delimiter);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { localStorage.setItem('openparts.exportDir', dir); }, [dir]);
  const go = async () => {
    setErr(null);
    try { const r = await api.exportCsv(kind, dir.trim(), delim); onDone(t('exported', { n: r.rows ?? 0 }), r.path); } catch (e) { setErr(tErr(e)); }
  };
  return (
    <Modal id="export" title={t('exportTitle')} onClose={onClose} onSubmit={() => void go()} className="op-export-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!dir.trim()}>{t('export')}</button></>}>
      <fieldset className="op-radios" aria-label={t('exportWhat')}>
        <legend className="ou-label">{t('exportWhat')}</legend>
        {(['articles', 'stock', 'movements'] as ExportKind[]).map((k) => (
          <label key={k} className="ou-check"><input type="radio" name="export-kind" checked={kind === k} onChange={() => setKind(k)} />{t(`export.${k}` as Key)}</label>
        ))}
      </fieldset>
      <Field label={t('targetFolder')} hint={t('exportHint')}>
        <PathInput value={dir} onChange={setDir} placeholder={t('folderPlaceholder')} browse={() => api.pickFolder()} label={t('targetFolder')} t={t} testid="export-dir" />
      </Field>
      <Field label={t('delimiter')}>
        <select className="ou-select" aria-label={t('delimiter')} value={delim} onChange={(e) => setDelim(e.target.value)}><option value=",">{t('delim.comma')}</option><option value=";">{t('delim.semicolon')}</option></select>
      </Field>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
    </Modal>
  );
}

export function BackupDialog({ t, tErr, locale, onClose, onBackup, onRestore }: {
  t: Tr; tErr: TErr; locale: Locale; onClose: () => void; onBackup: (text: string) => void; onRestore: (path: string) => void;
}) {
  const [dir, setDir] = useState(() => localStorage.getItem('openparts.backupDir') ?? '');
  const [file, setFile] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { localStorage.setItem('openparts.backupDir', dir); }, [dir]);
  const backup = async () => {
    setBusy(true); setErr(null);
    try {
      const b = await api.backup(dir.trim());
      setFile(b.path);
      onBackup(`${t('backupDone', { p: b.path, a: fmtQty(b.articles, locale), m: fmtQty(b.movements, locale) })} ${t('backupFiles', { n: b.attachments })}`);
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="backup" title={t('backupTitle')} onClose={onClose} className="op-wide-dlg op-backup-dlg"
      footer={<button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button>}>
      <section className="op-section">
        <h4>{t('createBackup')}</h4>
        <p className="op-dlg-text">{t('backupHelp')}</p>
        <div className="op-row">
          <PathInput value={dir} onChange={setDir} placeholder={t('folderPlaceholder')} browse={() => api.pickFolder()} label={t('backupFolder')} t={t} testid="backup-dir" />
          <button type="button" className="ou-btn ou-primary" disabled={!dir.trim() || busy} onClick={() => void backup()}><Icon name="download" />{t('createBackup')}</button>
        </div>
      </section>
      <section className="op-section">
        <h4>{t('restoreBackup')}</h4>
        <p className="op-dlg-text">{t('restoreHelp')}</p>
        <div className="op-row">
          <PathInput value={file} onChange={setFile} placeholder={t('backupPlaceholder')} browse={() => api.pickFile('backup')} label={t('backupFile')} t={t} testid="restore-file" />
          <button type="button" className="ou-btn ou-danger" disabled={!file.trim() || busy} onClick={() => onRestore(file.trim())}><Icon name="undo" />{t('restoreEllipsis')}</button>
        </div>
      </section>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
    </Modal>
  );
}

export function SettingsDialog({ t, lang, setLang, theme, setTheme, delimiter, setDelimiter, labelSize, setLabelSize, sizes, info, onClose }: {
  t: Tr; lang: string; setLang: (l: 'en' | 'de') => void; theme: string; setTheme: (s: string) => void; delimiter: string; setDelimiter: (d: string) => void;
  labelSize: string; setLabelSize: (s: string) => void; sizes: { id: string; w: number; h: number }[]; info: { database: string; version: string } | null; onClose: () => void;
}) {
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="op-settings"
      footer={<button type="button" className="ou-btn ou-primary" autoFocus onClick={onClose}>{t('ok')}</button>}>
      <div className="ou-settings">
        <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as 'en' | 'de')}><option value="en">English</option><option value="de">Deutsch</option></select></div>
        <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
        <div className="ou-setting"><div>{t('delimiter')}<p>{t('delimiterHint')}</p></div><select className="ou-select" aria-label={t('delimiter')} value={delimiter} onChange={(e) => setDelimiter(e.target.value)}><option value=",">{t('delim.comma')}</option><option value=";">{t('delim.semicolon')}</option></select></div>
        <div className="ou-setting"><div>{t('labelSize')}</div><select className="ou-select" aria-label={t('labelSize')} value={labelSize} onChange={(e) => setLabelSize(e.target.value)}>{sizes.map((s) => <option key={s.id} value={s.id}>{s.w} × {s.h} mm</option>)}</select></div>
        {info && <div className="ou-setting op-dbpath"><div>{t('database')}<p className="ou-mono">{info.database}</p></div><span className="ou-muted">{t('version', { v: info.version })}</span></div>}
      </div>
    </Modal>
  );
}
