import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { call, cancel as cancelOp, isDesktop, setLanguage, watchProgress, watchSchedule, type Conflict, type Defaults, type Found, type Health, type HistoryEntry, type Profile, type Progress, type RepoInfo, type Report, type ScheduleEvent, type ScheduleRow, type SnapshotRow } from './api';
import { CompareView, SearchView, type SearchState } from './browse';
import { Dialog, errText, UiCtx, useMenu, useUi, type Tr, type Ui } from './common';
import { initialLang, translate, type Key, type Lang } from './i18n';
import { formatBytes, formatCount, formatTime, latestByOp, localeOf, newestFirst, nextScheduled, percent, speed } from './model';
import { RestoreView } from './restore';
import { ScheduleView } from './schedule';
import { Icon, Toasts, useSplitter, type Toast } from './ui';
import { HistoryView, ProfilesView, RepositoryView, SnapshotsView } from './views';

export type View = 'profiles' | 'repository' | 'snapshots' | 'restore' | 'history' | 'verify' | 'schedule' | 'search' | 'compare';
const VIEWS: { id: View; icon: string }[] = [
  { id: 'profiles', icon: 'apps' }, { id: 'repository', icon: 'box' }, { id: 'snapshots', icon: 'clock' },
  { id: 'restore', icon: 'undo' }, { id: 'history', icon: 'file' }, { id: 'verify', icon: 'shield' }, { id: 'schedule', icon: 'play' },
  { id: 'search', icon: 'search' }, { id: 'compare', icon: 'copy' },
];

export interface Settings { conflict: Conflict; verifyAfter: boolean; defaultRules: string[] }

function load<T>(key: string, fallback: T): T {
  try { const v = localStorage.getItem(key); return v ? (JSON.parse(v) as T) : fallback; } catch { return fallback; }
}

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

export interface Layout { detW: number; detHandle: ReturnType<typeof useSplitter>[1] }

export function Inspector({ layout, title, children }: { layout: Layout; title: string; children: ReactNode }) {
  const { t } = useUi();
  return (
    <>
      <div {...layout.detHandle} aria-label={t('resizeDetails')} />
      <aside className="ou-panel ob-details" style={{ flex: `0 0 ${layout.detW}px` }} aria-label={t('details')}>
        <div className="ou-panel-head">{title}</div>
        <div className="ou-panel-body">{children}</div>
      </aside>
    </>
  );
}

function Brand() {
  return (
    <div className="ob-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><rect x="4" y="10.5" width="10" height="3.6" rx=".8" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" /><path d="M9 3.6v5M7 6.8l2 2 2-2" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" /></svg>
      OpenBackup
    </div>
  );
}

