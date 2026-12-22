import { useEffect, useState, type ReactNode } from 'react';
import {
  api, ApiError, isDesktop, KINDS, parseError, type AuthKind, type Estimate, type FileCheck, type Found, type Info, type Job, type Kind, type Meta,
  type Printer, type PrinterInput, type Profile, type Settings, type Spool, type Task, type TaskView,
} from './api';
import { EstimateBox, FilePreview, layerText, PreviewImage } from './costs';
import type { Key, Lang, Tr } from './i18n';
import { fmtBytes, fmtDuration, fmtGrams, fmtHours, fmtMetres, fmtNumber, fmtPrice, fmtTemp, matchesMaterial, parseNumber, startable, type Locale } from './model';
import { Icon } from './ui';

export type TErr = (e: unknown) => string;

export interface StartSpec {
  kind: 'job' | 'remote';
  jobId?: number;
  path?: string;
  jobName: string;
  sha256?: string;
  remote?: { filament_mm: number | null; est_time_s: number | null };
  meta: Meta | null;
  printerId: number | null;
  prompt: boolean;
  printers: Printer[];
}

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

function Field({ label, error, children, wide, hint }: { label: string; error?: string; children: ReactNode; wide?: boolean; hint?: ReactNode }) {
  return (
    <label className={`ou-field op-field${wide ? ' op-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

const fieldError = (err: ApiError | null, field: string, tErr: TErr) => (err && err.params.field === field ? tErr(err) : undefined);
const num = (s: string) => parseNumber(s);
const optNum = (field: string, s: string) => {
  if (!s.trim()) return null;
  const v = num(s);
  if (v == null) throw new ApiError('invalid', field, { field });
  return v;
};

export function PrinterDialog({ t, tErr, currency, printer, prefill, profiles, onClose, onSaved }: {
  t: Tr; tErr: TErr; currency: string; printer: Printer | null; prefill?: { kind: Kind; url: string; name: string }; profiles: Profile[];
  onClose: () => void; onSaved: (p: Printer, plaintext: boolean) => void;
}) {
  const [f, setF] = useState(() => ({
    name: printer?.name ?? prefill?.name ?? '', kind: (printer?.kind ?? prefill?.kind ?? 'moonraker') as Kind | 'bambu', url: printer?.url ?? prefill?.url ?? '',
    profile_id: printer?.profile_id ?? profiles[0]?.id ?? 1, auth: (printer?.auth ?? 'none') as AuthKind, user: printer?.user ?? '', secret: '', notes: printer?.notes ?? '',
    auto_start: printer?.auto_start ?? false, avg_w: printer?.avg_w != null ? String(printer.avg_w) : '', wear_h: printer?.wear_h != null ? String(printer.wear_h) : '',
  }));
  const [err, setErr] = useState<ApiError | null>(null);
  const [needPlain, setNeedPlain] = useState(false);
  const [plain, setPlain] = useState(false);
  const [busy, setBusy] = useState(false);
  const [test, setTest] = useState<{ ok: boolean; text: string } | null>(null);
  const set = <K extends keyof typeof f>(k: K) => (v: (typeof f)[K]) => { setF((x) => ({ ...x, [k]: v })); setTest(null); };
  const bambu = f.kind === 'bambu';
  const http = f.url.trim().toLowerCase().startsWith('http://');
  const input = (): PrinterInput => ({ id: printer?.id, name: f.name, kind: f.kind as Kind, url: f.url, profile_id: f.profile_id, auth: f.auth, user: f.auth === 'digest' ? f.user : null, auto_start: f.auto_start, notes: f.notes, avg_w: optNum('avg_w', f.avg_w), wear_h: optNum('wear_h', f.wear_h) });
  const save = async () => {
    setBusy(true); setErr(null);
    try {
      const p = await api.savePrinter(input(), f.secret || null, plain);
      onSaved(p, p.secret_in === 'file');
    } catch (e) {
      const x = parseError(e);
      if (x.code === 'keychain_unavailable') setNeedPlain(true);
      setErr(x);
    } finally { setBusy(false); }
  };
  const doTest = async () => {
    setBusy(true); setTest(null);
    try {
      const r = await api.testPrinter(input(), f.secret || null);
      const v = r.version as Record<string, string | null>;
      setTest({ ok: true, text: t('testOk', { s: String(v.text ?? v.server ?? ''), st: t(`state.${r.state}` as Key) }) });
    } catch (e) { setTest({ ok: false, text: tErr(e) }); } finally { setBusy(false); }
  };
  const authOptions: AuthKind[] = f.kind === 'prusalink' ? ['digest', 'api_key', 'none'] : ['api_key', 'none'];
  return (
    <Modal id="printer" title={printer ? t('editPrinter', { n: printer.name }) : t('addPrinter')} onClose={onClose} className="op-printer-dlg" onSubmit={() => void save()}
      footer={<>
        <span className="op-foot-note">{t('printerFoot')}</span>
        <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button type="button" className="ou-btn" disabled={busy || bambu} onClick={() => void doTest()}>{t('testConnection')}</button>
        <button type="submit" className="ou-btn ou-primary" disabled={busy || bambu || (needPlain && !plain)}>{t('save')}</button>
      </>}>
      <div className="op-form">
        <Field label={t('field.name')} error={fieldError(err, 'name', tErr)}>
          <input className="ou-input" aria-label={t('field.name')} value={f.name} autoFocus onChange={(e) => set('name')(e.target.value)} />
        </Field>
        <Field label={t('field.kind')} error={fieldError(err, 'kind', tErr)}>
          <select className="ou-select" aria-label={t('field.kind')} value={f.kind} onChange={(e) => { const k = e.target.value as Kind; set('kind')(k); if (k !== 'prusalink' && f.auth === 'digest') set('auth')('api_key'); if (k === 'prusalink') set('auth')('digest'); }}>
            {KINDS.map((k) => <option key={k} value={k}>{t(`kind.${k}` as Key)}</option>)}
            <option value="bambu">{t('kind.bambu')}</option>
          </select>
        </Field>
        {bambu && <p className="ou-inline-msg ou-warn op-wide" role="alert">{t('bambuReason')}</p>}
        <Field label={t('field.url')} wide error={fieldError(err, 'url', tErr)} hint={t(`urlHint.${bambu ? 'moonraker' : f.kind}` as Key)}>
          <input className="ou-input ou-mono" aria-label={t('field.url')} placeholder="http://192.168.1.50" value={f.url} spellCheck={false} onChange={(e) => set('url')(e.target.value)} />
        </Field>
        {http && <p className="ou-inline-msg ou-warn op-wide" data-testid="unencrypted-note">{t('unencryptedNote')}</p>}
        <Field label={t('field.profile')} error={fieldError(err, 'profile_id', tErr)}>
          <select className="ou-select" aria-label={t('field.profile')} value={f.profile_id} onChange={(e) => set('profile_id')(Number(e.target.value))}>
            {profiles.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
        </Field>
        <Field label={t('field.auth')} error={fieldError(err, 'auth', tErr)}>
          <select className="ou-select" aria-label={t('field.auth')} value={f.auth} onChange={(e) => set('auth')(e.target.value as AuthKind)}>
            {authOptions.map((a) => <option key={a} value={a}>{t(`auth.${a}` as Key)}</option>)}
          </select>
        </Field>
        {f.auth === 'digest' && (
          <Field label={t('field.user')} error={fieldError(err, 'user', tErr)}>
            <input className="ou-input" aria-label={t('field.user')} value={f.user} autoComplete="off" onChange={(e) => set('user')(e.target.value)} />
          </Field>
        )}
        {f.auth !== 'none' && (
          <Field label={t(f.auth === 'digest' ? 'field.password' : 'field.apiKey')} error={fieldError(err, 'secret', tErr)} hint={printer?.secret_in ? t('secretKeep') : t('secretHint')}>
            <input className="ou-input ou-mono" type="password" aria-label={t(f.auth === 'digest' ? 'field.password' : 'field.apiKey')} value={f.secret} autoComplete="new-password" spellCheck={false} onChange={(e) => set('secret')(e.target.value)} />
          </Field>
        )}
        <Field label={t('field.notes')} wide>
          <input className="ou-input" aria-label={t('field.notes')} value={f.notes} onChange={(e) => set('notes')(e.target.value)} />
        </Field>
        <Field label={t('field.avgW')} error={fieldError(err, 'avg_w', tErr)} hint={t('avgWHint')}>
          <input className="ou-input" inputMode="decimal" aria-label={t('field.avgW')} value={f.avg_w} onChange={(e) => set('avg_w')(e.target.value)} />
        </Field>
        <Field label={t('field.wearH', { c: currency })} error={fieldError(err, 'wear_h', tErr)} hint={t('wearHint')}>
          <input className="ou-input" inputMode="decimal" aria-label={t('field.wearH', { c: currency })} value={f.wear_h} onChange={(e) => set('wear_h')(e.target.value)} />
        </Field>
        <label className="ou-check op-wide"><input type="checkbox" checked={f.auto_start} onChange={(e) => set('auto_start')(e.target.checked)} />{t('autoStartLabel')}</label>
      </div>
      {test && <p className={`ou-inline-msg ${test.ok ? 'ou-ok' : 'ou-error'}`} role="status" data-testid="test-result">{test.text}</p>}
      {needPlain && (
        <div className="ou-inline-msg ou-warn op-plain" role="alert">
          <div>
            <b>{t('keychainMissing')}</b>
            <p>{t('keychainMissingBody')}</p>
            <label className="ou-check"><input type="checkbox" checked={plain} onChange={(e) => setPlain(e.target.checked)} data-testid="allow-plaintext" />{t('allowPlaintext')}</label>
          </div>
        </div>
      )}
      {err && !['name', 'url', 'kind', 'auth', 'user', 'secret', 'profile_id', 'avg_w', 'wear_h'].includes(String(err.params.field)) && err.code !== 'keychain_unavailable' && <p className="ou-inline-msg ou-error" role="alert">{tErr(err)}</p>}
    </Modal>
  );
}

export function FindingsTable({ t, check, locale }: { t: Tr; check: FileCheck; locale: Locale }) {
  const c = check.check;
  return (
    <>
      <table className="ou-table ou-dense op-findings">
        <thead><tr><th className="ou-num">{t('col.line')}</th><th>{t('col.command')}</th><th>{t('col.reason')}</th><th>{t('col.text')}</th></tr></thead>
        <tbody>
          {c.findings.map((f) => (
            <tr key={`${f.line}-${f.code}`} data-line={f.line}>
              <td className="ou-num">{fmtNumber(f.line, locale)}</td>
              <td className="ou-mono">{f.code}</td>
              <td className="op-trunc" title={t(`rule.${f.rule}` as Key, { v: f.value != null ? fmtTemp(f.value, locale) : '', l: f.limit != null ? fmtTemp(f.limit, locale) : '' })}>{t(`rule.${f.rule}` as Key, { v: f.value != null ? fmtTemp(f.value, locale) : '', l: f.limit != null ? fmtTemp(f.limit, locale) : '' })}</td>
              <td className="ou-mono op-trunc" title={f.text}>{f.text}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {c.more_findings > 0 && <p className="op-side-note">{t('moreFindings', { n: c.more_findings })}</p>}
    </>
  );
}

export function AddJobDialog({ t, tErr, locale, printers, printer, onClose, onAdded }: {
  t: Tr; tErr: TErr; locale: Locale; printers: Printer[]; printer: number | null; onClose: () => void; onAdded: (j: Job) => void;
}) {
  const [path, setPath] = useState('');
  const [pid, setPid] = useState<number | null>(printer);
  const [check, setCheck] = useState<FileCheck | null>(null);
  const [override, setOverride] = useState(false);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const doCheck = async () => {
    setBusy(true); setErr(''); setCheck(null); setOverride(false);
    try { setCheck(await api.checkFile(path.trim(), pid)); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const add = async () => {
    if (!check) return void doCheck();
    setBusy(true); setErr('');
    try { onAdded(await api.queueAdd(path.trim(), pid, check.blocked && override)); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const m = check?.check.meta;
  return (
    <Modal id="job" title={t('addJob')} onClose={onClose} className="op-wide-dlg" onSubmit={() => void add()}
      footer={<>
        <span className="op-foot-note">{t('jobFoot')}</span>
        <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button type="button" className="ou-btn" disabled={busy || !path.trim()} onClick={() => void doCheck()}>{t('checkFile')}</button>
        <button type="submit" className="ou-btn ou-primary" disabled={busy || !check || (check.blocked && !override)}>{check?.blocked ? t('addAnyway') : t('addToQueue')}</button>
      </>}>
      <p className="op-dlg-text">{t('jobHelp')}</p>
      <div className="op-form">
        <Field label={t('field.gcode')} wide>
          <div className="op-path">
            <input className="ou-input ou-mono" aria-label={t('field.gcode')} placeholder={t('pathPlaceholder')} value={path} spellCheck={false} autoFocus data-testid="job-path"
              onChange={(e) => { setPath(e.target.value); setCheck(null); }} />
            {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFile().then((p) => { if (p) { setPath(p); setCheck(null); } })}><Icon name="folder" />{t('browse')}</button>}
          </div>
        </Field>
        <Field label={t('field.checkAgainst')} wide hint={t('checkAgainstHint')}>
          <select className="ou-select" aria-label={t('field.checkAgainst')} value={pid ?? ''} onChange={(e) => { setPid(e.target.value ? Number(e.target.value) : null); setCheck(null); }}>
            <option value="">{t('anyPrinterStrict')}</option>
            {printers.map((p) => <option key={p.id} value={p.id}>{p.name} · {p.profile_name}</option>)}
          </select>
        </Field>
      </div>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
      {check && (
        <div className="op-check" data-testid="check-result">
          <p className={`ou-inline-msg ${check.blocked ? 'ou-error' : 'ou-ok'}`}>{check.blocked ? t('checkBlocked', { n: check.check.findings.length + check.check.more_findings }) : t('checkOk', { n: fmtNumber(check.check.lines, locale) })}</p>
          <div className="op-with-preview"><PreviewImage t={t} p={check.preview} /><div className="op-props-grid">
            <span>{t('field.size')}</span><b>{fmtBytes(check.check.bytes, locale)}</b>
            <span>{t('field.slicer')}</span><b>{m?.slicer ?? t('notInFile')}</b>
            <span>{t('col.estTime')}</span><b>{m?.est_time_s != null ? fmtDuration(m.est_time_s) : t('notInFile')}</b>
            <span>{t('col.filament')}</span><b>{m?.filament_g != null ? fmtGrams(m.filament_g, locale) : m?.filament_mm != null ? fmtMetres(m.filament_mm / 1000, locale) : t('notInFile')}</b>
            <span>{t('col.material')}</span><b>{m?.material ?? t('notInFile')}</b>
            <span>{t('field.layer')}</span><b>{layerText(t, m, locale)}</b>
            <span>{t('field.limitsUsed')}</span><b>{fmtTemp(check.check.limits.nozzle_max, locale)} / {fmtTemp(check.check.limits.bed_max, locale)}</b>
          </div></div>
          {check.blocked && <FindingsTable t={t} check={check} locale={locale} />}
          {check.blocked && (
            <label className="ou-check op-override"><input type="checkbox" checked={override} onChange={(e) => setOverride(e.target.checked)} data-testid="override" /><span>{t('overrideLabel')}</span></label>
          )}
        </div>
      )}
    </Modal>
  );
}

export function StartDialog({ t, tErr, locale, spec, spools, onClose, onStarted }: {
  t: Tr; tErr: TErr; locale: Locale; spec: StartSpec; spools: Spool[]; onClose: (dismiss: boolean) => void; onStarted: (printerId: number) => void;
}) {
  const choices = spec.kind === 'remote' ? spec.printers.filter((p) => p.id === spec.printerId) : spec.printers;
  const [pid, setPid] = useState<number | null>(() => {
    const pre = choices.find((p) => p.id === spec.printerId && startable(p));
    return pre?.id ?? choices.find(startable)?.id ?? null;
  });
  const [clear, setClear] = useState(false);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const p = choices.find((x) => x.id === pid) ?? null;
  const spool = p?.spool_id != null ? spools.find((s) => s.id === p.spool_id) ?? null : null;
  const mat = matchesMaterial(spec.meta?.material, spool?.material);
  const [est, setEst] = useState<Estimate | null>(null);
  useEffect(() => {
    setEst(null);
    if (pid == null) return;
    let live = true;
    api.estimate({ printer_id: pid, job_id: spec.jobId, ...spec.remote }).then((e) => { if (live) setEst(e); }, () => undefined);
    return () => { live = false; };
  }, [pid, spec.jobId, p?.spool_id, spool?.remaining_g]);
  const start = async () => {
    if (!p || !clear) return;
    setBusy(true); setErr('');
    try {
      if (spec.kind === 'job') await api.queueStart(spec.jobId!, p.id);
      else await api.startRemote(p.id, spec.path!);
      onStarted(p.id);
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="start" title={spec.prompt ? t('promptTitle', { n: p?.name ?? '' }) : t('startTitle', { n: spec.jobName })} onClose={() => onClose(false)} className="op-start-dlg" onSubmit={() => void start()}
      footer={<>
        {spec.prompt && <button type="button" className="ou-btn" onClick={() => onClose(true)}>{t('notNow')}</button>}
        <button type="button" className="ou-btn" onClick={() => onClose(false)}>{t('cancel')}</button>
        <button type="submit" className="ou-btn ou-primary" disabled={busy || !p || !clear} data-testid="start-confirm">{busy ? <span className="ou-spinner" /> : <Icon name="play" />}{t('startPrint')}</button>
      </>}>
      {spec.prompt && <p className="op-dlg-text">{t('promptBody', { j: spec.jobName })}</p>}
      <div className="op-form">
        <Field label={t('col.printer')} wide>
          <select className="ou-select" aria-label={t('col.printer')} value={pid ?? ''} disabled={spec.prompt || spec.kind === 'remote'} onChange={(e) => setPid(Number(e.target.value))}>
            {!choices.some(startable) && <option value="">{t('noIdlePrinter')}</option>}
            {choices.map((x) => <option key={x.id} value={x.id} disabled={!startable(x)}>{x.name} · {t(`state.${x.phase}` as Key)}</option>)}
          </select>
        </Field>
      </div>
      <div className="op-with-preview"><FilePreview t={t} sha={spec.sha256} /><div className="op-props-grid">
        <span>{t('col.file')}</span><b className="ou-mono">{spec.jobName}</b>
        {spec.meta && <><span>{t('col.estTime')}</span><b>{spec.meta.est_time_s != null ? fmtDuration(spec.meta.est_time_s) : t('notInFile')}</b></>}
        {spec.meta && <><span>{t('col.filament')}</span><b>{spec.meta.filament_g != null ? fmtGrams(spec.meta.filament_g, locale) : t('notInFile')}</b></>}
        {spec.meta && <><span>{t('col.material')}</span><b>{spec.meta.material ?? t('notInFile')}</b><span>{t('field.layer')}</span><b>{layerText(t, spec.meta, locale)}</b></>}
        <span>{t('loadedSpool')}</span><b>{spool ? `${spool.name} · ${spool.material} · ${fmtGrams(spool.remaining_g, locale)}` : t('noSpool')}</b>
      </div></div>
      {est && <EstimateBox t={t} e={est} locale={locale} />}
      {spec.kind === 'remote' && <p className="ou-inline-msg ou-warn">{t('remoteNotChecked')}</p>}
      {mat === false && <p className="ou-inline-msg ou-warn">{t('materialMismatch', { f: spec.meta?.material ?? '', s: spool?.material ?? '' })}</p>}
      <label className="ou-check op-bedclear"><input type="checkbox" checked={clear} onChange={(e) => setClear(e.target.checked)} data-testid="bed-clear" /><span>{t('bedClear')}</span></label>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
    </Modal>
  );
}

const MATERIALS = ['PLA', 'PETG', 'ABS', 'ASA', 'TPU', 'PA', 'PC', 'PVA', 'HIPS'];

export function SpoolDialog({ t, tErr, locale, currency, spool, onClose, onSaved }: { t: Tr; tErr: TErr; locale: Locale; currency: string; spool: Spool | null; onClose: () => void; onSaved: (s: Spool) => void }) {
  const [f, setF] = useState(() => ({
    name: spool?.name ?? '', material: spool?.material ?? 'PLA', colour: spool?.colour ?? '#3a6ea5', vendor: spool?.vendor ?? '',
    diameter: String(spool?.diameter ?? 1.75), density: String(spool?.density ?? 1.24), total_g: String(spool?.total_g ?? 1000), remaining_g: String(spool?.remaining_g ?? 1000), notes: spool?.notes ?? '', price: spool?.price != null ? String(spool.price) : '',
  }));
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (k: keyof typeof f) => (v: string) => setF((x) => ({ ...x, [k]: v }));
  const save = async () => {
    setBusy(true); setErr(null);
    try {
      onSaved(await api.saveSpool({ id: spool?.id ?? 0, name: f.name, material: f.material, colour: f.colour, vendor: f.vendor, diameter: num(f.diameter) ?? NaN, density: num(f.density) ?? NaN, total_g: num(f.total_g) ?? NaN, remaining_g: num(f.remaining_g) ?? NaN, notes: f.notes, price: optNum('price', f.price) }));
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const fe = (k: string) => fieldError(err, k, tErr);
  const [price, total] = [num(f.price), num(f.total_g)];
  const perG = price != null && price >= 0 && total != null && total > 0 ? price / total : null;
  return (
    <Modal id="spool" title={spool ? t('editSpool', { n: spool.name }) : t('addSpool')} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy}>{t('save')}</button></>}>
      <div className="op-form">
        <Field label={t('field.name')} error={fe('name')}><input className="ou-input" aria-label={t('field.name')} value={f.name} autoFocus onChange={(e) => set('name')(e.target.value)} /></Field>
        <Field label={t('col.material')} error={fe('material')}>
          <input className="ou-input" aria-label={t('col.material')} list="op-materials" value={f.material} onChange={(e) => set('material')(e.target.value)} />
          <datalist id="op-materials">{MATERIALS.map((m) => <option key={m} value={m} />)}</datalist>
        </Field>
        <Field label={t('field.colour')} error={fe('colour')}>
          <div className="op-path"><input type="color" className="op-colour" aria-label={t('field.colour')} value={/^#[0-9a-f]{6}$/i.test(f.colour) ? f.colour : '#000000'} onChange={(e) => set('colour')(e.target.value)} /><input className="ou-input ou-mono" aria-label={t('field.colourHex')} value={f.colour} onChange={(e) => set('colour')(e.target.value)} /></div>
        </Field>
        <Field label={t('col.vendor')} error={fe('vendor')}><input className="ou-input" aria-label={t('col.vendor')} value={f.vendor} onChange={(e) => set('vendor')(e.target.value)} /></Field>
        <Field label={t('field.diameterMm')} error={fe('diameter')}>
          <select className="ou-select" aria-label={t('field.diameterMm')} value={f.diameter} onChange={(e) => set('diameter')(e.target.value)}>
            {['1.75', '2.85', '3'].map((d) => <option key={d} value={d}>{d}</option>)}
          </select>
        </Field>
        <Field label={t('field.density')} error={fe('density')} hint={t('densityHint')}><input className="ou-input" inputMode="decimal" aria-label={t('field.density')} value={f.density} onChange={(e) => set('density')(e.target.value)} /></Field>
        <Field label={t('field.totalG')} error={fe('total_g')}><input className="ou-input" inputMode="decimal" aria-label={t('field.totalG')} value={f.total_g} onChange={(e) => set('total_g')(e.target.value)} /></Field>
        <Field label={t('field.remainingG')} error={fe('remaining_g')} hint={t('remainingHint')}><input className="ou-input" inputMode="decimal" aria-label={t('field.remainingG')} value={f.remaining_g} onChange={(e) => set('remaining_g')(e.target.value)} /></Field>
        <Field label={t('field.price', { c: currency })} error={fe('price')} hint={perG != null ? t('pricePerG', { p: fmtPrice(perG, currency, locale) }) : t('priceHint')}><input className="ou-input" inputMode="decimal" aria-label={t('field.price', { c: currency })} value={f.price} onChange={(e) => set('price')(e.target.value)} /></Field>
        <Field label={t('field.notes')}><input className="ou-input" aria-label={t('field.notes')} value={f.notes} onChange={(e) => set('notes')(e.target.value)} /></Field>
      </div>
      {err && !err.params.field && <p className="ou-inline-msg ou-error" role="alert">{tErr(err)}</p>}
    </Modal>
  );
}

export function ProfileDialog({ t, tErr, profile, onClose, onSaved }: { t: Tr; tErr: TErr; profile: Profile | null; onClose: () => void; onSaved: (p: Profile) => void }) {
  const s = (v: number | null | undefined, d: string) => (v == null ? d : String(v));
  const [f, setF] = useState(() => ({
    name: profile?.name ?? '', nozzle_max: s(profile?.nozzle_max, '260'), bed_max: s(profile?.bed_max, '100'), chamber_max: profile ? s(profile.chamber_max, '') : '',
    nozzle_confirm: s(profile?.nozzle_confirm, '240'), bed_confirm: s(profile?.bed_confirm, '90'), nozzle_diameter: s(profile?.nozzle_diameter, '0.4'), notes: profile?.notes ?? '',
  }));
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (k: keyof typeof f) => (v: string) => setF((x) => ({ ...x, [k]: v }));
  const save = async () => {
    setBusy(true); setErr(null);
    try {
      onSaved(await api.saveProfile({
        id: profile?.id ?? 0, name: f.name, nozzle_max: num(f.nozzle_max) ?? NaN, bed_max: num(f.bed_max) ?? NaN, chamber_max: f.chamber_max.trim() ? num(f.chamber_max) ?? NaN : null,
        nozzle_confirm: num(f.nozzle_confirm) ?? NaN, bed_confirm: num(f.bed_confirm) ?? NaN, nozzle_diameter: num(f.nozzle_diameter) ?? NaN, notes: f.notes,
      }));
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const fe = (k: string) => fieldError(err, k, tErr);
  const n = (k: keyof typeof f, label: string, hint?: string) => (
    <Field label={label} error={fe(k)} hint={hint}><input className="ou-input" inputMode="decimal" aria-label={label} value={f[k]} onChange={(e) => set(k)(e.target.value)} /></Field>
  );
  return (
    <Modal id="profile" title={profile ? t('editProfile', { n: profile.name }) : t('addProfile')} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy}>{t('save')}</button></>}>
      <p className="op-dlg-text">{t('profileHelp')}</p>
      <div className="op-form">
        <Field label={t('field.name')} wide error={fe('name')}><input className="ou-input" aria-label={t('field.name')} value={f.name} autoFocus onChange={(e) => set('name')(e.target.value)} /></Field>
        {n('nozzle_max', t('col.nozzleMax'))}
        {n('bed_max', t('col.bedMax'))}
        {n('nozzle_confirm', t('field.nozzleConfirm'), t('confirmHint'))}
        {n('bed_confirm', t('field.bedConfirm'), t('confirmHint'))}
        {n('chamber_max', t('col.chamberMax'), t('chamberHint'))}
        {n('nozzle_diameter', t('col.nozzleDia'))}
        <Field label={t('field.notes')} wide><input className="ou-input" aria-label={t('field.notes')} value={f.notes} onChange={(e) => set('notes')(e.target.value)} /></Field>
      </div>
      {err && !err.params.field && <p className="ou-inline-msg ou-error" role="alert">{tErr(err)}</p>}
    </Modal>
  );
}

export function TaskDialog({ t, tErr, task, printerId, printers, onClose, onSaved }: {
  t: Tr; tErr: TErr; task: TaskView | null; printerId: number | null; printers: Printer[]; onClose: () => void; onSaved: (x: Task) => void;
}) {
  const [f, setF] = useState(() => ({
    printer_id: task?.printer_id ?? printerId ?? printers[0]?.id ?? 0, name: task?.name ?? '', kind: task?.kind ?? 'custom',
    interval_h: task?.interval_h != null ? String(task.interval_h) : '', interval_m: task?.interval_m != null ? String(task.interval_m) : '', notes: task?.notes ?? '',
  }));
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const set = <K extends keyof typeof f>(k: K) => (v: (typeof f)[K]) => setF((x) => ({ ...x, [k]: v }));
  const save = async () => {
    setBusy(true); setErr(null);
    try {
      onSaved(await api.saveTask({ id: task?.id ?? 0, printer_id: f.printer_id, name: f.name, kind: f.kind as Task['kind'], interval_h: f.interval_h.trim() ? num(f.interval_h) ?? NaN : null, interval_m: f.interval_m.trim() ? num(f.interval_m) ?? NaN : null, notes: f.notes }));
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const fe = (k: string) => fieldError(err, k, tErr);
  return (
    <Modal id="task" title={task ? t('editTask', { n: task.name }) : t('addTask')} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy}>{t('save')}</button></>}>
      <p className="op-dlg-text">{t('taskHelp')}</p>
      <div className="op-form">
        <Field label={t('col.printer')}>
          <select className="ou-select" aria-label={t('col.printer')} value={f.printer_id} disabled={!!task} onChange={(e) => set('printer_id')(Number(e.target.value))}>
            {printers.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
        </Field>
        <Field label={t('field.taskKind')}>
          <select className="ou-select" aria-label={t('field.taskKind')} value={f.kind} onChange={(e) => set('kind')(e.target.value as Task['kind'])}>
            {['nozzle', 'belts', 'lubrication', 'custom'].map((k) => <option key={k} value={k}>{t(`tk.${k}` as Key)}</option>)}
          </select>
        </Field>
        <Field label={t('field.name')} wide error={fe('name')}><input className="ou-input" aria-label={t('field.name')} value={f.name} autoFocus onChange={(e) => set('name')(e.target.value)} /></Field>
        <Field label={t('field.intervalH')} error={fe('interval_h') ?? fe('interval')}><input className="ou-input" inputMode="decimal" aria-label={t('field.intervalH')} value={f.interval_h} onChange={(e) => set('interval_h')(e.target.value)} /></Field>
        <Field label={t('field.intervalM')} error={fe('interval_m')}><input className="ou-input" inputMode="decimal" aria-label={t('field.intervalM')} value={f.interval_m} onChange={(e) => set('interval_m')(e.target.value)} /></Field>
        <Field label={t('field.notes')} wide><input className="ou-input" aria-label={t('field.notes')} value={f.notes} onChange={(e) => set('notes')(e.target.value)} /></Field>
      </div>
      {err && !err.params.field && <p className="ou-inline-msg ou-error" role="alert">{tErr(err)}</p>}
    </Modal>
  );
}

export function TaskDoneDialog({ t, tErr, locale, task, onClose, onDone }: { t: Tr; tErr: TErr; locale: Locale; task: TaskView; onClose: () => void; onDone: () => void }) {
  const [note, setNote] = useState('');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const done = async () => {
    setBusy(true); setErr('');
    try { await api.taskDone(task.id, note); onDone(); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="done" title={t('markDoneTitle', { n: task.name, p: task.printer_name })} onClose={onClose} onSubmit={() => void done()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy}>{t('markDone')}</button></>}>
      <p className="op-dlg-text">{t('markDoneBody', { h: fmtHours(task.used_h * 3600, locale), m: fmtMetres(task.used_m, locale) })}</p>
      <Field label={t('field.note')}><input className="ou-input" aria-label={t('field.note')} value={note} autoFocus onChange={(e) => setNote(e.target.value)} /></Field>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, lang, setLang, theme, setTheme, info, onClose, onSaved }: {
  t: Tr; tErr: TErr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; info: Info | null; onClose: () => void; onSaved: (s: Settings) => void;
}) {
  const [s, setS] = useState<Settings | null>(null);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const [kwh, setKwh] = useState('');
  useEffect(() => { api.settings().then((x) => { setS(x); setKwh(x.kwh_price != null ? String(x.kwh_price) : ''); }, (e) => setErr(tErr(e))); }, []);
  const save = async () => {
    if (!s) return;
    setBusy(true); setErr('');
    try { onSaved(await api.saveSettings({ ...s, kwh_price: optNum('kwh_price', kwh) })); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const sw = (k: 'notify_finished' | 'notify_failed' | 'notify_paused' | 'discovery', label: string, hint: string) => (
    <div className="ou-setting">
      <div><b>{label}</b><p>{hint}</p></div>
      <input type="checkbox" className="ou-switch" aria-label={label} checked={!!s?.[k]} disabled={!s} onChange={(e) => setS((x) => (x ? { ...x, [k]: e.target.checked } : x))} />
    </div>
  );
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="op-settings" onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button><button type="submit" className="ou-btn ou-primary" disabled={!s || busy}>{t('save')}</button></>}>
      <div className="op-section">
        <div className="op-form">
          <Field label={t('language')}>
            <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
              <option value="de">Deutsch (Schweiz)</option>
              <option value="en">English (UK)</option>
            </select>
          </Field>
          <Field label={t('theme')}>
            <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
              <option value="system">{t('theme.system')}</option>
              <option value="light">{t('theme.light')}</option>
              <option value="dark">{t('theme.dark')}</option>
            </select>
          </Field>
          <Field label={t('field.pollS')} hint={t('pollHint')}>
            <input className="ou-input" inputMode="numeric" aria-label={t('field.pollS')} value={s?.poll_s ?? ''} disabled={!s} onChange={(e) => setS((x) => (x ? { ...x, poll_s: Number(e.target.value) || 0 } : x))} />
          </Field>
          <Field label={t('field.tempMinutes')} hint={t('tempMinutesHint')}>
            <input className="ou-input" inputMode="numeric" aria-label={t('field.tempMinutes')} value={s?.temp_minutes ?? ''} disabled={!s} onChange={(e) => setS((x) => (x ? { ...x, temp_minutes: Number(e.target.value) || 0 } : x))} />
          </Field>
        </div>
      </div>
      <div className="op-section">
        <h4>{t('costs')}</h4>
        <div className="op-form">
          <Field label={t('currency')} hint={t('currencyHint')}>
            <input className="ou-input" aria-label={t('currency')} list="op-currencies" maxLength={3} value={s?.currency ?? ''} disabled={!s} onChange={(e) => setS((x) => (x ? { ...x, currency: e.target.value.toUpperCase() } : x))} />
            <datalist id="op-currencies">{['CHF', 'EUR', 'USD', 'GBP'].map((c) => <option key={c} value={c} />)}</datalist>
          </Field>
          <Field label={t('field.kwh', { c: s?.currency ?? '' })} hint={t('kwhHint')}>
            <input className="ou-input" inputMode="decimal" aria-label={t('field.kwh', { c: s?.currency ?? '' })} value={kwh} disabled={!s} onChange={(e) => setKwh(e.target.value)} />
          </Field>
        </div>
        <p className="op-side-note">{t('costsHint')}</p>
      </div>
      <div className="op-section">
        <h4>{t('notifications')}</h4>
        {sw('notify_finished', t('notifyFinished'), t('notifyHint'))}
        {sw('notify_failed', t('notifyFailed'), t('notifyHint'))}
        {sw('notify_paused', t('notifyPaused'), t('notifyHint'))}
      </div>
      <div className="op-section">
        <h4>{t('discovery')}</h4>
        {sw('discovery', t('discoveryLabel'), t('discoveryHint'))}
      </div>
      <div className="op-section">
        <h4>{t('supportedApis')}</h4>
        <ul className="op-apis">
          {KINDS.map((k) => <li key={k}><b>{t(`kind.${k}` as Key)}</b> <span>{t(`apiNote.${k}` as Key)}</span></li>)}
          <li><b>{t('kind.bambu')}</b> <span>{t('bambuReason')}</span></li>
        </ul>
      </div>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      {info && (
        <div className="op-section op-datapath">
          <h4>{t('dataFolder')}</h4>
          <p className="ou-mono">{info.db}</p>
          {info.plaintext_credentials && <p className="ou-inline-msg ou-warn">{t('plaintextExists', { p: info.plaintext_path })}</p>}
          <p className="op-side-note">{t('version', { v: info.version })}</p>
        </div>
      )}
    </Modal>
  );
}

export function DiscoverDialog({ t, tErr, onClose, onPick }: { t: Tr; tErr: TErr; onClose: () => void; onPick: (f: Found) => void }) {
  const [list, setList] = useState<Found[] | null>(null);
  const [err, setErr] = useState('');
  const scan = () => { setList(null); setErr(''); api.discover().then(setList, (e) => { setErr(tErr(e)); setList([]); }); };
  useEffect(scan, []);
  return (
    <Modal id="discover" title={t('discover')} onClose={onClose} className="op-wide-dlg"
      footer={<><button type="button" className="ou-btn" onClick={scan} disabled={!list}>{t('scanAgain')}</button><button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button></>}>
      <p className="op-dlg-text">{t('discoverHelp')}</p>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
      {!list ? <div className="ou-empty"><span className="ou-spinner" /><b>{t('scanning')}</b></div> : !list.length && !err ? <p className="op-side-note">{t('nothingFound')}</p> : (
        <table className="ou-table ou-dense">
          <thead><tr><th>{t('col.name')}</th><th>{t('col.api')}</th><th>{t('field.url')}</th><th /></tr></thead>
          <tbody>{list.map((f) => <tr key={f.url}><td>{f.name}</td><td>{t(`kind.${f.kind}` as Key)}</td><td className="ou-mono">{f.url}</td><td>{f.added ? <span className="op-muted">{t('alreadyAdded')}</span> : <button className="ou-btn op-small" onClick={() => onPick(f)}>{t('add')}</button>}</td></tr>)}</tbody>
        </table>
      )}
    </Modal>
  );
}
