import { useEffect, useMemo, useRef, useState } from 'react';
import { call, type Defaults, type Health, type HistoryEntry, type Lock, type Op, type Profile, type RepoInfo, type Report, type SnapshotRow } from './api';
import { Inspector, type Layout, type Ops, type Settings } from './App';
import { Dialog, errText, OutcomeBadge, PathField, ProblemsTable, Row, StatsGrid, statLabel, statValue, useMenu, useUi } from './common';
import type { Key } from './i18n';
import { dedupRatio, defaultDestination, defaultSchedule, formatAgo, formatBytes, formatCount, formatDays, formatDuration, formatTime, healthState, MAX_WARN_DAYS, newestFirst, num, parseRules, predecessor, savableSchedule, scheduleIssues, shortId, stat, validWarnDays, WARN_DAYS } from './model';
import { DestinationFields, intervalText, ScheduleFields } from './schedule';
import { Icon } from './ui';

interface FolderState { msg?: string; err?: string; repo?: boolean; encrypted?: boolean; missing?: boolean }

const blank = (rules: string[]): Profile => ({ id: '', name: '', source: '', repo: '', excludes: rules, keep_last: null, schedule: defaultSchedule(), destination: defaultDestination(), warn_days: WARN_DAYS });
const filled = (p: Profile): Profile => ({
  ...p,
  schedule: { ...defaultSchedule(), ...p.schedule, notify: { ...defaultSchedule().notify, ...p.schedule?.notify } },
  destination: { ...defaultDestination(), ...p.destination },
  warn_days: p.warn_days === undefined ? WARN_DAYS : p.warn_days,
});

function HealthLine({ h, now }: { h: Health; now: number }) {
  const { t, locale } = useUi();
  const s = healthState(h, now);
  const when = (at: number) => ({ a: formatAgo(now - at, locale) ?? t('healthNow'), t: formatTime(at, locale) });
  const v = h.verify;
  const how = v && [v.snapshots !== null ? t('healthSnaps', { n: formatCount(v.snapshots, locale) }) : '', v.scope && (v.outcome === 'completed' || v.outcome === 'warnings') ? t(`scope.${v.scope}`) : ''].filter(Boolean).join(', ');
  return (
    <div className="ob-healthline" data-tone={s.tone}>
      <span className={`ou-dot ou-${s.tone}`} aria-hidden="true" />
      <p>
        <b>{h.name}</b> · {h.backup ? t('healthBackup', when(h.backup.at)) : t('healthNever')}{h.backup?.outcome === 'warnings' && ` – ${t('outcome.warnings')}`}
        {s.old && h.backup && <span className="ob-warn ob-old"> – {t('healthOld', { d: formatDays(h.warn_days!, locale) })}</span>}
        {' · '}{v ? <>{t('healthVerify', when(v.at))} – <span className={v.outcome === 'completed' ? undefined : v.outcome === 'damaged' ? 'ob-bad' : 'ob-warn'}>{t(`outcome.${v.outcome}`)}</span>{how && ` (${how})`}</> : t('healthNoVerify')}
      </p>
    </div>
  );
}

function HealthLines({ health }: { health: Health[] }) {
  const { t } = useUi();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const tick = () => setNow(Date.now());
    tick();
    window.addEventListener('focus', tick);
    return () => window.removeEventListener('focus', tick);
  }, [health]);
  return <section className="ob-health" aria-label={t('healthTitle')}>{health.map((h) => <HealthLine key={h.id} h={h} now={now} />)}</section>;
}

