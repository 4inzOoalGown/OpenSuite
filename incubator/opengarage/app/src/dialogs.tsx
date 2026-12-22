import { useEffect, useState } from 'react';
import { api, isDesktop, type BackupResult, type Cost, type Currency, type Doc, type ExportResult, type Inspection, type Item, type Part, type Reminder, type Restored, type Service, type Template, type Vehicle, type VinCheck } from './api';
import { Modal } from './components';
import { amountInput, datePlaceholder, fmtBytes, fmtDate, fmtKm, fmtMoney, fmtNum, parseAmount, parseDate, parseIntStrict, shortHash, type Lang } from './format';
import type { Key, Tr } from './i18n';
import { CURRENCIES, DOC_CATEGORIES, displayDate, emptyForm, FORMS, fromRecord, FUELS, periodPreset, toRecord, type Field, type FormErrors, type FormKind, type FormState } from './model';
import { Icon } from './ui';

export type ErrText = (e: unknown) => string;

function FieldRow({ id, label, error, children, wide }: { id: string; label: string; error?: string; children: React.ReactNode; wide?: boolean }) {
  return (
    <div className={`og-field ${wide ? 'og-wide' : ''}`}>
      <label htmlFor={id}>{label}</label>
      {children}
      {error && <span className="ou-error-text" id={`${id}-err`}>{error}</span>}
    </div>
  );
}

function ServerError({ text }: { text: string | null }) {
  if (!text) return null;
  return <div className="ou-inline-msg ou-error og-dlg-msg" role="alert"><Icon name="alert" /><span>{text}</span></div>;
}

export function RecordDialog({ kind, record, vehicle, items, services, t, lang, today, errText, onSaved, onClose }: {
  kind: FormKind; record: Record<string, unknown> | null; vehicle: Vehicle; items: Item[]; services: Service[]; t: Tr; lang: Lang; today: string;
  errText: ErrText; onSaved: (r: Record<string, unknown>) => void; onClose: () => void;
}) {
  const [f, setF] = useState<FormState>(() => (record ? fromRecord(kind, record, lang) : emptyForm(kind, vehicle, displayDate(today, lang))));
  const [errors, setErrors] = useState<FormErrors>({});
  const [server, setServer] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (k: string, v: FormState[string]) => setF((x) => ({ ...x, [k]: v }));
  const save = async () => {
    const { record: rec, errors: errs } = toRecord(kind, f, vehicle.id!);
    setErrors(errs);
    if (Object.keys(errs).length) return;
    setBusy(true);
    setServer(null);
    try {
      onSaved(await api.save<Record<string, unknown>>(kind, rec));
    } catch (e) {
      setServer(errText(e));
    } finally {
      setBusy(false);
    }
  };
  const input = (fd: Field) => {
    const id = `fld-${fd.key}`;
    const err = errors[fd.key] ? t(errors[fd.key] as Key) : undefined;
    const label = t(`f.${fd.key}` as Key) + (fd.required ? ' *' : '');
    const v = f[fd.key];
    switch (fd.type) {
      case 'bool':
        return <label key={fd.key} className="ou-check og-wide og-checkrow"><input type="checkbox" id={id} name={fd.key} checked={v === true} onChange={(e) => set(fd.key, e.target.checked)} />{t(`f.${fd.key}` as Key)}</label>;
      case 'select':
        return <FieldRow key={fd.key} id={id} label={label}><select className="ou-select" id={id} name={fd.key} value={String(v)} onChange={(e) => set(fd.key, e.target.value)}>{fd.options!.map((o) => <option key={o} value={o}>{t(`${fd.optPrefix}${o}` as Key)}</option>)}</select></FieldRow>;
      case 'note':
        return <FieldRow key={fd.key} id={id} label={label} wide><textarea className="ou-textarea" id={id} name={fd.key} rows={2} value={String(v)} onChange={(e) => set(fd.key, e.target.value)} /></FieldRow>;
      case 'money':
        return (
          <FieldRow key={fd.key} id={id} label={label} error={err}>
            <span className="og-money">
              <input className="ou-input og-num" id={id} name={fd.key} inputMode="decimal" value={String(v)} aria-invalid={!!err} onChange={(e) => set(fd.key, e.target.value)} />
              <select className="ou-select" aria-label={t('f.currency')} name="currency" value={String(f.currency)} onChange={(e) => set('currency', e.target.value)}>{CURRENCIES.map((c) => <option key={c}>{c}</option>)}</select>
            </span>
          </FieldRow>
        );
      case 'items':
        return (
          <fieldset key={fd.key} className="og-wide og-items">
            <legend>{t('f.items')}</legend>
            {!items.length ? <span className="ou-muted">{t('rem.none')}</span> : items.map((it) => {
              const list = (f.items as number[]) ?? [];
              return <label key={it.id} className="ou-check"><input type="checkbox" checked={list.includes(it.id)} onChange={(e) => set('items', e.target.checked ? [...list, it.id] : list.filter((x) => x !== it.id))} />{it.name}</label>;
            })}
          </fieldset>
        );
      case 'service':
        return (
          <FieldRow key={fd.key} id={id} label={label}>
            <select className="ou-select" id={id} name={fd.key} value={String(v)} onChange={(e) => set(fd.key, e.target.value)}>
              <option value="">–</option>
              {[...services].reverse().map((s) => <option key={s.id} value={s.id}>{`${fmtDate(s.date, lang)} · ${s.title}`}</option>)}
            </select>
          </FieldRow>
        );
      default: {
        const num = fd.type === 'int' || fd.type === 'qty';
        return (
          <FieldRow key={fd.key} id={id} label={label} error={err}>
            <input className={`ou-input ${num ? 'og-num' : ''}`} id={id} name={fd.key} value={String(v)} aria-invalid={!!err} inputMode={num ? 'decimal' : undefined}
              placeholder={fd.type === 'date' ? datePlaceholder(lang) : fd.type === 'qty' ? (f.unit === 'kwh' ? 'kWh' : 'l') : undefined}
              onChange={(e) => set(fd.key, e.target.value)} />
          </FieldRow>
        );
      }
    }
  };
  const what = t(`rec.${kind}` as Key);
  return (
    <Modal id="record" className="og-form-dialog" title={t(record ? 'dlgEdit' : 'dlgNew', { what })} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy} onClick={() => void save()}>{t('save')}</button></>}>
      <ServerError text={server} />
      <form className="og-form" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        {FORMS[kind].filter((fd) => !fd.when || fd.when(f)).map(input)}
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}

