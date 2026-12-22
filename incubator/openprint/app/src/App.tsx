import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  api, parseError, type Detail, type Estimate, type Event, type History, type Info, type Job, type Printer, type Profile, type Prompt,
  type RemoteFile, type Settings, type Snapshot, type Spool, type Stats, type TaskView,
} from './api';
import { CostList, costText, EstimateBox, FilePreview, layerText } from './costs';
import {
  AddJobDialog, DiscoverDialog, PrinterDialog, ProfileDialog, SettingsDialog, SpoolDialog, StartDialog, TaskDialog, TaskDoneDialog,
  type StartSpec,
} from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import {
  active, chartSeries, checkTarget, clampTarget, fmtBytes, fmtCount, fmtDate, fmtDay, fmtDuration, fmtGrams, fmtHours, fmtMetres, fmtNumber,
  fmtPercent, fmtTemp, fmtTime, heater, parseNumber, startable, stateTone, type Locale, type View,
} from './model';
import { ExportDialog, printerOptions, StatsView, type StatsQuery } from './stats';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Dlg =
  | { k: 'printer'; p: Printer | null; prefill?: { kind: Printer['kind']; url: string; name: string } }
  | { k: 'job'; printer: number | null }
  | { k: 'start'; spec: StartSpec }
  | { k: 'spool'; s: Spool | null }
  | { k: 'profile'; p: Profile | null }
  | { k: 'task'; task: TaskView | null; printer: number | null }
  | { k: 'done'; task: TaskView }
  | { k: 'settings' } | { k: 'discover' } | { k: 'export' }
  | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="op-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M4.5 5h9M9 5v4.2" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinecap="round" /><path d="M7.4 9.2h3.2L9 11.2z" fill="var(--ou-accent-text)" /><path d="M4.5 13.2h9" stroke="var(--ou-accent-text)" strokeWidth="1.3" strokeLinecap="round" /></svg>
      OpenPrint
    </div>
  );
}

function StateBadge({ p, t }: { p: Printer; t: Tr }) {
  return <span className={`ou-badge ${stateTone(p.phase) ? `ou-${stateTone(p.phase)}` : ''} op-state`} data-state={p.phase}>{t(`state.${p.phase}` as Key)}</span>;
}

