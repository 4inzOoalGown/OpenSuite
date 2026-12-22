import { useState, type ReactNode } from 'react';
import { api, type Diagnostic, type VehicleSummary } from './api';
import { Modal } from './components';
import { fmtDate, fmtKm, fmtNum, type Lang } from './format';
import { has, type Key, type Tr } from './i18n';
import { Icon } from './ui';

const unitsOf = (d: Diagnostic) => (Array.isArray(d.body.units) ? d.body.units : []);

export function faultCodes(d: Diagnostic): string[] {
  const all = d.kind === 'obd' ? (d.body.dtcs ?? []).map((x) => x.code) : unitsOf(d).flatMap((u) => u.faults.map((f) => f.code));
  return [...new Set(all)];
}

export function faultCount(d: Diagnostic): number {
  return d.kind === 'bmw' ? unitsOf(d).reduce((n, u) => n + u.faults.length, 0) : faultCodes(d).length;
}

export function resultText(kind: string, n: number, t: Tr, lang: Lang): string {
  if (kind === 'coding') return t('obd.values', { n: fmtNum(n, 0, lang) });
  return n === 0 ? t('obd.clean') : n === 1 ? t('obd.fault1') : t('obd.faults', { n });
}

export function diagText(d: Diagnostic, t: Tr, lang: Lang): string {
  const n = d.kind === 'coding' ? d.body.values ?? 0 : faultCount(d);
  const partly = d.kind === 'bmw' && unitsOf(d).some((u) => u.result !== 'ok');
  return [resultText(d.kind, n, t, lang), d.body.complete === false || partly ? t('obd.part') : null].filter(Boolean).join(', ');
}

export function DiagBadge({ d, t, lang }: { d: Diagnostic; t: Tr; lang: Lang }) {
  const bad = d.kind !== 'coding' && faultCount(d) > 0;
  const partly = diagText(d, t, lang).endsWith(t('obd.part'));
  return <span className={`ou-badge ${bad ? 'ou-error' : d.kind === 'coding' ? '' : partly ? 'ou-warn' : 'ou-ok'}`}>{diagText(d, t, lang)}</span>;
}

const wrap = (s: string) => <span className="og-wrap">{s}</span>;

export function diagRows(d: Diagnostic, t: Tr, lang: Lang): [string, ReactNode][] {
  const state = (s: string) => { const k = `obd.st.${s}`; return has(k) ? t(k) : s; };
  const unit = (u: { addr: string; name: string | null }) => [u.addr, u.name].filter(Boolean).join(' ');
  const rows: [string, ReactNode][] = [
    [t('f.date'), fmtDate(d.date, lang)], [t('obd.col'), <DiagBadge key="b" d={d} t={t} lang={lang} />],
    [t('obd.km'), wrap(t(`obd.km.${d.km_state}` as Key, { km: fmtKm(d.km, lang) }))], [t('insp.vin'), d.vin ? <span className="ou-mono">{d.vin}</span> : t('obd.noVin')],
  ];
  if (d.kind === 'obd') for (const x of d.body.dtcs ?? []) rows.push([x.code, `${state(x.kind)} · ${x.ecu}`]);
  if (d.kind === 'bmw') {
    for (const u of unitsOf(d)) for (const f of u.faults) rows.push([f.code, wrap(`${unit(u)} · ${state(f.state)}`)]);
    const unread = unitsOf(d).filter((u) => u.result !== 'ok').map(unit);
    if (unread.length) rows.push([t('obd.unread'), wrap(unread.join(', '))]);
  }
  if (d.kind === 'coding' && d.body.reading != null) rows.push([t('obd.more'), t('obd.moreCoding', { n: d.body.reading })]);
  return rows;
}

export function AssignDialog({ open, vehicles, t, lang, errText, onAssigned, onNew, onClose }: {
  open: Diagnostic[]; vehicles: VehicleSummary[]; t: Tr; lang: Lang; errText: (e: unknown) => string;
  onAssigned: (name: string) => Promise<Diagnostic[]>; onNew: (d: Diagnostic) => void; onClose: () => void;
}) {
  const [list, setList] = useState(open);
  const [pick, setPick] = useState<Record<number, string>>({});
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const cars = (d: Diagnostic) => vehicles.map((v) => v.vehicle).filter((v) => !v.archived && (!d.vin || !v.vin || v.vin === d.vin));
  const run = async (f: () => Promise<unknown>, name: string) => {
    setBusy(true); setErr(null);
    try {
      await f();
      const rest = await onAssigned(name);
      if (rest.length) setList(rest); else onClose();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="assign" title={t('obd.assignTitle')} onClose={onClose} footer={<button className="ou-btn" onClick={onClose}>{t('close')}</button>}>
      <p className="ou-hint">{t('obd.assignHint')}</p>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      <ul className="og-assign">
        {list.map((d) => (
          <li key={d.id} data-reading={d.id}>
            <div className="og-assign-what">
              <b>{t(`obd.${d.kind}` as Key)} · {fmtDate(d.date, lang)}</b>
              <span>{[d.name, d.vin ?? t('obd.noVin'), d.km != null ? fmtKm(d.km, lang) : null, diagText(d, t, lang)].filter(Boolean).join(' · ')}</span>
            </div>
              <button className="ou-icon-btn" aria-label={t('delete')} title={t('delete')} disabled={busy} onClick={() => void run(() => api.deleteDiagnostic(d.id), '')}><Icon name="trash" /></button>
            <div className="og-assign-do">
              <select className="ou-select" aria-label={t('obd.pick')} value={pick[d.id] ?? ''} disabled={busy} onChange={(e) => setPick((p) => ({ ...p, [d.id]: e.target.value }))}>
                <option value="">{t('obd.pick')}</option>
                {cars(d).map((v) => <option key={v.id} value={v.id}>{v.name}</option>)}
              </select>
              <button className="ou-btn ou-primary" data-act="assign" disabled={busy || !pick[d.id]}
                onClick={() => void run(() => api.assignDiagnostic(d.id, Number(pick[d.id])), cars(d).find((v) => String(v.id) === pick[d.id])?.name ?? '')}>{t('obd.assign')}</button>
              <button className="ou-btn" data-act="assign-new" disabled={busy} onClick={() => onNew(d)}><Icon name="plus" />{t('obd.newCar')}</button>
            </div>
          </li>
        ))}
      </ul>
    </Modal>
  );
}
