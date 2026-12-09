import { useState } from 'react';
import { api, isDesktop, type BackupResult, type Doc, type Inspection, type Item, type Restored, type Service, type Vehicle, type VinCheck } from './api';
import { Modal } from './components';
import { amountInput, datePlaceholder, fmtBytes, fmtDate, parseAmount, parseDate, parseIntStrict, type Lang } from './format';
import type { Key, Tr } from './i18n';
import { CURRENCIES, DOC_CATEGORIES, displayDate, emptyForm, FORMS, fromRecord, FUELS, toRecord, type Field, type FormErrors, type FormKind, type FormState } from './model';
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

export function DocumentDialog({ vehicle, services, t, lang, today, errText, onSaved, onClose }: { vehicle: Vehicle; services: Service[]; t: Tr; lang: Lang; today: string; errText: ErrText; onSaved: (d: Doc) => void; onClose: () => void }) {
  const [path, setPath] = useState('');
  const [name, setName] = useState('');
  const [category, setCategory] = useState('invoice');
  const [service, setService] = useState('');
  const [note, setNote] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const add = async () => {
    if (!path.trim()) { setErr(t('err.required')); return; }
    setBusy(true); setErr(null);
    try {
      onSaved(await api.addDocument({ vehicle_id: vehicle.id!, path: path.trim(), name: name.trim() || undefined, category, service_id: service ? Number(service) : null, note, today }));
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="document" className="og-form-dialog" title={t('dlgNew', { what: t('rec.document') })} onClose={onClose}
      footer={<><button className="ou-btn" onClick={onClose}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={busy} onClick={() => void add()}>{t('save')}</button></>}>
      <ServerError text={err} />
      <form className="og-form" onSubmit={(e) => { e.preventDefault(); void add(); }}>
        <FieldRow id="doc-path" label={`${t('doc.file')} *`} wide>
          <span className="og-pathrow">
            <input className="ou-input ou-mono" id="doc-path" name="path" placeholder={t('doc.filePlaceholder')} value={path} spellCheck={false} onChange={(e) => setPath(e.target.value)} />
            <button type="button" className="ou-btn" onClick={() => void browse(api.pickFile, setPath, setErr, t)}><Icon name="folder" />{t('browse')}</button>
          </span>
        </FieldRow>
        <FieldRow id="doc-name" label={t('f.name')}><input className="ou-input" id="doc-name" name="name" value={name} onChange={(e) => setName(e.target.value)} /></FieldRow>
        <FieldRow id="doc-cat" label={t('f.category')}><select className="ou-select" id="doc-cat" name="category" value={category} onChange={(e) => setCategory(e.target.value)}>{DOC_CATEGORIES.map((c) => <option key={c} value={c}>{t(`doccat.${c}` as Key)}</option>)}</select></FieldRow>
        <FieldRow id="doc-svc" label={t('f.service_id')}>
          <select className="ou-select" id="doc-svc" value={service} onChange={(e) => setService(e.target.value)}>
            <option value="">–</option>
            {[...services].reverse().map((s) => <option key={s.id} value={s.id}>{`${fmtDate(s.date, lang)} · ${s.title}`}</option>)}
          </select>
        </FieldRow>
        <FieldRow id="doc-note" label={t('f.note')} wide><textarea className="ou-textarea" id="doc-note" rows={2} value={note} onChange={(e) => setNote(e.target.value)} /></FieldRow>
        <p className="og-wide ou-hint">{t('doc.copyNote')}</p>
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
  const name = `opengarage-backup-${today}.zip`;
  const run = async () => {
    if (!path.trim()) { setErr(t('err.required')); return; }
    setBusy(true); setErr(null);
    try { setRes(await api.backup(path.trim())); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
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
      ) : (
        <form className="og-form" onSubmit={(e) => { e.preventDefault(); void run(); }}>
          <FieldRow id="bk-path" label={t('bk.path')} wide>
            <span className="og-pathrow">
              <input className="ou-input ou-mono" id="bk-path" name="path" placeholder={t('bk.pathPlaceholder')} value={path} spellCheck={false} onChange={(e) => setPath(e.target.value)} />
              <button type="button" className="ou-btn" onClick={() => void browse(() => api.pickSave(name, 'zip'), setPath, setErr, t)}><Icon name="folder" />{t('browse')}</button>
            </span>
          </FieldRow>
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
