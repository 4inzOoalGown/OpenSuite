import { useEffect, useState } from 'react';
import { call, isDesktop, type DestStatus, type Destination, type Every, type Profile, type Schedule, type ScheduledRun, type ScheduleRow } from './api';
import { Inspector, type Layout, type Ops } from './App';
import { errText, Row, useUi, type Tr } from './common';
import type { Key } from './i18n';
import { formatBytes, formatTime, MAX_MINUTES, minutesParts, scheduleIssues, scheduleState, type SchedState } from './model';
import { Icon } from './ui';

const EVERY: Every[] = ['hourly', 'daily', 'weekly', 'custom'];
const OUTCOMES = ['completed', 'warnings', 'damaged', 'cancelled', 'no_space', 'failed'];

export function intervalText(t: Tr, every: Every, minutes: number): string {
  if (every !== 'custom') return t(`every.${every}`);
  const { n, unit } = minutesParts(minutes);
  return t('everyCustom', { x: t(`unit.${unit}`, { n }) });
}

export function runOutcome(t: Tr, o: string): string {
  if (OUTCOMES.includes(o)) return t(`outcome.${o}` as Key);
  if (o === 'locked' || o === 'destination_unavailable') return t(`runOutcome.${o}`);
  return o;
}

const verifyText = (t: Tr, x: ScheduleRow) => (x.schedule.verify === 'off' ? t('schedOff') : `${x.schedule.verify === 'sampled' ? t('sampleOf', { n: x.schedule.sample_percent }) : t('verifyMode.full')} · ${intervalText(t, x.schedule.verify_every, x.schedule.verify_minutes)}`);

const tone = (s: SchedState) => (s === 'ok' ? 'ou-ok' : s === 'failed' || s === 'unavailable' ? 'ou-error' : s === 'warnings' || s === 'missed' || s === 'needs_unlock' ? 'ou-warn' : '');
const runTone = (o: string) => (o === 'completed' ? 'ou-ok' : o === 'warnings' || o === 'cancelled' || o === 'locked' ? 'ou-warn' : 'ou-error');

export function StateBadge({ s, title }: { s: SchedState; title?: string }) {
  const { t } = useUi();
  return <span className={`ou-badge ${tone(s)}`} title={title}>{t(`sched.${s}`)}</span>;
}

function IntervalField({ id, label, every, minutes, invalid, onChange }: { id: string; label: string; every: Every; minutes: number; invalid?: string; onChange: (e: Every, m: number) => void }) {
  const { t } = useUi();
  return (
    <div className="ob-field">
      <label className="ou-label" htmlFor={id}>{label}</label>
      <div className="ob-inline">
        <select id={id} className="ou-select" value={every} onChange={(e) => onChange(e.target.value as Every, minutes)}>
          {EVERY.map((x) => <option key={x} value={x}>{t(`every.${x}`)}</option>)}
        </select>
        {every === 'custom' && (
          <label className="ob-keep"><input className="ou-input" type="number" min={1} max={MAX_MINUTES} aria-label={`${label}: ${t('schedMinutes')}`} aria-invalid={!!invalid} value={Number.isFinite(minutes) ? minutes : ''}
            onChange={(e) => onChange(every, e.target.value === '' ? NaN : Number(e.target.value))} /><span>{t('schedMinutes')}</span></label>
        )}
      </div>
      {invalid && <div className="ou-error-text" role="alert">{invalid}</div>}
    </div>
  );
}

