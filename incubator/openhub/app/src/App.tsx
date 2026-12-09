import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, onProgress, type AppView, type Settings as HubSettings, type Status } from './api';
import { LangCtx, initialLang, translate, type Key, type Lang } from './i18n';
import { categoryOrder, counts, daysUntil, filterApps, formatDate, inspectRoot, publisherText, signatureText, type View } from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';
import { AppTable, Details, type Actions } from './views/Library';
import { Ecosystem } from './views/Ecosystem';
import { History, Settings, Setup } from './views/Pages';

type Page = View | { kind: 'ecosystem' } | { kind: 'history' } | { kind: 'settings' };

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
  const [q, setQ] = useState('');
  const [sel, setSel] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [stamp, setStamp] = useState(0);
  const [navW, navHandle] = useSplitter(224, 170, 340, 'before', 'openhub.navWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(640, Math.max(380, window.innerWidth * 0.24))), 300, 900, 'after', 'openhub.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const t = useCallback((k: Key, v?: Record<string, string | number>) => translate(lang, k, v), [lang]);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 4500);
  }, []);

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
    onProgress((p) => setProgress({ done: p.done, total: p.total })).then((f) => (off = f));
    return () => off();
  }, []);

  const overview = status?.state === 'ready' ? status.overview : null;
  const autoRefreshed = useRef(false);
  useEffect(() => {
    if (!overview || overview.sequence !== null || autoRefreshed.current) return;
    autoRefreshed.current = true;
    setBusy('*');
    api.refresh().then(setStatus, (e) => toast({ kind: 'error', title: t('catalogError'), text: String((e as Error).message ?? e) })).finally(() => setBusy(null));
  }, [overview, t, toast]);
  const apps = overview?.apps ?? [];
  const c = useMemo(() => counts(apps), [apps]);
  const listView: View | null = page.kind === 'all' || page.kind === 'installed' || page.kind === 'updates' || page.kind === 'category' ? page : null;
  const visible = useMemo(() => (listView ? filterApps(apps, listView, q) : []), [apps, listView, q]);
  const selected = apps.find((a) => a.id === sel) ?? null;
  useEffect(() => {
    if (listView && visible.length && !visible.some((a) => a.id === sel)) setSel(visible[0].id);
  }, [visible, listView, sel]);

  const run = useCallback(async (id: string | null, fn: () => Promise<void>) => {
    setBusy(id ?? '*');
    setProgress(null);
    try { await fn(); } catch (e) {
      const msg = String((e as Error).message ?? e);
      if (msg === 'cancelled') toast({ kind: 'info', title: t('cancelled') });
      else toast({ kind: 'error', title: t('failed'), text: msg });
    }
    finally { setBusy(null); setProgress(null); await load(); setStamp((s) => s + 1); }
  }, [load, t, toast]);

  const doInstall = useCallback((a: AppView, version?: string) => run(a.id, async () => {
    const out = await api.install(a.id, version);
    if (out.kind === 'installer') {
      const sg = out.signature;
      const sig = sg.state === 'valid' ? (sg.signer ? t('sig.valid', { who: sg.signer }) : t('sig.validAnon'))
        : sg.state === 'invalid' ? t('sig.invalid', { reason: sg.reason }) : t(`sig.${sg.state}`);
      const pub = out.publisher.state !== 'unconfigured' ? ` ${t('publisherRow')}: ${publisherText(t, out.publisher)}.` : '';
      toast({ kind: 'warn', title: t('doneInstaller', { name: a.name }), text: `${t('doneInstallerBody', { path: out.path })} ${sig}${pub}` });
    } else {
      const extra = [...out.notes];
      if (out.signature) extra.push(`${t('exeSig')}: ${signatureText(t, out.signature)}`);
      if (out.publisher.state !== 'unconfigured') extra.push(`${t('publisherRow')}: ${publisherText(t, out.publisher)}`);
      toast({ kind: out.notes.length ? 'warn' : 'ok', title: t('done', { name: a.name, v: out.version }), text: extra.join(' ') || undefined });
    }
  }), [run, t, toast]);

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
      catch (e) { toast({ kind: 'error', title: t('launchFailed', { name: a.name }), text: String((e as Error).message ?? e) }); }
      finally { setStamp((s) => s + 1); }
    },
  };

  const refresh = () => run(null, async () => { setStatus(await api.refresh()); toast({ kind: 'ok', title: t('refreshed') }); });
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
    } catch (e) { toast({ kind: 'error', title: t('failed'), text: t('rootInvalid', { e: String((e as Error).message ?? e) }) }); }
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
    ? listView.kind === 'category' ? t(`cat.${listView.category}` as Key) : t(listView.kind === 'all' ? 'all' : listView.kind)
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
              onChange={(e) => { setQ(e.target.value); if (!listView) setPage({ kind: 'all' }); }}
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
                {navItem({ kind: 'all' }, t('all'), 'apps', c.all)}
                {navItem({ kind: 'installed' }, t('installed'), 'check', c.installed)}
                {navItem({ kind: 'updates' }, t('updates'), 'up', c.updates)}
                <h4>{t('categories')}</h4>
                {categoryOrder(Object.keys(c.byCategory)).map((cat) => navItem({ kind: 'category', category: cat }, t(`cat.${cat}` as Key), `cat:${cat}`, c.byCategory[cat], cat))}
                <h4>OpenHub</h4>
                {navItem({ kind: 'ecosystem' }, t('ecosystem'), 'tree')}
                {navItem({ kind: 'history' }, t('history'), 'clock')}
                {navItem({ kind: 'settings' }, t('settings'), 'gear')}
              </nav>
            </div>
          </aside>
          <div {...navHandle} aria-label="Resize navigation" />
          <main className="ou-panel hub-main" style={{ flex: 1 }}>
            <div className="ou-panel-head">{title}{listView && <span className="ou-muted" style={{ fontWeight: 400, textTransform: 'none', letterSpacing: 0 }}>&nbsp;· {visible.length}</span>}</div>
            {ov.error && <div className="ou-inline-msg ou-error hub-banner"><Icon name="alert" /><div><b>{t('catalogError')}.</b> {ov.error}</div></div>}
            {!ov.error && exp !== null && exp < 7 && <div className="ou-inline-msg ou-warn hub-banner"><Icon name="alert" /><div>{t('expiresSoon', { n: exp })}</div></div>}
            {ov.orphans.length > 0 && <div className="ou-inline-msg ou-warn hub-banner"><Icon name="alert" /><div>{t('orphans', { list: ov.orphans.join(', ') })}</div></div>}
            <div className="ou-panel-body">
              {listView && <AppTable apps={visible} selected={sel} onSelect={setSel} busy={busy} actions={actions} emptyKind={apps.length ? 'match' : 'catalog'} />}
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
                  switchTuf={(src, root) => void switchTuf(src, root)} />
              )}
            </div>
            <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
          </main>
          {listView && (
            <>
              <div {...detHandle} aria-label="Resize details" />
              <aside className="ou-panel" style={{ flex: `0 0 ${detW}px` }}>
                <Details app={selected} overview={ov} busy={busy} progress={progress} actions={actions} onCancel={() => void api.cancel()} />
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
          <span className="ou-grow" />
          {busy && busy !== '*' && <span><span className="ou-spinner" style={{ display: 'inline-block', verticalAlign: -3, marginRight: 6 }} />{t('downloading', { name: apps.find((a) => a.id === busy)?.name ?? busy })}</span>}
          <span>{t(ov.channel)}</span>
          <span className="ou-mono">{ov.platform}</span>
        </footer>
        <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      </div>
    </LangCtx.Provider>
  );
}