export function VehicleDialog({ initial, t, lang, errText, onSaved, onClose }: { initial: Vehicle; t: Tr; lang: Lang; errText: ErrText; onSaved: (v: Vehicle) => void; onClose: () => void }) {
  const [v, setV] = useState({
    ...initial, vin: initial.vin ?? '', year: initial.year == null ? '' : String(initial.year), purchase_date: initial.purchase_date ? displayDate(initial.purchase_date, lang) : '',
    purchase_price: amountInput(initial.purchase_price), purchase_km: initial.purchase_km == null ? '' : String(initial.purchase_km),
  });
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [server, setServer] = useState<string | null>(null);
  const [vin, setVin] = useState<VinCheck | null>(null);
  const [vinErr, setVinErr] = useState<string | null>(null);
  const set = (k: string, x: unknown) => setV((o) => ({ ...o, [k]: x }));
  const checkVin = async () => {
    setVin(null); setVinErr(null);
    if (!v.vin.trim()) return;
    try { setVin(await api.checkVin(v.vin, v.id_kind)); } catch (e) { setVinErr(errText(e)); }
  };
  const save = async () => {
    const e: Record<string, string> = {};
    if (!v.name.trim()) e.name = 'err.required';
    const year = v.year.trim() ? parseIntStrict(v.year) : null;
    if (v.year.trim() && (year == null || year < 1885 || year > 2100)) e.year = 'err.year';
    const pd = v.purchase_date.trim() ? parseDate(v.purchase_date) : null;
    if (v.purchase_date.trim() && !pd) e.purchase_date = 'err.date';
    const pp = v.purchase_price.trim() ? parseAmount(v.purchase_price) : null;
    if (v.purchase_price.trim() && (pp == null || pp < 0)) e.purchase_price = 'err.amount';
    const pk = v.purchase_km.trim() ? parseIntStrict(v.purchase_km) : null;
    if (v.purchase_km.trim() && (pk == null || pk < 0)) e.purchase_km = 'err.number';
    setErrors(e);
    if (Object.keys(e).length) return;
    try {
      const r = await api.saveVehicle({ ...v, year, purchase_date: pd, purchase_price: pp, purchase_km: pk, vin: v.vin.trim() || null } as Vehicle);
      onSaved(r.vehicle);
    } catch (x) {
      setServer(errText(x));
    }
  };
  const text = (k: string, extra?: React.InputHTMLAttributes<HTMLInputElement>) => (
    <FieldRow id={`veh-${k}`} label={t(`v.${k}` as Key) + (k === 'name' ? ' *' : '')} error={errors[k] ? t(errors[k] as Key) : undefined}>
      <input className="ou-input" id={`veh-${k}`} name={k} value={String((v as Record<string, unknown>)[k] ?? '')} aria-invalid={!!errors[k]} onChange={(e) => set(k, e.target.value)} {...extra} />
    </FieldRow>
  );
  const sel = (k: string, opts: readonly string[], prefix: string) => (
    <FieldRow id={`veh-${k}`} label={t(`v.${k}` as Key)}>
      <select className="ou-select" id={`veh-${k}`} name={k} value={String((v as Record<string, unknown>)[k])} onChange={(e) => set(k, e.target.value)}>
        {opts.map((o) => <option key={o} value={o}>{prefix ? t(`${prefix}${o}` as Key) : o}</option>)}
      </select>
    </FieldRow>
  );
  return (
    <Modal id="vehicle" className="og-form-dialog" title={t(initial.id ? 'dlgEdit' : 'dlgNew', { what: t('rec.vehicle') })} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" onClick={() => void save()}>{t('save')}</button></>}>
      <ServerError text={server} />
      <form className="og-form" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        {sel('kind', ['car', 'motorcycle'], 'kind.')}
        {text('name')}
        {text('make')}
        {text('model')}
        {text('year', { inputMode: 'numeric' })}
        {text('plate')}
        {sel('id_kind', ['vin', 'frame'], 'idk.')}
        <FieldRow id="veh-vin" label={t('v.vin')} error={vinErr ?? undefined}>
          <input className="ou-input ou-mono" id="veh-vin" name="vin" value={v.vin} spellCheck={false} aria-invalid={!!vinErr} onChange={(e) => set('vin', e.target.value)} onBlur={() => void checkVin()} />
        </FieldRow>
        {vin && (
          <div className={`og-wide og-vin ${vin.warning === 'check_digit_mismatch' ? 'og-vin-warn' : ''}`} data-testid="vin-check">
            {vin.id_kind === 'frame' ? t('vin.frame') : t(vin.warning ? (`vin.${vin.warning}` as Key) : 'vin.valid')}
            {vin.region && ` · ${t('vin.region', { r: t(`region.${vin.region}` as Key) })}`}
          </div>
        )}
        {sel('fuel', FUELS, 'fuel.')}
        {sel('currency', CURRENCIES, '')}
        {text('purchase_date', { placeholder: datePlaceholder(lang) })}
        {text('purchase_price', { inputMode: 'decimal' })}
        {text('purchase_km', { inputMode: 'numeric' })}
        <FieldRow id="veh-notes" label={t('v.notes')} wide><textarea className="ou-textarea" id="veh-notes" rows={2} value={v.notes} onChange={(e) => set('notes', e.target.value)} /></FieldRow>
        <label className="ou-check og-wide og-checkrow"><input type="checkbox" checked={v.archived} onChange={(e) => set('archived', e.target.checked)} />{t('v.archived')}</label>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}

async function browse(fn: () => Promise<string | null>, set: (p: string) => void, setErr: (s: string) => void, t: Tr) {
  if (!isDesktop()) { setErr(t('desktopOnly')); return; }
  const p = await fn().catch(() => null);
  if (p) set(p);
}

export function DocumentDialog({ vehicle, doc, services, costs, parts, t, lang, today, errText, onSaved, onClose }: {
  vehicle: Vehicle; doc?: Doc | null; services: Service[]; costs: Cost[]; parts: Part[]; t: Tr; lang: Lang; today: string; errText: ErrText; onSaved: (d: Doc) => void; onClose: () => void;
}) {
  const [path, setPath] = useState('');
  const [name, setName] = useState(doc?.name ?? '');
  const [category, setCategory] = useState(doc?.category ?? 'invoice');
  const [service, setService] = useState(doc?.service_id != null ? String(doc.service_id) : '');
  const [cost, setCost] = useState(doc?.cost_id != null ? String(doc.cost_id) : '');
  const [part, setPart] = useState(doc?.part_id != null ? String(doc.part_id) : '');
  const [expires, setExpires] = useState(doc?.expires ? displayDate(doc.expires, lang) : '');
  const [note, setNote] = useState(doc?.note ?? '');
  const [err, setErr] = useState<string | null>(null);
  const [fieldErr, setFieldErr] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const num = (x: string) => (x ? Number(x) : null);
  const add = async () => {
    const fe: Record<string, string> = {};
    if (!doc && !path.trim()) fe.path = 'err.required';
    if (doc && !name.trim()) fe.name = 'err.required';
    const ex = expires.trim() ? parseDate(expires) : null;
    if (expires.trim() && !ex) fe.expires = 'err.date';
    setFieldErr(fe);
    if (Object.keys(fe).length) return;
    setBusy(true); setErr(null);
    const links = { service_id: num(service), cost_id: num(cost), part_id: num(part), expires: ex };
    try {
      onSaved(doc
        ? await api.updateDocument({ id: doc.id, name: name.trim(), category, note, ...links })
        : await api.addDocument({ vehicle_id: vehicle.id!, path: path.trim(), name: name.trim() || undefined, category, note, today, ...links }));
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const fe = (k: string) => (fieldErr[k] ? t(fieldErr[k] as Key) : undefined);
  const linkSel = (id: string, label: string, value: string, set: (v: string) => void, opts: { id: number; text: string }[]) => (
    <FieldRow id={id} label={label}>
      <select className="ou-select" id={id} name={id} value={value} onChange={(e) => set(e.target.value)}>
        <option value="">–</option>
        {opts.map((o) => <option key={o.id} value={o.id}>{o.text}</option>)}
      </select>
    </FieldRow>
  );
  return (
    <Modal id="document" className="og-form-dialog" title={t(doc ? 'dlgEdit' : 'dlgNew', { what: t('rec.document') })} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy} onClick={() => void add()}>{t('save')}</button></>}>
      <ServerError text={err} />
      <form className="og-form" onSubmit={(e) => { e.preventDefault(); void add(); }}>
        {doc ? (
          <FieldRow id="doc-file" label={t('doc.file')} wide><span className="ou-mono og-export-path">{doc.original_name}</span></FieldRow>
        ) : (
          <FieldRow id="doc-path" label={`${t('doc.file')} *`} wide error={fe('path')}>
            <span className="og-pathrow">
              <input className="ou-input ou-mono" id="doc-path" name="path" placeholder={t('doc.filePlaceholder')} value={path} spellCheck={false} aria-invalid={!!fe('path')} onChange={(e) => setPath(e.target.value)} />
              <button type="button" className="ou-btn" onClick={() => void browse(api.pickFile, setPath, setErr, t)}><Icon name="folder" />{t('browse')}</button>
            </span>
          </FieldRow>
        )}
        <FieldRow id="doc-name" label={t('f.name') + (doc ? ' *' : '')} error={fe('name')}><input className="ou-input" id="doc-name" name="name" value={name} aria-invalid={!!fe('name')} onChange={(e) => setName(e.target.value)} /></FieldRow>
        <FieldRow id="doc-cat" label={t('f.category')}><select className="ou-select" id="doc-cat" name="category" value={category} onChange={(e) => setCategory(e.target.value)}>{DOC_CATEGORIES.map((c) => <option key={c} value={c}>{t(`doccat.${c}` as Key)}</option>)}</select></FieldRow>
        <FieldRow id="doc-expires" label={t('f.expires')} error={fe('expires')}>
          <input className="ou-input" id="doc-expires" name="expires" placeholder={datePlaceholder(lang)} value={expires} aria-invalid={!!fe('expires')} onChange={(e) => setExpires(e.target.value)} />
        </FieldRow>
        {linkSel('doc-svc', t('f.service_id_doc'), service, setService, [...services].reverse().map((x) => ({ id: x.id, text: `${fmtDate(x.date, lang)} · ${x.title}` })))}
        {linkSel('doc-cost', t('f.cost_id'), cost, setCost, [...costs].reverse().map((x) => ({ id: x.id, text: `${fmtDate(x.date, lang)} · ${t(`cat.${x.category}` as Key)} · ${fmtMoney(x.amount, x.currency, lang)}` })))}
        {linkSel('doc-part', t('f.part_id'), part, setPart, [...parts].reverse().map((x) => ({ id: x.id, text: `${fmtDate(x.date, lang)} · ${x.name}` })))}
        <FieldRow id="doc-note" label={t('f.note')} wide><textarea className="ou-textarea" id="doc-note" rows={2} value={note} onChange={(e) => setNote(e.target.value)} /></FieldRow>
        {!doc && <p className="og-wide ou-hint">{t('doc.copyNote')}</p>}
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}

export function BackupDialog({ t, lang, today, errText, onClose }: { t: Tr; lang: Lang; today: string; errText: ErrText; onClose: () => void }) {
  const [path, setPath] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [res, setRes] = useState<BackupResult | null>(null);
  const [verify, setVerify] = useState(true);
  const name = `opengarage-backup-${today}.zip`;
  const run = async () => {
    if (!path.trim()) { setErr(t('err.required')); return; }
    setBusy(true); setErr(null);
    try { setRes(await api.backup(path.trim(), verify)); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="backup" className="og-form-dialog" title={t('bk.title')} onClose={onClose}
      footer={res ? <button className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button> : <><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy} onClick={() => void run()}>{t('bk.run')}</button></>}>
      <ServerError text={err} />
      {res ? (
        <div className="ou-inline-msg ou-ok og-result" role="status">
          <Icon name="check" />
          <div><b>{t('bk.done')}</b><p className="ou-mono">{t('bk.doneText', { path: res.path, files: res.manifest.files.length, size: fmtBytes(res.size, lang) })}</p>
            {res.warnings.length > 0 && <><b>{t('bk.warnings')}</b><ul>{res.warnings.map((w) => <li key={w}>{w}</li>)}</ul></>}
          </div>
        </div>
      ) : null}
      {res?.verification && <Verification v={res.verification} t={t} lang={lang} />}
      {res ? null : (
        <form className="og-form" onSubmit={(e) => { e.preventDefault(); void run(); }}>
          <FieldRow id="bk-path" label={t('bk.path')} wide>
            <span className="og-pathrow">
              <input className="ou-input ou-mono" id="bk-path" name="path" placeholder={t('bk.pathPlaceholder')} value={path} spellCheck={false} onChange={(e) => setPath(e.target.value)} />
              <button type="button" className="ou-btn" onClick={() => void browse(() => api.pickSave(name, 'zip'), setPath, setErr, t)}><Icon name="folder" />{t('browse')}</button>
            </span>
          </FieldRow>
          <label className="ou-check og-wide og-checkrow"><input type="checkbox" name="verify" checked={verify} onChange={(e) => setVerify(e.target.checked)} />{t('bk.verify')}</label>
          <p className="og-wide ou-hint">{t('bk.note')}</p>
          <button type="submit" hidden />
        </form>
      )}
    </Modal>
  );
}

export function RestoreDialog({ t, lang, errText, onRestored, onClose }: { t: Tr; lang: Lang; errText: ErrText; onRestored: (r: Restored) => void; onClose: () => void }) {
  const [path, setPath] = useState('');
  const [insp, setInsp] = useState<Inspection | null>(null);
  const [mode, setMode] = useState<'replace' | 'new'>('replace');
  const [target, setTarget] = useState('');
  const [confirm, setConfirm] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<Restored | null>(null);
  const check = async () => {
    setInsp(null); setErr(null);
    if (!path.trim()) { setErr(t('err.required')); return; }
    setBusy(true);
    try { setInsp(await api.inspectBackup(path.trim())); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const run = async () => {
    setBusy(true); setErr(null);
    try {
      const r = await api.restore(path.trim(), mode, mode === 'new' ? target.trim() : null, confirm);
      setDone(r);
      onRestored(r);
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const c = insp?.manifest?.counts ?? {};
  const records = Object.entries(c).filter(([k]) => k !== 'vehicles' && k !== 'service_items').reduce((s, [, n]) => s + n, 0);
  const created = insp?.manifest ? new Date(insp.manifest.created * 1000) : null;
  const createdIso = created ? `${created.getFullYear()}-${String(created.getMonth() + 1).padStart(2, '0')}-${String(created.getDate()).padStart(2, '0')}` : '';
  const can = !!insp?.ok && !busy && (mode === 'replace' ? confirm : !!target.trim());
  return (
    <Modal id="restore" className="og-form-dialog" title={t('rs.title')} onClose={onClose}
      footer={done ? <button className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button> : <><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={!can} onClick={() => void run()}>{t('rs.run')}</button></>}>
      <ServerError text={err} />
      {done ? (
        <div className="ou-inline-msg ou-ok og-result" role="status"><Icon name="check" /><div><b>{t('rs.done')}</b>
          <p className="ou-mono">{done.kept ? t('rs.kept', { path: done.kept }) : t('rs.newDone', { path: done.data })}</p></div></div>
      ) : (
        <form className="og-form" onSubmit={(e) => { e.preventDefault(); void check(); }}>
          <FieldRow id="rs-path" label={t('rs.path')} wide>
            <span className="og-pathrow">
              <input className="ou-input ou-mono" id="rs-path" name="path" value={path} spellCheck={false} onChange={(e) => { setPath(e.target.value); setInsp(null); }} />
              <button type="button" className="ou-btn" onClick={() => void browse(api.pickBackup, (p) => { setPath(p); setInsp(null); }, setErr, t)}><Icon name="folder" />{t('browse')}</button>
              <button type="submit" className="ou-btn" disabled={busy}>{t('rs.check')}</button>
            </span>
          </FieldRow>
          {insp && (
            <div className={`og-wide ou-inline-msg ${insp.ok ? 'ou-ok' : 'ou-error'} og-insp`} role="status">
              <Icon name={insp.ok ? 'check' : 'alert'} />
              <div>
                <b>{t(insp.ok ? 'rs.valid' : 'rs.invalid')}</b>
                {insp.ok && <p>{t('rs.summary', { vehicles: c.vehicles ?? 0, records, files: insp.attachments, date: fmtDate(createdIso, lang) })}</p>}
                {!insp.ok && <ul>{insp.problems.map((p) => <li key={p}>{p}</li>)}</ul>}
              </div>
            </div>
          )}
          {insp?.ok && (
            <div className="og-wide og-modes" role="radiogroup">
              <label className="ou-check"><input type="radio" name="mode" checked={mode === 'replace'} onChange={() => setMode('replace')} />{t('rs.modeReplace')}</label>
              <p className="ou-hint">{t('rs.modeReplaceNote')}</p>
              {mode === 'replace' && <label className="ou-check og-confirm"><input type="checkbox" name="confirm" checked={confirm} onChange={(e) => setConfirm(e.target.checked)} />{t('rs.confirm')}</label>}
              <label className="ou-check"><input type="radio" name="mode" checked={mode === 'new'} onChange={() => setMode('new')} />{t('rs.modeNew')}</label>
              <p className="ou-hint">{t('rs.modeNewNote')}</p>
              {mode === 'new' && (
                <span className="og-pathrow">
                  <input className="ou-input ou-mono" aria-label={t('rs.target')} placeholder={t('rs.target')} value={target} onChange={(e) => setTarget(e.target.value)} />
                  <button type="button" className="ou-btn" onClick={() => void browse(api.pickFolder, setTarget, setErr, t)}><Icon name="folder" />{t('browse')}</button>
                </span>
              )}
            </div>
          )}
        </form>
      )}
    </Modal>
  );
}

export function Verification({ v, t, lang }: { v: Inspection; t: Tr; lang: Lang }) {
  const c = v.db_counts ?? {};
  const records = Object.entries(c).filter(([k]) => k !== 'vehicles').reduce((s, [, n]) => s + n, 0);
  const created = v.manifest ? new Date(v.manifest.created * 1000).toISOString().slice(0, 10) : null;
  const summary = (key: string): string => {
    switch (key) {
      case 'archive': return t('vb.sum.archive', { size: fmtBytes(v.archive_size, lang), sha: shortHash(v.archive_sha256) });
      case 'manifest': return v.manifest ? t('vb.sum.manifest', { schema: v.manifest.schema_version, app: v.manifest.app_version, date: fmtDate(created, lang) }) : '';
      case 'entries': return t('vb.sum.entries', { n: v.manifest?.files.length ?? 0 });
      case 'files': return t('vb.sum.files', { n: v.manifest?.files.length ?? 0, size: fmtBytes(v.bytes, lang) });
      case 'database': return t('vb.sum.database');
      case 'counts': return t('vb.sum.counts', { vehicles: fmtNum(c.vehicles ?? 0, 0, lang), records: fmtNum(records, 0, lang) });
      case 'documents': return t('vb.sum.documents', { n: v.documents_checked });
      default: return '';
    }
  };
  return (
    <div className="og-verification" data-testid="verification" data-ok={v.ok}>
      <div className={`ou-inline-msg ${v.ok ? 'ou-ok' : 'ou-error'} og-insp`} role="status">
        <Icon name={v.ok ? 'check' : 'alert'} />
        <div><b>{t(v.ok ? 'vb.ok' : 'vb.failed')}</b><p className="ou-mono">{v.path}</p>{v.ok && <p>{t('vb.recorded')}</p>}</div>
      </div>
      <table className="ou-table og-table og-steps">
        <colgroup><col style={{ width: 170 }} /><col style={{ width: 104 }} /><col /></colgroup>
        <thead><tr><th scope="col">{t('vb.step')}</th><th scope="col">{t('col.status')}</th><th scope="col">{t('vb.result')}</th></tr></thead>
        <tbody>{v.checks.map((s) => (
          <tr key={s.key} data-step={s.key} data-status={s.status}>
            <td>{t(`step.${s.key}` as Key)}</td>
            <td><span className={`ou-badge ${s.status === 'ok' ? 'ou-ok' : s.status === 'failed' ? 'ou-error' : ''}`}>{t(`st.${s.status}` as Key)}</span></td>
            <td className="og-step-detail">{s.status === 'ok' ? summary(s.key) : s.status === 'skipped' ? t('vb.skippedWhy') : <span title={t('vb.technical')}>{s.detail}</span>}</td>
          </tr>
        ))}</tbody>
      </table>
    </div>
  );
}

export function VerifyBackupDialog({ t, lang, errText, onClose, onVerified }: { t: Tr; lang: Lang; errText: ErrText; onClose: () => void; onVerified: () => void }) {
  const [path, setPath] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [res, setRes] = useState<Inspection | null>(null);
  const run = async () => {
    setRes(null);
    if (!path.trim()) { setErr(t('err.required')); return; }
    setBusy(true); setErr(null);
    try { const r = await api.verifyBackup(path.trim()); setRes(r); if (r.ok) onVerified(); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="verify-backup" className="og-form-dialog og-wide-dialog" title={t('vb.title')} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('close')}</button><button className="ou-btn ou-primary" disabled={busy} onClick={() => void run()}>{t('vb.run')}</button></>}>
      <ServerError text={err} />
      <form className="og-form" onSubmit={(e) => { e.preventDefault(); void run(); }}>
        <FieldRow id="vb-path" label={t('rs.path')} wide>
          <span className="og-pathrow">
            <input className="ou-input ou-mono" id="vb-path" name="path" value={path} spellCheck={false} onChange={(e) => { setPath(e.target.value); setRes(null); }} />
            <button type="button" className="ou-btn" onClick={() => void browse(api.pickBackup, (p) => { setPath(p); setRes(null); }, setErr, t)}><Icon name="folder" />{t('browse')}</button>
          </span>
        </FieldRow>
        <p className="og-wide ou-hint">{t('vb.note')}</p>
        <button type="submit" hidden />
      </form>
      {busy && <div className="og-busy"><span className="ou-spinner" /></div>}
      {res && <Verification v={res} t={t} lang={lang} />}
    </Modal>
  );
}

export function TemplateDialog({ vehicle, t, lang, errText, onDone, onClose }: { vehicle: Vehicle; t: Tr; lang: Lang; errText: ErrText; onDone: (created: number, skipped: string[]) => void; onClose: () => void }) {
  const [list, setList] = useState<(Template & { on: boolean; km: string; months: string })[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    api.templates(vehicle.id!, lang).then((ts) => setList(ts.map((x) => ({ ...x, on: false, km: x.interval_km != null ? String(x.interval_km) : '', months: x.interval_months != null ? String(x.interval_months) : '' })))).catch((e) => setErr(errText(e)));
  }, [vehicle.id, lang, errText]);
  const upd = (key: string, patch: Partial<{ on: boolean; km: string; months: string }>) => setList((l) => l && l.map((x) => (x.key === key ? { ...x, ...patch } : x)));
  const chosen = (list ?? []).filter((x) => x.on && !x.exists);
  const apply = async () => {
    const items = [];
    for (const x of chosen) {
      const km = x.km.trim() ? parseIntStrict(x.km) : null;
      const months = x.months.trim() ? parseIntStrict(x.months) : null;
      if ((x.km.trim() && (km == null || km <= 0)) || (x.months.trim() && (months == null || months <= 0)) || (km == null && months == null)) { setErr(`${x.name}: ${t('err.interval')}`); return; }
      items.push({ template: x.key, name: x.name, interval_km: km, interval_months: months });
    }
    setBusy(true); setErr(null);
    try { const r = await api.applyTemplates(vehicle.id!, items); onDone(r.created.length, r.skipped); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="templates" className="og-form-dialog" title={t('tpl.title')} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy || !chosen.length} onClick={() => void apply()}>{t('tpl.apply', { n: chosen.length })}</button></>}>
      <ServerError text={err} />
      <p className="ou-hint og-tpl-note">{t('tpl.note')}</p>
      {!list ? <div className="og-busy"><span className="ou-spinner" /></div> : !list.length ? <p className="og-side-note">{t('tpl.none')}</p> : (
        <div className="og-tpl" role="group" aria-label={t('tpl.title')}>
          <div className="og-tpl-head"><span /><span>{t('f.name')}</span><span>{t('f.interval_km')}</span><span>{t('f.interval_months')}</span></div>
          {list.map((x) => (
            <div key={x.key} className={`og-tpl-row ${x.exists ? 'og-tpl-exists' : ''}`} data-template={x.key}>
              <input type="checkbox" id={`tpl-${x.key}`} checked={x.on && !x.exists} disabled={x.exists} onChange={(e) => upd(x.key, { on: e.target.checked })} />
              <label htmlFor={`tpl-${x.key}`}>{x.name}{x.exists && <span className="ou-muted"> · {t('tpl.exists')}</span>}</label>
              <input className="ou-input og-num" aria-label={`${x.name}: ${t('f.interval_km')}`} name={`km-${x.key}`} inputMode="numeric" value={x.km} disabled={x.exists} onChange={(e) => upd(x.key, { km: e.target.value, on: true })} />
              <input className="ou-input og-num" aria-label={`${x.name}: ${t('f.interval_months')}`} name={`months-${x.key}`} inputMode="numeric" value={x.months} disabled={x.exists} onChange={(e) => upd(x.key, { months: e.target.value, on: true })} />
            </div>
          ))}
        </div>
      )}
    </Modal>
  );
}

export function DoneDialog({ r, vehicle, t, lang, today, errText, onSaved, onClose }: { r: Reminder; vehicle: Vehicle; t: Tr; lang: Lang; today: string; errText: ErrText; onSaved: (s: Service) => void; onClose: () => void }) {
  const [f, setF] = useState({ date: displayDate(today, lang), km: r.current_km != null && r.current_date === today ? String(r.current_km) : '', title: r.item, workshop: '', amount: '', currency: vehicle.currency as string, note: '' });
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (k: string, v: string) => setF((x) => ({ ...x, [k]: v }));
  const save = async () => {
    const e: Record<string, string> = {};
    const date = parseDate(f.date);
    if (!date) e.date = f.date.trim() ? 'err.date' : 'err.required';
    const km = f.km.trim() ? parseIntStrict(f.km) : null;
    if (f.km.trim() && (km == null || km < 0)) e.km = 'err.number';
    const amount = f.amount.trim() ? parseAmount(f.amount) : null;
    if (f.amount.trim() && (amount == null || amount < 0)) e.amount = 'err.amount';
    setErrors(e);
    if (Object.keys(e).length) return;
    setBusy(true); setErr(null);
    try {
      const res = await api.completeItem({ item_id: r.item_id, date: date!, km, title: f.title.trim(), workshop: f.workshop.trim(), amount, currency: f.currency as Currency, note: f.note });
      onSaved(res.service);
    } catch (x) { setErr(errText(x)); } finally { setBusy(false); }
  };
  const fe = (k: string) => (errors[k] ? t(errors[k] as Key) : undefined);
  const inp = (k: string, label: string, extra?: React.InputHTMLAttributes<HTMLInputElement>) => (
    <FieldRow id={`done-${k}`} label={label} error={fe(k)}>
      <input className="ou-input" id={`done-${k}`} name={k} value={(f as Record<string, string>)[k]} aria-invalid={!!fe(k)} onChange={(e) => set(k, e.target.value)} {...extra} />
    </FieldRow>
  );
  return (
    <Modal id="done" className="og-form-dialog" title={t('done.title', { item: r.item })} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy} onClick={() => void save()}>{t('done.run')}</button></>}>
      <ServerError text={err} />
      <form className="og-form" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        {inp('date', `${t('f.date')} *`, { placeholder: datePlaceholder(lang) })}
        {inp('km', t('f.km'), { inputMode: 'numeric', className: 'ou-input og-num' })}
        {inp('title', t('f.title'))}
        {inp('workshop', t('f.workshop'))}
        <FieldRow id="done-amount" label={t('f.amount')} error={fe('amount')}>
          <span className="og-money">
            <input className="ou-input og-num" id="done-amount" name="amount" inputMode="decimal" value={f.amount} aria-invalid={!!fe('amount')} onChange={(e) => set('amount', e.target.value)} />
            <select className="ou-select" aria-label={t('f.currency')} name="currency" value={f.currency} onChange={(e) => set('currency', e.target.value)}>{CURRENCIES.map((c) => <option key={c}>{c}</option>)}</select>
          </span>
        </FieldRow>
        <FieldRow id="done-note" label={t('f.note')} wide><textarea className="ou-textarea" id="done-note" rows={2} value={f.note} onChange={(e) => set('note', e.target.value)} /></FieldRow>
        <p className="og-wide ou-hint">{t('done.note')}</p>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}

export function PostponeDialog({ r, t, lang, today, errText, onSaved, onClose }: { r: Reminder; t: Tr; lang: Lang; today: string; errText: ErrText; onSaved: () => void; onClose: () => void }) {
  const [untilDate, setUntilDate] = useState('');
  const [untilKm, setUntilKm] = useState('');
  const [reason, setReason] = useState('');
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const due = [r.due_date ? fmtDate(r.due_date, lang) : null, r.due_km != null ? fmtKm(r.due_km, lang) : null].filter(Boolean).join(' · ') || '–';
  const save = async () => {
    const e: Record<string, string> = {};
    const d = untilDate.trim() ? parseDate(untilDate) : null;
    if (untilDate.trim() && !d) e.until_date = 'err.date';
    const km = untilKm.trim() ? parseIntStrict(untilKm) : null;
    if (untilKm.trim() && (km == null || km < 0)) e.until_km = 'err.number';
    if (!untilDate.trim() && !untilKm.trim()) e.until_date = 'err.postpone';
    if (!reason.trim()) e.reason = 'err.required';
    setErrors(e);
    if (Object.keys(e).length) return;
    setBusy(true); setErr(null);
    try { await api.postponeItem({ item_id: r.item_id, date: today, until_date: d, until_km: km, reason: reason.trim() }); onSaved(); } catch (x) { setErr(errText(x)); } finally { setBusy(false); }
  };
  const fe = (k: string) => (errors[k] ? t(errors[k] as Key) : undefined);
  return (
    <Modal id="postpone" className="og-form-dialog" title={t('pp.title', { item: r.item })} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy} onClick={() => void save()}>{t('pp.run')}</button></>}>
      <ServerError text={err} />
      <form className="og-form" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <p className="og-wide og-pp-cur">{t('pp.current', { what: due })}</p>
        {r.interval_months != null && (
          <FieldRow id="pp-date" label={t('pp.until_date')} error={fe('until_date')}>
            <input className="ou-input" id="pp-date" name="until_date" placeholder={datePlaceholder(lang)} value={untilDate} aria-invalid={!!fe('until_date')} onChange={(e) => setUntilDate(e.target.value)} />
          </FieldRow>
        )}
        {r.interval_km != null && (
          <FieldRow id="pp-km" label={t('pp.until_km')} error={fe('until_km') ?? (r.interval_months == null ? fe('until_date') : undefined)}>
            <input className="ou-input og-num" id="pp-km" name="until_km" inputMode="numeric" value={untilKm} aria-invalid={!!fe('until_km')} onChange={(e) => setUntilKm(e.target.value)} />
          </FieldRow>
        )}
        <FieldRow id="pp-reason" label={`${t('pp.reason')} *`} error={fe('reason')} wide>
          <input className="ou-input" id="pp-reason" name="reason" value={reason} aria-invalid={!!fe('reason')} onChange={(e) => setReason(e.target.value)} />
        </FieldRow>
        <p className="og-wide ou-hint">{t('pp.note')}</p>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}

export function PdfDialog({ vehicle, t, lang, today, errText, onDone, onClose }: { vehicle: Vehicle; t: Tr; lang: Lang; today: string; errText: ErrText; onDone: (r: ExportResult) => void; onClose: () => void }) {
  const initial = periodPreset('year', today);
  const [from, setFrom] = useState(initial.from ? displayDate(initial.from, lang) : '');
  const [to, setTo] = useState(initial.to ? displayDate(initial.to, lang) : '');
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const preset = (k: 'year' | 'last' | 'all' | '12m') => { const p = periodPreset(k, today); setFrom(p.from ? displayDate(p.from, lang) : ''); setTo(p.to ? displayDate(p.to, lang) : ''); };
  const run = async () => {
    const e: Record<string, string> = {};
    const a = from.trim() ? parseDate(from) : null;
    const b = to.trim() ? parseDate(to) : null;
    if (from.trim() && !a) e.from = 'err.date';
    if (to.trim() && !b) e.to = 'err.date';
    if (a && b && b < a) e.to = 'err.period';
    setErrors(e);
    if (Object.keys(e).length) return;
    setBusy(true); setErr(null);
    try { onDone(await api.exportData(vehicle.id!, 'pdf', lang, today, null, { from: a, to: b })); } catch (x) { setErr(errText(x)); } finally { setBusy(false); }
  };
  const fe = (k: string) => (errors[k] ? t(errors[k] as Key) : undefined);
  return (
    <Modal id="pdf" className="og-form-dialog" title={t('pdf.title', { name: vehicle.name })} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy} onClick={() => void run()}>{t('pdf.run')}</button></>}>
      <ServerError text={err} />
      <form className="og-form" onSubmit={(e) => { e.preventDefault(); void run(); }}>
        <div className="og-wide og-presets" role="group" aria-label={t('col.period')}>
          {(['year', 'last', '12m', 'all'] as const).map((k) => <button key={k} type="button" className="ou-btn" data-preset={k} onClick={() => preset(k)}>{t(`pdf.preset.${k}` as Key)}</button>)}
        </div>
        <FieldRow id="pdf-from" label={t('pdf.from')} error={fe('from')}><input className="ou-input" id="pdf-from" name="from" placeholder={`${datePlaceholder(lang)} · ${t('pdf.open')}`} value={from} aria-invalid={!!fe('from')} onChange={(e) => setFrom(e.target.value)} /></FieldRow>
        <FieldRow id="pdf-to" label={t('pdf.to')} error={fe('to')}><input className="ou-input" id="pdf-to" name="to" placeholder={`${datePlaceholder(lang)} · ${t('pdf.open')}`} value={to} aria-invalid={!!fe('to')} onChange={(e) => setTo(e.target.value)} /></FieldRow>
        <p className="og-wide ou-hint">{t('pdf.note')}</p>
        <button type="submit" hidden />
      </form>
    </Modal>
  );
}
