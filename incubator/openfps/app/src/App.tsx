import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  api, isDesktop, parseError, type Bottleneck, type Comparison, type Game, type Info, type Live, type OverlayCfg, type OverlayState, type Session, type Settings, type SourceKind, type Spreads,
  type Sources, type Summary,
} from './api';
import { ExportDialog, Field, ImportDialog, PathInput, RenameDialog, SettingsDialog, type Notify } from './dialogs';
import { CurveGraph, FrameGraph, Trend, type Series } from './graph';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import {
  filterSessions, fmtBytes, fmtClock, fmtCount, fmtDate, fmtDuration, fmtNumber, fmtOpt, isEditable, longest, nextSort, sortSessions, windowAround,
  type Locale, type Sort, type SortKey, type View,
} from './model';
import { OverlayPanel, metricValue } from './overlay';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Dlg = { k: 'import' } | { k: 'export'; ids: number[] } | { k: 'settings' } | { k: 'rename'; s: Summary } | null;
type Menu = { x: number; y: number; s: Summary } | null;

const METRICS = ['fps', 'frametime', 'low1', 'cpu', 'gpu_util', 'vram', 'ram', 'cpu_temp', 'gpu_temp', 'graph'];
const CORNERS = ['top-left', 'top-right', 'bottom-left', 'bottom-right', 'custom'];
const COLORS = ['#2f6fdf', '#d9771e'];
const STAT_FPS = ['avg_fps', 'low1_fps', 'low01_fps'] as const;
const STAT_FT = ['ft_avg', 'ft_min', 'ft_p50', 'ft_p90', 'ft_p95', 'ft_p99', 'ft_p999', 'ft_max', 'ft_stddev'] as const;
const VIEWS: View[] = ['monitor', 'history', 'compare', 'sources', 'overlay', 'games'];
const STUTTER_DEF = { f: 2, w: 30, m: 8 };
const STUTTER_ROWS = 200;
const JUMP_MS = 1500;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="of-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M4 12.5 7 8l2.5 2.5L14 5" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" /></svg>
      OpenFPS
    </div>
  );
}

function Glyph({ name }: { name: 'record' | 'monitor' | 'history' | 'compare' | 'source' | 'layers' | 'games' }) {
  const p = {
    record: <circle cx="8" cy="8" r="4.5" fill="currentColor" stroke="none" />,
    monitor: <path d="M1.5 11.5 5 7l3 3 3-5 3.5 4" />,
    history: <><circle cx="8" cy="8" r="6" /><path d="M8 4.5V8l2.5 1.5" /></>,
    compare: <><path d="M5 2.5v11M11 2.5v11" /><path d="M2.5 6 5 3.5 7.5 6M8.5 10l2.5 2.5 2.5-2.5" /></>,
    source: <><rect x="2" y="3" width="12" height="9" rx="1" /><path d="M5.5 14.5h5" /></>,
    games: <><rect x="1.5" y="4.5" width="13" height="7.5" rx="3" /><path d="M5 6.8v3M3.5 8.3h3M10.5 8.3h2" /></>,
    layers: <><rect x="2" y="2" width="9" height="7" /><rect x="5" y="7" width="9" height="7" /></>,
  }[name];
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true">{p}</svg>;
}