export function ScheduleFields({ s, onChange }: { s: Schedule; onChange: (s: Schedule) => void }) {
  const { t } = useUi();
  const issues = scheduleIssues(s);
  const msg = (k: 'minutes' | 'verifyMinutes' | 'sample') => (issues.includes(k) ? t(`issue.${k}`, { max: MAX_MINUTES.toLocaleString('de-CH').replace(/'/g, '’') }) : undefined);
  return (
    <fieldset className="ob-fieldset" aria-label={t('groupSchedule')}>
      <legend className="ob-legend">{t('groupSchedule')}</legend>
      <label className="ou-check"><input type="checkbox" checked={s.enabled} onChange={(e) => onChange({ ...s, enabled: e.target.checked })} />{t('schedEnabled')}</label>
      {s.enabled && (
        <>
          <IntervalField id="pf-every" label={t('schedEvery')} every={s.every} minutes={s.minutes} invalid={msg('minutes')} onChange={(every, minutes) => onChange({ ...s, every, minutes })} />
          <div className="ob-field">
            <label className="ou-check"><input type="checkbox" checked={s.run_missed} onChange={(e) => onChange({ ...s, run_missed: e.target.checked })} />{t('schedMissed')}</label>
            <div className="ob-fieldmsg ob-muted">{t('schedMissedHint')}</div>
          </div>
          <div className="ob-field">
            <label className="ou-label" htmlFor="pf-verify">{t('schedVerify')}</label>
            <select id="pf-verify" className="ou-select" value={s.verify} onChange={(e) => onChange({ ...s, verify: e.target.value as Schedule['verify'] })}>
              {(['off', 'sampled', 'full'] as const).map((x) => <option key={x} value={x}>{t(`verifyMode.${x}`)}</option>)}
            </select>
          </div>
          {s.verify !== 'off' && <IntervalField id="pf-vevery" label={t('schedVerifyEvery')} every={s.verify_every} minutes={s.verify_minutes} invalid={msg('verifyMinutes')} onChange={(verify_every, verify_minutes) => onChange({ ...s, verify_every, verify_minutes })} />}
          {s.verify === 'sampled' && (
            <div className="ob-field">
              <label className="ou-label" htmlFor="pf-sample">{t('schedSample')}</label>
              <input id="pf-sample" className="ou-input ob-short" type="number" min={1} max={100} aria-invalid={!!msg('sample')} value={Number.isFinite(s.sample_percent) ? s.sample_percent : ''}
                onChange={(e) => onChange({ ...s, sample_percent: e.target.value === '' ? NaN : Number(e.target.value) })} />
              {msg('sample') && <div className="ou-error-text" role="alert">{msg('sample')}</div>}
              <div className="ob-fieldmsg ob-muted">{t('schedSampleHint')}</div>
            </div>
          )}
          <div className="ob-field">
            <span className="ou-label">{t('schedNotify')}</span>
            <div className="ob-checks">
              {(['success', 'failure', 'missed'] as const).map((k) => (
                <label key={k} className="ou-check"><input type="checkbox" checked={s.notify[k]} onChange={(e) => onChange({ ...s, notify: { ...s.notify, [k]: e.target.checked } })} />{t(k === 'success' ? 'notifySuccess' : k === 'failure' ? 'notifyFailure' : 'notifyMissed')}</label>
              ))}
            </div>
          </div>
        </>
      )}
      <p className="ob-fieldmsg ob-muted">{t('schedNote')}</p>
    </fieldset>
  );
}

export function DestStatusText({ st }: { st: DestStatus }) {
  const { t, locale } = useUi();
  return st.available
    ? <span className="ob-repo-ok" role="status"><Icon name="check" />{t('destOk')}{st.free !== null ? ` · ${formatBytes(st.free, locale)}` : ''}</span>
    : <span className="ou-error-text" role="alert">{st.message}</span>;
}

export function DestinationFields({ d, repo, onChange }: { d: Destination; repo: string; onChange: (d: Destination) => void }) {
  const { t } = useUi();
  const [st, setSt] = useState<DestStatus | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setSt(null), [repo, d.network]);
  const check = async () => {
    setBusy(true);
    try { setSt(await call<DestStatus>('destination_check', { repo: repo.trim(), destination: d })); } catch (e) { setSt({ available: false, code: 'error', message: errText(e), checked: Date.now(), mount_point: null, fs_type: null, free: null }); } finally { setBusy(false); }
  };
  return (
    <fieldset className="ob-fieldset" aria-label={t('groupDestination')}>
      <legend className="ob-legend">{t('groupDestination')}</legend>
      <div className="ob-field">
        <label className="ou-check"><input type="checkbox" checked={d.network} onChange={(e) => onChange({ ...d, network: e.target.checked })} />{t('destNetwork')}</label>
        {d.network && <div className="ob-fieldmsg ob-muted">{t('destNetworkHint')}</div>}
        {d.network && <div className="ob-fieldmsg ou-mono">{d.mount_point ? t('destRecorded', { p: d.mount_point, fs: d.fs_type ?? '–' }) : t('destNotRecorded')}</div>}
      </div>
      <div className="ob-inline">
        <button type="button" className="ou-btn" disabled={!repo.trim() || busy} onClick={() => void check()}>{busy ? <span className="ou-spinner" /> : <Icon name="check" />}{t('destCheck')}</button>
      </div>
      {st && <div className="ob-fieldmsg"><DestStatusText st={st} /></div>}
    </fieldset>
  );
}

function RunText({ r }: { r: ScheduledRun | null }) {
  const { t, locale } = useUi();
  if (!r) return <>{t('never')}</>;
  return (
    <span className="ob-runtext">
      <span className={`ou-badge ${runTone(r.outcome)}`} title={r.message ?? undefined}>{runOutcome(t, r.outcome)}</span>
      {formatTime(r.at, locale)}{r.reason === 'missed' ? ` · ${t('reason.missed')}` : ''}
    </span>
  );
}

export function ScheduleView({ layout, rows, err, ops, profiles, edit, reload }: {
  layout: Layout; rows: ScheduleRow[] | null; err: string | null; ops: Ops; profiles: Profile[]; edit: (id: string) => void; reload: () => Promise<void>;
}) {
  const { t, locale, toast, fail } = useUi();
  const [sel, setSel] = useState<string | null>(null);
  const [check, setCheck] = useState<{ id: string; st: DestStatus } | null>(null);
  const [busy, setBusy] = useState(false);
  const list = rows ?? [];
  useEffect(() => { if (list.length && (!sel || !list.some((r) => r.id === sel))) setSel(list[0].id); }, [rows, sel]);
  const r = list.find((x) => x.id === sel) ?? null;
  const when = (n: number | null, on: boolean) => (n !== null ? formatTime(n, locale) : on ? t('unavailable') : t('notScheduled'));
  const checkDest = async (x: ScheduleRow) => {
    setBusy(true);
    try { setCheck({ id: x.id, st: await call<DestStatus>('destination_check', { repo: x.repo, destination: x.destination }) }); } catch (e) { fail(e); } finally { setBusy(false); }
  };
  const unlock = async (x: ScheduleRow) => {
    if (await ops.unlockRepo(x.repo)) { toast({ kind: 'ok', title: t('schedUnlocked'), text: x.name }); await reload(); }
  };
  const status = r && check?.id === r.id ? check.st : r?.status ?? null;
  return (
    <>
      <main className="ou-panel ob-main">
        <div className="ob-head">
          <div className="ob-head-text"><b>{t('nav.schedule')}</b><span>{isDesktop() ? t('schedNote') : t('schedBrowserNote')}</span></div>
          <button className="ou-btn" onClick={() => void reload()}><Icon name="refresh" />{t('refresh')}</button>
        </div>
        <div className="ou-panel-body ob-tablewrap">
          {err ? <div className="ou-inline-msg ou-error ob-msg" role="alert"><Icon name="alert" /><span>{err}</span></div>
            : rows === null ? <div className="ou-empty"><span className="ou-spinner" /></div>
              : !list.length ? <div className="ou-empty"><Icon name="play" /><b>{t('profilesEmpty')}</b><span>{t('scheduleEmptyText')}</span></div> : (
                <table className="ou-table ob-table ob-schedule">
                  <colgroup><col className="ob-c-name" /><col className="ob-c-every" /><col className="ob-c-when" /><col className="ob-c-when" /><col className="ob-c-verify" /><col /></colgroup>
                  <thead><tr><th>{t('profile')}</th><th>{t('colSchedule')}</th><th>{t('colNextBackup')}</th><th>{t('colLastRun')}</th><th>{t('colVerify')}</th><th>{t('colState')}</th></tr></thead>
                  <tbody>
                    {list.map((x) => {
                      const s = scheduleState(x);
                      return (
                        <tr key={x.id} data-id={x.id} aria-selected={x.id === sel} onClick={() => setSel(x.id)} onDoubleClick={() => edit(x.id)}>
                          <td>{x.name}</td>
                          <td>{x.schedule.enabled ? intervalText(t, x.schedule.every, x.schedule.minutes) : t('schedOff')}</td>
                          <td>{when(x.next_backup, x.schedule.enabled)}</td>
                          <td title={x.last_backup?.message ?? undefined}>{x.last_backup ? formatTime(x.last_backup.at, locale) : t('never')}</td>
                          <td title={x.next_verify !== null ? `${verifyText(t, x)} · ${t('colNextVerify')}: ${formatTime(x.next_verify, locale)}` : undefined}>{verifyText(t, x)}</td>
                          <td><StateBadge s={s} title={s === 'unavailable' ? x.status?.message : undefined} /></td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              )}
        </div>
      </main>
      <Inspector layout={layout} title={r ? r.name : t('details')}>
        {!r ? <p className="ob-side-note">{t('selectSchedule')}</p> : (
          <div className="ob-insp">
            <div className="ob-formbar">
              <button className="ou-btn" disabled={busy} onClick={() => void checkDest(r)}>{busy ? <span className="ou-spinner" /> : <Icon name="check" />}{t('destCheck')}</button>
              {r.encrypted && !r.unlocked && isDesktop() && <button className="ou-btn ou-primary" onClick={() => void unlock(r)}>{t('schedUnlock')}</button>}
              {profiles.some((p) => p.id === r.id) && <button className="ou-btn" onClick={() => edit(r.id)}><Icon name="pencil" />{t('editProfile')}</button>}
            </div>
            {r.encrypted && !r.unlocked && <div className="ou-inline-msg ou-warn" role="status"><Icon name="alert" /><span>{t('schedUnlockHint')}</span></div>}
            {status && !status.available && <div className="ou-inline-msg ou-error" role="alert"><Icon name="alert" /><span>{status.message}</span></div>}
            <div className="ou-props ob-props">
              <div className="ou-group">{t('groupSchedule')}</div>
              <Row k={t('colState')}><StateBadge s={scheduleState(r)} /></Row>
              <Row k={t('schedEvery')}>{r.schedule.enabled ? intervalText(t, r.schedule.every, r.schedule.minutes) : t('schedOff')}</Row>
              <Row k={t('colNextBackup')}>{when(r.next_backup, r.schedule.enabled)}</Row>
              <Row k={t('colLastRun')}><RunText r={r.last_backup} /></Row>
              {r.last_backup?.message && <Row k={t('colSummary')}>{r.last_backup.message}</Row>}
              <Row k={t('schedMissedShort')}>{r.schedule.run_missed ? t('yes') : t('no')}</Row>
              <Row k={t('lastMissed')}>{r.missed !== null ? formatTime(r.missed, locale) : t('none')}</Row>
              <div className="ou-group">{t('colVerify')}</div>
              <Row k={t('schedVerify')}>{r.schedule.verify === 'sampled' ? t('sampleOf', { n: r.schedule.sample_percent }) : t(`verifyMode.${r.schedule.verify}`)}</Row>
              {r.schedule.verify !== 'off' && <Row k={t('schedVerifyEvery')}>{intervalText(t, r.schedule.verify_every, r.schedule.verify_minutes)}</Row>}
              <Row k={t('colNextVerify')}>{when(r.next_verify, r.schedule.verify !== 'off')}</Row>
              <Row k={t('lastVerifyRun')}><RunText r={r.last_verify} /></Row>
              <div className="ou-group">{t('groupDestination')}</div>
              <Row k={t('repo.path')}><span className="ou-mono">{r.repo || '–'}</span></Row>
              <Row k={t('destShare')}>{r.destination.network ? (r.destination.mount_point ? t('destRecorded', { p: r.destination.mount_point, fs: r.destination.fs_type ?? '–' }) : t('destNotRecorded')) : t('no')}</Row>
              <Row k={t('destCheck')}>{status ? <span>{formatTime(status.checked, locale)} · <DestStatusText st={status} /></span> : t('notChecked')}</Row>
            </div>
          </div>
        )}
      </Inspector>
    </>
  );
}
