import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, isDesktop, watchProgress, type Comparison, type Defaults, type FolderInfo, type Inventory, type Progress, type ProfileName, type RunResult, type Summary, type TestId, type ThenNow } from './api';
import { initialLang, translate, type Key, type Lang } from './i18n';
import { fullName, trError, type Tr } from './labels';
import { categoryOf, clampNum, csvDownload, DEFAULT_CUSTOM, effectiveConfig, estimateSeconds, filterRuns, fmtBytes, fmtPct, fmtTemp, initialTests, type CustomSettings } from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import { CompareInspector, CompareView, Conditions, ConfigPanel, HistoryView, MethodologyView, ResultsView, SetupView, SystemView, TestInspector, ThenNowView } from './views';

type View = 'setup' | 'results' | 'history' | 'compare' | 'now' | 'system' | 'method';
const VIEWS: { id: View; icon: string; key: Key; hot: number }[] = [
  { id: 'setup', icon: 'play', key: 'nav.setup', hot: 1 },
  { id: 'results', icon: 'check', key: 'nav.results', hot: 2 },
  { id: 'history', icon: 'clock', key: 'nav.history', hot: 3 },
  { id: 'compare', icon: 'filter', key: 'nav.compare', hot: 4 },
  { id: 'now', icon: 'star', key: 'nav.now', hot: 7 },
  { id: 'system', icon: 'box', key: 'nav.system', hot: 5 },
  { id: 'method', icon: 'file', key: 'nav.method', hot: 6 },
];

const errText = (e: unknown) => String((e as Error)?.message ?? e);

function load<T>(key: string, fallback: T): T {
  try { const v = localStorage.getItem(key); return v ? (JSON.parse(v) as T) : fallback; } catch { return fallback; }
}

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="ob-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 13V9.5M8 13V6M11 13V8M14 13V4.5" stroke="var(--ou-accent-text)" strokeWidth="1.8" strokeLinecap="round" /></svg>
      OpenBench
    </div>
  );
}