function SortTh({ k, sort, setSort, children, num }: { k: SortKey; sort: Sort; setSort: (s: Sort) => void; children: React.ReactNode; num?: boolean }) {
  return <th className={num ? 'ou-num' : undefined} aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'} onClick={() => setSort(nextSort(sort, k))}>{children}</th>;
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openfps.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);
  const fmt = useCallback((v: number, d = 0) => fmtNumber(v, locale, d), [locale]);

  const [info, setInfo] = useState<Info | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [sources, setSources] = useState<Sources | null>(null);
  const [live, setLive] = useState<Live | null>(null);
  const [sessions, setSessions] = useState<Summary[] | null>(null);
  const [view, setView] = useState<View>(() => (localStorage.getItem('openfps.view') as View) || 'monitor');
  const [sel, setSel] = useState<number | null>(null);
  const [session, setSession] = useState<Session | null>(null);
  const [q, setQ] = useState('');
  const [srcFilter, setSrcFilter] = useState('');
  const [sort, setSort] = useState<Sort>({ key: 'started_ms', dir: -1 });
  const [cmp, setCmp] = useState<{ a: number | null; b: number | null }>({ a: null, b: null });
  const [comparison, setComparison] = useState<Comparison | null>(null);
  const [source, setSource] = useState<SourceKind>(() => (localStorage.getItem('openfps.source') as SourceKind) || (navigator.userAgent.includes('Windows') ? 'presentmon' : 'mangohud'));
  const [rec, setRec] = useState(() => ({ name: '', timed: false, duration: '60', delay: '0' }));
  const [render, setRender] = useState<{ ms: number; n: number } | null>(null);
  const [overlay, setOverlay] = useState<OverlayState | null>(null);
  const [srcForm, setSrcForm] = useState<{ program: string; process: string; extra_args: string; folder: string } | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [notes, setNotes] = useState('');
  const [jump, setJump] = useState<number | null>(null);
  const [games, setGames] = useState<Game[] | null>(null);
  const [gameSel, setGameSel] = useState<string | null>(null);
  const [gameName, setGameName] = useState('');
  const [sideW, sideHandle] = useSplitter(200, 160, 340, 'before', 'openfps.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(440, Math.max(340, window.innerWidth * 0.26))), 280, 800, 'after', 'openfps.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const lastSaved = useRef<number | null>(null);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const loadSessions = useCallback(async () => {
    try { const [s, g] = await Promise.all([api.sessions(), api.games()]); setSessions(s); setGames(g); } catch (e) { fail(e); }
  }, [fail]);
  const loadSources = useCallback(async () => {
    try { setSources(await api.sources()); } catch (e) { fail(e); }
  }, [fail]);
  const pollLive = useCallback(async () => {
    try { setLive(await api.live(view === 'monitor' ? 8000 : 3000)); } catch { /* next tick */ }
  }, [view]);
  const pollOverlay = useCallback(async () => {
    if (!isDesktop()) return;
    try { setOverlay(await api.overlayState()); } catch { /* not available */ }
  }, []);

  useEffect(() => {
    api.info().then(setInfo, fail);
    api.settings().then((s) => { setSettings(s); setRec((r) => ({ ...r, timed: s.record.timed, duration: String(s.record.duration_s), delay: String(s.record.delay_s) })); }, fail);
    void loadSessions();
    void loadSources();
    void pollLive();
    void pollOverlay();
  }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openfps.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang === 'de' ? 'de-CH' : 'en'; localStorage.setItem('openfps.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openfps.view', view); }, [view]);
  useEffect(() => { localStorage.setItem('openfps.source', source); }, [source]);
  useEffect(() => {
    if (settings && !srcForm) setSrcForm({ ...settings.presentmon, folder: settings.mangohud.folder });
  }, [settings, srcForm]);

  const active = live?.status === 'running' || !!live?.recording;
  useEffect(() => {
    if (!(view === 'monitor' || view === 'overlay' || active || overlay?.open)) return;
    const h = setInterval(() => void pollLive(), 500);
    return () => clearInterval(h);
  }, [view, active, overlay?.open, pollLive]);
  useEffect(() => {
    if (!overlay?.open && view !== 'overlay') return;
    const h = setInterval(() => void pollOverlay(), 1500);
    return () => clearInterval(h);
  }, [overlay?.open, view, pollOverlay]);

  useEffect(() => {
    const s = live?.last_saved;
    if (!s || s.id === lastSaved.current) return;
    const first = lastSaved.current === null && !live?.recording && live?.status !== 'running';
    lastSaved.current = s.id;
    if (first) return;
    toast('ok', t('recordingSaved'), t('lastSaved', { n: s.name, f: fmtCount(s.frames, locale) }) + ` · ${t(`reason.${s.reason}` as Key)}`);
    void loadSessions();
  }, [live?.last_saved?.id]);

  useEffect(() => {
    setJump(null);
    if (sel == null) { setSession(null); return; }
    let stop = false;
    api.session(sel).then((s) => { if (!stop) { setSession(s); setNotes(s.notes); } }, (e) => { if (!stop) { setSession(null); fail(e); } });
    return () => { stop = true; };
  }, [sel]);

  useEffect(() => {
    if (cmp.a == null || cmp.b == null) { setComparison(null); return; }
    let stop = false;
    api.compare(cmp.a, cmp.b).then((c) => { if (!stop) setComparison(c); }, (e) => { if (!stop) fail(e); });
    return () => { stop = true; };
  }, [cmp.a, cmp.b]);

  useEffect(() => {
    if (!sessions) return;
    setCmp((c) => {
      const ids = sessions.map((s) => s.id);
      const b = c.b != null && ids.includes(c.b) ? c.b : ids[0] ?? null;
      const a = c.a != null && ids.includes(c.a) && c.a !== b ? c.a : ids.find((id) => id !== b) ?? null;
      return a === c.a && b === c.b ? c : { a, b };
    });
    if (sel != null && !sessions.some((s) => s.id === sel)) setSel(null);
  }, [sessions]);

  const startCapture = async (kind = source) => {
    try { setLive(await api.captureStart(kind)); toast('ok', t('captureStarted'), t(`source.${kind}` as Key)); } catch (e) { fail(e); }
  };
  const stopCapture = async () => {
    try { await api.captureStop(); await pollLive(); toast('info', t('captureStopped')); } catch (e) { fail(e); }
  };
  const startRecord = async () => {
    try {
      if (live?.status !== 'running') setLive(await api.captureStart(source));
      const d = rec.timed ? Number(rec.duration) : null;
      const delay = Number(rec.delay) || null;
      setLive(await api.recordStart(rec.name, d, delay));
      void api.saveSettings({ record: { timed: rec.timed, duration_s: Number(rec.duration) || 60, delay_s: Number(rec.delay) || 0 } }).then(setSettings, () => undefined);
    } catch (e) { fail(e); }
  };
  const stopRecord = async () => {
    try {
      const r = await api.recordStop();
      if (!r.saved) toast('warn', t('nothingRecorded'));
      await pollLive();
    } catch (e) { fail(e); }
  };
  const cancelRecord = async () => {
    try { await api.recordCancel(); toast('info', t('recordingCancelled')); await pollLive(); } catch (e) { fail(e); }
  };
  const toggleRecord = () => void (live?.recording ? (live.recording.state === 'waiting' ? cancelRecord() : stopRecord()) : startRecord());

  const saveSources = async () => {
    if (!srcForm) return;
    try {
      const s = await api.saveSettings({ presentmon: { program: srcForm.program, process: srcForm.process, extra_args: srcForm.extra_args }, mangohud: { folder: srcForm.folder } });
      setSettings(s);
      await loadSources();
      toast('ok', t('sourcesSaved'));
    } catch (e) { fail(e); }
  };
  const saveOverlay = async (patch: Partial<OverlayCfg>) => {
    try {
      const s = await api.saveSettings({ overlay: patch });
      setSettings(s);
      if (overlay?.open) setOverlay(await api.overlayShow());
    } catch (e) { fail(e); }
  };
  const toggleOverlay = async () => {
    try {
      if (overlay?.open) { await api.overlayHide(); setOverlay(await api.overlayState()); } else setOverlay(await api.overlayShow());
    } catch (e) { fail(e); }
  };
  const moveOverlay = async (on: boolean) => {
    try {
      const s = await api.overlayMove(on);
      setOverlay(s);
      if (!on) setSettings(await api.settings());
    } catch (e) { fail(e); }
  };

  const remove = (s: Summary) => setConfirm({
    title: t('deleteTitle', { n: s.name }), body: t('deleteBody'), action: t('delete'), danger: true,
    run: () => void api.deleteSession(s.id).then(() => { toast('ok', t('deleted', { n: s.name })); if (sel === s.id) setSel(null); return loadSessions(); }, fail),
  });
  const rename = async (s: Summary, name: string) => {
    await api.updateSession(s.id, { name });
    setDlg(null);
    toast('ok', t('renamed'), name);
    await loadSessions();
    if (sel === s.id) setSession(await api.session(s.id));
  };
  const saveNotes = async () => {
    if (!session || notes === session.notes) return;
    try { await api.updateSession(session.id, { notes }); setSession({ ...session, notes }); void loadSessions(); toast('ok', t('saved')); } catch (e) { fail(e); }
  };
  const openSession = (id: number) => { setView('history'); setSel(id); };

  const shown = useMemo(() => sortSessions(filterSessions(sessions ?? [], q, srcFilter), sort), [sessions, q, srcFilter, sort]);
  const selected = shown.find((s) => s.id === sel) ?? null;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if (e.key === 'F9') { e.preventDefault(); toggleRecord(); return; }
      if (mod && e.key.toLowerCase() === 'o') { e.preventDefault(); setDlg({ k: 'import' }); return; }
      if (mod && e.key.toLowerCase() === 'e') { e.preventDefault(); if (view === 'compare' && cmp.a != null && cmp.b != null) setDlg({ k: 'export', ids: [cmp.a, cmp.b] }); else if (sel != null) setDlg({ k: 'export', ids: [sel] }); return; }
      if (mod && e.key.toLowerCase() === 'f') { e.preventDefault(); setView('history'); setTimeout(() => { searchRef.current?.focus(); searchRef.current?.select(); }); return; }
      if (mod && /^[1-6]$/.test(e.key)) { e.preventDefault(); setView(VIEWS[Number(e.key) - 1]); return; }
      if (isEditable(document.activeElement)) return;
      if (view === 'history' && selected) {
        if (e.key === 'F2') { e.preventDefault(); setDlg({ k: 'rename', s: selected }); return; }
        if (e.key === 'Delete') { e.preventDefault(); remove(selected); }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu]);

  const onTableKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    e.preventDefault();
    const i = shown.findIndex((s) => s.id === sel);
    const n = e.key === 'Home' ? 0 : e.key === 'End' ? shown.length - 1 : Math.max(0, Math.min(shown.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (shown[n]) {
      setSel(shown[n].id);
      tableRef.current?.querySelector(`tr[data-id="${shown[n].id}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  const onRender = useCallback((ms: number, n: number) => setRender({ ms, n }), []);
  const srcLabel = (s: string) => t(`source.${s}` as Key);
  const recState = live?.recording;
  const capturing = live?.status === 'running';
  const tel = live?.telemetry;

  const liveSeries = useMemo<Series[]>(() => [{ ft: live?.recent ?? [], color: COLORS[0] }], [live?.recent]);
  const jumpWin = useMemo(() => (session && jump != null ? windowAround(session.frametimes, jump, JUMP_MS) : null), [session, jump]);
  const sessionSeries = useMemo<Series[]>(() => (session ? [{ ft: jumpWin ? session.frametimes.slice(jumpWin.from, jumpWin.to) : session.frametimes, color: COLORS[0] }] : []), [session, jumpWin]);
  const marks = useMemo(() => session?.stutter_list.map((x) => x.frame) ?? [], [session]);
  const game = games?.find((g) => g.key === gameSel) ?? null;
  useEffect(() => { setGameName(game?.name ?? ''); }, [game?.key, game?.name]);
  const cmpSeries = useMemo<Series[]>(() => (comparison ? [
    { ft: comparison.frametimes_a, color: COLORS[0], label: 'A' }, { ft: comparison.frametimes_b, color: COLORS[1], label: 'B' },
  ] : []), [comparison]);
  const cmpCurves = useMemo(() => (comparison ? [{ points: comparison.curve_a, color: COLORS[0] }, { points: comparison.curve_b, color: COLORS[1] }] : []), [comparison]);

  const badge = (s: Summary) => (
    <>
      <span className={`ou-badge of-src-${s.source.split('_')[0]}`}>{srcLabel(s.source)}</span>
      {s.synthetic && <span className="ou-badge ou-warn of-inline" title={t('syntheticNote')}>{t('synthetic')}</span>}
      {s.sampled && <span className="ou-badge of-inline" title={t('sampledNote')}>{t('sampled')}</span>}
    </>
  );

  const metricRows = ['fps', 'frametime', 'low1', 'cpu', 'gpu_util', 'vram', 'ram', 'cpu_temp', 'gpu_temp'];
  const metricSource = (m: string) => {
    if (['fps', 'frametime', 'low1'].includes(m)) return live?.source ? srcLabel(live.source.kind) : '';
    if (['gpu_util', 'vram', 'gpu_temp'].includes(m)) return tel?.gpu_name ? `${tel.gpu_name} · ${tel.gpu_source}` : '';
    if (m === 'cpu_temp') return tel?.cpu_temp_sensor ? t('sensor', { s: tel.cpu_temp_sensor }) : '';
    return t('src.sysinfo');
  };

  const monitorMain = (
    <>
      <div className="of-head">
        <div className="of-head-text">
          <b>{t('liveTitle')}</b>
          <span data-testid="live-sub">{live?.source ? t('liveSub', { s: srcLabel(live.source.kind), a: live.source.app ?? live.source.detail }) : live?.error ? tErr(live.error) : t('liveSubIdle')}</span>
        </div>
        <div className="of-big" aria-live="off">
          <span><b data-testid="live-fps">{live?.fps != null ? fmtOpt(live.fps, locale, 0) : '–'}</b> FPS</span>
          <span><b>{live?.frametime != null ? fmtOpt(live.frametime, locale, 2) : '–'}</b> ms</span>
        </div>
      </div>
      {live?.status === 'error' && live.error && <div className="ou-inline-msg ou-error of-bar-msg" role="alert">{tErr(live.error)}</div>}
      <div className="of-graph-area">
        <FrameGraph series={liveSeries} theme={theme} label={t('graphTitle')} empty={t('graphEmpty')} fmt={fmt} testid="live-graph" />
      </div>
      <div className="of-live-bottom">
        <table className="ou-table ou-dense of-metrics" data-testid="metrics">
          <thead><tr><th>{t('col.metric')}</th><th className="ou-num">{t('col.value')}</th><th>{t('col.source')}</th></tr></thead>
          <tbody>
            {metricRows.map((m) => {
              const v = metricValue(m, live, t, locale);
              return (
                <tr key={m} data-metric={m}>
                  <td>{t(`metric.${m}` as Key)}</td>
                  <td className={`ou-num${v.reason ? ' of-muted' : ''}`}>{v.reason ? t('unavailable') : v.text}</td>
                  <td className="of-why" title={v.reason ?? metricSource(m)}>{v.reason ?? metricSource(m)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <div className="of-cores">
          <h4>{t('cores', { n: tel?.sample.cores?.length ?? 0 })}</h4>
          {tel?.sample.cores?.length ? (
            <div className="of-corebars">
              {tel.sample.cores.map((c, i) => (
                <div key={i} className="of-core" title={`#${i} · ${fmtOpt(c, locale, 0)} %`}><div style={{ height: `${Math.min(100, Math.max(0, c))}%` }} /></div>
              ))}
            </div>
          ) : <p className="of-muted">{t('noCores')}</p>}
        </div>
      </div>
    </>
  );

  const recordPanel = (
    <div className="of-details-body">
      <Field label={t('recName')}>
        <input className="ou-input" aria-label={t('recName')} placeholder={t('recNamePh')} value={rec.name} disabled={!!recState} onChange={(e) => setRec({ ...rec, name: e.target.value })} />
      </Field>
      <div className="of-row2">
        <label className="ou-check"><input type="checkbox" checked={rec.timed} disabled={!!recState} onChange={(e) => setRec({ ...rec, timed: e.target.checked })} aria-label={t('timed')} />{t('timed')}</label>
        <input className="ou-input of-num-in" type="number" min={1} max={86400} aria-label={t('field.duration')} value={rec.duration} disabled={!rec.timed || !!recState} onChange={(e) => setRec({ ...rec, duration: e.target.value })} />
        <span>{t('seconds')}</span>
      </div>
      <div className="of-row2">
        <span className="of-lbl">{t('delay')}</span>
        <input className="ou-input of-num-in" type="number" min={0} max={600} aria-label={t('delay')} value={rec.delay} disabled={!!recState} onChange={(e) => setRec({ ...rec, delay: e.target.value })} />
        <span>{t('seconds')}</span>
      </div>
      <div className="of-actions">
        {!recState && <button className="ou-btn ou-primary" onClick={() => void startRecord()} data-testid="rec-start" title="F9"><Glyph name="record" />{t('record')}</button>}
        {recState && recState.state !== 'saving' && <button className="ou-btn ou-primary" onClick={() => void stopRecord()} data-testid="rec-stop" title="F9"><Icon name="stop" />{t('stopRecord')}</button>}
        {recState && recState.state !== 'saving' && <button className="ou-btn" onClick={() => void cancelRecord()}>{t('cancelRecord')}</button>}
      </div>
      {recState && (
        <p className="of-rec-state" data-testid="rec-state">
          <span className="ou-dot ou-error" />
          {t(`status.${recState.state}` as Key)}: {recState.state === 'waiting' ? t('recWaiting', { s: Math.ceil((recState.delay_left_ms ?? 0) / 1000) })
            : t('recElapsed', { t: fmtClock(recState.elapsed_ms) + (recState.duration_ms ? ` / ${fmtClock(recState.duration_ms)}` : ''), n: fmtCount(recState.frames, locale) })}
        </p>
      )}
      {!capturing && !recState && <p className="of-side-note">{t('recNeedsCapture')}</p>}
      <p className="of-side-note">{t('recHint')}</p>
      {live?.last_saved && (
        <p className="of-saved" data-testid="last-saved">{t('lastSaved', { n: live.last_saved.name, f: fmtCount(live.last_saved.frames, locale) })} <button className="ou-btn of-small" onClick={() => openSession(live.last_saved!.id)}>{t('openSession')}</button></p>
      )}
      {tel && tel.providers.length > 0 && (
        <>
          <h4>{t('telSources')}</h4>
          <ul className="of-providers">
            {tel.providers.map((p) => <li key={p.provider}><b>{p.provider}</b>: {p.adapters.state === 'available' ? `${p.adapters.value}` : p.adapters.reason}</li>)}
          </ul>
        </>
      )}
    </div>
  );

  const sessionTable = (
    <table className="ou-table of-sessions">
      <thead><tr>
        <SortTh k="name" sort={sort} setSort={setSort}>{t('col.name')}</SortTh>
        <SortTh k="app" sort={sort} setSort={setSort}>{t('col.app')}</SortTh>
        <SortTh k="source" sort={sort} setSort={setSort}>{t('col.source')}</SortTh>
        <SortTh k="started_ms" sort={sort} setSort={setSort}>{t('col.started')}</SortTh>
        <SortTh k="duration_ms" sort={sort} setSort={setSort} num>{t('col.duration')}</SortTh>
        <SortTh k="frames" sort={sort} setSort={setSort} num>{t('col.frames')}</SortTh>
        <SortTh k="avg_fps" sort={sort} setSort={setSort} num>{t('col.avg')}</SortTh>
        <SortTh k="low1_fps" sort={sort} setSort={setSort} num>{t('col.low1')}</SortTh>
        <SortTh k="low01_fps" sort={sort} setSort={setSort} num>{t('col.low01')}</SortTh>
        <SortTh k="stutters" sort={sort} setSort={setSort} num>{t('col.stutters')}</SortTh>
      </tr></thead>
      <tbody>
        {shown.map((s) => (
          <tr key={s.id} data-id={s.id} aria-selected={s.id === sel} onClick={() => setSel(s.id)}
            onContextMenu={(e) => { e.preventDefault(); setSel(s.id); setMenu({ x: e.clientX, y: e.clientY, s }); }}>
            <td title={s.name}>{s.name}{s.synthetic && <span className="ou-badge ou-warn of-inline">{t('synthetic')}</span>}{s.sampled && <span className="ou-badge of-inline">{t('sampled')}</span>}</td>
            <td title={s.app}>{s.app}</td>
            <td>{srcLabel(s.source)}</td>
            <td>{fmtDate(s.started_ms, locale)}</td>
            <td className="ou-num">{fmtDuration(s.duration_ms, locale)}</td>
            <td className="ou-num">{fmtCount(s.frames, locale)}</td>
            <td className="ou-num">{fmtOpt(s.avg_fps, locale, 1)}</td>
            <td className="ou-num">{fmtOpt(s.low1_fps, locale, 1)}</td>
            <td className="ou-num">{fmtOpt(s.low01_fps, locale, 1)}</td>
            {s.source.startsWith('mangohud') ? <td className="ou-num of-muted" title={t('stutter.mangohud_rows')}>{t('na')}</td> : <td className="ou-num">{fmtCount(s.stutters, locale)}</td>}
          </tr>
        ))}
      </tbody>
    </table>
  );

  const historyMain = (
    <>
      <div className="of-head">
        <div className="of-head-text"><b>{t('view.history')}</b><span>{t('sessionsN', { n: fmtCount(shown.length, locale) })}</span></div>
        <div className="ou-search of-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
          <kbd>Ctrl F</kbd>
        </div>
        <select className="ou-select of-filter" aria-label={t('filterSource')} value={srcFilter} onChange={(e) => setSrcFilter(e.target.value)}>
          <option value="">{t('allSources')}</option>
          {(['presentmon', 'mangohud', 'synthetic'] as const).map((s) => <option key={s} value={s}>{t(`source.${s}` as Key)}</option>)}
        </select>
      </div>
      <div className="of-split-v">
        <div className="ou-panel-body of-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={t('view.history')}>
          {sessions && !shown.length ? (
            <div className="ou-empty"><Glyph name="history" /><b>{sessions.length ? t('noMatch') : t('historyEmpty')}</b>{!sessions.length && <span>{t('historyHint')}</span>}
              {!sessions.length && <div className="of-actions"><button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'import' })}><Icon name="download" />{t('importFile')}</button></div>}
            </div>
          ) : sessionTable}
        </div>
        <div className="of-graph-pane">
          <div className="of-subhead"><b>{session ? session.name : t('graphTitle')}</b>{jumpWin && session && <><span className="of-muted" data-testid="jump-info">{t('stutter.near', { t: fmtOpt((session.stutter_list.find((x) => x.frame === jump)?.t_ms ?? 0) / 1000, locale, 2) })}</span><button className="ou-btn of-small" onClick={() => setJump(null)}>{t('stutter.whole')}</button></>}{session && render && <span className="of-muted" data-testid="render-info">{t('renderInfo', { n: fmtCount(render.n, locale), ms: fmtOpt(render.ms, locale, 1) })}</span>}</div>
          <div className="of-graph-area">
            <FrameGraph series={sessionSeries} theme={theme} label={t('graphTitle')} empty={selected ? '' : t('selectSession')} fmt={fmt} onRender={onRender} testid="session-graph" marks={marks} focus={jump} startMs={jumpWin?.startMs ?? 0} firstFrame={jumpWin?.from ?? 0} />
          </div>
        </div>
      </div>
    </>
  );

  const statRow = (k: string, v: number | null, digits: number, def?: string) => (
    <tr key={k} data-stat={k}><td title={def}>{t(`stat.${k}` as Key)}{def && <span className="of-def" aria-hidden="true">?</span>}</td><td className="ou-num">{fmtOpt(v, locale, digits)}</td></tr>
  );

  const telRows = (s: Session) => {
    const keys = ['cpu', 'gpu_util', 'ram', 'vram', 'cpu_temp', 'gpu_temp'] as const;
    const GIB = 1024 ** 3;
    return keys.map((k) => {
      const vals = s.samples.map((x) => (k === 'cpu' ? x.cpu : k === 'gpu_util' ? x.gpu_util : k === 'ram' ? (x.ram_used != null ? x.ram_used / GIB : null) : k === 'vram' ? (x.vram_used != null ? x.vram_used / GIB : null) : k === 'cpu_temp' ? x.cpu_temp : x.gpu_temp)).filter((x): x is number => x != null);
      const reason = s.unavailable[k];
      return (
        <tr key={k} data-tel={k}>
          <td>{t(`tel.${k}` as Key)}</td>
          {vals.length ? <td className="ou-num">{fmtOpt(vals.reduce((a, b) => a + b, 0) / vals.length, locale, 1)} / {fmtOpt(Math.max(...vals), locale, 1)}</td>
            : <td className="of-muted of-why" title={reason}>{reason ? t('unavailableReason', { r: reason }) : t('unavailable')}</td>}
        </tr>
      );
    });
  };

  const brake = (b: Bottleneck) => (
    <div data-testid="bottleneck">
      <p className="of-verdict"><b>{t(`brake.${b.verdict}` as Key)}</b>{b.verdict === 'unclear' && <span className="of-muted"> {t(`brake.why.${b.reason}` as Key)}</span>}</p>
      {b.gpu != null && b.core != null && (
        <div className="ou-props">
          <span className="ou-key">{t('brake.gpuLoad')}</span><span className="ou-val">{fmtOpt(b.gpu, locale, 0)} %</span>
          <span className="ou-key">{t('brake.core')}</span><span className="ou-val">{fmtOpt(b.core, locale, 0)} %</span>
          {b.steady != null && <><span className="ou-key">{t('brake.steady')}</span><span className="ou-val">{fmtOpt(b.steady, locale, 0)} %</span></>}
          <span className="ou-key">{t('brake.samples')}</span><span className="ou-val">{fmtCount(b.samples, locale)}</span>
        </div>
      )}
      {b.verdict !== 'unclear' && <p className="of-side-note">{t('brake.note')}</p>}
    </div>
  );

  const stutterSection = (s: Session) => {
    if (s.stutters_unavailable) return <p className="of-side-note" data-testid="stutters-na">{t(`stutter.${s.stutters_unavailable}` as Key)}</p>;
    const list = longest(s.stutter_list, STUTTER_ROWS);
    return (
      <>
        <table className="ou-table ou-dense of-stats"><tbody>
          <tr data-stat="stutters"><td title={t('def.stutters', STUTTER_DEF)}>{t('stat.stutters')}<span className="of-def" aria-hidden="true">?</span></td><td className="ou-num">{fmtCount(s.stats.stutters, locale)}</td></tr>
          {s.stats.stutters > 0 && <>
            {statRow('stutters_per_min', s.stats.stutters_per_min, 1)}
            <tr data-stat="stutter_max_ms"><td>{t('stat.stutter_max_ms')}</td><td className="ou-num">{fmtOpt(s.stats.stutter_max_ms, locale, 2)} ms</td></tr>
            <tr data-stat="stutter_share"><td>{t('stat.stutter_share')}</td><td className="ou-num">{fmtOpt(s.stats.stutter_share, locale, 2)} %</td></tr>
          </>}
        </tbody></table>
        {!list.length ? <p className="of-side-note">{t('stutter.none')}</p> : (
          <div className="of-stutters" data-testid="stutters">
            <table className="ou-table ou-dense">
              <thead><tr><th className="ou-num">{t('stutter.at')}</th><th className="ou-num">{t('stutter.ms')}</th><th className="ou-num">{t('stutter.median')}</th></tr></thead>
              <tbody>{list.map((x) => {
                const at = fmtOpt(x.t_ms / 1000, locale, 2);
                return (
                  <tr key={x.frame} aria-selected={x.frame === jump} onClick={() => setJump(x.frame)}>
                    <td className="ou-num"><button className="of-link" aria-label={t('stutter.show', { t: at })}>{at} s</button></td>
                    <td className="ou-num">{fmtOpt(x.ms, locale, 2)} ms</td><td className="ou-num">{fmtOpt(x.median_ms, locale, 2)} ms</td>
                  </tr>
                );
              })}</tbody>
            </table>
          </div>
        )}
        {list.length < s.stutter_list.length && <p className="of-side-note">{t('stutter.cut', { m: fmtCount(list.length, locale), n: fmtCount(s.stutter_list.length, locale) })}</p>}
      </>
    );
  };

  const hintList = (hints: string[]) => (
    <ul className="of-warnlist" data-testid="hints">{hints.map((h) => <li key={h} className="of-warn">{t(`hint.${h}` as Key)}</li>)}<li className="of-hint-note">{t('hint.unknown')}</li></ul>
  );
  const spreadText = (s: Spreads) => (['avg_fps', 'low1_fps'] as const).map((k) => s[k].within != null && (
    <p key={k} className="of-side-note" data-spread={k}>{t(s[k].within ? 'spread.within' : 'spread.outside', { k: t(`stat.${k}` as Key), d: fmtOpt(Math.abs(s[k].diff ?? 0), locale, 1), l: fmtOpt(s[k].limit, locale, 1) })}</p>
  ));

  const sessionDetails = (s: Session) => (
    <div className="of-details-body" data-testid="session-details">
      <div className="of-dhead"><b title={s.name}>{s.name}</b>{badge(s)}</div>
      <div className="of-actions" role="toolbar">
        <button className="ou-btn" onClick={() => setDlg({ k: 'export', ids: [s.id] })} title="Ctrl+E"><Icon name="open" />{t('exportSession')}</button>
        <button className="ou-btn" onClick={() => { setCmp((c) => ({ a: s.id, b: c.b === s.id ? c.a : c.b })); setView('compare'); }}><Glyph name="compare" />{t('compareWith')}</button>
        <button className="ou-btn" onClick={() => setDlg({ k: 'rename', s })} title="F2"><Icon name="pencil" />{t('rename')}</button>
        <button className="ou-btn ou-danger" onClick={() => remove(s)}><Icon name="trash" />{t('delete')}</button>
      </div>
      {s.synthetic && <p className="ou-inline-msg ou-warn">{t('syntheticNote')}</p>}
      {s.sampled && <p className="ou-inline-msg ou-info">{t('sampledNote')}</p>}
      <div className="ou-props">
        <span className="ou-key">{t('col.app')}</span><span className="ou-val">{s.app || '–'}</span>
        <span className="ou-key">{t('col.source')}</span><span className="ou-val ou-mono of-break">{s.source_detail}</span>
        <span className="ou-key">{t('col.started')}</span><span className="ou-val">{fmtDate(s.started_ms, locale)}</span>
        <span className="ou-key">{t('col.duration')}</span><span className="ou-val">{fmtDuration(s.stats.duration_ms, locale)}</span>
        <span className="ou-key">{t('stat.frames')}</span><span className="ou-val">{fmtCount(s.stats.frames, locale)}</span>
        {s.source.startsWith('presentmon') && <><span className="ou-key" title={t('def.dropped')}>{t('stat.dropped')}</span><span className="ou-val">{fmtCount(s.dropped, locale)}</span></>}
      </div>
      <h4>{t('framerate')}</h4>
      <table className="ou-table ou-dense of-stats"><tbody>
        {STAT_FPS.map((k) => statRow(k, s.stats[k], 1, t(`def.${k}` as Key)))}
      </tbody></table>
      <h4>{t('stat.stutters')}</h4>
      {stutterSection(s)}
      <h4>{t('brake.title')}</h4>
      {brake(s.bottleneck)}
      <h4>{t('frametimes')}</h4>
      <table className="ou-table ou-dense of-stats"><tbody>{STAT_FT.map((k) => statRow(k, s.stats[k], 2))}</tbody></table>
      <h4>{t('telemetry')}</h4>
      <table className="ou-table ou-dense of-stats of-tel"><tbody>{telRows(s)}</tbody></table>
      <h4>{t('system')}</h4>
      {s.system ? (
        <div className="ou-props">
          <span className="ou-key">{t('sys.os')}</span><span className="ou-val">{[s.system.os, s.system.kernel].filter(Boolean).join(' · ') || '–'}</span>
          <span className="ou-key">{t('sys.cpu')}</span><span className="ou-val">{s.system.cpu || '–'}</span>
          {s.system.cores_logical > 0 && <><span className="ou-key">{t('sys.cores')}</span><span className="ou-val">{s.system.cores_logical}</span></>}
          {s.system.ram_total != null && <><span className="ou-key">{t('sys.ram')}</span><span className="ou-val">{fmtBytes(s.system.ram_total, locale)}</span></>}
          {s.system.extra?.ram && <><span className="ou-key">{t('sys.ram')}</span><span className="ou-val">{s.system.extra.ram}</span></>}
          <span className="ou-key">{t('sys.gpus')}</span><span className="ou-val">{s.system.gpus.join(', ') || '–'}</span>
          {s.system.driver && <><span className="ou-key">{t('sys.driver')}</span><span className="ou-val">{s.system.driver}</span></>}
          <span className="ou-key">{t('sys.origin')}</span><span className="ou-val">{t(`origin.${s.system.origin}` as Key)}</span>
        </div>
      ) : <p className="of-side-note">{t('noSystem')}</p>}
      {s.warnings.length > 0 && (
        <>
          <h4>{t('warnings')}</h4>
          <ul className="of-warnlist">{s.warnings.map((w) => { const [k, n] = w.split(':'); return <li key={w}>{t(`warn.${k}` as Key, { n: n ?? '' })}</li>; })}</ul>
        </>
      )}
      <h4>{t('notes')}</h4>
      <textarea className="ou-textarea of-notes" aria-label={t('notes')} placeholder={t('notesPh')} value={notes} onChange={(e) => setNotes(e.target.value)} onBlur={() => void saveNotes()} rows={3} />
    </div>
  );

  const runSelect = (which: 'a' | 'b') => (
    <label className="of-runsel">
      <span className={`of-key of-key-${which}`} />
      <select className="ou-select" aria-label={t(which === 'a' ? 'runA' : 'runB')} value={cmp[which] ?? ''} onChange={(e) => setCmp((c) => ({ ...c, [which]: e.target.value ? Number(e.target.value) : null }))}>
        <option value="">{t('pickRun')}</option>
        {(sessions ?? []).map((s) => <option key={s.id} value={s.id}>#{s.id} {s.name} · {fmtOpt(s.avg_fps, locale, 1)} FPS</option>)}
      </select>
    </label>
  );

  const deltaRow = (k: string) => {
    const d = comparison?.deltas.find((x) => x.key === k);
    if (!d) return k === 'stutters' && comparison?.stutters_unavailable ? <tr key={k} data-delta={k}><td>{t('stat.stutters')}</td><td colSpan={3} className="of-muted of-why" title={t(`stutter.${comparison.stutters_unavailable}` as Key)}>{t(`stutter.${comparison.stutters_unavailable}` as Key)}</td></tr> : null;
    const digits = k.endsWith('fps') || k === 'stutters_per_min' ? 1 : k === 'stutters' || k === 'frames' ? 0 : 2;
    const sign = d.diff > 0 ? '+' : '';
    return (
      <tr key={k} data-delta={k}>
        <td>{t(`stat.${k}` as Key)}{k.startsWith('ft_') || k === 'stutter_max_ms' ? ' (ms)' : k === 'stutter_share' ? ' (%)' : ''}</td>
        <td className={`ou-num${d.better === 'a' ? ' of-better' : ''}`}>{fmtOpt(d.a, locale, digits)}</td>
        <td className={`ou-num${d.better === 'b' ? ' of-better' : ''}`}>{fmtOpt(d.b, locale, digits)}</td>
        <td className="ou-num">{sign}{fmtOpt(d.diff, locale, digits)}{d.pct != null && <span className="of-muted"> ({sign}{fmtOpt(d.pct, locale, 1)} %)</span>}</td>
      </tr>
    );
  };

  const compareMain = (
    <>
      <div className="of-head">
        <div className="of-head-text"><b>{t('compareTitle')}</b></div>
        {runSelect('a')}
        <button className="ou-icon-btn" aria-label={t('swap')} title={t('swap')} onClick={() => setCmp((c) => ({ a: c.b, b: c.a }))}><Glyph name="compare" /></button>
        {runSelect('b')}
      </div>
      {(sessions?.length ?? 0) < 2 ? <div className="ou-empty"><Glyph name="compare" /><b>{t('compareNeedTwo')}</b></div> : !comparison ? <div className="ou-empty"><b>{t('compareEmpty')}</b></div> : (
        <div className="of-compare">
          <table className="ou-table ou-dense of-deltas" data-testid="deltas">
            <thead><tr><th>{t('col.metric')}</th><th className="ou-num"><span className="of-key of-key-a" />{t('runA')}</th><th className="ou-num"><span className="of-key of-key-b" />{t('runB')}</th><th className="ou-num">{t('col.diff')}</th></tr></thead>
            <tbody>{['avg_fps', 'low1_fps', 'low01_fps', 'ft_avg', 'ft_p50', 'ft_p99', 'ft_max', 'ft_stddev', 'stutters', 'stutters_per_min', 'stutter_max_ms', 'stutter_share', 'frames'].map(deltaRow)}</tbody>
          </table>
          <div className="of-cmp-graphs">
            <div className="of-graph-pane"><div className="of-subhead"><b>{t('curveTitle')}</b></div><div className="of-graph-area"><CurveGraph curves={cmpCurves} theme={theme} label={t('curveTitle')} fmt={fmt} /></div></div>
            <div className="of-graph-pane"><div className="of-subhead"><b>{t('overlayGraphs')}</b></div><div className="of-graph-area"><FrameGraph series={cmpSeries} theme={theme} label={t('overlayGraphs')} fmt={fmt} /></div></div>
          </div>
        </div>
      )}
    </>
  );

  const compareDetails = comparison && (
    <div className="of-details-body">
      <div className="of-cmp-names">
        <p><span className="of-key of-key-a" /><b>{comparison.a.name}</b> · {srcLabel(comparison.a.source)} · {fmtDate(comparison.a.started_ms, locale)}</p>
        <p><span className="of-key of-key-b" /><b>{comparison.b.name}</b> · {srcLabel(comparison.b.source)} · {fmtDate(comparison.b.started_ms, locale)}</p>
      </div>
      <div className="of-actions"><button className="ou-btn" onClick={() => setDlg({ k: 'export', ids: [comparison.a.id, comparison.b.id] })}><Icon name="open" />{t('exportReport')}</button></div>
      <h4>{t('hint.title')}</h4>
      {hintList(comparison.hints)}
      {comparison.spread && spreadText(comparison.spread)}
      <h4>{t('brake.title')}</h4>
      <div className="ou-props">
        <span className="ou-key">A</span><span className="ou-val">{t(`brake.${comparison.bottleneck_a.verdict}` as Key)}</span>
        <span className="ou-key">B</span><span className="ou-val">{t(`brake.${comparison.bottleneck_b.verdict}` as Key)}</span>
      </div>
      <h4>{t('telemetry')}</h4>
      <table className="ou-table ou-dense of-stats">
        <thead><tr><th /><th className="ou-num">A</th><th className="ou-num">B</th></tr></thead>
        <tbody>{comparison.telemetry_a.map((a, i) => {
          const b = comparison.telemetry_b[i];
          const cell = (x: typeof a) => (x.avg != null ? <td className="ou-num">{fmtOpt(x.avg, locale, 1)}</td> : <td className="ou-num of-muted" title={x.reason ?? ''}>{t('na')}</td>);
          return <tr key={a.key}><td>{t(`tel.${a.key}` as Key)}</td>{cell(a)}{cell(b)}</tr>;
        })}</tbody>
      </table>
      <p className="of-side-note">{t('def.low1_fps')}. {t('def.stutters', STUTTER_DEF)}.</p>
    </div>
  );

  const gameLabel = (g: Game) => g.name || g.app || t('games.unknown');
  const saveGameName = async () => {
    if (!game || gameName.trim() === (game.name ?? '')) return;
    try { await api.renameGame(game.key, gameName); await loadSessions(); toast('ok', t('saved')); } catch (e) { fail(e); }
  };
  const gamesMain = (
    <>
      <div className="of-head"><div className="of-head-text"><b>{t('view.games')}</b><span>{t('games.sub', { n: fmtCount(games?.length ?? 0, locale) })}</span></div></div>
      <div className="ou-panel-body of-tablewrap">
        {games && !games.length ? <div className="ou-empty"><Glyph name="games" /><b>{t('games.empty')}</b><span>{t('historyHint')}</span></div> : (
          <table className="ou-table of-games" data-testid="games">
            <thead><tr><th>{t('games.game')}</th><th className="ou-num">{t('games.runs')}</th><th className="ou-num">{t('games.avg')}</th><th className="ou-num">{t('games.low')}</th><th>{t('games.trend')}</th><th>{t('games.last')}</th></tr></thead>
            <tbody>{(games ?? []).map((g) => (
              <tr key={g.key} data-game={g.key} aria-selected={g.key === gameSel} onClick={() => setGameSel(g.key)}>
                <td title={g.app}><button className="of-link">{gameLabel(g)}</button></td>
                <td className="ou-num">{fmtCount(g.runs.length, locale)}</td>
                <td className="ou-num">{fmtOpt(g.latest_avg, locale, 1)} / {fmtOpt(g.best_avg, locale, 1)}</td>
                <td className="ou-num">{fmtOpt(g.latest_low1, locale, 1)} / {fmtOpt(g.best_low1, locale, 1)}</td>
                <td><Trend runs={g.runs} label={t('games.trendLabel', { n: g.runs.length })} /></td>
                <td>{fmtDate(g.runs[g.runs.length - 1].started_ms, locale)}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </div>
    </>
  );
  const gameDetails = game && (
    <div className="of-details-body" data-testid="game-details">
      <div className="of-dhead"><b title={gameLabel(game)}>{gameLabel(game)}</b></div>
      <Field label={t('games.display')}>
        <input className="ou-input" aria-label={t('games.display')} maxLength={200} placeholder={game.app} value={gameName} onChange={(e) => setGameName(e.target.value)} onBlur={() => void saveGameName()} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); }} />
      </Field>
      <div className="ou-props"><span className="ou-key">{t('games.process')}</span><span className="ou-val ou-mono of-break">{game.app || '–'}</span></div>
      <h4>{t('games.trend')}</h4>
      <Trend runs={game.runs} label={t('games.trendLabel', { n: game.runs.length })} large />
      <p className="of-legend"><span className="of-key of-key-a" />{t('stat.avg_fps')} <span className="of-key of-key-b" />{t('stat.low1_fps')}</p>
      <h4>{t('games.lastTwo')}</h4>
      <div className="of-actions"><button className="ou-btn" disabled={game.runs.length < 2} onClick={() => { const [a, b] = game.runs.slice(-2); setCmp({ a: a.id, b: b.id }); setView('compare'); }}><Glyph name="compare" />{t('games.compareLast')}</button></div>
      {game.runs.length < 2 ? <p className="of-side-note">{t('games.needTwo')}</p> : hintList(game.hints)}
      {game.spread && spreadText(game.spread)}
      <h4>{t('games.spread')}</h4>
      {game.spread ? (
        <div data-testid="spread"><p className="of-side-note">{t('games.spreadN', { n: game.spread.avg_fps.runs })}</p><table className="ou-table ou-dense of-stats">
          <thead><tr><th /><th className="ou-num">{t('games.mean')}</th><th className="ou-num">± FPS</th><th className="ou-num">± %</th></tr></thead>
          <tbody>{(['avg_fps', 'low1_fps'] as const).map((k) => { const x = game.spread![k]; return <tr key={k}><td>{t(`stat.${k}` as Key)}</td><td className="ou-num">{fmtOpt(x.mean, locale, 1)}</td><td className="ou-num">{fmtOpt(x.sd, locale, 1)}</td><td className="ou-num">{fmtOpt(x.cv, locale, 1)}</td></tr>; })}</tbody>
        </table></div>
      ) : <p className="of-side-note">{t('games.spreadNeed')}</p>}
      <h4>{t('games.runs')}</h4>
      <table className="ou-table ou-dense of-stats"><tbody>{[...game.runs].reverse().slice(0, STUTTER_ROWS).map((r) => (
        <tr key={r.id} onClick={() => openSession(r.id)}><td title={`${r.name} · ${srcLabel(r.source)} · ${fmtDate(r.started_ms, locale)}`}><button className="of-link">{r.name}</button>{r.synthetic && <span className="ou-badge ou-warn of-inline">{t('synthetic')}</span>}{r.sampled && <span className="ou-badge of-inline">{t('sampled')}</span>}</td><td className="ou-num">{fmtOpt(r.avg_fps, locale, 1)}</td></tr>
      ))}</tbody></table>
    </div>
  );

  const pm = sources?.presentmon;
  const mh = sources?.mangohud;
  const status = (ok: boolean, label: string) => <span className={`of-status${ok ? ' of-ok' : ''}`}><span className={`ou-dot${ok ? ' ou-ok' : ''}`} />{label}</span>;
  const sourcesMain = srcForm && (
    <div className="ou-panel-body of-scroll">
      <div className="ou-settings of-settings">
        <p className="of-side-note">{t('sourcesSub')}</p>
        <section data-section="presentmon">
          <h3>{t('pm.title')} {pm && (pm.os_supported ? status(pm.exists, pm.exists ? t('ready') : pm.configured ? t('missingFile') : t('notConfigured')) : status(false, t('windowsOnly')))}</h3>
          <p className="of-side-note">{t('pm.desc')}</p>
          {pm && !pm.os_supported && <p className="ou-inline-msg ou-info">{t('pm.notWindows')}</p>}
          <div className="of-form2">
            <Field label={t('pm.program')}>
              <PathInput value={srcForm.program} onChange={(v) => setSrcForm({ ...srcForm, program: v })} placeholder="C:\\Tools\\PresentMon-2.3.1-x64.exe" label={t('pm.program')} t={t} testid="pm-program" browse={() => api.pickFile('program')} />
            </Field>
            <Field label={t('pm.process')} hint={srcForm.process.trim() ? undefined : t('pm.noProcess')}>
              <input className="ou-input ou-mono" aria-label={t('pm.process')} placeholder={t('pm.processPh')} value={srcForm.process} onChange={(e) => setSrcForm({ ...srcForm, process: e.target.value })} />
            </Field>
            <Field label={t('pm.extra')}>
              <input className="ou-input ou-mono" aria-label={t('pm.extra')} value={srcForm.extra_args} onChange={(e) => setSrcForm({ ...srcForm, extra_args: e.target.value })} />
            </Field>
            {pm && <Field label={t('pm.command')}><code className="of-cmd" data-testid="pm-command">{[srcForm.program || 'PresentMon', ...pm.args].join(' ')}</code></Field>}
          </div>
        </section>
        <section data-section="mangohud">
          <h3>{t('mh.title')} {mh && (mh.os_supported ? status(mh.exists, mh.exists ? t('ready') : mh.configured ? t('missingFolder') : t('notConfigured')) : status(false, t('linuxOnly')))}</h3>
          <p className="of-side-note">{t('mh.desc')}</p>
          {mh && !mh.os_supported && <p className="ou-inline-msg ou-info">{t('mh.notLinux')}</p>}
          <div className="of-form2">
            <Field label={t('mh.folder')}>
              <PathInput value={srcForm.folder} onChange={(v) => setSrcForm({ ...srcForm, folder: v })} placeholder="~/mangohud-logs" label={t('mh.folder')} t={t} testid="mh-folder" browse={api.pickFolder} />
            </Field>
            {mh?.exists && <Field label={t('mh.latest')}><span className="ou-mono of-break" data-testid="mh-latest">{mh.latest ?? t('mh.none')}</span></Field>}
          </div>
          <p className="of-side-note">{t('mh.sampled')}</p>
        </section>
        <section data-section="synthetic">
          <h3>{t('syn.title')} {status(!!sources?.synthetic.allowed, sources?.synthetic.allowed ? t('ready') : t('testOnly'))}</h3>
          <p className="of-side-note">{t('syn.desc')} {!sources?.synthetic.allowed && t('syn.off')}</p>
        </section>
        <div className="of-actions"><button className="ou-btn ou-primary" onClick={() => void saveSources()} data-testid="sources-save">{t('save')}</button></div>
      </div>
    </div>
  );

  const access = pm?.access;
  const sourcesDetails = (
    <div className="of-details-body">
      <h4>{t('pm.access')}</h4>
      {access && access.applies ? (
        <p data-testid="access" className={access.ok ? 'of-ok-text' : access.ok === false ? 'of-warn' : ''}>
          {access.ok ? t('pm.accessOk', { why: [access.elevated ? t('pm.elevated') : '', access.perf_log_users ? t('pm.group') : ''].filter(Boolean).join(', ') }) : access.ok === false ? t('pm.accessNo') : t('pm.accessUnknown')}
        </p>
      ) : <p className="of-muted" data-testid="access">{t('pm.notWindows')}</p>}
      <p className="of-side-note">{t('pm.accessHelp')}</p>
      <h4>{t('telSources')}</h4>
      <ul className="of-providers">
        {(tel?.providers ?? []).map((p) => <li key={p.provider}><b>{p.provider}</b>: {p.adapters.state === 'available' ? p.adapters.value : p.adapters.reason}</li>)}
        {Object.entries(tel?.unavailable ?? {}).map(([k, r]) => <li key={k}><b>{t(`metric.${k}` as Key)}</b>: {r}</li>)}
      </ul>
    </div>
  );

  const ov = settings?.overlay;
  const overlayMain = ov && (
    <div className="ou-panel-body of-scroll">
      <div className="of-ov-layout">
        <div className="ou-settings of-settings">
          <p className="of-side-note">{t('overlaySub')}</p>
          <section>
            <h3>{t('ov.metrics')}</h3>
            <div className="of-checkgrid">
              {METRICS.map((m) => (
                <label key={m} className="ou-check"><input type="checkbox" data-metric={m} checked={ov.metrics.includes(m)}
                  onChange={(e) => void saveOverlay({ metrics: e.target.checked ? METRICS.filter((x) => x === m || ov.metrics.includes(x)) : ov.metrics.filter((x) => x !== m) })} />{t(`metric.${m}` as Key)}</label>
              ))}
            </div>
          </section>
          <section>
            <div className="of-form2">
              <Field label={t('ov.position')}>
                <select className="ou-select" aria-label={t('ov.position')} value={ov.corner} onChange={(e) => void saveOverlay({ corner: e.target.value })}>
                  {CORNERS.filter((c) => c !== 'custom' || ov.custom_x != null).map((c) => <option key={c} value={c}>{t(`corner.${c}` as Key)}</option>)}
                </select>
              </Field>
              <Field label={t('ov.offsetX')}><input className="ou-input" type="number" min={0} max={4000} aria-label={t('ov.offsetX')} defaultValue={ov.offset_x} key={`x${ov.offset_x}`} disabled={ov.corner === 'custom'} onBlur={(e) => Number(e.target.value) !== ov.offset_x && void saveOverlay({ offset_x: Number(e.target.value) })} /></Field>
              <Field label={t('ov.offsetY')}><input className="ou-input" type="number" min={0} max={4000} aria-label={t('ov.offsetY')} defaultValue={ov.offset_y} key={`y${ov.offset_y}`} disabled={ov.corner === 'custom'} onBlur={(e) => Number(e.target.value) !== ov.offset_y && void saveOverlay({ offset_y: Number(e.target.value) })} /></Field>
              <Field label={`${t('ov.opacity')}: ${fmtOpt(ov.opacity * 100, locale, 0)} %`}><input type="range" min={20} max={100} step={5} aria-label={t('ov.opacity')} value={Math.round(ov.opacity * 100)} onChange={(e) => setSettings({ ...settings!, overlay: { ...ov, opacity: Number(e.target.value) / 100 } })} onPointerUp={(e) => void saveOverlay({ opacity: Number((e.target as HTMLInputElement).value) / 100 })} onKeyUp={(e) => void saveOverlay({ opacity: Number((e.target as HTMLInputElement).value) / 100 })} /></Field>
              <Field label={t('ov.font')}><input className="ou-input" type="number" min={10} max={32} aria-label={t('ov.font')} defaultValue={ov.font_size} key={`f${ov.font_size}`} onBlur={(e) => Number(e.target.value) !== ov.font_size && void saveOverlay({ font_size: Number(e.target.value) })} /></Field>
            </div>
          </section>
          <p className="of-side-note">{t('ov.fullscreen')}</p>
        </div>
        <div className="of-ov-preview">
          <h4>{t('ov.preview')}</h4>
          <div className="of-ov-stage" data-testid="overlay-preview"><OverlayPanel cfg={ov} live={live} t={t} locale={locale} /></div>
        </div>
      </div>
    </div>
  );

  const overlayDetails = (
    <div className="of-details-body">
      <h4>{t('ov.window')}</h4>
      {isDesktop() ? (
        <>
          <div className="ou-props" data-testid="overlay-state">
            <span className="ou-key">{t('col.status')}</span><span className="ou-val">{overlay?.open ? t('ov.open') : t('ov.closed')}</span>
            {overlay?.open && <>
              <span className="ou-key">{t('ov.onTop')}</span><span className="ou-val">{overlay.always_on_top ? t('yes') : t('no')}</span>
              <span className="ou-key">{t('ov.clickThrough')}</span><span className="ou-val">{overlay.click_through ? t('yes') : t('no')}</span>
              <span className="ou-key">{t('ov.position')}</span><span className="ou-val">{overlay.x}, {overlay.y} · {overlay.width} × {overlay.height}</span>
            </>}
          </div>
          <div className="of-actions">
            <button className="ou-btn ou-primary" onClick={() => void toggleOverlay()} data-testid="overlay-toggle"><Glyph name="layers" />{overlay?.open ? t('overlayHide') : t('overlayShow')}</button>
            {overlay?.open && !overlay.move_mode && <button className="ou-btn" onClick={() => void moveOverlay(true)}>{t('ov.move')}</button>}
            {overlay?.open && overlay.move_mode && <button className="ou-btn ou-primary" onClick={() => void moveOverlay(false)}>{t('ov.lock')}</button>}
          </div>
          {overlay?.move_mode && <p className="ou-inline-msg ou-info">{t('ov.moveHint')}</p>}
        </>
      ) : <p className="ou-inline-msg ou-info" data-testid="overlay-state">{t('ov.desktopOnly')}</p>}
    </div>
  );

  let main: React.ReactNode = null;
  let details: React.ReactNode = null;
  if (view === 'monitor') { main = monitorMain; details = recordPanel; }
  if (view === 'history') { main = historyMain; details = session && session.id === sel ? sessionDetails(session) : <p className="of-side-note of-pad">{t('selectSession')}</p>; }
  if (view === 'compare') { main = compareMain; details = compareDetails || <p className="of-side-note of-pad">{t('compareEmpty')}</p>; }
  if (view === 'games') { main = gamesMain; details = gameDetails || <p className="of-side-note of-pad">{t('games.select')}</p>; }
  if (view === 'sources') { main = sourcesMain; details = sourcesDetails; }
  if (view === 'overlay') { main = overlayMain; details = overlayDetails; }

  const navItem = (v: View, icon: React.ReactNode, count?: string) => (
    <button key={v} aria-current={view === v ? 'page' : undefined} onClick={() => { setView(v); setMenu(null); }} title={`Ctrl+${VIEWS.indexOf(v) + 1}`}>
      {icon}<span className="ou-trunc">{t(`view.${v}` as Key)}</span>{count != null && <span className="ou-count">{count}</span>}
    </button>
  );

  const sourceKinds: SourceKind[] = ['presentmon', 'mangohud', ...(info?.synthetic ? ['synthetic' as const] : [])];

  return (
    <div className="ou-app of-app">
      <div className="ou-toolbar of-toolbar" role="toolbar" aria-label="OpenFPS">
        <Brand />
        <span className="ou-sep" />
        <select className="ou-select of-srcsel" aria-label={t('frameSource')} value={source} disabled={capturing} onChange={(e) => setSource(e.target.value as SourceKind)}>
          {sourceKinds.map((k) => <option key={k} value={k}>{t(`source.${k}` as Key)}</option>)}
        </select>
        {capturing
          ? <button className="ou-btn" onClick={() => void stopCapture()} data-testid="capture-stop"><Icon name="stop" /><span>{t('stopCapture')}</span></button>
          : <button className="ou-btn" onClick={() => void startCapture()} data-testid="capture-start"><Icon name="play" /><span>{t('startCapture')}</span></button>}
        <button className={`ou-btn${recState ? ' of-rec-on' : ' ou-primary'}`} onClick={toggleRecord} title={`${recState ? t('stopRecord') : t('record')} (F9)`} aria-label={recState ? t('stopRecord') : t('record')} data-testid="tb-record">
          <Glyph name="record" /><span>{recState ? (recState.state === 'recording' ? fmtClock(recState.elapsed_ms) : t(`status.${recState.state}` as Key)) : t('record')}</span>
        </button>
        <span className="ou-sep" />
        <button className="ou-btn" title={`${t('importFile')} (Ctrl+O)`} aria-label={t('importFile')} onClick={() => setDlg({ k: 'import' })}><Icon name="download" /><span>{t('importFile')}</span></button>
        <button className="ou-btn" title={`${t('export')} (Ctrl+E)`} aria-label={t('export')} disabled={view === 'compare' ? !comparison : sel == null}
          onClick={() => setDlg(view === 'compare' && comparison ? { k: 'export', ids: [comparison.a.id, comparison.b.id] } : sel != null ? { k: 'export', ids: [sel] } : null)}><Icon name="open" /><span>{t('export')}</span></button>
        <span className="ou-grow" />
        {isDesktop() && <button className={`ou-btn${overlay?.open ? ' of-on' : ''}`} aria-pressed={!!overlay?.open} onClick={() => void toggleOverlay()}><Glyph name="layers" /><span>{overlay?.open ? t('overlayHide') : t('overlayShow')}</span></button>}
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.capture')}</h4>
              {navItem('monitor', <Glyph name="monitor" />, live?.fps != null ? fmtOpt(live.fps, locale, 0) : undefined)}
              <h4>{t('nav.results')}</h4>
              {navItem('history', <Glyph name="history" />, sessions ? fmtCount(sessions.length, locale) : undefined)}
              {navItem('games', <Glyph name="games" />, games ? fmtCount(games.length, locale) : undefined)}
              {navItem('compare', <Glyph name="compare" />)}
              <h4>{t('nav.setup')}</h4>
              {navItem('sources', <Glyph name="source" />)}
              {navItem('overlay', <Glyph name="layers" />)}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel of-main">
          {main}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...detHandle} aria-label={t('resizeDetails')} />
        <aside className="ou-panel of-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{view === 'monitor' ? t('recordTitle') : t('details')}</div>
          <div className="ou-panel-body of-details-scroll">{details}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="of-sb-item" data-testid="sb-status"><span className={`ou-dot${capturing ? ' ou-ok' : live?.status === 'error' ? ' ou-error' : ''}`} />{t(`status.${live?.status ?? 'idle'}` as Key)}{live?.source ? ` · ${srcLabel(live.source.kind)}${live.source.app ? ` · ${live.source.app}` : ''}` : ''}</span>
        {capturing && live?.fps != null && <span className="of-sb-item">{t('sbFps', { f: fmtOpt(live.fps, locale, 0) })}</span>}
        {recState && <span className="of-sb-item of-sb-rec"><span className="ou-dot ou-error" />{t(`status.${recState.state}` as Key)} {recState.state === 'recording' ? fmtClock(recState.elapsed_ms) : ''}</span>}
        <span className="of-sb-item" data-testid="sb-sessions">{sessions ? t('sbSessions', { n: fmtCount(sessions.length, locale) }) : ''}</span>
        {render && view === 'history' && <span className="of-sb-item">{t('renderInfo', { n: fmtCount(render.n, locale), ms: fmtOpt(render.ms, locale, 1) })}</span>}
        <span className="ou-grow" />
        {info?.synthetic && <span className="of-sb-item of-warn">{t('sbSynthetic')}</span>}
        <span className="of-sb-path" title={info?.db ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
      </footer>
      {menu && (
        <div className="ou-menu of-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 240), top: Math.min(menu.y, window.innerHeight - 220) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" onClick={() => { setMenu(null); setCmp((c) => ({ ...c, a: menu.s.id })); }}>{t('setA')}</button>
          <button role="menuitem" onClick={() => { setMenu(null); setCmp((c) => ({ ...c, b: menu.s.id })); }}>{t('setB')}</button>
          <hr />
          <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'export', ids: [menu.s.id] }); }}>{t('exportSession')}<kbd>Ctrl+E</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'rename', s: menu.s }); }}>{t('rename')}…<kbd>F2</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); remove(menu.s); }}>{t('delete')}…<kbd>Del</kbd></button>
        </div>
      )}
      {dlg?.k === 'import' && <ImportDialog t={t} tErr={tErr} locale={locale} onClose={() => setDlg(null)} onImported={(id, name) => { setDlg(null); toast('ok', t('imported', { n: name })); void loadSessions().then(() => openSession(id)); }} />}
      {dlg?.k === 'export' && <ExportDialog t={t} tErr={tErr} ids={dlg.ids} lang={lang} onClose={() => setDlg(null)} onDone={(files) => { setDlg(null); toast('ok', t('exported', { n: files.length }), files.join('\n')); }} />}
      {dlg?.k === 'rename' && <RenameDialog t={t} tErr={tErr} name={dlg.s.name} onClose={() => setDlg(null)} onSave={(n) => rename(dlg.s, n)} />}
      {dlg?.k === 'settings' && <SettingsDialog t={t} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} onClose={() => setDlg(null)} />}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}