export function ProfilesView({ layout, profiles, cur, setCur, history, defaults, settings, reload, ops, info, health }: {
  layout: Layout; profiles: Profile[]; cur: Profile | null; setCur: (id: string) => void; history: HistoryEntry[]; defaults: Defaults | null; settings: Settings; reload: () => Promise<void>; ops: Ops; info: RepoInfo | null; health: Health[];
}) {
  const { t, locale, toast, fail } = useUi();
  const rules = settings.defaultRules.filter((r) => r.trim()).length ? settings.defaultRules.filter((r) => r.trim()) : defaults?.default_excludes ?? [];
  const [draft, setDraft] = useState<Profile>(() => (cur ? filled(cur) : blank(rules)));
  const [rulesText, setRulesText] = useState((cur ?? blank(rules)).excludes.join('\n'));
  const [src, setSrc] = useState<FolderState>({});
  const [dst, setDst] = useState<FolderState>({});
  const [init, setInit] = useState(false);

  const checkSrc = async (p: string) => {
    if (!p.trim()) { setSrc({}); return; }
    try { await call('check_folder', { path: p.trim(), role: 'source' }); setSrc({}); } catch (e) { setSrc({ err: errText(e) }); }
  };
  const checkDst = async (p: string) => {
    if (!p.trim()) { setDst({}); return; }
    try {
      const c = await call<{ is_repo: boolean; encrypted: boolean; exists: boolean; empty: boolean; free: number | null }>('check_folder', { path: p.trim(), role: 'repo' });
      setDst(c.is_repo ? { repo: true, encrypted: c.encrypted } : { missing: true });
    } catch (e) { setDst({ err: errText(e) }); }
  };
  useEffect(() => {
    const d = cur ? filled(cur) : blank(rules);
    setDraft(d); setRulesText(d.excludes.join('\n'));
    void checkSrc(d.source); void checkDst(d.repo);
  }, [cur?.id]);
  useEffect(() => { if (cur && info) void checkDst(cur.repo); }, [info?.id]);
  useEffect(() => { if (!draft.id && !rulesText.trim() && rules.length) setRulesText(rules.join('\n')); }, [defaults]);

  const save = async () => {
    try {
      const saved = await call<Profile>('profile_save', { profile: { ...draft, source: draft.source.trim(), repo: draft.repo.trim(), excludes: parseRules(rulesText), schedule: savableSchedule(draft.schedule ?? defaultSchedule()) } });
      await reload();
      setCur(saved.id);
      setDraft(filled(saved));
      toast({ kind: 'ok', title: t('profileSaved'), text: saved.name });
    } catch (e) { fail(e); }
  };
  const remove = () => ops.confirm({
    title: t('deleteProfile'), body: t('confirmDeleteProfile', { name: draft.name }), action: t('deleteProfile'), danger: true,
    run: async () => { try { await call('profile_delete', { id: draft.id }); await reload(); toast({ kind: 'ok', title: t('profileDeleted') }); } catch (e) { fail(e); } },
  });
  const sched = draft.schedule ?? defaultSchedule();
  const warn = draft.warn_days === undefined ? WARN_DAYS : draft.warn_days;
  const issues = sched.enabled ? scheduleIssues(sched) : [];
  const lastOf = (p: Profile) => newestFirst(history.filter((h) => h.op === 'backup' && h.profile === p.name && h.snapshot))[0];
  const editing = draft.id ? profiles.find((p) => p.id === draft.id) : null;

  return (
    <>
      <main className="ou-panel ob-main">
        <div className="ob-head">
          <div className="ob-head-text"><b>{t('nav.profiles')}</b></div>
          <button className="ou-btn" onClick={() => { const d = blank(rules); setDraft(d); setRulesText(d.excludes.join('\n')); setSrc({}); setDst({}); }}><Icon name="plus" />{t('newProfile')}</button>
        </div>
        {health.length > 0 && <HealthLines health={health} />}
        <div className="ou-panel-body ob-tablewrap">
          {!profiles.length ? (
            <div className="ou-empty"><Icon name="apps" /><b>{t('profilesEmpty')}</b><span>{t('profilesEmptyText')}</span></div>
          ) : (
            <table className="ou-table ob-table ob-profiles">
              <colgroup><col className="ob-c-name" /><col /><col /><col className="ob-c-num" /><col className="ob-c-every" /><col className="ob-c-time" /></colgroup>
              <thead><tr><th>{t('colName')}</th><th>{t('colSource')}</th><th>{t('colRepository')}</th><th className="ou-num">{t('colRules')}</th><th>{t('colSchedule')}</th><th>{t('colLastBackup')}</th></tr></thead>
              <tbody>
                {profiles.map((p) => {
                  const l = lastOf(p);
                  return (
                    <tr key={p.id} aria-selected={p.id === draft.id} onClick={() => setCur(p.id)}>
                      <td>{p.name}</td><td className="ou-mono" title={p.source}>{p.source}</td><td className="ou-mono" title={p.repo}>{p.repo}</td>
                      <td className="ou-num">{p.excludes.length}</td><td>{p.schedule?.enabled ? intervalText(t, p.schedule.every, p.schedule.minutes) : t('schedOff')}</td><td>{l ? formatTime(l.at, locale) : t('never')}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </main>
      <Inspector layout={layout} title={draft.id ? draft.name || t('profile') : t('newProfile')}>
        <form className="ob-form" onSubmit={(e) => { e.preventDefault(); void save(); }}>
          <div className="ob-field"><label className="ou-label" htmlFor="pf-name">{t('name')}</label><input id="pf-name" className="ou-input" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} /></div>
          <PathField label={t('source')} value={draft.source} placeholder={t('sourcePlaceholder')} invalid={src.err} onChange={(v) => setDraft({ ...draft, source: v })} onCommit={(v) => void checkSrc(v)} />
          <PathField label={t('repository')} value={draft.repo} placeholder={t('repoPlaceholder')} invalid={dst.err} onChange={(v) => setDraft({ ...draft, repo: v })} onCommit={(v) => void checkDst(v)}
            info={dst.repo ? <span className="ob-repo-ok"><Icon name="check" />{`${t('nav.repository')} · ${dst.encrypted ? t('sb.encrypted') : t('sb.plain')}`}</span> : dst.missing ? (
              <span className="ob-repo-missing">{t('repoMissing')} <button type="button" className="ou-btn ob-create" onClick={() => setInit(true)}>{t('repoCreate')}</button></span>
            ) : null} />
          <div className="ob-field">
            <label className="ou-label" htmlFor="pf-rules">{t('excludes')}</label>
            <textarea id="pf-rules" className="ou-textarea ou-mono ob-rules" rows={6} spellCheck={false} value={rulesText} onChange={(e) => setRulesText(e.target.value)} />
            <div className="ob-fieldmsg ob-muted">{t('excludesHint')}</div>
          </div>
          <div className="ob-field">
            <label className="ou-label" htmlFor="pf-keep">{t('keepLast')}</label>
            <input id="pf-keep" className="ou-input ob-short" type="number" min={1} value={draft.keep_last ?? ''} onChange={(e) => setDraft({ ...draft, keep_last: e.target.value ? Math.max(1, Number(e.target.value)) : null })} />
            <div className="ob-fieldmsg ob-muted">{t('keepLastHint')}</div>
          </div>
          <div className="ob-field">
            <label className="ou-check"><input type="checkbox" checked={warn !== null} onChange={(e) => setDraft({ ...draft, warn_days: e.target.checked ? WARN_DAYS : null })} />{t('warnOld')}</label>
            {warn !== null && <label className="ob-keep"><input className="ou-input" type="number" min={1} max={MAX_WARN_DAYS} aria-label={t('warnDays')} aria-invalid={!validWarnDays(warn)} value={Number.isFinite(warn) ? warn : ''} onChange={(e) => setDraft({ ...draft, warn_days: e.target.value === '' ? NaN : Number(e.target.value) })} /><span>{t('warnDays')}</span></label>}
            {!validWarnDays(warn) && <div className="ou-error-text" role="alert">{t('issue.warnDays', { max: formatCount(MAX_WARN_DAYS, locale) })}</div>}
          </div>
          <ScheduleFields s={sched} onChange={(schedule) => setDraft({ ...draft, schedule })} />
          <DestinationFields d={draft.destination ?? defaultDestination()} repo={draft.repo} onChange={(destination) => setDraft({ ...draft, destination })} />
          <div className="ob-formbar">
            <button type="submit" className="ou-btn ou-primary" disabled={issues.length > 0 || !validWarnDays(warn)}><Icon name="check" />{t('save')}</button>
            {editing && <button type="button" className="ou-btn ou-danger" onClick={remove}><Icon name="trash" />{t('deleteProfile')}</button>}
          </div>
        </form>
      </Inspector>
      {init && <InitDialog repo={draft.repo.trim()} onClose={() => setInit(false)} onDone={async (pw) => {
        setInit(false);
        if (pw) ops.remember(draft.repo.trim(), pw);
        await checkDst(draft.repo);
        await ops.refresh();
      }} />}
    </>
  );
}

function InitDialog({ repo, onClose, onDone }: { repo: string; onClose: () => void; onDone: (pw: string | null) => void }) {
  const { t, toast, fail } = useUi();
  const [enc, setEnc] = useState(true);
  const [a, setA] = useState('');
  const [b, setB] = useState('');
  const [busy, setBusy] = useState(false);
  const bad = enc && (!a || a !== b);
  const go = async () => {
    setBusy(true);
    try {
      await call('repo_init', { repo, password: enc ? a : null });
      toast({ kind: 'ok', title: t('repoCreated'), text: repo });
      onDone(enc ? a : null);
    } catch (e) { fail(e); setBusy(false); }
  };
  return (
    <Dialog title={t('repoCreateTitle')} className="ob-init" onClose={onClose} footer={<>
      <button className="ou-btn" onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" disabled={bad || busy} onClick={() => void go()}>{busy ? <span className="ou-spinner" /> : null}{t('create')}</button>
    </>}>
      <p className="ob-dialog-text ou-mono">{repo}</p>
      <label className="ou-check"><input type="checkbox" checked={enc} onChange={(e) => setEnc(e.target.checked)} />{t('encrypt')}</label>
      {enc && (
        <>
          <input className="ou-input" type="password" aria-label={t('password')} placeholder={t('password')} value={a} onChange={(e) => setA(e.target.value)} autoFocus />
          <input className="ou-input" type="password" aria-label={t('passwordRepeat')} placeholder={t('passwordRepeat')} value={b} onChange={(e) => setB(e.target.value)} aria-invalid={!!b && a !== b} />
          {!!b && a !== b && <div className="ou-error-text">{t('passwordsDiffer')}</div>}
          <p className="ob-muted">{t('encryptHint')}</p>
        </>
      )}
    </Dialog>
  );
}

export function RepositoryView({ layout, profile, info, infoErr, snaps, ops, busy, passwords }: {
  layout: Layout; profile: Profile | null; info: RepoInfo | null; infoErr: string | null; snaps: SnapshotRow[] | null; ops: Ops; busy: boolean; passwords: Map<string, string>;
}) {
  const { t, locale, toast, fail } = useUi();
  const [keep, setKeep] = useState<number>(profile?.keep_last ?? 10);
  const [pwd, setPwd] = useState(false);
  const [locks, setLocks] = useState(false);
  useEffect(() => setKeep(profile?.keep_last ?? 10), [profile?.id]);
  if (!profile?.repo || !info) {
    return (
      <>
        <main className="ou-panel ob-main"><div className="ou-empty"><Icon name="box" /><b>{t('nav.repository')}</b><span>{infoErr ?? t('noRepo')}</span></div></main>
        <Inspector layout={layout} title={t('details')}><p className="ob-side-note">{t('noRepo')}</p></Inspector>
      </>
    );
  }
  const dr = snaps ? dedupRatio(snaps, info.pack_bytes) : null;
  const logical = snaps?.reduce((a, s) => a + (s.summary?.bytes ?? 0), 0) ?? 0;
  const lastV = info.verified.length ? [...info.verified].sort((a, b) => b.time - a.time)[0] : null;
  const kib = (n: number) => formatBytes(n, locale);
  return (
    <>
      <main className="ou-panel ob-main">
        <div className="ob-head">
          <div className="ob-head-text"><b>{t('nav.repository')}</b><span className="ou-mono" title={info.path}>{info.path}</span></div>
        </div>
        <div className="ob-actions" role="toolbar" aria-label={t('context')}>
          <button className="ou-btn" disabled={busy} onClick={() => void ops.run('verify', { read_data: true })}><Icon name="shield" />{t('verifyAll')}</button>
          <button className="ou-btn" disabled={busy} onClick={() => void ops.run('verify', { read_data: false })}>{t('verifyMeta')}</button>
          <span className="ou-sep" />
          <label className="ob-keep"><span>{t('keepHowMany')}</span><input className="ou-input" type="number" min={1} aria-label={t('keepHowMany')} value={keep} onChange={(e) => setKeep(Math.max(1, Number(e.target.value) || 1))} /></label>
          <button className="ou-btn" disabled={busy || !info.snapshots} onClick={() => ops.confirm({ title: t('removeOld'), body: t('removeOldConfirm', { n: keep }), action: t('removeOld'), danger: true, run: () => void ops.quick('forget', { keep_last: keep }) })}><Icon name="trash" />{t('removeOld')}</button>
          <button className="ou-btn" disabled={busy} onClick={() => ops.confirm({ title: t('prune'), body: t('pruneConfirm'), action: t('prune'), danger: true, run: () => void ops.run('prune', {}) })}>{t('prune')}</button>
          <span className="ou-sep" />
          <button className="ou-btn" disabled={busy || !info.locks.length} onClick={() => setLocks(true)}>{t('removeLocks')}</button>
          {info.encrypted && <button className="ou-btn" disabled={busy} onClick={() => setPwd(true)}>{t('changePassword')}</button>}
        </div>
        <div className="ou-panel-body">
          <div className="ou-props ob-props ob-repo">
            <div className="ou-group">{t('groupGeneral')}</div>
            <Row k={t('repo.path')}><span className="ou-mono">{info.path}</span></Row>
            <Row k={t('repo.id')}><span className="ou-mono">{info.id}</span></Row>
            <Row k={t('repo.format')}>{`${info.format} v${info.version}`}</Row>
            <Row k={t('repo.created')}>{formatTime(info.created, locale)}</Row>
            <Row k={t('repo.encryption')}>{info.encryption ? info.encryption.cipher.toUpperCase().replace('XCHACHA20POLY1305', 'XChaCha20-Poly1305') : t('notEncrypted')}</Row>
            {info.encryption && <Row k={t('repo.kdf')}>{`Argon2id · ${kib(info.encryption.m_cost * 1024)} · t=${info.encryption.t_cost} · p=${info.encryption.p_cost}`}</Row>}
            <Row k={t('repo.chunker')}>{`FastCDC 2020 · ${kib(info.chunker.min)} / ${kib(info.chunker.avg)} / ${kib(info.chunker.max)}${info.chunker.seeded ? ` · ${t('seeded')}` : ''}`}</Row>
            <Row k={t('repo.hash')}>{info.hash === 'blake3-keyed' ? 'BLAKE3 (keyed)' : 'BLAKE3'}</Row>
            <div className="ou-group">{t('groupStorage')}</div>
            <Row k={t('repo.packs')}>{`${formatCount(info.packs, locale)} · ${kib(info.pack_bytes)}`}</Row>
            <Row k={t('repo.index')}>{`${formatCount(info.index_files, locale)} · ${kib(info.index_bytes)}`}</Row>
            <Row k={t('repo.snapshots')}>{`${formatCount(info.snapshots, locale)} · ${kib(info.snapshot_bytes)}`}</Row>
            <Row k={t('repo.logical')}>{snaps ? kib(logical) : t('unavailable')}</Row>
            <Row k={t('repo.dedup')}>{dr ? t('dedupValue', { r: num(dr, locale, 0, 2), a: kib(logical), b: kib(info.pack_bytes) }) : snaps ? t('unavailable') : t('dedupUnavailable')}</Row>
            <Row k={t('repo.free')}>{info.free === null ? t('unavailable') : kib(info.free)}</Row>
            <div className="ou-group">{t('groupState')}</div>
            <Row k={t('repo.lastVerified')}>{lastV ? `${shortId(lastV.snapshot)} · ${formatTime(lastV.time, locale)}` : t('never')}</Row>
            <Row k={t('repo.locks')}>{info.locks.length ? info.locks.map((l) => (
              <span key={l.file} className={`ou-badge ${l.stale ? 'ou-warn' : 'ou-info'}`} title={t('lockText', { kind: t(l.exclusive ? 'lock.exclusive' : 'lock.shared'), pid: l.pid, host: l.host, time: formatTime(l.time, locale) })}>{l.stale ? t('staleLock') : t('activeLock')} · {l.pid}</span>
            )) : t('none')}</Row>
            <Row k={t('repo.tmp')}>{formatCount(info.tmp_files, locale)}</Row>
          </div>
        </div>
      </main>
      <Inspector layout={layout} title={t('snapVerified')}>
        {!info.verified.length ? <p className="ob-side-note">{t('notVerified')}</p> : (
          <table className="ou-table ou-dense ob-table">
            <thead><tr><th>{t('colId')}</th><th>{t('colTime')}</th></tr></thead>
            <tbody>{[...info.verified].sort((a, b) => b.time - a.time).map((v) => <tr key={v.snapshot}><td className="ou-mono">{shortId(v.snapshot)}</td><td>{formatTime(v.time, locale)}</td></tr>)}</tbody>
          </table>
        )}
      </Inspector>
      {locks && <LocksDialog locks={info.locks} onClose={() => setLocks(false)} run={async (all) => {
        try {
          const r = await ops.repoCall<{ removed: number }>('unlock', { confirm: true, all });
          toast({ kind: 'ok', title: t('locksRemoved', { n: r.removed }) });
          setLocks(false);
          await ops.refresh();
        } catch (e) { fail(e); }
      }} />}
      {pwd && <PasswordChange onClose={() => setPwd(false)} run={async (oldPw, newPw) => {
        await ops.repoCall('change_password', { password: oldPw, new_password: newPw });
        passwords.set(profile.repo, newPw);
        toast({ kind: 'ok', title: t('passwordChanged') });
      }} />}
    </>
  );
}

function LocksDialog({ locks, onClose, run }: { locks: Lock[]; onClose: () => void; run: (all: boolean) => Promise<void> }) {
  const { t, locale } = useUi();
  const [all, setAll] = useState(false);
  const [busy, setBusy] = useState(false);
  const stale = locks.filter((l) => l.stale).length;
  return (
    <Dialog title={t('locksTitle')} className="ob-locks" onClose={onClose} footer={<>
      <button className="ou-btn" autoFocus onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-danger" disabled={busy || (!stale && !all)} onClick={async () => { setBusy(true); await run(all); setBusy(false); }}>{t('removeLocksAction')}</button>
    </>}>
      <p className="ob-dialog-text">{t('locksText')}</p>
      <table className="ou-table ou-dense ob-table">
        <thead><tr><th>{t('colState')}</th><th>{t('colKind')}</th><th className="ou-num">{t('colProcess')}</th><th>{t('colHost')}</th><th>{t('colSince')}</th><th>{t('colHeartbeat')}</th></tr></thead>
        <tbody>{locks.map((l) => (
          <tr key={l.file}>
            <td><span className={`ou-badge ${l.stale ? 'ou-warn' : 'ou-info'}`}>{l.stale ? t('staleLock') : t('activeLock')}</span></td>
            <td>{t(l.exclusive ? 'lock.exclusive' : 'lock.shared')}</td><td className="ou-num">{l.pid}</td><td>{l.host}</td>
            <td>{formatTime(l.time, locale)}</td><td>{formatTime(l.heartbeat, locale)}</td>
          </tr>
        ))}</tbody>
      </table>
      {!stale && <p className="ob-muted">{t('locksNone')}</p>}
      <label className="ou-check"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} />{t('locksAll')}</label>
    </Dialog>
  );
}

function PasswordChange({ onClose, run }: { onClose: () => void; run: (o: string, n: string) => Promise<void> }) {
  const { t, fail } = useUi();
  const [o, setO] = useState('');
  const [a, setA] = useState('');
  const [b, setB] = useState('');
  return (
    <Dialog title={t('changePassword')} onClose={onClose} footer={<>
      <button className="ou-btn" onClick={onClose}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" disabled={!o || !a || a !== b} onClick={async () => { try { await run(o, a); onClose(); } catch (e) { fail(e); } }}>{t('save')}</button>
    </>}>
      <input className="ou-input" type="password" aria-label={t('currentPassword')} placeholder={t('currentPassword')} value={o} onChange={(e) => setO(e.target.value)} autoFocus />
      <input className="ou-input" type="password" aria-label={t('newPassword')} placeholder={t('newPassword')} value={a} onChange={(e) => setA(e.target.value)} />
      <input className="ou-input" type="password" aria-label={t('passwordRepeat')} placeholder={t('passwordRepeat')} value={b} onChange={(e) => setB(e.target.value)} aria-invalid={!!b && a !== b} />
    </Dialog>
  );
}

export function SnapshotsView({ layout, info, infoErr, snaps, snapsErr, ops, busy }: {
  layout: Layout; info: RepoInfo | null; infoErr: string | null; snaps: SnapshotRow[] | null; snapsErr: string | null; ops: Ops; busy: boolean;
}) {
  const { t, locale } = useUi();
  const [sel, setSel] = useState<string | null>(null);
  const [openMenu, menuNode] = useMenu();
  const rows = useMemo(() => newestFirst(snaps ?? []), [snaps]);
  const s = rows.find((r) => r.id === sel) ?? null;
  const wrap = useRef<HTMLDivElement>(null);
  useEffect(() => { if (!sel && rows.length) setSel(rows[0].id); }, [rows, sel]);
  const actions = (r: SnapshotRow) => [
    { label: t('browseRestore'), run: () => ops.openRestore(r.id), disabled: !!r.error },
    { label: t('comparePrevious'), run: () => ops.openCompare(r.id), disabled: busy || !!r.error || !predecessor(rows, r.id) },
    { label: t('verifySnapshot'), run: () => void ops.run('verify', { snapshots: [r.id], read_data: true }), disabled: busy },
    { label: t('removeSnapshot'), disabled: busy || r.protected, title: r.protected ? t('keptTitle') : undefined, run: () => ops.confirm({ title: t('removeSnapshot'), body: t('removeSnapshotConfirm', { id: shortId(r.id), time: r.time ? formatTime(r.time, locale) : '' }), action: t('removeSnapshot'), danger: true, run: () => void ops.quick('forget', { snapshots: [r.id] }) }) },
  ];
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Enter') return;
    e.preventDefault();
    const i = rows.findIndex((r) => r.id === sel);
    if (e.key === 'Enter' && s) { ops.openRestore(s.id); return; }
    const n = rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (n) { setSel(n.id); wrap.current?.querySelector(`tr[data-id="${n.id}"]`)?.scrollIntoView({ block: 'nearest' }); }
  };
  return (
    <>
      <main className="ou-panel ob-main">
        <div className="ob-head">
          <div className="ob-head-text"><b>{t('nav.snapshots')}</b>{info && <span className="ou-mono">{info.path}</span>}</div>
        </div>
        <div className="ou-panel-body ob-tablewrap" ref={wrap} tabIndex={0} onKeyDown={onKey} aria-label={t('nav.snapshots')}>
          {!info ? <div className="ou-empty"><Icon name="clock" /><b>{t('nav.snapshots')}</b><span>{infoErr ?? t('noRepo')}</span></div>
            : snapsErr ? <div className="ou-inline-msg ou-error ob-msg" role="alert"><Icon name="alert" /><span>{snapsErr}</span></div>
              : snaps === null ? <div className="ou-empty"><span className="ou-spinner" /></div>
                : !rows.length ? <div className="ou-empty"><Icon name="clock" /><b>{t('snapshotsEmpty')}</b><span>{t('snapshotsEmptyText')}</span></div> : (
                  <table className="ou-table ob-table ob-snaps">
                    <colgroup><col className="ob-c-time" /><col className="ob-c-id" /><col className="ob-c-mode" /><col className="ob-c-num" /><col className="ob-c-size" /><col className="ob-c-size" /><col className="ob-c-dur" /><col /></colgroup>
                    <thead><tr><th>{t('colTime')}</th><th>{t('colId')}</th><th>{t('colMode')}</th><th className="ou-num">{t('colFiles')}</th><th className="ou-num">{t('colSize')}</th><th className="ou-num">{t('colNew')}</th><th className="ou-num">{t('colDuration')}</th><th>{t('colState')}</th></tr></thead>
                    <tbody>
                      {rows.map((r) => (
                        <tr key={r.id} data-id={r.id} aria-selected={r.id === sel} onClick={() => setSel(r.id)} onDoubleClick={() => !r.error && ops.openRestore(r.id)} onContextMenu={(e) => { setSel(r.id); openMenu(e, actions(r)); }}>
                          <td>{r.time ? formatTime(r.time, locale) : '–'}</td>
                          <td className="ou-mono">{shortId(r.id)}</td>
                          <td>{r.mode ? t(`mode.${r.mode}`) : '–'}</td>
                          <td className="ou-num">{r.summary ? formatCount(r.summary.files, locale) : '–'}</td>
                          <td className="ou-num">{r.summary ? formatBytes(r.summary.bytes, locale) : '–'}</td>
                          <td className="ou-num">{r.summary ? formatBytes(r.summary.new_bytes, locale) : '–'}</td>
                          <td className="ou-num">{r.summary ? formatDuration(r.summary.duration_ms, locale) : '–'}</td>
                          <td className="ob-badges">
                            {r.error ? <span className="ou-badge ou-error" title={r.error}>{t('damagedBadge')}</span> : r.verified ? <span className="ou-badge ou-ok">{t('verifiedBadge')}</span> : <span className="ou-badge">{t('notVerified')}</span>}
                            {r.protected && <span className="ou-badge ou-info" title={t('keptTitle')}>{t('keptBadge')}</span>}
                            {!!r.summary?.changed_during_backup && <span className="ou-badge ou-warn">{t('changedBadge', { n: r.summary.changed_during_backup })}</span>}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
        </div>
      </main>
      <Inspector layout={layout} title={s ? `${t('snapshot')} ${shortId(s.id)}` : t('details')}>
        {!s ? <p className="ob-side-note">{t('selectSnapshot')}</p> : (
          <div className="ob-insp">
            <div className="ob-formbar">
              {actions(s).map((a) => <button key={a.label} className={`ou-btn ${a.label === t('removeSnapshot') ? 'ou-danger' : ''}`} disabled={a.disabled} title={a.title} onClick={a.run}>{a.label}</button>)}
            </div>
            {s.error ? <div className="ou-inline-msg ou-error" role="alert"><Icon name="alert" /><span>{s.error}</span></div> : (
              <div className="ou-props ob-props">
                <Row k={t('colId')}><span className="ou-mono">{s.id}</span></Row>
                <Row k={t('colTime')}>{formatTime(s.time ?? 0, locale)}</Row>
                <Row k={t('snapFinished')}>{formatTime(s.finished ?? 0, locale)}</Row>
                <Row k={t('colMode')}>{s.mode ? t(`mode.${s.mode}`) : ''}</Row>
                <Row k={t('snapSource')}><span className="ou-mono">{s.source}</span></Row>
                <Row k={t('snapHost')}>{s.host}</Row>
                <Row k={t('profile')}>{s.profile ?? '–'}</Row>
                <Row k={t('snapParent')}><span className="ou-mono">{s.parent ? shortId(s.parent) : '–'}</span></Row>
                <Row k={t('snapVerified')}>{s.verified ? formatTime(s.verified, locale) : t('notVerified')}</Row>
                {s.summary && (['files', 'dirs', 'symlinks', 'bytes', 'files_read', 'files_unchanged', 'new_chunks', 'new_bytes', 'stored_bytes_added', 'changed_during_backup', 'warnings'] as const).map((k) => (
                  <Row key={k} k={t(`sum.${k}` as Key)}><span className="ob-num">{k.includes('bytes') ? formatBytes(s.summary![k], locale) : formatCount(s.summary![k], locale)}</span></Row>
                ))}
                <Row k={t('snapExcludes')}><span className="ou-mono">{s.excludes?.length ? s.excludes.join('  ') : '–'}</span></Row>
              </div>
            )}
          </div>
        )}
      </Inspector>
      {menuNode}
    </>
  );
}

function summary(h: HistoryEntry, t: ReturnType<typeof useUi>['t'], locale: string): string {
  const keys: Record<Op, string[]> = { init: [], backup: ['files', 'new_bytes'], restore: ['files_restored', 'bytes_restored'], verify: ['chunks_checked', 'chunks_damaged'], forget: ['snapshots_removed'], prune: ['bytes_freed', 'packs_deleted'] };
  return keys[h.op].map((k) => { const s = h.stats.find((x) => x.key === k); return s ? `${statLabel(t, k)}: ${statValue(s, locale)}` : ''; }).filter(Boolean).join(' · ');
}

export function HistoryView({ layout, history, mode, info, ops, busy, last }: {
  layout: Layout; history: HistoryEntry[]; mode: 'history' | 'verify'; info: RepoInfo | null; ops: Ops; busy: boolean; last: Report | null;
}) {
  const { t, locale, toast, fail } = useUi();
  const [op, setOp] = useState<Op | 'all'>(mode === 'verify' ? 'verify' : 'all');
  const [q, setQ] = useState('');
  const [sel, setSel] = useState<string | null>(null);
  const [rep, setRep] = useState<{ id: string; report: Report; text: string } | null>(null);
  const [tab, setTab] = useState<'summary' | 'text' | 'json'>('summary');
  const [readData, setReadData] = useState(true);
  const rows = useMemo(() => newestFirst(history).filter((h) => (op === 'all' || h.op === op) && (!q || `${h.repo} ${h.profile ?? ''} ${h.snapshot ?? ''} ${h.id}`.toLowerCase().includes(q.toLowerCase()))), [history, op, q]);
  useEffect(() => { if (rows.length && (!sel || !rows.some((r) => r.id === sel))) setSel(rows[0].id); }, [rows, sel]);
  useEffect(() => { if (last && (mode === 'history' || last.op === 'verify')) setSel(last.id); }, [last, mode]);
  useEffect(() => {
    let live = true;
    if (!sel) { setRep(null); return; }
    call<{ report: Report; text: string }>('report', { id: sel }).then((r) => live && setRep({ id: sel, ...r }), (e) => live && fail(e));
    return () => { live = false; };
  }, [sel, fail]);
  const r = rep?.id === sel ? rep : null;
  return (
    <>
      <main className="ou-panel ob-main">
        <div className="ob-head">
          <div className="ob-head-text"><b>{mode === 'verify' ? t('nav.verify') : t('nav.history')}</b></div>
          {mode === 'verify' ? (
            <>
              <label className="ou-check"><input type="checkbox" checked={readData} onChange={(e) => setReadData(e.target.checked)} />{t('readData')}</label>
              <button className="ou-btn ou-primary" disabled={busy || !info} onClick={() => void ops.run('verify', { read_data: readData })}><Icon name="shield" />{t('verifyNow')}</button>
            </>
          ) : (
            <>
              <input className="ou-input ob-filter" aria-label={t('filterText')} placeholder={t('filterText')} value={q} onChange={(e) => setQ(e.target.value)} />
              <select className="ou-select ob-opfilter" aria-label={t('filterOp')} value={op} onChange={(e) => setOp(e.target.value as Op | 'all')}>
                <option value="all">{t('allOps')}</option>
                {(['backup', 'restore', 'verify', 'forget', 'prune', 'init'] as const).map((o) => <option key={o} value={o}>{t(`op.${o}`)}</option>)}
              </select>
            </>
          )}
        </div>
        <div className="ou-panel-body ob-tablewrap">
          {!rows.length ? <div className="ou-empty"><Icon name={mode === 'verify' ? 'shield' : 'file'} /><b>{mode === 'verify' ? t('verifyEmpty') : t('historyEmpty')}</b>{mode === 'verify' && <span>{t('verifyEmptyText')}</span>}</div> : (
            <table className="ou-table ob-table ob-history">
              <colgroup><col className="ob-c-time" />{mode !== 'verify' && <col className="ob-c-op" />}<col className="ob-c-name" /><col className="ob-c-outcome" /><col className="ob-c-dur" /><col /><col className="ob-c-prob" /></colgroup>
              <thead><tr><th>{t('colTime')}</th>{mode !== 'verify' && <th>{t('colOp')}</th>}<th>{t('profile')}</th><th>{t('colOutcome')}</th><th className="ou-num ob-dur">{t('colDuration')}</th><th>{t('colSummary')}</th><th className="ou-num">{t('colProblems')}</th></tr></thead>
              <tbody>
                {rows.map((h) => (
                  <tr key={h.id} aria-selected={h.id === sel} onClick={() => setSel(h.id)} title={h.repo}>
                    <td>{formatTime(h.at, locale)}</td>{mode !== 'verify' && <td>{t(`op.${h.op}`)}</td>}<td>{h.profile ?? '–'}</td><td><OutcomeBadge o={h.outcome} /></td>
                    <td className="ou-num ob-dur">{formatDuration(h.duration_ms, locale)}</td><td title={summary(h, t, locale)}>{summary(h, t, locale)}</td><td className="ou-num">{formatCount(h.problems, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </main>
      <Inspector layout={layout} title={r ? `${t(`op.${r.report.op}`)} · ${formatTime(r.report.started, locale)}` : t('details')}>
        {!r ? <p className="ob-side-note">{t('selectReport')}</p> : (
          <div className="ob-insp ob-report">
            <div className="ou-tabs" role="tablist">
              {(['summary', 'text', 'json'] as const).map((x) => <button key={x} role="tab" aria-selected={tab === x} onClick={() => setTab(x)}>{x === 'summary' ? t('reportStats') : x === 'text' ? t('reportText') : t('reportJson')}</button>)}
              <span className="ou-grow" />
              {tab !== 'summary' && <button className="ou-btn ob-copy" onClick={() => { void navigator.clipboard?.writeText(tab === 'text' ? r.text : JSON.stringify(r.report, null, 2)).then(() => toast({ kind: 'ok', title: t('copied') }), () => {}); }}><Icon name="copy" />{t('copy')}</button>}
            </div>
            {tab === 'summary' && (
              <>
                <div className="ob-outcome"><OutcomeBadge o={r.report.outcome} />{r.report.error && <span className="ob-err">{r.report.error}</span>}</div>
                <div className="ou-props ob-props">
                  <Row k={t('colOp')}>{t(`op.${r.report.op}`)}</Row>
                  <Row k={t('repo.path')}><span className="ou-mono">{r.report.repo}</span></Row>
                  {r.report.snapshot && <Row k={t('snapshot')}><span className="ou-mono">{r.report.snapshot}</span></Row>}
                  {r.report.source && <Row k={t('snapSource')}><span className="ou-mono">{r.report.source}</span></Row>}
                  {r.report.target && <Row k={t('target')}><span className="ou-mono">{r.report.target}</span></Row>}
                  <Row k={t('colDuration')}>{formatDuration(r.report.duration_ms, locale)}</Row>
                </div>
                <StatsGrid stats={r.report.stats} />
                <h4 className="ob-h4">{t('reportProblems', { n: r.report.problems_total })}</h4>
                <ProblemsTable problems={r.report.problems} total={r.report.problems_total} />
              </>
            )}
            {tab === 'text' && <pre className="ob-pre ou-mono">{r.text}</pre>}
            {tab === 'json' && <pre className="ob-pre ou-mono">{JSON.stringify(r.report, null, 2)}</pre>}
          </div>
        )}
      </Inspector>
    </>
  );
}

export const _stat = stat;