interface Menu { x: number; y: number; id: string }

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openbench.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const [view, setView] = useState<View>('setup');
  const [defaults, setDefaults] = useState<Defaults | null>(null);
  const [profile, setProfile] = useState<ProfileName>(() => load('openbench.profile', 'quick'));
  const [custom, setCustom] = useState<CustomSettings>(() => ({ ...DEFAULT_CUSTOM, ...load('openbench.custom', {}) }));
  const [selected, setSelected] = useState<TestId[]>(() => initialTests(load('openbench.tests2', null), load('openbench.tests', null)));
  const [folder, setFolder] = useState(() => localStorage.getItem('openbench.folder') ?? '');
  const [folderInfo, setFolderInfo] = useState<FolderInfo | null>(null);
  const [folderErr, setFolderErr] = useState<string | null>(null);
  const [label, setLabel] = useState('');
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [run, setRun] = useState<RunResult | null>(null);
  const [selTest, setSelTest] = useState<TestId | null>(null);
  const [focus, setFocus] = useState<TestId | null>(null);
  const [inspTab, setInspTab] = useState<'test' | 'conditions'>('test');
  const [history, setHistory] = useState<Summary[]>([]);
  const [histSel, setHistSel] = useState<string | null>(null);
  const [histRun, setHistRun] = useState<RunResult | null>(null);
  const [query, setQuery] = useState('');
  const [base, setBase] = useState<string[]>([]);
  const [other, setOther] = useState<string[]>([]);
  const [cmp, setCmp] = useState<Comparison | null>(null);
  const [cmpSel, setCmpSel] = useState<TestId | null>(null);
  const [now, setNow] = useState<ThenNow | null>(null);
  const [nowId, setNowId] = useState<string | null>(null);
  const [nowLoading, setNowLoading] = useState(false);
  const [sys, setSys] = useState<Inventory | null>(null);
  const [sysLoading, setSysLoading] = useState(false);
  const [method, setMethod] = useState('');
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [settings, setSettings] = useState(false);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu | null>(null);
  const [navW, navHandle] = useSplitter(190, 150, 320, 'before', 'openbench.navWidth');
  const [inspW, inspHandle] = useSplitter(Math.round(Math.min(520, Math.max(330, window.innerWidth * 0.25))), 280, 760, 'after', 'openbench.inspWidth');
  const startedRef = useRef(false);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed'), text: trError(t, errText(e)) }), [t, toast]);

  const refreshHistory = useCallback(async () => {
    try { setHistory(await api.history()); } catch (e) { fail(e); }
  }, [fail]);

  const refreshSys = useCallback(async (f?: string) => {
    setSysLoading(true);
    try { setSys(await api.systemInfo(f)); } catch (e) { fail(e); } finally { setSysLoading(false); }
  }, [fail]);

  const checkFolder = useCallback(async (p = folder, direct = custom.direct) => {
    if (!p.trim()) { setFolderInfo(null); setFolderErr(null); return null; }
    try { const i = await api.checkFolder(p.trim(), direct); setFolderInfo(i); setFolderErr(null); return i; } catch (e) { setFolderInfo(null); setFolderErr(errText(e)); return null; }
  }, [folder, custom.direct]);

  useEffect(() => {
    api.defaults().then(setDefaults).catch(fail);
    void refreshHistory();
    void refreshSys(folder || undefined);
    if (folder) void checkFolder(folder);
  }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openbench.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openbench.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openbench.profile', JSON.stringify(profile)); }, [profile]);
  useEffect(() => { localStorage.setItem('openbench.custom', JSON.stringify(custom)); }, [custom]);
  useEffect(() => { localStorage.setItem('openbench.tests2', JSON.stringify(selected)); }, [selected]);
  useEffect(() => { localStorage.setItem('openbench.folder', folder); }, [folder]);
  useEffect(() => { if (view === 'method' && !method) api.methodology().then(setMethod).catch(fail); }, [view, method, fail]);
  useEffect(() => { if (folderInfo) void checkFolder(folder, custom.direct); }, [custom.direct]);

  useEffect(() => {
    if (!histSel) { setHistRun(null); return; }
    let live = true;
    api.loadRun(histSel).then((r) => live && setHistRun(r), () => live && setHistRun(null));
    return () => { live = false; };
  }, [histSel]);

  useEffect(() => {
    if (!base.length || !other.length) { setCmp(null); return; }
    let live = true;
    api.compare(base, other).then((c) => { if (live) { setCmp(c); setCmpSel((s) => s ?? c.rows[0]?.id ?? null); } }, (e) => { if (live) { setCmp(null); fail(e); } });
    return () => { live = false; };
  }, [base.join(','), other.join(','), fail]);

  const wantedNow = view === 'now' ? nowId : view === 'results' ? run?.id ?? null : null;
  useEffect(() => {
    if (view !== 'now' && !(view === 'results' && wantedNow)) return;
    let live = true;
    setNowLoading(true);
    api.thenNow(wantedNow ?? undefined)
      .then((r) => { if (live) setNow(r); }, (e) => { if (live) { setNow(null); if (view === 'now') fail(e); } })
      .finally(() => { if (live) setNowLoading(false); });
    return () => { live = false; };
  }, [view, wantedNow, history, fail]);

  const setRef = async (id: string, on: boolean) => {
    try {
      await api.setReference(id, on);
      toast({ kind: 'ok', title: t(on ? 'refSet' : 'refCleared') });
      await refreshHistory();
    } catch (e) { fail(e); }
  };
  const isRef = (id: string) => history.some((h) => h.id === id && h.reference);

  const storageReady = !!folder.trim() && !folderErr;
  const effSelected = useMemo(() => selected.filter((x) => storageReady || categoryOf(x) !== 'storage'), [selected, storageReady]);
  const config = useMemo(() => (defaults ? effectiveConfig(defaults, profile, custom, effSelected, folder) : null), [defaults, profile, custom, effSelected, folder]);
  const estimate = useMemo(() => (config && defaults ? estimateSeconds(config, defaults.tests) : 0), [config, defaults]);
  const needsFolder = selected.some((x) => categoryOf(x) === 'storage') && !storageReady;
  const canStart = !running && !!config && config.tests.length > 0;

  const chooseProfile = (p: ProfileName) => {
    if (p === 'custom' && profile !== 'custom' && defaults) {
      const b = defaults.profiles[profile];
      const st = defaults.storage[profile];
      setCustom((c) => ({ ...c, repetitions: b.repetitions, warmup: b.warmup, threads: b.threads, memory_mib: b.memory_mib, file_mib: st.file_mib, random_seconds: st.random_seconds }));
    }
    setProfile(p);
  };

  const start = async () => {
    if (!config || running || startedRef.current) return;
    if (config.storage) { const f = await checkFolder(); if (!f) return; }
    startedRef.current = true;
    setRunning(true);
    setProgress({ run: '', test: config.tests[0], index: 0, count: config.tests.length, rep: 0, reps: config.repetitions, phase: 'prepare', fraction: 0, elapsed_ms: 0, temp_c: null, finished: [], done: false });
    setView('setup');
    const stop = await watchProgress((p) => setProgress(p));
    try {
      const r = await api.run(config, label.trim() || undefined);
      setRun(r);
      setSelTest(r.tests[0]?.id ?? null);
      setInspTab('test');
      const ok = r.tests.filter((x) => x.status === 'completed').length;
      if (r.outcome === 'completed') toast({ kind: 'ok', title: t('runFinished'), text: t('testsDone', { n: ok }) });
      else if (r.outcome === 'cancelled') toast({ kind: 'warn', title: t('runCancelled'), text: t('testsDone', { n: ok }) });
      else toast({ kind: 'error', title: t(`outcome.${r.outcome}` as Key), text: r.error ? trError(t, r.error) : '' });
      if (r.history_error) toast({ kind: 'warn', title: t('historyFailed'), text: r.history_error });
      if (r.storage && !r.storage.removed) toast({ kind: 'error', title: t('tempFile'), text: r.storage.remove_error ?? '' });
      setLabel('');
      setView('results');
      await refreshHistory();
    } catch (e) {
      fail(e);
    } finally {
      stop();
      startedRef.current = false;
      setRunning(false);
      setProgress((p) => (p ? { ...p, done: true } : p));
    }
  };

  const openRun = async (id: string) => {
    try {
      const r = await api.loadRun(id);
      setRun(r); setSelTest(r.tests[0]?.id ?? null); setView('results');
    } catch (e) { fail(e); }
  };

  const doExport = async (ids: string[], format: 'json' | 'csv') => {
    if (!ids.length) return;
    try {
      if (isDesktop()) {
        const probe = ids.length === 1 ? `openbench-${ids[0]}.${format}` : `openbench-${ids.length}-runs.${format}`;
        const path = await api.pickSave(probe, format);
        if (!path) return;
        await api.exportRuns(ids, format, path);
        toast({ kind: 'ok', title: t('exported'), text: path });
      } else {
        const e = await api.exportRuns(ids, format);
        csvDownload(e.filename, e.content, format === 'csv' ? 'text/csv' : 'application/json');
        toast({ kind: 'ok', title: t('exported'), text: e.filename });
      }
    } catch (e) { fail(e); }
  };

  const remove = (id: string) => setConfirm({
    title: t('deleteTitle'), body: isRef(id) ? `${t('deleteBody')} ${t('deleteRef')}` : t('deleteBody'), action: t('delete'), danger: true,
    run: async () => {
      try {
        await api.deleteRun(id);
        if (run?.id === id) setRun(null);
        setBase((l) => l.filter((x) => x !== id));
        setOther((l) => l.filter((x) => x !== id));
        setHistSel(null);
        setNowId((x) => (x === id ? null : x));
        await refreshHistory();
      } catch (e) { fail(e); }
    },
  });

  const setLabelOf = async (id: string, l: string) => {
    try {
      const r = await api.setLabel(id, l);
      if (run?.id === id) setRun(r);
      if (histRun?.id === id) setHistRun(r);
      await refreshHistory();
    } catch (e) { fail(e); }
  };

  const firstOther = (id: string) => { const h = history.find((x) => x.id !== id); return h ? [h.id] : []; };
  const pickBase = (id: string) => { setBase([id]); if (!other.length || other.includes(id)) setOther(firstOther(id)); setView('compare'); };
  const pickOther = (id: string) => { setOther([id]); if (!base.length || base.includes(id)) setBase(firstOther(id)); setView('compare'); };
  const addTo = (side: 'base' | 'other', id: string) => {
    (side === 'base' ? setBase : setOther)((l) => (l.includes(id) ? l : [...l, id]));
    (side === 'base' ? setOther : setBase)((l) => l.filter((x) => x !== id));
    setView('compare');
  };

  const browse = async () => {
    try { const p = await api.pickFolder(); if (p) { setFolder(p); void checkFolder(p); void refreshSys(p); } } catch (e) { fail(e); }
  };

  const exportIds = view === 'history' ? (histSel ? [histSel] : []) : view === 'compare' ? [...new Set([...base, ...other])] : view === 'now' ? (now ? [now.run.id] : []) : run ? [run.id] : [];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F5') { e.preventDefault(); void start(); return; }
      if (e.key === 'Escape' && running) { void api.cancel(); return; }
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (e.altKey && /^[1-7]$/.test(e.key)) { e.preventDefault(); setView(VIEWS.find((v) => v.hot === Number(e.key))!.id); }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'e' && exportIds.length) { e.preventDefault(); void doExport(exportIds, e.shiftKey ? 'csv' : 'json'); }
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

  const runs = useMemo(() => filterRuns(history, query), [history, query]);
  const p = progress;
  const progressText = p && running
    ? (p.test ? t('progress', { i: Math.min(p.index + 1, p.count), n: p.count, name: fullName(t, p.test), pct: Math.round(p.fraction * 100) }) : t('finishing'))
    : '';
  const shownTest = run?.tests.find((x) => x.id === selTest) ?? null;
  const showInspector = view !== 'system' && view !== 'method' && view !== 'now';
  const temp = running && p?.temp_c != null ? p.temp_c : sys?.cpu_temp_c;

  return (
    <div className="ou-app ob-app">
      <div className="ou-toolbar ob-toolbar" role="toolbar" aria-label="OpenBench">
        <Brand />
        <span className="ou-sep" />
        <label className="ob-field"><span>{t('profile')}</span>
          <select className="ou-select" aria-label={t('profile')} value={profile} disabled={running} onChange={(e) => chooseProfile(e.target.value as ProfileName)}>
            <option value="quick">{t('profile.quick')}</option><option value="standard">{t('profile.standard')}</option><option value="custom">{t('profile.custom')}</option>
          </select>
        </label>
        {running
          ? <button className="ou-btn ob-action" onClick={() => void api.cancel()} title={`${t('cancel')} (Esc)`}><Icon name="stop" />{t('cancel')}</button>
          : <button className="ou-btn ou-primary ob-action" disabled={!canStart} onClick={() => void start()} title={`${t('start')} (F5)`}><Icon name="play" />{t('start')}</button>}
        {running && p && (
          <div className="ob-progress" aria-live="polite">
            <div className="ou-progress ob-pbar" role="progressbar" aria-label={t('progressLabel')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(p.fraction * 100)}>
              <span style={{ width: `${Math.round(p.fraction * 100)}%` }} />
            </div>
            <span className="ob-ptext">{progressText}</span>
          </div>
        )}
        <span className="ou-grow" />
        <button className="ou-btn" disabled={!exportIds.length} onClick={() => void doExport(exportIds, 'json')} title={`${t('exportJson')} (Ctrl+E)`}><Icon name="download" />JSON</button>
        <button className="ou-btn" disabled={!exportIds.length} onClick={() => void doExport(exportIds, 'csv')} title={`${t('exportCsv')} (Ctrl+Shift+E)`}><Icon name="download" />CSV</button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setSettings(true)}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${navW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav ob-nav" aria-label={t('navigation')}>
              {VIEWS.map((v) => (
                <button key={v.id} data-view={v.id} aria-current={view === v.id ? 'page' : undefined} onClick={() => setView(v.id)} title={`Alt+${v.hot}`}>
                  <Icon name={v.icon} /><span className="ob-navtext">{t(v.key)}</span>
                  {v.id === 'history' && history.length > 0 && <span className="ou-count">{history.length}</span>}
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...navHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel ob-main" aria-label={t(VIEWS.find((v) => v.id === view)!.key)}>
          {!defaults ? <div className="ou-empty"><span className="ou-spinner" /></div> : (
            <>
              {view === 'setup' && <SetupView t={t} locale={locale} defaults={defaults} profile={profile} selected={selected} setSelected={(f) => setSelected(f)} progress={progress} running={running}
                last={run} storageReady={storageReady} threads={config?.threads || defaults.logical_threads} focus={focus} setFocus={setFocus} />}
              {view === 'results' && <ResultsView t={t} locale={locale} run={run} sel={selTest} setSel={(id) => { setSelTest(id); setInspTab('test'); }}
                now={now} openNow={() => { setNowId(run?.id ?? null); setView('now'); }} setRef={(id, on) => void setRef(id, on)} />}
              {view === 'history' && <HistoryView t={t} locale={locale} runs={runs} sel={histSel} setSel={setHistSel} open={(id) => void openRun(id)} query={query} setQuery={setQuery}
                menu={(e, id) => { e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY, id }); }} remove={remove} setBase={pickBase} setOther={pickOther} />}
              {view === 'compare' && <CompareView t={t} locale={locale} runs={history} base={base} other={other} setBase={setBase} setOther={setOther} addTo={addTo} cmp={cmp} sel={cmpSel} setSel={setCmpSel} />}
              {view === 'now' && <ThenNowView t={t} locale={locale} runs={history} now={now} loading={nowLoading} choose={setNowId} setRef={(id, on) => void setRef(id, on)}
                openCompare={(b, o) => { setBase([b]); setOther([o]); setView('compare'); }} />}
              {view === 'system' && <SystemView t={t} locale={locale} sys={sys} refresh={() => void refreshSys(folder || undefined)} loading={sysLoading} />}
              {view === 'method' && <MethodologyView t={t} text={method} />}
            </>
          )}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
        {showInspector && <div {...inspHandle} aria-label={t('resizeInspector')} />}
        {showInspector && (
          <aside className="ou-panel ob-inspector" style={{ flex: `0 0 ${inspW}px` }} aria-label={t('inspector')}>
            {view === 'setup' && defaults && (
              <>
                <div className="ou-panel-head">{t('configuration')}</div>
                <div className="ou-panel-body">
                  <ConfigPanel t={t} locale={locale} defaults={defaults} profile={profile} setProfile={chooseProfile} custom={custom}
                    setCustom={(f) => setCustom((c) => { const n = f(c); return { ...n, repetitions: clampNum(n.repetitions, 1, 20, 3) }; })}
                    folder={folder} setFolder={setFolder} checkFolder={() => { void checkFolder(); void refreshSys(folder || undefined); }} folderInfo={folderInfo} folderErr={folderErr} browse={() => void browse()}
                    running={running} label={label} setLabel={setLabel} estimate={estimate} needsFolder={needsFolder} />
                </div>
              </>
            )}
            {view === 'results' && (
              <>
                <div className="ou-tabs" role="tablist">
                  <button role="tab" aria-selected={inspTab === 'test'} onClick={() => setInspTab('test')}>{t('tabTest')}</button>
                  <button role="tab" aria-selected={inspTab === 'conditions'} onClick={() => setInspTab('conditions')}>{t('tabConditions')}</button>
                </div>
                <div className="ou-panel-body">
                  {!run ? <p className="ob-side-note">{t('noResult')}</p>
                    : inspTab === 'conditions' ? <Conditions t={t} locale={locale} run={run} onLabel={(l) => void setLabelOf(run.id, l)} isRef={isRef(run.id)} setRef={(id, on) => void setRef(id, on)} />
                    : shownTest ? <TestInspector t={t} locale={locale} run={run} test={shownTest} /> : <p className="ob-side-note">{t('selectTest')}</p>}
                </div>
              </>
            )}
            {view === 'history' && (
              <>
                <div className="ou-panel-head">{t('runDetails')}</div>
                <div className="ou-panel-body">{histRun ? <Conditions t={t} locale={locale} run={histRun} onLabel={(l) => void setLabelOf(histRun.id, l)} isRef={isRef(histRun.id)} setRef={(id, on) => void setRef(id, on)} /> : <p className="ob-side-note">{t('selectRun')}</p>}</div>
              </>
            )}
            {view === 'compare' && (
              <>
                <div className="ou-panel-head">{t('details')}</div>
                <div className="ou-panel-body"><CompareInspector t={t} locale={locale} cmp={cmp} sel={cmpSel} /></div>
              </>
            )}
          </aside>
        )}
      </div>
      <footer className="ou-statusbar">
        <span className="ob-sb-item" title={sys?.cpu_model}>{sys ? `${sys.cpu_model} · ${t('threadsN', { n: sys.logical_threads })} · ${fmtBytes(sys.ram_total, locale)}` : t('loading')}</span>
        <span className="ob-sb-item" title={sys?.cpu_temp_note ?? ''}>{t('tempShort')}: {temp != null ? fmtTemp(temp, locale) : t('unavailable')}</span>
        <span className="ou-grow" />
        {running && p && <span className="ob-sb-item">{fmtPct(p.fraction * 100, locale)}</span>}
        <span className="ob-sb-item">{t('methodology')} {defaults?.methodology_version ?? ''}</span>
        <span className="ob-sb-item">OpenBench {defaults?.app_version ?? ''}{defaults?.build === 'debug' ? ` (${t('build.debug')})` : ''}</span>
        <span className={`ob-sb-item ob-state${running ? ' ob-busy' : ''}`}>{running ? t('state.running') : t('state.ready')}</span>
      </footer>
      {menu && (
        <div className="ou-menu ob-ctx" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 220), top: Math.min(menu.y, window.innerHeight - 310) }} onClick={(e) => e.stopPropagation()}>
          {([['open', () => void openRun(menu.id)], ['useAsBase', () => pickBase(menu.id)], ['compareWith', () => pickOther(menu.id)], ['addToBase', () => addTo('base', menu.id)], ['addToOther', () => addTo('other', menu.id)], [isRef(menu.id) ? 'clearRef' : 'setRef', () => void setRef(menu.id, !isRef(menu.id))], ['exportJson', () => void doExport([menu.id], 'json')], ['exportCsv', () => void doExport([menu.id], 'csv')], ['delete', () => remove(menu.id)]] as [Key, () => void][]).map(([k, f]) => (
            <button key={k} role="menuitem" onClick={() => { setMenu(null); f(); }}>{t(k)}</button>
          ))}
        </div>
      )}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      {settings && (
        <dialog className="ou-dialog ob-settings" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setSettings(false)} aria-labelledby="set-title">
          <header id="set-title">{t('settings')}</header>
          <div className="ou-dialog-body ou-settings">
            <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></div>
            <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
            <p className="ob-hint">{t('shortcuts')}</p>
          </div>
          <footer><button className="ou-btn ou-primary" autoFocus onClick={() => setSettings(false)}>{t('ok')}</button></footer>
        </dialog>
      )}
    </div>
  );
}