function Swatch({ c }: { c: string }) {
  return <span className="op-swatch" style={{ background: c }} />;
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openprint.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);

  const [info, setInfo] = useState<Info | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [printers, setPrinters] = useState<Printer[] | null>(null);
  const [queue, setQueue] = useState<Job[]>([]);
  const [spools, setSpools] = useState<Spool[]>([]);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [history, setHistory] = useState<History[]>([]);
  const [estimates, setEstimates] = useState<Estimate[]>([]);
  const [stats, setStats] = useState<Stats | null>(null);
  const [statsQuery, setStatsQuery] = useState<StatsQuery>({ period: '30d', printer: null });
  const [statsTable, setStatsTable] = useState(false);
  const [tasks, setTasks] = useState<TaskView[]>([]);
  const [events, setEvents] = useState<Event[]>([]);
  const [lastPoll, setLastPoll] = useState<number | null>(null);
  const [view, setView] = useState<View>('printers');
  const [sel, setSel] = useState<number | null>(null);
  const [selJob, setSelJob] = useState<number | null>(null);
  const [selRow, setSelRow] = useState<number | null>(null);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [snap, setSnap] = useState<{ id: number; s: Snapshot | null; err: string | null } | null>(null);
  const [filesFor, setFilesFor] = useState<number | null>(null);
  const [files, setFiles] = useState<{ id: number; list: RemoteFile[] | null; err: string | null } | null>(null);
  const [q, setQ] = useState('');
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [targets, setTargets] = useState<Record<string, string>>({});
  const [histFilter, setHistFilter] = useState<string>('');
  const promptsShown = useRef(new Set<string>());
  const searchRef = useRef<HTMLInputElement>(null);
  const [sideW, sideHandle] = useSplitter(220, 170, 360, 'before', 'openprint.side');
  const [detW, detHandle] = useSplitter(370, 300, 720, 'after', 'openprint.detail');

  useEffect(() => { applyTheme(theme); localStorage.setItem('openprint.theme', theme); }, [theme]);
  useEffect(() => { localStorage.setItem('openprint.lang', lang); document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en-GB'; }, [lang]);

  const toast = useCallback((kind: Toast['kind'], title: string, text?: string) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-3), { id, kind, title, text }]);
    if (kind !== 'error') setTimeout(() => setToasts((l) => l.filter((x) => x.id !== id)), 6000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const loadLists = useCallback(async () => {
    const [qq, sp, pr, hi, ta, ev, es] = await Promise.all([api.queue(), api.spools(), api.profiles(), api.history(), api.maintenance(), api.events(), api.queueEstimates()]);
    setQueue(qq); setSpools(sp); setProfiles(pr); setHistory(hi); setTasks(ta); setEvents(ev); setEstimates(es);
  }, []);

  const loadAll = useCallback(async () => {
    try {
      const i = await api.info();
      setInfo(i); setSettings(i.settings);
      setPrinters(await api.printers());
      await loadLists();
    } catch (e) { fail(e); }
  }, [fail, loadLists]);

  useEffect(() => { void loadAll(); }, [loadAll]);

  const dlgRef = useRef(dlg);
  dlgRef.current = dlg;
  const confirmRef = useRef(confirm);
  confirmRef.current = confirm;
  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const tRef = useRef(t);
  tRef.current = t;

  const handleEvents = useCallback((evs: Event[]) => {
    const s = settingsRef.current;
    for (const e of evs) {
      if (e.kind === 'started') continue;
      const title = tRef.current(`event.${e.kind}` as Key, { p: e.printer_name });
      const body = e.file ?? '';
      toast(e.kind === 'finished' ? 'ok' : e.kind === 'paused' || e.kind === 'cancelled' ? 'warn' : 'error', title, body);
      const want = e.kind === 'finished' ? s?.notify_finished : e.kind === 'paused' ? s?.notify_paused : s?.notify_failed;
      if (want) void api.notify(`OpenPrint: ${title}`, body);
    }
  }, [toast]);

  const editSeq = useRef(0);
  const pollNow = useCallback(async () => {
    try {
      const seq = editSeq.current;
      const r = await api.poll();
      if (seq === editSeq.current) setPrinters(r.printers);
      setLastPoll(r.at);
      if (r.events.length) { handleEvents(r.events); await loadLists(); }
      const pr = r.prompts.find((p) => !promptsShown.current.has(`${p.printer_id}:${p.job_id}`));
      if (pr && !dlgRef.current && !confirmRef.current) {
        promptsShown.current.add(`${pr.printer_id}:${pr.job_id}`);
        await openPrompt(pr, r.printers);
      }
    } catch (e) { fail(e); }
  }, [fail, handleEvents, loadLists]);

  const pollRef = useRef(pollNow);
  pollRef.current = pollNow;
  const pollS = settings?.poll_s ?? 3;
  useEffect(() => {
    if (!info) return;
    let stop = false;
    let timer: ReturnType<typeof setTimeout>;
    const tick = async () => { await pollRef.current(); if (!stop) timer = setTimeout(tick, pollS * 1000); };
    void tick();
    return () => { stop = true; clearTimeout(timer); };
  }, [info, pollS]);

  const printer = useMemo(() => printers?.find((p) => p.id === sel) ?? null, [printers, sel]);
  useEffect(() => { if (printers?.length && (sel == null || !printers.some((p) => p.id === sel))) setSel(printers[0].id); }, [printers, sel]);

  const loadDetail = useCallback(async (id: number) => {
    try { setDetail(await api.detail(id)); } catch (e) { setDetail(null); fail(e); }
  }, [fail]);
  useEffect(() => { if (sel != null) void loadDetail(sel); else setDetail(null); }, [sel, loadDetail]);
  useEffect(() => {
    if (sel == null || !lastPoll) return;
    void api.detail(sel).then(setDetail).catch(() => undefined);
  }, [lastPoll, sel]);

  const loadSnap = useCallback(async (id: number) => {
    try { const s = await api.snapshot(id); setSnap({ id, s, err: null }); } catch (e) { setSnap({ id, s: null, err: tErr(e) }); }
  }, [tErr]);
  useEffect(() => {
    if (sel == null || view !== 'printers') return;
    setSnap(null);
    void loadSnap(sel);
    const h = setInterval(() => void loadSnap(sel), 10_000);
    return () => clearInterval(h);
  }, [sel, view, loadSnap]);

  const loadFiles = useCallback(async (id: number) => {
    setFiles({ id, list: null, err: null });
    try { setFiles({ id, list: await api.files(id), err: null }); } catch (e) { setFiles({ id, list: [], err: tErr(e) }); }
  }, [tErr]);
  useEffect(() => {
    if (view !== 'files') return;
    const id = filesFor ?? printers?.[0]?.id ?? null;
    if (id != null && files?.id !== id) void loadFiles(id);
    if (filesFor == null && id != null) setFilesFor(id);
  }, [view, filesFor, printers, files, loadFiles]);

  useEffect(() => {
    if (view !== 'stats') return;
    let live = true;
    api.stats(statsQuery.period, statsQuery.printer).then((x) => { if (live) setStats(x); }, (e) => { if (live) fail(e); });
    return () => { live = false; };
  }, [view, statsQuery, history, fail]);

  async function openPrompt(pr: Prompt, list: Printer[]) {
    const fresh = await api.queue();
    setQueue(fresh);
    const job = fresh.find((j) => j.id === pr.job_id);
    setDlg({ k: 'start', spec: { kind: 'job', jobId: pr.job_id, jobName: pr.job_name, sha256: job?.sha256, meta: job?.meta ?? null, printerId: pr.printer_id, prompt: true, printers: list } });
  }

  const run = async (label: string, f: () => Promise<unknown>, ok?: string) => {
    setBusy(label);
    try { await f(); if (ok) toast('ok', ok); await pollNow(); await loadLists(); } catch (e) { fail(e); } finally { setBusy(null); }
  };

  const setTemp = async (p: Printer, d: Detail, id: string) => {
    const lim = id === 'bed' ? d.limits.bed : d.limits.nozzle;
    const raw = targets[`${p.id}:${id}`] ?? '';
    const v = parseNumber(raw);
    const c = checkTarget(v, lim);
    if (!c.ok) {
      toast('error', t('failed'), c.reason === 'above' ? t('tempAbove', { v: fmtTemp(v, locale), l: fmtTemp(lim.max, locale) }) : t('tempInvalid'));
      if (c.reason === 'above' && v != null) setTargets((x) => ({ ...x, [`${p.id}:${id}`]: String(clampTarget(v, lim)) }));
      return;
    }
    const send = (confirmed: boolean) => run('temp', () => api.setTemperature(p.id, id, v!, confirmed), t('tempSet', { h: t(`heater.${id}` as Key), v: fmtTemp(v, locale) }));
    if (c.confirm) {
      setConfirm({ title: t('tempConfirmTitle', { v: fmtTemp(v, locale) }), body: t('tempConfirmBody', { h: t(`heater.${id}` as Key), v: fmtTemp(v, locale), c: fmtTemp(lim.confirm_above, locale), l: fmtTemp(lim.max, locale) }), action: t('setTemp'), danger: true, run: () => void send(true) });
    } else void send(false);
  };

  const estop = (p: Printer) => setConfirm({
    title: t('estopTitle', { n: p.name }), body: t(p.kind === 'moonraker' ? 'estopBodyMoonraker' : 'estopBodyOcto'), action: t('estop'), danger: true,
    run: () => void run('estop', () => api.emergencyStop(p.id), t('estopSent', { n: p.name })),
  });
  const cancelPrint = (p: Printer) => setConfirm({
    title: t('cancelTitle', { n: p.name }), body: t('cancelBody'), action: t('cancelPrint'), danger: true,
    run: () => void run('cancel', () => api.cancel(p.id), t('cancelSent')),
  });

  const removePrinter = (p: Printer) => setConfirm({
    title: t('removePrinterTitle', { n: p.name }), body: t('removePrinterBody'), action: t('remove'), danger: true,
    run: () => void run('remove', async () => { await api.deletePrinter(p.id); setSel(null); setPrinters(await api.printers()); }, t('removed', { n: p.name })),
  });

  const lower = q.trim().toLowerCase();
  const match = (...s: (string | null | undefined)[]) => !lower || s.some((x) => x?.toLowerCase().includes(lower));
  const shownPrinters = (printers ?? []).filter((p) => match(p.name, p.host, p.status?.file, p.kind));
  const waiting = queue.filter((j) => j.state === 'queued');
  const unread = events.filter((e) => !e.read).length;
  const due = tasks.filter((x) => x.status === 'due').length;
  const printing = (printers ?? []).filter(active).length;
  const offline = (printers ?? []).filter((p) => p.phase === 'offline' || p.phase === 'error').length;

  const onKey = useCallback((e: KeyboardEvent) => {
    if (dlgRef.current || confirmRef.current || document.querySelector('dialog[open]')) return;
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === 'f') { e.preventDefault(); searchRef.current?.focus(); }
    else if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); setDlg({ k: 'printer', p: null }); }
    else if (mod && e.key.toLowerCase() === 'o') { e.preventDefault(); setDlg({ k: 'job', printer: null }); }
    else if (e.key === 'F5') { e.preventDefault(); void pollNow(); }
    else if (mod && /^[1-9]$/.test(e.key)) {
      e.preventDefault();
      setView((['printers', 'queue', 'files', 'history', 'filament', 'maintenance', 'profiles', 'events', 'stats'] as View[])[Number(e.key) - 1]);
    }
  }, [pollNow]);
  useEffect(() => { window.addEventListener('keydown', onKey); return () => window.removeEventListener('keydown', onKey); }, [onKey]);

  const nav: { v: View; icon: string; count?: number; warn?: boolean }[] = [
    { v: 'printers', icon: 'apps', count: printers?.length },
    { v: 'queue', icon: 'clock', count: waiting.length },
    { v: 'files', icon: 'file' },
    { v: 'history', icon: 'undo', count: history.length },
    { v: 'filament', icon: 'box', count: spools.length },
    { v: 'maintenance', icon: 'gear', count: due, warn: due > 0 },
    { v: 'profiles', icon: 'shield', count: profiles.length },
    { v: 'events', icon: 'alert', count: unread, warn: unread > 0 },
    { v: 'stats', icon: 'tree' },
  ];

  const temps = (p: Printer) => (
    <>
      <td className="ou-num">{fmtTemp(heater(p.status?.heaters, 'tool0')?.actual, locale)}<span className="op-target"> / {fmtTemp(heater(p.status?.heaters, 'tool0')?.target, locale)}</span></td>
      <td className="ou-num">{fmtTemp(heater(p.status?.heaters, 'bed')?.actual, locale)}<span className="op-target"> / {fmtTemp(heater(p.status?.heaters, 'bed')?.target, locale)}</span></td>
    </>
  );

  const printersTable = (
    <table className="ou-table op-printers">
      <colgroup><col /><col className="op-c-api" /><col className="op-c-state" /><col className="op-c-prog" /><col /><col className="op-c-temp" /><col className="op-c-temp op-c-bed" /><col className="op-c-time op-c-left" /></colgroup>
      <thead><tr><th>{t('col.name')}</th><th>{t('col.api')}</th><th>{t('col.state')}</th><th>{t('col.progress')}</th><th>{t('col.file')}</th><th className="ou-num">{t('col.nozzle')}</th><th className="ou-num">{t('col.bed')}</th><th className="ou-num">{t('col.remaining')}</th></tr></thead>
      <tbody>
        {shownPrinters.map((p) => (
          <tr key={p.id} data-id={p.id} aria-selected={p.id === sel} onClick={() => setSel(p.id)}>
            <td><span className="op-name">{p.name}</span>{!p.encrypted && <span className="ou-badge ou-warn op-inline" title={t('unencryptedHint')} aria-label={t('unencrypted')}><span className="op-enc-long">{t('unencrypted')}</span><span className="op-enc-short">HTTP</span></span>}</td>
            <td>{t(`kind.${p.kind}` as Key)}</td>
            <td><StateBadge p={p} t={t} /></td>
            <td>{p.status?.progress != null && active(p) ? <span className="op-prog"><span className="ou-progress"><span style={{ width: `${Math.round(p.status.progress * 100)}%` }} /></span>{fmtPercent(p.status.progress, locale)}</span> : '–'}</td>
            <td className="op-trunc" title={p.status?.file ?? ''}>{p.status?.file ?? (p.problem ? <span className="op-muted">{translateError(lang, p.problem, locale)}</span> : '–')}</td>
            {temps(p)}
            <td className="ou-num">{active(p) ? fmtDuration(p.status?.remaining_s) : '–'}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const chart = (d: Detail) => {
    const W = 380, H = 120;
    const mins = settings?.temp_minutes ?? 30;
    const yMax = Math.max(50, Math.ceil(d.limits.nozzle.max / 50) * 50);
    const now = lastPoll ?? Date.now();
    const series = chartSeries(d.temps, W, H, yMax, ['tool0', 'bed'], now, mins);
    return (
      <figure className="op-chart" aria-label={t('tempChart')}>
        <svg className="ou-chart" viewBox={`-34 -6 ${W + 40} ${H + 22}`} role="img" aria-label={t('tempChartDesc', { m: mins })}>
          <g className="ou-grid">{[0, 0.25, 0.5, 0.75, 1].map((f) => <line key={f} x1={0} x2={W} y1={H * f} y2={H * f} />)}</g>
          <g className="ou-axis">
            {[0, 0.5, 1].map((f) => <text key={f} x={-6} y={H * (1 - f) + 3} textAnchor="end">{Math.round(yMax * f)}</text>)}
            <text x={0} y={H + 14}>−{mins} min</text><text x={W} y={H + 14} textAnchor="end">{t('now')}</text>
          </g>
          {series.map((s) => <polyline key={`${s.id}-${s.kind}`} className={`op-line op-${s.id} op-${s.kind}`} points={s.points} />)}
        </svg>
        <figcaption className="op-legend">
          <span><i className="op-key op-tool0" />{t('heater.tool0')}</span><span><i className="op-key op-bed" />{t('heater.bed')}</span><span><i className="op-key op-dash" />{t('target')}</span>
          {!d.temps.length && <span className="op-muted">{t('noSamples')}</span>}
        </figcaption>
      </figure>
    );
  };

  const printerDetail = (() => {
    if (!printers) return <div className="ou-empty"><span className="ou-spinner" /></div>;
    if (!printer) return <p className="op-side-note op-pad">{t('selectPrinter')}</p>;
    const p = printer;
    const d = detail?.printer.id === p.id ? detail : null;
    const st = p.status;
    const prog = st?.progress ?? null;
    return (
      <div className="op-detail-body" data-printer={p.id}>
        <div className="op-dhead">
          <b>{p.name}</b><StateBadge p={p} t={t} />
          {p.auto_start && <span className="ou-badge ou-info" title={t('autoStartHint')}>{t('autoStart')}</span>}
        </div>
        <div className="op-addr">
          <span className="ou-mono">{p.url}</span>
          {p.encrypted ? <span className="ou-badge ou-ok">{t('tls')}</span> : <span className="ou-badge ou-warn" title={t('unencryptedHint')}>{t('unencrypted')}</span>}
        </div>
        {p.problem && <p className="ou-inline-msg ou-error" data-testid="problem">{translateError(lang, p.problem, locale)}</p>}
        {st?.message && p.phase !== 'offline' && <p className="ou-inline-msg ou-warn">{st.message === 'ATTENTION' ? t('attention') : st.message}</p>}
        <section className="op-section">
          <h4>{t('job')}</h4>
          {active(p) || p.phase === 'finished' || p.phase === 'cancelled' ? (
            <div className="op-job">
              <div className="op-job-file ou-trunc" title={st?.file ?? ''}>{st?.file ?? t('unknownFile')}</div>
              <div className="op-prog op-prog-big"><span className="ou-progress"><span style={{ width: `${Math.round((prog ?? 0) * 100)}%` }} /></span><b data-testid="progress">{fmtPercent(prog, locale)}</b></div>
              <div className="op-kv"><span>{t('elapsed')}</span><b>{fmtDuration(st?.elapsed_s)}</b><span>{t('remaining')}</span><b>{fmtDuration(st?.remaining_s)}{st?.remaining_estimated && st.remaining_s != null ? ' *' : ''}</b></div>
              {st?.remaining_estimated && st.remaining_s != null && <p className="op-side-note">{t('remainingNote')}</p>}
            </div>
          ) : <p className="op-side-note">{t('noJob')}</p>}
          <div className="op-actions">
            {p.phase === 'paused'
              ? <button className="ou-btn" disabled={!!busy} onClick={() => void run('resume', () => api.resume(p.id), t('resumed'))}><Icon name="play" />{t('resume')}</button>
              : <button className="ou-btn" disabled={!!busy || p.phase !== 'printing'} onClick={() => void run('pause', () => api.pause(p.id), t('paused'))}><Icon name="stop" />{t('pause')}</button>}
            <button className="ou-btn" disabled={!!busy || !active(p)} onClick={() => cancelPrint(p)}><Icon name="x" />{t('cancelPrint')}</button>
            <button className="ou-btn ou-danger op-estop" disabled={!!busy || (d ? !d.caps.emergency_stop : true) || p.phase === 'offline'} title={d && !d.caps.emergency_stop ? t('estopUnsupported') : t('estopHint')} onClick={() => estop(p)}><Icon name="alert" />{t('estop')}</button>
          </div>
          {d && !d.caps.emergency_stop && <p className="op-side-note">{t('estopUnsupported')}</p>}
        </section>
        <section className="op-section">
          <h4>{t('temperatures')}</h4>
          <table className="ou-table ou-dense op-heaters">
            <thead><tr><th>{t('col.heater')}</th><th className="ou-num">{t('col.actual')}</th><th className="ou-num">{t('col.target')}</th><th>{t('col.setTarget')}</th></tr></thead>
            <tbody>
              {['tool0', 'bed'].map((id) => {
                const h = heater(st?.heaters, id);
                const lim = d ? (id === 'bed' ? d.limits.bed : d.limits.nozzle) : null;
                const key = `${p.id}:${id}`;
                return (
                  <tr key={id} data-heater={id}>
                    <td>{t(`heater.${id}` as Key)}</td>
                    <td className="ou-num">{fmtTemp(h?.actual, locale)}</td>
                    <td className="ou-num">{fmtTemp(h?.target, locale)}</td>
                    <td>
                      {d?.caps.set_temperature && lim ? (
                        <form className="op-set" onSubmit={(e) => { e.preventDefault(); void setTemp(p, d, id); }}>
                          <input className="ou-input" inputMode="decimal" aria-label={t('setTargetFor', { h: t(`heater.${id}` as Key) })} placeholder={`0–${lim.max}`} value={targets[key] ?? ''}
                            onChange={(e) => setTargets((x) => ({ ...x, [key]: e.target.value }))} disabled={p.phase === 'offline'} />
                          <button className="ou-btn op-small" disabled={!!busy || p.phase === 'offline' || !(targets[key] ?? '').trim()}>{t('set')}</button>
                          <button type="button" className="ou-btn op-small" title={t('heaterOff')} disabled={!!busy || p.phase === 'offline'} onClick={() => void run('temp', () => api.setTemperature(p.id, id, 0, false), t('tempSet', { h: t(`heater.${id}` as Key), v: t('off') }))}>{t('off')}</button>
                        </form>
                      ) : <span className="op-muted" title={t('tempUnsupported')}>{d ? t('notOffered') : '…'}</span>}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {d && (
            <div className="op-limits" data-testid="limits">
              {t('limitsLine', { n: fmtTemp(d.limits.nozzle.max, locale), b: fmtTemp(d.limits.bed.max, locale), cn: fmtTemp(d.limits.nozzle.confirm_above, locale), cb: fmtTemp(d.limits.bed.confirm_above, locale) })}
              {' '}{d.limits.firmware_source ? t('limitsFirmware', { s: d.limits.firmware_source, f: fmtTemp(d.limits.nozzle.firmware_max, locale), p: fmtTemp(d.limits.nozzle.profile_max, locale) }) : t('limitsProfileOnly', { p: p.profile_name })}
              {d.limits_error && <span className="op-warn"> {t('limitsError', { m: translateError(lang, d.limits_error, locale) })}</span>}
            </div>
          )}
          {d && chart(d)}
        </section>
        <section className="op-section">
          <h4>{t('camera')}</h4>
          {snap?.id === p.id && snap.s ? (
            <figure className="op-cam">
              <img src={`data:${snap.s.mime};base64,${snap.s.data}`} alt={t('snapshotAlt', { n: p.name })} data-testid="snapshot" />
              <figcaption>
                <span>{snap.s.camera.name} · {t('snapshotAt', { d: fmtTime(snap.s.at, locale) })}</span>
                <button className="ou-btn op-small" onClick={() => void loadSnap(p.id)}><Icon name="refresh" />{t('refresh')}</button>
              </figcaption>
              {snap.s.camera.stream_url && <div className="op-stream"><span>{t('streamUrl')}</span><code className="ou-mono">{snap.s.camera.stream_url}</code><button className="ou-icon-btn" aria-label={t('copy')} title={t('copy')} onClick={() => void navigator.clipboard?.writeText(snap.s!.camera.stream_url!).then(() => toast('ok', t('copied')))}><Icon name="copy" /></button></div>}
              {snap.s.camera.stream_url && <p className="op-side-note">{t('streamNote')}</p>}
            </figure>
          ) : <p className="op-side-note">{snap?.id === p.id && snap.err ? snap.err : t('loading')}</p>}
        </section>
        <section className="op-section">
          <h4>{t('filament')}</h4>
          <label className="ou-field"><span className="ou-label">{t('loadedSpool')}</span>
            <select className="ou-select" aria-label={t('loadedSpool')} value={p.spool_id ?? ''} onChange={(e) => void run('spool', () => api.loadSpool(p.id, e.target.value ? Number(e.target.value) : null), t('spoolLoaded'))}>
              <option value="">{t('noSpool')}</option>
              {spools.map((s) => <option key={s.id} value={s.id}>{s.name} · {s.material} · {fmtGrams(s.remaining_g, locale)}</option>)}
            </select>
          </label>
          <label className="ou-check op-auto"><input type="checkbox" className="ou-switch" checked={p.auto_start} onChange={(e) => { const v = e.target.checked; editSeq.current++; setPrinters((l) => l?.map((x) => (x.id === p.id ? { ...x, auto_start: v } : x)) ?? l); void run('auto', async () => { try { await api.setAutoStart(p.id, v); } finally { editSeq.current++; } }); }} /><span>{t('autoStartLabel')}</span></label>
          <p className="op-side-note">{t('autoStartHint')}</p>
        </section>
        <section className="op-section">
          <h4>{t('maintenance')}</h4>
          <div className="op-kv"><span>{t('printTime')}</span><b>{fmtHours(p.print_s, locale)}</b><span>{t('filamentUsed')}</span><b>{fmtMetres(p.filament_mm / 1000, locale)}</b></div>
          {(d?.tasks ?? []).map((x) => <div key={x.id} className="op-task-line"><span className={`ou-dot ou-${x.status === 'due' ? 'error' : x.status === 'soon' ? 'warn' : 'ok'}`} />{x.name}<span className="op-muted">{t(`task.${x.status}` as Key)}</span></div>)}
        </section>
        <div className="op-actions op-foot">
          <button className="ou-btn" onClick={() => setDlg({ k: 'printer', p })}><Icon name="pencil" />{t('edit')}</button>
          <button className="ou-btn" onClick={() => { setFilesFor(p.id); setView('files'); }}><Icon name="file" />{t('nav.files')}</button>
          <button className="ou-btn ou-danger" onClick={() => removePrinter(p)}><Icon name="trash" />{t('remove')}</button>
        </div>
      </div>
    );
  })();

  const currency = settings?.currency ?? 'CHF';
  const estOf = (id: number) => estimates.find((e) => e.job_id === id) ?? null;
  const job = queue.find((j) => j.id === selJob) ?? null;
  const pname = (id: number | null) => (id == null ? t('anyPrinter') : printers?.find((p) => p.id === id)?.name ?? `#${id}`);
  const startJob = (j: Job) => setDlg({ k: 'start', spec: { kind: 'job', jobId: j.id, jobName: j.name, sha256: j.sha256, meta: j.meta, printerId: j.printer_id, prompt: false, printers: printers ?? [] } });
  const queueView = (
    <table className="ou-table op-queue">
      <colgroup><col className="op-c-pos" /><col /><col className="op-c-state" /><col className="op-c-pr" /><col className="op-c-time" /><col className="op-c-time" /><col className="op-c-mat" /><col className="op-c-cost" /></colgroup>
      <thead><tr><th className="ou-num">#</th><th>{t('col.file')}</th><th>{t('col.state')}</th><th>{t('col.printer')}</th><th className="ou-num">{t('col.estTime')}</th><th className="ou-num">{t('col.filament')}</th><th>{t('col.material')}</th><th className="ou-num" title={t('expectedCost')}>{t('col.cost')}</th></tr></thead>
      <tbody>
        {queue.filter((j) => match(j.name, j.path, pname(j.printer_id))).map((j, i) => (
          <tr key={j.id} data-id={j.id} aria-selected={j.id === selJob} onClick={() => setSelJob(j.id)} onDoubleClick={() => j.state === 'queued' && startJob(j)}>
            <td className="ou-num">{j.state === 'queued' ? i + 1 : ''}</td>
            <td><span className="op-name">{j.name}</span>{j.override_sha && <span className="ou-badge ou-warn op-inline" title={t('overrideHint', { n: j.override_findings })}>{t('overridden')}</span>}</td>
            <td><span className={`ou-badge ${j.state === 'done' ? 'ou-ok' : j.state === 'failed' ? 'ou-error' : j.state === 'printing' || j.state === 'uploading' ? 'ou-info' : ''}`}>{t(`job.${j.state}` as Key)}</span>{j.error && <span className="op-warn op-inline" title={j.error}>!</span>}</td>
            <td>{pname(j.printer_id)}</td>
            <td className="ou-num">{fmtDuration(j.meta.est_time_s)}</td>
            <td className="ou-num">{fmtGrams(j.meta.filament_g, locale)}{['short', 'tight'].includes(estOf(j.id)?.supply ?? '') && <span className="op-warn op-inline" data-testid="supply-mark" title={t(`supply.${estOf(j.id)!.supply!}`, { n: fmtGrams(estOf(j.id)!.needed_g, locale), r: fmtGrams(estOf(j.id)!.remaining_g, locale) })}>!</span>}</td>
            <td>{j.meta.material ?? '–'}</td>
            <td className="ou-num" title={t('expectedCost')}>{estOf(j.id) ? costText(t, estOf(j.id)!.cost, locale) : '–'}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
  const jobDetail = !job ? <p className="op-side-note op-pad">{t('selectJob')}</p> : (
    <div className="op-detail-body" data-job={job.id}>
      <div className="op-dhead"><b>{job.name}</b><span className="ou-badge">{t(`job.${job.state}` as Key)}</span></div>
      {job.error && <p className="ou-inline-msg ou-error">{job.error}</p>}
      {job.override_sha && <p className="ou-inline-msg ou-warn">{t('overrideHint', { n: job.override_findings })}</p>}
      <FilePreview t={t} sha={job.sha256} />
      <div className="ou-props op-props">
        <span className="ou-key">{t('field.path')}</span><span className="ou-val ou-mono">{job.path}</span>
        <span className="ou-key">{t('field.size')}</span><span className="ou-val">{fmtBytes(job.bytes, locale)}</span>
        <span className="ou-key">{t('field.slicer')}</span><span className="ou-val">{job.meta.slicer ?? t('notInFile')}</span>
        <span className="ou-key">{t('col.estTime')}</span><span className="ou-val">{job.meta.est_time_s != null ? fmtDuration(job.meta.est_time_s) : t('notInFile')}</span>
        <span className="ou-key">{t('col.filament')}</span><span className="ou-val">{job.meta.filament_g != null ? fmtGrams(job.meta.filament_g, locale) : job.meta.filament_mm != null ? fmtMetres(job.meta.filament_mm / 1000, locale) : t('notInFile')}</span>
        <span className="ou-key">{t('col.material')}</span><span className="ou-val">{job.meta.material ?? t('notInFile')}</span>
        <span className="ou-key">{t('field.layer')}</span><span className="ou-val">{layerText(t, job.meta, locale)}</span>
        <span className="ou-key">{t('field.maxTemps')}</span><span className="ou-val">{fmtTemp(job.meta.max_nozzle, locale)} / {fmtTemp(job.meta.max_bed, locale)}</span>
        <span className="ou-key">{t('field.sha')}</span><span className="ou-val ou-mono" title={job.sha256}>{job.sha256.slice(0, 16)}…</span>
        <span className="ou-key">{t('field.added')}</span><span className="ou-val">{fmtDate(job.created, locale)}</span>
      </div>
      {job.state === 'queued' && (
        <>
          <label className="ou-field"><span className="ou-label">{t('assignTo')}</span>
            <select className="ou-select" aria-label={t('assignTo')} value={job.printer_id ?? ''} onChange={(e) => void run('assign', () => api.queueAssign(job.id, e.target.value ? Number(e.target.value) : null))}>
              <option value="">{t('anyPrinter')}</option>
              {(printers ?? []).map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
            </select>
          </label>
          {estOf(job.id) ? <EstimateBox t={t} e={estOf(job.id)!} locale={locale} /> : <p className="op-side-note">{t('estimateNoPrinter')}</p>}
          <div className="op-actions">
            <button className="ou-btn ou-primary" onClick={() => startJob(job)}><Icon name="play" />{t('startJob')}</button>
            <button className="ou-btn" onClick={() => void run('move', () => api.queueMove(job.id, -1))} aria-label={t('moveUp')} title={t('moveUp')}>↑</button>
            <button className="ou-btn" onClick={() => void run('move', () => api.queueMove(job.id, 1))} aria-label={t('moveDown')} title={t('moveDown')}>↓</button>
          </div>
        </>
      )}
      {job.state !== 'printing' && job.state !== 'uploading' && <div className="op-actions"><button className="ou-btn ou-danger" onClick={() => void run('rm', async () => { await api.queueRemove(job.id); setSelJob(null); }, t('jobRemoved'))}><Icon name="trash" />{t('removeFromQueue')}</button></div>}
    </div>
  );

  const fp = printers?.find((p) => p.id === filesFor) ?? null;
  const filesView = (
    <>
      {files?.err && <p className="ou-inline-msg ou-error op-pad">{files.err}</p>}
      <table className="ou-table op-files">
        <colgroup><col /><col className="op-c-size" /><col className="op-c-date" /><col className="op-c-time" /><col className="op-c-time" /><col className="op-c-act" /></colgroup>
        <thead><tr><th>{t('col.file')}</th><th className="ou-num">{t('col.size')}</th><th>{t('col.modified')}</th><th className="ou-num">{t('col.estTime')}</th><th className="ou-num">{t('col.filament')}</th><th /></tr></thead>
        <tbody>
          {(files?.list ?? []).filter((f) => match(f.name, f.path)).map((f) => (
            <tr key={f.path} data-path={f.path}>
              <td title={f.path}>{f.name}</td>
              <td className="ou-num">{f.size != null ? fmtBytes(f.size, locale) : '–'}</td>
              <td>{f.modified ? fmtDate(f.modified, locale) : '–'}</td>
              <td className="ou-num">{fmtDuration(f.est_time_s)}</td>
              <td className="ou-num">{f.filament_mm != null ? fmtMetres(f.filament_mm / 1000, locale) : '–'}</td>
              <td><button className="ou-btn op-small" disabled={!fp || !startable(fp)} onClick={() => fp && setDlg({ k: 'start', spec: { kind: 'remote', path: f.path, jobName: f.name, remote: { filament_mm: f.filament_mm, est_time_s: f.est_time_s }, meta: null, printerId: fp.id, prompt: false, printers: printers ?? [] } })}><Icon name="play" />{t('print')}</button></td>
            </tr>
          ))}
        </tbody>
      </table>
      {files && !files.list && <div className="ou-empty"><span className="ou-spinner" /></div>}
      {files?.list && !files.list.length && !files.err && <div className="ou-empty"><b>{t('noFiles')}</b></div>}
    </>
  );

  const shownHistory = history.filter((h) => (!histFilter || h.state === histFilter) && match(h.file, h.printer_name));
  const histTotals = shownHistory.reduce((a, h) => ({ s: a.s + (h.duration_s ?? 0), g: a.g + (h.filament_g ?? 0) }), { s: 0, g: 0 });
  const historyView = (
    <table className="ou-table op-history">
      <colgroup><col className="op-c-date" /><col className="op-c-pr" /><col /><col className="op-c-state" /><col className="op-c-time" /><col className="op-c-time" /><col className="op-c-src" /><col className="op-c-cost" /></colgroup>
      <thead><tr><th>{t('col.started')}</th><th>{t('col.printer')}</th><th>{t('col.file')}</th><th>{t('col.result')}</th><th className="ou-num">{t('col.duration')}</th><th className="ou-num">{t('col.filament')}</th><th>{t('col.source')}</th><th className="ou-num">{t('col.cost')}</th></tr></thead>
      <tbody>
        {shownHistory.map((h) => (
          <tr key={h.id} data-id={h.id} aria-selected={h.id === selRow} onClick={() => setSelRow(h.id)}>
            <td>{fmtDate(h.started, locale)}</td>
            <td>{h.printer_name}</td>
            <td title={h.message ?? h.file}>{h.file || t('unknownFile')}{h.overridden && <span className="ou-badge ou-warn op-inline" title={t('overriddenHistory')}>{t('overridden')}</span>}</td>
            <td><span className={`ou-badge ${h.state === 'finished' ? 'ou-ok' : h.state === 'printing' ? 'ou-info' : h.state === 'error' ? 'ou-error' : 'ou-warn'}`}>{t(`hist.${h.state}` as Key)}</span></td>
            <td className="ou-num">{fmtDuration(h.duration_s)}</td>
            <td className="ou-num" title={h.filament_source ? t(`fsrc.${h.filament_source}` as Key) : t('fsrc.none')}>{fmtGrams(h.filament_g, locale)}{h.filament_source === 'estimated' && <span className="op-mark">*</span>}</td>
            <td>{t(`src.${h.source}` as Key)}</td>
            <td className="ou-num" data-testid="row-cost">{h.state === 'printing' ? '–' : costText(t, h.cost, locale)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const hist = history.find((h) => h.id === selRow) ?? null;
  const historyDetail = !hist ? <p className="op-side-note op-pad">{t('selectHistory')}</p> : (
    <div className="op-detail-body" data-history={hist.id}>
      <div className="op-dhead"><b>{hist.file || t('unknownFile')}</b><span className="ou-badge">{t(`hist.${hist.state}` as Key)}</span></div>
      {hist.message && <p className="ou-inline-msg ou-warn">{hist.message === 'ATTENTION' ? t('attention') : hist.message}</p>}
      <FilePreview t={t} sha={hist.sha256} />
      <div className="ou-props op-props">
        <span className="ou-key">{t('col.printer')}</span><span className="ou-val">{hist.printer_name}</span>
        <span className="ou-key">{t('col.started')}</span><span className="ou-val">{fmtDate(hist.started, locale)}</span>
        <span className="ou-key">{t('col.duration')}</span><span className="ou-val">{fmtDuration(hist.duration_s)}</span>
        <span className="ou-key">{t('col.filament')}</span><span className="ou-val" title={hist.filament_source ? t(`fsrc.${hist.filament_source}` as Key) : t('fsrc.none')}>{hist.filament_g != null ? fmtGrams(hist.filament_g, locale) : t('notKnown')}{hist.filament_source === 'estimated' && <span className="op-mark">*</span>}</span>
        <span className="ou-key">{t('col.material')}</span><span className="ou-val">{hist.material ?? hist.meta?.material ?? t('notKnown')}</span>
        <span className="ou-key">{t('col.source')}</span><span className="ou-val">{t(`src.${hist.source}` as Key)}</span>
        {hist.meta && <><span className="ou-key">{t('field.slicer')}</span><span className="ou-val">{hist.meta.slicer ?? t('notInFile')}</span>
          <span className="ou-key">{t('col.estTime')}</span><span className="ou-val">{hist.meta.est_time_s != null ? fmtDuration(hist.meta.est_time_s) : t('notInFile')}</span>
          <span className="ou-key">{t('field.layer')}</span><span className="ou-val">{layerText(t, hist.meta, locale)}</span></>}
      </div>
      {hist.state !== 'printing' && <section className="op-section"><h4>{t('costs')}</h4><CostList t={t} c={hist.cost} locale={locale} />{hist.cost && <p className="op-side-note">{t('costStored')}</p>}</section>}
    </div>
  );

  const spoolSel = spools.find((s) => s.id === selRow) ?? null;
  const filamentView = (
    <table className="ou-table op-spools">
      <colgroup><col /><col className="op-c-mat" /><col className="op-c-pr op-c-vendor" /><col className="op-c-time op-c-dia" /><col className="op-c-rem" /><col className="op-c-prog" /><col className="op-c-pr" /></colgroup>
      <thead><tr><th>{t('col.spool')}</th><th>{t('col.material')}</th><th>{t('col.vendor')}</th><th className="ou-num">{t('col.diameter')}</th><th className="ou-num">{t('col.remainingG')}</th><th>{t('col.level')}</th><th>{t('col.loadedOn')}</th></tr></thead>
      <tbody>
        {spools.filter((s) => match(s.name, s.material, s.vendor)).map((s) => {
          const on = printers?.find((p) => p.spool_id === s.id);
          const f = s.total_g ? s.remaining_g / s.total_g : 0;
          return (
            <tr key={s.id} data-id={s.id} aria-selected={s.id === selRow} onClick={() => setSelRow(s.id)} onDoubleClick={() => setDlg({ k: 'spool', s })}>
              <td><Swatch c={s.colour} />{s.name}</td>
              <td>{s.material}</td>
              <td>{s.vendor || '–'}</td>
              <td className="ou-num">{fmtNumber(s.diameter, locale, 2, 2)} mm</td>
              <td className="ou-num" data-testid="remaining">{fmtGrams(s.remaining_g, locale)} / {fmtGrams(s.total_g, locale)}</td>
              <td><span className="op-prog"><span className={`ou-progress ${f < 0.1 ? 'op-low' : ''}`}><span style={{ width: `${Math.round(f * 100)}%` }} /></span>{fmtPercent(f, locale)}</span></td>
              <td>{on?.name ?? '–'}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );

  const taskSel = tasks.find((x) => x.id === selRow) ?? null;
  const maintView = (
    <table className="ou-table op-tasks">
      <colgroup><col className="op-c-pr" /><col /><col className="op-c-pr op-c-int" /><col className="op-c-pr" /><col className="op-c-prog" /><col className="op-c-date" /></colgroup>
      <thead><tr><th>{t('col.printer')}</th><th>{t('col.task')}</th><th>{t('col.interval')}</th><th>{t('col.since')}</th><th>{t('col.status')}</th><th>{t('col.lastDone')}</th></tr></thead>
      <tbody>
        {tasks.filter((x) => match(x.name, x.printer_name)).map((x) => (
          <tr key={x.id} data-id={x.id} aria-selected={x.id === selRow} onClick={() => setSelRow(x.id)} onDoubleClick={() => setDlg({ k: 'task', task: x, printer: x.printer_id })}>
            <td>{x.printer_name}</td>
            <td>{x.name}</td>
            <td>{[x.interval_h ? `${fmtNumber(x.interval_h, locale)} h` : null, x.interval_m ? `${fmtNumber(x.interval_m, locale)} m` : null].filter(Boolean).join(t('or'))}</td>
            <td>{[x.interval_h ? `${fmtNumber(x.used_h, locale, 1, 1)} h` : null, x.interval_m ? fmtMetres(x.used_m, locale) : null].filter(Boolean).join(' · ')}</td>
            <td><span className="op-prog"><span className={`ou-progress op-t-${x.status}`}><span style={{ width: `${Math.min(100, Math.round(x.fraction * 100))}%` }} /></span><span className={`ou-badge ${x.status === 'due' ? 'ou-error' : x.status === 'soon' ? 'ou-warn' : 'ou-ok'}`}>{t(`task.${x.status}` as Key)}</span></span></td>
            <td>{x.done_at ? fmtDay(x.done_at, locale) : '–'}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const profSel = profiles.find((x) => x.id === selRow) ?? null;
  const profilesView = (
    <table className="ou-table op-profiles">
      <thead><tr><th>{t('col.name')}</th><th className="ou-num">{t('col.nozzleMax')}</th><th className="ou-num">{t('col.bedMax')}</th><th className="ou-num">{t('col.chamberMax')}</th><th className="ou-num">{t('col.confirmAbove')}</th><th className="ou-num">{t('col.nozzleDia')}</th><th className="ou-num">{t('col.usedBy')}</th></tr></thead>
      <tbody>
        {profiles.filter((x) => match(x.name)).map((x) => (
          <tr key={x.id} data-id={x.id} aria-selected={x.id === selRow} onClick={() => setSelRow(x.id)} onDoubleClick={() => setDlg({ k: 'profile', p: x })}>
            <td>{x.name}</td>
            <td className="ou-num">{fmtTemp(x.nozzle_max, locale)}</td>
            <td className="ou-num">{fmtTemp(x.bed_max, locale)}</td>
            <td className="ou-num">{x.chamber_max != null ? fmtTemp(x.chamber_max, locale) : t('noLimitSet')}</td>
            <td className="ou-num">{fmtTemp(x.nozzle_confirm, locale)} / {fmtTemp(x.bed_confirm, locale)}</td>
            <td className="ou-num">{fmtNumber(x.nozzle_diameter, locale, 2, 2)} mm</td>
            <td className="ou-num">{(printers ?? []).filter((p) => p.profile_id === x.id).length}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const eventsView = (
    <table className="ou-table op-events">
      <colgroup><col className="op-c-date" /><col className="op-c-pr" /><col className="op-c-state" /><col /></colgroup>
      <thead><tr><th>{t('col.time')}</th><th>{t('col.printer')}</th><th>{t('col.event')}</th><th>{t('col.file')}</th></tr></thead>
      <tbody>
        {events.filter((e) => match(e.printer_name, e.file)).map((e) => (
          <tr key={e.id} className={e.read ? '' : 'op-unread'}>
            <td>{fmtDate(e.at, locale)}</td><td>{e.printer_name}</td>
            <td><span className={`ou-badge ${e.kind === 'finished' ? 'ou-ok' : e.kind === 'started' ? 'ou-info' : e.kind === 'paused' ? 'ou-warn' : 'ou-error'}`}>{t(`ev.${e.kind}` as Key)}</span></td>
            <td>{e.file ?? '–'}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const empty = (title: string, hint: string, action?: React.ReactNode) => (
    <div className="ou-empty op-empty"><b>{title}</b><span>{hint}</span>{action}</div>
  );

  let headActions: React.ReactNode = null;
  let main: React.ReactNode = null;
  let side: React.ReactNode = null;
  switch (view) {
    case 'printers':
      headActions = <button className="ou-btn" onClick={() => setDlg({ k: 'printer', p: null })}><Icon name="plus" />{t('addPrinter')}</button>;
      main = printers && !printers.length ? empty(t('emptyPrinters'), t('emptyPrintersHint'), <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'printer', p: null })}><Icon name="plus" />{t('addPrinter')}</button>) : printersTable;
      side = printerDetail;
      break;
    case 'queue':
      headActions = <button className="ou-btn" onClick={() => setDlg({ k: 'job', printer: null })}><Icon name="plus" />{t('addJob')}</button>;
      main = queue.length ? queueView : empty(t('emptyQueue'), t('emptyQueueHint'));
      side = jobDetail;
      break;
    case 'files':
      headActions = (
        <>
          <select className="ou-select" aria-label={t('col.printer')} value={filesFor ?? ''} onChange={(e) => { const id = Number(e.target.value); setFilesFor(id); void loadFiles(id); }}>
            {(printers ?? []).map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
          <button className="ou-btn" disabled={filesFor == null} onClick={() => filesFor != null && void loadFiles(filesFor)}><Icon name="refresh" />{t('refresh')}</button>
        </>
      );
      main = printers?.length ? filesView : empty(t('emptyPrinters'), t('emptyPrintersHint'));
      break;
    case 'history':
      headActions = (
        <select className="ou-select" aria-label={t('filterResult')} value={histFilter} onChange={(e) => setHistFilter(e.target.value)}>
          <option value="">{t('allResults')}</option>
          {['finished', 'cancelled', 'error', 'printing'].map((s) => <option key={s} value={s}>{t(`hist.${s}` as Key)}</option>)}
        </select>
      );
      main = history.length ? historyView : empty(t('emptyHistory'), t('emptyHistoryHint'));
      side = history.length ? historyDetail : null;
      break;
    case 'stats':
      headActions = (
        <>
          <select className="ou-select" aria-label={t('col.printer')} value={statsQuery.printer ?? ''} onChange={(e) => setStatsQuery((x) => ({ ...x, printer: e.target.value || null }))}>
            <option value="">{t('allPrinters')}</option>
            {printerOptions(stats, printers ?? [], statsQuery.printer).map(([k, n]) => <option key={k} value={k}>{n}</option>)}
          </select>
          <select className="ou-select" aria-label={t('period')} value={statsQuery.period} onChange={(e) => setStatsQuery((x) => ({ ...x, period: e.target.value as StatsQuery['period'] }))}>
            {(['30d', '1y', 'all'] as const).map((p) => <option key={p} value={p}>{t(`period.${p}`)}</option>)}
          </select>
          <button className="ou-btn" aria-pressed={statsTable} onClick={() => setStatsTable(!statsTable)}>{t('asTable')}</button>
          <button className="ou-btn" disabled={!stats?.total.prints} onClick={() => setDlg({ k: 'export' })}><Icon name="download" />{t('exportCsv')}</button>
        </>
      );
      main = <StatsView t={t} locale={locale} query={statsQuery} st={stats} asTable={statsTable} currency={currency} />;
      break;
    case 'filament':
      headActions = (
        <>
          <button className="ou-btn" disabled={!spoolSel} onClick={() => spoolSel && setDlg({ k: 'spool', s: spoolSel })}><Icon name="pencil" />{t('edit')}</button>
          <button className="ou-btn ou-danger" disabled={!spoolSel} onClick={() => spoolSel && setConfirm({ title: t('removeSpoolTitle', { n: spoolSel.name }), body: t('removeSpoolBody'), action: t('remove'), danger: true, run: () => void run('rm', () => api.deleteSpool(spoolSel.id), t('removed', { n: spoolSel.name })) })}><Icon name="trash" />{t('remove')}</button>
          <button className="ou-btn" onClick={() => setDlg({ k: 'spool', s: null })}><Icon name="plus" />{t('addSpool')}</button>
        </>
      );
      main = spools.length ? filamentView : empty(t('emptySpools'), t('emptySpoolsHint'));
      break;
    case 'maintenance':
      headActions = (
        <>
          <button className="ou-btn ou-primary" disabled={!taskSel} onClick={() => taskSel && setDlg({ k: 'done', task: taskSel })}><Icon name="check" />{t('markDone')}</button>
          <button className="ou-btn" disabled={!taskSel} onClick={() => taskSel && setDlg({ k: 'task', task: taskSel, printer: taskSel.printer_id })}><Icon name="pencil" />{t('edit')}</button>
          <button className="ou-btn ou-danger" disabled={!taskSel} onClick={() => taskSel && setConfirm({ title: t('removeTaskTitle', { n: taskSel.name }), body: t('removeTaskBody'), action: t('remove'), danger: true, run: () => void run('rm', () => api.deleteTask(taskSel.id), t('removed', { n: taskSel.name })) })}><Icon name="trash" />{t('remove')}</button>
          <button className="ou-btn" disabled={!printers?.length} onClick={() => setDlg({ k: 'task', task: null, printer: sel })}><Icon name="plus" />{t('addTask')}</button>
        </>
      );
      main = tasks.length ? maintView : empty(t('emptyTasks'), t('emptyTasksHint'));
      break;
    case 'profiles':
      headActions = (
        <>
          <button className="ou-btn" disabled={!profSel} onClick={() => profSel && setDlg({ k: 'profile', p: profSel })}><Icon name="pencil" />{t('edit')}</button>
          <button className="ou-btn ou-danger" disabled={!profSel} onClick={() => profSel && setConfirm({ title: t('removeProfileTitle', { n: profSel.name }), body: t('removeProfileBody'), action: t('remove'), danger: true, run: () => void run('rm', () => api.deleteProfile(profSel.id), t('removed', { n: profSel.name })) })}><Icon name="trash" />{t('remove')}</button>
          <button className="ou-btn" onClick={() => setDlg({ k: 'profile', p: null })}><Icon name="plus" />{t('addProfile')}</button>
        </>
      );
      main = profilesView;
      break;
    case 'events':
      headActions = <button className="ou-btn" disabled={!unread} onClick={() => void run('read', () => api.markEventsRead())}><Icon name="check" />{t('markRead')}</button>;
      main = events.length ? eventsView : empty(t('emptyEvents'), t('emptyEventsHint'));
      break;
  }

  const sub: Record<View, string> = {
    printers: t('sub.printers', { n: printers?.length ?? 0, p: printing, o: offline }),
    queue: t('sub.queue', { n: waiting.length }),
    files: fp ? t('sub.files', { p: fp.name, n: files?.list?.length ?? 0 }) : '',
    history: t('sub.history', { n: shownHistory.length, d: fmtDuration(histTotals.s), g: fmtGrams(histTotals.g, locale) }),
    filament: t('sub.filament', { n: spools.length, g: fmtGrams(spools.reduce((a, s) => a + s.remaining_g, 0), locale) }),
    maintenance: t('sub.maintenance', { d: due, s: tasks.filter((x) => x.status === 'soon').length }),
    profiles: t('sub.profiles'),
    events: t('sub.events', { n: unread }),
    stats: t('sub.stats'),
  };

  return (
    <div className="ou-app op-app">
      <div className="ou-toolbar op-toolbar" role="toolbar" aria-label="OpenPrint">
        <Brand />
        <span className="ou-sep" />
        <div className="ou-search op-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <span className="ou-sep" />
        <button className="ou-btn" title={`${t('addPrinter')} (Ctrl+N)`} aria-label={t('addPrinter')} onClick={() => setDlg({ k: 'printer', p: null })}><Icon name="plus" /><span>{t('addPrinter')}</span></button>
        <button className="ou-btn" title={`${t('addJob')} (Ctrl+O)`} aria-label={t('addJob')} onClick={() => setDlg({ k: 'job', printer: null })}><Icon name="file" /><span>{t('addJob')}</span></button>
        <button className="ou-btn" title={`${t('refresh')} (F5)`} aria-label={t('refresh')} onClick={() => void pollNow()}><Icon name="refresh" /><span>{t('refresh')}</span></button>
        <span className="ou-grow" />
        {settings?.discovery && <button className="ou-btn" onClick={() => setDlg({ k: 'discover' })}><Icon name="search" /><span>{t('discover')}</span></button>}
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.farm')}</h4>
              {nav.map((n, i) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => setView(n.v)} title={`${t(`nav.${n.v}` as Key)} (Ctrl+${i + 1})`}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`nav.${n.v}` as Key)}</span>
                  {n.count != null && <span className={`ou-count ${n.warn ? 'op-count-warn' : ''}`}>{fmtCount(n.count, locale)}</span>}
                </button>
              ))}
              {(printers?.length ?? 0) > 0 && <h4>{t('nav.printerList')}</h4>}
              {(printers ?? []).map((p) => (
                <button key={p.id} className="op-pnav" aria-current={view === 'printers' && sel === p.id ? 'page' : undefined} onClick={() => { setSel(p.id); setView('printers'); }}>
                  <span className={`ou-dot ${stateTone(p.phase) ? `ou-${stateTone(p.phase) === 'info' ? 'ok' : stateTone(p.phase)}` : ''}`} /><span className="ou-trunc">{p.name}</span>
                  <span className="ou-count">{active(p) && p.status?.progress != null ? fmtPercent(p.status.progress, locale) : t(`state.${p.phase}` as Key)}</span>
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel op-main">
          <div className="op-head">
            <div className="op-head-text"><b>{t(`nav.${view}` as Key)}</b><span>{sub[view]}</span></div>
            {headActions}
          </div>
          <div className="ou-panel-body op-tablewrap" tabIndex={0} aria-label={t(`nav.${view}` as Key)}>{main}</div>
          {view === 'history' && history.some((h) => h.filament_source === 'estimated') && <p className="op-note">{t('estimatedNote')}</p>}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        {side && <div {...detHandle} aria-label={t('resizeDetails')} />}
        {side && (
          <aside className="ou-panel op-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
            <div className="ou-panel-head">{t('details')}</div>
            <div className="ou-panel-body op-details-scroll">{side}</div>
          </aside>
        )}
      </div>
      <footer className="ou-statusbar">
        <span className="op-sb-item" data-testid="sb-printers">{printers ? t('sbPrinters', { n: printers.length, p: printing, o: offline }) : t('loading')}</span>
        <span className="op-sb-item">{t('sbQueue', { n: waiting.length })}</span>
        {due > 0 && <span className="op-sb-item op-warn">{t('sbDue', { n: due })}</span>}
        {info?.plaintext_credentials && <span className="op-sb-item op-warn" title={info.plaintext_path}>{t('sbPlaintext')}</span>}
        <span className="ou-grow" />
        <span className="op-sb-path" title={info?.db ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
        <span className="op-sb-item">{lastPoll ? t('sbPolled', { d: fmtTime(lastPoll, locale), s: pollS }) : t('loading')}</span>
      </footer>
      {dlg?.k === 'printer' && (
        <PrinterDialog t={t} tErr={tErr} currency={currency} printer={dlg.p} prefill={dlg.prefill} profiles={profiles} onClose={() => setDlg(null)}
          onSaved={async (p, plain) => { setDlg(null); toast(plain ? 'warn' : 'ok', t('printerSaved', { n: p.name }), plain ? t('savedPlaintext') : undefined); setSel(p.id); setView('printers'); setInfo(await api.info()); await pollNow(); await loadLists(); }} />
      )}
      {dlg?.k === 'job' && (
        <AddJobDialog t={t} tErr={tErr} locale={locale} printers={printers ?? []} printer={dlg.printer} onClose={() => setDlg(null)}
          onAdded={async (j) => { setDlg(null); toast(j.override_sha ? 'warn' : 'ok', t('jobAdded', { n: j.name }), j.override_sha ? t('overrideHint', { n: j.override_findings }) : undefined); setView('queue'); setSelJob(j.id); await loadLists(); }} />
      )}
      {dlg?.k === 'start' && (
        <StartDialog t={t} tErr={tErr} locale={locale} spec={{ ...dlg.spec, printers: printers ?? dlg.spec.printers }} spools={spools} onClose={(dismiss) => {
          if (dismiss && dlg.spec.prompt && dlg.spec.jobId != null && dlg.spec.printerId != null) void api.dismissPrompt(dlg.spec.printerId, dlg.spec.jobId);
          setDlg(null);
        }}
          onStarted={async (pid) => { setDlg(null); toast('ok', t('startedToast', { n: dlg.spec.jobName })); setSel(pid); await pollNow(); await loadLists(); }} />
      )}
      {dlg?.k === 'spool' && <SpoolDialog t={t} tErr={tErr} locale={locale} currency={currency} spool={dlg.s} onClose={() => setDlg(null)} onSaved={async (s) => { setDlg(null); toast('ok', t('saved', { n: s.name })); setSelRow(s.id); await loadLists(); }} />}
      {dlg?.k === 'profile' && <ProfileDialog t={t} tErr={tErr} profile={dlg.p} onClose={() => setDlg(null)} onSaved={async (p) => { setDlg(null); toast('ok', t('saved', { n: p.name })); await loadLists(); }} />}
      {dlg?.k === 'task' && <TaskDialog t={t} tErr={tErr} task={dlg.task} printerId={dlg.printer} printers={printers ?? []} onClose={() => setDlg(null)} onSaved={async (x) => { setDlg(null); toast('ok', t('saved', { n: x.name })); await loadLists(); }} />}
      {dlg?.k === 'done' && <TaskDoneDialog t={t} tErr={tErr} locale={locale} task={dlg.task} onClose={() => setDlg(null)} onDone={async () => { setDlg(null); toast('ok', t('taskDone', { n: dlg.task.name })); await loadLists(); }} />}
      {dlg?.k === 'settings' && <SettingsDialog t={t} tErr={tErr} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} onClose={() => setDlg(null)} onSaved={(s) => { setSettings(s); setDlg(null); toast('ok', t('settingsSaved')); void api.info().then(setInfo); void loadLists(); }} />}
      {dlg?.k === 'discover' && <DiscoverDialog t={t} tErr={tErr} onClose={() => setDlg(null)} onPick={(f) => setDlg({ k: 'printer', p: null, prefill: { kind: f.kind, url: f.url, name: f.name } })} />}
      {dlg?.k === 'export' && <ExportDialog t={t} tErr={tErr} lang={lang} query={statsQuery} onClose={() => setDlg(null)} onDone={(path, n) => { setDlg(null); toast('ok', t('exported', { n }), path); }} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}
