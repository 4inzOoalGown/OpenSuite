import { Fragment, type ReactNode } from 'react';
import type { CodingProgress, Fault, FaultScan, FaultUnit } from './api';
import { fmtNumber, fmtTime, type Locale } from './model';
import type { Key, Tr } from './i18n';
import { Icon } from './ui';

type Tk = (k: string, fallback: string) => string;
export interface FaultRow { key: string; unit: FaultUnit; fault: Fault }

const ORDER = ['active', 'pending', 'stored', 'none'];
export function faultRows(scan: FaultScan | null, q: string, name: (u: FaultUnit) => string): FaultRow[] {
  const s = q.trim().toLowerCase();
  return (scan?.units ?? [])
    .flatMap((unit) => unit.faults.map((fault, i) => ({ key: `${unit.addr}-${fault.code}-${i}`, unit, fault })))
    .filter((r) => !s || [r.fault.code, r.unit.addr, r.unit.name ?? '', name(r.unit)].some((x) => x.toLowerCase().includes(s)))
    .sort((a, b) => ORDER.indexOf(a.fault.state) - ORDER.indexOf(b.fault.state));
}

export function FaultsMain({ t, tk, tErr, locale, head, connected, busy, progress, scan, rows, q, sel, setSel, onStart, onStop, onExport, goConnect, onKeyDown }: {
  t: Tr; tk: Tk; tErr: (e: unknown) => string; locale: Locale; head: (title: string, sub: string, tools?: ReactNode) => ReactNode; connected: boolean; busy: boolean;
  progress: CodingProgress | null; scan: FaultScan | null; rows: FaultRow[]; q: string; sel: string | null; setSel: (k: string) => void;
  onStart: () => void; onStop: () => void; onExport: () => void; goConnect: () => void; onKeyDown: (e: React.KeyboardEvent) => void;
}) {
  const run = !!progress?.running && progress.kind === 'faults';
  const err = !run && progress?.kind === 'faults' ? progress.error : null;
  const pct = progress?.total ? Math.min(100, (progress.done / progress.total) * 100) : 0;
  const unread = scan?.units.filter((u) => u.result !== 'ok') ?? [];
  const total = scan?.units.reduce((n, u) => n + u.faults.length, 0) ?? 0;
  return (
    <>
      {head(t('view.faults'), scan ? t('faultsSub', { n: total, u: scan.units.length, d: fmtTime(scan.created, locale, true) }) : t('notRead'))}
      <div className="ob-coding-top">
        <div className="ob-coding-bar">
          {run
            ? <button className="ou-btn" data-testid="faults-stop" onClick={onStop}><Icon name="stop" />{t('codingStop')}</button>
            : connected
              ? <button className="ou-btn ou-primary" data-testid="faults-start" disabled={busy} onClick={onStart}><Icon name="alert" />{t('faultsStart')}</button>
              : <button className="ou-btn ou-primary" onClick={goConnect}>{t('goConnect')}</button>}
          {scan && !run && <button className="ou-btn" onClick={onExport}><Icon name="download" />{t('export')}</button>}
        </div>
        {run && progress ? (
          <div data-testid="faults-progress" role="status">
            <div className="ou-progress"><span style={{ width: `${pct}%` }} /></div>
            <p className="ob-note">{t(progress.phase === 'units' ? 'codingFind' : 'faultsRead', { u: progress.unit ?? '–', n: progress.units, v: fmtNumber(progress.values, locale) })}</p>
          </div>
        ) : <p className="ob-note">{t('faultsHint')}</p>}
        {err && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
        {!run && scan && !scan.complete && <p className="ou-inline-msg ou-warn">{t('faultsPart')}</p>}
        {!run && unread.length > 0 && (
          <p className="ou-inline-msg ou-warn" data-testid="faults-unread">{t('faultsUnread', { l: unread.map((u) => `${u.addr} ${u.name ?? ''}`.trim()).join(', ') })}</p>
        )}
      </div>
      <div className="ou-panel-body ob-tablewrap" tabIndex={0} onKeyDown={onKeyDown} aria-label={t('view.faults')}>
        {!scan ? <div className="ou-empty"><Icon name="alert" /><b>{t('notRead')}</b><span>{t('faultsNoneHint')}</span></div>
          : !rows.length ? <div className="ou-empty"><Icon name="check" /><b>{q ? t('noMatch') : t('faultsClean')}</b></div> : (
            <table className="ou-table" data-testid="faults-table">
              <colgroup><col className="ob-c-code" /><col className="ob-c-state" /><col /><col /></colgroup>
              <thead><tr><th>{t('col.code')}</th><th>{t('codingState')}</th><th>{t('col.ecu')}</th><th>{t('faultsSymptom')}</th></tr></thead>
              <tbody>{rows.map(({ key, unit, fault }) => (
                <tr key={key} data-key={key} aria-selected={key === sel} onClick={() => setSel(key)}>
                  <td className="ou-mono ob-code">{fault.code}</td>
                  <td><span className={`ou-badge ob-f-${fault.state}`}>{t(`fs.${fault.state}` as Key)}</span></td>
                  <td title={unit.name ?? undefined}><b className="ou-mono">{unit.name ?? unit.addr}</b> {tk(`unit.${unit.name}`, '')}</td>
                  <td>{fault.symptom ? t(`fy.${fault.symptom}` as Key) : <span className="ob-na">–</span>}</td>
                </tr>
              ))}</tbody>
            </table>
          )}
      </div>
    </>
  );
}

export function FaultsDetails({ t, tk, scan, row, copy }: { t: Tr; tk: Tk; scan: FaultScan | null; row: FaultRow | null; copy: (s: string) => void }) {
  if (row) {
    const { unit, fault } = row;
    const facts: [string, string][] = [
      [t('col.ecu'), `${unit.name ?? t('codingUnknown')} (${unit.addr})`],
      [t('faultsArea'), tk(`unit.${unit.name}`, '–')],
      [t('faultsSymptom'), fault.symptom ? t(`fy.${fault.symptom}` as Key) : '–'],
      [t('faultsLamp'), t(fault.lamp ? 'faultsYes' : 'faultsNo')],
      [t('faultsTested'), t(fault.tested ? 'faultsYes' : 'faultsNo')],
      [t('rawBytes'), fault.status],
    ];
    return (
      <div className="ob-details-body" data-testid="fault-details">
        <div className="ob-dhead"><b className="ou-mono">{fault.code}</b><span className={`ou-badge ob-f-${fault.state}`}>{t(`fs.${fault.state}` as Key)}</span></div>
        <p className="ob-note">{t(`fh.${fault.state}` as Key)}</p>
        <div className="ou-props ob-props">{facts.map(([k, v]) => <Fragment key={k}><span className="ou-key" title={k}>{k}</span><span className="ou-val">{v}</span></Fragment>)}</div>
        <div className="ob-actions"><button className="ou-btn" onClick={() => copy(`BMW ${unit.name ?? unit.addr} ${fault.code}`)}><Icon name="copy" />{t('copyCode')}</button></div>
        <p className="ob-note">{t('faultsNoText')}</p>
      </div>
    );
  }
  return (
    <div className="ob-details-body" data-testid="fault-units">
      {scan ? scan.units.map((u) => (
        <div key={u.addr} className="ob-funit" data-unit={u.addr}>
          <span><b className="ou-mono">{u.name ?? u.addr}</b> {tk(`unit.${u.name}`, '')}</span>
          <span className={u.result !== 'ok' || u.faults.length ? 'ob-warn' : undefined}>
            {u.result === 'ok' ? t(u.faults.length ? 'faultsN' : 'faultsZero', { n: u.faults.length }) : t(`fr.${u.result}` as Key, { c: u.detail ?? '' })}
          </span>
        </div>
      )) : <p className="ob-note">{t('faultsNoneHint')}</p>}
      <p className="ob-note">{t('faultsNoText')}</p>
    </div>
  );
}