export interface Ops {
  repoCall: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  run: (cmd: 'backup' | 'restore' | 'verify' | 'prune', args: Record<string, unknown>) => Promise<Report | null>;
  quick: (cmd: string, args: Record<string, unknown>) => Promise<Report | null>;
  refresh: () => Promise<void>;
  loadSnaps: () => Promise<void>;
  backup: (full: boolean) => Promise<void>;
  scan: <T>(op: 'search' | 'compare', cmd: string, args: Record<string, unknown>) => Promise<T | null>;
  openRestore: (snapshot: string, file?: Found) => void;
  openCompare: (snapshot: string) => void;
  confirm: (spec: { title: string; body: string; action: string; danger?: boolean; run: () => void }) => void;
  remember: (repo: string, password: string) => void;
  unlockRepo: (repo: string) => Promise<boolean>;
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openbackup.theme') ?? 'system');
  const [settings, setSettings] = useState<Settings>(() => load('openbackup.settings', { conflict: 'skip', verifyAfter: false, defaultRules: [] }));
  const [view, setView] = useState<View>(() => load<View>('openbackup.view', 'profiles'));
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [curId, setCurId] = useState<string>(() => localStorage.getItem('openbackup.profile') ?? '');
  const [info, setInfo] = useState<RepoInfo | null>(null);
  const [infoErr, setInfoErr] = useState<string | null>(null);
  const [snaps, setSnaps] = useState<SnapshotRow[] | null>(null);
  const [snapsErr, setSnapsErr] = useState<string | null>(null);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [running, setRunning] = useState<string | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [last, setLast] = useState<Report | null>(null);
  const [restoreSnap, setRestoreSnap] = useState<string | null>(null);
  const [restoreFile, setRestoreFile] = useState<Found | null>(null);
  const [compareSnap, setCompareSnap] = useState<string | null>(null);
  const [search, setSearch] = useState<SearchState>({ repo: '', q: '', r: null });
  const [health, setHealth] = useState<Health[]>([]);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [defaults, setDefaults] = useState<Defaults | null>(null);
  const [sched, setSched] = useState<ScheduleRow[] | null>(null);
  const [schedErr, setSchedErr] = useState<string | null>(null);
  const schedJob = useRef(false);
  const [showSettings, setShowSettings] = useState(false);
  const [confirmSpec, setConfirmSpec] = useState<Parameters<Ops['confirm']>[0] | null>(null);
  const [pwAsk, setPwAsk] = useState<{ repo: string; error?: string; resolve: (p: string | null) => void } | null>(null);
  const passwords = useRef(new Map<string, string>());
  const [navW, navHandle] = useSplitter(200, 160, 360, 'before', 'openbackup.navWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(620, Math.max(340, window.innerWidth * 0.27))), 300, 900, 'after', 'openbackup.detailsWidth');
  const [openMenu, menuNode] = useMenu();
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale = localeOf(lang);
  const cur = profiles.find((p) => p.id === curId) ?? null;

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed'), text: errText(e) }), [t, toast]);
  const ui = useMemo<Ui>(() => ({ t, locale, toast, fail }), [t, locale, toast, fail]);

  useEffect(() => { applyTheme(theme); localStorage.setItem('openbackup.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openbackup.lang', lang); void setLanguage(lang).catch(() => {}); }, [lang]);
  useEffect(() => { localStorage.setItem('openbackup.settings', JSON.stringify(settings)); }, [settings]);
  useEffect(() => { localStorage.setItem('openbackup.view', JSON.stringify(view)); }, [view]);
  useEffect(() => { localStorage.setItem('openbackup.profile', curId); }, [curId]);

  const asking = useRef(new Map<string, Promise<string | null>>());
  const askPassword = useCallback((repo: string, error?: string) => {
    const open = asking.current.get(repo);
    if (open) return open;
    const p = new Promise<string | null>((resolve) => setPwAsk({ repo, error, resolve })).finally(() => { if (asking.current.get(repo) === p) asking.current.delete(repo); });
    asking.current.set(repo, p);
    return p;
  }, []);

  const repoCall = useCallback(async <T,>(cmd: string, args: Record<string, unknown> = {}): Promise<T> => {
    if (!cur?.repo) throw new Error(t('noRepo'));
    const repo = cur.repo;
    let enc = info?.path && info.encrypted;
    if (info === null) enc = (await call<{ encrypted: boolean }>('check_folder', { path: repo, role: 'repo' }).catch(() => ({ encrypted: false }))).encrypted;
    let pw = passwords.current.get(repo);
    for (let attempt = 0; attempt < 4; attempt++) {
      if (enc && !pw) {
        const p = await askPassword(repo, attempt > 0 ? t('wrongPassword') : undefined);
        if (p === null) throw new Error(t('cancelled'));
        pw = p;
      }
      try {
        const r = await call<T>(cmd, { repo, password: pw ?? null, ...args });
        if (pw) passwords.current.set(repo, pw);
        return r;
      } catch (e) {
        const m = errText(e);
        if (m.includes('wrong password') || m.includes('enter its password')) { passwords.current.delete(repo); pw = undefined; enc = true; continue; }
        throw e;
      }
    }
    throw new Error(t('wrongPassword'));
  }, [cur, info, askPassword, t]);

  const refreshHistory = useCallback(async () => { try { setHistory(await call<HistoryEntry[]>('history')); } catch (e) { fail(e); } }, [fail]);
  const refreshProfiles = useCallback(async () => {
    try {
      const ps = await call<Profile[]>('profiles');
      setProfiles(ps);
      setCurId((c) => (ps.some((p) => p.id === c) ? c : ps[0]?.id ?? ''));
      setHealth(await call<Health[]>('profile_health'));
    } catch (e) { fail(e); }
  }, [fail]);
  const refreshSchedule = useCallback(async () => {
    try { setSched(await call<ScheduleRow[]>('schedule_status')); setSchedErr(null); } catch (e) { setSchedErr(errText(e)); }
  }, []);
  const refreshInfo = useCallback(async () => {
    if (!cur?.repo) { setInfo(null); setInfoErr(null); return; }
    try { setInfo(await call<RepoInfo>('repo_info', { repo: cur.repo })); setInfoErr(null); } catch (e) { setInfo(null); setInfoErr(errText(e)); }
  }, [cur]);
  const loadSnaps = useCallback(async () => {
    if (!cur?.repo || !info) { setSnaps(null); return; }
    try { setSnaps(await repoCall<SnapshotRow[]>('snapshots')); setSnapsErr(null); } catch (e) { setSnaps(null); setSnapsErr(errText(e)); }
  }, [cur, info, repoCall]);

  useEffect(() => {
    call<Defaults>('defaults').then(setDefaults).catch(fail);
    void refreshProfiles();
    void refreshHistory();
    void refreshSchedule();
  }, []);
  useEffect(() => { setSnaps(null); setSnapsErr(null); setSearch({ repo: '', q: '', r: null }); void refreshInfo(); }, [cur?.repo]);
  useEffect(() => { if (view !== 'restore') setRestoreFile(null); if (view !== 'compare') setCompareSnap(null); }, [view]);
  useEffect(() => { if (info && (view === 'snapshots' || view === 'restore' || view === 'repository' || view === 'compare') && snaps === null && !snapsErr) void loadSnaps(); }, [info, view, snaps, snapsErr, loadSnaps]);

  const refresh = useCallback(async () => { await Promise.all([refreshInfo(), refreshHistory(), refreshProfiles(), refreshSchedule()]); setSnaps(null); setSnapsErr(null); }, [refreshInfo, refreshHistory, refreshProfiles, refreshSchedule]);
  useEffect(() => { if (view === 'schedule') void refreshSchedule(); }, [view, profiles, refreshSchedule]);

  const refreshRef = useRef(refresh);
  refreshRef.current = refresh;
  const tRef = useRef(t);
  tRef.current = t;
  useEffect(() => {
    if (!isDesktop()) return;
    const stops: (() => void)[] = [];
    let live = true;
    const notice = (e: ScheduleEvent) => {
      const kind = e.kind === 'success' ? 'ok' : e.kind === 'failure' || e.kind === 'unavailable' ? 'error' : 'warn';
      toast({ kind, title: tRef.current(`event.${e.kind}`), text: `${e.name} · ${tRef.current(`op.${e.job}`)}: ${e.message}` });
    };
    void watchSchedule((m) => {
      if (m.phase === 'start') { schedJob.current = true; setProgress(null); setRunning(m.job); toast({ kind: 'info', title: tRef.current('schedStarted'), text: `${m.name} · ${tRef.current(`op.${m.job}`)}` }); }
      else if (m.phase === 'end') { schedJob.current = false; setRunning(null); void refreshRef.current(); }
      else if (m.phase === 'events') { m.events.forEach(notice); void refreshRef.current(); }
      else toast({ kind: 'error', title: tRef.current('schedulerError'), text: m.message });
    }).then((s) => (live ? stops.push(s) : s()));
    void watchProgress((p) => { if (schedJob.current) setProgress(p); }).then((s) => (live ? stops.push(s) : s()));
    return () => { live = false; stops.forEach((s) => s()); };
  }, [toast]);

  const unlockRepo = useCallback(async (repo: string) => {
    let pw = passwords.current.get(repo);
    for (let attempt = 0; attempt < 4; attempt++) {
      if (!pw) {
        const p = await askPassword(repo, attempt > 0 ? t('wrongPassword') : undefined);
        if (p === null) return false;
        pw = p;
      }
      try {
        await call('session_unlock', { repo, password: pw });
        passwords.current.set(repo, pw);
        return true;
      } catch (e) {
        if (errText(e).includes('wrong password')) { passwords.current.delete(repo); pw = undefined; continue; }
        fail(e);
        return false;
      }
    }
    return false;
  }, [askPassword, t, fail]);

  const finished = useCallback((r: Report) => {
    setLast(r);
    const title = r.op === 'backup' ? t('backupDone') : r.op === 'verify' ? t('verifyDone') : r.op === 'restore' ? t('restoreDone') : t(`op.${r.op}` as Key);
    const kind = r.outcome === 'completed' ? 'ok' : r.outcome === 'warnings' || r.outcome === 'cancelled' ? 'warn' : 'error';
    toast({ kind, title: r.outcome === 'cancelled' ? t('cancelled') : title, text: r.error ?? t(`outcome.${r.outcome}` as Key) });
    if (r.history_error) toast({ kind: 'warn', title: t('historyFailed'), text: r.history_error });
  }, [t, toast]);

  const run = useCallback<Ops['run']>(async (cmd, args) => {
    if (running) return null;
    setRunning(cmd);
    setProgress(null);
    setLast(null);
    const stop = await watchProgress((p) => { if (p.op === cmd) setProgress(p); });
    try {
      const r = await repoCall<Report>(cmd, { ...args, profile: cur?.name ?? null });
      finished(r);
      return r;
    } catch (e) { fail(e); return null; } finally {
      stop();
      setRunning(null);
      await refresh();
    }
  }, [running, repoCall, cur, finished, fail, refresh]);

  const quick = useCallback<Ops['quick']>(async (cmd, args) => {
    try { const r = await repoCall<Report>(cmd, args); finished(r); return r; } catch (e) { fail(e); return null; } finally { await refresh(); }
  }, [repoCall, finished, fail, refresh]);

  const scan = useCallback<Ops['scan']>(async (op, cmd, args) => {
    if (running) return null;
    setRunning(op);
    setProgress(null);
    const stop = await watchProgress((p) => { if (p.op === op) setProgress(p); });
    try { return await repoCall(cmd, args); } catch (e) {
      if (errText(e) === 'cancelled') toast({ kind: 'warn', title: t('cancelled') }); else fail(e);
      return null;
    } finally { stop(); setRunning(null); }
  }, [running, repoCall, toast, t, fail]);

  const backup = useCallback(async (full: boolean) => {
    if (!cur) { setView('profiles'); return; }
    const r = await run('backup', { source: cur.source, excludes: cur.excludes, mode: full ? 'full' : 'incremental' });
    if (r?.snapshot && settings.verifyAfter) await run('verify', { snapshots: [r.snapshot], read_data: true });
  }, [cur, run, settings.verifyAfter]);

  const ops: Ops = {
    repoCall, run, quick, scan, refresh, loadSnaps, backup,
    openRestore: (s, f) => { setRestoreSnap(s); setRestoreFile(f ?? null); setView('restore'); },
    openCompare: (s) => { setCompareSnap(s); setView('compare'); },
    confirm: setConfirmSpec,
    remember: (repo, pw) => { passwords.current.set(repo, pw); },
    unlockRepo,
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === 'b') { e.preventDefault(); if (!running) void backup(false); }
      else if (mod && e.key >= '1' && e.key <= '9') { e.preventDefault(); setView(VIEWS[Number(e.key) - 1].id); }
      else if (mod && e.key === ',') { e.preventDefault(); setShowSettings(true); }
      else if (e.key === 'F5') { e.preventDefault(); void refresh(); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [backup, running, refresh]);

  const layout: Layout = { detW, detHandle };
  const lastBackup = latestByOp(history, 'backup', info?.id);
  const lastVerifiedTime = info?.verified.length ? Math.max(...info.verified.map((v) => v.time)) : null;
  const p = running ? progress : null;
  const nextRun = sched ? nextScheduled(sched) : null;
  const ptext = p && (p.op === 'search' || p.op === 'compare') ? t('progressSnapshots', { f: formatCount(p.files_done, locale), ft: formatCount(p.files_total, locale), b: formatBytes(p.bytes_done, locale), bt: formatBytes(p.bytes_total, locale) }) : p ? t('progressText', { f: formatCount(p.files_done, locale), ft: formatCount(p.files_total, locale), b: formatBytes(p.bytes_done, locale), bt: formatBytes(p.bytes_total, locale), s: formatBytes(speed(p), locale) }) + (p.op === 'backup' ? ` · ${t('progressNew', { n: formatBytes(p.new_bytes, locale) })}` : '') : '';

  return (
    <UiCtx.Provider value={ui}>
      <div className="ou-app ob-app">
        <div className="ou-toolbar ob-toolbar" role="toolbar" aria-label="OpenBackup">
          <Brand />
          <span className="ou-sep" />
          <label className="ob-profile">
            <span>{t('profile')}</span>
            <select className="ou-select" aria-label={t('profile')} value={curId} disabled={!!running} onChange={(e) => setCurId(e.target.value)}>
              {!profiles.length && <option value="">{t('noProfile')}</option>}
              {profiles.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
            </select>
          </label>
          <div className="ob-split">
            <button className="ou-btn ou-primary ob-backup" disabled={!!running || !cur || !info} title={`${t('backupIncremental')} (Ctrl+B)`} onClick={() => void backup(false)}><Icon name="download" />{t('backup')}</button>
            <button className="ou-btn ou-primary ob-more" disabled={!!running || !cur || !info} aria-label={t('backupMenu')} aria-haspopup="menu" title={t('backupMenu')}
              onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu({ clientX: r.left, clientY: r.bottom + 2, preventDefault: () => {} }, [
                { label: t('backupIncremental'), kbd: 'Ctrl+B', run: () => void backup(false) },
                { label: t('backupFull'), run: () => void backup(true) },
              ]); }}><Icon name="chev" className="ou-icon ob-chev" /></button>
          </div>
          <button className="ou-btn" disabled={!!running || !info} onClick={() => void run('verify', { read_data: true })}><Icon name="shield" />{t('verify')}</button>
          <button className="ou-btn" disabled={!info} onClick={() => setView('restore')}><Icon name="undo" />{t('restore')}</button>
          <span className="ou-grow" />
          {running && (
            <div className="ob-progress" aria-live="polite">
              <span className="ob-pop">{t(`op.${running}` as Key)}{p ? ` · ${t(`phase.${p.phase}` as Key)}` : ''}</span>
              <div className={`ou-progress ob-bar ${p && p.bytes_total ? '' : 'ou-indeterminate'}`} role="progressbar" aria-label={t('running', { op: t(`op.${running}` as Key) })} aria-valuemin={0} aria-valuemax={100} aria-valuenow={p ? Math.round(percent(p.bytes_done, p.bytes_total)) : 0}>
                <span style={p && p.bytes_total ? { width: `${percent(p.bytes_done, p.bytes_total)}%` } : undefined} />
              </div>
              <span className="ob-ptext" title={p?.current}>{ptext}</span>
              <button className="ou-btn ob-cancel" onClick={() => void cancelOp()}><Icon name="stop" />{t('cancel')}</button>
            </div>
          )}
          <button className="ou-icon-btn" aria-label={t('refresh')} title={`${t('refresh')} (F5)`} onClick={() => void refresh()}><Icon name="refresh" /></button>
          <button className="ou-icon-btn" aria-label={t('settings')} title={`${t('settings')} (Ctrl+,)`} onClick={() => setShowSettings(true)}><Icon name="gear" /></button>
        </div>
        <div className="ou-workspace">
          <aside className="ou-panel ou-side" style={{ flex: `0 0 ${navW}px` }}>
            <div className="ou-panel-body">
              <nav className="ou-nav ob-nav" aria-label={t('navTitle')}>
                {VIEWS.map((v, i) => (
                  <button key={v.id} aria-current={view === v.id ? 'page' : undefined} title={`Ctrl+${i + 1}`} onClick={() => setView(v.id)}>
                    <Icon name={v.icon} />{t(`nav.${v.id}` as Key)}
                    {v.id === 'snapshots' && info && <span className="ou-count">{formatCount(info.snapshots, locale)}</span>}
                    {v.id === 'profiles' && <span className="ou-count">{profiles.length}</span>}
                  </button>
                ))}
              </nav>
            </div>
          </aside>
          <div {...navHandle} aria-label={t('resizeNav')} />
          {view === 'profiles' && <ProfilesView layout={layout} profiles={profiles} cur={cur} setCur={setCurId} history={history} defaults={defaults} settings={settings} reload={refreshProfiles} ops={ops} info={info} health={health} />}
          {view === 'repository' && <RepositoryView layout={layout} profile={cur} info={info} infoErr={infoErr} snaps={snaps} ops={ops} busy={!!running} passwords={passwords.current} />}
          {view === 'snapshots' && <SnapshotsView layout={layout} info={info} infoErr={infoErr} snaps={snaps} snapsErr={snapsErr} ops={ops} busy={!!running} />}
          {view === 'restore' && <RestoreView layout={layout} info={info} snaps={snaps} snapsErr={snapsErr} initial={restoreSnap} file={restoreFile} ops={ops} busy={!!running} settings={settings} />}
          {view === 'schedule' && <ScheduleView layout={layout} rows={sched} err={schedErr} ops={ops} profiles={profiles} edit={(id) => { setCurId(id); setView('profiles'); }} reload={refreshSchedule} />}
          {view === 'search' && <SearchView key={cur?.repo} layout={layout} info={info} state={cur && search.repo === cur.repo ? search : { repo: '', q: '', r: null }} setState={(q, r) => setSearch({ repo: cur!.repo, q, r })} ops={ops} busy={!!running} />}
          {view === 'compare' && <CompareView key={curId} layout={layout} info={info} profile={cur} snaps={snaps} snapsErr={snapsErr} initial={compareSnap} ops={ops} busy={!!running} />}
          {(view === 'history' || view === 'verify') && <HistoryView key={view} layout={layout} history={history} mode={view} info={info} ops={ops} busy={!!running} last={last} />}
        </div>
        <footer className="ou-statusbar">
          <span className="ob-sb-path" title={info?.path ?? cur?.repo}>{cur?.repo ? t('sb.repo', { p: info?.path ?? cur.repo }) : t('sb.noRepo')}</span>
          {info && <span>{info.encrypted ? t('sb.encrypted') : t('sb.plain')}</span>}
          {info && <span>{t('sb.snapshots', { n: formatCount(info.snapshots, locale) })}</span>}
          <span className="ou-grow" />
          {nextRun && <span className="ob-sb-next" title={nextRun.row.repo}>{t('sb.nextRun', { t: `${formatTime(nextRun.at, locale)} · ${nextRun.row.name}` })}</span>}
          {info && <span>{t('sb.lastBackup', { t: lastBackup ? formatTime(lastBackup.at, locale) : t('never') })}</span>}
          {info && <span>{t('sb.lastVerified', { t: lastVerifiedTime ? formatTime(lastVerifiedTime, locale) : t('never') })}</span>}
          <span className="ob-sb-state">{running ? t('running', { op: t(`op.${running}` as Key) }) : t('idle')}</span>
        </footer>
        <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        {menuNode}
        {pwAsk && <PasswordDialog repo={pwAsk.repo} error={pwAsk.error} done={(p) => { pwAsk.resolve(p); setPwAsk(null); }} />}
        {confirmSpec && (
          <Dialog title={confirmSpec.title} onClose={() => setConfirmSpec(null)} footer={<>
            <button className="ou-btn" autoFocus onClick={() => setConfirmSpec(null)}>{t('cancel')}</button>
            <button className={`ou-btn ${confirmSpec.danger ? 'ou-danger' : 'ou-primary'}`} onClick={() => { const s = confirmSpec; setConfirmSpec(null); s.run(); }}>{confirmSpec.action}</button>
          </>}><p className="ob-dialog-text">{confirmSpec.body}</p></Dialog>
        )}
        {showSettings && (
          <Dialog title={t('settings')} className="ob-settings" onClose={() => setShowSettings(false)} footer={<button className="ou-btn ou-primary" autoFocus onClick={() => setShowSettings(false)}>{t('ok')}</button>}>
            <div className="ou-settings">
              <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></div>
              <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
              <div className="ou-setting"><div>{t('defaultConflict')}</div><select className="ou-select" aria-label={t('defaultConflict')} value={settings.conflict} onChange={(e) => setSettings({ ...settings, conflict: e.target.value as Conflict })}>{(['skip', 'rename', 'ask'] as const).map((c) => <option key={c} value={c}>{t(`conflict.${c}`)}</option>)}</select></div>
              <div className="ou-setting"><div>{t('verifyAfter')}</div><input type="checkbox" className="ou-switch" aria-label={t('verifyAfter')} checked={settings.verifyAfter} onChange={(e) => setSettings({ ...settings, verifyAfter: e.target.checked })} /></div>
              <div className="ob-field"><label className="ou-label" htmlFor="set-rules">{t('defaultRules')}</label>
                <textarea id="set-rules" className="ou-textarea ou-mono ob-rules" rows={4} value={(settings.defaultRules.length ? settings.defaultRules : defaults?.default_excludes ?? []).join('\n')}
                  onChange={(e) => setSettings({ ...settings, defaultRules: e.target.value.split('\n') })} /></div>
              <div className="ob-field"><span className="ou-label">{t('shortcuts')}</span>
                <div className="ou-props ob-props ob-keys">
                  {([['Ctrl+B', 'key.backup'], ['Ctrl+1 … Ctrl+9', 'key.views'], ['F5', 'key.refresh'], ['Ctrl+,', 'key.settings']] as const).map(([k, l]) => <span key={k} className="ob-keyrow"><kbd className="ou-kbd">{k}</kbd>{t(l)}</span>)}
                </div>
              </div>
              <p className="ob-muted">{t('settingsHint')}</p>
            </div>
          </Dialog>
        )}
      </div>
    </UiCtx.Provider>
  );
}

function PasswordDialog({ repo, error, done }: { repo: string; error?: string; done: (p: string | null) => void }) {
  const { t } = useUi();
  const [pw, setPw] = useState('');
  return (
    <Dialog title={t('passwordTitle')} className="ob-pw" onClose={() => done(null)} footer={<>
      <button className="ou-btn" onClick={() => done(null)}>{t('cancel')}</button>
      <button className="ou-btn ou-primary" disabled={!pw} onClick={() => done(pw)}>{t('unlock')}</button>
    </>}>
      <p className="ob-dialog-text">{t('passwordText', { path: repo })}</p>
      <input className="ou-input" type="password" autoFocus aria-label={t('password')} value={pw} aria-invalid={!!error} onChange={(e) => setPw(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && pw) done(pw); }} />
      {error && <div className="ou-error-text" role="alert">{error}</div>}
    </Dialog>
  );
}

export const sortedHistory = (h: HistoryEntry[]) => newestFirst(h);
