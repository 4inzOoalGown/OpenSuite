import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, onProgress, pollProgress, type AppView, type ErrorInfo, type FileCheck, type Progress, type Queue, type Settings as HubSettings, type Status } from './api';
import { LangCtx, categoryLabel, initialLang, translate, type Key, type Lang } from './i18n';
import { categoryOrder, counts, daysUntil, errorExplanation, errorInfo, filterApps, formatDate, freshnessShort, freshnessText, freshnessTone, inspectRoot, publisherText, queueCounts, signatureText, type View } from './model';
import { Confirm, ErrorDialog, HubToasts, Icon, useSplitter, type ConfirmSpec, type ErrorDetail, type HubToast } from './ui';
import { AppTable, Details, External, type Actions } from './views/Library';
import { Downloads } from './views/Downloads';
import { Ecosystem } from './views/Ecosystem';
import { Local } from './views/Local';
import { History, Settings, Setup } from './views/Pages';
import pkg from '../package.json';

type Page = View | { kind: 'local' } | { kind: 'ecosystem' } | { kind: 'history' } | { kind: 'settings' } | { kind: 'downloads' };

const localeOf = (l: Lang) => (l === 'de' ? 'de-CH' : 'en-GB');

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

export function App() {
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [theme, setThemeState] = useState(() => localStorage.getItem('openhub.theme') ?? 'system');
  const [scale, setScale] = useState(() => Number(localStorage.getItem('openhub.scale')) || 100);
  const [status, setStatus] = useState<Status | null>(null);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [page, setPage] = useState<Page>({ kind: 'all' });
  const [localCount, setLocalCount] = useState<number | null>(null);
  useEffect(() => {
    api.localApps().then((d) => {
      if (!d.supported) return;
      setLocalCount(d.apps.length);
      if (d.apps.length) setPage((p) => (p.kind === 'all' ? { kind: 'local' } : p));
    }, () => undefined);
  }, []);
  const [q, setQ] = useState('');
  const [sel, setSel] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [toasts, setToasts] = useState<HubToast[]>([]);
  const [errDetail, setErrDetail] = useState<ErrorDetail | null>(null);
  const [queue, setQueue] = useState<Queue | null>(null);
  const [queueRunning, setQueueRunning] = useState(false);
  const [notices, setNotices] = useState<string[]>([]);
  const [checks, setChecks] = useState<Record<string, FileCheck>>({});
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [stamp, setStamp] = useState(0);
  const [navW, navHandle] = useSplitter(224, 170, 340, 'before', 'openhub.navWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(640, Math.max(380, window.innerWidth * 0.24))), 300, 900, 'after', 'openhub.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const t = useCallback((k: Key, v?: Record<string, string | number>) => translate(lang, k, v), [lang]);

  const toast = useCallback((x: Omit<HubToast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.filter((y) => y.title !== x.title || y.text !== x.text).slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 15000 : x.folder ? 9000 : 4500);
  }, []);
  const fail = useCallback((title: string, action: string, e: unknown) => {
    const info = errorInfo(e);
    toast({ kind: 'error', title: info.code ? `${title} · ${info.code}` : title, text: info.message, error: { info, action, at: new Date() } });
  }, [toast]);
  const showDetails = useCallback((info: ErrorInfo, action: string) => setErrDetail({ info, action, at: new Date() }), []);

  const load = useCallback(async () => {
    try { setStatus(await api.status()); setLoadErr(null); } catch (e) { setLoadErr(String((e as Error).message ?? e)); }
  }, []);

  useEffect(() => { void load(); }, [load]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openhub.theme', theme); }, [theme]);
  useEffect(() => {
    document.documentElement.style.zoom = scale === 100 ? '' : String(scale / 100);
    localStorage.setItem('openhub.scale', String(scale));
  }, [scale]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openhub.lang', lang); }, [lang]);
  useEffect(() => {
    let off = () => {};
    onProgress((p) => { if (p.item == null) setProgress(p); }).then((f) => (off = f));
    return () => off();
  }, []);
  useEffect(() => (busy && busy !== '*' ? pollProgress((p) => { if (p.item == null) setProgress(p); }) : undefined), [busy]);

  const overview = status?.state === 'ready' ? status.overview : null;
  const autoRefreshed = useRef(false);
  useEffect(() => {
    if (!overview || overview.sequence !== null || autoRefreshed.current) return;
    autoRefreshed.current = true;
    setBusy('*');
    api.refresh().then(setStatus, (e) => { fail(t('refreshFailed'), t('refresh'), e); void load(); }).finally(() => setBusy(null));
  }, [overview, t, fail, load]);
  const restored = useRef(false);
  useEffect(() => {
    if (!overview || restored.current) return;
    restored.current = true;
    api.queueRestore().then((r) => {
      setQueue(r.queue);
      const n: string[] = [];
      if (r.kept) n.push(t('q.restored', { n: r.kept }));
      if (r.dropped) n.push(t('q.dropped', { n: r.dropped, reason: r.reason ?? '' }));
      if (r.interrupted) n.push(t('q.interrupted', { n: r.interrupted }));
      setNotices(n);
      if (n.length) toast({ kind: 'warn', title: t('downloads'), text: n.join(' ') });
    }, (e) => fail(t('failed'), t('downloads'), e));
  }, [overview, t, toast, fail]);
  const apps = overview?.apps ?? [];
  const c = useMemo(() => counts(apps), [apps]);
  const listView: View | null = page.kind === 'all' || page.kind === 'installed' || page.kind === 'updates' || page.kind === 'category' ? page : null;
  const visible = useMemo(() => (listView ? filterApps(apps, listView, q) : []), [apps, listView, q]);
  const selected = apps.find((a) => a.id === sel) ?? null;
  useEffect(() => {
    if (listView && visible.length && !visible.some((a) => a.id === sel)) setSel(visible[0].id);
  }, [visible, listView, sel]);

  const run = useCallback(async (id: string | null, fn: () => Promise<void>, action?: string, title?: string) => {
    setBusy(id ?? '*');
    setProgress(null);
    try { await fn(); } catch (e) {
      const info = errorInfo(e);
      if (info.code === 'OH-CANCELLED' || info.message === 'cancelled') toast({ kind: 'info', title: t('cancelled') });
      else fail(title ?? t('failed'), action ?? (id ? `${t('install')} ${id}` : t('refresh')), e);
    }
    finally { setBusy(null); setProgress(null); await load(); setStamp((s) => s + 1); }
  }, [load, t, toast, fail]);

  const downloadsDir = status ? `${status.root}${status.root.includes('\\') ? '\\' : '/'}downloads` : '';
  const openFolder = useCallback(async (path?: string) => {
    try { await api.openFolder(path ?? downloadsDir); } catch (e) { fail(t('failed'), t('openFolder'), e); }
  }, [downloadsDir, fail, t]);

  const queueBusy = useRef(false);
  const refreshQueue = useCallback(async () => { try { setQueue(await api.queueList()); } catch { /* keep last */ } }, []);
  const runQueue = useCallback(async () => {
    if (queueBusy.current) return;
    queueBusy.current = true;
    setQueueRunning(true);
    const poll = setInterval(() => void refreshQueue(), 400);
    try {
      for (;;) {
        const r = await api.queueRun();
        setQueue(r.queue);
        const i = r.item;
        if (!i) break;
        const state = t(`q.state.${i.state}` as Key);
        if (i.state === 'done') toast({ kind: i.kind === 'zip' ? 'ok' : 'warn', title: t('q.finished', { name: i.name, v: i.version, state }), text: i.kind === 'zip' ? undefined : t('installerOnly'), folder: i.kind === 'zip' ? undefined : downloadsDir });
        else if (i.error && i.state !== 'cancelled') toast({ kind: 'error', title: `${t('q.finished', { name: i.name, v: i.version, state })}${i.error.code ? ` · ${i.error.code}` : ''}`, text: i.error.message, error: { info: i.error, action: `${t('downloads')}: ${i.name} ${i.version}`, at: new Date() } });
        else if (i.state === 'cancelled') toast({ kind: 'info', title: t('q.finished', { name: i.name, v: i.version, state }) });
        await load();
        setStamp((s) => s + 1);
      }
    } catch (e) { fail(t('failed'), t('downloads'), e); }
    finally { clearInterval(poll); queueBusy.current = false; setQueueRunning(false); await refreshQueue(); await load(); }
  }, [downloadsDir, fail, load, refreshQueue, t, toast]);
  const queueAct = useCallback(async (f: () => Promise<Queue>, action: string) => {
    try { setQueue(await f()); } catch (e) { fail(t('failed'), action, e); }
  }, [fail, t]);

  const doInstall = useCallback((a: AppView, version?: string) => run(a.id, async () => {
    const out = await api.install(a.id, version);
    if (out.kind === 'installer') {
      const sg = out.signature;
      const sig = sg.state === 'valid' ? (sg.signer ? t('sig.valid', { who: sg.signer }) : t('sig.validAnon'))
        : sg.state === 'invalid' ? t('sig.invalid', { reason: sg.reason }) : t(`sig.${sg.state}`);
      const pub = out.publisher.state !== 'unconfigured' ? ` ${t('publisherRow')}: ${publisherText(t, out.publisher)}.` : '';
      toast({ kind: 'warn', title: t('doneInstaller', { name: a.name }), text: `${t('doneInstallerBody', { path: out.path })} ${sig}${pub}`, folder: out.path });
    } else {
      const extra = [...out.notes];
      if (out.signature) extra.push(`${t('exeSig')}: ${signatureText(t, out.signature)}`);
      if (out.publisher.state !== 'unconfigured') extra.push(`${t('publisherRow')}: ${publisherText(t, out.publisher)}`);
      toast({ kind: out.notes.length ? 'warn' : 'ok', title: t('done', { name: a.name, v: out.version }), text: extra.join(' ') || undefined });
    }
  }, `${t('install')} ${a.name}${version ? ` ${version}` : ''}`), [run, t, toast]);

  const actions: Actions = {
    install: (a, version) => {
      const cur = a.installed?.version;
      if (version && cur && version !== cur && a.releases.findIndex((r) => r.version === version) > a.releases.findIndex((r) => r.version === cur))
        setConfirm({ title: t('confirm.downgrade.title', { v: version }), body: t('confirm.downgrade.body', { name: a.name, cur }), action: t('installVersion'), run: () => doInstall(a, version) });
      else void doInstall(a, version);
    },
    uninstall: (a) => setConfirm({
      title: t('confirm.uninstall.title', { name: a.name }),
      body: t('confirm.uninstall.body', { name: a.name, v: a.installed?.version ?? '', path: status?.root ?? '' }),
      action: t('uninstall'), danger: true,
      run: () => run(a.id, async () => { await api.uninstall(a.id); toast({ kind: 'ok', title: t('removed', { name: a.name }) }); }),
    }),
    rollback: (a) => {
      const prev = a.installed?.previous.at(-1) ?? '';
      setConfirm({
        title: t('confirm.rollback.title', { name: a.name, v: prev }), body: t('confirm.rollback.body', { cur: a.installed?.version ?? '' }), action: t('rollback'),
        run: () => run(a.id, async () => { const v = await api.rollback(a.id); toast({ kind: 'ok', title: t('rolledBack', { name: a.name, v }) }); }),
      });
    },
    launch: async (a) => {
      try { const l = await api.launch(a.id); toast({ kind: 'info', title: t(l.running ? 'started' : 'startedEnded', { name: a.name }) }); }
      catch (e) { fail(t('launchFailed', { name: a.name }), `${t('launch')} ${a.name}`, e); }
      finally { setStamp((s) => s + 1); }
    },
    queue: async (a, version) => {
      try {
        const q = await api.queueAdd(a.id, version);
        setQueue(q);
        const it = q.items.find((x) => x.app === a.id && x.state === 'queued');
        toast({ kind: 'info', title: t('q.added', { name: a.name, v: it?.version ?? version ?? a.latest?.version ?? '' }) });
        if (!q.paused) void runQueue();
      } catch (e) { fail(t('failed'), `${t('q.add')}: ${a.name}`, e); }
    },
    verifyFiles: (a) => run(a.id, async () => {
      const c = await api.verifyFiles(a.id);
      setChecks((m) => ({ ...m, [a.id]: c }));
      if (c.state === 'intact') toast({ kind: 'ok', title: t('files.ok', { name: a.name }), text: c.detail });
      else toast({ kind: c.state === 'unrecorded' ? 'info' : 'error', title: t('files.bad', { name: a.name }), text: c.detail });
    }, `${t('files.check')}: ${a.name}`),
    openFolder: () => void openFolder(),
  };

  const launchLocal = useCallback(async (name: string) => {
    try {
      const l = await api.launchLocal(name);
      toast({ kind: 'info', title: t(l.running ? 'started' : 'startedEnded', { name }) });
    } catch (e) { fail(t('launchFailed', { name }), `${t('launch')} ${name}`, e); }
    setStamp((x) => x + 1);
  }, [t, toast, fail]);
  const refresh = () => run(null, async () => { setStatus(await api.refresh()); toast({ kind: 'ok', title: t('refreshed') }); }, t('refresh'), t('refreshFailed'));
  const switchTuf = async (source: string, root: string | null) => {
    const go = () => run(null, async () => { setStatus(await api.useTuf({ source, root })); toast({ kind: 'ok', title: t('switched') }); });
    if (!root) {
      setConfirm({ title: t('confirm.tuf.title', { source }), body: t('confirm.tuf.body', { n: status?.state === 'ready' ? status.overview.threshold : 1 }), action: t('switch'), run: go });
      return;
    }
    try {
      const r = await inspectRoot(root);
      setConfirm({
        title: t('confirm.root.title', { v: r.version }),
        body: t('confirm.root.body', { sha: r.sha256, d: formatDate(r.expires, lang === 'de' ? 'de-CH' : 'en-GB') }),
        action: t('switch'), danger: true, run: go,
      });
    } catch (e) { toast({ kind: 'error', title: t('failed'), text: t('rootInvalid', { e: errorInfo(e).message }) }); }
  };
  const updateAll = () => run('*', async () => {
    for (const a of apps.filter((x) => x.update)) {
      setBusy(a.id);
      await api.install(a.id);
      toast({ kind: 'ok', title: t('done', { name: a.name, v: a.latest?.version ?? '' }) });
    }
  });

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') { e.preventDefault(); searchRef.current?.focus(); }
      else if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r')) { e.preventDefault(); if (!busy && overview) void refresh(); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  if (loadErr && !status)
    return <div className="ou-empty" style={{ height: '100vh' }}><Icon name="alert" /><b>OpenHub</b><span>{loadErr}</span><button className="ou-btn" onClick={load}>{t('refresh')}</button></div>;
  if (!status) return <div className="ou-empty" style={{ height: '100vh' }}><span className="ou-spinner" /></div>;

  if (status.state === 'setup')
    return (
      <LangCtx.Provider value={lang}>
        <div className="ou-app hub-app hub-setup-wrap">
          <Setup root={status.root} onDone={async (a) => { setStatus(await api.setup(a)); }} />
        </div>
      </LangCtx.Provider>
    );

  const ov = status.overview;
  const fr = ov.freshness;
  const blocked = fr.can_install ? null : fr.error?.message ?? freshnessShort(t, fr);
  const qc = queueCounts(queue);
  const exp = ov.format === 'tuf' && ov.tuf ? daysUntil(ov.tuf.root.expires < ov.tuf.targets.expires ? ov.tuf.root.expires : ov.tuf.targets.expires) : daysUntil(ov.expires);
  const navItem = (p: Page, label: string, icon: string, count?: number, key?: string) => {
    const on = p.kind === page.kind && (p.kind !== 'category' || (page.kind === 'category' && page.category === p.category));
    return (
      <button key={key ?? p.kind} aria-current={on ? 'page' : undefined} onClick={() => setPage(p)}>
        {icon.startsWith('cat:') ? <i className="hub-cat" style={{ background: `var(--ou-cat-${icon.slice(4)})` }} /> : <Icon name={icon} />}
        <span>{label}</span>{count !== undefined && <span className="ou-count">{count}</span>}
      </button>
    );
  };
  const title = listView
    ? listView.kind === 'category' ? categoryLabel(lang, listView.category) : t(listView.kind === 'all' ? 'all' : listView.kind)
    : t(page.kind as Key);

  return (
    <LangCtx.Provider value={lang}>
      <div className="ou-app hub-app">
        <div className="ou-toolbar" role="toolbar" aria-label="OpenHub">
          <div className="hub-brand"><svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 6h8M5 9h8M5 12h5" stroke="var(--ou-accent-text)" strokeWidth="1.6" strokeLinecap="round" /></svg>OpenHub</div>
          <span className="ou-sep" />
          <div className="ou-search" style={{ width: 280 }}>
            <Icon name="search" />
            <input ref={searchRef} className="ou-input" placeholder={t('search')} aria-label={t('search')} value={q}
              onChange={(e) => { setQ(e.target.value); if (!listView && page.kind !== 'local') setPage({ kind: 'all' }); }}
              onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); }} />
            <kbd>Ctrl+F</kbd>
          </div>
          <button className="ou-btn" onClick={refresh} disabled={!!busy} title="F5"><Icon name="refresh" />{t('refresh')}</button>
          <span className="ou-grow" />
          {c.updates > 0 && <button className="ou-btn ou-primary" onClick={updateAll} disabled={!!busy}><Icon name="up" />{t('updateAll', { n: c.updates })}</button>}
        </div>
        <div className="ou-workspace">
          <aside className="ou-panel ou-side" style={{ flex: `0 0 ${navW}px` }}>
            <div className="ou-panel-body">
              <nav className="ou-nav" aria-label="OpenHub">
                <h4>{t('library')}</h4>
                {navItem({ kind: 'local' }, t('local'), 'play', localCount ?? undefined)}
                {navItem({ kind: 'all' }, t('all'), 'apps', c.all)}
                {navItem({ kind: 'installed' }, t('installed'), 'check', c.installed)}
                {navItem({ kind: 'updates' }, t('updates'), 'up', c.updates)}
                <h4>{t('categories')}</h4>
                {categoryOrder(Object.keys(c.byCategory).filter(Boolean)).map((cat) => navItem({ kind: 'category', category: cat }, categoryLabel(lang, cat), `cat:${cat}`, c.byCategory[cat], cat))}
                <h4>OpenHub</h4>
                {navItem({ kind: 'downloads' }, t('downloads'), 'download', qc.waiting + qc.running)}
                {navItem({ kind: 'ecosystem' }, t('ecosystem'), 'tree')}
                {navItem({ kind: 'history' }, t('history'), 'clock')}
                {navItem({ kind: 'settings' }, t('settings'), 'gear')}
              </nav>
            </div>
          </aside>
          <div {...navHandle} aria-label="Resize navigation" />
          <main className="ou-panel hub-main" style={{ flex: 1 }}>
            <div className="ou-panel-head">{title}{listView && <span className="ou-muted" style={{ fontWeight: 400, textTransform: 'none', letterSpacing: 0 }}>&nbsp;· {visible.length}</span>}</div>
            {fr.state !== 'current' && fr.state !== 'missing' && (
              <div className={`ou-inline-msg ou-${freshnessTone(fr)} hub-banner hub-fresh hub-fresh-${fr.state}`} role="status">
                <Icon name="alert" />
                <div>
                  <b>{freshnessText(t, fr, localeOf(lang))}</b>
                  {fr.error && <> {fr.error.message}{fr.error.code && <> <span className="ou-muted">{errorExplanation(t, fr.error)}</span></>}</>}
                  {fr.error && <> <button className="ou-btn ou-ghost hub-row-btn" onClick={() => showDetails(fr.error!, t('refresh'))}>{t('errDetails')}</button></>}
                </div>
              </div>
            )}
            {ov.error && fr.state === 'missing' && <div className="ou-inline-msg ou-error hub-banner"><Icon name="alert" /><div><b>{t('catalogError')}.</b> {ov.error}</div></div>}
            {fr.state === 'current' && exp !== null && exp < 7 && <div className="ou-inline-msg ou-warn hub-banner"><Icon name="alert" /><div>{t('expiresSoon', { n: exp })}</div></div>}
            {ov.orphans.length > 0 && !blocked && <div className="ou-inline-msg ou-warn hub-banner"><Icon name="alert" /><div>{t('orphans', { list: ov.orphans.join(', ') })}</div></div>}
            <div className="ou-panel-body">
              {listView && <AppTable apps={visible} selected={sel} onSelect={setSel} busy={busy} actions={actions} emptyKind={apps.length ? 'match' : 'catalog'} blocked={blocked} />}
              {listView?.kind === 'installed' && <External external={ov.external} />}
              {page.kind === 'downloads' && (
                <Downloads queue={queue} notices={notices}
                  actions={{
                    start: () => void queueAct(() => api.queuePause(false), t('q.start')).then(() => { setNotices([]); void runQueue(); }),
                    pause: () => void queueAct(() => api.queuePause(true), t('q.pause')),
                    cancel: (i) => void queueAct(() => api.queueCancel(i.item), t('q.cancel')),
                    retry: (i) => void queueAct(() => api.queueRetry(i.item), t('q.retry')).then(() => { if (!queue?.paused) void runQueue(); }),
                    clear: () => void queueAct(() => api.queueClear(), t('q.clear')),
                    details: showDetails,
                    openFolder: () => void openFolder(),
                  }} />
              )}
              {page.kind === 'local' && <Local q={q} onLaunch={launchLocal} onLoaded={setLocalCount} />}
              {page.kind === 'ecosystem' && <Ecosystem catalog={apps} />}
              {page.kind === 'history' && <History names={Object.fromEntries(apps.map((a) => [a.id, a.name]))} stamp={stamp} />}
              {page.kind === 'settings' && (
                <Settings overview={ov} root={status.root} lang={lang} setLang={setLangState} theme={theme} setTheme={setThemeState} scale={scale} setScale={setScale}
                  configure={(x: HubSettings) => run(null, async () => {
                    const before = ov.key_ids;
                    const st = await api.configure(x);
                    setStatus(st);
                    const added = st.state === 'ready' ? st.overview.key_ids.filter((k) => !before.includes(k)) : [];
                    toast({ kind: 'ok', title: added.length ? t('keyAdded', { id: added.join(', ') }) : t('settingsSaved') });
                  })}
                  removeKey={(id) => setConfirm({
                    title: t('confirm.removeKey.title', { id }), body: t('confirm.removeKey.body'), action: t('removeKey'), danger: true,
                    run: () => run(null, async () => { setStatus(await api.configure({ remove_key: id })); toast({ kind: 'ok', title: t('keyRemoved', { id }) }); }),
                  })}
                  switchTuf={(src, root) => void switchTuf(src, root)}
                  test={(u) => api.testSource(u)} details={showDetails} />
              )}
            </div>
            <HubToasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} details={setErrDetail} openFolder={(p) => void openFolder(p)} />
          </main>
          {listView && (
            <>
              <div {...detHandle} aria-label="Resize details" />
              <aside className="ou-panel" style={{ flex: `0 0 ${detW}px` }}>
                <Details app={selected} overview={ov} busy={busy} progress={progress} actions={actions} onCancel={() => void api.cancel()} blocked={blocked} check={selected ? checks[selected.id] ?? null : null} />
              </aside>
            </>
          )}
        </div>
        <footer className="ou-statusbar">
          {ov.error ? <span className="hub-st-bad"><Icon name="alert" />{t('catalogError')}</span> : ov.format === 'tuf' && ov.tuf ? (
            <span className="hub-st-ok"><Icon name="shield" />{t('metaOk')} · {t('tufVersions', { r: ov.tuf.root.version, t: ov.tuf.targets.version })} · {t('validUntil', { d: formatDate(ov.expires, lang === 'de' ? 'de-CH' : 'en-GB') })} · {t('lastVerified')} {formatDate(ov.tuf.verified_at, lang === 'de' ? 'de-CH' : 'en-GB', true)}{ov.tuf.test_repository && <b className="hub-st-test"> · {t('testRepoShort')}</b>}</span>
          ) : (
            <span className="hub-st-ok"><Icon name="shield" />{t('catalogOk')} · {t('sequence', { n: ov.sequence ?? '–' })} · {t('validUntil', { d: formatDate(ov.expires, lang === 'de' ? 'de-CH' : 'en-GB') })} · {t('keys')} {ov.key_ids.join(', ')}</span>
          )}
          <span className={`hub-st-fresh hub-st-${freshnessTone(fr)}`} title={freshnessText(t, fr, localeOf(lang))}>{freshnessShort(t, fr)}</span>
          <span className="ou-grow" />
          {(queueRunning || qc.running > 0 || qc.waiting > 0) && <button className="ou-btn ou-ghost hub-st-queue" onClick={() => setPage({ kind: 'downloads' })}>{queueRunning ? <span className="ou-spinner" /> : <Icon name="download" />}{t('q.summary', { r: qc.running, w: qc.waiting })}</button>}
          {busy && busy !== '*' && <span><span className="ou-spinner" style={{ display: 'inline-block', verticalAlign: -3, marginRight: 6 }} />{t('downloading', { name: apps.find((a) => a.id === busy)?.name ?? busy })}</span>}
          <span>{t(ov.channel)}</span>
          <span className="ou-mono">{ov.platform}</span>
        </footer>
        <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
        <ErrorDialog detail={errDetail} version={pkg.version} onClose={() => setErrDetail(null)} />
      </div>
    </LangCtx.Provider>
  );
}
